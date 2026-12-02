//! `atlas`: Atlas from the command line, for people and for agents. `atlas flash` flashes a board in its USB boot
//! ROM end to end as the logged-in user (docs/flash-cli.md).
//!
//! Linux only: the board is found in sysfs, its access is a udev rule and its data is read with debugfs. On other
//! systems the crate is empty and the program says so.
#![cfg(target_os = "linux")]

pub mod board_console;
pub mod doctor;
pub mod flash;
pub mod flasher;
pub mod https;
pub mod lemnos_flash;
pub mod ls;
pub mod slots;

// The storage gadget's Linux host is shared with the app (atlas-gadget-linux); its modules keep their paths here.
pub use atlas_gadget_linux::{console, ids, sysfs};

/// The storage gadget's boot files, with the network the `atlas` binary fetches them over.
pub mod usbboot {
    pub use crate::https::Https;
    pub use atlas_gadget_linux::usbboot::*;
}
