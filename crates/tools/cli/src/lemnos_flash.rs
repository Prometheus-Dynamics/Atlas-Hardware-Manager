//! First-flash over Orion using the Lemnos RAM flasher (`atlas-first-flash` + `atlas-rpiboot`).
//!
//! 1. Reads and validates the image once with `atlas-image` (`flash_manifest`), detecting xz vs
//!    raw from magic bytes (so content-addressed `.flash` files without a `.xz` extension work)
//!    and extracting board id, slot id, raw size, raw SHA-256, and optional signature record.
//! 2. Boots the board's USB boot ROM with the Lemnos flasher boot set (`atlas-rpiboot`), when
//!    the board is currently in its boot ROM.
//! 3. Reaches the running flasher over Orion at its deterministic `serial-hash-v1` USB network
//!    address (`orion+tcp://<ip>:9200`), waits for `hello.state = flasher` matching the board's
//!    serial, pushes the manifest and streams the image into `system.flash/1`, runs on-board
//!    `system.flash.verify`, and optionally asks `system.reboot.reboot` to restart into eMMC.

use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use atlas_files::PushKind;
use atlas_first_flash::{OrionFlasher, Scheme, SerialReach};
use atlas_flash_flow::{Flasher, ImagePlan, StepError, Stream, Target, WritePhase, WriteProgress};
use atlas_image::SignatureState;
use atlas_jobs::{Backoff, DeviceHolds, Events, JobKind, JobTiming, Jobs};
use atlas_session::{Pause, Presence, Sessions};
use atlas_usb::UsbBus;

use crate::boot_rom::boot_rom;
use crate::flash::Outcome;
use crate::ids::Ids;
use crate::sysfs::Host;

/// Standard 6-byte xz stream header magic (`\xFD7zXZ\x00`).
const XZ_MAGIC: [u8; 6] = [0xfd, b'7', b'z', b'X', b'Z', 0x00];

/// Upper bound on backoff while polling for the flasher node to answer on Orion.
const MAX_FIND_BACKOFF: Duration = Duration::from_secs(5);

/// Minimum interval between progress lines of the same write phase.
const PROGRESS_INTERVAL: Duration = Duration::from_secs(2);

/// Options for flashing a board through the Lemnos + Orion RAM flasher.
#[derive(Clone, Debug)]
pub struct Options {
    /// The first-flash image to write (`.flash`, `.img.xz`, or raw `.img`).
    pub image: PathBuf,
    /// Board serial: either the 8-hex USB boot ROM serial or the full 16-hex SoC serial.
    pub board: String,
    /// Optional expected SHA-256 of the decoded raw image; checked before anything is sent.
    pub sha256: Option<String>,
    /// Folder holding the Lemnos flasher boot set (`bootfiles.bin`, `boot.img`, `config.txt`).
    pub boot_set: PathBuf,
    /// Whether to request `system.reboot.reboot` after write + on-board verify succeed.
    pub restart: bool,
    /// How long to wait for the flasher Orion node after serving the boot set.
    pub timeout: Duration,
}

/// Image metadata extracted before touching the board.
#[derive(Clone, Debug)]
pub struct InspectedImage {
    pub plan: ImagePlan,
    pub signed_by: Option<String>,
    /// The product the image's slot names (`slot.json`'s `product`), when it names one.
    pub product: Option<String>,
}

/// Blocking sleep implementation for `atlas-session` retry loops.
#[derive(Debug)]
struct Sleep;

impl Pause for Sleep {
    fn pause(&self, delay: Duration, stop: &AtomicBool) {
        let end = Instant::now() + delay;
        while !stop.load(Ordering::SeqCst) && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

/// Unique temporary directory under `std::env::temp_dir()`, removed on drop.
struct ScratchDir(PathBuf);

impl ScratchDir {
    fn create(prefix: &str) -> Result<Self, String> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("{prefix}-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&path).map_err(|error| {
            format!(
                "cannot create scratch directory {}: {error}",
                path.display()
            )
        })?;
        Ok(Self(path))
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for ScratchDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Detects whether `path` is an xz-compressed stream (`.flash` / `.img.xz`) or a plain raw image
/// from its leading magic bytes, independent of filename extension.
///
/// # Errors
///
/// Returns an error if the file cannot be opened or read.
pub fn detect_stream(path: &Path) -> Result<Stream, String> {
    let mut file =
        File::open(path).map_err(|error| format!("cannot open {}: {error}", path.display()))?;
    let mut header = [0u8; 6];
    let mut read = 0;
    while read < header.len() {
        let n = file
            .read(&mut header[read..])
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        if n == 0 {
            break;
        }
        read += n;
    }
    if read == XZ_MAGIC.len() && header == XZ_MAGIC {
        Ok(Stream::Xz)
    } else {
        Ok(Stream::Raw)
    }
}

/// Reads and validates a first-flash image once with `atlas-image`, returning its `ImagePlan`.
///
/// # Errors
///
/// Returns an error if the image cannot be read, fails `atlas-image::flash_manifest` validation,
/// or disagrees with `expected_sha256`.
pub fn inspect_image(path: &Path, expected_sha256: Option<&str>) -> Result<InspectedImage, String> {
    let stream = detect_stream(path)?;
    let scratch = ScratchDir::create("atlas-image-inspect")?;
    let flash = atlas_image::flash_manifest(path, scratch.path(), None)
        .map_err(|error| format!("reading image {}: {error}", path.display()))?;
    let sha256 = flash.manifest.image_sha256().to_owned();
    if let Some(expected) = expected_sha256 {
        let want = expected.trim().to_ascii_lowercase();
        if sha256 != want {
            return Err(format!(
                "image {} raw SHA-256 is {sha256}, not the expected {want}; nothing was sent",
                path.display()
            ));
        }
    }
    let (signature, signed_by) = match &flash.signature {
        SignatureState::Unsigned => (None, None),
        SignatureState::Signed { key_id, record } => {
            (Some(hex(&record.to_bytes())), Some(hex(key_id)))
        }
    };
    let slot = flash.slots.first().cloned().unwrap_or_default();
    let plan = ImagePlan {
        file: path.display().to_string(),
        board: flash.manifest.board().to_owned(),
        slot,
        raw_size: flash.manifest.image_size(),
        sha256,
        stream,
        signature,
    };
    Ok(InspectedImage {
        plan,
        signed_by,
        product: flash.product.clone(),
    })
}

/// The one line that says what an inspected image is: board, slot, size, digest, stream and its first-flash record.
#[must_use]
pub fn image_line(inspected: &InspectedImage) -> String {
    let plan = &inspected.plan;
    let stream_name = match plan.stream {
        Stream::Xz => "xz",
        Stream::Raw => "raw",
    };
    // This is the first-flash record (the file's second stream), which the board checks in `system.flash/1`. It is
    // not the slot's own signature (`slots/<id>.sig` inside the image), which the board checks on a slot install:
    // an image whose slot is signed commonly has no first-flash record, so the line names which one it means.
    // Atlas reads the record's key id; it does not verify the record (the board does).
    let sig_desc = match &inspected.signed_by {
        Some(key_id) => format!("first-flash-signature=key {key_id}"),
        None => "first-flash-signature=none".to_owned(),
    };
    format!(
        "image: board={} slot={} raw={} B ({:.2} MiB) sha256={} stream={} {}",
        plan.board,
        plan.slot,
        plan.raw_size,
        plan.raw_size as f64 / (1024.0 * 1024.0),
        plan.sha256,
        stream_name,
        sig_desc,
    )
}

fn phase_word(phase: WritePhase) -> &'static str {
    match phase {
        WritePhase::Receiving => "receiving",
        WritePhase::Writing => "writing",
        WritePhase::Verifying => "verifying",
    }
}

/// Boots the board into the Lemnos RAM flasher (if in USB boot ROM), writes and verifies the
/// image over Orion (`system.flash/1`), and optionally reboots into eMMC.
///
/// # Errors
///
/// Returns a plain-text explanation if image inspection, USB boot, flasher discovery, write,
/// verification, or reboot fails.
pub async fn run(
    host: &Host,
    bus: &dyn UsbBus,
    ids: &Ids,
    options: &Options,
    say: Arc<dyn Fn(String) + Send + Sync>,
) -> Result<Outcome, String> {
    // Derive the board's serial-hash-v1 Orion address first so a bad serial fails immediately.
    let scheme = Scheme::built_in()?;
    let peer = scheme.peer(&options.board)?;

    // Validate the image and build its transport manifest before touching the board.
    say(format!("image: inspecting {}", options.image.display()));
    let image_path = options.image.clone();
    let expected_sha256 = options.sha256.clone();
    let inspected =
        tokio::task::spawn_blocking(move || inspect_image(&image_path, expected_sha256.as_deref()))
            .await
            .map_err(|error| format!("image inspection task failed: {error}"))??;

    say(image_line(&inspected));
    let plan = inspected.plan;

    // Step 1: Boot the board from USB boot ROM into the Lemnos RAM flasher if it is in ROM mode.
    let mut boot_say = |line: String| say(line);
    if boot_rom(
        host,
        bus,
        ids,
        &options.board,
        &options.boot_set,
        &mut boot_say,
    )
    .await?
    {
        say(format!(
            "boot: served; waiting up to {} s for the Lemnos flasher at {peer}",
            options.timeout.as_secs()
        ));
    } else if let Ok(Some(disk)) = crate::sysfs::for_board(host, &ids.gadgets, None, &options.board)
    {
        return Err(format!(
            "board {} runs its storage gadget (disk {}), not the Lemnos flasher: put it in USB boot again (hold its boot button, plug it in), or give --storage-gadget to write through that with no check that the image is for the board",
            options.board, disk.name
        ));
    } else {
        say(format!(
            "boot: no boot ROM for {}; waiting up to {} s for an already-running Lemnos flasher at {peer}",
            options.board,
            options.timeout.as_secs()
        ));
    }

    // Step 2: Reach the flasher over Orion on its serial-hash-v1 address.
    let scratch = ScratchDir::create("atlas-lemnos-flash-jobs")?;
    let sessions = Arc::new(Sessions::new(Arc::new(Sleep)));
    let kind = PushKind::new();
    let kinds: Vec<Arc<dyn JobKind>> = vec![kind.clone()];
    let timing = JobTiming {
        step_timeout: Duration::from_secs(24 * 60 * 60),
        backoff: Backoff {
            first: Duration::from_secs(1),
            cap: Duration::from_secs(5),
        },
    };
    let jobs = Jobs::open(
        scratch.path().join("jobs.json"),
        kinds,
        Events::new(1024),
        timing,
        DeviceHolds::new(),
    )
    .await
    .map_err(|error| format!("jobs store: {error}"))?;

    let target = Target {
        key: format!("usb:{}", options.board.to_ascii_lowercase()),
        board: plan.board.clone(),
        family: "usb".to_owned(),
        port: peer.to_string(),
    };
    let finder = OrionFlasher::new(SerialReach::new(scheme, Arc::clone(&sessions)), kind, jobs);

    let deadline = Instant::now() + options.timeout;
    let mut wait = Duration::from_secs(1);
    let mut last_note = String::new();
    let say_ref: &(dyn Fn(String) + Send + Sync) = say.as_ref();
    let flash = loop {
        match finder.find(&target, say_ref).await {
            Ok(flash) => break flash,
            Err(StepError::Again(words)) => {
                if Instant::now() >= deadline {
                    return Err(format!(
                        "the Lemnos flasher at {peer} did not answer within {} s ({words})",
                        options.timeout.as_secs()
                    ));
                }
                if words != last_note {
                    say(format!("flasher: waiting ({words})"));
                    last_note = words;
                }
                tokio::time::sleep(wait).await;
                wait = (wait * 2).min(MAX_FIND_BACKOFF);
            }
            Err(StepError::Refused(words)) => return Err(format!("flasher refused: {words}")),
            Err(StepError::Cancelled) => return Err("flash cancelled".to_owned()),
        }
    };

    // Step 3: Push manifest, stream image, and verify on-board through system.flash/1.
    // Watch session presence during the write so a vanished board (USB disconnect / power drop)
    // is reported immediately and aborts cleanly instead of spinning forever on WaitingForBoard.
    let disconnect_grace = options.timeout.min(Duration::from_secs(30));
    let (lost_tx, mut lost_rx) = tokio::sync::oneshot::channel::<String>();
    let presence_task = sessions.handle(&peer).map(|handle| {
        let say_presence = Arc::clone(&say);
        tokio::spawn(async move {
            let mut watch = handle.watch();
            let mut lost_since: Option<(Instant, String)> = None;
            loop {
                let state = watch.borrow_and_update().clone();
                match state {
                    Presence::Found(_) => {
                        if lost_since.take().is_some() {
                            say_presence("flasher: reconnected".to_owned());
                        }
                    }
                    Presence::Lost(reason) if lost_since.is_none() => {
                        say_presence(format!("flasher: connection lost ({reason})"));
                        lost_since = Some((Instant::now(), reason.to_string()));
                    }
                    _ => {}
                }
                if let Some((since, reason)) = &lost_since {
                    let elapsed = since.elapsed();
                    if elapsed >= disconnect_grace {
                        let _ = lost_tx.send(format!(
                            "board disconnected during write ({reason}) and did not return within {} s",
                            disconnect_grace.as_secs()
                        ));
                        return;
                    }
                    let wait = disconnect_grace.saturating_sub(elapsed);
                    let _ = tokio::time::timeout(wait, watch.changed()).await;
                } else if watch.changed().await.is_err() {
                    return;
                }
            }
        })
    });

    let progress_state: Mutex<Option<(WritePhase, u64, Instant)>> = Mutex::new(None);
    let progress_say = Arc::clone(&say);
    let progress = move |update: WriteProgress| {
        let now = Instant::now();
        let finished = update.total > 0 && update.done >= update.total;
        let should_log = {
            let mut guard = progress_state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            match *guard {
                Some((prev_phase, prev_done, _))
                    if prev_phase == update.phase && prev_done == update.done =>
                {
                    false
                }
                Some((prev_phase, _, prev_time))
                    if prev_phase == update.phase
                        && !finished
                        && now.duration_since(prev_time) < PROGRESS_INTERVAL =>
                {
                    false
                }
                _ => {
                    *guard = Some((update.phase, update.done, now));
                    true
                }
            }
        };
        if should_log {
            let pct = if update.total > 0 {
                (update.done as f64 / update.total as f64) * 100.0
            } else {
                0.0
            };
            progress_say(format!(
                "{}: {:.2} / {:.2} MiB ({:.1}%)",
                phase_word(update.phase),
                update.done as f64 / (1024.0 * 1024.0),
                update.total as f64 / (1024.0 * 1024.0),
                pct,
            ));
        }
    };

    let report = tokio::select! {
        result = flash.write(&plan, &progress, say_ref) => {
            if let Some(task) = presence_task {
                task.abort();
            }
            result.map_err(|error| match error {
                StepError::Again(words) | StepError::Refused(words) => {
                    format!("write failed: {words}")
                }
                StepError::Cancelled => "write cancelled".to_owned(),
            })?
        }
        Ok(reason) = &mut lost_rx => {
            return Err(format!("write aborted: {reason}"));
        }
    };
    say(format!(
        "write: done: {} B written, {} B verified ({})",
        report.written, report.verified, report.signature
    ));

    // Step 4: Reboot into eMMC unless --no-restart was requested.
    let restarted = if options.restart {
        flash.reboot(say_ref).await.map_err(|error| match error {
            StepError::Again(words) | StepError::Refused(words) => {
                format!("reboot failed: {words}")
            }
            StepError::Cancelled => "reboot cancelled".to_owned(),
        })?;
        say("reboot: requested; board is starting its new image".to_owned());
        Some("system.reboot.reboot".to_owned())
    } else {
        say("reboot: skipped (--no-restart)".to_owned());
        None
    };

    Ok(Outcome {
        disk: "emmc".to_owned(),
        port: peer.to_string(),
        gadget_serial: options.board.clone(),
        bytes: report.written,
        sha256: plan.sha256.clone(),
        read_back_sha256: plan.sha256,
        restarted,
        ..Outcome::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serial_hash_v1_maps_eight_hex_boot_rom_serial_to_same_peer() {
        let scheme = Scheme::built_in().expect("built-in addressing scheme");
        let short = scheme.peer("b00a37bc").expect("8-hex serial");
        let full = scheme.peer("0708c973b00a37bc").expect("16-hex serial");
        assert_eq!(short, full);
        assert_eq!(short.to_string(), "orion+tcp://172.31.12.81:9200");
    }

    #[test]
    fn detect_stream_checks_magic_not_filename_extension() {
        let scratch = ScratchDir::create("atlas-detect-stream-test").expect("scratch");
        let xz_no_ext = scratch.path().join("6feabefe");
        std::fs::write(&xz_no_ext, [0xfd, b'7', b'z', b'X', b'Z', 0x00, 0x01]).expect("write xz");
        assert_eq!(detect_stream(&xz_no_ext).expect("detect"), Stream::Xz);

        let raw_named_xz = scratch.path().join("actually-raw.xz");
        std::fs::write(&raw_named_xz, b"not an xz header").expect("write raw");
        assert_eq!(detect_stream(&raw_named_xz).expect("detect"), Stream::Raw);
    }
}
