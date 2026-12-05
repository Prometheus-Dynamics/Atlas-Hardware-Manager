//! `orion-run <orion address> <account> <command>`: runs `command` on the board through Orion's
//! shell service as `account`, prints its output and errors, then `[exit N]`. Exits 2 when the
//! board could not be reached within 60 s or refused the shell, 3 when it said nothing for 120 s.
//!
//! `orion-run <orion address> --fetch <name>`: fetches the offered file `name` (as `orion/version`,
//! the comm core's own, offered with no login) and prints it. Exits 2 when the board could not be
//! reached or the fetch did not commit, with the board's reason.
use std::io::{Cursor, Write};
use std::str::FromStr;
use std::time::{Duration, Instant};

use orion::files::FileState;
use orion::shell::Event;
use orion::{Address, Options, Orion};

/// How long the board is waited for. Orion's own connect never gives up; a bench tool must say "not reached" and
/// end, so the check that called it can report the board (exit 2) in place of hanging.
const REACH_WAIT: Duration = Duration::from_secs(60);

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [address, account, command] = args.as_slice() else {
        eprintln!("usage: orion-run <orion address> <account> <command> | <orion address> --fetch <name>");
        std::process::exit(2);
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
