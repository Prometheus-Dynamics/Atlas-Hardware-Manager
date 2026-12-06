//! Scripted failures for the simulated node.
//!
//! A script is a queue per action: the next run of that action does what its entry says,
//! then the queue moves on. Anything not scripted answers normally. Link faults apply to
//! the next connection that comes through the node's link. Nothing here is timed by chance:
//! a test says exactly which run fails.

use std::collections::{BTreeMap, VecDeque};
use std::time::Duration;

/// What one run of an action does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Behaviour {
    /// Runs normally.
    Answer,
    /// Refused without running: the outcome is `Rejected` and nothing changes.
    Refuse(String),
    /// Runs and fails: the outcome is `Failed` and nothing changes.
    Fail(String),
    /// Runs normally, over this many of the node's ticks, and says how far it is on each one. A test
    /// uses it to read a run's progress; no board action is slow by name.
    Slow(u32),
    /// Starts, then never makes progress or finishes until it is cancelled.
    Stall,
    /// A starved board: the call makes no progress, and lemnosd ends it `TIMED_OUT` (code 110, with its
    /// words) once this much time has passed, as lemnosd does with a call it judges over its bound (up
    /// to 8 times its deadline when the call waited for a CPU; Lemnos 5c5e3634 docs/daemon.md:841).
    Starved(Duration),
    /// The service restarts as this run starts: every running job is lost (`-4`), and this
    /// run is answered as lost too. Nothing resumes.
    RestartDaemon,
    /// Runs and takes effect, but the program that runs it goes away before it answers: node logic
    /// ends the run as `Failed` with code 0, no output and [`PROVIDER_GONE`] (Orion 6bd4d28f
    /// crates/node/action-list/src/lib.rs:735). A real board does this when it restarts into a
    /// trial or reboots: the bridge stops before the run's answer is sent.
    AnswerLost,
}

/// Node logic's words for a run whose program went away (Orion 6bd4d28f
/// crates/node/action-list/src/lib.rs:735).
pub const PROVIDER_GONE: &str = "the program that runs it went away";

/// The words a [`Behaviour::Starved`] run ends with: lemnosd's, for a call it ended at its bound.
pub const STARVED_WORDS: &str = "TIMED_OUT: the call ran past its deadline (not counting time it waited for a CPU, up to 8 times that)";

/// What happens to one connection through the node's link.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkFault {
    /// The connection is cut once this many bytes have gone from the client to the node.
    Drop { after_bytes: u64 },
    /// Nothing moves in either direction for this long, then the link carries on.
    Stall { pause: Duration },
}

/// The queues of scripted failures.
#[derive(Clone, Debug, Default)]
pub struct Script {
    actions: BTreeMap<String, VecDeque<Behaviour>>,
    links: VecDeque<LinkFault>,
    describes: VecDeque<Duration>,
}

impl Script {
    /// Nothing scripted: everything answers normally.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Queues `behaviour` for the next run of `action` that no earlier entry covers.
    pub fn push_action(&mut self, action: &str, behaviour: Behaviour) {
        self.actions
            .entry(action.to_string())
            .or_default()
            .push_back(behaviour);
    }

    /// Takes what the next run of `action` does.
    pub fn take_action(&mut self, action: &str) -> Behaviour {
        self.actions
            .get_mut(action)
            .and_then(VecDeque::pop_front)
            .unwrap_or(Behaviour::Answer)
    }

    /// Delays the next `describe` through a device's bridge (a lease renewal is one) by `after`: it is
    /// answered as usual, that much later, as a starved board answers it.
    pub fn push_describe(&mut self, after: Duration) {
        self.describes.push_back(after);
    }

    /// Takes the delay of the next `describe`, if one is scripted.
    pub fn take_describe(&mut self) -> Option<Duration> {
        self.describes.pop_front()
    }

    /// Queues a fault for the next connection through the link.
    pub fn push_link(&mut self, fault: LinkFault) {
        self.links.push_back(fault);
    }

    /// Takes the fault for the next connection, if one is queued.
    pub fn take_link(&mut self) -> Option<LinkFault> {
        self.links.pop_front()
    }
}
