//! The storage-gadget flash on a Linux computer, for `atlas flash` and the app alike (ruling A, 2026-11-30: one
//! engine): the board's boot ROM found by its catalog ids, booted with Raspberry Pi's storage gadget boot files
//! (fetched once, pinned by SHA-256), the gadget's disk found in sysfs on the boot ROM's port, written and read back
//! as the logged-in user (Atlas's udev rule), and the board restarted through the gadget's own console.
//!
//! [`host::LinuxGadgets`] is the flash flow's [`atlas_gadget_flash::GadgetHost`] here. Linux only: on other systems
//! the crate is empty.
#![cfg(target_os = "linux")]

pub mod console;
pub mod host;
pub mod ids;
pub mod sysfs;
pub mod usbboot;
