//! The USB ids `atlas flash` works with, from Atlas's catalog (devices/usb-ids.json, embedded at build time): the
//! boot ROMs (state `download`) of the Pi SoCs it can boot, and the storage gadgets (state `storage`) a boot ROM
//! becomes. No id is written here; the SoC of a boot ROM is its product id's, as Broadcom numbers them.

use atlas_catalog::{Catalog, UsbState};
use atlas_rpiboot::Chip;

/// A USB id as `(vendor, product)`.
pub type Id = (u16, u16);

/// The Broadcom boot ROMs' product ids and their SoCs. The vendor is the catalog's.
const ROM_CHIPS: &[(u16, Chip)] = &[
    (0x2711, Chip::Bcm2711),
    (0x2712, Chip::Bcm2712),
    (0x2763, Chip::Bcm2835),
    (0x2764, Chip::Bcm2837),
];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ids {
    /// `(vendor, product, chip)` of each boot ROM.
    pub roms: Vec<(u16, u16, Chip)>,
    pub gadgets: Vec<Id>,
}

impl Ids {
    #[must_use]
    pub fn from_catalog(catalog: &Catalog) -> Self {
        let mut ids = Self::default();
        for board in &catalog.boards {
            for usb in &board.usb {
                let Some(pid) = usb.pid else { continue };
                match usb.state {
                    UsbState::Download => {
                        if let Some((_, chip)) =
                            ROM_CHIPS.iter().find(|(product, _)| *product == pid)
                            && !ids.roms.iter().any(|rom| (rom.0, rom.1) == (usb.vid, pid))
                        {
                            ids.roms.push((usb.vid, pid, *chip));
                        }
                    }
                    UsbState::Storage => {
                        if !ids.gadgets.contains(&(usb.vid, pid)) {
                            ids.gadgets.push((usb.vid, pid));
                        }
                    }
                    UsbState::Gadget => {}
                }
            }
        }
        ids
    }

    #[must_use]
    pub fn embedded() -> Self {
        Self::from_catalog(atlas_catalog::embedded())
    }

    #[must_use]
    pub fn rom_for(&self, vendor: u16, product: u16) -> Option<(u16, u16, Chip)> {
        self.roms
            .iter()
            .copied()
            .find(|rom| (rom.0, rom.1) == (vendor, product))
    }
}
