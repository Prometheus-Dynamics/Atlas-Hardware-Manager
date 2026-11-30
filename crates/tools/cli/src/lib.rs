//! `atlas`: Atlas from the command line, for people and for agents. `atlas flash` flashes a board in its USB boot
//! ROM end to end as the logged-in user (docs/flash-cli.md).
//!
//! Linux only: the board is found in sysfs, its access is a udev rule and its data is read with debugfs. On other
//! systems the crate is empty and the program says so.
#![cfg(target_os = "linux")]

pub mod board_console;
pub mod console;
pub mod doctor;
pub mod flash;
pub mod flasher;
pub mod ids;
pub mod sysfs;
pub mod usbboot;
