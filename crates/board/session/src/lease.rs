//! The lease: a board keeps a caller's holds only while the caller keeps asking.
//!
//! The board's bridge keeps one lease per Orion caller identity. A caller that makes no request to
//! that board's bridge for the lease period has its daemon connection dropped, and that releases
//! what it held: claimed devices, running action runs and transfers. Any request renews the lease.
//! So a client that takes a hold and then goes silent loses it, and a client that dies cannot keep
//! it. This protects the board, and it breaks a client that stays silent while it holds something.
//!
//! A [`Hold`] says "this session holds something on its board". Holding it means a hold exists;
//! dropping it ends the hold. While at least one hold exists, the session keeps the lease alive: it
//! makes sure some request reached the board's bridge at least every [`Lease::renew_after`]. A request
//! of the holder's own already does that (see [`crate::Handle::with_bridge`]), so the session then
//! sends nothing. With no hold, the session sends nothing for the lease at all. A node without
//! Lemnos has no bridge and no lease, so nothing is sent to it either.
//!
//! What counts as a request to the bridge: an action run, its cancel (through
//! [`crate::Handle::with_bridge`]), and the renewal itself. Reads through [`crate::Handle::with_client`]
//! (topics, the node's own hello) do not reach the bridge, so they do not renew the lease. A file
//! transfer's chunks are not counted either: at the locked Orion revision the transfer is not keyed
//! by caller (the answers in `I6g-answers.md`, A3), so the session does not rely on them.
//!
//! When the session has been silent for longer than the lease period while holds existed, it cannot
//! know whether the board dropped them (the machine may have slept, or the session was down). It
//! records a lapse, and each hold reports it through [`Hold::lapsed`]. Holders treat a lapse as an
//! outcome of its own: "the board may have dropped the hold".

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use orion::actions::{ActionCall, Outcome};
use orion::types::NodeName;
use orion::{ClientError, Error as OrionError, Orion};
use tokio::sync::watch;

/// The lease period the bridge keeps per caller identity, until a describe reply gives its own.
// board: Lemnos b5201d60 service/orion/src/config.rs:224 (LEASE, the default when LEMNOS_ORION_LEASE is unset).
// The board's own period is read from the device record's `lease_seconds` (see `lease_seconds_of`).
pub const LEASE: Duration = Duration::from_secs(60);

/// Whether the board's bridge keeps a lease for each caller. At the pin it does: the bridge drops a
/// silent caller's holds after the lease period, and says so in its next reply (`LEASE_ENDED_NOTE`).
/// A session with holds renews the lease, and records a lapse when it was silent past the period.
// board: Lemnos b5201d60 service/orion/src/config.rs:84 (LEMNOS_ORION_LEASE, unset is the lease) and
// service/orion/src/calls.rs:440-463 (expire: a caller silent for the lease is released).
pub const LEASE_IN_FORCE: bool = true;

/// How long a renewal waits for the bridge's answer. A refusal answers at once, which is the
/// normal case. The renewal is the bridge's `describe`, one lemnosd call under its call deadline, so
/// it waits lemnosd's bound on a call and Atlas's margin ([`crate::BRIDGE_RUN_WAIT`], 18 s): a starved
/// board's `TIMED_OUT` comes back as the board said it. A bridge that stays silent past it is cut here.
pub const RENEW_WAIT: Duration = crate::monitor::BRIDGE_RUN_WAIT;

/// How many full renewal waits must fit between a renewal falling due and the lease running out: the
/// first, which may miss, and two more after it. A renewal that ran out of time is sent again at once.
pub const RENEWALS_BEFORE_LAPSE: u32 = 3;

/// The shortest time between renewals, for a board whose lease is shorter than the waits that should
/// fit in it: the session then renews as often as it may, and says nothing more is possible.
pub const RENEW_FLOOR: Duration = Duration::from_secs(1);

/// When a held lease is renewed, after the last request that reached the board's bridge, for a lease
/// of `period` and renewals that each wait `wait`: early enough that [`RENEWALS_BEFORE_LAPSE`] full
/// waits and Atlas's margin fit before the period ends (`period - 3 * wait - ANSWER_MARGIN`), and never
/// sooner than [`RENEW_FLOOR`]. The period is the board's (LEASE, Lemnos f84a02fc
/// service/orion/src/config.rs:224, or the one its describe gives); the wait is lemnosd's bound on a call
/// and the margin ([`RENEW_WAIT`], from Lemnos f84a02fc docs/daemon.md:768).
///
/// For the board's 60 s lease and the 18 s wait this is 60 - 54 - 2 = 4 s: a renewal every 4 s of
/// silence. That is the derived consequence, accepted as such (coordinator, 2026-11-29), not a slip
/// from the 20 s it once was. With 20 s back, a renewal due at 20 s that ran out of time twice
/// (20 + 18 + 18 = 56 s) would leave the third 4 s of an 18 s wait before the lease lapsed, which is
/// what `two_slow_renewals_in_a_row_keep_the_lease` refuses. To renew less often, shorten the wait or
/// lengthen the lease; never set the cadence by hand.
#[must_use]
pub const fn renew_cadence(period: Duration, wait: Duration) -> Duration {
    let cadence = period
        .saturating_sub(wait.saturating_mul(RENEWALS_BEFORE_LAPSE))
        .saturating_sub(crate::monitor::ANSWER_MARGIN);
    if cadence.as_nanos() < RENEW_FLOOR.as_nanos() {
        RENEW_FLOOR
    } else {
        cadence
    }
}

/// The default lease's renewal cadence: [`renew_cadence`] of [`LEASE`] and [`RENEW_WAIT`], 4 s
/// (60 - 3 x 18 - 2). The session checks every 100 ms, so a renewal is never more than that late.
pub const LEASE_RENEW: Duration = renew_cadence(LEASE, RENEW_WAIT);

/// How often the session renews a held lease.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Renew {
    /// From the lease period the session knows (the board's once a describe gave it) and
    /// [`Lease::renew_wait`], by [`renew_cadence`]. The product's.
    Derived,
    /// Every this long, whatever the period: a test's or a tool's fixed cadence.
    Every(Duration),
}

/// The prefix of the resources a node's bridge lists its devices under.
// board: Lemnos b5201d60 service/orion/src/lib.rs:52 (RESOURCE_PREFIX)
const DEVICE_PREFIX: &str = "lemnos.";
// board: Lemnos b5201d60 service/orion/src/lib.rs:54 (RESOURCE_KIND)
const DEVICE_KIND: &str = "lemnos.device";

/// The clock the lease is measured on. A session reads it for every silence, renewal and lapse. The
/// real clock is the monotonic time since it was made. A manual clock moves only when a test moves it
/// with [`Clock::advance`], so a test states "now the lease has passed" instead of sleeping and hoping.
#[derive(Clone, Debug)]
pub struct Clock {
    source: Arc<Source>,
}

#[derive(Debug)]
enum Source {
    Real(std::time::Instant),
    Manual(Mutex<Duration>),
}

impl Clock {
    /// The monotonic clock of this process: what a production session uses.
    #[must_use]
    pub fn real() -> Self {
        Self {
            source: Arc::new(Source::Real(std::time::Instant::now())),
        }
    }

    /// A clock that stands still until [`Clock::advance`] moves it. It starts at zero.
    #[must_use]
    pub fn manual() -> Self {
        Self {
            source: Arc::new(Source::Manual(Mutex::new(Duration::ZERO))),
        }
    }

    /// The time on this clock, from its start.
    #[must_use]
    pub fn now(&self) -> Duration {
        match &*self.source {
            Source::Real(origin) => origin.elapsed(),
            Source::Manual(now) => *now.lock().unwrap_or_else(PoisonError::into_inner),
        }
    }

    /// Moves a manual clock forward by `by`. A real clock does not move: it is only advanced by time
    /// passing, so this does nothing on it.
    pub fn advance(&self, by: Duration) {
        if let Source::Manual(now) = &*self.source {
            *now.lock().unwrap_or_else(PoisonError::into_inner) += by;
        }
    }
}

/// The period and the renewal interval of a session's lease.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lease {
    /// How long a caller may stay silent before the board drops its holds ([`LEASE`]).
    pub period: Duration,
    /// How often the session renews while holds exist ([`Renew::Derived`] for a product).
    pub renew: Renew,
    /// How long one renewal waits for the bridge's answer ([`RENEW_WAIT`]).
    pub renew_wait: Duration,
    /// Whether the board keeps a lease for this session. `false` sends nothing, lists nothing and
    /// records no lapse. The locked board is [`LEASE_IN_FORCE`]; a test turns it on.
    pub in_force: bool,
    /// `false` only for the bench's lapse check (the atlas-next hold command, which sets it from its own
    /// bench variable): renew ONCE, the first renewal that opens the lease on the board and reads its
    /// period, then never again. Lapses are still recorded. A product session always keeps renewing.
    pub keep_renewing: bool,
}

impl Lease {
    /// The lease as the board keeps it at the locked revision ([`LEASE_IN_FORCE`]).
    pub const DEFAULT: Self = Self {
        period: LEASE,
        renew: Renew::Derived,
        renew_wait: RENEW_WAIT,
        in_force: LEASE_IN_FORCE,
        keep_renewing: true,
    };

    /// How long after the last request to the bridge a renewal is due, for a lease of `period` (the
    /// board's once its describe gave it, else [`Lease::period`]).
    #[must_use]
    pub const fn renew_after(&self, period: Duration) -> Duration {
        match self.renew {
            Renew::Derived => renew_cadence(period, self.renew_wait),
            Renew::Every(every) => every,
        }
    }
}

/// What the session's renewals came to: how many the bridge renewed, how many failed (a refusal, or
/// an error that is not a lost session), and the last attempt. For observers (see [`crate::Handle::renewals`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Renewals {
    /// Renewals the bridge answered successfully.
    pub renewed: u64,
    /// Renewal attempts that were refused, or failed for another reason, and are tried again.
    pub failed: u64,
    /// The last attempt, if one has been made.
    pub last: Option<RenewalEvent>,
}

/// One renewal attempt: when it was sent, on the session clock, and what came of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RenewalEvent {
    /// When the attempt was sent, on the session's clock (see [`Clock`]).
    pub at: Duration,
    /// Whether the bridge renewed the lease.
    pub renewed: bool,
    /// The board's lease period its describe reply gave, when the attempt renewed and it gave one.
    pub period: Option<Duration>,
}

impl Default for Lease {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// What a session's holds share: how many exist, how many lapses the session recorded, and the
/// lease period the board gave (or the default, until it has).
#[derive(Debug)]
pub(crate) struct Shared {
    holds: AtomicUsize,
    lapses: watch::Sender<u64>,
    renewals: watch::Sender<Renewals>,
    /// The board's lease period in milliseconds; 0 until a describe reply gave one.
    period_ms: AtomicU64,
    /// The period kept until the board gives its own (see [`Lease::period`]).
    fallback: Duration,
}

impl Shared {
    pub(crate) fn new(fallback: Duration) -> Self {
        Self {
            holds: AtomicUsize::new(0),
            lapses: watch::channel(0).0,
            renewals: watch::channel(Renewals::default()).0,
            period_ms: AtomicU64::new(0),
            fallback,
        }
    }

    /// The board's lease period: the one a describe gave, else the fallback.
    pub(crate) fn period(&self) -> Duration {
        match self.period_ms.load(Ordering::SeqCst) {
            0 => self.fallback,
            ms => Duration::from_millis(ms),
        }
    }

    pub(crate) fn set_period(&self, period: Duration) {
        let ms = u64::try_from(period.as_millis()).unwrap_or(u64::MAX).max(1);
        self.period_ms.store(ms, Ordering::SeqCst);
    }

    /// How many holds exist now.
    pub(crate) fn holds(&self) -> usize {
        self.holds.load(Ordering::SeqCst)
    }

    /// Records a lapse: the board may have dropped every hold.
    pub(crate) fn lapse(&self) {
        self.lapses.send_modify(|count| *count += 1);
    }

    fn count(&self) -> u64 {
        *self.lapses.borrow()
    }

    /// Records one renewal attempt: sent at `at`, renewed or not, with the board's period when it gave one.
    pub(crate) fn record_renewal(&self, at: Duration, renewed: bool, period: Option<Duration>) {
        self.renewals.send_modify(|counts| {
            if renewed {
                counts.renewed += 1;
            } else {
                counts.failed += 1;
            }
            counts.last = Some(RenewalEvent {
                at,
                renewed,
                period,
            });
        });
    }

    /// A receiver of the lapse count, for a holder that waits on the board.
    pub(crate) fn lapses_watch(&self) -> watch::Receiver<u64> {
        self.lapses.subscribe()
    }

    /// A receiver of the renewal record (see [`Renewals`]).
    pub(crate) fn renewals_watch(&self) -> watch::Receiver<Renewals> {
        self.renewals.subscribe()
    }
}

/// A hold on a session's board: while it exists, the session keeps the board's lease alive.
///
/// Cheap to clone; each clone is a hold of its own, and each drop ends one. Several holders may
/// hold at once. A hold does not keep the session connected and does not make a call by itself.
#[derive(Debug)]
pub struct Hold {
    shared: Arc<Shared>,
    /// The lapse count this hold has seen. A higher count is a lapse it has not yet acknowledged.
    seen: u64,
}

impl Hold {
    /// The board's lease period as this session knows it: the one the board's describe reply gave, or
    /// the default until one has.
    #[must_use]
    pub fn lease_period(&self) -> Duration {
        self.shared.period()
    }

    pub(crate) fn take(shared: &Arc<Shared>) -> Self {
        shared.holds.fetch_add(1, Ordering::SeqCst);
        Self {
            shared: Arc::clone(shared),
            seen: shared.count(),
        }
    }

    /// Whether the session lapsed while this hold existed and has not been acknowledged: the board
    /// may have dropped what the hold held. Its outcome is then "the board may have dropped the
    /// hold", not whatever the board's last answer said.
    #[must_use]
    pub fn lapsed(&self) -> bool {
        self.shared.count() > self.seen
    }

    /// Takes the lapses so far as seen: [`Hold::lapsed`] is false until the next one. A holder that
    /// handles a lapse by sending its work again calls this first.
    pub fn acknowledge(&mut self) {
        self.seen = self.shared.count();
    }
}

impl Clone for Hold {
    fn clone(&self) -> Self {
        self.shared.holds.fetch_add(1, Ordering::SeqCst);
        Self {
            shared: Arc::clone(&self.shared),
            seen: self.seen,
        }
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        self.shared.holds.fetch_sub(1, Ordering::SeqCst);
    }
}

/// The sentence a holder shows when the session lapsed while its hold existed: what the silence
/// cost, in words a person can act on. `what` names the hold (a run, a file, a shell).
#[must_use]
pub fn lapse_words(period: Duration, what: &str) -> String {
    format!(
        "Atlas sent nothing to this board for more than {} seconds, the board's lease, so the board may have dropped the hold on {what}",
        period.as_secs()
    )
}

/// The `lease_seconds` a describe reply carries on its device record (`device generation=... lease_seconds=60`),
/// when the board gives one. The record is the reply's `device` line, after its `describe 1` version line.
// board: Lemnos b5201d60 service/orion/src/description.rs:246 (`number(&mut out, "lease_seconds", ...)`, written only when the lease is on).
#[must_use]
pub fn lease_seconds_of(description: &str) -> Option<Duration> {
    // The reply's first line is its version (`describe 1`); the device record follows it.
    let device = description
        .lines()
        .find(|line| line.starts_with("device "))?;
    device
        .split_whitespace()
        .find_map(|word| word.strip_prefix("lease_seconds="))
        .and_then(|value| value.parse::<u64>().ok())
        .filter(|seconds| *seconds > 0)
        .map(Duration::from_secs)
}

/// The resource of the device the renewal goes through, as the bridge lists it: the first
/// `lemnos.device` resource under the prefix. `None` when the node lists no device.
pub(crate) fn device_for_renewal(orion: &Orion) -> Result<Option<String>, OrionError> {
    let found = orion.resources(DEVICE_PREFIX)?;
    Ok(found
        .into_iter()
        .find(|resource| resource.kind == DEVICE_KIND)
        .map(|resource| resource.name))
}

/// What one renewal found: whether the bridge renewed the lease, and the lease period its describe
/// reply gave, when it gave one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Renewal {
    pub renewed: bool,
    pub period: Option<Duration>,
    /// The renewal ran out of its wait (the board did not answer in time): it is sent again at once.
    pub timed_out: bool,
}

/// Renews the lease through the bridge of `device` (a resource name from [`device_for_renewal`]).
///
/// It is one action run on the device's `.call describe`, which reads the description and changes
/// nothing. The session calls it only while [`Lease::in_force`] is set. Its reply carries the board's
/// lease period (see [`lease_seconds_of`]).
///
/// `renewed` only when the bridge answered the renewal successfully. A refusal, a run that did not
/// succeed, or one that did not finish in `wait` (the run is then cancelled, and the cancel is a
/// request too) is not renewed. A refusal is tried again on a backoff; a renewal that ran out of time
/// is `timed_out`, and the session sends it again at once (see [`renew_cadence`]).
///
/// # Errors
///
/// [`OrionError`] when the session is gone or the run could not be sent. The caller checks
/// [`OrionError::is_lost`].
pub(crate) fn renew(
    orion: &Orion,
    _node: &NodeName,
    device: &str,
    wait: Duration,
) -> Result<Renewal, OrionError> {
    // The renewal is the bridge's `describe` with no other argument: the device's description as
    // text, a read. The call is built in one place (`crate::lemnos`): the device's resource, the bridge's `describe`.
    let refused = Renewal {
        renewed: false,
        period: None,
        timed_out: false,
    };
    let Ok(call) = crate::lemnos::describe_call(device) else {
        return Ok(refused);
    };
    let mut run = orion.run(&ActionCall {
        name: &call.name,
        target: call.target,
        args: &call.args,
        deadline_ms: 0,
        detached: false,
    })?;
    match run.finish(wait) {
        Ok(finished) if matches!(finished.outcome, Outcome::Succeeded) => {
            let text = String::from_utf8_lossy(&finished.output);
            Ok(Renewal {
                renewed: true,
                period: lease_seconds_of(&text),
                timed_out: false,
            })
        }
        Ok(_) => Ok(refused),
        Err(ClientError::Refused { .. }) => Ok(refused),
        Err(ClientError::Io(error)) if error.kind() == std::io::ErrorKind::TimedOut => {
            let _ = run.cancel();
            Ok(Renewal {
                timed_out: true,
                ..refused
            })
        }
        Err(error) => Err(OrionError::Client(error)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cadence_leaves_room_for_three_full_renewal_waits_before_the_lease_ends() {
        // The default: 60 s lease, 18 s renewal waits, 2 s margin.
        assert_eq!(LEASE_RENEW, Duration::from_secs(4));
        assert_eq!(Lease::DEFAULT.renew_after(LEASE), LEASE_RENEW);
        assert!(LEASE_RENEW + RENEW_WAIT * RENEWALS_BEFORE_LAPSE <= LEASE);
        // A board's own period is used once known.
        assert_eq!(
            Lease::DEFAULT.renew_after(Duration::from_secs(120)),
            Duration::from_secs(64)
        );
        // A lease shorter than the waits: as often as allowed.
        assert_eq!(
            renew_cadence(Duration::from_secs(10), RENEW_WAIT),
            RENEW_FLOOR
        );
        // A fixed cadence is kept as given.
        let fixed = Lease {
            renew: Renew::Every(Duration::from_secs(3600)),
            ..Lease::DEFAULT
        };
        assert_eq!(fixed.renew_after(LEASE), Duration::from_secs(3600));
    }

    #[test]
    fn the_period_is_the_device_records_lease_seconds() {
        let text = "describe 1\ndevice generation=4 lease_seconds=30 state=off\ncontract index=0 tag=\"x\"";
        assert_eq!(lease_seconds_of(text), Some(Duration::from_secs(30)));
    }

    #[test]
    fn a_board_that_gives_no_lease_seconds_leaves_the_default_to_the_session() {
        assert_eq!(
            lease_seconds_of("describe 1\ndevice generation=4 state=off"),
            None
        );
        assert_eq!(lease_seconds_of("describe 1\ndevice lease_seconds=0"), None);
        assert_eq!(lease_seconds_of(""), None);
    }

    #[test]
    fn the_lapse_sentence_names_the_period_and_the_hold() {
        let words = lapse_words(Duration::from_secs(60), "run 7");
        assert!(words.contains("for more than 60 seconds"), "{words}");
        assert!(words.contains("the hold on run 7"), "{words}");
    }
}
