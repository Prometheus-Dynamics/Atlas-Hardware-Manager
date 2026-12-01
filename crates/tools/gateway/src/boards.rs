//! The boards in USB boot or maskrom that the gateway can see, and what changed since the last look.

use std::collections::BTreeMap;

use atlas_catalog::{Catalog, UsbState};
use atlas_usb::DeviceSummary;

/// The resource kind a board in USB boot is published as.
pub const BOARD_KIND: &str = "atlas.usb-boot";

/// A board in USB boot or maskrom on this gateway's USB.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Board {
    /// Its bus and port path (`1-2.3`): stable while it stays in its port.
    pub port: String,
    pub vendor: u16,
    pub product: u16,
    /// Its serial number, when it reports one.
    pub serial: Option<String>,
    /// The catalog's candidate boards for its boot ROM id, exact matches first.
    pub models: Vec<String>,
}

impl Board {
    /// The resource's name: `usb-boot.<port>`.
    pub fn resource_name(&self) -> String {
        resource_name(&self.port)
    }
}

/// The resource name of the board at `port`.
pub fn resource_name(port: &str) -> String {
    format!("usb-boot.{port}")
}

/// The boards among `devices` that the catalog recognises in their download (USB boot or maskrom)
/// state. A device the catalog does not know is not a board, and is left out.
pub fn scan(devices: &[DeviceSummary], catalog: &Catalog) -> Vec<Board> {
    let mut boards: Vec<Board> = devices
        .iter()
        .filter_map(|device| {
            let matches = catalog.recognise_usb(device.vendor, device.product, UsbState::Download);
            if matches.is_empty() {
                return None;
            }
            Some(Board {
                port: device.location.clone(),
                vendor: device.vendor,
                product: device.product,
                serial: device.serial.clone(),
                models: matches.into_iter().map(|m| m.model).collect(),
            })
        })
        .collect();
    boards.sort_by(|a, b| a.port.cmp(&b.port));
    boards
}

/// What changed between two looks, by port. A board whose identity changed in its port is one that
/// went and one that came.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Changes {
    /// Boards that appeared, to publish.
    pub appeared: Vec<Board>,
    /// Ports whose board went, to withdraw.
    pub gone: Vec<String>,
}

/// The change from `known` (by port) to `now`.
pub fn changes(known: &BTreeMap<String, Board>, now: &[Board]) -> Changes {
    let mut out = Changes::default();
    for (port, board) in known {
        if !now.iter().any(|b| &b.port == port && b == board) {
            out.gone.push(port.clone());
        }
    }
    for board in now {
        if known.get(&board.port) != Some(board) {
            out.appeared.push(board.clone());
        }
    }
    out
}
