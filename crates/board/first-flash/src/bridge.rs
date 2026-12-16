//! The first-flash write as Lemnos's bridge takes it, over a [`FlasherBoard`]: the manifest pushed, then the image
//! streamed into `system.flash/1`'s write, its answer read as fields, `verify` run, and the restart asked for.
//! The ring indicator (`indicator/1`, see [`crate::indicator`]) shows each state while it runs.

use std::future::Future;
use std::io::Cursor;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use async_trait::async_trait;
use atlas_files::PushSource;
use atlas_flash_flow::{
    FirstFlash, ImagePlan, Say, StepError, WritePhase, WriteProgress, WriteReport,
};

use crate::indicator::{self, Throttle};
use crate::wire;

/// The flasher board file's first-flash device (Lemnos `testing/boards/bcm2712-flasher.toml`, `id = "flash"`).
/// It names the image's file sink (`lemnos/<device>/<name>`) only: the calls are made by contract
/// (see [`VERIFY`] and [`REBOOT`]), never by this id.
pub const FLASH_DEVICE: &str = "flash";
/// `system.flash/1`'s `verify`: the job that checks the written image (Lemnos's contract method).
// board: Lemnos b32cff0d contracts/system-flash/src/lib.rs:64 (verify)
pub const VERIFY: &str = "system.flash.verify";
/// `system.reboot/1`'s `reboot`: the restart after the write.
// board: Lemnos b32cff0d contracts/system-reboot/src/lib.rs:12 (reboot)
pub const REBOOT: &str = "system.reboot.reboot";
/// `indicator/1`'s `states`: the states the ring lists.
// board: Lemnos b32cff0d contracts/indicator/src/lib.rs:85 (states)
pub const INDICATOR_STATES: &str = "indicator.states";
/// `indicator/1`'s `set`: the ring shows a state at a progress.
// board: Lemnos b32cff0d contracts/indicator/src/lib.rs:80 (set)
pub const INDICATOR_SET: &str = "indicator.set";

/// How a call to the board went wrong.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CallError {
    /// It was not sent: there is no session yet. Trying again is safe.
    NotSent(String),
    /// It may have been sent, and its answer is lost: the session broke, or the board went quiet.
    Lost(String),
    /// The board answered no, or its answer is not one Atlas reads. It will not change by itself.
    Refused(String),
    /// It was sent and ended as failed on the board. A restart ends the run that asked for it this
    /// way too ("the program that runs it went away"), so for a restart the board's state decides.
    Ended(String),
}

impl CallError {
    fn into_step(self) -> StepError {
        match self {
            Self::NotSent(words) | Self::Lost(words) => StepError::Again(words),
            Self::Refused(words) | Self::Ended(words) => StepError::Refused(words),
        }
    }
}

/// Bytes done of a total, as a push or a job reports them.
pub type Bytes<'a> = dyn Fn(u64, u64) + Send + Sync + 'a;

/// The two things the write needs of a flasher's node. [`crate::OrionBoard`] is the real one.
#[async_trait]
pub trait FlasherBoard: Send + Sync {
    /// Pushes `source` to `destination` and returns the board's words with its commit. A lost session is waited for
    /// inside the push; an `Err` is the end of it. A board that takes nothing more for a while is told to `say`.
    async fn push(
        &self,
        destination: &str,
        source: Box<dyn PushSource>,
        progress: &Bytes<'_>,
        say: &Say<'_>,
    ) -> Result<String, StepError>;

    /// Runs the Lemnos method `name` (`system.<contract>.<method>`) with `words` through the bridge,
    /// on the device that carries its contract, and returns its output. `job` follows a long job to
    /// its end, with its bytes as progress.
    async fn call(
        &self,
        name: &str,
        words: &[&str],
        job: bool,
        progress: &Bytes<'_>,
    ) -> Result<Vec<u8>, CallError>;
}

/// The first-flash write through Lemnos's bridge on a flasher node.
#[derive(Debug)]
pub struct BridgeFlash<B> {
    board: B,
    flash: String,
}

impl<B: FlasherBoard> BridgeFlash<B> {
    /// The write on `board`, with the flasher board file's [`FLASH_DEVICE`] as the file sink's device.
    pub fn new(board: B) -> Self {
        Self::with_device(board, FLASH_DEVICE)
    }

    /// The write on `board`, with the board file's own device id for the file sink.
    pub fn with_device(board: B, flash: &str) -> Self {
        Self {
            board,
            flash: flash.to_owned(),
        }
    }

    /// The board this writes through.
    pub const fn board(&self) -> &B {
        &self.board
    }
}

impl<B: FlasherBoard> BridgeFlash<B> {
    /// The write's steps. A failure carries the ring state to show for it.
    async fn write_run(
        &self,
        image: &ImagePlan,
        progress: &(dyn Fn(WriteProgress) + Send + Sync),
        say: &Say<'_>,
        ring: &Ring,
        feed: &Feed,
        queued: &mut tokio::sync::mpsc::UnboundedReceiver<(&'static str, u16)>,
    ) -> Result<WriteReport, (StepError, &'static str)> {
        let manifest =
            wire::manifest(image).map_err(|words| (StepError::Refused(words), "image_refused"))?;
        let (manifest_to, image_to) = wire::destinations(&self.flash, image.stream);

        // The bridge reads the manifest when the image's push begins, so it goes first, every attempt.
        say(format!("sending the manifest to {manifest_to}"));
        let pushed = beside(
            &self.board,
            ring,
            say,
            queued,
            self.board.push(
                &manifest_to,
                Box::new(Cursor::new(manifest)),
                &|_, _| {},
                say,
            ),
        )
        .await;
        pushed.map_err(|error| {
            (
                at("sending the manifest", None, error.clone()),
                shown(&error),
            )
        })?;

        let file = std::fs::File::open(&image.file).map_err(|error| {
            (
                StepError::Refused(format!(
                    "the image {} cannot be opened: {error}",
                    image.file
                )),
                "image_refused",
            )
        })?;
        say(format!("streaming {} to {image_to}", image.file));
        // Each piece goes to the board's write before the board takes the next, so the bytes the board took are the
        // bytes it wrote (of the file as sent: compressed for xz).
        let writing = |done, total| {
            feed.record(done, total);
            progress(WriteProgress {
                phase: WritePhase::Writing,
                done,
                total,
            });
            feed.update("writing", done, total);
        };
        let answer = beside(
            &self.board,
            ring,
            say,
            queued,
            self.board.push(&image_to, Box::new(file), &writing, say),
        )
        .await
        .map_err(|error| {
            (
                at("streaming the image", feed.sent(), error.clone()),
                shown(&error),
            )
        })?;
        let committed = wire::committed(&answer).map_err(|words| {
            (
                at(
                    "reading the board's answer",
                    feed.sent(),
                    StepError::Refused(words),
                ),
                "write_failed",
            )
        })?;
        if committed.raw_bytes != image.raw_size {
            return Err((
                at(
                    "checking the bytes the board took",
                    feed.sent(),
                    StepError::Refused(format!(
                        "the board wrote {} bytes of an image of {}",
                        committed.raw_bytes, image.raw_size
                    )),
                ),
                "write_failed",
            ));
        }
        let signature = committed.outcome.words();
        say(format!(
            "the board wrote {} bytes; {signature}",
            committed.raw_bytes
        ));

        say("reading the image back on the board".to_owned());
        let verifying = |done, total| {
            progress(WriteProgress {
                phase: WritePhase::Verifying,
                done,
                total,
            });
            feed.update("verifying", done, total);
        };
        let output = beside(
            &self.board,
            ring,
            say,
            queued,
            self.board.call(VERIFY, &[], true, &verifying),
        )
        .await
        .map_err(|error| {
            let error = error.into_step();
            (
                at("reading the image back", None, error.clone()),
                shown(&error),
            )
        })?;
        let verified = wire::verified(&output).map_err(|words| {
            (
                at("checking the read-back", None, StepError::Refused(words)),
                "write_failed",
            )
        })?;
        if verified != image.raw_size {
            return Err((
                StepError::Refused(format!(
                    "the board read back {verified} bytes of an image of {}, so the write does not match",
                    image.raw_size
                )),
                "verify_mismatch",
            ));
        }
        say(format!(
            "the board read back {verified} bytes and they match"
        ));
        Ok(WriteReport {
            written: committed.raw_bytes,
            verified,
            signature: signature.to_owned(),
            elapsed_ms: 0,
        })
    }
}

/// Whether an indicator call refusal indicates another board driver (such as `system-flash`)
/// exclusively owns the ring rather than the board lacking a ring altogether.
fn owned_by_board(reason: &str) -> bool {
    let lower = reason.to_ascii_lowercase();
    lower.contains("not_permitted")
        || lower.contains("may drive it")
        || lower.contains("held by")
        || lower.contains("owned by")
        || lower.contains("busy")
}

/// The ring for one write: on only when the board lists every flash state and accepts updates,
/// asked once per write. If `system-flash` owns the board's indicator (`NOT_PERMITTED`), Atlas
/// yields cleanly and leaves the ring to the board.
struct Ring {
    on: AtomicBool,
}

impl Ring {
    async fn open<B: FlasherBoard>(board: &B, say: &Say<'_>) -> Self {
        let listed = match board.call(INDICATOR_STATES, &[], false, &|_, _| {}).await {
            Ok(bytes) => String::from_utf8(bytes).map_err(|_| "non-UTF-8 response".to_owned()),
            Err(CallError::Refused(why)) if owned_by_board(&why) => {
                say(format!(
                    "the ring is driven by the board ({why}); Atlas leaves it to the board"
                ));
                return Self {
                    on: AtomicBool::new(false),
                };
            }
            Err(error) => Err(format!("{error:?}")),
        };
        match listed {
            Err(reason) => {
                say(format!(
                    "the ring is not on this board ({reason}); the write runs without it"
                ));
                Self {
                    on: AtomicBool::new(false),
                }
            }
            Ok(text) => {
                let missing = indicator::missing_states(&text);
                if missing.is_empty() {
                    Self {
                        on: AtomicBool::new(true),
                    }
                } else {
                    say(format!(
                        "the ring does not list {} flash state(s) on this board; the write runs without it",
                        missing.len()
                    ));
                    Self {
                        on: AtomicBool::new(false),
                    }
                }
            }
        }
    }

    /// Shows `state` at `progress`. The ring is for a person to look at: its failure is never the write's.
    /// If the board refuses `indicator.set` (for example `NOT_PERMITTED` when `system-flash` owns
    /// the indicator), Atlas stops sending further updates for this write.
    async fn show<B: FlasherBoard>(
        &self,
        board: &B,
        say: &Say<'_>,
        state: &'static str,
        progress: u16,
    ) {
        if !self.on.load(Ordering::Relaxed) {
            return;
        }
        if let Ok([name, per_mille]) = indicator::set_words(state, progress)
            && let Err(CallError::Refused(why)) = board
                .call(INDICATOR_SET, &[&name, &per_mille], false, &|_, _| {})
                .await
            && self.on.swap(false, Ordering::Relaxed)
        {
            if owned_by_board(&why) {
                say(format!(
                    "the ring is driven by the board ({why}); Atlas leaves it to the board"
                ));
            } else {
                say(format!(
                    "the ring refused updates ({why}); the write runs without it"
                ));
            }
        }
    }
}

/// The updates the write queues for the ring. Progress comes from callbacks that cannot wait, so they queue each
/// throttled update and [`beside`] sends it. Also the last bytes the board took, for a failure's words.
struct Feed {
    queue: tokio::sync::mpsc::UnboundedSender<(&'static str, u16)>,
    throttle: Mutex<Throttle>,
    sent: Mutex<Option<(u64, u64)>>,
    /// The last per mille reached, throttled or not: what `write_failed` carries.
    reached: Mutex<u16>,
}

impl Feed {
    fn new() -> (
        Self,
        tokio::sync::mpsc::UnboundedReceiver<(&'static str, u16)>,
    ) {
        let (queue, queued) = tokio::sync::mpsc::unbounded_channel();
        (
            Self {
                queue,
                throttle: Mutex::new(Throttle::default()),
                sent: Mutex::new(None),
                reached: Mutex::new(0),
            },
            queued,
        )
    }

    /// A progress for `state`; a state without progress is queued at [`indicator::NO_PROGRESS`].
    fn update(&self, state: &'static str, done: u64, total: u64) {
        let progress = if indicator::TAKES_PROGRESS.contains(&state) {
            indicator::per_mille(done, total)
        } else {
            indicator::NO_PROGRESS
        };
        if let Ok(mut reached) = self.reached.lock() {
            *reached = progress.min(indicator::FULL_PROGRESS);
        }
        // A phase's last update always goes out, so the ring ends on the whole of the phase.
        let finished = total > 0 && done >= total;
        let admitted = finished
            || self
                .throttle
                .lock()
                .map(|mut throttle| throttle.admit(state, Instant::now()))
                .unwrap_or(true);
        if admitted {
            let _ = self.queue.send((state, progress));
        }
    }

    fn record(&self, done: u64, total: u64) {
        if let Ok(mut sent) = self.sent.lock() {
            *sent = Some((done, total));
        }
    }

    /// The last per mille the write reached, for `write_failed`.
    fn reached(&self) -> u16 {
        self.reached.lock().map(|reached| *reached).unwrap_or(0)
    }

    fn sent(&self) -> Option<(u64, u64)> {
        self.sent.lock().ok().and_then(|sent| *sent)
    }
}

/// Runs `work` while the ring's queued updates go out in order. Queued updates left at the end go out too.
async fn beside<B: FlasherBoard, T>(
    board: &B,
    ring: &Ring,
    say: &Say<'_>,
    queued: &mut tokio::sync::mpsc::UnboundedReceiver<(&'static str, u16)>,
    work: impl Future<Output = T>,
) -> T {
    tokio::pin!(work);
    loop {
        tokio::select! {
            out = &mut work => {
                while let Ok((state, progress)) = queued.try_recv() {
                    ring.show(board, say, state, progress).await;
                }
                return out;
            }
            Some((state, progress)) = queued.recv() => ring.show(board, say, state, progress).await,
        }
    }
}

/// The step's error with its phase and, for the stream, the bytes taken before it ended.
fn at(phase: &str, sent: Option<(u64, u64)>, error: StepError) -> StepError {
    let place = match sent {
        Some((done, total)) => format!("{phase} (after {done} of {total} bytes)"),
        None => phase.to_owned(),
    };
    match error {
        StepError::Again(words) => StepError::Again(format!("{place}: {words}")),
        StepError::Refused(words) => StepError::Refused(format!("{place}: {words}")),
        StepError::Cancelled => StepError::Cancelled,
    }
}

/// The ring state for a failed step: the board refusing the image is `image_refused`, a failure otherwise.
fn shown(error: &StepError) -> &'static str {
    match error {
        StepError::Refused(_) => "image_refused",
        _ => "write_failed",
    }
}

#[async_trait]
impl<B: FlasherBoard> FirstFlash for BridgeFlash<B> {
    async fn write(
        &self,
        image: &ImagePlan,
        progress: &(dyn Fn(WriteProgress) + Send + Sync),
        say: &Say<'_>,
    ) -> Result<WriteReport, StepError> {
        say("Checking the flasher's status indicators before sending the image".into());
        let ring = Ring::open(&self.board, say).await;
        ring.show(&self.board, say, "connected", indicator::NO_PROGRESS)
            .await;
        let (feed, mut queued) = Feed::new();
        match self
            .write_run(image, progress, say, &ring, &feed, &mut queued)
            .await
        {
            Ok(report) => {
                ring.show(&self.board, say, "done", indicator::NO_PROGRESS)
                    .await;
                Ok(report)
            }
            Err((error, state)) => {
                // write_failed carries the last per mille reached, so the ring stops where the write stopped.
                let progress = if state == "write_failed" {
                    feed.reached()
                } else {
                    indicator::NO_PROGRESS
                };
                ring.show(&self.board, say, state, progress).await;
                Err(error)
            }
        }
    }

    async fn reboot(&self, say: &Say<'_>) -> Result<(), StepError> {
        match self.board.call(REBOOT, &[], false, &|_, _| {}).await {
            Ok(_) => Ok(()),
            // A restart takes the session, and the program that ran it, with it: an answer lost or
            // ended as failed after the request went is the restart. It is not asked again (that
            // would restart the new system); the watch of the boot that follows decides.
            Err(CallError::Lost(words) | CallError::Ended(words)) => {
                say(format!(
                    "the board's answer went with the restart ({words}); its boot is watched"
                ));
                Ok(())
            }
            Err(error) => Err(error.into_step()),
        }
    }
}
