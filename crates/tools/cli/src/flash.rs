//! `atlas flash`: a board in its USB boot ROM, flashed end to end by the logged-in user.
//!
//! 1. The board: a boot ROM found by its serial, or a storage gadget already up (its serial, or its by-id link).
//! 2. The boot: the boot ROM gets the storage gadget's boot files (Atlas's own rpiboot), and the gadget's disk is
//!    waited for on the same USB port with a serial ending in the boot ROM's. Any other disk is refused.
//! 3. The write: the shared disk pipeline (atlas-disk: each segment written, flushed and read back), on the gadget's
//!    node opened by this user. The access is Atlas's udev rule (61-atlas-flash.rules): no root, no sudo.
//! 4. The read-back: the whole written range read again from the medium and hashed; it must equal the image's
//!    decoded SHA-256 (and `--sha256` when given).
//! 5. The restart: `sync` and `reboot -f` typed into the gadget's own console, so the board starts its new image.
//!
//! `--backup-data` is the read-only mode: the same steps 1 and 2, then the disk opened read-only, the data partition
//! found by its ext4 label, and one directory copied out with e2fsprogs' `debugfs -c` (read-only, catastrophic mode:
//! no journal replay, nothing written), each file with its SHA-256. Nothing is ever opened for writing.

use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{FileExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use atlas_disk::{Disk, DiskError, DiskSource, Guard, Platform, Proof, RawDisk};
use atlas_flash_flow::{
    Control, Flow, FlowEnd, FlowView, ImagePlan, Loaded, Say, StepError, StepState, Stream, Target,
};
use atlas_gadget_flash::{Gadget, GadgetFlash, GadgetHost, Medium};
use atlas_rpiboot::{BootEvent, BootSettings, boot_device};
use atlas_usb::{DeviceSummary, UsbBus, UsbError, UsbId};
use sha2::{Digest, Sha256};

use crate::ids::Ids;
use crate::sysfs::{self, GadgetDisk, Host};
use crate::usbboot::Source;

/// What the access failure says, wherever it is met: the one fix.
pub const ACCESS_FIX: &str = "Atlas's udev rule (/usr/lib/udev/rules.d/61-atlas-flash.rules) gives the logged-in user \
     the board's boot ROM and its storage gadget's disk; install or reinstall the Atlas package, then plug the board in \
     again";

/// How the command was asked.
#[derive(Clone, Debug)]
pub struct Options {
    /// The image to write (`.img`, `.img.xz`). `None` in the backup mode.
    pub image: Option<PathBuf>,
    /// The board: its boot ROM's serial, or a storage gadget's by-id link or name.
    pub board: String,
    /// The SHA-256 of the decoded image, which the read-back must equal.
    pub sha256: Option<String>,
    /// The storage gadget's boot files: a folder with `2712/bootcode5.bin`, `boot.img` and `config.txt`, or the
    /// pinned set fetched on first use (crate::usbboot).
    pub boot_files: Source,
    /// Restart the board into its new image after the write.
    pub restart: bool,
    /// The read-only mode: copy `path` (inside the data filesystem) to `dest`.
    pub backup: Option<Backup>,
    pub gadget_timeout: Duration,
}

#[derive(Clone, Debug)]
pub struct Backup {
    pub dest: PathBuf,
    /// The path in the data filesystem, as the board sees it under /data (`/data/app/stereo`, `app/stereo`; `/data`
    /// or `/` for all of it).
    pub path: String,
    /// The data filesystem's label, when no partition number is given.
    pub label: String,
    /// The data partition's number (`7` for p7), in place of the label.
    pub part: Option<usize>,
}

/// What a run ended with, for `--json`.
#[derive(Clone, Debug, Default)]
pub struct Outcome {
    pub disk: String,
    pub port: String,
    pub gadget_serial: String,
    pub bytes: u64,
    pub sha256: String,
    pub read_back_sha256: String,
    pub restarted: Option<String>,
    pub backup_files: usize,
    pub backup_manifest: Option<PathBuf>,
}

/// Where the board is.
enum Found {
    Rom {
        device: DeviceSummary,
        usb: UsbId,
        chip: atlas_rpiboot::Chip,
    },
    Gadget(GadgetDisk),
}

fn is_by_id(board: &str) -> bool {
    board.contains('/') || board.starts_with("usb-")
}

async fn find(host: &Host, bus: &dyn UsbBus, ids: &Ids, board: &str) -> Result<Found, String> {
    if is_by_id(board) {
        return sysfs::by_id(host, &ids.gadgets, board).map(Found::Gadget);
    }
    let serial = board.to_ascii_lowercase();
    let devices = bus.devices().await.map_err(usb_message)?;
    let roms: Vec<_> = devices
        .iter()
        .filter_map(|device| {
            let rom = ids.rom_for(device.vendor, device.product)?;
            Some((device, rom))
        })
        .collect();
    if let Some((device, rom)) = roms.iter().find(|(device, _)| {
        device.serial.as_deref().map(str::to_ascii_lowercase) == Some(serial.clone())
    }) {
        return Ok(Found::Rom {
            device: (*device).clone(),
            usb: UsbId {
                vendor: rom.0,
                product: rom.1,
            },
            chip: rom.2,
        });
    }
    if let Some(disk) = sysfs::for_board(host, &ids.gadgets, None, &serial)? {
        return Ok(Found::Gadget(disk));
    }
    let seen: Vec<String> = roms
        .iter()
        .map(|(device, _)| {
            format!(
                "{} on {}",
                device.serial.as_deref().unwrap_or("(no serial)"),
                device.location
            )
        })
        .collect();
    Err(format!(
        "no board {board}: no boot ROM with that serial and no storage gadget whose serial ends with it ({}). Put the board in USB boot: hold its boot button while plugging its USB-C into this computer, then release it",
        if seen.is_empty() {
            "no boot ROM is on USB".to_string()
        } else {
            format!("boot ROMs on USB: {}", seen.join(", "))
        }
    ))
}

fn usb_message(error: UsbError) -> String {
    match error {
        UsbError::Access { message, .. } => format!("{message}: {ACCESS_FIX}"),
        other => other.to_string(),
    }
}

/// Why a boot ROM was not booted: its boot files could not be had (that waits for the person), or the USB boot did
/// not finish (that can change by itself).
enum BootError {
    Files(String),
    Usb(String),
}

/// Boots the board's boot ROM `device` with the storage gadget's boot files: the files opened (fetched on first use),
/// then Atlas's rpiboot, each file it sent said.
async fn boot_rom(
    bus: &dyn UsbBus,
    device: &DeviceSummary,
    usb: UsbId,
    chip: atlas_rpiboot::Chip,
    options: &Options,
    say: &mut (dyn FnMut(String) + Send),
) -> Result<(), BootError> {
    let serial = device.serial.clone().unwrap_or_default();
    say(format!(
        "board: {} boot ROM on USB {} (serial {serial}): booting the storage gadget from {}",
        chip.label(),
        device.location,
        options.boot_files.describe()
    ));
    let files = options
        .boot_files
        .open(&crate::usbboot::Https, say)
        .await
        .map_err(BootError::Files)?;
    let events = std::sync::Mutex::new(Vec::<String>::new());
    let on_event = |event: BootEvent| {
        if let BootEvent::FileSent { name, bytes } = &event {
            events
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .push(format!("sent {name} ({bytes} B)"));
        }
    };
    boot_device(
        bus,
        &device.location,
        usb,
        chip,
        &files,
        &BootSettings::default(),
        &on_event,
        &|| false,
    )
    .await
    .map_err(|error| {
        BootError::Usb(match error {
            atlas_rpiboot::RpiBootError::Usb(usb) => usb_message(usb),
            other => format!("the USB boot did not finish: {other}"),
        })
    })?;
    for line in events
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .drain(..)
    {
        say(format!("boot: {line}"));
    }
    Ok(())
}

/// Steps 1 and 2: the board's storage gadget disk, booting the boot ROM first when the board is in it.
pub async fn gadget(
    host: &Host,
    bus: &dyn UsbBus,
    ids: &Ids,
    options: &Options,
    say: &mut (dyn FnMut(String) + Send),
) -> Result<GadgetDisk, String> {
    match find(host, bus, ids, &options.board).await? {
        Found::Gadget(disk) => {
            say(format!(
                "board: storage gadget {} on USB {} (serial {}), already up",
                disk.name, disk.port, disk.serial
            ));
            Ok(disk)
        }
        Found::Rom { device, usb, chip } => {
            let serial = device.serial.clone().unwrap_or_default();
            boot_rom(bus, &device, usb, chip, options, say)
                .await
                .map_err(|error| match error {
                    BootError::Files(words) | BootError::Usb(words) => words,
                })?;
            say(format!(
                "boot: done; waiting up to {} s for the storage gadget on USB {}",
                options.gadget_timeout.as_secs(),
                device.location
            ));
            let started = Instant::now();
            loop {
                if let Some(disk) =
                    sysfs::for_board(host, &ids.gadgets, Some(&device.location), &serial)?
                    && disk.size_bytes > 0
                {
                    say(format!(
                        "board: storage gadget {} on USB {} (serial {}), {} bytes, after {} s",
                        disk.name,
                        disk.port,
                        disk.serial,
                        disk.size_bytes,
                        started.elapsed().as_secs()
                    ));
                    return Ok(disk);
                }
                if started.elapsed() >= options.gadget_timeout {
                    return Err(format!(
                        "the board took the boot files but no storage gadget with a serial ending in {serial} came up on USB {} within {} s",
                        device.location,
                        options.gadget_timeout.as_secs()
                    ));
                }
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
        }
    }
}

/// Opens the gadget's node with `write` rights or read-only, naming the one fix when this user may not.
fn open_node(disk: &GadgetDisk, write: bool) -> Result<File, String> {
    let mut options = OpenOptions::new();
    options.read(true).write(write);
    if write {
        options.custom_flags(nix::libc::O_EXCL);
    }
    options.open(&disk.node).map_err(|error| {
        if error.kind() == io::ErrorKind::PermissionDenied {
            format!(
                "no permission to open {} {} as this user: {ACCESS_FIX}",
                disk.node.display(),
                if write { "for writing" } else { "for reading" }
            )
        } else {
            format!("{}: {error}", disk.node.display())
        }
    })
}

/// The gadget's disk as the shared disk pipeline sees it.
struct GadgetPlatform {
    host: Host,
    disk: GadgetDisk,
}

impl GadgetPlatform {
    fn as_disk(&self) -> Result<Disk, DiskError> {
        let now = sysfs::read_disk(&self.host, &self.disk.name)
            .filter(|now| now.port == self.disk.port && now.serial == self.disk.serial)
            .ok_or_else(|| DiskError::NotFound(self.disk.node.display().to_string()))?;
        Ok(Disk {
            path: now.node.clone(),
            name: now.name.clone(),
            size_bytes: now.size_bytes,
            vendor: None,
            model: None,
            serial: Some(now.serial.clone()),
            removable: now.removable,
            usb: true,
            usb_port: Some(now.port.clone()),
            system: false,
            mount_points: sysfs::mounts(&self.host, &now),
        })
    }
}

impl DiskSource for GadgetPlatform {
    fn disks(&self) -> Result<Vec<Disk>, DiskError> {
        Ok(vec![self.as_disk()?])
    }
}

impl Platform for GadgetPlatform {
    fn name(&self) -> &'static str {
        "Linux (storage gadget)"
    }

    fn proof(&self) -> Proof {
        atlas_disk::LINUX_PROOF
    }

    fn prepare(&self, disk: &Disk) -> Result<Guard, DiskError> {
        // Unmounting needs root. The udev rule keeps udisks off the gadget, so nothing mounts it by itself; a mount
        // someone made is theirs to take off.
        if !disk.mount_points.is_empty() {
            return Err(DiskError::Busy(
                disk.name.clone(),
                format!(
                    "mounted at {}; unmount it first (nothing was written)",
                    disk.mount_points.join(", ")
                ),
            ));
        }
        Ok(Box::new(()))
    }

    fn open(&self, disk: &Disk) -> Result<Box<dyn RawDisk>, DiskError> {
        open_node(&self.disk, true)
            .map(|file| Box::new(file) as Box<dyn RawDisk>)
            .map_err(|message| DiskError::Busy(disk.name.clone(), message))
    }

    fn finish(&self, disk: &Disk, mut raw: Box<dyn RawDisk>) -> Result<(), DiskError> {
        raw.sync()
            .map_err(|error| DiskError::Finish(format!("{}: {error}", disk.path.display())))
    }
}

/// The SHA-256 of the first `len` bytes of the node, read from the medium (the cached pages dropped first).
pub fn read_back(disk: &GadgetDisk, len: u64) -> Result<String, String> {
    let file = open_node(disk, false)?;
    let _ = nix::fcntl::posix_fadvise(
        &file,
        0,
        0,
        nix::fcntl::PosixFadviseAdvice::POSIX_FADV_DONTNEED,
    );
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 4 << 20];
    let mut done = 0u64;
    while done < len {
        let want = usize::try_from((len - done).min(buffer.len() as u64)).unwrap_or(buffer.len());
        file.read_exact_at(&mut buffer[..want], done)
            .map_err(|error| format!("reading {} back at {done}: {error}", disk.node.display()))?;
        hasher.update(&buffer[..want]);
        done += want as u64;
    }
    Ok(hex(&hasher.finalize()))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The gadget as the flow's seams carry it.
fn as_gadget(disk: &GadgetDisk) -> Gadget {
    Gadget {
        name: disk.name.clone(),
        node: disk.node.clone(),
        port: disk.port.clone(),
        serial: disk.serial.clone(),
        size_bytes: disk.size_bytes,
        removable: disk.removable,
    }
}

/// The message of a step's error: what `atlas flash` prints.
fn words(error: StepError) -> String {
    error.to_string()
}

/// Steps 3 to 5 on the gadget's disk: the gadget flash library's write (`atlas_gadget_flash::write_gadget`), then
/// the restart.
pub fn write(
    host: &Host,
    ids: &Ids,
    disk: &GadgetDisk,
    options: &Options,
    say: &mut dyn FnMut(String),
) -> Result<Outcome, String> {
    let image = options
        .image
        .as_deref()
        .ok_or("no image: give --image <file>")?;
    let gadgets = LinuxGadgets::new(host.clone(), ids.clone(), options.clone(), None);
    gadgets.know(disk.clone());
    let say = std::cell::RefCell::new(say);
    let written = atlas_gadget_flash::write_gadget(
        &gadgets,
        &as_gadget(disk),
        image,
        options.sha256.as_deref().unwrap_or(""),
        &|line| (say.borrow_mut())(line),
        &|_| {},
        &AtomicBool::new(false),
    )
    .map_err(words)?;
    let restarted = gadgets.restart_now(disk, &mut |line| (say.borrow_mut())(line))?;
    Ok(Outcome {
        disk: disk.node.display().to_string(),
        port: disk.port.clone(),
        gadget_serial: disk.serial.clone(),
        bytes: written.bytes,
        sha256: written.sha256,
        read_back_sha256: written.read_back,
        restarted,
        ..Outcome::default()
    })
}

// ----- through the flash flow ----------------------------------------------------------------

/// The flow's family and boot ROM words for a board `atlas flash` finds: any boot ROM in the catalog that boots a
/// storage gadget.
const FAMILY: &str = "usb-boot";
const LABEL: &str = "USB boot ROM";

/// What a run learnt, for its outcome.
#[derive(Debug, Default)]
struct Learnt {
    /// Gadget disks seen, by name.
    disks: Vec<GadgetDisk>,
    /// The ROM to boot, when the board was in it.
    rom: Option<(DeviceSummary, UsbId, atlas_rpiboot::Chip)>,
    written: Option<atlas_gadget_flash::Written>,
    restarted: Option<String>,
    restart_asked: bool,
}

/// This Linux computer as the gadget flash's host: sysfs for the gadget, Atlas's rpiboot for the boot, the udev
/// rule's access for the write, and the gadget's console for the restart.
pub struct LinuxGadgets {
    host: Host,
    ids: Ids,
    options: Options,
    bus: Option<Arc<dyn UsbBus>>,
    learnt: std::sync::Mutex<Learnt>,
}

impl std::fmt::Debug for LinuxGadgets {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LinuxGadgets")
            .field("board", &self.options.board)
            .finish_non_exhaustive()
    }
}

impl LinuxGadgets {
    #[must_use]
    pub fn new(host: Host, ids: Ids, options: Options, bus: Option<Arc<dyn UsbBus>>) -> Self {
        Self {
            host,
            ids,
            options,
            bus,
            learnt: std::sync::Mutex::new(Learnt::default()),
        }
    }

    fn learnt(&self) -> std::sync::MutexGuard<'_, Learnt> {
        self.learnt
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn know(&self, disk: GadgetDisk) {
        let mut learnt = self.learnt();
        learnt.disks.retain(|known| known.name != disk.name);
        learnt.disks.push(disk);
    }

    fn disk(&self, gadget: &Gadget) -> Result<GadgetDisk, StepError> {
        self.learnt()
            .disks
            .iter()
            .find(|disk| disk.name == gadget.name)
            .cloned()
            .ok_or_else(|| StepError::Again(format!("{} is not known here any more", gadget.name)))
    }

    /// The restart, or the words for not asking it (`--no-restart`).
    fn restart_now(
        &self,
        disk: &GadgetDisk,
        say: &mut dyn FnMut(String),
    ) -> Result<Option<String>, String> {
        if self.options.restart {
            let done = crate::console::restart_gadget(&self.host, &self.ids.gadgets, &disk.name)?;
            say(format!(
                "restart: typed sync and reboot -f into {done}; the board is starting its new image"
            ));
            Ok(Some(done))
        } else {
            say(
                "restart: not asked (--no-restart); power the board off and on without its boot button"
                    .into(),
            );
            Ok(None)
        }
    }
}

#[async_trait::async_trait]
impl GadgetHost for LinuxGadgets {
    fn family(&self) -> &str {
        FAMILY
    }

    fn label(&self) -> &str {
        LABEL
    }

    async fn boot(&self, target: &Target, say: &Say<'_>) -> Result<Option<Loaded>, StepError> {
        let Some((device, usb, chip)) = self.learnt().rom.clone() else {
            return Ok(None);
        };
        let bus = self
            .bus
            .as_ref()
            .ok_or_else(|| StepError::Refused("no USB bus to boot the board on".into()))?;
        let serial = device.serial.clone().unwrap_or_default();
        boot_rom(
            bus.as_ref(),
            &device,
            usb,
            chip,
            &self.options,
            &mut |line| say(line),
        )
        .await
        .map_err(|error| match error {
            BootError::Files(words) => StepError::Refused(words),
            BootError::Usb(words) => StepError::Again(words),
        })?;
        Ok(Some(Loaded {
            words: format!(
                "{} took the storage gadget's boot files on USB {}",
                chip.label(),
                target.port
            ),
            facts: vec![("Serial".to_owned(), serial)],
        }))
    }

    async fn gadget(&self, target: &Target) -> Result<Option<Gadget>, StepError> {
        let (rom, known) = {
            let learnt = self.learnt();
            (learnt.rom.is_some(), learnt.disks.first().cloned())
        };
        if !rom {
            return Ok(known.map(|disk| as_gadget(&disk)));
        }
        let serial = target.key.split_once(':').map_or("", |(_, serial)| serial);
        let found = sysfs::for_board(&self.host, &self.ids.gadgets, Some(&target.port), serial)
            .map_err(StepError::Again)?;
        Ok(found.map(|disk| {
            let gadget = as_gadget(&disk);
            self.know(disk);
            gadget
        }))
    }

    fn medium(&self, gadget: &Gadget) -> Result<Medium, StepError> {
        let disk = self.disk(gadget)?;
        // The access, checked before anything else: the message names the fix.
        drop(open_node(&disk, true).map_err(StepError::Refused)?);
        let platform = Arc::new(GadgetPlatform {
            host: self.host.clone(),
            disk,
        });
        let chosen = platform
            .as_disk()
            .map_err(|error| StepError::Again(error.to_string()))?;
        Ok(Medium {
            platform,
            disk: chosen,
            acknowledgement: atlas_disk::host_acknowledgement(),
        })
    }

    fn read_back(&self, gadget: &Gadget, len: u64) -> Result<String, String> {
        read_back(&self.disk(gadget).map_err(words)?, len)
    }

    async fn restart(&self, gadget: &Gadget, say: &Say<'_>) -> Result<(), StepError> {
        let disk = self.disk(gadget)?;
        let mut lines = Vec::new();
        let done = self.restart_now(&disk, &mut |line| lines.push(line));
        for line in lines {
            say(line);
        }
        let done = done.map_err(StepError::Refused)?;
        let mut learnt = self.learnt();
        learnt.restart_asked = true;
        learnt.restarted = done;
        Ok(())
    }

    /// `atlas flash` ends once the restart is asked for: it does not watch the board's first boot.
    async fn running(&self, _target: &Target, _slot: &str) -> Result<Option<String>, StepError> {
        Ok(Some("atlas flash does not watch the first boot".to_owned()))
    }

    fn wrote(&self, _gadget: &Gadget, written: &atlas_gadget_flash::Written) {
        self.learnt().written = Some(written.clone());
    }
}

/// Whether a flow log line is the flow's own note of a failed try: `atlas flash` stops at the first failure and says
/// it once, as it always has, so these are not printed.
fn is_try_note(text: &str) -> bool {
    text.strip_prefix("try ")
        .and_then(|rest| rest.split_once(": "))
        .is_some_and(|(n, _)| n.chars().all(|c| c.is_ascii_digit()))
}

/// `atlas flash` with an image: the board found as before, then the flash flow on this computer's gadget host
/// (ruling A, 2026-11-30: one engine for the CLI and the app). The command behaves as it did before the flow: it
/// prints the same lines, and it stops at the first failure with its words, where the app's page would wait and try
/// again.
pub async fn flash_through_flow(
    host: &Host,
    bus: Arc<dyn UsbBus>,
    ids: &Ids,
    options: &Options,
    say: Arc<dyn Fn(String) + Send + Sync>,
) -> Result<Outcome, String> {
    let image = options
        .image
        .as_deref()
        .ok_or("no image: give --image <file>")?;
    let gadgets = Arc::new(LinuxGadgets::new(
        host.clone(),
        ids.clone(),
        options.clone(),
        Some(Arc::clone(&bus)),
    ));
    let (serial, port) = match find(host, bus.as_ref(), ids, &options.board).await? {
        Found::Gadget(disk) => {
            let found = (disk.serial.clone(), disk.port.clone());
            gadgets.know(disk);
            found
        }
        Found::Rom { device, usb, chip } => {
            let found = (
                device.serial.clone().unwrap_or_default(),
                device.location.clone(),
            );
            gadgets.learnt().rom = Some((device, usb, chip));
            found
        }
    };
    let target = Target {
        key: format!("{FAMILY}:{}", serial.to_ascii_lowercase()),
        board: String::new(),
        family: FAMILY.to_owned(),
        port,
    };
    let plan = ImagePlan {
        file: image.display().to_string(),
        board: String::new(),
        slot: String::new(),
        raw_size: 0,
        sha256: options.sha256.clone().unwrap_or_default(),
        stream: Stream::Raw,
        signature: None,
    };
    let control = Control::new();
    let failed: Arc<std::sync::Mutex<Option<String>>> = Arc::default();
    let printed = Arc::new(std::sync::Mutex::new(0usize));
    let observer = {
        let (control, failed, printed) =
            (control.clone(), Arc::clone(&failed), Arc::clone(&printed));
        move |view: &FlowView| {
            let mut done = printed
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            for line in view.log.iter().skip(*done) {
                if !is_try_note(&line.text) {
                    say(line.text.clone());
                }
            }
            *done = view.log.len();
            for step in &view.steps {
                if let StepState::Retrying { error, .. }
                | StepState::Refused { error, .. }
                | StepState::Stopped { error, .. } = &step.state
                {
                    let mut first = failed
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    if first.is_none() {
                        *first = Some(error.clone());
                        control.cancel();
                    }
                }
            }
        }
    };
    let flash = GadgetFlash::with_wait(
        Arc::clone(&gadgets),
        options.gadget_timeout,
        Duration::from_millis(500),
    );
    let flow = Flow::new(
        target,
        plan,
        flash.clone(),
        flash.clone(),
        flash,
        Arc::new(observer),
    );
    let end = flow.run(&control).await;
    if let Some(error) = failed
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .take()
    {
        return Err(error);
    }
    match end {
        FlowEnd::Booted { .. } => {}
        FlowEnd::Refused { words, .. } => return Err(words),
        FlowEnd::Cancelled { step } => return Err(format!("cancelled at {step:?}")),
    }
    let learnt = gadgets.learnt();
    let disk = learnt
        .disks
        .last()
        .cloned()
        .ok_or("no storage gadget was written")?;
    let written = learnt.written.clone().ok_or("the write did not report")?;
    Ok(Outcome {
        disk: disk.node.display().to_string(),
        port: disk.port.clone(),
        gadget_serial: disk.serial.clone(),
        bytes: written.bytes,
        sha256: written.sha256,
        read_back_sha256: written.read_back,
        restarted: learnt.restarted.clone(),
        ..Outcome::default()
    })
}

/// An MBR partition: its number as Linux counts it (1-4 primary, 5 on logical), its byte offset and length.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    pub index: usize,
    pub offset: u64,
    pub length: u64,
}

fn mbr_entries(sector: &[u8]) -> Option<Vec<(u8, u64, u64)>> {
    if sector.len() < 512 || sector[510] != 0x55 || sector[511] != 0xaa {
        return None;
    }
    Some(
        (0..4)
            .map(|index| {
                let entry = &sector[446 + index * 16..446 + (index + 1) * 16];
                let start = u64::from(u32::from_le_bytes([
                    entry[8], entry[9], entry[10], entry[11],
                ]));
                let count = u64::from(u32::from_le_bytes([
                    entry[12], entry[13], entry[14], entry[15],
                ]));
                (entry[4], start, count)
            })
            .collect(),
    )
}

fn is_extended(kind: u8) -> bool {
    matches!(kind, 0x05 | 0x0f | 0x85)
}

/// The partitions of an MBR disk: the primary ones, and the logical ones down the extended partition's chain of
/// boot records (numbered from 5, as Linux does). Reads only.
pub fn mbr_parts(read: &dyn Fn(u64, &mut [u8]) -> io::Result<()>) -> io::Result<Vec<Part>> {
    let mut sector = [0u8; 512];
    read(0, &mut sector)?;
    let Some(entries) = mbr_entries(&sector) else {
        return Ok(Vec::new());
    };
    let mut parts = Vec::new();
    let mut extended = None;
    for (index, (kind, start, count)) in entries.into_iter().enumerate() {
        if kind == 0 || count == 0 {
            continue;
        }
        if is_extended(kind) {
            extended = Some(start);
            continue;
        }
        parts.push(Part {
            index: index + 1,
            offset: start * 512,
            length: count * 512,
        });
    }
    if let Some(base) = extended {
        let mut next = base;
        let mut number = 5;
        // A chain longer than any real disk has is a loop.
        for _ in 0..128 {
            read(next * 512, &mut sector)?;
            let Some(entries) = mbr_entries(&sector) else {
                break;
            };
            let (kind, start, count) = entries[0];
            if kind != 0 && count > 0 {
                parts.push(Part {
                    index: number,
                    offset: (next + start) * 512,
                    length: count * 512,
                });
                number += 1;
            }
            let (link_kind, link_start, _) = entries[1];
            if !is_extended(link_kind) || link_start == 0 {
                break;
            }
            next = base + link_start;
        }
    }
    Ok(parts)
}

/// The label of the ext2/3/4 filesystem at `offset` (`Some("")` for one with no label), or `None` when there is none.
pub fn ext4_label(file: &File, offset: u64) -> Option<String> {
    let mut block = [0u8; 1024];
    file.read_exact_at(&mut block, offset + 1024).ok()?;
    if u16::from_le_bytes([block[0x38], block[0x39]]) != 0xef53 {
        return None;
    }
    let raw = &block[0x78..0x88];
    let end = raw.iter().position(|byte| *byte == 0).unwrap_or(raw.len());
    Some(String::from_utf8_lossy(&raw[..end]).into_owned())
}

fn debugfs(device: &str, request: &str) -> Result<(bool, String, String), String> {
    // debugfs opens read-only without -w; -c (catastrophic) also skips the bitmaps and never replays the journal.
    let output = Command::new("debugfs")
        .arg("-c")
        .arg("-R")
        .arg(request)
        .arg(device)
        .output()
        .map_err(|error| format!("debugfs (e2fsprogs) could not run: {error}"))?;
    let stderr = String::from_utf8_lossy(&output.stderr)
        .lines()
        .filter(|line| !line.starts_with("debugfs ") && !line.contains("catastrophic mode"))
        .collect::<Vec<_>>()
        .join("; ");
    Ok((
        output.status.success(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr,
    ))
}

/// The read-only mode on the gadget's disk.
pub fn backup(
    disk: &GadgetDisk,
    backup: &Backup,
    say: &mut dyn FnMut(String),
) -> Result<Outcome, String> {
    let file = open_node(disk, false)?;
    let read = |offset: u64, buf: &mut [u8]| file.read_exact_at(buf, offset);
    let parts = mbr_parts(&read)
        .map_err(|error| format!("reading {}'s partition table: {error}", disk.node.display()))?;
    let labels: Vec<(Part, Option<String>)> = parts
        .iter()
        .map(|part| (*part, ext4_label(&file, part.offset)))
        .collect();
    let listing = labels
        .iter()
        .map(|(part, label)| match label {
            Some(label) => format!("p{} ext4 \"{label}\"", part.index),
            None => format!("p{} (no ext4)", part.index),
        })
        .collect::<Vec<_>>()
        .join(", ");
    let chosen = match backup.part {
        Some(number) => labels.iter().find(|(part, _)| part.index == number),
        None => labels
            .iter()
            .find(|(_, label)| label.as_deref() == Some(backup.label.as_str())),
    };
    let (part, label) = chosen
        .filter(|(_, label)| label.is_some())
        .ok_or_else(|| {
            let wanted = backup.part.map_or_else(
                || format!("labelled {}", backup.label),
                |number| format!("p{number}"),
            );
            format!(
                "no ext4 partition {wanted} on {}: {listing}; give --data-part <n> or --data-label <label>",
                disk.node.display()
            )
        })?;
    let part = *part;
    let label = label.clone();
    let trimmed = backup.path.trim_matches('/');
    let inside = match trimmed.strip_prefix("data") {
        Some("") => String::new(),
        Some(rest) if rest.starts_with('/') => rest.trim_matches('/').to_string(),
        _ if backup.path.starts_with('/')
            && !backup.path.starts_with("/data")
            && trimmed.is_empty() =>
        {
            String::new()
        }
        _ => trimmed.to_string(),
    };
    if inside.split('/').any(|part| part == "..") {
        return Err(format!("{} is not a path under /data", backup.path));
    }
    if backup.dest.exists() {
        return Err(format!(
            "{} exists already; give a new directory (nothing is overwritten)",
            backup.dest.display()
        ));
    }
    std::fs::create_dir_all(&backup.dest)
        .map_err(|error| format!("{}: {error}", backup.dest.display()))?;
    say(format!(
        "backup: p{} (ext4 \"{}\", offset {} B) on {}, /{inside} -> {}",
        part.index,
        label.as_deref().unwrap_or_default(),
        part.offset,
        disk.node.display(),
        backup.dest.display()
    ));
    let device = format!("{}?offset={}", disk.node.display(), part.offset);
    // The whole filesystem is each entry of its root; one directory is itself.
    let sources: Vec<String> = if inside.is_empty() {
        let (ok, out, err) = debugfs(&device, "ls -p /")?;
        if !ok {
            return Err(format!("debugfs could not list the filesystem: {err}"));
        }
        out.lines()
            .filter_map(|line| line.split('/').nth(5).map(str::to_string))
            .filter(|name| !name.is_empty() && name != "." && name != "..")
            .map(|name| format!("/{name}"))
            .collect()
    } else {
        vec![format!("/{inside}")]
    };
    let mut complaints = Vec::new();
    for source in &sources {
        let (ok, _, err) = debugfs(
            &device,
            &format!("rdump \"{source}\" \"{}\"", backup.dest.display()),
        )?;
        let name = Path::new(source).file_name().unwrap_or_default();
        if !ok || !backup.dest.join(name).exists() {
            return Err(format!(
                "debugfs did not copy {source}: {}",
                if err.is_empty() {
                    "nothing copied".into()
                } else {
                    err
                }
            ));
        }
        if !err.is_empty() {
            complaints.push(format!("{source}: {err}"));
        }
    }
    // A whole-/data copy also takes the boot partition (p1) raw, when it is not the data partition: the boot
    // records the board's own boot counting keeps there are part of what the board was doing.
    if inside.is_empty()
        && let Some(boot) = parts
            .iter()
            .find(|candidate| candidate.index == 1 && candidate.index != part.index)
    {
        let raw = backup.dest.join(BOOT_RAW);
        if raw.exists() {
            return Err(format!(
                "the copy holds a file named {} itself; p1 was not written over it",
                raw.display()
            ));
        }
        copy_range(&file, boot.offset, boot.length, &raw)?;
        say(format!(
            "backup: p1 raw ({} B at offset {} B) -> {}",
            boot.length,
            boot.offset,
            raw.display()
        ));
    }
    drop(file);
    let copied = backup.dest.clone();
    let complaint = complaints.join("; ");
    if !complaint.is_empty() {
        say(format!("backup: debugfs said: {complaint}"));
    }
    let mut files = Vec::new();
    walk(&copied, &mut files).map_err(|error| format!("{}: {error}", copied.display()))?;
    files.sort();
    let mut manifest = String::new();
    for path in &files {
        let mut hasher = Sha256::new();
        let mut file = File::open(path).map_err(|error| format!("{}: {error}", path.display()))?;
        let mut buffer = vec![0u8; 1 << 20];
        loop {
            let read = file
                .read(&mut buffer)
                .map_err(|error| format!("{}: {error}", path.display()))?;
            if read == 0 {
                break;
            }
            hasher.update(&buffer[..read]);
        }
        let rel = path.strip_prefix(&backup.dest).unwrap_or(path);
        manifest.push_str(&format!("{}  {}\n", hex(&hasher.finalize()), rel.display()));
    }
    let manifest_path = backup.dest.join("SHA256SUMS");
    if manifest_path.exists() {
        return Err(format!(
            "the copy holds a file named {} itself; the sha256s were not written over it",
            manifest_path.display()
        ));
    }
    std::fs::write(&manifest_path, &manifest)
        .map_err(|error| format!("{}: {error}", manifest_path.display()))?;
    say(format!(
        "backup: {} files, sha256s in {}",
        files.len(),
        manifest_path.display()
    ));
    Ok(Outcome {
        disk: disk.node.display().to_string(),
        port: disk.port.clone(),
        gadget_serial: disk.serial.clone(),
        backup_files: files.len(),
        backup_manifest: Some(manifest_path),
        ..Outcome::default()
    })
}

/// The file a whole-/data backup writes p1's raw bytes to, in the backup directory.
pub const BOOT_RAW: &str = "p1.img";

/// `length` bytes of `from` at `offset`, read with positioned reads only, into the new file `to`.
fn copy_range(from: &File, offset: u64, length: u64, to: &Path) -> Result<(), String> {
    let mut out = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(to)
        .map_err(|error| format!("{}: {error}", to.display()))?;
    let mut buffer = vec![0u8; 1 << 20];
    let mut done = 0u64;
    while done < length {
        let want =
            usize::try_from((length - done).min(buffer.len() as u64)).unwrap_or(buffer.len());
        from.read_exact_at(&mut buffer[..want], offset + done)
            .map_err(|error| format!("reading p1 at {}: {error}", offset + done))?;
        out.write_all(&buffer[..want])
            .map_err(|error| format!("{}: {error}", to.display()))?;
        done += want as u64;
    }
    out.sync_all()
        .map_err(|error| format!("{}: {error}", to.display()))
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_dir() {
            walk(&entry.path(), out)?;
        } else if kind.is_file() {
            out.push(entry.path());
        }
    }
    Ok(())
}
