//! `atlas`: Atlas from the command line, for people and for agents. `atlas slots`, `last-boot`,
//! `rollback` and `usb-boot` talk to boards over Orion on every OS (Linux, Windows, macOS).
//! Local USB boot ROM / storage-gadget flashing (`atlas flash`, `ls`, `doctor`, `console`) uses Linux sysfs and udev (`#[cfg(target_os = "linux")]`).

#[cfg(target_os = "linux")]
pub mod board_console;
#[cfg(target_os = "linux")]
pub mod boot_rom;
pub mod controller;
#[cfg(target_os = "linux")]
pub mod doctor;
pub mod esp;
#[cfg(target_os = "linux")]
pub mod flash;
pub mod flash_choice;
pub mod gateway;
#[cfg(target_os = "linux")]
pub mod https;
#[cfg(target_os = "linux")]
pub mod lemnos_flash;
#[cfg(target_os = "linux")]
pub mod ls;
pub mod slots;

// The storage gadget's Linux host is shared with the app (atlas-gadget-linux); its modules keep their paths here.
#[cfg(target_os = "linux")]
pub use atlas_gadget_linux::{console, ids, sysfs};

/// The storage gadget's boot files, with the network the `atlas` binary fetches them over.
#[cfg(target_os = "linux")]
pub mod usbboot {
    pub use crate::https::Https;
    pub use atlas_gadget_linux::usbboot::*;
}
