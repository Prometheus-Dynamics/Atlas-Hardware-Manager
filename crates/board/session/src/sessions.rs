//! The nodes Atlas keeps sessions with: one monitor per node, started on first use, and the
//! manual off that stops watching a node until it is turned on again.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use orion::node::Node;
use orion::{Address, Identity};

use std::time::Duration;

use crate::lease::{Clock, Lease};
use crate::monitor::{CALL_WAIT, CONNECT_TIMEOUT, Handle, Monitor, Pause};

/// The monitors of the nodes this program is watching.
#[derive(Debug)]
pub struct Sessions {
    pause: Arc<dyn Pause>,
    call_wait: Duration,
    /// The bound on one answer of a call (see [`Monitor::start_bounded`]).
    reply_bound: Duration,
    lease: Lease,
    clock: Clock,
    identity: Option<Held>,
    hello_filter: Option<fn(&Node) -> bool>,
    monitors: Mutex<BTreeMap<String, Monitor>>,
    off: Mutex<BTreeSet<String>>,
}

/// The client key a [`Sessions::with_identity`] holds. Its `Debug` prints no key bytes.
#[derive(Clone, Copy)]
struct Held([u8; 32]);

impl std::fmt::Debug for Held {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Held(..)")
    }
}

impl Sessions {
    /// No node is watched until [`Sessions::handle`] names it. `pause` is the wait between tries.
    /// Calls wait [`CALL_WAIT`] for their answer.
    ///
    /// Each monitor this starts signs its sessions with a key of its own, made when it starts.
    /// A real program uses [`Sessions::with_identity`], so that every session presents the same
    /// client key.
    pub fn new(pause: Arc<dyn Pause>) -> Self {
        Self::with_call_wait(pause, CALL_WAIT)
    }

    /// As [`Sessions::new`], but every monitor this starts signs its sessions with the client key
    /// of `secret` (the 32-byte Ed25519 secret of the program's identity). Nothing else changes:
    /// pins, `accepts` and the other key are as they are for [`Sessions::new`].
    pub fn with_identity(pause: Arc<dyn Pause>, secret: [u8; 32]) -> Self {
        let mut sessions = Self::new(pause);
        sessions.identity = Some(Held(secret));
        sessions
    }

    /// As [`Sessions::new`], with the wait for a call's answer chosen by the caller.
    pub fn with_call_wait(pause: Arc<dyn Pause>, call_wait: Duration) -> Self {
        Self {
            pause,
            call_wait,
            reply_bound: CONNECT_TIMEOUT,
            lease: Lease::DEFAULT,
            clock: Clock::real(),
            identity: None,
            hello_filter: None,
            monitors: Mutex::new(BTreeMap::new()),
            off: Mutex::new(BTreeSet::new()),
        }
    }

    /// As built, with the bound on one answer of a call chosen by the caller (production keeps
    /// [`CONNECT_TIMEOUT`]). Sessions started after this use it; a test shortens it.
    #[must_use]
    pub fn with_reply_bound(mut self, bound: Duration) -> Self {
        self.reply_bound = bound;
        self
    }

    /// As built, with the lease the sessions keep for their holds. Sessions started after this
    /// use it; the locked board's lease is [`Lease::DEFAULT`]. A test shortens it.
    #[must_use]
    pub fn with_lease(mut self, lease: Lease) -> Self {
        self.lease = lease;
        self
    }

    /// As built, with the clock the sessions measure their leases on. A test passes a manual clock and
    /// moves it; production keeps [`Clock::real`].
    #[must_use]
    pub fn with_clock(mut self, clock: Clock) -> Self {
        self.clock = clock;
        self
    }

    /// Limit this registry to the peers its caller manages. A rejected signed
    /// hello is never published, used for calls, or trusted on first contact.
    /// A filter can only exclude peers. Existing pins still apply to the handshake.
    #[must_use]
    pub fn with_hello_filter(mut self, filter: fn(&Node) -> bool) -> Self {
        self.hello_filter = Some(filter);
        self
    }

    /// The handle for the node at `address`. Its monitor starts on first use.
    ///
    /// `None` while the node is turned off. Nothing turns a node off by itself, and asking for
    /// its handle does not turn it on.
    pub fn handle(&self, address: &Address) -> Option<Handle> {
        let key = address.to_string();
        if lock(&self.off).contains(&key) {
            return None;
        }
        let mut monitors = lock(&self.monitors);
        let monitor = monitors.entry(key).or_insert_with(|| {
            Monitor::start_filtered(
                address.clone(),
                None,
                self.pause.clone(),
                self.call_wait,
                self.lease,
                self.clock.clone(),
                self.client_key(),
                self.reply_bound,
                self.hello_filter,
            )
        });
        Some(monitor.handle())
    }

    /// As [`Sessions::handle`], for a node whose key the caller already knows. A monitor that
    /// starts now is pinned to `key` from its first connect: a different node at the address is
    /// refused at once. A monitor that is already running keeps the key it has.
    pub fn handle_pinned(&self, address: &Address, key: [u8; 32]) -> Option<Handle> {
        let key_text = address.to_string();
        if lock(&self.off).contains(&key_text) {
            return None;
        }
        let mut monitors = lock(&self.monitors);
        let monitor = monitors.entry(key_text).or_insert_with(|| {
            Monitor::start_filtered(
                address.clone(),
                Some(key),
                self.pause.clone(),
                self.call_wait,
                self.lease,
                self.clock.clone(),
                self.client_key(),
                self.reply_bound,
                self.hello_filter,
            )
        });
        Some(monitor.handle())
    }

    /// A person's act: the node at `address` now means `key`. Its session is pinned to that key
    /// from now on, and starts fresh. Returns `false` if no monitor is watching `address`. Nothing
    /// calls this on its own.
    pub fn accept_key(&self, address: &str, key: [u8; 32]) -> bool {
        lock(&self.monitors)
            .get(address)
            .is_some_and(|monitor| monitor.accept(key))
    }

    /// The handle for a node whose monitor is already running, by its address text. `None` if
    /// it was never asked for, or is turned off.
    pub fn existing(&self, address: &str) -> Option<Handle> {
        lock(&self.monitors).get(address).map(Monitor::handle)
    }

    /// Stops watching the node at `address` until [`Sessions::turn_on`]. Its session is closed
    /// and its monitor stops.
    pub fn turn_off(&self, address: &str) {
        lock(&self.off).insert(address.to_owned());
        let stopped = lock(&self.monitors).remove(address);
        drop(stopped);
    }

    /// Watches the node at `address` again after [`Sessions::turn_off`].
    pub fn turn_on(&self, address: &str) {
        lock(&self.off).remove(address);
    }
}

impl Sessions {
    /// The client key a new monitor signs with: the identity's, or a fresh key of its own.
    fn client_key(&self) -> [u8; 32] {
        self.identity
            .map_or_else(|| Identity::generate().secret(), |held| held.0)
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
