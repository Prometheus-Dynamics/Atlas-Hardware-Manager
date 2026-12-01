//! Jobs: ordered steps of work on one device (or none), run in the background
//! and saved after every change, so a job outlives an Atlas restart where its
//! kind can continue. Each job is its own task, so a job that waits on a
//! device never holds up another job.
//!
//! Resume rule: a job's completed steps are never run again. A step that was
//! running when Atlas stopped runs again from its start, so a resumable kind's
//! steps must be safe to repeat. A job whose kind cannot continue after a
//! restart is marked interrupted, not silently dropped, and nothing is resumed.

use std::collections::BTreeMap;
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use async_trait::async_trait;
use atlas_driver::DriverError;
use atlas_types::DeviceKey;
use atlas_types::NoBoardIdentity;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::io::AsyncWriteExt;
use tokio::sync::{Mutex as AsyncMutex, watch};
use tokio::task::JoinHandle;
use tokio::time;

use crate::call::{CallError, guarded};
use crate::claims::{DeviceClaim, DeviceHolds};
use crate::{Backoff, Event, Events};

/// The file format version. A file from another version is refused, not guessed at.
const FORMAT: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct JobId(pub u64);

impl fmt::Display for JobId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "job-{}", self.0)
    }
}

/// A kind of work. The host registers each kind once at startup; a saved job
/// finds its kind by [`name`](Self::name) after a restart.
#[async_trait]
pub trait JobKind: Send + Sync {
    /// Stable name saved with each job.
    fn name(&self) -> &str;

    /// Whether an unfinished job of this kind continues after an Atlas restart.
    /// `false` means it is marked interrupted when Atlas starts again.
    fn resumable(&self) -> bool;

    /// Whether the job works on a board's own identity: its family and serial (flashing, version
    /// installs, matching a board description). Such a job refuses, at submit, a device whose key
    /// is a node's Orion fingerprint. Default `false`: any device will do.
    fn needs_board_identity(&self) -> bool {
        false
    }

    /// Whether a step may write to a device (a flash, a start, a boot). A step that
    /// writes and is dropped by the step limit, or panics, has an outcome that is
    /// not known: the job ends as unknown and the step is not tried again. Default
    /// `false`: a dropped read-only step is retried on backoff, as before.
    fn writes(&self, _step: &str) -> bool {
        false
    }

    /// Whether a step is held to the jobs' step limit ([`JobTiming::step_timeout`]). Default `true`. A kind
    /// answers `false` only for a step that bounds each of its own tries and waits for the person in between
    /// (a flash flow that never gives up on its own): the limit would end it while it waits for a press, or
    /// start it again from the top. Such a step still ends when the job is cancelled.
    fn limited(&self, _step: &str) -> bool {
        true
    }

    /// Runs one step against the devices the job claimed. It is dropped at any
    /// await point when the job is cancelled, so it must be cancel-safe.
    async fn run_step(&self, claim: &DeviceClaim, step: &str) -> Result<(), DriverError>;
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", tag = "status")]
pub enum JobStatus {
    /// Waiting to run. Also what a resumable job becomes after a restart.
    Queued,
    Running,
    /// The last attempt at a step failed. Tried again after `retry_in_ms`.
    Retrying {
        attempt: u32,
        error: String,
        retry_in_ms: u64,
    },
    /// Held by the user. Takes effect at the next step boundary.
    Paused,
    /// Every step finished.
    Done,
    /// The outcome of a step is not known. With `checking` set, the step is still checking it and
    /// the job is not finished: the step resolves it to Done or Failed. With `checking` unset the
    /// outcome is terminal until the user asks for the work again; nothing is tried by the job.
    Unknown {
        reason: String,
        checking: Option<String>,
    },
    /// A step got a settled answer (refused or unsupported). The job ends with that reason.
    Failed {
        reason: String,
    },
    Cancelled,
    /// Atlas stopped while this ran, and it cannot continue. Nothing was
    /// resumed; start the work again.
    Interrupted {
        reason: String,
    },
}

impl JobStatus {
    fn is_finished(&self) -> bool {
        matches!(
            self,
            Self::Done
                | Self::Cancelled
                | Self::Failed { .. }
                | Self::Interrupted { .. }
                | Self::Unknown { checking: None, .. }
        )
    }
}

/// A job as saved and as reported. Steps are data: the names the kind runs.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobRecord {
    pub id: JobId,
    pub kind: String,
    /// The devices this job writes to. Held for the job's life.
    pub claim: DeviceClaim,
    pub steps: Vec<String>,
    /// Steps finished, in order. A resumed job starts at this index.
    pub completed: usize,
    pub status: JobStatus,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JobTiming {
    /// Limit on one step. A step past it is dropped and retried.
    pub step_timeout: Duration,
    /// Wait after a failed step, doubling up to the cap.
    pub backoff: Backoff,
}

impl Default for JobTiming {
    fn default() -> Self {
        Self {
            step_timeout: Duration::from_secs(600),
            backoff: Backoff::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum JobError {
    #[error("no job kind named `{0}` in this build")]
    UnknownKind(String),
    #[error("a job needs at least one step")]
    NoSteps,
    /// The kind works on a board's own identity, and a device it was given has only a node key.
    /// Nothing was queued.
    #[error("{kind} works on a board, and {reason}")]
    NeedsBoard {
        kind: String,
        reason: NoBoardIdentity,
    },
    /// The device is already being worked on by another job. Nothing was queued.
    #[error(
        "{device} is already being worked on by {job} ({kind}); a second job for it waits for that one to end"
    )]
    DeviceHeld {
        device: DeviceKey,
        job: JobId,
        kind: String,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Command {
    Run,
    Pause,
    Cancel,
}

struct Running {
    command: watch::Sender<Command>,
    handle: JoinHandle<()>,
}

#[derive(Default)]
struct State {
    /// The last job id handed out.
    last_id: u64,
    jobs: BTreeMap<JobId, JobRecord>,
    tasks: BTreeMap<JobId, Running>,
}

struct Inner {
    kinds: BTreeMap<String, Arc<dyn JobKind>>,
    path: PathBuf,
    events: Events,
    timing: JobTiming,
    state: Mutex<State>,
    holds: DeviceHolds,
    /// One save at a time, each taking its snapshot under the lock.
    save_turn: AsyncMutex<()>,
}

fn lock(mutex: &Mutex<State>) -> MutexGuard<'_, State> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Inner {
    fn state(&self) -> MutexGuard<'_, State> {
        lock(&self.state)
    }

    fn record(&self, id: JobId) -> Option<JobRecord> {
        self.state().jobs.get(&id).cloned()
    }

    /// Changes one job in memory and returns its new record.
    fn set(&self, id: JobId, change: impl FnOnce(&mut JobRecord)) -> Option<JobRecord> {
        let mut state = self.state();
        let job = state.jobs.get_mut(&id)?;
        change(job);
        Some(job.clone())
    }

    /// Saves, then reports. Subscribers never see a change that is not on disk.
    async fn announce(&self, job: JobRecord) {
        self.save().await;
        self.events.emit(Event::Job { job });
    }

    async fn save(&self) {
        let _turn = self.save_turn.lock().await;
        self.save_in_turn().await;
    }

    /// Saves; the caller holds the save turn.
    async fn save_in_turn(&self) {
        let bytes = {
            let state = self.state();
            serde_json::to_vec_pretty(&Saved {
                format: FORMAT,
                last_id: state.last_id,
                jobs: state.jobs.values().cloned().collect(),
            })
        };
        let result = match bytes {
            Ok(bytes) => write_durably(&self.path, &bytes).await,
            Err(error) => Err(io::Error::other(error)),
        };
        if let Err(error) = result {
            self.events.emit(Event::StoreFailed {
                message: format!("{}: {error}", self.path.display()),
            });
        }
    }

    /// Changes a job's status, saves and reports it. Returns false if the
    /// job is gone.
    async fn status(&self, id: JobId, status: JobStatus) -> bool {
        let finished = status.is_finished();
        match self.set(id, |job| job.status = status) {
            Some(job) => {
                if finished {
                    self.holds.release(id);
                }
                self.announce(job).await;
                true
            }
            None => false,
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Saved {
    format: u32,
    last_id: u64,
    jobs: Vec<JobRecord>,
}

/// Writes to a temporary file, syncs it, then renames it over the old one, so
/// a power cut leaves either the old list or the new one.
async fn write_durably(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent().filter(|dir| !dir.as_os_str().is_empty()) {
        tokio::fs::create_dir_all(dir).await?;
    }
    // A unique name per save: a write still in flight when Atlas stops must
    // never share a temporary file with the next one.
    static SAVES: AtomicU64 = AtomicU64::new(0);
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(format!(
        ".{}.{}.tmp",
        std::process::id(),
        SAVES.fetch_add(1, Ordering::Relaxed)
    ));
    let tmp = PathBuf::from(tmp);
    let mut file = tokio::fs::File::create(&tmp).await?;
    file.write_all(bytes).await?;
    file.sync_all().await?;
    drop(file);
    tokio::fs::rename(&tmp, path).await
}

/// The jobs of this Atlas: submitted, run, saved and resumed.
#[derive(Clone)]
pub struct Jobs {
    inner: Arc<Inner>,
}

impl fmt::Debug for Jobs {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Jobs")
            .field("path", &self.inner.path)
            .finish_non_exhaustive()
    }
}

impl Jobs {
    /// Loads the saved job list from `path` (none yet is an empty list), works
    /// out what each job can do after a restart, and starts the ones that
    /// continue. A file that cannot be read or parsed is an error, not an
    /// empty list: nothing is overwritten.
    pub async fn open(
        path: impl Into<PathBuf>,
        kinds: Vec<Arc<dyn JobKind>>,
        events: Events,
        timing: JobTiming,
        holds: DeviceHolds,
    ) -> io::Result<Self> {
        let path = path.into();
        let kinds: BTreeMap<String, Arc<dyn JobKind>> = kinds
            .into_iter()
            .map(|k| (k.name().to_owned(), k))
            .collect();
        let saved = read_saved(&path).await?;
        let inner = Arc::new(Inner {
            kinds,
            path,
            events,
            timing,
            state: Mutex::new(State::default()),
            holds,
            save_turn: AsyncMutex::new(()),
        });

        let mut changed = false;
        let mut to_start = Vec::new();
        if let Some(saved) = saved {
            let mut state = inner.state();
            state.last_id = saved.last_id;
            for mut job in saved.jobs {
                if recover(&mut job, &inner.kinds) {
                    changed = true;
                }
                if !job.status.is_finished() {
                    // A job that is still active keeps its devices after a restart.
                    match inner.holds.insert(job.id, &job.kind, &job.claim) {
                        Ok(()) => {
                            let command = if job.status == JobStatus::Paused {
                                Command::Pause
                            } else {
                                Command::Run
                            };
                            to_start.push((job.id, command));
                        }
                        Err((device, holder, kind)) => {
                            job.status = JobStatus::Interrupted {
                                reason: format!(
                                    "{device} is held by {holder} ({kind}), which was saved first"
                                ),
                            };
                            changed = true;
                        }
                    }
                }
                state.jobs.insert(job.id, job);
            }
            for (id, command) in to_start {
                spawn_job(&inner, &mut state, id, command);
            }
        }
        if changed {
            inner.save().await;
        }
        Ok(Self { inner })
    }

    /// Adds a job and starts it. It is saved before this returns.
    /// A step reports, while it is still checking, that its outcome is not known yet: the job shows
    /// `Unknown` with the reason and what is being checked, and stays running. The step then
    /// resolves it (returns Ok, or a settled error). Persisted with the job, like every status.
    /// Returns false when the job is no longer known.
    pub async fn report_unknown(&self, id: JobId, reason: String, checking: String) -> bool {
        self.inner
            .status(
                id,
                JobStatus::Unknown {
                    reason,
                    checking: Some(checking),
                },
            )
            .await
    }

    pub async fn submit(
        &self,
        kind: &str,
        claim: DeviceClaim,
        steps: Vec<String>,
    ) -> Result<JobId, JobError> {
        let Some(job_kind) = self.inner.kinds.get(kind) else {
            return Err(JobError::UnknownKind(kind.to_owned()));
        };
        if steps.is_empty() {
            return Err(JobError::NoSteps);
        }
        if job_kind.needs_board_identity() {
            for device in &claim.devices {
                if let Err(reason) = device.board_identity() {
                    return Err(JobError::NeedsBoard {
                        kind: kind.to_owned(),
                        reason,
                    });
                }
            }
        }
        // The job is announced queued before anything it does: its runner starts at once and
        // announces each change after a save, so the turn is taken before it starts and kept until
        // the queued record is out (2026-11-30: a runner's "running" overtook it, and a follower
        // that took the events in order was left at "queued").
        let turn = self.inner.save_turn.lock().await;
        let record = {
            let mut state = self.inner.state();
            let id = JobId(state.last_id + 1);
            self.inner
                .holds
                .insert(id, kind, &claim)
                .map_err(|(device, job, kind)| JobError::DeviceHeld { device, job, kind })?;
            state.last_id = id.0;
            let record = JobRecord {
                id,
                kind: kind.to_owned(),
                claim,
                steps,
                completed: 0,
                status: JobStatus::Queued,
            };
            state.jobs.insert(record.id, record.clone());
            spawn_job(&self.inner, &mut state, record.id, Command::Run);
            record
        };
        let id = record.id;
        self.inner.save_in_turn().await;
        self.inner.events.emit(Event::Job { job: record });
        drop(turn);
        Ok(id)
    }

    /// The timing this list runs its jobs with.
    #[must_use]
    pub fn timing(&self) -> JobTiming {
        self.inner.timing
    }

    pub fn list(&self) -> Vec<JobRecord> {
        self.inner.state().jobs.values().cloned().collect()
    }

    pub fn get(&self, id: JobId) -> Option<JobRecord> {
        self.inner.record(id)
    }

    /// Holds a job at its next step boundary. False if it is unknown or done.
    pub fn pause(&self, id: JobId) -> bool {
        self.send_if_active(id, Command::Pause)
    }

    /// Lets a paused job, or one waiting to retry, run now: the wait before the next try is cut
    /// short. False if it is neither paused nor waiting to retry.
    pub fn resume(&self, id: JobId) -> bool {
        let waiting = self.inner.record(id).is_some_and(|job| {
            matches!(job.status, JobStatus::Paused | JobStatus::Retrying { .. })
        });
        waiting && self.send_if_active(id, Command::Run)
    }

    /// Stops a job. A step already running is dropped; nothing after it runs.
    pub fn cancel(&self, id: JobId) -> bool {
        self.send_if_active(id, Command::Cancel)
    }

    fn send_if_active(&self, id: JobId, command: Command) -> bool {
        let state = self.inner.state();
        let active = state
            .jobs
            .get(&id)
            .is_some_and(|job| !job.status.is_finished());
        match state.tasks.get(&id) {
            Some(running) if active => {
                running.command.send_replace(command);
                true
            }
            _ => false,
        }
    }

    /// Stops every job's task right now, as if Atlas stopped: no further save
    /// happens, so the list on disk is the last one saved.
    pub fn shutdown(&self) {
        let tasks = std::mem::take(&mut self.inner.state().tasks);
        for running in tasks.into_values() {
            running.handle.abort();
        }
    }
}

async fn read_saved(path: &Path) -> io::Result<Option<Saved>> {
    let bytes = match tokio::fs::read(path).await {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let saved: Saved = serde_json::from_slice(&bytes).map_err(io::Error::other)?;
    if saved.format != FORMAT {
        return Err(io::Error::other(format!(
            "{} is format {}, this Atlas reads format {FORMAT}",
            path.display(),
            saved.format
        )));
    }
    Ok(Some(saved))
}

/// Decides what a saved job does after a restart. Returns whether it changed.
fn recover(job: &mut JobRecord, kinds: &BTreeMap<String, Arc<dyn JobKind>>) -> bool {
    if job.status.is_finished() {
        return false;
    }
    match kinds.get(&job.kind) {
        None => {
            job.status = JobStatus::Interrupted {
                reason: format!(
                    "no job kind named `{}` in this build, so nothing can continue it",
                    job.kind
                ),
            };
            true
        }
        Some(kind) if !kind.resumable() => {
            job.status = JobStatus::Interrupted {
                reason: "Atlas stopped while this ran. This kind of work cannot continue \
                         after a restart, so nothing was resumed. Start it again."
                    .to_owned(),
            };
            true
        }
        Some(_) => {
            if job.status != JobStatus::Paused {
                job.status = JobStatus::Queued;
            }
            true
        }
    }
}

fn spawn_job(inner: &Arc<Inner>, state: &mut State, id: JobId, command: Command) {
    let (sender, receiver) = watch::channel(command);
    let owner = Arc::clone(inner);
    let handle = tokio::spawn(async move {
        run_job(Arc::clone(&owner), id, receiver).await;
        owner.state().tasks.remove(&id);
    });
    state.tasks.insert(
        id,
        Running {
            command: sender,
            handle,
        },
    );
}

/// Waits until the job is told to cancel. If the sender is gone, never returns.
async fn cancelled(command: &mut watch::Receiver<Command>) {
    loop {
        let current = *command.borrow_and_update();
        if current == Command::Cancel {
            return;
        }
        if command.changed().await.is_err() {
            std::future::pending::<()>().await;
        }
    }
}

async fn run_job(inner: Arc<Inner>, id: JobId, mut command: watch::Receiver<Command>) {
    let mut attempt: u32 = 0;
    loop {
        let current = *command.borrow_and_update();
        match current {
            Command::Cancel => {
                inner.status(id, JobStatus::Cancelled).await;
                return;
            }
            Command::Pause => {
                inner.status(id, JobStatus::Paused).await;
                if command.changed().await.is_err() {
                    return;
                }
                continue;
            }
            Command::Run => {}
        }

        let Some(job) = inner.record(id) else {
            return;
        };
        if job.completed >= job.steps.len() {
            inner.status(id, JobStatus::Done).await;
            return;
        }
        let Some(kind) = inner.kinds.get(&job.kind).cloned() else {
            inner
                .status(
                    id,
                    JobStatus::Interrupted {
                        reason: format!("no job kind named `{}` in this build", job.kind),
                    },
                )
                .await;
            return;
        };
        let step = job.steps[job.completed].clone();
        let claim = job.claim.clone();
        let writes = kind.writes(&step);
        let limit = if kind.limited(&step) {
            inner.timing.step_timeout
        } else {
            Duration::MAX
        };
        inner.status(id, JobStatus::Running).await;

        let outcome = tokio::select! {
            biased;
            () = cancelled(&mut command) => None,
            result = guarded(limit, async move {
                kind.run_step(&claim, &step).await
            }) => Some(result),
        };
        match outcome {
            None => {
                inner.status(id, JobStatus::Cancelled).await;
                return;
            }
            Some(Ok(())) => {
                attempt = 0;
                if let Some(job) = inner.set(id, |job| job.completed += 1) {
                    inner.announce(job).await;
                }
            }
            // A writing step dropped by the step limit or a panic: whatever it sent may have
            // reached the device, so its outcome is not known. It is not tried again.
            Some(Err(error @ (CallError::TimedOut(_) | CallError::Panicked(_)))) if writes => {
                inner
                    .status(
                        id,
                        JobStatus::Unknown {
                            reason: format!(
                                "{error}; the step may have written to the device, so its outcome is unknown"
                            ),
                            checking: None,
                        },
                    )
                    .await;
                return;
            }
            Some(Err(error)) if error.is_unknown() => {
                inner
                    .status(
                        id,
                        JobStatus::Unknown {
                            reason: error.to_string(),
                            checking: None,
                        },
                    )
                    .await;
                return;
            }
            Some(Err(error)) if error.is_settled() => {
                inner
                    .status(
                        id,
                        JobStatus::Failed {
                            reason: error.to_string(),
                        },
                    )
                    .await;
                return;
            }
            Some(Err(error)) => {
                attempt = attempt.saturating_add(1);
                let delay = inner.timing.backoff.delay(attempt);
                let retry_in_ms = u64::try_from(delay.as_millis()).unwrap_or(u64::MAX);
                let status = JobStatus::Retrying {
                    attempt,
                    error: error.to_string(),
                    retry_in_ms,
                };
                if !inner.status(id, status).await {
                    return;
                }
                tokio::select! {
                    () = time::sleep(delay) => {}
                    changed = command.changed() => {
                        if changed.is_err() {
                            return;
                        }
                    }
                }
            }
        }
    }
}
