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
use std::io::{Cursor, Write};
use std::str::FromStr;
use std::time::{Duration, Instant};

use orion::actions::{ActionCall, Outcome, Target};
use orion::files::FileState;
use orion::shell::Event;
use orion::{Address, Options, Orion};

/// How long the board is waited for. Orion's own connect never gives up; a bench tool must say "not reached" and
/// end, so the check that called it can report the board (exit 2) in place of hanging.
const REACH_WAIT: Duration = Duration::from_secs(60);

/// How long an action is given on the board, and how long its answer is waited for after that: the wait is the
/// longer, so the board's own "ran out of time" arrives before this tool gives up.
const CALL_DEADLINE: Duration = Duration::from_secs(10);
const CALL_WAIT: Duration = Duration::from_secs(15);

/// The board was reached and did not take the call (an action nobody registered, a caller it does not admit):
/// exit 1 with its reason, never 2, which says the board was not reached.
fn refused(action: &str, why: &str) -> ! {
    println!("[outcome Refused code 0]");
    eprintln!("orion-run: {action}: {why}");
    std::process::exit(1);
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (address, account, command, arguments) = match args.as_slice() {
        [address, account, command] => (address, account, command, ""),
        [address, call, action, arguments] if call == "--call" => (address, call, action, arguments.as_str()),
        _ => {
            eprintln!(
                "usage: orion-run <orion address> <account> <command> | <orion address> --fetch <name> | \
                 <orion address> --node facts | <orion address> --call <action> [<arguments>] | \
                 <orion address> --hostname get|reset|<name>"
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
            fail("fetch", format!("{command}: {:?}: {}", transfer.state, transfer.detail));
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
                _ => fact.value.iter().map(|byte| format!("{byte:02x}")).collect(),
            };
            println!("fact {} = {value}", fact.name);
        }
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
    if account == "--call" {
        let node = orion.node().unwrap_or_else(|e| fail("node", e.to_string()));
        let target = Target::Node(node.name.parse().unwrap_or_else(|_| fail("node", format!("bad node name {:?}", node.name))));
        let mut run = orion
            .run(&ActionCall {
                name: command,
                target,
                args: arguments.as_bytes(),
                deadline_ms: u64::try_from(CALL_DEADLINE.as_millis()).unwrap_or(u64::MAX),
                detached: false,
            })
            .unwrap_or_else(|e| refused(command, &e.to_string()));
        let finished = run
            .finish(CALL_WAIT)
            .unwrap_or_else(|e| refused(command, &e.to_string()));
        let stdout = std::io::stdout();
        let mut out = stdout.lock();
        let _ = out.write_all(&finished.output);
        let _ = writeln!(out, "\n[outcome {:?} code {}]", finished.outcome, finished.code);
        if finished.outcome != Outcome::Succeeded {
            eprintln!("orion-run: {command}: {:?}: {}", finished.outcome, finished.detail);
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
