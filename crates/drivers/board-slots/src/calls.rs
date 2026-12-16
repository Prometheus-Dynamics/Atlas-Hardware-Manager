//! The calls on a board's slots. Each is one short call through the actions, so a refusal comes
//! back with the board's words, verbatim.
//!
//! Retry safety:
//! - [`BoardSlots::list`] changes nothing: it may be made again.
//! - [`BoardSlots::set_default`], [`BoardSlots::pin`] and [`BoardSlots::set_keep`] set a value to
//!   the same value again: a repeat changes nothing, so they may be made again.
//! - [`BoardSlots::start_trial`] restarts the board: it is NEVER retried here. A call that did not
//!   come back is `Board(Unknown)`, and the caller checks the list before asking again.
//! - [`BoardSlots::confirm`] confirms what runs: a repeat finds nothing more to confirm, so it may be
//!   made again. [`BoardSlots::boots`] changes nothing.
//! - [`BoardSlots::roll_back`] restarts the board: NEVER retried here, as a trial is not.
//! - [`BoardSlots::remove`] is never retried here either: a removal that was sent and not
//!   answered may have happened. The caller checks the list.

use atlas_actions::{Action, ActionError, Arg, ArgKind, BoardActions, Reported};
use atlas_session::Handle;
use atlas_slots::{SlotList, check_remove};
use atlas_types::{CapabilityKind, CapabilitySet, Reading};

use atlas_session::lemnos::actions;

use crate::SlotError;

/// Lemnos's `system.slots/1` methods, named `system.<contract>.<method>` with the method as the
/// contract names it (`engine` contracts/system-slots: `set_default`, `install_file`, ...). The
/// board node runs each one on the device that carries the contract (see `atlas_session::lemnos`).
/// The list method is the only one whose reply is an out buffer (`list`, L1/M8a); it is called in
/// ONE place: [`BoardSlots::list`].
pub const LIST: &str = actions::SLOTS_LIST;
pub const ACCEPT: &str = actions::SLOTS_ACCEPT;
pub const INSTALL_FILE: &str = actions::SLOTS_INSTALL_FILE;
pub const SET_DEFAULT: &str = actions::SLOTS_SET_DEFAULT;
pub const TRIAL: &str = actions::SLOTS_TRIAL;
pub const REMOVE: &str = actions::SLOTS_REMOVE;
pub const PIN: &str = actions::SLOTS_PIN;
pub const SET_KEEP: &str = actions::SLOTS_SET_KEEP;
pub const CONFIRM: &str = actions::SLOTS_CONFIRM;
pub const BOOTS: &str = actions::SLOTS_BOOTS;
/// The board's restart (Lemnos `system.reboot/1`), which a roll back is.
pub const REBOOT: &str = actions::REBOOT_REBOOT;

/// One short action the board names, with its argument kinds. Not reported as long, so it runs
/// as a call, not a job.
pub(crate) fn short(name: &str, args: &[(&str, ArgKind)]) -> Action {
    Action {
        name: name.to_owned(),
        label: Reported::NotReported,
        description: Reported::NotReported,
        args: Reported::Known(
            args.iter()
                .map(|(arg, kind)| Arg {
                    name: (*arg).to_owned(),
                    kind: kind.clone(),
                })
                .collect(),
        ),
        long_running: Reported::Known(false),
    }
}

/// The slots of one board, through its node's session.
#[derive(Clone, Debug)]
pub struct BoardSlots {
    actions: BoardActions,
    /// This board's id (the board file's `[board] id`). A bundle for another board is refused.
    board: String,
    /// Whether the board's offers include `system.slots/1`.
    offered: bool,
    /// Whether the board reported its offers at all. A board that did not is neither "has slots"
    /// nor "has no slots": see [`SlotError::NotReported`].
    reported: bool,
}

impl BoardSlots {
    /// The slots of the node `handle` keeps a session with. `board` is this board's id, and
    /// `offered` says whether its `hello.offers` carries the slot contract (see
    /// `atlas_slots::offers_slots`).
    #[must_use]
    pub fn new(handle: Handle, board: impl Into<String>, offered: bool) -> Self {
        Self {
            actions: BoardActions::new(handle),
            board: board.into(),
            offered,
            reported: true,
        }
    }

    /// The slots of the node `handle` keeps a session with, as its capability set says. A set
    /// whose offers were not reported ([`CapabilitySet::offers_not_reported`]) gives
    /// [`SlotError::NotReported`] for every call, not [`SlotError::NoSlots`].
    // A board whose offers text is over the hello limit (1024 bytes at the pin, hello.rs:19) reads as not
    // reported here. Its contracts are not "none".
    #[must_use]
    pub fn for_capabilities(
        handle: Handle,
        board: impl Into<String>,
        capabilities: &CapabilitySet,
    ) -> Self {
        let reading = capabilities.reading(CapabilityKind::Slots);
        Self {
            actions: BoardActions::new(handle),
            board: board.into(),
            offered: reading == Reading::Granted,
            reported: reading != Reading::NotReported,
        }
    }

    /// Whether the board reported what it offers. `false` when the offers were not reported: then
    /// [`BoardSlots::offered`] is not an answer.
    #[must_use]
    pub const fn reported(&self) -> bool {
        self.reported
    }

    /// This board's id.
    #[must_use]
    pub fn board(&self) -> &str {
        &self.board
    }

    /// Whether the board offers slots at all.
    #[must_use]
    pub const fn offered(&self) -> bool {
        self.offered
    }

    pub(crate) fn require_offered(&self) -> Result<(), SlotError> {
        if !self.reported {
            Err(SlotError::NotReported)
        } else if self.offered {
            Ok(())
        } else {
            Err(SlotError::NoSlots)
        }
    }

    /// Reads the board's slot list. The one place `list` is called: a board's refusal of the
    /// reply (over 60 KiB, M8a) comes back as `Board(Refused)` with the board's words, never
    /// truncated and never retried.
    ///
    /// The bridge answers `list` in one out buffer of at most 60 KiB (Lemnos service/orion/src/calls.rs,
    /// `ORION_REPLY_MAX`); a larger reply is refused by the board. The pin pages it (`list_page`,
    /// contracts/system-slots/src/lib.rs:149); Atlas does not read pages yet, so this one call is what
    /// would change.
    ///
    /// # Errors
    ///
    /// [`SlotError::NoSlots`], [`SlotError::Board`] or [`SlotError::BadList`].
    pub async fn list(&self) -> Result<SlotList, SlotError> {
        self.require_offered()?;
        let done = self.actions.run(&short(LIST, &[]), &[]).await?;
        let text = String::from_utf8(done.output).map_err(|_| {
            SlotError::Board(ActionError::Failed(
                "the board's slot list is not text".into(),
            ))
        })?;
        Ok(SlotList::parse(&text)?)
    }

    /// Makes `id` the default slot. The board refuses a slot it does not hold as good, or for
    /// another board; its words are returned.
    ///
    /// # Errors
    ///
    /// [`SlotError::NoSlots`] or [`SlotError::Board`].
    pub async fn set_default(&self, id: &str, force: bool) -> Result<(), SlotError> {
        self.require_offered()?;
        self.actions
            .run(
                &short(
                    SET_DEFAULT,
                    &[("id", ArgKind::Text), ("force", ArgKind::Bool)],
                ),
                &[id.to_owned(), flag(force)],
            )
            .await?;
        Ok(())
    }

    /// Restarts the board into `id` as a trial. Atlas does not confirm it: the board confirms
    /// itself, or falls back. NOT retried here (see the module docs).
    ///
    /// # Errors
    ///
    /// [`SlotError::NoSlots`] or [`SlotError::Board`].
    pub async fn start_trial(
        &self,
        id: &str,
        keep_default: bool,
        keep_old: bool,
        force: bool,
    ) -> Result<(), SlotError> {
        self.require_offered()?;
        self.actions
            .run(
                &short(
                    TRIAL,
                    &[
                        ("id", ArgKind::Text),
                        ("keep_default", ArgKind::Bool),
                        ("keep_old", ArgKind::Bool),
                        ("force", ArgKind::Bool),
                    ],
                ),
                &[
                    id.to_owned(),
                    flag(keep_default),
                    flag(keep_old),
                    flag(force),
                ],
            )
            .await?;
        Ok(())
    }

    /// Confirms the trial the board runs, as the board's own health check would: it becomes the
    /// default (Lemnos `system.slots/1` `confirm`). With no trial running, the board records what it
    /// runs as good, or a trial it is not running as failed; its words come back on a refusal.
    ///
    /// # Errors
    ///
    /// [`SlotError::NoSlots`] or [`SlotError::Board`].
    pub async fn confirm(&self) -> Result<(), SlotError> {
        self.require_offered()?;
        self.actions.run(&short(CONFIRM, &[]), &[]).await?;
        Ok(())
    }

    /// Rolls back the trial the board runs: the board is restarted, and a trial that was not
    /// confirmed boots the default again (Lemnos `trial`: "Not confirmed, the next restart boots the
    /// default again"). The default is not changed: while a trial runs it is still the slot before.
    /// Refused here when no trial is running. NOT retried (see the module docs).
    ///
    /// # Errors
    ///
    /// [`SlotError::NoTrial`] (nothing sent), [`SlotError::NoSlots`], [`SlotError::Board`].
    pub async fn roll_back(&self) -> Result<(), SlotError> {
        self.require_offered()?;
        let list = self.list().await?;
        if list.trial_slot.is_empty() || list.trial_slot != list.running {
            return Err(SlotError::NoTrial);
        }
        self.actions.run(&short(REBOOT, &[]), &[]).await?;
        Ok(())
    }

    /// The board's boot history, oldest first, read with Lemnos's own reader
    /// (`lemnos_slot_store::boots::parse`): one entry per boot, `n utc slot outcome reset requested
    /// boot`. A line that is not an entry is skipped, as Lemnos skips it.
    ///
    /// # Errors
    ///
    /// [`SlotError::NoSlots`] or [`SlotError::Board`].
    pub async fn boots(&self) -> Result<Vec<lemnos_slot_store::boots::Entry>, SlotError> {
        self.require_offered()?;
        let done = self.actions.run(&short(BOOTS, &[]), &[]).await?;
        let text = String::from_utf8(done.output).map_err(|_| {
            SlotError::Board(ActionError::Failed(
                "the board's boot history is not text".into(),
            ))
        })?;
        Ok(lemnos_slot_store::boots::parse(&text))
    }

    /// Removes `id`. Refused here, before the board is asked, when it is running, default, on
    /// trial, the only slot, or starred and `allow_starred` is not given. The board still has the
    /// last word: its own refusal comes back verbatim.
    ///
    /// # Errors
    ///
    /// [`SlotError::Removal`] (nothing sent), [`SlotError::NoSlots`], [`SlotError::Board`].
    pub async fn remove(&self, id: &str, allow_starred: bool) -> Result<(), SlotError> {
        self.require_offered()?;
        let list = self.list().await?;
        check_remove(&list, id, allow_starred)?;
        self.actions
            .run(&short(REMOVE, &[("id", ArgKind::Text)]), &[id.to_owned()])
            .await?;
        Ok(())
    }

    /// Stars (`pinned = true`) or unstars a version. Starred is the board's pin.
    ///
    /// # Errors
    ///
    /// [`SlotError::NoSlots`] or [`SlotError::Board`].
    pub async fn set_starred(&self, id: &str, starred: bool) -> Result<(), SlotError> {
        self.require_offered()?;
        self.actions
            .run(
                &short(PIN, &[("id", ArgKind::Text), ("pinned", ArgKind::Bool)]),
                &[id.to_owned(), flag(starred)],
            )
            .await?;
        Ok(())
    }

    /// Sets how many versions to keep (N; zero keeps all) and runs the board's housekeeping.
    ///
    /// # Errors
    ///
    /// [`SlotError::NoSlots`] or [`SlotError::Board`].
    pub async fn set_keep(&self, keep: u32) -> Result<(), SlotError> {
        self.require_offered()?;
        self.actions
            .run(
                &short(SET_KEEP, &[("keep", ArgKind::Int)]),
                &[keep.to_string()],
            )
            .await?;
        Ok(())
    }
}

fn flag(value: bool) -> String {
    if value { "true".into() } else { "false".into() }
}
