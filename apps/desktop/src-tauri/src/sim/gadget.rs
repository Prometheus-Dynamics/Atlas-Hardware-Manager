//! The simulated board that flashes the storage-gadget way: a Raspberry Pi boot ROM on its own simulated
//! USB bus, behind the real boot ROM driver (`atlas-rpi`). What runs on a flash is the product's code
//! (`atlas-gadget-flash`'s seams in the flash flow, and `atlas-disk`'s write and whole read-back on the
//! simulated disks); what is simulated is the board: taking the boot files, its storage gadget showing up
//! as a disk on the boot ROM's port, and coming back running the slot after its restart.
//!
//! A test changes the board with `sim.gadget`: plug it in, spoil the next read-backs, keep it from coming
//! back after its restart.

use std::io::Read;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use atlas_disk::{Acknowledgement, Disk};
use atlas_files::PushSource;
use atlas_first_flash::{
    BridgeFlash, Bytes, CallError, FLASH_STATES, FLASHER_STATE, FlasherBoard, INDICATOR_SET,
    INDICATOR_STATES, REBOOT, VERIFY, is_flasher_of,
};
use atlas_flash_flow::{FirstFlash, Flasher, Loaded, Loader, Say, SlotWatch, StepError, Target};
use atlas_gadget_flash::{Gadget, GadgetFlash, GadgetHost, Medium};
use atlas_rpi::{BootRom, RpiConfig, RpiDriver};
use atlas_rpiboot::{BootFiles, BootSettings, Chip};
use atlas_usb::sim::SimBus;
use atlas_usb::{DeviceSummary, UsbId};
use sha2::{Digest, Sha256};

use super::{SimDisks, SimPlatform};
use crate::flash::{BootRom as FlowBootRom, FlashContext, Seams};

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
    /// Read-backs / verifies still to come out wrong.
    spoil: AtomicU32,
    /// While set, the board does not come back after its restart.
    stays_down: AtomicBool,
    /// Keep a real partial byte report visible until the simulated board continues.
    hold_phase: tokio::sync::watch::Sender<String>,
    /// Set once the board was restarted into its storage.
    restarted: AtomicBool,
    /// When set, the simulated Raspberry Pi flashes through the Lemnos RAM flasher (`BridgeFlash`,
    /// `system.flash/1`, D6) instead of the storage gadget.
    lemnos: AtomicBool,
    /// Set once the simulated Lemnos RAM flasher has booted.
    lemnos_up: AtomicBool,
    /// Optional mismatched serial reported by the simulated Lemnos flasher node (to prove
    /// `is_flasher_of` refuses another board at step 4).
    wrong_serial: Mutex<Option<String>>,
}

impl SimGadgets {
    #[must_use]
    pub fn new(disks: Arc<SimDisks>) -> Arc<Self> {
        Arc::new(Self {
            bus: Arc::new(SimBus::new()),
            disks,
            spoil: AtomicU32::new(0),
            stays_down: AtomicBool::new(false),
            hold_phase: tokio::sync::watch::Sender::new(String::new()),
            restarted: AtomicBool::new(false),
            lemnos: AtomicBool::new(false),
            lemnos_up: AtomicBool::new(false),
            wrong_serial: Mutex::new(None),
        })
    }

    /// The real boot ROM driver on the simulated bus. Its boot files are never sent: the simulated
    /// board takes them in [`GadgetHost::boot`] or the simulated Lemnos loader.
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

    /// A second boot ROM with the same USB ID on the neighbouring port.
    pub fn sibling(&self, present: bool) {
        self.bus.detach("1-5");
        if present {
            self.bus.attach(
                DeviceSummary::new("1-5", USB.vendor, USB.product).with_serial("SIMRPI2712B2"),
            );
        }
    }

    /// Plugs the board in, in its boot ROM, as a fresh one; or takes it out.
    pub fn plug(&self, plugged: bool) {
        self.bus.detach(PORT);
        self.unlist_gadget();
        self.restarted.store(false, Ordering::Relaxed);
        self.lemnos_up.store(false, Ordering::Relaxed);
        *self.wrong_serial.lock().unwrap_or_else(|e| e.into_inner()) = None;
        if plugged {
            self.bus
                .attach(DeviceSummary::new(PORT, USB.vendor, USB.product).with_serial(SERIAL));
        }
    }

    /// Switches between the storage-gadget path (`false`, default) and the D6 Lemnos RAM flasher
    /// path (`true`, `atlas-first-flash` / `system.flash/1`).
    pub fn set_lemnos(&self, on: bool) {
        self.lemnos.store(on, Ordering::Relaxed);
    }

    /// Makes the simulated Lemnos flasher node advertise a different board's serial (or clears it).
    pub fn set_wrong_serial(&self, serial: Option<String>) {
        *self.wrong_serial.lock().unwrap_or_else(|e| e.into_inner()) = serial;
    }

    /// The next `count` read-backs (or `system.flash.verify` calls) come out wrong.
    pub fn spoil(&self, count: u32) {
        self.spoil.store(count, Ordering::Relaxed);
    }

    /// The board stays down after its restart, or comes back.
    pub fn stay_down(&self, down: bool) {
        self.stays_down.store(down, Ordering::Relaxed);
    }

    pub fn hold_phase(&self, phase: String) {
        self.hold_phase.send_replace(phase);
    }

    async fn wait_for_release(&self, phase: &str) {
        let mut hold = self.hold_phase.subscribe();
        let _ = hold.wait_for(|current| current != phase).await;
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
        "USB boot ROM"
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

/// The simulated Raspberry Pi boot ROM seam: serves either the storage-gadget path (default) or
/// the D6 Lemnos RAM flasher path (`atlas-first-flash` / `BridgeFlash` / `system.flash/1`),
/// selected by [`SimGadgets::set_lemnos`].
#[derive(Debug)]
pub struct SimRpiRom {
    gadgets: Arc<SimGadgets>,
    wait: Duration,
    look: Duration,
}

impl SimRpiRom {
    #[must_use]
    pub fn new(gadgets: Arc<SimGadgets>, wait: Duration, look: Duration) -> Self {
        Self {
            gadgets,
            wait,
            look,
        }
    }
}

impl FlowBootRom for SimRpiRom {
    fn family(&self) -> &str {
        atlas_rpi::FAMILY
    }

    fn label(&self) -> &str {
        "USB boot ROM"
    }

    fn loader(&self) -> String {
        if self.gadgets.lemnos.load(Ordering::Relaxed) {
            "the Lemnos RAM flasher boot set, over the board's USB boot ROM".into()
        } else {
            "the storage gadget's boot files, over the board's USB boot ROM".into()
        }
    }

    fn flasher(&self) -> Option<String> {
        Some(if self.gadgets.lemnos.load(Ordering::Relaxed) {
            "Lemnos system.flash/1 over Orion: the image is streamed, written and verified on the board".into()
        } else {
            "the storage gadget: the image is written to the board's disk over USB and read back whole".into()
        })
    }

    fn note(&self) -> Option<String> {
        self.gadgets.lemnos.load(Ordering::Relaxed).then(|| {
            "The flash starts the Lemnos RAM flasher, streams the image to system.flash/1 over Orion and verifies it on the board, then restarts the board and waits for it to run the new slot.".into()
        })
    }

    fn seams(self: Arc<Self>, _device: &atlas_types::Identity, _ctx: &FlashContext) -> Seams {
        if self.gadgets.lemnos.load(Ordering::Relaxed) {
            Seams {
                loader: Arc::new(SimLemnosLoader(Arc::clone(&self.gadgets))),
                flasher: Arc::new(SimLemnosFlasher(Arc::clone(&self.gadgets))),
                watch: Arc::new(SimLemnosWatch {
                    gadgets: Arc::clone(&self.gadgets),
                    wait: self.wait,
                    look: self.look,
                    since: OnceLock::new(),
                }),
            }
        } else {
            let flash = GadgetFlash::with_wait(Arc::clone(&self.gadgets), self.wait, self.look);
            Seams {
                loader: flash.clone(),
                flasher: flash.clone(),
                watch: flash,
            }
        }
    }
}

/// Step 3 for the simulated D6 Lemnos RAM flasher: takes the boot set and leaves USB boot ROM.
struct SimLemnosLoader(Arc<SimGadgets>);

#[async_trait]
impl Loader for SimLemnosLoader {
    async fn returned(&self, target: &Target) -> bool {
        self.0.bus.peer(&target.port).is_some()
    }

    fn family(&self) -> &str {
        atlas_rpi::FAMILY
    }

    fn label(&self) -> &str {
        "USB boot ROM"
    }

    async fn load(&self, target: &Target, say: &Say<'_>) -> Result<Loaded, StepError> {
        if target.port != PORT || target.key != key() {
            return Err(StepError::Refused(
                "The selected USB port is not the test target".into(),
            ));
        }
        if self.0.lemnos_up.load(Ordering::Relaxed) {
            return Ok(Loaded {
                words: "the Lemnos RAM flasher is already running".into(),
                facts: vec![("Boot files".into(), "Lemnos RAM flasher".into())],
            });
        }
        say(format!(
            "boot: the simulated board on USB {} takes the Lemnos RAM flasher boot set",
            target.port
        ));
        self.0.wait_for_release("startup").await;
        self.0.bus.detach(PORT);
        self.0.lemnos_up.store(true, Ordering::Relaxed);
        Ok(Loaded {
            words: "the boot ROM took the boot set; the board starts the Lemnos RAM flasher".into(),
            facts: vec![("Boot files".into(), "Lemnos RAM flasher".into())],
        })
    }
}

/// Step 4 for the simulated D6 Lemnos RAM flasher: verifies identity and state through the real
/// [`is_flasher_of`] check and hands back a real [`BridgeFlash`].
struct SimLemnosFlasher(Arc<SimGadgets>);

#[async_trait]
impl Flasher for SimLemnosFlasher {
    async fn find(&self, target: &Target, say: &Say<'_>) -> Result<Arc<dyn FirstFlash>, StepError> {
        if *self.0.hold_phase.borrow() == "connect" {
            return Err(StepError::Again(format!(
                "USB {} has no network interface yet.",
                target.port
            )));
        }
        if !self.0.lemnos_up.load(Ordering::Relaxed) {
            return Err(StepError::Again(
                "no flasher answers yet: waiting for the RAM flasher".into(),
            ));
        }
        let reported = self
            .0
            .wrong_serial
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
            .unwrap_or_else(|| SERIAL.to_owned());
        // The simulated board is always of the kind the image is for.
        is_flasher_of(
            Some(FLASHER_STATE),
            Some(&reported),
            Some(&target.board),
            target,
        )?;
        say(format!(
            "the flasher of board {} answers over Orion (state={FLASHER_STATE})",
            target.key
        ));
        Ok(Arc::new(BridgeFlash::new(SimLemnosBoard {
            gadgets: Arc::clone(&self.0),
            manifest: Mutex::new(None),
            written: AtomicU64::new(0),
        })))
    }
}

#[derive(Clone, Debug)]
struct SimManifest {
    raw_size: u64,
    sha256: String,
    format: String,
    signed: bool,
}

/// Simulated Lemnos `system.flash/1` + `indicator/1` + `system.reboot/1` board side, driven by the
/// real [`BridgeFlash`].
struct SimLemnosBoard {
    gadgets: Arc<SimGadgets>,
    manifest: Mutex<Option<SimManifest>>,
    written: AtomicU64,
}

#[async_trait]
impl FlasherBoard for SimLemnosBoard {
    async fn push(
        &self,
        destination: &str,
        mut source: Box<dyn PushSource>,
        progress: &Bytes<'_>,
        _say: &Say<'_>,
    ) -> Result<String, StepError> {
        let total = source
            .seek(std::io::SeekFrom::End(0))
            .map_err(|error| StepError::Refused(error.to_string()))?;
        source
            .seek(std::io::SeekFrom::Start(0))
            .map_err(|error| StepError::Refused(error.to_string()))?;
        let mut buf = vec![0u8; 32 * 1024];
        let mut done = 0u64;
        if destination.ends_with(".json") {
            let mut raw = Vec::new();
            source
                .read_to_end(&mut raw)
                .map_err(|error| StepError::Refused(error.to_string()))?;
            let value: serde_json::Value = serde_json::from_slice(&raw)
                .map_err(|error| StepError::Refused(format!("invalid flash manifest: {error}")))?;
            let raw_size = value["image"]["size"]
                .as_u64()
                .ok_or_else(|| StepError::Refused("manifest missing image.size".into()))?;
            let sha256 = value["image"]["sha256"]
                .as_str()
                .ok_or_else(|| StepError::Refused("manifest missing image.sha256".into()))?
                .to_owned();
            let format = value["format"].as_str().unwrap_or("raw").to_owned();
            let signed = value.get("signature").is_some_and(|v| !v.is_null());
            *self.manifest.lock().unwrap_or_else(|e| e.into_inner()) = Some(SimManifest {
                raw_size,
                sha256,
                format,
                signed,
            });
            progress(total, total);
            return Ok(String::new());
        }
        let manifest = self
            .manifest
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
            .ok_or_else(|| StepError::Refused("no manifest was pushed before the image".into()))?;
        let mut hash = Sha256::new();
        loop {
            let count = source
                .read(&mut buf)
                .map_err(|error| StepError::Refused(error.to_string()))?;
            if count == 0 {
                break;
            }
            hash.update(&buf[..count]);
            done += count as u64;
            progress(done, total);
            if done < total && done >= total / 2 {
                self.gadgets.wait_for_release("writing").await;
            }
        }
        if manifest.format == "raw" {
            let got_sha: String = hash
                .finalize()
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect();
            if done != manifest.raw_size || got_sha != manifest.sha256 {
                return Err(StepError::Refused(format!(
                    "streamed image mismatch: got {done} bytes ({got_sha}), manifest says {} ({})",
                    manifest.raw_size, manifest.sha256
                )));
            }
        }
        self.written.store(manifest.raw_size, Ordering::Relaxed);
        let outcome = if manifest.signed { 0 } else { 1 };
        Ok(format!("raw_bytes={} outcome={outcome}", manifest.raw_size))
    }

    async fn call(
        &self,
        name: &str,
        _words: &[&str],
        _job: bool,
        progress: &Bytes<'_>,
    ) -> Result<Vec<u8>, CallError> {
        match name {
            INDICATOR_STATES => Ok(FLASH_STATES.join(",").into_bytes()),
            INDICATOR_SET => Ok(Vec::new()),
            VERIFY => {
                let written = self.written.load(Ordering::Relaxed);
                progress(written / 2, written);
                self.gadgets.wait_for_release("verifying").await;
                progress(written, written);
                if self
                    .gadgets
                    .spoil
                    .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_sub(1))
                    .is_ok()
                {
                    return Ok(b"raw_bytes=0".to_vec());
                }
                Ok(format!("raw_bytes={written}").into_bytes())
            }
            REBOOT => {
                self.gadgets.lemnos_up.store(false, Ordering::Relaxed);
                self.gadgets.restarted.store(true, Ordering::Relaxed);
                Ok(Vec::new())
            }
            other => Err(CallError::Refused(format!(
                "unknown flasher action {other}"
            ))),
        }
    }
}

/// Step 6 for the simulated D6 Lemnos RAM flasher: waits for the restarted board to report the
/// newly flashed slot.
struct SimLemnosWatch {
    gadgets: Arc<SimGadgets>,
    wait: Duration,
    look: Duration,
    since: OnceLock<Instant>,
}

#[async_trait]
impl SlotWatch for SimLemnosWatch {
    async fn booted(
        &self,
        _target: &Target,
        slot: &str,
        _say: &Say<'_>,
    ) -> Result<String, StepError> {
        let since = *self.since.get_or_init(Instant::now);
        let deadline = Instant::now() + self.wait;
        loop {
            if self.gadgets.restarted.load(Ordering::Relaxed)
                && !self.gadgets.stays_down.load(Ordering::Relaxed)
            {
                return Ok(format!("the board answers running {slot}"));
            }
            if Instant::now() >= deadline {
                return Err(StepError::Again(format!(
                    "the board has not come back running {slot}: {} s since its restart",
                    since.elapsed().as_secs()
                )));
            }
            tokio::time::sleep(self.look).await;
        }
    }
}
