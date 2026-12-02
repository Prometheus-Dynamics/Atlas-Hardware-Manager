//! `atlas flasher`: a board in USB boot, booted into the flasher (docs/flasher.md) and driven through its protocol.
//! The flasher's boot set is served to the boot ROM as the storage gadget's is (atlas-rpiboot); the board then shows
//! up as the flasher gadget, and every step after is a request to its daemon: `hello`, `info`, a read-only `read`
//! (the partition table, a raw copy of the disk, and a copy of the data filesystem's files taken from that copy),
//! `write` with `verify`, and `reboot` into the eMMC or back into USB boot.

use std::fs::{File, OpenOptions};
use std::io::{self, Seek, SeekFrom, Write};
use std::os::unix::fs::FileExt;
use std::path::Path;
use std::time::{Duration, Instant};

use atlas_flasher_client::{Flasher, Hello, Progress};
use atlas_flasher_proto::RebootInto;
use atlas_rpiboot::{BootEvent, BootFiles, BootSettings, boot_device};
use atlas_usb::{UsbBus, UsbId};
use sha2::{Digest, Sha256};

use crate::flash::{self, Backup, Part};
use crate::ids::Ids;
use crate::sysfs::{self, GadgetDisk, Host};

/// Bytes per read request: large enough to keep the link busy, small enough that progress is seen.
const READ_CHUNK: u64 = 64 << 20;
/// A block of zeros is skipped in a raw copy (the file stays sparse there).
const SPARSE_BLOCK: usize = 64 << 10;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// How long a boot ROM that left the bus after a round may take to come back before it is called gone.
const ROM_RETURN_WAIT: Duration = Duration::from_secs(20);
/// How often the bus is listed while waiting for it.
const ROM_RETURN_POLL: Duration = Duration::from_millis(500);

/// Opens a flasher boot set folder: either unpacked (`2712/bootcode5.bin`, `boot.img`, `config.txt`)
/// or with Raspberry Pi's packed `bootfiles.bin` tar alongside `boot.img` and `config.txt`.
fn open_boot_set(boot_set: &Path) -> Result<BootFiles, String> {
    if !boot_set.join("2712/bootcode5.bin").is_file() && boot_set.join("bootfiles.bin").is_file() {
        let mut files = std::collections::BTreeMap::new();
        for name in ["boot.img", "config.txt"] {
            let path = boot_set.join(name);
            let bytes = std::fs::read(&path)
                .map_err(|error| format!("reading {}: {error}", path.display()))?;
            files.insert(name.to_owned(), bytes);
        }
        let archive_path = boot_set.join("bootfiles.bin");
        let archive_bytes = std::fs::read(&archive_path)
            .map_err(|error| format!("reading {}: {error}", archive_path.display()))?;
        let mut archive = tar::Archive::new(std::io::Cursor::new(archive_bytes));
        let entries = archive
            .entries()
            .map_err(|error| format!("reading {}: {error}", archive_path.display()))?;
        for entry in entries {
            let mut entry =
                entry.map_err(|error| format!("reading {}: {error}", archive_path.display()))?;
            if !entry.header().entry_type().is_file() {
                continue;
            }
            let name = entry
                .path()
                .map_err(|error| format!("reading {}: {error}", archive_path.display()))?
                .to_string_lossy()
                .trim_start_matches("./")
                .to_owned();
            let mut bytes = Vec::new();
            std::io::Read::read_to_end(&mut entry, &mut bytes)
                .map_err(|error| format!("reading {} ({name}): {error}", archive_path.display()))?;
            files.insert(name, bytes);
        }
        return Ok(BootFiles::in_memory(files));
    }
    BootFiles::open(boot_set).map_err(|error| error.to_string())
}

/// Boots the board's boot ROM (serial `board`) with the flasher's boot set, when it is in its boot ROM. Returns
/// whether it booted one.
pub async fn boot_rom(
    host: &Host,
    bus: &dyn UsbBus,
    ids: &Ids,
    board: &str,
    boot_set: &Path,
    say: &mut dyn FnMut(String),
) -> Result<bool, String> {
    let want = board.to_ascii_lowercase();
    let devices = bus.devices().await.map_err(|error| error.to_string())?;
    let Some((device, rom)) = devices.iter().find_map(|device| {
        let rom = ids.rom_for(device.vendor, device.product)?;
        let serial = device.serial.as_deref()?.to_ascii_lowercase();
        (want.ends_with(&serial) || serial.ends_with(&want)).then_some((device, rom))
    }) else {
        return Ok(false);
    };
    say(format!(
        "boot: {} boot ROM on USB {} (serial {}): serving the flasher from {}",
        rom.2.label(),
        device.location,
        device.serial.as_deref().unwrap_or_default(),
        boot_set.display()
    ));
    let files = open_boot_set(boot_set)?;
    // Every event is logged: the boot ROM's two stages, each file it asked for.
    let events = std::sync::Mutex::new(Vec::<String>::new());
    let on_event = |event: BootEvent| {
        events
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(format!("{event:?}"));
    };
    let mut location = device.location.clone();
    // A round can end with the ROM resetting between its two stages, before it asked for any file; the port then
    // holds the second stage, and the next round serves it its files.
    for round in 1..=3 {
        let outcome = boot_device(
            bus,
            &location,
            UsbId {
                vendor: rom.0,
                product: rom.1,
            },
            rom.2,
            &files,
            &BootSettings::default(),
            &on_event,
            &|| false,
        )
        .await;
        let sent: Vec<String> = events
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .drain(..)
            .collect();
        let files_sent = sent.iter().any(|line| line.starts_with("FileSent"));
        for line in sent {
            say(format!("boot: round {round}: {line}"));
        }
        match &outcome {
            Ok(outcome) => say(format!("boot: round {round}: {outcome:?}")),
            Err(error) => say(format!("boot: round {round}: stopped: {error}")),
        }
        if files_sent {
            return outcome
                .map(|_| true)
                .map_err(|error| format!("the USB boot did not finish: {error}"));
        }
        // A board whose second stage died comes back to its boot ROM by itself: a CM5 did 8.5 s after the
        // disconnect (logs/flasher/r2-status4.log and the kernel's timeline, 2026-11-29). Wait for the same serial on
        // any port, up to ROM_RETURN_WAIT, before calling the ROM gone.
        let started = tokio::time::Instant::now();
        let mut told = false;
        let again = loop {
            tokio::time::sleep(ROM_RETURN_POLL).await;
            let devices = bus.devices().await.map_err(|error| error.to_string())?;
            if let Some(again) = devices.into_iter().find(|again| {
                ids.rom_for(again.vendor, again.product).is_some()
                    && again.serial.as_deref().is_some_and(|serial| {
                        let serial = serial.to_ascii_lowercase();
                        want.ends_with(&serial) || serial.ends_with(&want)
                    })
            }) {
                break Some(again);
            }
            if started.elapsed() >= ROM_RETURN_WAIT {
                break None;
            }
            if !told {
                told = true;
                say(format!(
                    "boot: round {round}: the boot ROM left USB {location}; waiting up to {} s for it to come back",
                    ROM_RETURN_WAIT.as_secs()
                ));
            }
        };
        let Some(again) = again else {
            // The ROM left the port without ever asking for any file: after an error or a disconnect,
            // it did not boot the flasher.
            return match outcome {
                Err(error) => Err(format!(
                    "the USB boot did not finish, and the boot ROM left the bus ({}): {error}",
                    sysfs::hub_chain(host, &location)
                )),
                Ok(atlas_rpiboot::FileServerOutcome::Disconnected) => Err(format!(
                    "the boot ROM disconnected after the second stage without requesting any boot files, and left the bus ({})",
                    sysfs::hub_chain(host, &location)
                )),
                Ok(_) => Ok(true),
            };
        };
        if round == 3
            && let Err(error) = outcome
        {
            return Err(format!("the USB boot did not finish: {error}"));
        }
        say(format!(
            "boot: round {round} sent no file and the boot ROM is still on USB {}: serving it again",
            again.location
        ));
        location = again.location.clone();
    }
    Err("the boot ROM took no file in 3 rounds".into())
}

/// The most bytes the board's flasher hands its USB IN endpoint at once, when set: an experiment for a link that
/// wedges on large IN requests.
pub const IN_WRITE_ENV: &str = "ATLAS_FLASHER_IN_WRITE";

fn in_write_knob() -> Result<Option<u32>, String> {
    match std::env::var(IN_WRITE_ENV) {
        Err(_) => Ok(None),
        Ok(value) => value
            .trim()
            .parse::<u32>()
            .ok()
            .filter(|bytes| *bytes >= 512 && bytes % 512 == 0)
            .map(Some)
            .ok_or_else(|| {
                format!("{IN_WRITE_ENV}={value}: not a byte count of whole 512-byte packets")
            }),
    }
}

/// The board's flasher, open, after `hello` (which refuses another board).
pub async fn connect(
    board: &str,
    timeout: Duration,
    say: &mut dyn FnMut(String),
) -> Result<(Flasher, Hello), String> {
    let started = Instant::now();
    let info = atlas_flasher_client::wait_for(Some(board), timeout)
        .await
        .map_err(|error| error.to_string())?
        .ok_or_else(|| {
            format!(
                "no flasher for board {board} within {} s (none on USB with its serial)",
                timeout.as_secs()
            )
        })?;
    say(format!(
        "flasher: on USB {}-{:?} (serial {}) after {} s",
        info.bus_id(),
        info.port_chain(),
        atlas_flasher_client::serial(&info).unwrap_or_default(),
        started.elapsed().as_secs()
    ));
    let mut flasher = atlas_flasher_client::open(&info)
        .await
        .map_err(|error| error.to_string())?;
    let location = format!(
        "{}-{}",
        info.bus_id(),
        info.port_chain()
            .iter()
            .map(u8::to_string)
            .collect::<Vec<_>>()
            .join(".")
    );
    flasher.set_place(sysfs::hub_chain(&sysfs::Host::system(), &location));
    // A link that wedges on large IN writes (2026-11-30, behind a hub): the board's writes cut to this size.
    if let Some(bytes) = in_write_knob()? {
        say(format!(
            "flasher: the board writes at most {bytes} bytes at a time to USB ({IN_WRITE_ENV})"
        ));
        flasher.set_in_write(Some(bytes));
    }
    let hello = flasher
        .hello(concat!("atlas ", env!("CARGO_PKG_VERSION")), Some(board))
        .await
        .map_err(|error| error.to_string())?;
    say(format!(
        "hello: daemon {}, board {} ({}{})",
        hello.daemon,
        hello.serial,
        hello.model,
        hello
            .revision
            .as_deref()
            .map(|revision| format!(", revision {revision}"))
            .unwrap_or_default()
    ));
    Ok((flasher, hello))
}

/// `length` bytes at `offset`, into memory.
pub async fn read_bytes(
    flasher: &mut Flasher,
    offset: u64,
    length: u64,
) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(usize::try_from(length).unwrap_or(0));
    flasher
        .read(offset, length, &mut |bytes| {
            out.extend_from_slice(bytes);
            Ok(())
        })
        .await
        .map_err(|error| error.to_string())?;
    Ok(out)
}

/// The disk's MBR partitions, read through the flasher (the boot records only).
pub async fn table(flasher: &mut Flasher) -> Result<Vec<Part>, String> {
    // The partitions' boot records are read one sector at a time, as the walk needs them.
    let handle = tokio::runtime::Handle::current();
    let link = std::cell::RefCell::new(flasher);
    tokio::task::block_in_place(|| {
        flash::mbr_parts(&|offset, buffer: &mut [u8]| {
            let mut flasher = link.borrow_mut();
            let bytes = handle
                .block_on(read_bytes(&mut flasher, offset, buffer.len() as u64))
                .map_err(io::Error::other)?;
            buffer.copy_from_slice(&bytes);
            Ok(())
        })
    })
    .map_err(|error| format!("the partition table: {error}"))
}

/// A raw copy of `length` bytes from `offset` into the new file `out` (sparse where the disk holds zeros). Returns
/// the SHA-256 of every byte read.
pub async fn copy_raw(
    flasher: &mut Flasher,
    offset: u64,
    length: u64,
    out: &Path,
    say: &mut dyn FnMut(String),
) -> Result<String, String> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(out)
        .map_err(|error| format!("{}: {error}", out.display()))?;
    let mut hasher = Sha256::new();
    let started = Instant::now();
    let mut done = 0u64;
    let mut last_said = Instant::now();
    let zeros = vec![0u8; SPARSE_BLOCK];
    while done < length {
        let take = READ_CHUNK.min(length - done);
        let mut failure: Option<io::Error> = None;
        flasher
            .read(offset + done, take, &mut |bytes| {
                hasher.update(bytes);
                for block in bytes.chunks(SPARSE_BLOCK) {
                    let result = if block == &zeros[..block.len()] {
                        file.seek(SeekFrom::Current(block.len() as i64)).map(|_| ())
                    } else {
                        file.write_all(block)
                    };
                    if let Err(error) = result {
                        failure = Some(error);
                        return Err(io::Error::other("the copy could not be written"));
                    }
                }
                Ok(())
            })
            .await
            .map_err(|error| match failure.take() {
                Some(io) => format!("{}: {io}", out.display()),
                None => error.to_string(),
            })?;
        done += take;
        if last_said.elapsed() >= Duration::from_secs(5) || done == length {
            last_said = Instant::now();
            let secs = started.elapsed().as_secs_f64().max(0.001);
            say(format!(
                "read: {done} of {length} bytes ({:.1} MB/s)",
                done as f64 / secs / 1e6
            ));
        }
    }
    file.set_len(length)
        .and_then(|()| file.sync_all())
        .map_err(|error| format!("{}: {error}", out.display()))?;
    Ok(hex(&hasher.finalize()))
}

/// The read-only backup: the data filesystem's files, p1 raw and their SHA-256s (`data/`, as `atlas flash
/// --backup-data` writes them). Only the partition table, the partitions' first 4 KiB, p1 and the data partition are
/// read. With `whole_disk`, the disk raw comes first (`emmc.img`, its SHA-256 in `emmc.sha256`) and the files come
/// from that copy. Nothing is written to the board: every request is a `read`.
pub async fn backup(
    flasher: &mut Flasher,
    disk_size: u64,
    dest: &Path,
    label: &str,
    part: Option<usize>,
    whole_disk: bool,
    say: &mut dyn FnMut(String),
) -> Result<flash::Outcome, String> {
    if dest.exists() {
        return Err(format!(
            "{} exists already; give a new directory (nothing is overwritten)",
            dest.display()
        ));
    }
    std::fs::create_dir_all(dest).map_err(|error| format!("{}: {error}", dest.display()))?;
    // The disk as far as it is read: all of it, or a sparse file holding only the ranges the copy needs, at their
    // own offsets (removed after).
    let (image, sha256, read) = if whole_disk {
        let image = dest.join("emmc.img");
        say(format!(
            "backup: the whole disk ({disk_size} bytes), raw and read-only, to {}",
            image.display()
        ));
        let sha256 = copy_raw(flasher, 0, disk_size, &image, say).await?;
        std::fs::write(dest.join("emmc.sha256"), format!("{sha256}  emmc.img\n"))
            .map_err(|error| format!("{}: {error}", dest.display()))?;
        say(format!("backup: emmc.img sha256 {sha256}"));
        (image, sha256, disk_size)
    } else {
        let image = dest.join(".disk-ranges.img");
        let read = data_ranges(flasher, disk_size, &image, label, part, say).await?;
        (image, String::new(), read)
    };
    let local = GadgetDisk {
        name: "emmc.img".into(),
        node: image.clone(),
        size_bytes: disk_size,
        removable: true,
        port: String::new(),
        id: (0, 0),
        serial: String::new(),
        partitions: Vec::new(),
    };
    let copied = flash::backup(
        &local,
        &Backup {
            dest: dest.join("data"),
            path: "/data".into(),
            label: label.into(),
            part,
        },
        say,
    );
    if !whole_disk {
        let _ = std::fs::remove_file(&image);
    }
    let mut outcome = copied?;
    outcome.sha256 = sha256;
    outcome.bytes = read;
    Ok(outcome)
}

/// Reads into the new sparse file `image` (the disk's size) only what a data backup needs, each at its own offset:
/// the partition table's sectors, each partition's first 4 KiB (for its filesystem label), p1 and the data
/// partition (`part`, or the ext4 one labelled `label`). Returns the bytes read.
async fn data_ranges(
    flasher: &mut Flasher,
    disk_size: u64,
    image: &Path,
    label: &str,
    part: Option<usize>,
    say: &mut dyn FnMut(String),
) -> Result<u64, String> {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .open(image)
        .map_err(|error| format!("{}: {error}", image.display()))?;
    file.set_len(disk_size)
        .map_err(|error| format!("{}: {error}", image.display()))?;
    let put = |offset: u64, bytes: &[u8]| {
        file.write_all_at(bytes, offset)
            .map_err(|error| format!("{}: {error}", image.display()))
    };
    let mut read = 0u64;
    // The table: every sector the walk reads.
    let mut sectors = Vec::new();
    let parts = {
        let handle = tokio::runtime::Handle::current();
        let link = std::cell::RefCell::new(&mut *flasher);
        let seen = std::cell::RefCell::new(&mut sectors);
        tokio::task::block_in_place(|| {
            flash::mbr_parts(&|offset, buffer: &mut [u8]| {
                let mut flasher = link.borrow_mut();
                let bytes = handle
                    .block_on(read_bytes(&mut flasher, offset, buffer.len() as u64))
                    .map_err(io::Error::other)?;
                buffer.copy_from_slice(&bytes);
                seen.borrow_mut().push((offset, bytes));
                Ok(())
            })
        })
        .map_err(|error| format!("the partition table: {error}"))?
    };
    for (offset, bytes) in &sectors {
        put(*offset, bytes)?;
        read += bytes.len() as u64;
    }
    for candidate in &parts {
        let head = read_bytes(flasher, candidate.offset, 4096.min(candidate.length)).await?;
        put(candidate.offset, &head)?;
        read += head.len() as u64;
    }
    let data = match part {
        Some(number) => parts.iter().find(|candidate| candidate.index == number),
        None => parts
            .iter()
            .find(|candidate| flash::ext4_label(&file, candidate.offset).as_deref() == Some(label)),
    };
    // No data partition: flash::backup names what there is.
    let mut wanted: Vec<Part> = parts
        .iter()
        .filter(|candidate| {
            candidate.index == 1 || data.is_some_and(|data| data.index == candidate.index)
        })
        .copied()
        .collect();
    wanted.dedup_by_key(|candidate| candidate.index);
    for range in &wanted {
        say(format!(
            "backup: reading p{} ({} B at {} B), read-only",
            range.index, range.length, range.offset
        ));
        read += copy_into(flasher, range.offset, range.length, &file, say).await?;
    }
    file.sync_all()
        .map_err(|error| format!("{}: {error}", image.display()))?;
    Ok(read)
}

/// `length` bytes at `offset` of the board's disk, into `file` at the same offset (zero blocks left as holes).
/// Returns the bytes read.
async fn copy_into(
    flasher: &mut Flasher,
    offset: u64,
    length: u64,
    file: &File,
    say: &mut dyn FnMut(String),
) -> Result<u64, String> {
    let started = Instant::now();
    let mut done = 0u64;
    let mut last_said = Instant::now();
    let zeros = vec![0u8; SPARSE_BLOCK];
    while done < length {
        let take = READ_CHUNK.min(length - done);
        let mut at = offset + done;
        let mut failure: Option<io::Error> = None;
        flasher
            .read(offset + done, take, &mut |bytes| {
                for block in bytes.chunks(SPARSE_BLOCK) {
                    if block != &zeros[..block.len()]
                        && let Err(error) = file.write_all_at(block, at)
                    {
                        failure = Some(error);
                        return Err(io::Error::other("the copy could not be written"));
                    }
                    at += block.len() as u64;
                }
                Ok(())
            })
            .await
            .map_err(|error| match failure.take() {
                Some(io) => io.to_string(),
                None => error.to_string(),
            })?;
        done += take;
        if last_said.elapsed() >= Duration::from_secs(5) || done == length {
            last_said = Instant::now();
            let secs = started.elapsed().as_secs_f64().max(0.001);
            say(format!(
                "read: {done} of {length} bytes ({:.1} MB/s)",
                done as f64 / secs / 1e6
            ));
        }
    }
    Ok(done)
}

/// Writes the raw image `image` (decoded already) through the flasher, verifies it on the board, and checks both
/// against the image's own SHA-256.
pub async fn write(
    flasher: &mut Flasher,
    image: &Path,
    say: &mut dyn FnMut(String),
) -> Result<(u64, String), String> {
    let size = std::fs::metadata(image)
        .map_err(|error| format!("{}: {error}", image.display()))?
        .len();
    let file = File::open(image).map_err(|error| format!("{}: {error}", image.display()))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 4 << 20];
    let mut at = 0u64;
    while at < size {
        let n = file
            .read_at(&mut buffer, at)
            .map_err(|error| format!("{}: {error}", image.display()))?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
        at += n as u64;
    }
    let want = hex(&hasher.finalize());
    say(format!(
        "write: {} ({size} bytes, sha256 {want})",
        image.display()
    ));
    let reader = tokio::fs::File::open(image)
        .await
        .map_err(|error| format!("{}: {error}", image.display()))?;
    let mut last = Instant::now();
    let mut progress = |p: Progress| {
        if last.elapsed() >= Duration::from_secs(5) {
            last = Instant::now();
            eprintln!("atlas: {:?} {} of {} bytes", p.phase, p.written, p.of);
        }
    };
    let (bytes, written) = flasher
        .write(reader, size, Some(want.clone()), &mut progress)
        .await
        .map_err(|error| error.to_string())?;
    if written != want || bytes != size {
        return Err(format!(
            "WRITE MISMATCH: the board wrote {bytes} bytes with sha256 {written}; the image is {size} bytes, {want}"
        ));
    }
    say(format!(
        "write: {bytes} bytes on the eMMC, sha256 {written}"
    ));
    let verified = flasher
        .verify(&mut progress)
        .await
        .map_err(|error| error.to_string())?;
    if verified != want {
        return Err(format!(
            "READ-BACK MISMATCH: the eMMC reads back as {verified}; the image is {want}"
        ));
    }
    say(format!(
        "verify: the eMMC reads back as {verified}, the image's sha256"
    ));
    Ok((bytes, verified))
}

/// Restarts the board: into its eMMC, or back into its boot ROM's USB boot (for this one boot).
pub async fn reboot(flasher: &mut Flasher, into: RebootInto) -> Result<(), String> {
    flasher
        .reboot(into)
        .await
        .map_err(|error| error.to_string())
}

/// What filesystem the first 4 KiB of a partition (`head`) say it holds.
#[must_use]
pub fn filesystem(head: &[u8]) -> String {
    if head.len() >= 2048 && u16::from_le_bytes([head[1024 + 0x38], head[1024 + 0x39]]) == 0xef53 {
        let raw = &head[1024 + 0x78..1024 + 0x88];
        let end = raw.iter().position(|byte| *byte == 0).unwrap_or(raw.len());
        return format!("ext4 \"{}\"", String::from_utf8_lossy(&raw[..end]));
    }
    if head.len() >= 2048
        && u32::from_le_bytes([head[1024], head[1025], head[1026], head[1027]]) == 0xe0f5_e1e2
    {
        return "EROFS".into();
    }
    if head.len() >= 512
        && head[510] == 0x55
        && head[511] == 0xaa
        && (&head[0x36..0x39] == b"FAT" || &head[0x52..0x55] == b"FAT")
    {
        let label = if &head[0x52..0x55] == b"FAT" {
            &head[0x47..0x52]
        } else {
            &head[0x2b..0x36]
        };
        return format!("FAT \"{}\"", String::from_utf8_lossy(label).trim());
    }
    "no filesystem Atlas reads".into()
}
