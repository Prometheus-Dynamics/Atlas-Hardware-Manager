//! `atlas slots <device> ...`, `atlas last-boot <device>`, `atlas rollback <device>` and `atlas usb-boot <device>`: a board's slots and its boot
//! history, through the commands `atlas-next` runs. One core: the pin rule, the Orion session and the slot calls are
//! atlas-next's (the crates the app's slot page calls); this module only turns `atlas` words into atlas-next's.
//!
//! `<device>` is the board's Orion address until the device list of sc-e lands: a board behind a gateway is named by
//! its gateway path there, and nothing here reads one yet.

use std::io::Write;

use atlas_next::Env;

/// The atlas-next command line for one `atlas` verb and its operands. `slots` takes `<device> <command> ...`,
/// `last-boot` and `rollback` take `<device> ...`; anything after the device is passed on as it was given.
///
/// # Errors
///
/// A usage line when the device (or, for `slots`, the command) is missing.
pub fn next_args(verb: &str, args: &[String]) -> Result<Vec<String>, String> {
    match (verb, args) {
        ("slots", [device, command, rest @ ..]) => {
            let mut line = vec!["slots".to_owned(), device.clone(), command.clone()];
            line.extend(rest.iter().cloned());
            Ok(line)
        }
        ("last-boot" | "rollback" | "usb-boot", [device, rest @ ..]) => {
            // `usb-boot` is atlas-next's `reboot-usb`: the board's own way back into USB boot.
            let verb = if verb == "usb-boot" { "reboot-usb" } else { verb };
            let mut line = vec!["slots".to_owned(), device.clone(), verb.to_owned()];
            line.extend(rest.iter().cloned());
            Ok(line)
        }
        ("slots", _) => Err(
            "atlas slots takes <device> <command>: list, install, trial, confirm, remove, or the rest of atlas-next's commands"
                .into(),
        ),
        _ => Err(format!("atlas {verb} takes the board's <device> first")),
    }
}

/// Runs one `atlas` verb through atlas-next, writing its words to `out`. Returns the status, which is atlas-next's:
/// 0 done, 1 refused or failed, 2 usage, 3 the pin rule refused the board, 4 the outcome is unknown.
pub async fn run<W: Write>(verb: &str, args: &[String], env: &Env, out: &mut W) -> i32 {
    match next_args(verb, args) {
        Ok(line) => atlas_next::execute(&line, env, out).await,
        Err(why) => {
            let _ = writeln!(out, "atlas: {why}");
            2
        }
    }
}
