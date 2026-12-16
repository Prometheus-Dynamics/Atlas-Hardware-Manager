//! A flash as a job: it runs on its own thread, reports progress, and ends by its deadline or by a
//! cancel. Nothing in it depends on the client that asked for it.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

/// Writes an image onto a board in USB boot or maskrom. The gateway owns no loader: the flash is the
/// caller's, through the family's own loader (D1-D13).
pub trait Flasher: Send + Sync {
    /// Flashes `image` onto the board at `port`. `progress(percent, message)` is told as it goes, and
    /// returning `false` from it stops the flash. An `Err` is the reason it failed.
    fn flash(
        &self,
        port: &str,
        image: &Path,
        progress: &mut dyn FnMut(u8, &str) -> bool,
    ) -> Result<(), String>;
}

/// How a flash ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JobOutcome {
    /// The board has the image.
    Succeeded,
    /// It failed, and why.
    Failed(String),
    /// It ran past its deadline.
    TimedOut,
    /// It was cancelled.
    Cancelled,
}

/// What a job says as it goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// Percent done, and what it is doing.
    Progress(u8, String),
    /// It ended. Nothing follows.
    Done(JobOutcome),
}

/// A running flash.
#[derive(Debug)]
pub struct Job {
    events: Receiver<Event>,
    cancel: Arc<AtomicBool>,
    deadline: Option<Instant>,
    done: bool,
}

impl Job {
    /// Starts a flash of `image` onto the board at `port`, ending by `deadline` from now if one is given.
    pub fn start(
        flasher: Arc<dyn Flasher>,
        port: &str,
        image: PathBuf,
        deadline: Option<Duration>,
    ) -> Self {
        let (tx, events) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = Arc::clone(&cancel);
        let flag = Arc::clone(&cancel);
        let port = port.to_string();
        thread::spawn(move || {
            let mut progress = |percent: u8, message: &str| {
                let _ = tx.send(Event::Progress(percent, message.to_string()));
                !stop.load(Ordering::SeqCst)
            };
            let outcome = match flasher.flash(&port, &image, &mut progress) {
                Ok(()) => JobOutcome::Succeeded,
                Err(_) if flag.load(Ordering::SeqCst) => JobOutcome::Cancelled,
                Err(why) => JobOutcome::Failed(why),
            };
            let _ = tx.send(Event::Done(outcome));
        });
        Self {
            events,
            cancel,
            deadline: deadline.map(|d| Instant::now() + d),
            done: false,
        }
    }

    /// Asks the flash to stop. It stops at its next progress report; the outcome is then `Cancelled`.
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }

    /// The next thing the job says, without waiting. Past the deadline the job is stopped and reported
    /// as [`JobOutcome::TimedOut`] at once, whatever the flash thread does next.
    pub fn poll(&mut self) -> Option<Event> {
        if self.done {
            return None;
        }
        if self.deadline.is_some_and(|at| Instant::now() >= at) {
            self.cancel.store(true, Ordering::SeqCst);
            self.done = true;
            return Some(Event::Done(JobOutcome::TimedOut));
        }
        match self.events.try_recv() {
            Ok(Event::Done(outcome)) => {
                self.done = true;
                Some(Event::Done(outcome))
            }
            Ok(progress) => Some(progress),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                self.done = true;
                Some(Event::Done(JobOutcome::Failed(
                    "the flash stopped without an answer".into(),
                )))
            }
        }
    }

    /// Whether the job has ended (its `Done` has been taken).
    pub fn is_done(&self) -> bool {
        self.done
    }
}
