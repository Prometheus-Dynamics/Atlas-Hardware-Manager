//! The flash's ring indicator (FLASH-INDICATOR): the board's `indicator/1` device shows the write's states while
//! Atlas writes, so a person at the board sees the same thing as on the PC.
//!
//! Lemnos owns the looks; Atlas only names the state and its progress. The state names are the one table
//! [`FLASH_STATES`] (ruled by the lead on 2026-11-30: Lemnos renders the looks from its board file, and these names
//! are final). Change them here only with Lemnos.
//!
//! Rules:
//! - `states` is asked once per session. When the board does not list every flash state (the pinned Lemnos
//!   `indicator/1` lists only its older six), the indicator is off and the write runs without it.
//! - `set` gets a progress per mille (0..=1000), or [`NO_PROGRESS`] for a state without one. Only the states in
//!   [`TAKES_PROGRESS`] carry progress, and progress updates are throttled to [`MAX_UPDATES_PER_SECOND`].
//! - `link_lost` is never sent: the board shows it itself when the session drops.

use std::time::{Duration, Instant};

/// The states the flash shows, in the order Lemnos sends them. One table: every name Atlas sends is in it.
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

/// The states that carry a progress.
pub const TAKES_PROGRESS: [&str; 4] = ["backing_up", "erasing", "writing", "verifying"];

/// Passed as the progress when a state has none (`indicator/1`'s `NO_PROGRESS`).
pub const NO_PROGRESS: u16 = 0xFFFF;
/// The whole of a state's job, in per mille (`indicator/1`'s `FULL_PROGRESS`).
pub const FULL_PROGRESS: u16 = 1000;
/// The most progress updates a second.
pub const MAX_UPDATES_PER_SECOND: u32 = 10;

/// The `states` names the board lists, missing flash states first. Empty when the board has them all.
#[must_use]
pub fn missing_states(listed: &str) -> Vec<&'static str> {
    let names: Vec<&str> = listed.split(',').map(str::trim).collect();
    FLASH_STATES
        .iter()
        .copied()
        .filter(|state| !names.contains(state))
        .collect()
}

/// The two words `set` takes for `state` at `progress`, or the reason it is refused here (the board would refuse the
/// same: an unknown state, or a progress above 1000 that is not [`NO_PROGRESS`]).
///
/// # Errors
///
/// When `state` is not in [`FLASH_STATES`], or `progress` is out of range.
pub fn set_words(state: &str, progress: u16) -> Result<[String; 2], String> {
    if !FLASH_STATES.contains(&state) {
        return Err(format!("{state:?} is not a flash state"));
    }
    if progress != NO_PROGRESS && progress > FULL_PROGRESS {
        return Err(format!(
            "progress {progress} is above {FULL_PROGRESS} per mille"
        ));
    }
    Ok([state.to_owned(), progress.to_string()])
}

/// The per-mille progress of `done` of `total`, for a state that takes one. A total of 0 is the whole.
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
    fn a_state_outside_the_table_is_refused_and_so_is_a_progress_above_the_whole() {
        assert!(set_words("link_lost", NO_PROGRESS).is_err());
        assert!(set_words("writing", 1001).is_err());
        assert_eq!(
            set_words("writing", 1000).unwrap(),
            ["writing".to_owned(), "1000".to_owned()]
        );
        assert_eq!(
            set_words("done", NO_PROGRESS).unwrap(),
            ["done".to_owned(), "65535".to_owned()]
        );
    }

    #[test]
    fn a_board_missing_any_flash_state_has_the_ring_off() {
        assert_eq!(
            missing_states("idle,receiving,writing,verifying,done,failed").len(),
            FLASH_STATES.len() - 3
        );
        assert!(missing_states(&FLASH_STATES.join(",")).is_empty());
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
