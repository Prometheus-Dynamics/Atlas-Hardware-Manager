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

use atlas_disk::{
    Disk, DiskError, DiskSource, Guard, Platform, Proof, RawDisk, ResumePolicy, WriteOptions,
    WriteProgress, WriteRequest,
};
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

/// Steps 1 and 2: the board's storage gadget disk, booting the boot ROM first when the board is in it.
pub async fn gadget(
    host: &Host,
    bus: &dyn UsbBus,
    ids: &Ids,
    options: &Options,
    say: &mut dyn FnMut(String),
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
            say(format!(
                "board: {} boot ROM on USB {} (serial {serial}): booting the storage gadget from {}",
                chip.label(),
                device.location,
                options.boot_files.describe()
            ));
            let files = options.boot_files.open(&crate::usbboot::Https, say).await?;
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
            .map_err(|error| match error {
                atlas_rpiboot::RpiBootError::Usb(usb) => usb_message(usb),
                other => format!("the USB boot did not finish: {other}"),
            })?;
            for line in events
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .drain(..)
            {
                say(format!("boot: {line}"));
            }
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

/// Steps 3 to 5 on the gadget's disk.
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
    if !disk.removable {
        return Err(format!(
            "{} does not say it is removable; a storage gadget does",
            disk.name
        ));
    }
    // The access, checked before anything else: the message names the fix.
    drop(open_node(disk, true)?);
    let platform = Arc::new(GadgetPlatform {
        host: host.clone(),
        disk: disk.clone(),
    });
    let chosen = platform.as_disk().map_err(|error| error.to_string())?;
    let write_options = WriteOptions {
        verify: true,
        image_sha256: None,
    };
    let policy = ResumePolicy::default();
    let request = WriteRequest {
        image,
        options: &write_options,
        policy: &policy,
        journal: None,
        allow_large: true,
    };
    say(format!(
        "write: {} to {} ({} bytes)",
        image.display(),
        disk.node.display(),
        disk.size_bytes
    ));
    let cancel = AtomicBool::new(false);
    let mut last = 0u64;
    let mut on_progress = |progress: WriteProgress| {
        if let WriteProgress::Writing {
            input_done,
            input_total,
            written,
        } = progress
            && input_total > 0
        {
            let percent = input_done * 100 / input_total;
            if percent >= last + 10 {
                last = percent - percent % 10;
                say(format!("write: {percent} % ({written} bytes proven)"));
            }
        }
    };
    let report = atlas_disk::write_disk(
        platform,
        &chosen,
        atlas_disk::host_acknowledgement(),
        &request,
        &mut on_progress,
        &cancel,
    )
    .map_err(|error| format!("the write failed: {error}"))?;
    say(format!(
        "write: done, {} bytes in {} s, every segment read back; decoded image sha256 {}",
        report.bytes_written, report.seconds, report.sha256
    ));
    if let Some(expected) = &options.sha256
        && !expected.trim().eq_ignore_ascii_case(&report.sha256)
    {
        return Err(format!(
            "the image decodes to sha256 {}, not the {expected} given: it is not the image named",
            report.sha256
        ));
    }
    let back = read_back(disk, report.bytes_written)?;
    if back != report.sha256 {
        return Err(format!(
            "READ-BACK MISMATCH: {} holds sha256 {back} over its first {} bytes, the image is {}",
            disk.node.display(),
            report.bytes_written,
            report.sha256
        ));
    }
    say(format!(
        "verify: {} read back whole from the medium, sha256 {back}: matches",
        disk.node.display()
    ));
    let restarted = if options.restart {
        let done = crate::console::restart_gadget(host, &ids.gadgets, &disk.name)?;
        say(format!(
            "restart: typed sync and reboot -f into {done}; the board is starting its new image"
        ));
        Some(done)
    } else {
        say(
            "restart: not asked (--no-restart); power the board off and on without its boot button"
                .into(),
        );
        None
    };
    Ok(Outcome {
        disk: disk.node.display().to_string(),
        port: disk.port.clone(),
        gadget_serial: disk.serial.clone(),
        bytes: report.bytes_written,
        sha256: report.sha256,
        read_back_sha256: back,
        restarted,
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
