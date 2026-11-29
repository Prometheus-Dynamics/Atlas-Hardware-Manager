//! The one cap on the wait between two tries.

use std::time::Duration;

/// The longest wait between two tries of anything that is retried (AGENTS.md, the failure rule:
/// never give up, backoff capped at 5 to 10 s). The one source of the cap: the flash flow's
/// `MAX_BACKOFF` and the jobs' default backoff are this value, and the app's runs and its flash page
/// read it through them (user ruling 2026-11-28). A test build may divide it by a scale, and then
/// divides it alike everywhere.
pub const RETRY_CAP: Duration = Duration::from_secs(5);
