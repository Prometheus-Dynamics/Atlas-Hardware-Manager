//! The flash's ring indicator (FLASH-INDICATOR): the board's `indicator/1` device shows the write's states while
//! Atlas writes, so a person at the board sees the same thing as on the PC.
//!
//! Lemnos owns the looks; Atlas only names the state and its progress. The names are Lemnos's final `indicator/1`
//! (approved). Atlas sends the ten in [`FLASH_STATES`]. The board's own `idle`, `receiving` and `failed`, and
//! `link_lost` (the board shows that itself when the session drops), are never sent by Atlas.
//!
//! Rules:
//! - `states` is asked once per write. When the board does not list every name Atlas sends (a Lemnos older than the
//!   final `indicator/1` lists only six), the indicator is off and the write runs without it.
//! - `set` gets a progress per mille (0..=1000), or [`NO_PROGRESS`] for a state without one. The phases in
//!   [`TAKES_PROGRESS`] carry their progress while they run. `write_failed` always carries the last per mille
//!   reached (never [`NO_PROGRESS`]), so the ring stops where the write stopped. `verify_mismatch` and
//!   `image_refused` carry [`NO_PROGRESS`].
//! - Updates of a phase are throttled to [`MAX_UPDATES_PER_SECOND`]; a phase's last update always goes out.

use std::time::{Duration, Instant};

/// The states Atlas sends. Every name Atlas sends is here, and the board must list all of them.
pub const FLASH_STATES: [&str; 10] = [
    "waiting",
    "connected",
    "backing_up",
    "erasing",
    "writing",
    "verifying",
    "done",
    "write_failed",
    "verify_mismatch",
    "image_refused",
];

/// The phases that carry their progress while they run.
pub const TAKES_PROGRESS: [&str; 4] = ["backing_up", "erasing", "writing", "verifying"];

/// Passed as the progress when a state has none, and the whole of a state's job in per mille: `indicator/1`'s own.
pub use lemnos_contract_indicator::{FULL_PROGRESS, NO_PROGRESS};
/// The most progress updates a second.
pub const MAX_UPDATES_PER_SECOND: u32 = 10;

/// The `states` names the board lists, missing flash states first. Empty when the board lists every name Atlas sends.
#[must_use]
pub fn missing_states(listed: &str) -> Vec<&'static str> {
    let names: Vec<&str> = listed.split(',').map(str::trim).collect();
    FLASH_STATES
        .iter()
        .copied()
        .filter(|state| !names.contains(state))
        .collect()
}

/// The two words `set` takes for `state` at `progress`, or the reason it is refused here.
///
/// Refused: a state Atlas does not send (so `link_lost` never goes out), a progress above 1000 that is not
/// [`NO_PROGRESS`], `write_failed` without a progress, `verify_mismatch` or `image_refused` with one, and `waiting`,
/// `connected` or `done` with one.
///
/// # Errors
///
/// When any of those rules is broken.
pub fn set_words(state: &str, progress: u16) -> Result<[String; 2], String> {
    if !FLASH_STATES.contains(&state) {
        return Err(format!("{state:?} is not a state Atlas sends"));
    }
    if progress != NO_PROGRESS && progress > FULL_PROGRESS {
        return Err(format!(
            "progress {progress} is above {FULL_PROGRESS} per mille"
        ));
    }
    let allowed = match state {
        "write_failed" => progress != NO_PROGRESS,
        "verify_mismatch" | "image_refused" | "waiting" | "connected" | "done" => {
            progress == NO_PROGRESS
        }
        _ => true,
    };
    if !allowed {
        return Err(format!(
            "{state:?} is sent with progress {progress}, which its rule does not allow"
        ));
    }
    Ok([state.to_owned(), progress.to_string()])
}

/// The per-mille progress of `done` of `total`. A total of 0 is the whole.
#[must_use]
pub fn per_mille(done: u64, total: u64) -> u16 {
    if total == 0 {
        return FULL_PROGRESS;
    }
    let scaled = u128::from(done.min(total)) * 1000 / u128::from(total);
    u16::try_from(scaled).unwrap_or(FULL_PROGRESS)
}

/// Lets through at most [`MAX_UPDATES_PER_SECOND`] updates of one state. A change of state always passes.
#[derive(Debug, Default)]
pub struct Throttle {
    last: Option<(Instant, &'static str)>,
}

impl Throttle {
    /// Whether an update of `state` at `now` is sent.
    pub fn admit(&mut self, state: &'static str, now: Instant) -> bool {
        let gap = Duration::from_millis(1000 / u64::from(MAX_UPDATES_PER_SECOND));
        let admitted = match self.last {
            Some((at, last_state)) if last_state == state => now.duration_since(at) >= gap,
            _ => true,
        };
        if admitted {
            self.last = Some((now, state));
        }
        admitted
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_state_atlas_sends_is_one_the_pinned_indicator_lists() {
        let listed = lemnos_contract_indicator::STATES;
        for state in FLASH_STATES {
            assert!(
                listed.contains(&state),
                "{state:?} is not in Lemnos's indicator STATES"
            );
        }
        // link_lost is the board's own (shown when a working state's caller goes): listed, never sent.
        assert!(listed.contains(&"link_lost"));
        assert!(!FLASH_STATES.contains(&"link_lost"));
        assert!(missing_states(&listed.join(",")).is_empty());
    }

    #[test]
    fn each_state_takes_the_progress_its_rule_gives_and_no_other() {
        assert!(set_words("link_lost", NO_PROGRESS).is_err(), "never sent");
        assert!(
            set_words("idle", NO_PROGRESS).is_err(),
            "the board's own state"
        );
        assert!(
            set_words("failed", NO_PROGRESS).is_err(),
            "the board's own state"
        );
        assert!(
            set_words("write_failed", NO_PROGRESS).is_err(),
            "carries the last per mille"
        );
        assert_eq!(set_words("write_failed", 315).unwrap()[1], "315");
        assert!(set_words("verify_mismatch", 1000).is_err());
        assert!(set_words("image_refused", 0).is_err());
        assert_eq!(
            set_words("verify_mismatch", NO_PROGRESS).unwrap()[1],
            "65535"
        );
        assert_eq!(set_words("image_refused", NO_PROGRESS).unwrap()[1], "65535");
        assert!(set_words("done", 1000).is_err());
        assert_eq!(set_words("writing", NO_PROGRESS).unwrap()[1], "65535");
        assert_eq!(
            set_words("writing", 1000).unwrap(),
            ["writing".to_owned(), "1000".to_owned()]
        );
        assert!(set_words("writing", 1001).is_err());
    }

    #[test]
    fn a_board_listing_fewer_than_the_names_atlas_sends_has_the_ring_off() {
        assert_eq!(
            missing_states("idle,receiving,writing,verifying,done,failed").len(),
            FLASH_STATES.len() - 3
        );
        let final_list = "idle,receiving,writing,verifying,done,failed,waiting,connected,backing_up,erasing,link_lost,write_failed,verify_mismatch,image_refused";
        assert!(missing_states(final_list).is_empty());
    }

    #[test]
    fn progress_is_per_mille_of_the_phase() {
        assert_eq!(per_mille(0, 100), 0);
        assert_eq!(per_mille(9, 19), 473);
        assert_eq!(per_mille(19, 19), 1000);
        assert_eq!(per_mille(5, 0), 1000);
    }

    #[test]
    fn updates_of_a_state_come_at_most_ten_a_second_and_a_change_of_state_passes() {
        let t0 = Instant::now();
        let mut throttle = Throttle::default();
        assert!(throttle.admit("writing", t0));
        assert!(!throttle.admit("writing", t0 + Duration::from_millis(50)));
        assert!(throttle.admit("writing", t0 + Duration::from_millis(100)));
        assert!(throttle.admit("verifying", t0 + Duration::from_millis(101)));
        let admitted = (0..100)
            .filter(|i| throttle.admit("writing", t0 + Duration::from_millis(200 + i)))
            .count();
        assert_eq!(
            admitted, 1,
            "the change of state passes once; the rest in 100 ms are held"
        );
    }
}
