//! The host's USB access rule, rendered from the catalog's USB ids (`devices/usb-ids.json`, as the boards use them):
//! one table, so a device Atlas flashes always has a rule. The shipped file
//! (`apps/desktop/src-tauri/bundle/linux/61-atlas-flash.rules`) is this text; a test holds it to it, and
//! `ATLAS_WRITE_RULES=1 cargo test -p atlas-catalog` writes it.

use std::collections::BTreeSet;
use std::fmt::Write;

use crate::{Catalog, UsbState};

const HEAD: &str = "\
# Installed by Atlas Hardware Manager. Atlas flashes and talks to boards on USB as the logged-in user, with no root
# and no sudo: uaccess gives the seat's user each device below for as long as it is plugged in.
# GENERATED from the catalog's USB ids (devices/usb-ids.json, as the boards use them) by atlas-catalog's udev module:
# do not edit; run `ATLAS_WRITE_RULES=1 cargo test -p atlas-catalog`.
";

/// The rule file's text. Each id the boards use, by state:
/// - `download` (a boot ROM or loader Atlas flashes from): the USB device;
/// - `storage` (the disk a boot ROM becomes): the whole disk and its serial console, its partitions kept from udisks;
/// - `gadget` (a running board's own gadget, the USB-boot flasher's among them): the USB device (its bulk interface)
///   and its serial console.
#[must_use]
pub fn rules(catalog: &Catalog) -> String {
    let mut ids = BTreeSet::new();
    for board in &catalog.boards {
        for usb in &board.usb {
            ids.insert((usb.state, usb.vid, usb.pid, usb.name.clone()));
        }
    }
    let mut out = String::from(HEAD);
    let product = |prefix: &str, pid: Option<u16>| {
        pid.map(|pid| format!(", {prefix}{{idProduct}}==\"{pid:04x}\""))
            .unwrap_or_default()
    };
    for (state, vid, pid, name) in ids {
        let _ = writeln!(out, "# {name} ({state:?})");
        let device = product("ATTR", pid);
        let parent = product("ATTRS", pid);
        match state {
            UsbState::Download => {
                let _ = writeln!(
                    out,
                    "SUBSYSTEM==\"usb\", ENV{{DEVTYPE}}==\"usb_device\", ATTR{{idVendor}}==\"{vid:04x}\"{device}, MODE=\"0660\", TAG+=\"uaccess\""
                );
            }
            UsbState::Storage => {
                let _ = writeln!(
                    out,
                    "SUBSYSTEM==\"block\", ENV{{DEVTYPE}}==\"disk\", ATTRS{{idVendor}}==\"{vid:04x}\"{parent}, TAG+=\"uaccess\""
                );
                let _ = writeln!(
                    out,
                    "SUBSYSTEM==\"block\", ATTRS{{idVendor}}==\"{vid:04x}\"{parent}, ENV{{UDISKS_IGNORE}}=\"1\", ENV{{UDISKS_AUTO}}=\"0\""
                );
                let _ = writeln!(
                    out,
                    "SUBSYSTEM==\"tty\", ATTRS{{idVendor}}==\"{vid:04x}\"{parent}, TAG+=\"uaccess\""
                );
            }
            UsbState::Gadget => {
                let _ = writeln!(
                    out,
                    "SUBSYSTEM==\"usb\", ENV{{DEVTYPE}}==\"usb_device\", ATTR{{idVendor}}==\"{vid:04x}\"{device}, MODE=\"0660\", TAG+=\"uaccess\""
                );
                let _ = writeln!(
                    out,
                    "SUBSYSTEM==\"tty\", ATTRS{{idVendor}}==\"{vid:04x}\"{parent}, TAG+=\"uaccess\""
                );
            }
        }
    }
    out
}
