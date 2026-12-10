//! A board's slots, through its Orion node.
//!
//! Slots are side-by-side root images on one board, written by one writer: Lemnos's
//! `system.slots/1` driver. Atlas makes the slot bundle from the first-flash `.img.xz` on the
//! computer and asks the board to take it. Nothing runs on the board from Atlas: every step is
//! an action or a file on the node.
//!
//! - [`BoardSlots`]: list, set the default, start a trial, remove (guarded here, the board has
//!   the last word), pin, and set the keep count. Calls go through [`atlas_actions::BoardActions`]
//!   (short calls, refusals verbatim).
//! - [`SlotInstalls`]: the install, as a job with stages ([`atlas_slots::Stage`]). See [`install`]
//!   for how each step is made safe to repeat.
//!
//! A board whose offers do not include `system.slots/1` has no slots: [`SlotError::NoSlots`],
//! which is a normal state, not a fault.
//!
//! Starred and keep: one notion each. See `atlas_slots::policy`. Starred is the board's `pin`;
//! N is the board's `keep`. The install always passes `keep_old = false`.
//!
//! Trials: Atlas starts a trial and follows it across the board's restarts ([`trial::Follower`],
//! on `atlas_trial`). It never confirms one: the board confirms itself, and Atlas reads the
//! board's `trial` and `resolved` records.
//!
//! Names are Lemnos's contract method names (`system.slots.*`, the ones the bridge answers).
//! The calls are the bridge's text words (`TAG:METHOD ARG...`, Lemnos service/orion/src/calls.rs): `list` answers in
//! an out buffer of at most 60 KiB and `install_file` runs as a long job, both on the board's side.

pub mod calls;
pub mod install;
pub mod trial;

use atlas_actions::ActionError;
use atlas_bundle::BundleError;
use atlas_jobs::JobError;
use atlas_slots::{ListError, RemoveRefusal};
use thiserror::Error;

pub use calls::BoardSlots;
pub use install::{InstallRequest, SlotInstalls, Source};
/// One entry of a board's boot history, as Lemnos writes and reads it ([`BoardSlots::boots`]).
pub use lemnos_slot_store::boots::Entry as BootEntry;
pub use trial::{Ended, FileWatchStore, Follower, TrialStart};

/// Why a slot operation gave no result. The board's own words are inside [`SlotError::Board`]
/// and print verbatim.
#[derive(Debug, Error)]
pub enum SlotError {
    /// The board does not offer the slot contract. Normal: "this board has no slots".
    #[error("this board has no slots")]
    NoSlots,
    /// The board did not report what it offers: its node publishes Lemnos facts but no readable
    /// offers. Not "no slots", and not "slots": the offers are unknown until they are reported.
    #[error("this board did not report what it offers")]
    NotReported,
    /// The board refused, failed, or did not answer. Its words are shown as they are.
    #[error(transparent)]
    Board(#[from] ActionError),
    /// The board's slot list cannot be read.
    #[error("the board's slot list cannot be read: {0}")]
    BadList(#[from] ListError),
    /// The bundle is for another board. Refused on the computer, before anything is sent.
    #[error(
        "this slot is built for board {bundle}, and this is board {board}: every image is built for one board, so it was not sent"
    )]
    BoardMismatch { bundle: String, board: String },
    /// The image is of another product than the one the board runs, and the caller did not ask to keep the
    /// board's data under it. Refused on the computer, before anything is sent.
    #[error(
        "this image is {image}, and the board runs {running}: a slot install keeps the board's data (/data, made by {running}) under {image}, so nothing was sent. Write the whole disk to start {image} fresh, or install again asking to keep the data"
    )]
    ProductMismatch { image: String, running: String },
    /// The removal is refused here, before the board is asked.
    #[error(transparent)]
    Removal(#[from] RemoveRefusal),
    /// The bundle could not be made or read.
    #[error("the slot could not be read out of the image: {0}")]
    Bundle(String),
    /// The job list refused the install.
    #[error(transparent)]
    Job(#[from] JobError),
    /// The bundle error, when the bundle is built from an image.
    #[error(transparent)]
    Image(#[from] BundleError),
    /// A roll back asked of a board that is not running a trial. Refused here: nothing is sent, so
    /// the board is not restarted for nothing.
    #[error("the board is not running a trial, so there is nothing to roll back")]
    NoTrial,
}

impl SlotError {
    /// The refusal a board call carried as a value, when there is one (see
    /// [`atlas_actions::ActionError::failure`]). A caller acts on its kind, never its words.
    #[must_use]
    pub fn failure(&self) -> Option<&atlas_session::Failure> {
        match self {
            Self::Board(error) => error.failure(),
            _ => None,
        }
    }
}
