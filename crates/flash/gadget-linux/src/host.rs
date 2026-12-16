//! This Linux computer as the storage-gadget flash's host ([`GadgetHost`]): Atlas's rpiboot boots the board's boot ROM
//! with the storage gadget's boot files, sysfs finds the gadget's disk on the boot ROM's port, Atlas's udev rule gives
//! this user the disk to write and read back, and the gadget's own console restarts the board.
//!
//! One host serves `atlas flash` and the app (ruling A, 2026-11-30: one engine):
//! - `atlas flash` finds its board first and tells the host ([`LinuxGadgets::found_rom`],
//!   [`LinuxGadgets::found_gadget`]); it ends once the restart is asked for.
//! - The app's flow brings the board as its target (`family:serial` on a USB port, from the boot ROM driver); the host
//!   finds the boot ROM or the gadget there, and watches the first boot through the app's [`FirstBoot`].

use std::fs::{File, OpenOptions};
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::fs::{FileExt, FileTypeExt, OpenOptionsExt};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use async_trait::async_trait;
use atlas_disk::{Disk, DiskError, DiskSource, Guard, Platform, Proof, RawDisk};
use atlas_flash_flow::{Loaded, Say, StepError, Target, WritePhase, WriteProgress};
use atlas_gadget_flash::{Gadget, GadgetHost, Medium, Written};
use atlas_release::Fetch;
use atlas_rpiboot::{BootEvent, BootSettings, Chip, boot_device};
use atlas_usb::{DeviceSummary, UsbBus, UsbError, UsbId};
use sha2::{Digest, Sha256};

use crate::ids::Ids;
use crate::sysfs::{self, GadgetDisk, Host};
use crate::usbboot::Source;

/// What the access failure says, wherever it is met: the one fix.
pub const ACCESS_FIX: &str = "Atlas's udev rule (/usr/lib/udev/rules.d/61-atlas-flash.rules) gives the logged-in user \
     the board's boot ROM and its storage gadget's disk; install or reinstall the Atlas package, then plug the board in \
     again";

/// The words for a restart that was not asked for (`atlas flash --no-restart`). A person reads them; the CLI's test
/// pins them.
pub const NOT_RESTARTED: &str =
    "restart: not asked (--no-restart); power the board off and on without its boot button";

/// The words a USB error is shown with: an access error names the fix.
#[must_use]
pub fn usb_message(error: UsbError) -> String {
    match error {
        UsbError::Access { message, .. } => format!("{message}: {ACCESS_FIX}"),
        other => other.to_string(),
    }
}

/// Why a boot ROM was not booted: its boot files could not be had (that waits for the person), or the USB boot did
/// not finish (that can change by itself).
#[derive(Debug)]
pub enum BootError {
    Files(String),
    Usb(String),
}

impl BootError {
    #[must_use]
    pub fn words(self) -> String {
        match self {
            Self::Files(words) | Self::Usb(words) => words,
        }
    }
}

/// A boot ROM on USB: the device, its id and its SoC.
pub type Rom = (DeviceSummary, UsbId, Chip);

/// Boots the board's boot ROM `device` with the storage gadget's boot files: the files opened (fetched through `fetch`
/// on first use), then Atlas's rpiboot, each file it sent said.
///
/// # Errors
///
/// [`BootError::Files`] when the boot files cannot be had, [`BootError::Usb`] when the USB boot did not finish.
pub async fn boot_rom(
    bus: &dyn UsbBus,
    (device, usb, chip): &Rom,
    boot_files: &Source,
    fetch: &dyn Fetch,
    say: &mut (dyn FnMut(String) + Send),
) -> Result<(), BootError> {
    let serial = device.serial.clone().unwrap_or_default();
    say(format!(
        "board: {} boot ROM on USB {} (serial {serial}): booting the storage gadget from {}",
        chip.label(),
        device.location,
        boot_files.describe()
    ));
    let files = boot_files
        .open(fetch, say)
        .await
        .map_err(BootError::Files)?;
    let events = Mutex::new(Vec::<String>::new());
    let on_event = |event: BootEvent| {
        if let BootEvent::FileSent { name, bytes } = &event {
            events
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(format!("sent {name} ({bytes} B)"));
        }
    };
    boot_device(
        bus,
        &device.location,
        *usb,
        *chip,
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
        .unwrap_or_else(PoisonError::into_inner)
        .drain(..)
    {
        say(format!("boot: {line}"));
    }
    Ok(())
}

/// Opens the gadget's node with `write` rights or read-only, naming the one fix when this user may not.
///
/// # Errors
///
/// The words for a node this user may not open, or that cannot be opened.
pub fn open_node(disk: &GadgetDisk, write: bool) -> Result<File, String> {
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
            bus: None,
            system: false,
            mount_points: sysfs::mounts(&self.host, &now).map_err(DiskError::List)?,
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
///
/// # Errors
///
/// The words for a node that cannot be opened or read.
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
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

/// Linux `BLKZEROOUT` ioctl request code (`_IO(0x12, 127)`): zeroes a `[offset, length]` byte range
/// on a block device, using eMMC/SCSI hardware erase/write-zeros when supported.
const BLKZEROOUT: nix::libc::Ioctl = 0x127f;

/// Zeroes residual storage on `file` from byte offset `from` to `total_size`.
///
/// On a Linux block device with a 512-byte aligned range, tries `BLKZEROOUT` first so a full eMMC
/// wipe uses hardware erase when the device supports it; falls back to writing 4 MiB zero chunks
/// when `BLKZEROOUT` is unsupported (regular files, unaligned ranges, or USB storage gadgets without
/// `WRITE_SAME`/`UNMAP`). Always syncs the device before returning.
///
/// # Errors
///
/// [`StepError::Cancelled`] if `cancel` is set; [`StepError::Again`] on an I/O failure.
pub fn wipe_tail_file(
    file: &File,
    path: &Path,
    from: u64,
    total_size: u64,
    say: &dyn Fn(String),
    progress: &dyn Fn(WriteProgress),
    cancel: &AtomicBool,
) -> Result<u64, StepError> {
    if cancel.load(Ordering::SeqCst) {
        return Err(StepError::Cancelled);
    }
    if from >= total_size {
        say(format!(
            "wipe: image covers the whole disk ({total_size} bytes); nothing past it to wipe"
        ));
        return Ok(0);
    }
    let len = total_size - from;
    say(format!(
        "wipe: zeroing {len} residual bytes of {} ({from}..{total_size})",
        path.display()
    ));
    let is_block = file
        .metadata()
        .is_ok_and(|meta| meta.file_type().is_block_device());
    if is_block && from.is_multiple_of(512) && len.is_multiple_of(512) {
        let range: [u64; 2] = [from, len];
        // SAFETY: Linux BLKZEROOUT (0x127f) accepts a pointer to a two-element `[u64; 2]`
        // (start offset, byte length) on an open writable block device file descriptor.
        let rc = unsafe { nix::libc::ioctl(file.as_raw_fd(), BLKZEROOUT, range.as_ptr()) };
        if rc == 0 {
            file.sync_all().map_err(|error| {
                StepError::Again(format!("syncing {} after wipe: {error}", path.display()))
            })?;
            progress(WriteProgress {
                phase: WritePhase::Writing,
                done: len,
                total: len,
            });
            say(format!(
                "wipe: done, zeroed {len} residual bytes of {} via BLKZEROOUT",
                path.display()
            ));
            return Ok(len);
        }
        let err = io::Error::last_os_error();
        let unsupported = matches!(
            err.raw_os_error(),
            Some(nix::libc::ENOTTY | nix::libc::EOPNOTSUPP | nix::libc::EINVAL | nix::libc::ENOSYS)
        );
        if !unsupported {
            return Err(StepError::Again(format!(
                "wiping {} via BLKZEROOUT failed: {err}",
                path.display()
            )));
        }
    }
    let zeros = vec![0u8; 4 << 20];
    let mut done = 0u64;
    let mut last_percent = 0u64;
    while done < len {
        if cancel.load(Ordering::SeqCst) {
            return Err(StepError::Cancelled);
        }
        let chunk = usize::try_from((len - done).min(zeros.len() as u64)).unwrap_or(zeros.len());
        file.write_all_at(&zeros[..chunk], from + done)
            .map_err(|error| {
                StepError::Again(format!(
                    "wiping {} at {}: {error}",
                    path.display(),
                    from + done
                ))
            })?;
        done += chunk as u64;
        progress(WriteProgress {
            phase: WritePhase::Writing,
            done,
            total: len,
        });
        let percent = done * 100 / len;
        if percent >= last_percent + 10 {
            last_percent = percent - percent % 10;
            say(format!("wipe: {percent} % ({done} / {len} bytes zeroed)"));
        }
    }
    file.sync_all().map_err(|error| {
        StepError::Again(format!("syncing {} after wipe: {error}", path.display()))
    })?;
    say(format!(
        "wipe: done, zeroed {len} residual bytes of {}",
        path.display()
    ));
    Ok(len)
}

/// The gadget as the flow's seams carry it.
#[must_use]
pub fn as_gadget(disk: &GadgetDisk) -> Gadget {
    Gadget {
        name: disk.name.clone(),
        node: disk.node.clone(),
        port: disk.port.clone(),
        serial: disk.serial.clone(),
        size_bytes: disk.size_bytes,
        removable: disk.removable,
    }
}

/// How the board's first boot is seen after its restart: the app's look at what its scan found.
pub trait FirstBoot: Send + Sync {
    /// The words for the page when the board of `target` was seen running `slot` at or after `since` (its restart),
    /// `None` while it was not.
    fn running(&self, target: &Target, slot: &str, since: Instant) -> Option<String>;
}

/// What the host is set up with.
#[derive(Clone)]
pub struct Config {
    /// The driver family whose boards this flashes (the family of the flow target's key).
    pub family: String,
    /// What the family's boot ROM is called on the page.
    pub label: String,
    /// Where the storage gadget's boot files come from.
    pub boot_files: Source,
    /// What fetches the pinned boot files on first use.
    pub fetch: Arc<dyn Fetch>,
    /// Restart the board into its new image after the write.
    pub restart: bool,
    /// Opt-in full-disk wipe: zero residual storage past the compact image (`--wipe`).
    pub wipe: bool,
    /// How the first boot is seen. `None`: it is not watched (`atlas flash` ends at the restart).
    pub first_boot: Option<Arc<dyn FirstBoot>>,
}

impl std::fmt::Debug for Config {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Config")
            .field("family", &self.family)
            .field("boot_files", &self.boot_files)
            .field("restart", &self.restart)
            .field("wipe", &self.wipe)
            .finish_non_exhaustive()
    }
}

/// What a run learnt, for its outcome.
#[derive(Debug, Default)]
pub struct Learnt {
    /// Whether the caller found the board itself (`atlas flash`): the host then boots that boot ROM, or uses that
    /// gadget, and looks for nothing else.
    preset: bool,
    /// Gadget disks seen, last one last.
    pub disks: Vec<GadgetDisk>,
    /// The boot ROM the caller found.
    rom: Option<Rom>,
    pub written: Option<Written>,
    /// The console the restart was typed into.
    pub restarted: Option<String>,
    /// When the last restart was typed: the first boot counts only what was seen after it.
    restarted_at: Option<Instant>,
}

/// This Linux computer as the gadget flash's host.
pub struct LinuxGadgets {
    host: Host,
    ids: Ids,
    config: Config,
    bus: Option<Arc<dyn UsbBus>>,
    learnt: Mutex<Learnt>,
}

impl std::fmt::Debug for LinuxGadgets {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LinuxGadgets")
            .field("config", &self.config)
            .finish_non_exhaustive()
    }
}

impl LinuxGadgets {
    #[must_use]
    pub fn new(host: Host, ids: Ids, config: Config, bus: Option<Arc<dyn UsbBus>>) -> Self {
        Self {
            host,
            ids,
            config,
            bus,
            learnt: Mutex::new(Learnt::default()),
        }
    }

    /// What the runs learnt so far.
    pub fn learnt(&self) -> MutexGuard<'_, Learnt> {
        self.learnt.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The caller found the board in its boot ROM: step 3 boots it.
    pub fn found_rom(&self, rom: Rom) {
        let mut learnt = self.learnt();
        learnt.preset = true;
        learnt.rom = Some(rom);
    }

    /// The caller found the board's gadget already up: step 3 sends nothing and step 4 uses it.
    pub fn found_gadget(&self, disk: GadgetDisk) {
        self.learnt().preset = true;
        self.know(disk);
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

    /// The target's gadget, up on its port with a serial ending in the board's.
    fn gadget_of(&self, target: &Target) -> Result<Option<GadgetDisk>, StepError> {
        sysfs::for_board(
            &self.host,
            &self.ids.gadgets,
            Some(&target.port),
            serial_of(target),
        )
        .map_err(StepError::Again)
    }

    /// The target's boot ROM on its port, with the board's serial.
    async fn rom_of(&self, bus: &dyn UsbBus, target: &Target) -> Result<Option<Rom>, StepError> {
        let serial = serial_of(target).to_ascii_lowercase();
        let devices = bus
            .devices()
            .await
            .map_err(|error| StepError::Again(usb_message(error)))?;
        Ok(devices.into_iter().find_map(|device| {
            let (vendor, product, chip) = self.ids.rom_for(device.vendor, device.product)?;
            (device.location == target.port
                && device.serial.as_deref().map(str::to_ascii_lowercase) == Some(serial.clone()))
            .then_some((device, UsbId { vendor, product }, chip))
        }))
    }

    /// The restart, or the words for not asking it (`--no-restart`). Blocking: the console waits for the gadget to
    /// go, which can take minutes while it flushes.
    ///
    /// # Errors
    ///
    /// The console's words when the restart could not be typed.
    pub fn restart_now(
        &self,
        disk: &GadgetDisk,
        say: &mut dyn FnMut(String),
    ) -> Result<Option<String>, String> {
        if self.config.restart {
            let done = crate::console::restart_gadget(&self.host, &self.ids.gadgets, &disk.name)?;
            say(format!(
                "restart: typed sync and reboot -f into {done}; the board is starting its new image"
            ));
            Ok(Some(done))
        } else {
            say(NOT_RESTARTED.into());
            Ok(None)
        }
    }
}

/// The serial in a board key (`family:serial`).
fn serial_of(target: &Target) -> &str {
    target.key.split_once(':').map_or("", |(_, serial)| serial)
}

#[async_trait]
impl GadgetHost for LinuxGadgets {
    fn family(&self) -> &str {
        &self.config.family
    }

    fn label(&self) -> &str {
        &self.config.label
    }

    async fn boot(&self, target: &Target, say: &Say<'_>) -> Result<Option<Loaded>, StepError> {
        let (preset, rom) = {
            let learnt = self.learnt();
            (learnt.preset, learnt.rom.clone())
        };
        let bus = self
            .bus
            .as_ref()
            .ok_or_else(|| StepError::Refused("no USB bus to boot the board on".into()))?;
        let rom = if preset {
            match rom {
                Some(rom) => rom,
                None => return Ok(None),
            }
        } else {
            if let Some(disk) = self.gadget_of(target)? {
                self.know(disk);
                return Ok(None);
            }
            self.rom_of(bus.as_ref(), target).await?.ok_or_else(|| {
                StepError::Again(format!(
                    "no boot ROM with serial {} on USB {}: hold the board's boot button while plugging it in",
                    serial_of(target),
                    target.port
                ))
            })?
        };
        let serial = rom.0.serial.clone().unwrap_or_default();
        let chip = rom.2;
        boot_rom(
            bus.as_ref(),
            &rom,
            &self.config.boot_files,
            self.config.fetch.as_ref(),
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
        let (preset_gadget, known) = {
            let learnt = self.learnt();
            (
                learnt.preset && learnt.rom.is_none(),
                learnt.disks.last().cloned(),
            )
        };
        if preset_gadget {
            return Ok(known.map(|disk| as_gadget(&disk)));
        }
        Ok(self.gadget_of(target)?.map(|disk| {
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
        read_back(&self.disk(gadget).map_err(|error| error.to_string())?, len)
    }

    async fn restart(&self, gadget: &Gadget, say: &Say<'_>) -> Result<(), StepError> {
        let disk = self.disk(gadget)?;
        let mut lines = Vec::new();
        let mut typed = || self.restart_now(&disk, &mut |line| lines.push(line));
        // The console can wait minutes for the gadget to go: off the runtime's workers where there are others.
        let done = if tokio::runtime::Handle::current().runtime_flavor()
            == tokio::runtime::RuntimeFlavor::MultiThread
        {
            tokio::task::block_in_place(typed)
        } else {
            typed()
        };
        for line in lines {
            say(line);
        }
        let done = done.map_err(StepError::Refused)?;
        let mut learnt = self.learnt();
        learnt.restarted = done;
        learnt.restarted_at = Some(Instant::now());
        Ok(())
    }

    async fn running(&self, target: &Target, slot: &str) -> Result<Option<String>, StepError> {
        Ok(match &self.config.first_boot {
            Some(first_boot) => {
                let since = self.learnt().restarted_at.unwrap_or_else(Instant::now);
                first_boot.running(target, slot, since)
            }
            // `atlas flash` ends once the restart is asked for.
            None => Some("atlas flash does not watch the first boot".to_owned()),
        })
    }

    fn wrote(&self, _gadget: &Gadget, written: &Written) {
        self.learnt().written = Some(written.clone());
    }

    fn wipe(&self) -> bool {
        self.config.wipe
    }

    fn wipe_tail(
        &self,
        gadget: &Gadget,
        from: u64,
        say: &dyn Fn(String),
        progress: &dyn Fn(WriteProgress),
        cancel: &AtomicBool,
    ) -> Result<u64, StepError> {
        let disk = self.disk(gadget)?;
        let file = open_node(&disk, true).map_err(StepError::Refused)?;
        wipe_tail_file(
            &file,
            &disk.node,
            from,
            gadget.size_bytes,
            say,
            progress,
            cancel,
        )
    }
}
