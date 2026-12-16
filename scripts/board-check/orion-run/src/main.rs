//! `orion-run <orion address> <account> <command>`: runs `command` on the board through Orion's
//! shell service as `account`, prints its output and errors, then `[exit N]`. Exits 2 when the
//! board could not be reached within 60 s or refused the shell, 3 when it said nothing for 120 s.
//!
//! `orion-run <orion address> --fetch <name>`: fetches the offered file `name` (as `orion/version`,
//! the comm core's own, offered with no login) and prints it. Exits 2 when the board could not be
//! reached or the fetch did not commit, with the board's reason.
//!
//! `orion-run <orion address> --node facts`: prints who the board says it is, from its signed answer:
//! `name`, `cluster`, `fingerprint`, `revision`, then one `fact <name> = <value>` line for each fact a
//! program on it published (`serial`, `state`, ...).
//!
//! `orion-run <orion address> --call <action> [<arguments>]`: runs `action` on the node with the
//! arguments (UTF-8, as JSON actions take them; none when left out), prints what it returned, then
//! `[outcome <how it ended> code <N>]`. Exits 0 when it succeeded, 1 when it ended any other way
//! or the board did not take the call (the board's reason on stderr), 2 when the board could not be reached.
//!
//! `orion-run <orion address> --hostname get|reset|<name>`: the board's host name as Orion keeps it (its state
//! directory, `/data/orion/host-name` on a board), read, put back to the image's (`reset`), or set to `<name>`. Prints
//! `name = `, `default = ` (the image's) and `said = ` (what was not done, empty when all was). Exits 1 when the board
//! refused (its reason on stderr), 2 when it could not be reached.
//!
//! `orion-run <orion address> --call-on <resource> <action> <arguments>`: the same as `--call`, addressed to the
//! resource `resource`. `action` is the action's name as the resource answers it, which is not always the full
//! name `--resources` lists: a Lemnos device takes `lemnos.<device>.call` on `lemnos.<device>`, while a gateway
//! resource takes the short name (`settings.set`; `<resource>.settings.set` is refused "not found", seen by HeliOS
//! 2026-12-09).
//!
//! `orion-run <orion address> --resources <prefix>`: lists the resources whose names start with `prefix` (`all`
//! for every one): one line each with its name, kind, node and state, then its actions and topics by full name, and
//! why its description does not decode when it does not. Exits 2 when the board could not be reached.
//!
//! `orion-run <orion address> --topic <name> <field index> <out file>`: writes one sample of the topic's field (by
//! its index in the declaration) to `out file`, and prints when it came and the node's clock offset (see `topic`).
//!
//! `orion-run <orion address> --watch <name> <seconds>`: follows the topic for that long and prints each sample (when
//! it came, its field, its size and its text where it is UTF-8), then how many came of each field and how often: a
//! board check reads a topic's rate and contents with it (see `watch`). `--watch-whole` prints each text whole.
use std::io::{Cursor, Write};
use std::str::FromStr;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use orion::actions::{ActionCall, Outcome, Target};
use orion::files::FileState;
use orion::shell::Event;
use orion::topics::{FieldId, Next};
use orion::{Address, Options, Orion};

/// How long a topic's first sample is waited for, and how long a second one after it.
const SAMPLE_WAIT: Duration = Duration::from_secs(10);
const SECOND_WAIT: Duration = Duration::from_secs(2);

/// Subscribes to topic `name` and writes the payload of a sample of field `field` to `out`: the second one that comes,
/// so it was published after the subscribe (the first may be the topic's kept last sample), or the first when no
/// second comes within SECOND_WAIT (a topic that changes rarely). Prints `bytes`, `fresh` (yes for the second),
/// this computer's wall time when it came (`received_wall_ns`) and the node's clock against this computer's as
/// Orion measures it (`offset_ns`, `delay_ns`), asked right after, so a check can work out a preview's latency
/// from its capture time as the app does (the offset added to this computer's time gives the board's), or
/// `offset_ns = unknown: <why>` where the node does not offer its clock. Exits 2 when no sample came within
/// SAMPLE_WAIT.
/// Follows topic `name` for `seconds`, printing every sample as `t=<s> field=<n> bytes=<n> <text>` (the text cut at `cut`
/// characters, `<binary>` when not UTF-8), then one `field <n>: <count> samples, <rate>/s` line per field, the rate
/// between the first and last sample. Exits 2 when none came.
fn watch(orion: &Orion, name: &str, seconds: f64, cut: usize, fail: &dyn Fn(&str, String) -> !) {
    let mut subscriber = orion
        .subscribe(name)
        .unwrap_or_else(|e| fail("subscribe", e.to_string()));
    let start = Instant::now();
    let mut seen: std::collections::BTreeMap<u16, (usize, f64, f64)> =
        std::collections::BTreeMap::new();
    while start.elapsed().as_secs_f64() < seconds {
        orion
            .pump(Duration::from_millis(50))
            .unwrap_or_else(|e| fail("pump", e.to_string()));
        loop {
            match subscriber.next() {
                Next::Sample(sample) => {
                    let t = start.elapsed().as_secs_f64();
                    let text = std::str::from_utf8(sample.payload).map_or_else(
                        |_| "<binary>".to_owned(),
                        |text| text.chars().take(cut).collect(),
                    );
                    println!(
                        "t={t:.3} field={} bytes={} {text}",
                        sample.field.0,
                        sample.payload.len()
                    );
                    let entry = seen.entry(sample.field.0).or_insert((0, t, t));
                    entry.0 += 1;
                    entry.2 = t;
                }
                Next::Skipped(n) => println!("skipped {n:?}"),
                Next::Empty => break,
            }
        }
    }
    if seen.is_empty() {
        fail("watch", format!("{name}: no sample within {seconds} s"));
    }
    for (field, (count, first, last)) in seen {
        let rate = if count > 1 {
            (count - 1) as f64 / (last - first)
        } else {
            0.0
        };
        println!("field {field}: {count} samples, {rate:.2}/s");
    }
}

fn topic(orion: &Orion, name: &str, field: FieldId, out: &str, fail: &dyn Fn(&str, String) -> !) {
    let mut subscriber = orion
        .subscribe(name)
        .unwrap_or_else(|e| fail("subscribe", e.to_string()));
    let asked = Instant::now();
    let mut first: Option<(Vec<u8>, u128, Instant)> = None;
    let (payload, received_wall_ns, fresh) = 'wait: loop {
        if let Some((payload, at, seen)) = &first
            && seen.elapsed() > SECOND_WAIT
        {
            break 'wait (payload.clone(), *at, false);
        }
        if asked.elapsed() > SAMPLE_WAIT {
            fail(
                "topic",
                format!(
                    "{name}: no sample of field {} within {} s",
                    field.0,
                    SAMPLE_WAIT.as_secs()
                ),
            );
        }
        orion
            .pump(Duration::from_millis(50))
            .unwrap_or_else(|e| fail("pump", e.to_string()));
        loop {
            match subscriber.next() {
                Next::Sample(sample) if sample.field == field => {
                    let now = SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .map_or(0, |d| d.as_nanos());
                    if first.is_some() {
                        break 'wait (sample.payload.to_vec(), now, true);
                    }
                    first = Some((sample.payload.to_vec(), now, Instant::now()));
                }
                Next::Sample(_) | Next::Skipped(_) => {}
                Next::Empty => break,
            }
        }
    };
    // A node that does not offer its clock (the SystemCore's) still gives the sample.
    let clock = orion.clock();
    std::fs::write(out, &payload).unwrap_or_else(|e| fail("write", format!("{out}: {e}")));
    println!("bytes = {}", payload.len());
    println!("fresh = {}", if fresh { "yes" } else { "no" });
    println!("received_wall_ns = {received_wall_ns}");
    match clock {
        Ok(clock) => {
            println!("offset_ns = {}", clock.offset_ns);
            println!("delay_ns = {}", clock.delay_ns);
        }
        Err(e) => println!("offset_ns = unknown: {e}"),
    }
}

/// How long the board is waited for. Orion's own connect never gives up; a bench tool must say "not reached" and
/// end, so the check that called it can report the board (exit 2) in place of hanging.
const REACH_WAIT: Duration = Duration::from_secs(60);

/// How long an action is given on the board, and how long its answer is waited for after that: the wait is the
/// longer, so the board's own "ran out of time" arrives before this tool gives up.
const CALL_DEADLINE: Duration = Duration::from_secs(10);
const CALL_WAIT: Duration = Duration::from_secs(15);
/// What the wait adds to an action's own bound, as for [`CALL_DEADLINE`] and [`CALL_WAIT`].
const CALL_MARGIN: Duration = CALL_WAIT.saturating_sub(CALL_DEADLINE);
/// The board's diagnostics capture takes up to HeliOS's bound for it (the slowest part's limit and the archive's
/// write), longer than a short action's.
const CAPTURE: &str = "board.diagnostics.capture";

/// The bound an action is given on the board: a capture's is HeliOS's, any other a short action's.
fn deadline_of(action: &str) -> Duration {
    if action == CAPTURE {
        helios_diagnostics::CAPTURE_LIMIT
    } else {
        CALL_DEADLINE
    }
}

/// The board was reached and did not take the call (an action nobody registered, a caller it does not admit):
/// exit 1 with its reason, never 2, which says the board was not reached.
fn refused(action: &str, why: &str) -> ! {
    println!("[outcome Refused code 0]");
    eprintln!("orion-run: {action}: {why}");
    std::process::exit(1);
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (address, account, command, arguments, out) = match args.as_slice() {
        [address, account, command] => (address, account, command, "", ""),
        [address, call, action, arguments] if call == "--call" => {
            (address, call, action, arguments.as_str(), "")
        }
        [address, flag, name, seconds] if flag == "--watch" || flag == "--watch-whole" => {
            (address, flag, name, seconds.as_str(), "")
        }
        [address, flag, name, field, out] if flag == "--topic" => {
            (address, flag, name, field.as_str(), out.as_str())
        }
        // The resource rides in the last place, which only --topic otherwise uses.
        [address, flag, resource, action, arguments] if flag == "--call-on" => {
            (address, flag, action, arguments.as_str(), resource.as_str())
        }
        _ => {
            eprintln!(
                "usage: orion-run <orion address> <account> <command> | <orion address> --fetch <name> | \
                 <orion address> --node facts | <orion address> --call <action> [<arguments>] | \
                 <orion address> --hostname get|reset|<name> | <orion address> --topic <name> <field index> <out file> | <orion address> --watch <name> <seconds> | \
                 <orion address> --call-on <resource> <action> <arguments> | <orion address> --resources <prefix>"
            );
            std::process::exit(2);
        }
    };
    let fail = |what: &str, why: String| -> ! {
        eprintln!("orion-run: {what}: {why}");
        std::process::exit(2);
    };
    let address = Address::from_str(address).unwrap_or_else(|e| fail("address", e));
    let options = Options {
        timeout: Duration::from_secs(10),
        ..Options::default()
    };
    let asked = Instant::now();
    let orion = Orion::connect_watching(&address, "atlas-board-check", options, |_| {
        asked.elapsed() < REACH_WAIT
    })
    .unwrap_or_else(|e| {
        fail(
            "connect",
            format!("no answer within {} s: {e}", REACH_WAIT.as_secs()),
        )
    });
    if account == "--fetch" {
        let mut into = Cursor::new(Vec::new());
        let transfer = orion
            .files()
            .fetch(command, &mut into, 0, |_, _| {})
            .unwrap_or_else(|e| fail("fetch", e.to_string()));
        if transfer.state != FileState::Committed {
            fail(
                "fetch",
                format!("{command}: {:?}: {}", transfer.state, transfer.detail),
            );
        }
        let _ = std::io::stdout().write_all(into.get_ref());
        return;
    }
    if account == "--node" {
        let node = orion.node().unwrap_or_else(|e| fail("node", e.to_string()));
        println!("name = {}", node.name);
        println!("cluster = {}", node.cluster);
        println!("fingerprint = {}", node.fingerprint);
        println!("revision = {}", node.revision);
        for fact in &node.facts {
            let value = match std::str::from_utf8(&fact.value) {
                Ok(text) if !text.chars().any(char::is_control) => text.to_owned(),
                _ => fact
                    .value
                    .iter()
                    .map(|byte| format!("{byte:02x}"))
                    .collect(),
            };
            println!("fact {} = {value}", fact.name);
        }
        return;
    }
    if account == "--resources" {
        let prefix = if command == "all" {
            ""
        } else {
            command.as_str()
        };
        let found = orion
            .resources(prefix)
            .unwrap_or_else(|e| fail("resources", e.to_string()));
        for resource in &found {
            println!(
                "{} kind={} node={} state={:?}",
                resource.name, resource.kind, resource.node, resource.state
            );
            for action in &resource.actions {
                println!("  action {action}");
            }
            for topic in &resource.topics {
                println!("  topic {topic}");
            }
            if let Some(why) = &resource.broken {
                println!("  broken: {why}");
            }
        }
        println!("[{} resources]", found.len());
        return;
    }
    if account == "--hostname" {
        let now = match command.as_str() {
            "get" => orion.host_name(),
            "reset" => orion.set_host_name(None),
            name => orion.set_host_name(Some(name)),
        }
        .unwrap_or_else(|e| refused("hostname", &e.to_string()));
        println!("name = {}", now.name);
        println!("default = {}", now.default);
        println!("said = {}", now.said);
        return;
    }
    if account == "--watch" || account == "--watch-whole" {
        let seconds: f64 = arguments
            .parse()
            .unwrap_or_else(|_| fail("watch", format!("{arguments:?} is not a number of seconds")));
        let cut = if account == "--watch" {
            400
        } else {
            usize::MAX
        };
        watch(&orion, command, seconds, cut, &fail);
        return;
    }
    if account == "--topic" {
        let field: u16 = arguments.parse().unwrap_or_else(|_| {
            fail(
                "topic",
                format!("field index {arguments:?} is not a number"),
            )
        });
        topic(&orion, command, FieldId(field), out, &fail);
        return;
    }
    if account == "--call" || account == "--call-on" {
        let target = if account == "--call-on" {
            Target::Resource(
                out.parse()
                    .unwrap_or_else(|_| fail("resource", format!("bad resource name {out:?}"))),
            )
        } else {
            let node = orion.node().unwrap_or_else(|e| fail("node", e.to_string()));
            Target::Node(
                node.name
                    .parse()
                    .unwrap_or_else(|_| fail("node", format!("bad node name {:?}", node.name))),
            )
        };
        let mut run = orion
            .run(&ActionCall {
                name: command,
                target,
                args: arguments.as_bytes(),
                deadline_ms: u64::try_from(deadline_of(command).as_millis()).unwrap_or(u64::MAX),
                detached: false,
            })
            .unwrap_or_else(|e| refused(command, &e.to_string()));
        let finished = run
            .finish(deadline_of(command).saturating_add(CALL_MARGIN))
            .unwrap_or_else(|e| refused(command, &e.to_string()));
        let stdout = std::io::stdout();
        let mut out = stdout.lock();
        let _ = out.write_all(&finished.output);
        let _ = writeln!(
            out,
            "\n[outcome {:?} code {}]",
            finished.outcome, finished.code
        );
        if finished.outcome != Outcome::Succeeded {
            eprintln!(
                "orion-run: {command}: {:?}: {}",
                finished.outcome, finished.detail
            );
            std::process::exit(1);
        }
        return;
    }
    let mut shell = orion
        .shell(account, Some(command.as_bytes()), None)
        .unwrap_or_else(|e| fail("shell", e.to_string()));
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    let mut quiet_since = Instant::now();
    loop {
        match shell.next(Duration::from_secs(1)) {
            Ok(Some(Event::Output(bytes) | Event::Errors(bytes))) => {
                let _ = out.write_all(&bytes);
                quiet_since = Instant::now();
            }
            Ok(Some(Event::Exit(code))) => {
                let _ = writeln!(out, "[exit {code}]");
                return;
            }
            Ok(None) if quiet_since.elapsed() > Duration::from_secs(120) => {
                let _ = writeln!(out, "[quiet 120 s]");
                std::process::exit(3);
            }
            Ok(None) => {}
            Err(e) => fail("session", e.to_string()),
        }
    }
}
