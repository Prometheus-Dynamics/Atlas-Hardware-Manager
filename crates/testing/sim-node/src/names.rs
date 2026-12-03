//! The names the simulated node answers to: the Lemnos slot and reboot surface (I5) and its topics.
//! This is the one table to change.
//!
//! I5 names its methods (`system.slots/1`, `system.reboot/1`). The node offers them as a board does,
//! through each device's `lemnos.<device>.call` (`crate::bridge`); the `system.<contract>.<method>`
//! names below (with `-` for `_`) are what the tests and the node's own model call each method.
//!
//! The node offers nothing else: no action of its own on the node target. A board with Lemnos at
//! a6251ecf publishes none, so a run of any other name is answered by Orion with "not found".

/// One method of a Lemnos contract and the name the node answers to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Method {
    /// The contract tag, for example `system.slots/1`.
    pub contract: &'static str,
    /// The method in the contract.
    pub lemnos: &'static str,
    /// The Orion action name the node registers.
    pub action: &'static str,
    /// Whether the method is a long job (start, progress, done, cancel).
    pub long_job: bool,
}

/// The I5 surface: every method of `system.slots/1` and `system.reboot/1`.
pub const SURFACE: &[Method] = &[
    Method {
        contract: "system.slots/1",
        lemnos: "list",
        action: SLOTS_LIST,
        long_job: false,
    },
    Method {
        contract: "system.slots/1",
        lemnos: "accept",
        action: SLOTS_ACCEPT,
        long_job: false,
    },
    Method {
        contract: "system.slots/1",
        lemnos: "install_file",
        action: SLOTS_INSTALL_FILE,
        long_job: true,
    },
    Method {
        contract: "system.slots/1",
        lemnos: "set_default",
        action: SLOTS_SET_DEFAULT,
        long_job: false,
    },
    Method {
        contract: "system.slots/1",
        lemnos: "trial",
        action: SLOTS_TRIAL,
        long_job: false,
    },
    Method {
        contract: "system.slots/1",
        lemnos: "confirm",
        action: SLOTS_CONFIRM,
        long_job: false,
    },
    Method {
        contract: "system.slots/1",
        lemnos: "remove",
        action: SLOTS_REMOVE,
        long_job: false,
    },
    Method {
        contract: "system.slots/1",
        lemnos: "pin",
        action: SLOTS_PIN,
        long_job: false,
    },
    Method {
        contract: "system.slots/1",
        lemnos: "set_keep",
        action: SLOTS_SET_KEEP,
        long_job: false,
    },
    Method {
        contract: "system.slots/1",
        lemnos: "boots",
        action: SLOTS_BOOTS,
        long_job: false,
    },
    Method {
        contract: "system.slots/1",
        lemnos: "info",
        action: SLOTS_INFO,
        long_job: false,
    },
    Method {
        contract: "system.reboot/1",
        lemnos: "reboot",
        action: REBOOT,
        long_job: false,
    },
    Method {
        contract: "system.reboot/1",
        lemnos: "reboot_to",
        action: REBOOT_TO,
        long_job: false,
    },
];

/// Topics the simulated node publishes.
pub const TOPICS: &[&str] = &[READINGS, HARDWARE, LOGS, CLOCK];

// The hello facts, as Lemnos P1c defines them (Lemnos docs/identity.md, the bridge's `hello.*`
// topics). One text field named `value`, history 2, at most 256 bytes, UTF-8, no trailing newline.
// Each fact has one owner, and the simulated node publishes what that owner publishes:
// - Lemnos (the bridge, from `system.identity/1` and the daemon): `family`, `serial`, `model`,
//   `version.slot`, `version.product`, `version.os`, `version.lemnos`, and `offers` (the contract
//   ids of the devices running now). Atlas's board driver reads these.
// - Orion (its own part, not Lemnos's): `state` (`running`, `recovery`, or `flasher`, which a
//   flasher image's program sets). Orion's recovery build publishes it; the simulated node keeps
//   it as the mode it was started in. Atlas reads it with the hello document.
// `name` and `revision` are fields of Orion's hello document, not facts, so there is no topic
// for them: the simulated node has none.
pub const HELLO_FAMILY: &str = "hello.family";
pub const HELLO_SERIAL: &str = "hello.serial";
pub const HELLO_MODEL: &str = "hello.model";
pub const HELLO_VERSION_SLOT: &str = "hello.version.slot";
pub const HELLO_VERSION_PRODUCT: &str = "hello.version.product";
pub const HELLO_VERSION_OS: &str = "hello.version.os";
pub const HELLO_VERSION_LEMNOS: &str = "hello.version.lemnos";
pub const HELLO_OFFERS: &str = "hello.offers";
/// Orion's own fact (since R2 the comm core writes it, and a program's `hello.state` is dropped).
/// The simulated node does not publish it.
pub const HELLO_STATE: &str = "hello.state";

/// Every hello topic the node may publish.
pub const HELLO: &[&str] = &[
    HELLO_FAMILY,
    HELLO_SERIAL,
    HELLO_MODEL,
    HELLO_VERSION_SLOT,
    HELLO_VERSION_PRODUCT,
    HELLO_VERSION_OS,
    HELLO_VERSION_LEMNOS,
    HELLO_OFFERS,
    HELLO_STATE,
];

// system.slots/1. Arguments are UTF-8 words, separated by spaces, as Lemnos's bridge takes them
// (`lemnos_wire::text::encode_args`): numbers in decimal, bools as true/false (or on/off, 1/0),
// strings as one word. A bundle never goes as an argument: `accept <size>` checks there is room,
// the bundle is pushed as a file (Orion's `Files::push`) into the device's inbox (`inbox`), and
// `install_file <name> <pin> <keep_old>` installs it as a long job. Direct socket callers
// (`install` + `write`) are not on the Orion surface.
// board: Lemnos 46143a55 contracts/system-slots/src/lib.rs:89 (list)
pub const SLOTS_LIST: &str = "system.slots.list";
// board: Lemnos 46143a55 contracts/system-slots/src/lib.rs:129 (accept)
pub const SLOTS_ACCEPT: &str = "system.slots.accept";
// board: Lemnos 46143a55 contracts/system-slots/src/lib.rs:138 (install_file)
pub const SLOTS_INSTALL_FILE: &str = "system.slots.install_file";
// board: Lemnos 46143a55 contracts/system-slots/src/lib.rs:106 (set_default)
pub const SLOTS_SET_DEFAULT: &str = "system.slots.set_default";
// board: Lemnos 46143a55 contracts/system-slots/src/lib.rs:111 (trial)
pub const SLOTS_TRIAL: &str = "system.slots.trial";
// board: Lemnos 46143a55 contracts/system-slots/src/lib.rs:116 (confirm)
pub const SLOTS_CONFIRM: &str = "system.slots.confirm";
// board: Lemnos 46143a55 contracts/system-slots/src/lib.rs:119 (remove)
pub const SLOTS_REMOVE: &str = "system.slots.remove";
// board: Lemnos 46143a55 contracts/system-slots/src/lib.rs:122 (pin)
pub const SLOTS_PIN: &str = "system.slots.pin";
// board: Lemnos 46143a55 contracts/system-slots/src/lib.rs:125 (set_keep)
pub const SLOTS_SET_KEEP: &str = "system.slots.set_keep";
/// `boots`: the boot history, one line per boot (`n utc slot outcome reset requested boot`), oldest first.
// board: Lemnos 46143a55 contracts/system-slots/src/lib.rs:143 (boots)
pub const SLOTS_BOOTS: &str = "system.slots.boots";
/// `info` (Lemnos I5k): a JSON text reply with `last_attempt`, whose `boot` is the board's boot id.
// board: Lemnos 46143a55 contracts/system-slots/src/lib.rs:155 (info)
pub const SLOTS_INFO: &str = "system.slots.info";

/// What every file destination the bridge takes starts with (`lemnos/<device>/<name>`). The bridge
/// takes a file only under it, into the inbox of the device the destination names: Lemnos
/// service/orion/src/files.rs:38, `DESTINATION_PREFIX` (the same at a6251ecf). A file pushed anywhere
/// else is kept by the node and never reaches the device.
// board: Lemnos 46143a55 service/orion/src/files.rs:38 (DESTINATION_PREFIX)
pub const SINK_PREFIX: &str = "lemnos/";

/// The destination of a file pushed into device `device`'s inbox: `lemnos/<device>/`. The driver
/// owns it: it is cleared when the node starts, and a file is removed when its install job ends.
#[must_use]
pub fn inbox(device: &str) -> String {
    format!("{SINK_PREFIX}{device}/")
}

/// Whether `name` is one of Lemnos's own actions (the slot and reboot surface).
#[must_use]
pub fn is_lemnos(name: &str) -> bool {
    name.starts_with("system.")
}

/// Whether `name` is one path component of `[A-Za-z0-9._-]`, not `.` or `..`.
#[must_use]
pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
}

// system.reboot/1.
// board: Lemnos 46143a55 contracts/system-reboot/src/lib.rs:12 (reboot)
pub const REBOOT: &str = "system.reboot.reboot";
/// The way back into USB boot (`reboot_to`, target `rpiboot` as the board file's `[boot] loop_return` declares).
pub const REBOOT_TO: &str = "system.reboot.reboot_to";

/// Live readings: temperature (C), input voltage (V), fan speed (rpm).
pub const READINGS: &str = "readings";
/// The hardware description, once at start.
pub const HARDWARE: &str = "hardware";
/// Log lines as they are written.
pub const LOGS: &str = "logs";
/// The board's clock state, as Orion's time sync publishes it.
// board: Orion d409789e crates/comm/time/src/lib.rs:55 (`TIME_TOPIC`)
pub const CLOCK: &str = "orion.time";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_unique() {
        let mut seen = std::collections::BTreeSet::new();
        for name in TOPICS.iter().chain(HELLO) {
            assert!(seen.insert(*name), "{name} is listed twice");
            assert!(!name.is_empty() && !name.contains(' '));
        }
    }

    #[test]
    fn hello_topics_are_named_hello_dot_fact() {
        for topic in HELLO {
            assert!(topic.starts_with("hello."), "{topic}");
        }
    }

    #[test]
    fn every_surface_method_is_a_device_action() {
        for method in SURFACE {
            assert!(
                crate::bridge::request(method.action, b"").is_some(),
                "{} is not a device method of this node",
                method.action
            );
        }
        assert_eq!(SURFACE.iter().filter(|method| method.long_job).count(), 1);
    }
}
