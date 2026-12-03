//! The storage-gadget way of flashing a board, as the flash flow's seams (`atlas-flash-flow`; ruling A, 2026-11-30:
//! one engine for `atlas flash` and the app, on the path that has worked on a board).
//!
//! - **Loader** (step 3): the board's boot ROM is booted with the storage gadget's boot files, or the gadget is already
//!   up. [`GadgetHost::boot`].
//! - **Flasher** (step 4): the gadget's disk, on the boot ROM's USB port with a serial ending in the board's, waited
//!   for up to [`GadgetFlash::with_wait`]. A family with no storage gadget never gets here: its host refuses at
//!   step 3 or its flasher refuses at step 4 ([`NoGadget`]).
//! - **Write** (step 5): `atlas-disk`'s pipeline on the gadget's disk (every segment written, flushed and read back),
//!   then the whole written range read again from the medium and hashed. A read-back that does not match is refused:
//!   it waits for the person, and trying again writes the whole image again (the write starts from offset 0).
//! - **Restart and first boot** (step 6): the host restarts the board into its new image ([`GadgetHost::restart`]),
//!   then the board is watched until it runs the slot ([`GadgetHost::running`]). The wait says how long it has been.
//!
//! The computer this runs on is the [`GadgetHost`]: on Linux the CLI's (sysfs, its udev rule, rpiboot over nusb), and
//! in the app's simulated world one over its simulated disks. Nothing here names a family, a board or a USB id.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use async_trait::async_trait;
use atlas_disk::{
    Acknowledgement, Disk, Platform, ResumePolicy, WriteOptions, WriteProgress as DiskProgress,
    WriteRequest,
};
use atlas_flash_flow::{
    FirstFlash, Flasher, ImagePlan, Loaded, Loader, Say, SlotWatch, StepError, Target, WritePhase,
    WriteProgress, WriteReport,
};
use tokio::time::Instant;

/// A board's storage gadget: its disk, as the host found it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gadget {
    /// The disk's name: `sdb`.
    pub name: String,
    /// The node written to: `/dev/sdb`.
    pub node: PathBuf,
    /// The USB port it is on.
    pub port: String,
    /// The gadget's USB serial; it ends in the board's.
    pub serial: String,
    pub size_bytes: u64,
    /// The kernel's removable flag. A storage gadget says it is removable.
    pub removable: bool,
}

/// The disk pipeline's view of one gadget: its platform, the disk as chosen, and the host's acknowledgement.
pub struct Medium {
    pub platform: Arc<dyn Platform>,
    pub disk: Disk,
    pub acknowledgement: Acknowledgement,
}

impl std::fmt::Debug for Medium {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Medium")
            .field("disk", &self.disk)
            .finish_non_exhaustive()
    }
}

/// The computer the flash runs on.
#[async_trait]
pub trait GadgetHost: Send + Sync + 'static {
    /// The driver family whose boards this flashes (the family of the target's key).
    fn family(&self) -> &str;
    /// What the family's boot ROM is called on the page.
    fn label(&self) -> &str;
    /// Step 3: boots the target's boot ROM with the storage gadget's boot files. `Ok(None)` when the gadget is already
    /// up and nothing was sent.
    async fn boot(&self, target: &Target, say: &Say<'_>) -> Result<Option<Loaded>, StepError>;
    /// Step 4, one look: the target's gadget disk when it is up, `None` while it is not.
    async fn gadget(&self, target: &Target) -> Result<Option<Gadget>, StepError>;
    /// The disk pipeline for `gadget`. Checks this user may write it, naming the fix when not.
    fn medium(&self, gadget: &Gadget) -> Result<Medium, StepError>;
    /// The SHA-256 (lowercase hex) of the first `len` bytes `gadget` holds, read from the medium. Blocking.
    fn read_back(&self, gadget: &Gadget, len: u64) -> Result<String, String>;
    /// Restarts the board into its new image. The flow asks once.
    async fn restart(&self, gadget: &Gadget, say: &Say<'_>) -> Result<(), StepError>;
    /// Whether the board runs `slot` now: the words for the page when it does, `None` while it does not.
    async fn running(&self, target: &Target, slot: &str) -> Result<Option<String>, StepError>;
    /// Told what a write through the flow proved, once it is proven (for a host that reports it). Nothing by default.
    fn wrote(&self, _gadget: &Gadget, _written: &Written) {}
    /// Whether the caller asked to wipe (zero) residual storage past the written image (`--wipe`).
    /// Off by default so compact images write fast.
    fn wipe(&self) -> bool {
        false
    }
    /// Zeroes residual storage on `gadget` from byte offset `from` to `gadget.size_bytes`. Blocking.
    /// Called only when [`GadgetHost::wipe`] is `true`. Returns the number of bytes wiped.
    fn wipe_tail(
        &self,
        _gadget: &Gadget,
        _from: u64,
        _say: &dyn Fn(String),
        _progress: &dyn Fn(WriteProgress),
        _cancel: &AtomicBool,
    ) -> Result<u64, StepError> {
        Err(StepError::Refused(
            "this host does not support wiping residual storage (--wipe)".to_owned(),
        ))
    }
}

/// How long step 4 waits for the gadget by default, after a boot.
pub const GADGET_WAIT: Duration = Duration::from_secs(60);
/// How often step 4 and the first boot look again.
const LOOK_EVERY: Duration = Duration::from_millis(500);

/// The flow's loader, flasher and first-boot watch over one [`GadgetHost`].
pub struct GadgetFlash<H> {
    host: Arc<H>,
    wait: Duration,
    look: Duration,
    /// Whether step 3 booted the board this time (step 4 then waits for the gadget and says so).
    booted: AtomicBool,
    /// When the restart was asked for, for the first boot's words. The write sets it; the watch reads it.
    restarted: Arc<Mutex<Option<Instant>>>,
}

impl<H> std::fmt::Debug for GadgetFlash<H> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GadgetFlash")
            .field("wait", &self.wait)
            .finish_non_exhaustive()
    }
}

impl<H: GadgetHost> GadgetFlash<H> {
    #[must_use]
    pub fn new(host: Arc<H>) -> Arc<Self> {
        Self::with_wait(host, GADGET_WAIT, LOOK_EVERY)
    }

    /// With step 4's wait for the gadget and how often it and the first boot look again.
    #[must_use]
    pub fn with_wait(host: Arc<H>, wait: Duration, look: Duration) -> Arc<Self> {
        Arc::new(Self {
            host,
            wait,
            look,
            booted: AtomicBool::new(false),
            restarted: Arc::new(Mutex::new(None)),
        })
    }

    /// The host this runs on.
    pub fn host(&self) -> &Arc<H> {
        &self.host
    }
}

/// The serial in a board key (`family:serial`), or the whole key.
fn serial_of(target: &Target) -> &str {
    target
        .key
        .split_once(':')
        .map_or(target.key.as_str(), |(_, serial)| serial)
}

#[async_trait]
impl<H: GadgetHost> Loader for GadgetFlash<H> {
    fn family(&self) -> &str {
        self.host.family()
    }

    fn label(&self) -> &str {
        self.host.label()
    }

    async fn load(&self, target: &Target, say: &Say<'_>) -> Result<Loaded, StepError> {
        match self.host.boot(target, say).await? {
            Some(loaded) => {
                self.booted.store(true, Ordering::SeqCst);
                Ok(loaded)
            }
            None => {
                self.booted.store(false, Ordering::SeqCst);
                Ok(Loaded {
                    words: "the storage gadget is already up; nothing was sent".to_owned(),
                    facts: Vec::new(),
                })
            }
        }
    }
}

#[async_trait]
impl<H: GadgetHost> Flasher for GadgetFlash<H> {
    async fn find(&self, target: &Target, say: &Say<'_>) -> Result<Arc<dyn FirstFlash>, StepError> {
        let booted = self.booted.load(Ordering::SeqCst);
        if booted {
            say(format!(
                "boot: done; waiting up to {} s for the storage gadget on USB {}",
                self.wait.as_secs(),
                target.port
            ));
        }
        let started = Instant::now();
        loop {
            if let Some(gadget) = self.host.gadget(target).await?
                && gadget.size_bytes > 0
            {
                say(if booted {
                    format!(
                        "board: storage gadget {} on USB {} (serial {}), {} bytes, after {} s",
                        gadget.name,
                        gadget.port,
                        gadget.serial,
                        gadget.size_bytes,
                        started.elapsed().as_secs()
                    )
                } else {
                    format!(
                        "board: storage gadget {} on USB {} (serial {}), already up",
                        gadget.name, gadget.port, gadget.serial
                    )
                });
                return Ok(Arc::new(GadgetWrite {
                    host: Arc::clone(&self.host),
                    gadget,
                    restarted: Arc::clone(&self.restarted),
                }));
            }
            if started.elapsed() >= self.wait {
                return Err(StepError::Again(format!(
                    "the board took the boot files but no storage gadget with a serial ending in {} came up on USB {} within {} s",
                    serial_of(target),
                    target.port,
                    self.wait.as_secs()
                )));
            }
            tokio::time::sleep(self.look).await;
        }
    }
}

#[async_trait]
impl<H: GadgetHost> SlotWatch for GadgetFlash<H> {
    async fn booted(
        &self,
        target: &Target,
        slot: &str,
        say: &Say<'_>,
    ) -> Result<String, StepError> {
        let since = *self
            .restarted
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get_or_insert_with(Instant::now);
        let started = Instant::now();
        loop {
            if let Some(words) = self.host.running(target, slot).await? {
                return Ok(words);
            }
            // One look per attempt's worth of waiting: the flow's backoff decides when to look again after this.
            if started.elapsed() >= self.wait {
                let waited = since.elapsed().as_secs();
                say(format!(
                    "boot: the board is not running {slot} yet, {waited} s after its restart"
                ));
                return Err(StepError::Again(format!(
                    "the board has not come back running {slot}: {waited} s since its restart"
                )));
            }
            tokio::time::sleep(self.look).await;
        }
    }
}

/// Step 5 and the restart, on one gadget.
struct GadgetWrite<H> {
    host: Arc<H>,
    gadget: Gadget,
    /// Set when the restart is asked for.
    restarted: Arc<Mutex<Option<Instant>>>,
}

/// Sets the write's cancel flag when the step is dropped (the person cancelled): the blocking write stops at its
/// next segment instead of running on.
struct CancelOnDrop(Arc<AtomicBool>);

impl Drop for CancelOnDrop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

/// What the blocking write sends back while it runs.
enum Note {
    Line(String),
    Progress(WriteProgress),
}

/// What a gadget write proved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Written {
    /// The bytes written: the decoded image's size.
    pub bytes: u64,
    /// The decoded image's SHA-256, lowercase hex.
    pub sha256: String,
    /// The SHA-256 of the same range read back whole from the medium; equal to `sha256`.
    pub read_back: String,
    /// Residual bytes zeroed past `bytes` when `--wipe` was requested (`0` by default).
    pub wiped_bytes: u64,
}

/// Step 5 on `gadget`, blocking: the disk pipeline writes `image` (each segment written, flushed and read back), the
/// decoded image is held to `expected` when one is given (empty: none), and the whole range is read back from the
/// medium and hashed. `say` takes the lines `atlas flash` prints; `progress` the board's phases. `cancel` stops the
/// write at its next segment.
///
/// # Errors
///
/// [`StepError::Refused`] when it will not change by itself (not a removable disk, no access, the image is not the one
/// named, the read-back does not match); [`StepError::Again`] when the write or the read failed and can be made again
/// from offset 0; [`StepError::Cancelled`] once `cancel` is set.
pub fn write_gadget<H: GadgetHost + ?Sized>(
    host: &H,
    gadget: &Gadget,
    image: &Path,
    expected: &str,
    say: &dyn Fn(String),
    progress: &dyn Fn(WriteProgress),
    cancel: &AtomicBool,
) -> Result<Written, StepError> {
    if !gadget.removable {
        return Err(StepError::Refused(format!(
            "{} does not say it is removable; a storage gadget does",
            gadget.name
        )));
    }
    let medium = host.medium(gadget)?;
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
        gadget.node.display(),
        gadget.size_bytes
    ));
    let mut last = 0u64;
    let mut on_progress = |now: DiskProgress| {
        if let DiskProgress::Writing {
            input_done,
            input_total,
            written,
        } = now
            && input_total > 0
        {
            progress(WriteProgress {
                phase: WritePhase::Writing,
                done: input_done,
                total: input_total,
            });
            let percent = input_done * 100 / input_total;
            if percent >= last + 10 {
                last = percent - percent % 10;
                say(format!("write: {percent} % ({written} bytes proven)"));
            }
        }
    };
    let report = atlas_disk::write_disk(
        Arc::clone(&medium.platform),
        &medium.disk,
        medium.acknowledgement,
        &request,
        &mut on_progress,
        cancel,
    )
    .map_err(|error| {
        if cancel.load(Ordering::SeqCst) {
            StepError::Cancelled
        } else {
            // A write can be made again from offset 0: a lost disk or a short write changes by itself.
            StepError::Again(format!("the write failed: {error}"))
        }
    })?;
    say(format!(
        "write: done, {} bytes in {} s, every segment read back; decoded image sha256 {}",
        report.bytes_written, report.seconds, report.sha256
    ));
    let expected = expected.trim();
    if !expected.is_empty() && !expected.eq_ignore_ascii_case(&report.sha256) {
        return Err(StepError::Refused(format!(
            "the image decodes to sha256 {}, not the {expected} given: it is not the image named",
            report.sha256
        )));
    }
    let wiped_bytes = if host.wipe() {
        host.wipe_tail(gadget, report.bytes_written, say, progress, cancel)?
    } else {
        0
    };
    progress(WriteProgress {
        phase: WritePhase::Verifying,
        done: 0,
        total: report.bytes_written,
    });
    let back = host
        .read_back(gadget, report.bytes_written)
        .map_err(StepError::Again)?;
    if back != report.sha256 {
        return Err(StepError::Refused(format!(
            "READ-BACK MISMATCH: {} holds sha256 {back} over its first {} bytes, the image is {}",
            gadget.node.display(),
            report.bytes_written,
            report.sha256
        )));
    }
    progress(WriteProgress {
        phase: WritePhase::Verifying,
        done: report.bytes_written,
        total: report.bytes_written,
    });
    say(format!(
        "verify: {} read back whole from the medium, sha256 {back}: matches",
        gadget.node.display()
    ));
    Ok(Written {
        bytes: report.bytes_written,
        sha256: report.sha256,
        read_back: back,
        wiped_bytes,
    })
}

#[async_trait]
impl<H: GadgetHost> FirstFlash for GadgetWrite<H> {
    async fn write(
        &self,
        image: &ImagePlan,
        progress: &(dyn Fn(WriteProgress) + Send + Sync),
        say: &Say<'_>,
    ) -> Result<WriteReport, StepError> {
        let cancel = Arc::new(AtomicBool::new(false));
        let _guard = CancelOnDrop(Arc::clone(&cancel));
        let (notes, mut heard) = tokio::sync::mpsc::unbounded_channel();
        let (host, gadget) = (Arc::clone(&self.host), self.gadget.clone());
        let (file, expected) = (PathBuf::from(&image.file), image.sha256.clone());
        let mut writing = tokio::task::spawn_blocking(move || {
            let say = |line: String| {
                let _ = notes.send(Note::Line(line));
            };
            let progress = |now: WriteProgress| {
                let _ = notes.send(Note::Progress(now));
            };
            write_gadget(
                host.as_ref(),
                &gadget,
                &file,
                &expected,
                &say,
                &progress,
                &cancel,
            )
            .inspect(|written| host.wrote(&gadget, written))
            .map(|written| WriteReport {
                written: written.bytes,
                verified: written.bytes,
                signature: format!("sha256 {}", written.read_back),
                elapsed_ms: 0,
            })
        });
        loop {
            tokio::select! {
                note = heard.recv() => match note {
                    Some(Note::Line(line)) => say(line),
                    Some(Note::Progress(now)) => progress(now),
                    None => {}
                },
                ended = &mut writing => {
                    while let Ok(note) = heard.try_recv() {
                        match note {
                            Note::Line(line) => say(line),
                            Note::Progress(now) => progress(now),
                        }
                    }
                    return ended.unwrap_or_else(|error| {
                        Err(StepError::Again(format!("the write stopped: {error}")))
                    });
                }
            }
        }
    }

    async fn reboot(&self, say: &Say<'_>) -> Result<(), StepError> {
        *self
            .restarted
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(Instant::now());
        self.host.restart(&self.gadget, say).await
    }
}

/// The flasher of a family that has no storage gadget in this build: step 4 is refused in words, so the flow waits
/// for the person instead of looking for a gadget that cannot come.
#[derive(Debug, Clone)]
pub struct NoGadget {
    /// What the family's boot ROM is called on the page.
    pub label: String,
}

#[async_trait]
impl Flasher for NoGadget {
    async fn find(
        &self,
        _target: &Target,
        _say: &Say<'_>,
    ) -> Result<Arc<dyn FirstFlash>, StepError> {
        Err(StepError::Refused(format!(
            "this build has no storage gadget or flasher image for a {}; the loader ran in RAM and nothing was written",
            self.label
        )))
    }
}

#[async_trait]
impl SlotWatch for NoGadget {
    async fn booted(
        &self,
        _target: &Target,
        _slot: &str,
        _say: &Say<'_>,
    ) -> Result<String, StepError> {
        Err(StepError::Refused(
            "this build has no way to watch this family's first boot".to_owned(),
        ))
    }
}
