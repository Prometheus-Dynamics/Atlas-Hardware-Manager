//! The simulated board that flashes the storage-gadget way: a Raspberry Pi boot ROM on its own simulated
//! USB bus, behind the real boot ROM driver (`atlas-rpi`). What runs on a flash is the product's code
//! (`atlas-gadget-flash`'s seams in the flash flow, and `atlas-disk`'s write and whole read-back on the
//! simulated disks); what is simulated is the board: taking the boot files, its storage gadget showing up
//! as a disk on the boot ROM's port, and coming back running the slot after its restart.
//!
//! A test changes the board with `sim.gadget`: plug it in, spoil the next read-backs, keep it from coming
//! back after its restart.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use async_trait::async_trait;
use atlas_disk::{Acknowledgement, Disk};
use atlas_flash_flow::{Loaded, Say, StepError, Target};
use atlas_gadget_flash::{Gadget, GadgetHost, Medium};
use atlas_rpi::{BootRom, RpiConfig, RpiDriver};
use atlas_rpiboot::{BootFiles, BootSettings, Chip};
use atlas_usb::sim::SimBus;
use atlas_usb::{DeviceSummary, UsbId};
use sha2::{Digest, Sha256};

use super::{SimDisks, SimPlatform};

/// The port the simulated boot ROM is on.
pub const PORT: &str = "1-4";
/// Its serial; the storage gadget's serial ends in it.
pub const SERIAL: &str = "SIMRPI2712A1";
/// The USB id it shows while it waits (BCM2712's), a fixture of the simulated world.
const USB: UsbId = UsbId {
    vendor: 0x0a5c,
    product: 0x2712,
};
/// The kernel's name for the storage gadget's disk.
const GADGET_NAME: &str = "sdg";
/// The gadget disk's size: a small eMMC, more than the sample image.
const GADGET_BYTES: u64 = 8_000_000_000;

/// The device key the driver gives the simulated board.
#[must_use]
pub fn key() -> String {
    format!("{}:{SERIAL}", atlas_rpi::FAMILY)
}

/// The simulated board and its faults.
#[derive(Debug)]
pub struct SimGadgets {
    bus: Arc<SimBus>,
    disks: Arc<SimDisks>,
    /// Read-backs still to come out wrong.
    spoil: AtomicU32,
    /// While set, the board does not come back after its restart.
    stays_down: AtomicBool,
    /// Set once the board was restarted into its storage.
    restarted: AtomicBool,
}

impl SimGadgets {
    #[must_use]
    pub fn new(disks: Arc<SimDisks>) -> Arc<Self> {
        Arc::new(Self {
            bus: Arc::new(SimBus::new()),
            disks,
            spoil: AtomicU32::new(0),
            stays_down: AtomicBool::new(false),
            restarted: AtomicBool::new(false),
        })
    }

    /// The real boot ROM driver on the simulated bus. Its boot files are never sent: the simulated
    /// board takes them in [`GadgetHost::boot`].
    #[must_use]
    pub fn driver(&self) -> RpiDriver {
        RpiDriver::new(
            self.bus.clone(),
            RpiConfig {
                boot_roms: vec![BootRom {
                    usb: USB,
                    chip: Chip::Bcm2712,
                    model: "Raspberry Pi 5".into(),
                }],
                settings: BootSettings::default(),
                flasher: Some(Arc::new(BootFiles::in_memory(
                    Vec::<(String, Vec<u8>)>::new(),
                ))),
            },
        )
    }

    /// Plugs the board in, in its boot ROM, as a fresh one; or takes it out.
    pub fn plug(&self, plugged: bool) {
        self.bus.detach(PORT);
        self.unlist_gadget();
        self.restarted.store(false, Ordering::Relaxed);
        if plugged {
            self.bus
                .attach(DeviceSummary::new(PORT, USB.vendor, USB.product).with_serial(SERIAL));
        }
    }

    /// The next `count` read-backs come out wrong.
    pub fn spoil(&self, count: u32) {
        self.spoil.store(count, Ordering::Relaxed);
    }

    /// The board stays down after its restart, or comes back.
    pub fn stay_down(&self, down: bool) {
        self.stays_down.store(down, Ordering::Relaxed);
    }

    fn unlist_gadget(&self) {
        self.disks
            .disks
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|disk| disk.name != GADGET_NAME);
    }

    fn gadget_disk(&self) -> Option<Disk> {
        self.disks
            .disks
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .find(|disk| disk.name == GADGET_NAME)
            .cloned()
    }

    fn backing(&self, disk: &Disk) -> Option<PathBuf> {
        super::backing_of(&self.disks, disk)
    }
}

#[async_trait]
impl GadgetHost for SimGadgets {
    fn family(&self) -> &str {
        atlas_rpi::FAMILY
    }

    fn label(&self) -> &str {
        "Raspberry Pi USB boot"
    }

    async fn boot(&self, target: &Target, say: &Say<'_>) -> Result<Option<Loaded>, StepError> {
        if self.gadget_disk().is_some() {
            return Ok(None);
        }
        say(format!(
            "boot: the simulated board on USB {} takes the boot files",
            target.port
        ));
        // The board leaves its boot ROM and comes up as its storage gadget on the same port.
        self.bus.detach(PORT);
        self.disks
            .disks
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(Disk {
                path: format!("/dev/{GADGET_NAME}").into(),
                name: GADGET_NAME.into(),
                size_bytes: GADGET_BYTES,
                vendor: None,
                model: Some("Atlas storage gadget".into()),
                serial: Some(format!("ATLAS-{SERIAL}")),
                removable: true,
                usb: true,
                usb_port: Some(PORT.into()),
                bus: None,
                system: false,
                mount_points: Vec::new(),
            });
        Ok(Some(Loaded {
            words: "the boot ROM took the boot files; the board starts its storage gadget".into(),
            facts: vec![("Boot files".into(), "the storage gadget's".into())],
        }))
    }

    async fn gadget(&self, target: &Target) -> Result<Option<Gadget>, StepError> {
        let serial = target.key.split_once(':').map_or("", |(_, serial)| serial);
        Ok(self
            .gadget_disk()
            .filter(|disk| {
                disk.usb_port.as_deref() == Some(target.port.as_str())
                    && disk
                        .serial
                        .as_deref()
                        .is_some_and(|found| found.ends_with(serial))
            })
            .map(|disk| Gadget {
                name: disk.name.clone(),
                node: disk.path.clone(),
                port: target.port.clone(),
                serial: disk.serial.clone().unwrap_or_default(),
                size_bytes: disk.size_bytes,
                removable: disk.removable,
            }))
    }

    fn medium(&self, gadget: &Gadget) -> Result<Medium, StepError> {
        let disk = self
            .gadget_disk()
            .filter(|disk| disk.path == gadget.node)
            .ok_or_else(|| StepError::Again(format!("{} is gone", gadget.node.display())))?;
        Ok(Medium {
            platform: Arc::new(SimPlatform(self.disks.clone())),
            disk,
            acknowledgement: Acknowledgement::Given,
        })
    }

    fn read_back(&self, gadget: &Gadget, len: u64) -> Result<String, String> {
        use std::io::Read;
        let disk = self
            .gadget_disk()
            .filter(|disk| disk.path == gadget.node)
            .ok_or_else(|| format!("{} is gone", gadget.node.display()))?;
        let path = self
            .backing(&disk)
            .ok_or("the simulated gadget has nowhere to keep its bytes")?;
        let mut file = std::fs::File::open(&path).map_err(|error| error.to_string())?;
        let mut hash = Sha256::new();
        let mut left = len;
        let mut buf = vec![0u8; 1 << 16];
        while left > 0 {
            let want = usize::try_from(left.min(buf.len() as u64)).unwrap_or(buf.len());
            file.read_exact(&mut buf[..want])
                .map_err(|error| error.to_string())?;
            hash.update(&buf[..want]);
            left -= want as u64;
        }
        // A spoiled read-back: the board's storage handed back other bytes than were written.
        if self
            .spoil
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_sub(1))
            .is_ok()
        {
            hash.update(b"spoiled");
        }
        Ok(hash
            .finalize()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect())
    }

    async fn restart(&self, gadget: &Gadget, say: &Say<'_>) -> Result<(), StepError> {
        say(format!(
            "boot: the simulated board on USB {} restarts into its storage",
            gadget.port
        ));
        self.unlist_gadget();
        self.restarted.store(true, Ordering::Relaxed);
        Ok(())
    }

    async fn running(&self, _target: &Target, slot: &str) -> Result<Option<String>, StepError> {
        let restarted = self.restarted.load(Ordering::Relaxed);
        Ok((restarted && !self.stays_down.load(Ordering::Relaxed))
            .then(|| format!("the board answers running {slot}")))
    }
}
