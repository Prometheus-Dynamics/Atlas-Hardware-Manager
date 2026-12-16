//! The root slots, with the rules of Lemnos's slot driver (I5): good and failed marks,
//! default and previous, a trial boot that falls back when it does not confirm, guarded
//! remove, pins, keep and housekeeping, and the install gate. Pure data and rules, so each
//! rule is checked on its own. The node runs calls against it.

use serde_json::json;

pub mod trial;

/// Lemnos statuses (`lemnos-abi`): 0 is ok, negative values are errors.
pub mod code {
    pub const NOT_PERMITTED: i32 = -1;
    pub const NOT_FOUND: i32 = -2;
    pub const INTERRUPTED: i32 = -4;
    pub const IO: i32 = -5;
    pub const AGAIN: i32 = -11;
    pub const BUSY: i32 = -16;
    pub const NO_DEVICE: i32 = -19;
    pub const INVALID_ARGUMENT: i32 = -22;
    pub const ENOSPC: i32 = -28;
    /// `NOT_SUPPORTED` (-95): a slot built for another board.
    pub const NOT_SUPPORTED: i32 = -95;
    /// `TIMED_OUT` (-110): a call lemnosd ended at its bound (Lemnos b32cff0d engine/abi/src/status.rs:31).
    pub const TIMED_OUT: i32 = -110;
    pub const CANCELLED: i32 = -125;
    /// `BUFFER_TOO_SMALL` (-4098): a reply over the bridge's bound.
    pub const BUFFER_TOO_SMALL: i32 = -4098;
}

/// A failure with its Lemnos status and a sentence for people.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    pub code: i32,
    pub message: String,
}

impl Status {
    #[must_use]
    pub fn new(code: i32, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

impl std::fmt::Display for Status {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

/// Whether a slot was good at its last confirm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Good {
    Yes,
    No,
    Untried,
}

impl Good {
    fn label(self) -> &'static str {
        match self {
            Self::Yes => "yes",
            Self::No => "no",
            Self::Untried => "untried",
        }
    }
}

/// How a slot's signature stood when it was installed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Signed {
    /// Checked against a trusted key, which belongs to `owner`.
    Trusted { owner: String },
    /// Signed, by a key that is not trusted.
    Untrusted,
    /// No signature in the bundle.
    Unsigned,
}

/// A key the board trusts, with whom it belongs to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrustedKey {
    pub public: [u8; 32],
    pub owner: String,
}

/// What the slot driver is doing, as `list` reports it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Idle,
    Staging,
    Error,
    Cancelled,
    Rebooting,
    Confirmed,
    RolledBack,
}

impl State {
    fn label(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Staging => "staging",
            Self::Error => "error",
            Self::Cancelled => "cancelled",
            Self::Rebooting => "rebooting",
            Self::Confirmed => "confirmed",
            Self::RolledBack => "rolled-back",
        }
    }
}

/// One installed slot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub id: String,
    pub product: String,
    /// The board the slot was built for (`board`). A slot for another board is listed, but is
    /// refused for set-default and trial.
    pub board: String,
    pub version: String,
    pub variant: String,
    pub kernel: String,
    pub display_name: String,
    pub size: u64,
    pub verity: bool,
    pub signed: Signed,
    pub good: Good,
    pub failed: bool,
    pub failures: u32,
    pub fail_reason: String,
    pub pinned: bool,
    /// Installs get increasing numbers, so `list` can show the newest first.
    pub seq: u64,
}

/// A trial boot: a slot to boot, to be confirmed or fallen back from. Its boots are in `record`
/// (see [`trial`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Trial {
    pub id: String,
    pub keep_default: bool,
    pub keep_old: bool,
    pub record: trial::Record,
}

/// The facts of an installed bundle, as the install gate hands them over.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewSlot {
    pub id: String,
    pub product: String,
    /// The board the slot was built for (`board`). A slot for another board is listed, but is
    /// refused for set-default and trial.
    pub board: String,
    pub version: String,
    pub variant: String,
    pub kernel: String,
    pub display_name: String,
    pub size: u64,
    pub verity: bool,
    pub signed: Signed,
}

/// The slot state of one board.
#[derive(Clone, Debug)]
pub struct Slots {
    pub entries: Vec<Entry>,
    /// The slot the board runs.
    pub active: Option<String>,
    pub default: Option<String>,
    pub previous: Option<String>,
    pub trial: Option<Trial>,
    pub state: State,
    pub error: String,
    /// Slots to keep. Zero keeps all.
    pub keep: u32,
    pub free_bytes: u64,
    pub reserve_bytes: u64,
    /// The board's security switch, default off. Internal to the sim: Atlas never sends it, and
    /// `list` never shows it. Off, a signature that does not verify with a key on the list is
    /// refused, an unknown key is `not_checked_unknown_key`, and nothing else is refused. On, an
    /// install that is unsigned or signed by an untrusted key is refused.
    // The pin's security switch: on, a bundle not signed by a trusted key is refused at install (board: Lemnos b32cff0d drivers/system-slots/src/lib.rs:43, and drivers/slot-store/src/signing.rs:340).
    pub board_security: bool,
    /// The board this node is, as its hello `family` fact. A slot built for another board is
    /// refused for set-default and trial.
    pub board: String,
    pub trusted: Vec<TrustedKey>,
    /// What happened, for the log, drained by the model.
    pub events: Vec<String>,
    /// The `system-slots` config keys of the trial lifecycle (see [`trial`]).
    pub trial_config: trial::Config,
    /// The last trial resolution, for `list`'s `resolved`.
    pub resolved: Option<trial::Resolved>,
    /// The simulated clock, in seconds from the start. Moved by the test; never wall time.
    pub now_s: u64,
    /// Whether the board is healthy: the one health condition the sim models (the `health`
    /// sources of I5f stand in for it). A trial confirms only while this holds.
    pub healthy: bool,
    /// Trial boots still to come that do not reach the daemon (a test's script).
    pub boots_without_daemon: u32,
    /// Whether the driver's writes of the trial record fail (a test's script).
    pub fail_record_writes: bool,
    /// The boot partition's `trial-reason` line, written when a fall back cannot be recorded.
    pub trial_reason: Option<String>,
    /// The board's boot counter. It goes up at every restart (see [`Slots::restarted`]); the
    /// sim's boot id is its text (`info.last_attempt.boot`, Lemnos I5k).
    pub boot: u64,
    /// The last install attempt, as `info.last_attempt` reports it. The daemon's memory: a restart
    /// clears it (Lemnos I5k: after a restart the outcome is read from the slot list).
    pub last_attempt: Option<LastAttempt>,
    /// A test's script: this slot is left out of `list`, as a board that lost it would show.
    pub hide_from_list: Option<String>,
    /// The boot history `boots` answers, oldest first, kept as Lemnos keeps it (`lemnos-slot-store`'s
    /// `boots`, at most `DEFAULT_KEEP` entries): one entry per boot, and a trial's entry rewritten once
    /// when the trial resolves.
    pub boots: Vec<lemnos_slot_store::boots::Entry>,
    /// Who asked for the next restart through `system.reboot`, for that boot's `requested` field.
    pub requested_by: Option<String>,
    /// The wall time (Unix seconds) the simulated clock starts at, so a boot's `utc` reads as a board's
    /// does. The rules never read it.
    pub start_utc_s: u64,
    seq: u64,
}

/// The install attempt `info.last_attempt` reports (Lemnos I5k). `state` is one of `installed`,
/// `refused` or `failed`, as the board writes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LastAttempt {
    pub state: &'static str,
    pub slot: String,
    pub reason: String,
}

const RESERVE_BYTES: u64 = 2048 * 1024 * 1024;
/// Where the simulated clock starts, as a wall time: 2026-11-23 08:00:00 UTC. Fixed, so a test reads
/// the same history on every run.
const START_UTC_S: u64 = 1_795_420_800;

impl Default for Slots {
    fn default() -> Self {
        Self::new()
    }
}

impl Slots {
    /// A board with one good slot, running and default, and 8 GiB free.
    #[must_use]
    pub fn new() -> Self {
        Self {
            entries: vec![Entry {
                id: "slot-1".into(),
                product: "sim".into(),
                board: "simulated".into(),
                version: "1.0.0".into(),
                variant: String::new(),
                kernel: String::new(),
                display_name: "Simulated board".into(),
                size: 4096,
                verity: true,
                signed: Signed::Unsigned,
                good: Good::Yes,
                failed: false,
                failures: 0,
                fail_reason: String::new(),
                pinned: false,
                seq: 1,
            }],
            active: Some("slot-1".into()),
            default: Some("slot-1".into()),
            previous: None,
            trial: None,
            state: State::Idle,
            error: String::new(),
            keep: 3,
            free_bytes: 8 * 1024 * 1024 * 1024,
            reserve_bytes: RESERVE_BYTES,
            board_security: false,
            board: "simulated".into(),
            trusted: Vec::new(),
            events: Vec::new(),
            trial_config: trial::Config::default(),
            resolved: None,
            now_s: 0,
            healthy: true,
            boots_without_daemon: 0,
            fail_record_writes: false,
            trial_reason: None,
            boot: 0,
            last_attempt: None,
            hide_from_list: None,
            boots: vec![lemnos_slot_store::boots::Entry {
                n: 1,
                utc: lemnos_slot_store::store::utc(START_UTC_S),
                slot: "slot-1".into(),
                outcome: "unknown".into(),
                reset: "none".into(),
                requested: "-".into(),
                boot: "sim-boot-0".into(),
                reason: "-".into(),
                utc_unknown: Some(false),
                end: "-".into(),
            }],
            requested_by: None,
            start_utc_s: START_UTC_S,
            seq: 1,
        }
    }

    /// `boots`, as the board's file holds it (Lemnos's own `render`).
    #[must_use]
    pub fn boots_text(&self) -> String {
        lemnos_slot_store::boots::render(&self.boots)
    }

    /// Records the boot that just happened: its running slot, `on-trial` when that is the trial,
    /// else `unknown` (Lemnos `boots::append`'s rule), the reset reason (the sim reads none), and who
    /// asked for the restart.
    fn record_boot(&mut self) {
        use lemnos_slot_store::boots::{DEFAULT_KEEP, Entry, ON_TRIAL};
        let slot = self.active.clone().unwrap_or_default();
        let on_trial = self.trial.as_ref().is_some_and(|trial| {
            trial.record.reached && self.active.as_deref() == Some(trial.id.as_str())
        });
        let requested = self
            .requested_by
            .take()
            .map_or_else(|| "-".to_string(), |caller| format!("by:{caller}"));
        let n = self.boots.last().map_or(0, |entry| entry.n) + 1;
        self.boots.push(Entry {
            n,
            utc: lemnos_slot_store::store::utc(self.start_utc_s + self.now_s),
            slot,
            outcome: if on_trial { ON_TRIAL } else { "unknown" }.to_string(),
            reset: "none".into(),
            requested,
            boot: format!("sim-boot-{}", self.boot),
            // As Lemnos `boots::append` records a boot: no fall-back reason yet; the sim's clock is
            // always known.
            reason: "-".into(),
            utc_unknown: Some(false),
            end: "-".into(),
        });
        let over = self.boots.len().saturating_sub(DEFAULT_KEEP);
        self.boots.drain(..over);
    }

    /// A trial's entry, rewritten once when the trial resolves (`confirmed` or `fell-back`).
    fn resolve_boot(&mut self, slot: &str, outcome: &str) {
        if let Some(entry) =
            self.boots.iter_mut().rev().find(|entry| {
                entry.slot == slot && entry.outcome == lemnos_slot_store::boots::ON_TRIAL
            })
        {
            entry.outcome = outcome.to_string();
        }
    }

    /// The slot called `id`.
    #[must_use]
    pub fn get(&self, id: &str) -> Option<&Entry> {
        self.entries.iter().find(|entry| entry.id == id)
    }

    fn get_mut(&mut self, id: &str) -> Option<&mut Entry> {
        self.entries.iter_mut().find(|entry| entry.id == id)
    }

    fn event(&mut self, text: String) {
        self.events.push(text);
    }

    /// Whether `id` is the running, default, trial or previous slot.
    fn protected(&self, id: &str) -> bool {
        self.active.as_deref() == Some(id)
            || self.default.as_deref() == Some(id)
            || self.previous.as_deref() == Some(id)
            || self.trial.as_ref().is_some_and(|trial| trial.id == id)
    }

    /// A slot built for another board is listed but not made the default or tried.
    fn check_board(&self, entry: &Entry) -> Result<(), Status> {
        if entry.board == self.board {
            return Ok(());
        }
        Err(Status::new(
            code::NOT_SUPPORTED,
            format!(
                "this slot is built for board {}, and this is board {}",
                entry.board, self.board
            ),
        ))
    }

    /// With security on, a slot whose signature is not verified is not made the default or tried
    /// (I5g). The refusal names the reason in `error`, as every refusal does.
    // The pin's set_default and trial check the slot's signature too (board: Lemnos b32cff0d
    // drivers/system-slots/src/lib.rs:2609 and :2639, `fits_signature`).
    fn check_signature_policy(&self, entry: &Entry) -> Result<(), Status> {
        if self.board_security && !matches!(entry.signed, Signed::Trusted { .. }) {
            return Err(Status::new(
                code::NOT_PERMITTED,
                format!(
                    "{} is not signed by a trusted key, and security is on",
                    entry.id
                ),
            ));
        }
        Ok(())
    }

    /// The install gate: refused while another install runs (the caller checks that), when
    /// security needs trusted keys and there are none, and when the bundle will not fit.
    ///
    /// # Errors
    ///
    /// The Lemnos status of the refusal.
    pub fn check_install_start(&self, size: u64) -> Result<(), Status> {
        if self.board_security && self.trusted.is_empty() {
            return Err(Status::new(
                code::NOT_PERMITTED,
                "security needs a trusted key, and the board has none",
            ));
        }
        if size.saturating_add(self.reserve_bytes) > self.free_bytes {
            return Err(Status::new(
                code::ENOSPC,
                format!(
                    "the bundle is {size} bytes and the board keeps {} free",
                    self.reserve_bytes
                ),
            ));
        }
        Ok(())
    }

    /// The gate on a finished bundle: an untrusted or unsigned one is refused when security
    /// is on, and leaves nothing behind.
    ///
    /// # Errors
    ///
    /// `NOT_PERMITTED` when security refuses it.
    pub fn check_signed(&self, signed: &Signed) -> Result<(), Status> {
        match signed {
            Signed::Trusted { .. } => Ok(()),
            // The pin refuses an install whose bundle is not signed by a trusted key while security is on
            // (board: Lemnos b32cff0d drivers/system-slots/src/lib.rs:43).
            _ if self.board_security => Err(Status::new(
                code::NOT_PERMITTED,
                "security is on and the bundle is not signed by a trusted key",
            )),
            _ => Ok(()),
        }
    }

    /// Replaces the trusted keys with the ones in a key file (see [`parse_keys`]). A file that
    /// does not parse loads as no keys at all.
    ///
    /// # Errors
    ///
    /// The message from [`parse_keys`], when the file is refused.
    pub fn load_keys(&mut self, text: &str) -> Result<usize, String> {
        match parse_keys(text) {
            Ok(keys) => {
                self.trusted = keys;
                Ok(self.trusted.len())
            }
            Err(error) => {
                self.trusted.clear();
                Err(error)
            }
        }
    }

    /// Adds an installed slot. It starts untried, and housekeeping runs unless `keep_old`.
    ///
    /// # Errors
    ///
    /// `BUSY` when the id is the running or default slot, `INVALID_ARGUMENT` when the id is
    /// taken by another slot.
    pub fn install_done(
        &mut self,
        new: NewSlot,
        pin: bool,
        keep_old: bool,
    ) -> Result<String, Status> {
        // Lemnos I5i/REINSTALL rule: any install while a trial is pending is refused, and nothing is
        // written. The words name the pending trial and the install to repeat after it.
        if let Some(trial) = &self.trial {
            let left = self.attempts_left();
            return Err(Status::new(
                code::BUSY,
                format!(
                    "slot {} is on trial with {left} attempts left: nothing was written; wait until the trial is promoted or falls back, then install {} again",
                    trial.id, new.id
                ),
            ));
        }
        if self.active.as_deref() == Some(new.id.as_str())
            || self.default.as_deref() == Some(new.id.as_str())
        {
            return Err(Status::new(
                code::BUSY,
                format!("{} is the running or the default slot", new.id),
            ));
        }
        if self.get(&new.id).is_some() {
            return Err(Status::new(
                code::INVALID_ARGUMENT,
                format!("{} is already installed", new.id),
            ));
        }
        self.seq += 1;
        let id = new.id.clone();
        self.event(format!("installed {id}"));
        self.entries.push(Entry {
            id: new.id,
            product: new.product,
            board: new.board,
            version: new.version,
            variant: new.variant,
            kernel: new.kernel,
            display_name: new.display_name,
            size: new.size,
            verity: new.verity,
            signed: new.signed,
            good: Good::Untried,
            failed: false,
            failures: 0,
            fail_reason: String::new(),
            pinned: pin,
            seq: self.seq,
        });
        self.state = State::Idle;
        self.error.clear();
        if !keep_old {
            self.housekeeping();
        }
        Ok(id)
    }

    /// Records the outcome of one install attempt for `info.last_attempt`.
    pub fn note_install(&mut self, outcome: &Result<String, Status>) {
        self.last_attempt = Some(match outcome {
            Ok(id) => LastAttempt {
                state: "installed",
                slot: id.clone(),
                reason: String::new(),
            },
            Err(status) => LastAttempt {
                state: "refused",
                slot: String::new(),
                reason: status.message.clone(),
            },
        });
    }

    /// A restart of the board: the boot counter goes up, and the daemon's memory of its last
    /// install attempt is gone.
    pub fn restarted(&mut self) {
        self.boot += 1;
        self.last_attempt = None;
    }

    /// `info`, as Lemnos I5k gives it: the last install attempt, with the boot id it was seen in.
    /// The text form is the sim's own wording.
    #[must_use]
    pub fn info_json(&self) -> String {
        let boot = format!("sim-boot-{}", self.boot);
        let (state, slot, reason) = match &self.last_attempt {
            Some(attempt) => (attempt.state, attempt.slot.clone(), attempt.reason.clone()),
            None => ("none", String::new(), String::new()),
        };
        let text = match (state, reason.is_empty()) {
            ("none", _) => format!("last install: none since the service started (boot {boot})"),
            (_, true) => format!("last install: {state} {slot}"),
            (_, false) => format!("last install: {state} {slot}: {reason}"),
        };
        json!({
            "last_attempt": {
                "state": state,
                "slot": slot,
                "reason": reason,
                "received": null,
                "total": null,
                "boot": boot,
                "started_ms": null,
                "ended_ms": null,
                "text": text,
            }
        })
        .to_string()
    }

    /// Makes `id` the default. The old default becomes previous.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, or `NOT_PERMITTED` when the slot is not good, or failed and not forced.
    pub fn set_default(&mut self, id: &str, force: bool) -> Result<(), Status> {
        let entry = self.get(id).ok_or_else(|| not_found(id))?;
        self.check_board(entry)?;
        self.check_signature_policy(entry)?;
        if entry.good != Good::Yes {
            return Err(Status::new(
                code::NOT_PERMITTED,
                format!("{id} is not marked good"),
            ));
        }
        if entry.failed && !force {
            return Err(Status::new(
                code::NOT_PERMITTED,
                format!("{id} failed since its last confirm"),
            ));
        }
        if self.default.as_deref() != Some(id) {
            self.previous = self.default.replace(id.to_string());
        }
        self.event(format!("default is {id}"));
        Ok(())
    }

    /// Sets a trial boot and restarts the board into it. The trial is booted now; the next
    /// restart without a confirm falls back to the default.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `BUSY` when the slot is running, or `NOT_PERMITTED` when it failed and
    /// the call is not forced.
    pub fn trial(
        &mut self,
        id: &str,
        keep_default: bool,
        keep_old: bool,
        force: bool,
    ) -> Result<(), Status> {
        let entry = self.get(id).ok_or_else(|| not_found(id))?;
        self.check_board(entry)?;
        self.check_signature_policy(entry)?;
        if self.active.as_deref() == Some(id) {
            return Err(Status::new(code::BUSY, format!("{id} is the running slot")));
        }
        if entry.failed && !force {
            return Err(Status::new(
                code::NOT_PERMITTED,
                format!("{id} failed and the call is not forced"),
            ));
        }
        self.trial = Some(Trial {
            id: id.to_string(),
            keep_default,
            keep_old,
            record: trial::Record::default(),
        });
        self.resolved = None;
        self.state = State::Rebooting;
        self.reboot();
        Ok(())
    }

    /// Removes a slot. The running, default, trial and only slots are busy; a pinned slot
    /// is not removed.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` for a bad id, `NOT_FOUND`, `BUSY`, or `NOT_PERMITTED` when pinned.
    pub fn remove(&mut self, id: &str) -> Result<(), Status> {
        if !valid_id(id) {
            return Err(Status::new(
                code::INVALID_ARGUMENT,
                format!("{id:?} is not a slot id"),
            ));
        }
        let entry = self.get(id).ok_or_else(|| not_found(id))?;
        if entry.pinned {
            return Err(Status::new(code::NOT_PERMITTED, format!("{id} is pinned")));
        }
        if self.entries.len() == 1
            || self.active.as_deref() == Some(id)
            || self.default.as_deref() == Some(id)
            || self.trial.as_ref().is_some_and(|trial| trial.id == id)
        {
            return Err(Status::new(code::BUSY, format!("{id} is in use")));
        }
        self.entries.retain(|entry| entry.id != id);
        if self.previous.as_deref() == Some(id) {
            self.previous = None;
        }
        self.event(format!("removed {id}"));
        Ok(())
    }

    /// Pins or unpins a slot. A pinned slot is never removed or housekept.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND` when there is no such slot.
    pub fn pin(&mut self, id: &str, pinned: bool) -> Result<(), Status> {
        let entry = self.get_mut(id).ok_or_else(|| not_found(id))?;
        entry.pinned = pinned;
        Ok(())
    }

    /// Sets how many slots to keep (zero keeps all), and runs housekeeping.
    pub fn set_keep(&mut self, keep: u32) {
        self.keep = keep;
        self.housekeeping();
    }

    /// The running slot's trial fell back, or a trial failed: the slot is marked failed.
    fn fail(&mut self, id: &str, reason: &str) {
        if let Some(entry) = self.get_mut(id) {
            entry.good = Good::No;
            entry.failed = true;
            entry.failures += 1;
            entry.fail_reason = reason.to_string();
        }
        self.event(format!("{id} failed: {reason}"));
    }

    fn mark_good(&mut self, id: &str) {
        if let Some(entry) = self.get_mut(id) {
            entry.good = Good::Yes;
            entry.failed = false;
        }
    }

    /// A service restart cut an install short: nothing it wrote survives, and `list` says so.
    pub fn interrupted(&mut self) {
        self.state = State::Error;
        self.error = "an install was interrupted: the service restarted".into();
        self.event(self.error.clone());
    }

    /// An install was cancelled before it wrote a slot.
    pub fn cancelled(&mut self) {
        self.state = State::Cancelled;
        self.event("install cancelled".into());
    }

    /// Starts an install's state: the driver is staging.
    pub fn staging(&mut self) {
        self.state = State::Staging;
        self.error.clear();
    }

    /// Keeps the running, default, trial and previous slots, then the newest slots, up to
    /// `keep`. Pinned slots never count and never go. Zero keeps everything.
    fn housekeeping(&mut self) {
        if self.keep == 0 {
            return;
        }
        let mut count = self
            .entries
            .iter()
            .filter(|entry| !entry.pinned && self.protected(&entry.id))
            .count();
        let mut candidates: Vec<(u64, String)> = self
            .entries
            .iter()
            .filter(|entry| !entry.pinned && !self.protected(&entry.id))
            .map(|entry| (entry.seq, entry.id.clone()))
            .collect();
        candidates.sort_by_key(|candidate| std::cmp::Reverse(candidate.0));
        for (_, id) in candidates {
            if count < self.keep as usize {
                count += 1;
            } else {
                self.entries.retain(|entry| entry.id != id);
                self.event(format!("kept last {}: removed {id}", self.keep));
            }
        }
    }

    /// `list`, as the slot driver writes it: newest slot first.
    #[must_use]
    pub fn list_json(&self) -> String {
        let mut ordered: Vec<&Entry> = self
            .entries
            .iter()
            .filter(|entry| self.hide_from_list.as_deref() != Some(entry.id.as_str()))
            .collect();
        ordered.sort_by_key(|entry| std::cmp::Reverse(entry.seq));
        let slots: Vec<serde_json::Value> = ordered
            .iter()
            .map(|entry| {
                let mut flags = Vec::new();
                if self.active.as_deref() == Some(entry.id.as_str()) {
                    flags.push("running");
                }
                if self.default.as_deref() == Some(entry.id.as_str()) {
                    flags.push("default");
                }
                if self.previous.as_deref() == Some(entry.id.as_str()) {
                    flags.push("previous");
                }
                if self
                    .trial
                    .as_ref()
                    .is_some_and(|trial| trial.id == entry.id)
                {
                    flags.push("trial");
                }
                let signer = match &entry.signed {
                    Signed::Trusted { owner } => owner.clone(),
                    _ => String::new(),
                };
                json!({
                    "id": entry.id,
                    "product": entry.product,
                    "board": entry.board,
                    "version": entry.version,
                    "variant": entry.variant,
                    "kernel": entry.kernel,
                    "display_name": entry.display_name,
                    "good": entry.good.label(),
                    "signed": signed_label(&entry.signed),
                    "signer": signer,
                    "installed": "",
                    "last_boot": "",
                    "size": entry.size,
                    "verity": entry.verity,
                    "intact": true,
                    "flags": flags,
                    "pinned": entry.pinned,
                    "failures": entry.failures,
                    "failed": entry.failed,
                    // board: Lemnos b32cff0d drivers/system-slots/src/lib.rs:1473 (the `signature` word of a slot).
                    "signature": outcome_label(&entry.signed),
                })
            })
            .collect();
        json!({
            "slot_active": self.active.clone().unwrap_or_default(),
            "slot_default": self.default.clone().unwrap_or_default(),
            "slot_previous": self.previous.clone().unwrap_or_default(),
            "slot_trial": self.trial.as_ref().map(|trial| trial.id.clone()).unwrap_or_default(),
            "slot_staged": "",
            "state": self.state.label(),
            "error": self.error,
            "free_bytes": self.free_bytes,
            "reserve_bytes": self.reserve_bytes,
            "keep": self.keep,
            "slots": slots,
            "trial": self.trial_json(),
            "resolved": self.resolved_json(),
        })
        .to_string()
    }
}

/// The signature outcome word of I5g: `verified`, `not_checked_unknown_key` or
/// `not_checked_unsigned`.
fn outcome_label(signed: &Signed) -> &'static str {
    match signed {
        Signed::Trusted { .. } => "verified",
        Signed::Untrusted => "not_checked_unknown_key",
        Signed::Unsigned => "not_checked_unsigned",
    }
}

/// How a slot's signature stood: `trusted`, `untrusted` or `unsigned`. Shown whatever the
/// security switch says.
fn signed_label(signed: &Signed) -> &'static str {
    match signed {
        Signed::Trusted { .. } => "trusted",
        Signed::Untrusted => "untrusted",
        Signed::Unsigned => "unsigned",
    }
}

/// Reads a key file: one `<64 hex public key> <owner>` per line. Blank lines and `#` comments
/// are skipped. A line without an owner, or a key that is not 64 hex digits, refuses the whole
/// file.
///
/// # Errors
///
/// A message naming the line that is wrong.
pub fn parse_keys(text: &str) -> Result<Vec<TrustedKey>, String> {
    let mut keys = Vec::new();
    for (index, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let number = index + 1;
        let (hex, owner) = line
            .split_once(char::is_whitespace)
            .ok_or_else(|| format!("line {number}: the key has no owner after it"))?;
        let owner = owner.trim();
        if owner.is_empty() {
            return Err(format!("line {number}: the key has no owner after it"));
        }
        let public = decode_key(hex)
            .ok_or_else(|| format!("line {number}: the key is not 64 hex digits"))?;
        keys.push(TrustedKey {
            public,
            owner: owner.to_string(),
        });
    }
    Ok(keys)
}

fn decode_key(hex: &str) -> Option<[u8; 32]> {
    if hex.len() != 64 || !hex.is_ascii() {
        return None;
    }
    let mut key = [0_u8; 32];
    for (byte, pair) in key.iter_mut().zip(hex.as_bytes().chunks(2)) {
        let text = std::str::from_utf8(pair).ok()?;
        *byte = u8::from_str_radix(text, 16).ok()?;
    }
    Some(key)
}

fn not_found(id: &str) -> Status {
    Status::new(code::NOT_FOUND, format!("there is no slot {id}"))
}

/// A slot id: letters, digits, `.`, `_` and `-`, not `.` or `..`.
#[must_use]
pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id != "."
        && id != ".."
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
}
