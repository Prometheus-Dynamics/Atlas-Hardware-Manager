//! One node, kept: a thread that connects, reads the node's hello document, and keeps the
//! connection. Orion's client is blocking and not `Send`, so each node's session lives on one
//! thread of its own. The rest of Atlas reaches it through a [`Handle`]: it reads the node's
//! [`Presence`] from a watch channel, and runs calls on the live client with
//! [`Handle::with_client`].
//!
//! The thread follows the failure rule: a connection that fails or breaks is tried again after
//! a delay that doubles up to the cap ([`crate::backoff`]), and a success starts the delays
//! again. It never gives up by itself; dropping the [`Monitor`] is the only way it stops.
//! There is no timer of its own: it waits on the session, and calls are answered on the same
//! thread between pumps of the session.
//!
//! Connections are signed with the monitor's client key: a fresh one made when the monitor starts
//! (see [`Monitor::start_full`]), or the caller's identity (see [`Monitor::start_identified`]). A
//! node with security on accepts a signed client, a plain one it refuses.
//!
//! # The key a node was seen with
//!
//! A session pins the first admitted node key at its address for its whole life. Every later
//! connect is made to the address in Orion's pin form (`orion+tcp://host#<key>`), so Orion
//! refuses a different key during the handshake, before any call is made. A node that answers
//! with another key is never sent a call and never becomes [`Presence::Found`]: presence is
//! [`Presence::Replaced`] while the monitor keeps looking for the expected node. The expected
//! node answering again makes the session Found again. Only a person's explicit act, through
//! [`Monitor::accept`] (or [`crate::Sessions::accept_key`]), makes another key the new expected
//! one, and that starts a fresh session.
//!
//! A monitor may start with a key the caller already knows ([`Monitor::start_pinned`]): its
//! first connect is pinned too. Only an address that has never been seen, and has no known key,
//! is connected unpinned until a hello passes the registry filter (trust on first use).

use std::collections::VecDeque;
use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use orion::node::Node;
use orion::types::NodeName;
use orion::{Address, ClientError, Identity, Options, Orion, Patience, Reply};

use crate::seed::check_address;
use tokio::sync::{oneshot, watch};

use crate::backoff::Backoff;
use crate::busy::{self, BusyWait, Waiting, Waits};
use crate::failure::{Failure, FailureKind};
use crate::lease::{self, Clock, Hold, Lease, Renewals, Shared as LeaseShared};
use crate::long::{
    AnswerBound, Cancel, MAX_LONG_OPERATIONS, Outcome, STEP_WAIT, Step, StepError, SteppedTransfer,
};
use crate::time::{self, TimeOffer};

/// The program name this crate connects as.
pub const PROGRAM: &str = "atlas";
/// How long one wait during reconnect backoff sleeps between stop checks.
const POLL: Duration = Duration::from_millis(100);
/// How long an idle live session waits on the socket before re-checking the call queue.
/// Short enough that interactive UI clicks and back-to-back calls do not sit behind a 100 ms
/// poll gap, while keeping an idle session thread effectively asleep (<0.05% CPU).
const IDLE_POLL: Duration = Duration::from_millis(5);
/// How long one connect and its hello may take. It bounds nothing after the hello: a call's answer
/// waits under [`CALL_REPLY`].
pub(crate) const CONNECT_TIMEOUT: Duration = Duration::from_secs(2);
/// lemnosd's deadline on one call to a device when the board file sets no `call_deadline_ms` (no board
/// file under devices/ sets one). lemnosd is the authority on a call that runs too long: it ends it
/// `TIMED_OUT` with its own words, which is what a person should read, not Atlas giving up first.
// board: Lemnos b32cff0d docs/daemon.md:864 (`TIMED_OUT`: "2 s, or the board file's `call_deadline_ms`, not counting time it waited for a CPU, up to 8 times that")
pub const LEMNOS_CALL_DEADLINE: Duration = Duration::from_secs(2);
/// How many deadlines of wall time lemnosd lets a call that waited for a CPU run before it says `TIMED_OUT`
/// however long it waited (the same line of the bounds table).
pub const LEMNOS_STARVED_DEADLINES: u32 = 8;
/// The longest lemnosd takes to end one call with its own answer: 8 times its deadline, 16 s.
pub const LEMNOS_CALL_BOUND: Duration =
    LEMNOS_CALL_DEADLINE.saturating_mul(LEMNOS_STARVED_DEADLINES);
/// What Atlas adds to a bound of the board's before it gives up itself: the trip to the board and Orion's
/// relay of the answer, so the board's own answer arrives first.
pub const ANSWER_MARGIN: Duration = Duration::from_secs(2);
/// How long a run on the board's bridge (a short action, a lease renewal) waits for its end: lemnosd's bound
/// on the call and the margin, 18 s.
pub const BRIDGE_RUN_WAIT: Duration = LEMNOS_CALL_BOUND.saturating_add(ANSWER_MARGIN);
/// How long a call waits for its answer by default, before the caller is told lemnosd is not answering:
/// the bridge run's wait and the margin again (20 s), so a run's own end, or its own wait running out, is
/// what the caller hears first. Past it the node and lemnosd are not answering at all (a socket gone, no
/// bytes): Atlas's hard ceiling. A [`Sessions`](crate::Sessions) may be built with another wait.
pub const CALL_WAIT: Duration = BRIDGE_RUN_WAIT.saturating_add(ANSWER_MARGIN);
/// How a call on the session (and the lease's renewal and listing) waits for its answer: for as long
/// as the node is heard from, up to [`BRIDGE_RUN_WAIT`]. A starved board's late answer still
/// completes its call; only a dead link (nothing heard for the node's idle window, Orion's `Lost`)
/// ends the session. Past the ceiling the call alone fails, slow, and the session is kept.
pub(crate) const CALL_REPLY: Reply = Reply::Alive {
    ceiling: Some(BRIDGE_RUN_WAIT),
};

/// Whether `error` means the link is dead, so the session ends: the connection broke, or nothing
/// was heard from the node for its idle window. An answer that only ran past its wait (a
/// `TimedOut` under [`CALL_REPLY`]'s ceiling) is slow, not dead: Orion keeps the session.
pub(crate) fn link_dead(error: &orion::Error) -> bool {
    error.is_lost() && !slow_answer(error)
}

/// Whether `error` is an answer that ran past its wait on a session that is still good.
fn slow_answer(error: &orion::Error) -> bool {
    matches!(error, orion::Error::Client(ClientError::Io(io)) if io.kind() == std::io::ErrorKind::TimedOut)
}

/// What a caller is told when its call's answer ran past [`CALL_REPLY`]'s ceiling.
fn slow_failure() -> Failure {
    Failure::other(format!(
        "the board did not answer within {} s (the session is kept)",
        BRIDGE_RUN_WAIT.as_secs()
    ))
}

/// What a node is doing, as its monitor last saw it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Presence {
    /// Not tried yet, or re-pinned by a person and not yet connected again.
    Searching,
    /// Connected and identified: the node's hello document as it answered on connect. Its key is
    /// the session's pin.
    Found(Node),
    /// Not reachable now. The reason is the last error, in words.
    Lost(String),
    /// The address answers with a node key other than the one this session is pinned to. No
    /// call is sent to that node. `expected` is the pinned key. `found` is the key the other node
    /// proved it holds (Orion's `ClientError::OtherKey { answered }`), or `None` when the other node
    /// answered in a form that does not say it. It holds until the expected node answers again or a
    /// person accepts the new key.
    Replaced {
        /// The key this session was pinned to.
        expected: [u8; 32],
        /// The key the other node showed, if known.
        found: Option<[u8; 32]>,
    },
}

/// The most frames the session takes between two turns' steps while an operation runs. Each
/// frame is a few microseconds; the cap keeps a flood of answers from starving the steps.
const MAX_FRAMES_PER_TURN: usize = 64;

/// The reason a long operation gives when a person changes the node's key under it.
const CHANGED_BY_A_PERSON: &str = "the node's key was changed by a person";

/// Why a call on a node gave no answer. The two cases ask for different things.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SessionError {
    /// The node is gone: not connected, the session broke, the monitor stopped, or the node did
    /// not answer in time. Retry later, under the failure rule. A call that timed out may still
    /// have run on the node; a caller that must know checks the node again.
    Gone(String),
    /// The call reached the node on a live session and failed there: a refusal, or an error
    /// from the node. Retrying the same call gives the same answer. The kind of the refusal is
    /// carried as a value (see [`Failure`]), never read from its words.
    Failed(Failure),
}

impl fmt::Display for SessionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Gone(reason) => write!(f, "the node is gone: {reason}"),
            Self::Failed(reason) => write!(f, "the call failed: {reason}"),
        }
    }
}

impl std::error::Error for SessionError {}

/// The wait between tries. The monitor asks it to wait; the real one sleeps, a test's records
/// the delay. It returns early once `stop` is set.
pub trait Pause: Send + Sync + fmt::Debug {
    fn pause(&self, delay: Duration, stop: &AtomicBool);
}

/// Sleeps for real, in slices short enough that a stop is noticed at once.
#[derive(Debug, Default)]
pub struct RealPause;

impl Pause for RealPause {
    fn pause(&self, delay: Duration, stop: &AtomicBool) {
        let end = Instant::now() + delay;
        while !stop.load(Ordering::SeqCst) {
            let now = Instant::now();
            if now >= end {
                return;
            }
            thread::sleep((end - now).min(POLL));
        }
    }
}

/// One call waiting for the monitor thread. It runs on the live session, or is refused when
/// there is none. A long operation's start is a job too: it runs once, and then waits in `ops`.
trait Job: Send {
    /// Runs the call on the live session and answers its caller. `Err` when the session broke
    /// during the call, with the reason. `Ok(true)` when the node answered the request (a bridge
    /// request counts as renewing the lease only then). A long operation adds itself to `ops`.
    fn run(self: Box<Self>, orion: &Orion, ops: &mut Vec<Box<dyn Op>>) -> Result<bool, String>;
    /// Answers the caller without running the call: there is no session.
    fn refuse(self: Box<Self>, reason: &str);
    /// Whether this job starts a long operation, which counts against [`MAX_LONG_OPERATIONS`].
    fn is_long(&self) -> bool {
        false
    }
    /// Whether this job is a request to the board's bridge, which renews its lease (see
    /// [`crate::lease`]).
    fn bridge(&self) -> bool {
        false
    }
    /// When the job was queued.
    fn queued_at(&self) -> Instant;
    /// The monitor is about to send the job: its caller's wait for an answer starts now, and it is
    /// told how long the job was queued and what it was queued behind (see [`Handed`]).
    fn hand_over(&mut self, behind: Option<&'static str>);
}

/// What a call learns when the monitor sends it: how long it was queued behind the session's own
/// work, and behind what. The caller's wait ([`Handle::call_wait`]) counts from here, so time queued
/// behind Atlas's own work (a starved renewal, another call) is never taken from lemnosd's bound; it is
/// said on its own.
#[derive(Clone, Copy, Debug)]
struct Handed {
    queued: Duration,
    behind: Option<&'static str>,
}

/// The sender of a job's [`Handed`], and when the job was queued.
struct Handoff {
    queued_at: Instant,
    handed: Option<oneshot::Sender<Handed>>,
}

impl Handoff {
    fn new() -> (Self, oneshot::Receiver<Handed>) {
        let (handed, receiver) = oneshot::channel();
        (
            Self {
                queued_at: Instant::now(),
                handed: Some(handed),
            },
            receiver,
        )
    }

    fn hand_over(&mut self, behind: Option<&'static str>) {
        if let Some(handed) = self.handed.take() {
            let _ = handed.send(Handed {
                queued: self.queued_at.elapsed(),
                behind,
            });
        }
    }
}

/// The monitor's own work a call can wait behind, in the words a person reads.
const RENEWAL_WORK: &str = "a lease renewal";
const CALL_WORK: &str = "another call";
const STEP_WORK: &str = "a transfer's step";
/// How many of the monitor's latest pieces of work it keeps, to say what a call was queued behind.
const WORK_KEPT: usize = 64;
/// A call queued for less than this is not said to have been queued.
const QUEUED_SAID_FROM: Duration = Duration::from_secs(1);

/// One piece of the monitor's own work: what, when it began, how long it took.
#[derive(Clone, Copy, Debug)]
struct Work {
    what: &'static str,
    began: Instant,
    took: Duration,
}

/// The reply an operation's step needs: [`Reply::Alive`] with its ceiling, or the session's own
/// bound ([`Reply::Timeout`]) when it asks for none.
fn step_reply(op: &dyn Op) -> Reply {
    op.reply_ceiling()
        .map_or(Reply::Timeout, |ceiling| Reply::Alive {
            ceiling: Some(ceiling),
        })
}

/// The bound a step's answers wait under, in Atlas's words: `wanted` as the session set it, with
/// `own` the session's bound on one answer.
fn answer_bound(wanted: Reply, own: Duration) -> AnswerBound {
    match wanted {
        Reply::Alive {
            ceiling: Some(ceiling),
        } => AnswerBound::Alive { ceiling },
        _ => AnswerBound::Each(own),
    }
}

/// Sets the session's reply for the next wait, when it is not that already. Every wait reads the
/// reply when it runs, so the session sets it around each thing it does: the short bound before a
/// call, the operation's own before its step. `current` is the reply the connection has now.
fn set_reply(orion: &Orion, current: &mut Reply, wanted: Reply) {
    if *current != wanted {
        orion.set_reply(wanted);
        *current = wanted;
    }
}

/// A long operation running on the session, advanced one turn at a time.
trait Op {
    /// Takes one step (or notices a cancel) under `bound`, the wait the session set for its
    /// answers, and says what became of the operation.
    fn turn(&mut self, bound: AnswerBound) -> Turn;
    /// The session ends under the operation: its caller is told `reason`.
    fn end(self: Box<Self>, reason: &str);
    /// The reply ceiling the operation needs (see [`SteppedTransfer::reply_ceiling`]).
    fn reply_ceiling(&self) -> Option<Duration> {
        None
    }
}

/// What one turn of an operation did.
enum Turn {
    /// Still going.
    Stepped,
    /// Finished, and its caller has been answered.
    Finished,
    /// The session broke during its step. Its caller has been answered; the session ends.
    Lost(String),
}

struct Call<T, F> {
    call: F,
    reply: oneshot::Sender<Result<T, SessionError>>,
    /// Whether the call is a request to the board's bridge (see [`Handle::with_bridge`]).
    bridge: bool,
    handoff: Handoff,
}

impl<T, F> Job for Call<T, F>
where
    T: Send + 'static,
    F: FnOnce(&Orion) -> Result<T, orion::Error> + Send + 'static,
{
    fn bridge(&self) -> bool {
        self.bridge
    }

    fn queued_at(&self) -> Instant {
        self.handoff.queued_at
    }

    fn hand_over(&mut self, behind: Option<&'static str>) {
        self.handoff.hand_over(behind);
    }

    fn run(self: Box<Self>, orion: &Orion, _ops: &mut Vec<Box<dyn Op>>) -> Result<bool, String> {
        let Self { call, reply, .. } = *self;
        if reply.is_closed() {
            // The caller stopped waiting before its turn: the call is not started.
            return Ok(false);
        }
        match call(orion) {
            Ok(value) => {
                let _ = reply.send(Ok(value));
                Ok(true)
            }
            Err(error) if link_dead(&error) => {
                let text = error.to_string();
                let _ = reply.send(Err(SessionError::Gone(text.clone())));
                Err(text)
            }
            Err(error) if slow_answer(&error) => {
                let _ = reply.send(Err(SessionError::Failed(slow_failure())));
                Ok(false)
            }
            Err(error) => {
                let _ = reply.send(Err(SessionError::Failed(Failure::of(&error))));
                Ok(false)
            }
        }
    }

    fn refuse(self: Box<Self>, reason: &str) {
        let _ = self.reply.send(Err(SessionError::Gone(reason.to_owned())));
    }
}

/// A long operation's start, waiting for the session thread. Its operation is kept in `ops`
/// from then on.
struct Long<T, F> {
    start: F,
    reply: oneshot::Sender<Result<Outcome<T>, SessionError>>,
    cancel: Cancel,
    handoff: Handoff,
}

impl<T, F> Job for Long<T, F>
where
    T: Send + 'static,
    F: FnOnce(&Orion) -> Result<Box<dyn SteppedTransfer<T>>, orion::Error> + Send + 'static,
{
    fn queued_at(&self) -> Instant {
        self.handoff.queued_at
    }

    fn hand_over(&mut self, behind: Option<&'static str>) {
        self.handoff.hand_over(behind);
    }

    fn run(self: Box<Self>, orion: &Orion, ops: &mut Vec<Box<dyn Op>>) -> Result<bool, String> {
        let Self {
            start,
            reply,
            cancel,
            ..
        } = *self;
        if reply.is_closed() {
            return Ok(false);
        }
        if cancel.is_cancelled() {
            let _ = reply.send(Ok(Outcome::Cancelled));
            return Ok(false);
        }
        match start(orion) {
            Ok(transfer) => {
                ops.push(Box::new(Running {
                    transfer,
                    reply: Some(reply),
                    cancel,
                }));
                Ok(true)
            }
            Err(error) if link_dead(&error) => {
                let text = error.to_string();
                let _ = reply.send(Err(SessionError::Gone(text.clone())));
                Err(text)
            }
            Err(error) if slow_answer(&error) => {
                let _ = reply.send(Err(SessionError::Failed(slow_failure())));
                Ok(true)
            }
            Err(error) => {
                let _ = reply.send(Err(SessionError::Failed(Failure::of(&error))));
                Ok(true)
            }
        }
    }

    fn refuse(self: Box<Self>, reason: &str) {
        let _ = self.reply.send(Err(SessionError::Gone(reason.to_owned())));
    }

    fn is_long(&self) -> bool {
        true
    }
}

/// A started long operation: its transfer, its caller's answer, and its cancel request.
struct Running<T> {
    transfer: Box<dyn SteppedTransfer<T>>,
    reply: Option<oneshot::Sender<Result<Outcome<T>, SessionError>>>,
    cancel: Cancel,
}

impl<T: Send + 'static> Op for Running<T> {
    fn reply_ceiling(&self) -> Option<Duration> {
        self.transfer.reply_ceiling()
    }

    fn turn(&mut self, bound: AnswerBound) -> Turn {
        let Some(reply) = self.reply.take() else {
            return Turn::Finished;
        };
        // A cancel, or a caller that stopped waiting, lands here: at the boundary, never mid-step.
        if self.cancel.is_cancelled() || reply.is_closed() {
            self.transfer.cancel();
            let _ = reply.send(Ok(Outcome::Cancelled));
            return Turn::Finished;
        }
        self.transfer.answer_bound(bound);
        match self.transfer.step(STEP_WAIT) {
            Ok(Step::Progress) => {
                self.reply = Some(reply);
                Turn::Stepped
            }
            Ok(Step::Done(value)) => {
                let _ = reply.send(Ok(Outcome::Done(value)));
                Turn::Finished
            }
            Err(StepError::Failed(reason)) => {
                let _ = reply.send(Err(SessionError::Failed(reason)));
                Turn::Finished
            }
            Err(StepError::Lost(reason)) => {
                let _ = reply.send(Err(SessionError::Gone(reason.clone())));
                Turn::Lost(reason)
            }
        }
    }

    fn end(mut self: Box<Self>, reason: &str) {
        if let Some(reply) = self.reply.take() {
            self.transfer.cancel();
            let _ = reply.send(Err(SessionError::Gone(reason.to_owned())));
        }
    }
}

/// Code run on the session's own thread after every pump of the session, while it returns `true`
/// (see [`Handle::on_each_pump`]). It is given the live client, so it can look at what the pump took in
/// (a topic's newest sample) the moment it came, and tell its owner. It must not block: the
/// session's calls wait while it runs.
pub type Watcher = Box<dyn FnMut(&Orion) -> bool + Send>;

/// A person's order to a monitor. Orders are taken between connects and between a session's
/// calls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Order {
    /// This address now means this key: the session is pinned to it and starts fresh.
    Accept([u8; 32]),
}

/// The monitor of one node. Dropping it stops its thread.
#[derive(Debug)]
pub struct Monitor {
    handle: Handle,
    orders: mpsc::Sender<Order>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

/// The sessions connected in this process, numbered as they connect (see [`Handle::session`]).
static SESSIONS: AtomicU64 = AtomicU64::new(0);

/// How one of the session's calls went, kept so a slow call can be explained afterwards: how
/// long it was queued behind the session's own work and what that was, how long the node took to
/// answer once it was sent, and how many times a busy refusal sent it again (see
/// [`Handle::recent_calls`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CallTiming {
    /// How long it waited in the session's queue before it was sent.
    pub queued: Duration,
    /// What it was queued behind, when it was queued at all.
    pub behind: Option<&'static str>,
    /// How long after it was sent the answer came; `None` when none came in the call's wait.
    pub answered: Option<Duration>,
    /// How many times it was sent again after the board refused it as busy.
    pub busy_retries: u32,
}

/// How many calls [`Handle::recent_calls`] keeps.
pub const RECENT_CALLS: usize = 16;

/// What the rest of Atlas holds of a monitor: the node's address and presence, and the way to
/// run calls on its live session. Cheap to clone.
#[derive(Clone, Debug)]
pub struct Handle {
    address: Address,
    presence: watch::Receiver<Presence>,
    calls: mpsc::Sender<Box<dyn Job>>,
    /// Where [`Handle::on_each_pump`] hands its watchers to the monitor thread.
    watches: mpsc::Sender<Watcher>,
    call_wait: Duration,
    lease: Arc<LeaseShared>,
    /// Counts the sessions this monitor has connected: each connect that finds the node takes the
    /// next number (see [`Handle::session`]).
    serial: Arc<AtomicU64>,
    /// The session's calls that are waiting out a busy board (see [`crate::busy`]).
    busy: Arc<Waits>,
    /// What became of the session's offer of this computer's time (see [`crate::time`]).
    time: watch::Receiver<TimeOffer>,
    /// The last [`RECENT_CALLS`] calls' timings, the newest last.
    recent: Arc<std::sync::Mutex<VecDeque<CallTiming>>>,
}

impl Handle {
    /// What became of this session's offer of the operator's time, as a watch: taken (and how
    /// often the board asks), not wanted by this board, or refused. It starts again at
    /// [`TimeOffer::NotOffered`] whenever the node is lost.
    pub fn time_offer(&self) -> watch::Receiver<TimeOffer> {
        self.time.clone()
    }

    /// The address this monitor keeps.
    pub const fn address(&self) -> &Address {
        &self.address
    }

    /// How long a call on this node waits for its answer (see [`CALL_WAIT`]).
    pub const fn call_wait(&self) -> Duration {
        self.call_wait
    }

    /// What the node is doing now, as the last connect saw it.
    pub fn presence(&self) -> Presence {
        self.presence.borrow().clone()
    }

    /// A receiver of presence changes, for code that waits on them.
    pub fn watch(&self) -> watch::Receiver<Presence> {
        self.presence.clone()
    }

    /// The number of the session this monitor is on: it counts the connects that found the node, so
    /// it changes each time the session is lost and found again. A run number the node gave is only
    /// known within the session it was issued in; a caller that records the session with a call
    /// compares it when the call's answer is used (see `Issued` in the board actions).
    pub fn session(&self) -> u64 {
        if matches!(*self.presence.borrow(), Presence::Found(_)) {
            self.serial.load(Ordering::SeqCst)
        } else {
            0
        }
    }

    /// The key of the node this session is connected to now, if it is connected. A caller that
    /// resumes work on a node compares this with the key the work started on: a different key is
    /// a different node.
    pub fn node_key(&self) -> Option<[u8; 32]> {
        match &*self.presence.borrow() {
            Presence::Found(node) => Some(node.public_key),
            Presence::Searching | Presence::Lost(_) | Presence::Replaced { .. } => None,
        }
    }

    /// The same handle, with its calls waiting `call_wait` for their answer. For a call that is
    /// long by nature, such as a file push: the wait then bounds a node that does not answer,
    /// not how long the call may run. The call still ends when its session ends.
    #[must_use]
    pub fn waiting(&self, call_wait: Duration) -> Self {
        Self {
            call_wait,
            ..self.clone()
        }
    }

    /// The busy wait this session shows: `Some` while one of its calls has been refused busy for
    /// long enough to say so ([`busy::SHOWN_AFTER`]) and is still being sent again. For the page a
    /// person is looking at.
    #[must_use]
    pub fn busy_wait(&self) -> watch::Receiver<Option<BusyWait>> {
        self.busy.shown()
    }

    /// A person's act: stop waiting for the busy board. Every call of this session that is being
    /// sent again is handed back now, as the refusal it last got.
    pub fn stop_busy(&self) {
        self.busy.stop();
    }

    /// Runs `call` on the node's live client and returns what it answers.
    ///
    /// The closure runs on the monitor's own thread, which is the only place the client may be
    /// used. It must not block for long: while it runs, the node's other calls wait. A transfer
    /// that takes long is a long operation ([`Handle::long`]), which the session advances in steps.
    ///
    /// # Errors
    ///
    /// [`SessionError::Gone`] when the node is not connected now, the session breaks during the
    /// call, the monitor has stopped, or the node does not answer within the handle's call wait
    /// (`CALL_WAIT` unless the sessions were built with another). The
    /// closure's own error ends up as [`SessionError::Failed`] when the session is still up.
    ///
    /// A closure that ends with Orion's busy (`is_busy`: the board had no room for the call and did
    /// not take it) is run again after the failure rule's next delay, so it may run more than once.
    /// The wait has no end of its own: it is shown once it is long ([`Handle::busy_wait`]), and when a
    /// person stops it ([`Handle::stop_busy`]) the busy is handed back as [`SessionError::Failed`] of
    /// kind [`FailureKind::Busy`], with the board's words.
    pub async fn with_client<T, F>(&self, call: F) -> Result<T, SessionError>
    where
        T: Send + 'static,
        F: FnMut(&Orion) -> Result<T, orion::Error> + Send + 'static,
    {
        self.send_call(call, false).await
    }

    /// As [`Handle::with_client`], for a call that is a request to the board's bridge: an action
    /// run, or its cancel. Such a request renews the board's lease for this session, so the
    /// session sends no renewal of its own until the lease period is near again (see
    /// [`crate::lease`]). Reads that do not reach the bridge use [`Handle::with_client`].
    ///
    /// # Errors
    ///
    /// As [`Handle::with_client`].
    pub async fn with_bridge<T, F>(&self, call: F) -> Result<T, SessionError>
    where
        T: Send + 'static,
        F: FnMut(&Orion) -> Result<T, orion::Error> + Send + 'static,
    {
        self.send_call(call, true).await
    }

    /// Sends `call` and waits for its answer. A board that answers Busy had no room for the call
    /// yet and did not take it (Orion e51e6dcd, `is_busy`: "never a final no"), so the call is sent
    /// again after the failure rule's next delay ([`Backoff`]). The wait is listed for the page once
    /// it will have lasted [`busy::SHOWN_AFTER`], and it ends as the refusal it is only when a person
    /// stops it: a board with no room now has room later. A refusal because
    /// another holds what was asked for ([`FailureKind::Held`]) is not this: it is returned at once.
    async fn send_call<T, F>(&self, call: F, bridge: bool) -> Result<T, SessionError>
    where
        T: Send + 'static,
        F: FnMut(&Orion) -> Result<T, orion::Error> + Send + 'static,
    {
        let call = Arc::new(std::sync::Mutex::new(call));
        let mut backoff = Backoff::default();
        let mut waiting: Option<Waiting> = None;
        let mut stops = self.busy.stops();
        let mut retries = 0;
        loop {
            self.ready()?;
            let (reply, answer) = oneshot::channel();
            let (handoff, handed) = Handoff::new();
            let shared = Arc::clone(&call);
            let job: Box<dyn Job> = Box::new(Call {
                call: move |orion: &Orion| {
                    let mut call = shared
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    (*call)(orion)
                },
                reply,
                bridge,
                handoff,
            });
            self.queue(job)?;
            let mut timing = CallTiming {
                queued: Duration::ZERO,
                behind: None,
                answered: None,
                busy_retries: retries,
            };
            let answered = self.answer(handed, answer, &mut timing).await;
            self.record_call(timing);
            match answered? {
                Err(SessionError::Failed(failure)) if failure.kind() == FailureKind::Busy => {
                    retries = retries.saturating_add(1);
                    let wait = waiting.get_or_insert_with(|| Waiting::begin(&self.busy));
                    let delay = backoff.next_delay();
                    if wait.waited() + delay >= busy::SHOWN_AFTER {
                        wait.show();
                    }
                    tokio::select! {
                        () = tokio::time::sleep(delay) => {}
                        _ = stops.changed() => return Err(SessionError::Failed(failure)),
                    }
                }
                answered => return answered,
            }
        }
    }

    /// A hold on this node's board: while it exists, the session keeps the board's lease alive
    /// (see [`crate::lease`]). Dropping it ends the hold. Holding is free and sends nothing.
    #[must_use]
    pub fn hold(&self) -> Hold {
        Hold::take(&self.lease)
    }

    /// The board's lease period as this session knows it: the one its describe reply gave, or the
    /// default until one has (see [`crate::lease`]). Holders say it when they report a lapse.
    #[must_use]
    pub fn lease_period(&self) -> Duration {
        self.lease.period()
    }

    /// The renewals this session has made for its holds, as a watch: every attempt counts, the renewed
    /// and the refused alike, and the last one is kept (see [`Renewals`]). For observers only: product
    /// code reads nothing from it.
    #[must_use]
    pub fn renewals(&self) -> watch::Receiver<Renewals> {
        self.lease.renewals_watch()
    }

    /// The number of lapses this session has recorded: each time it was silent for longer than
    /// the lease period while holds existed. A holder that waits on the board also waits on this
    /// to learn that its hold may have been dropped (see [`Hold::lapsed`]).
    #[must_use]
    pub fn lapses(&self) -> watch::Receiver<u64> {
        self.lease.lapses_watch()
    }

    /// Starts a long operation on the node's live session and waits for how it ends.
    ///
    /// `start` runs on the session thread, like a call's closure, and returns the transfer. The
    /// session then advances it one step at a time, between its other calls (see
    /// [`crate::long`] for the fairness rule). The call answers [`Outcome::Done`] when the
    /// transfer finishes, [`Outcome::Cancelled`] when `cancel` was made, or an error.
    ///
    /// Dropping the returned future cancels the operation at its next step boundary. The wait
    /// for the answer is the handle's call wait: a long operation takes a handle made with
    /// [`Handle::waiting`] that allows for its length.
    ///
    /// # Errors
    ///
    /// As [`Handle::with_client`]: [`SessionError::Gone`] when the node is not connected, the
    /// session breaks during the operation (resume on a later session), or the operation waits
    /// past the handle's call wait. [`SessionError::Failed`] when the transfer fails for good on
    /// a live session.
    pub async fn long<T, F>(&self, cancel: &Cancel, start: F) -> Result<Outcome<T>, SessionError>
    where
        T: Send + 'static,
        F: FnOnce(&Orion) -> Result<Box<dyn SteppedTransfer<T>>, orion::Error> + Send + 'static,
    {
        self.ready()?;
        let (reply, answer) = oneshot::channel();
        let (handoff, handed) = Handoff::new();
        let job: Box<dyn Job> = Box::new(Long {
            start,
            reply,
            cancel: cancel.clone(),
            handoff,
        });
        self.queue(job)?;
        let mut timing = CallTiming {
            queued: Duration::ZERO,
            behind: None,
            answered: None,
            busy_retries: 0,
        };
        let answered = self.answer(handed, answer, &mut timing).await;
        self.record_call(timing);
        answered?
    }

    /// Runs `watcher` on the session's thread after every pump of this session, for as long as it
    /// returns `true` and the session lasts. A session that ends drops its watchers: a caller that
    /// wants the next session's samples watches again on it ([`Handle::session`] says which session
    /// is live). This is how a sample is taken the moment it comes rather than by a read on a timer.
    ///
    /// # Errors
    ///
    /// [`SessionError::Gone`] when the node is not connected now or the monitor has stopped.
    pub fn on_each_pump(&self, watcher: Watcher) -> Result<(), SessionError> {
        self.ready()?;
        self.watches
            .send(watcher)
            .map_err(|_| SessionError::Gone("the monitor for this node has stopped".into()))
    }

    /// The last [`RECENT_CALLS`] calls' timings, the oldest first: what to read when a call was
    /// slow, to tell a queue behind the session's own work from a slow board.
    #[must_use]
    pub fn recent_calls(&self) -> Vec<CallTiming> {
        self.recent
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
            .cloned()
            .collect()
    }

    fn record_call(&self, timing: CallTiming) {
        let mut recent = self
            .recent
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if recent.len() == RECENT_CALLS {
            recent.pop_front();
        }
        recent.push_back(timing);
    }

    /// Whether a call may be queued now: the node must be connected under its pinned key.
    fn ready(&self) -> Result<(), SessionError> {
        match self.presence() {
            Presence::Found(_) => Ok(()),
            Presence::Lost(reason) => Err(SessionError::Gone(reason)),
            Presence::Searching => Err(SessionError::Gone("not connected yet".into())),
            Presence::Replaced { .. } => Err(SessionError::Gone(REPLACED_WORDS.into())),
        }
    }

    fn queue(&self, job: Box<dyn Job>) -> Result<(), SessionError> {
        self.calls
            .send(job)
            .map_err(|_| SessionError::Gone("the monitor for this node has stopped".into()))
    }

    /// Waits for a job's answer. The call wait counts from when the monitor sends the job
    /// (`handed`), not from when it was queued: a call queued behind the session's own work (a starved
    /// renewal, another call) still has the whole of lemnosd's bound, so the board's own words reach
    /// the caller. The queue's time is said apart, when the call wait runs out.
    async fn answer<T>(
        &self,
        handed: oneshot::Receiver<Handed>,
        answer: oneshot::Receiver<T>,
        timing: &mut CallTiming,
    ) -> Result<T, SessionError> {
        const ENDED: &str = "the session ended before it answered";
        let mut answer = answer;
        // Queued: no wait runs yet. Every piece of work ahead is bounded (a call by its own wait, a
        // renewal by RENEW_WAIT, a step by its answer bound), and a session that ends answers every
        // queued call, so this ends. A job answered without being sent (refused) answers here.
        let handed = tokio::select! {
            biased;
            answered = &mut answer => {
                return answered.map_err(|_| SessionError::Gone(ENDED.into()));
            }
            handed = handed => handed.ok(),
        };
        if let Some(handed) = &handed {
            timing.queued = handed.queued;
            timing.behind = handed.behind;
        }
        let sent = Instant::now();
        match tokio::time::timeout(self.call_wait, answer).await {
            Ok(Ok(answered)) => {
                timing.answered = Some(sent.elapsed());
                Ok(answered)
            }
            Ok(Err(_)) => Err(SessionError::Gone(ENDED.into())),
            Err(_) => {
                let queued = handed
                    .filter(|handed| handed.queued >= QUEUED_SAID_FROM)
                    .map(|handed| {
                        format!(
                            "; before it was sent it was queued {} behind {}",
                            crate::words::duration(handed.queued),
                            handed.behind.unwrap_or("the session's own work")
                        )
                    })
                    .unwrap_or_default();
                Err(SessionError::Gone(format!(
                    "lemnosd is not answering: the node did not answer in time (the call waited {} \
                     after it was sent; lemnosd answers any call within {} with its own words{queued})",
                    crate::words::duration(self.call_wait),
                    crate::words::duration(LEMNOS_CALL_BOUND)
                )))
            }
        }
    }
}

impl Monitor {
    /// Starts watching the node at `address`, with no key known yet: the first node that answers
    /// is taken as the expected one (trust on first use). The first try happens on the new
    /// thread. Calls on the handle wait `call_wait` for their answer.
    pub fn start(address: Address, pause: Arc<dyn Pause>, call_wait: Duration) -> Self {
        Self::start_full(
            address,
            None,
            pause,
            call_wait,
            Lease::DEFAULT,
            Clock::real(),
        )
    }

    /// As [`Monitor::start`], for a node whose key the caller already knows: the first connect is
    /// pinned to `key`, so a different node at the address is refused from the start.
    pub fn start_pinned(
        address: Address,
        key: [u8; 32],
        pause: Arc<dyn Pause>,
        call_wait: Duration,
    ) -> Self {
        Self::start_full(
            address,
            Some(key),
            pause,
            call_wait,
            Lease::DEFAULT,
            Clock::real(),
        )
    }

    /// The whole start: an optional pinned key, the lease the session keeps for its holds, and the
    /// clock that lease is measured on.
    pub fn start_full(
        address: Address,
        pin: Option<[u8; 32]>,
        pause: Arc<dyn Pause>,
        call_wait: Duration,
        lease: Lease,
        clock: Clock,
    ) -> Self {
        Self::start_identified(
            address,
            pin,
            pause,
            call_wait,
            lease,
            clock,
            Identity::generate().secret(),
        )
    }

    /// As [`Monitor::start_full`], with the client key the sessions sign with given by the caller.
    /// A real program passes its one identity, so every session it runs presents the same key.
    pub fn start_identified(
        address: Address,
        pin: Option<[u8; 32]>,
        pause: Arc<dyn Pause>,
        call_wait: Duration,
        lease: Lease,
        clock: Clock,
        secret: [u8; 32],
    ) -> Self {
        Self::start_bounded(
            address,
            pin,
            pause,
            call_wait,
            lease,
            clock,
            secret,
            CONNECT_TIMEOUT,
        )
    }

    /// As [`Monitor::start_identified`], with the session's bound on one answer chosen by the
    /// caller. It is the bound a call that is not a push's step waits for its answer (see
    /// `turns`), and it bounds connecting too. Production uses [`CONNECT_TIMEOUT`]; a test passes a
    /// short one.
    #[allow(clippy::too_many_arguments)]
    pub fn start_bounded(
        address: Address,
        pin: Option<[u8; 32]>,
        pause: Arc<dyn Pause>,
        call_wait: Duration,
        lease: Lease,
        clock: Clock,
        secret: [u8; 32],
        bound: Duration,
    ) -> Self {
        Self::start_filtered(
            address, pin, pause, call_wait, lease, clock, secret, bound, None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn start_filtered(
        address: Address,
        pin: Option<[u8; 32]>,
        pause: Arc<dyn Pause>,
        call_wait: Duration,
        lease: Lease,
        clock: Clock,
        secret: [u8; 32],
        bound: Duration,
        hello_filter: Option<fn(&Node) -> bool>,
    ) -> Self {
        let pin = match &address {
            Address::Network { key, .. } | Address::Through { key, .. } => pin.or(*key),
            _ => pin,
        };
        let (sender, presence) = watch::channel(Presence::Searching);
        let (time_sender, time) = watch::channel(TimeOffer::NotOffered);
        let (calls, received) = mpsc::channel::<Box<dyn Job>>();
        let (watches, watched) = mpsc::channel::<Watcher>();
        let (orders, taken) = mpsc::channel::<Order>();
        let stop = Arc::new(AtomicBool::new(false));
        let shared = Arc::new(LeaseShared::new(lease.period));
        let serial = Arc::new(AtomicU64::new(0));
        let thread_serial = Arc::clone(&serial);
        let (thread_address, thread_stop) = (address.clone(), stop.clone());
        let thread_shared = Arc::clone(&shared);
        let thread = thread::Builder::new()
            .name(format!("node-{address}"))
            .spawn(move || {
                let mut keeper = Keeper {
                    bound,
                    address: thread_address,
                    sender,
                    calls: received,
                    watches: watched,
                    watchers: Vec::new(),
                    orders: taken,
                    stop: thread_stop,
                    pause,
                    secret,
                    pin,
                    hello_filter,
                    replacement: None,
                    parked: VecDeque::new(),
                    lease,
                    shared: thread_shared,
                    last_bridge: clock.now(),
                    clock,
                    last_try: None,
                    renew_backoff: Backoff::default(),
                    renew_wait: None,
                    work: VecDeque::new(),
                    lapse_marked: false,
                    node: None,
                    device: None,
                    last_listed: None,
                    period_read: false,
                    serial: thread_serial,
                    time: time_sender,
                };
                keeper.run();
            })
            .ok();
        Self {
            handle: Handle {
                address,
                presence,
                calls,
                watches,
                call_wait,
                lease: shared,
                serial,
                busy: Arc::new(Waits::new()),
                time,
                recent: Arc::new(std::sync::Mutex::new(VecDeque::with_capacity(RECENT_CALLS))),
            },
            orders,
            stop,
            thread,
        }
    }

    /// What the rest of Atlas holds of this monitor.
    pub fn handle(&self) -> Handle {
        self.handle.clone()
    }

    /// A person's act: this address now means `key`. The session is pinned to it from now on,
    /// the old session's pin ends, and a session with the old node (if one is up) is dropped.
    /// Nothing calls this on its own. Returns `false` if the monitor has stopped.
    ///
    /// The new session is a new identity: nothing that was running on the old node resumes on
    /// this one. A caller that resumes work compares [`Handle::node_key`] with the key it started
    /// on.
    pub fn accept(&self, key: [u8; 32]) -> bool {
        self.orders.send(Order::Accept(key)).is_ok()
    }
}

impl Drop for Monitor {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// What a call gets while the address answers with another key.
const REPLACED_WORDS: &str = "the node at this address was replaced: it answers with another node key, and nothing is sent to it";

/// The state the monitor thread keeps across connections.
struct Keeper {
    /// The bound on one answer of a call, and on connecting (see [`Monitor::start_bounded`]).
    bound: Duration,
    address: Address,
    sender: watch::Sender<Presence>,
    calls: mpsc::Receiver<Box<dyn Job>>,
    /// Watchers handed over by [`Handle::on_each_pump`], taken into `watchers` at the next turn.
    watches: mpsc::Receiver<Watcher>,
    /// The live session's watchers, run after every pump; dropped when the session ends.
    watchers: Vec<Watcher>,
    orders: mpsc::Receiver<Order>,
    stop: Arc<AtomicBool>,
    pause: Arc<dyn Pause>,
    /// This monitor's client key, as its secret bytes: a connect makes its identity from them.
    secret: [u8; 32],
    hello_filter: Option<fn(&Node) -> bool>,
    /// The node key this session is pinned to. `None` until the first admitted node answers.
    pin: Option<[u8; 32]>,
    /// Set while another key answers at the address: what it showed, if known.
    replacement: Option<Option<[u8; 32]>>,
    /// Long operations waiting for a slot, in the order they came. Never stepped while parked.
    parked: VecDeque<Box<dyn Job>>,
    /// The lease the session keeps for its holds (see [`crate::lease`]).
    lease: Lease,
    /// The holds of this session, and its lapse count.
    shared: Arc<LeaseShared>,
    /// When the board last had a request from this session: a bridge call, or a renewal.
    last_bridge: Duration,
    /// When the session last tried to renew, successfully or not. Throttles a failing renewal.
    last_try: Option<Duration>,
    /// The backoff for a renewal that did not succeed (see [`Backoff`]): each retry waits its next delay,
    /// not a full renew period.
    renew_backoff: Backoff,
    /// The wait before the next renewal try, set by a renewal that did not succeed; `None` when the last
    /// renewal did (a full renew period applies).
    renew_wait: Option<Duration>,
    /// The monitor's latest pieces of work, newest last (at most [`WORK_KEPT`]): what a call that waited
    /// in the queue waited behind.
    work: VecDeque<Work>,
    /// The clock the lease is measured on (see [`Clock`]).
    clock: Clock,
    /// Whether the current silence has been recorded as a lapse already.
    lapse_marked: bool,
    /// What became of this session's offer of the operator's time (see [`crate::time`]).
    time: watch::Sender<TimeOffer>,
    /// The node this session is connected to, while it is Found.
    node: Option<Node>,
    /// The number of the session, counted by each connect that finds the node (see [`Handle::session`]).
    serial: Arc<AtomicU64>,
    /// The device whose bridge renews the lease, once listed (see `bridge_device`).
    device: Option<String>,
    /// Whether a describe reply has given the board's lease period (see `keep_alive`). Until one has,
    /// the first renewal of a hold is due at once, so the period is read before a silence can lapse.
    period_read: bool,
    /// When the node's devices were last listed, when none was found.
    last_listed: Option<Duration>,
}

impl Keeper {
    fn run(&mut self) {
        let mut backoff = Backoff::default();
        while !self.stopped() {
            self.take_orders();
            // A socket path that cannot be bound or connected to does not get better by trying again:
            // say so once and stop, rather than back off forever as for a lost board.
            if let Err(error) = check_address(&self.address) {
                let reason = error.to_string();
                self.sender.send_replace(Presence::Lost(reason.clone()));
                self.refuse_waiting(&reason);
                break;
            }
            match self.connect() {
                Ok(orion) => match orion.node() {
                    Ok(node) if self.hello_filter.is_some_and(|accept| !accept(&node)) => {
                        // A temporary peer can share the installed system's address.
                        // Wait with normal backoff, without starting a session or
                        // sending time, leases or queued work to the temporary peer.
                        self.lost("waiting for the installed system".into());
                    }
                    Ok(node) if self.accepts(&node) => {
                        // Trust on first use only when nothing is pinned yet. From here the
                        // node that answers is the expected one.
                        self.pin = Some(node.public_key);
                        self.replacement = None;
                        backoff.reset();
                        self.node = Some(node.clone());
                        self.last_try = None;
                        self.renew_backoff.reset();
                        self.renew_wait = None;
                        self.device = None;
                        self.period_read = false;
                        self.last_listed = None;
                        self.lapse_on_connect(&orion);
                        // Unique across every monitor in the process: a monitor turned off and on
                        // starts again from nothing, and its numbers must not match an old one's.
                        let session = SESSIONS.fetch_add(1, Ordering::SeqCst) + 1;
                        self.serial.store(session, Ordering::SeqCst);
                        self.sender.send_replace(Presence::Found(node));
                        // The board takes its time from what it is connected to: offered once a
                        // session, after the node is announced, so a slow answer delays nobody.
                        self.time.send_replace(time::offer(&orion));
                        let ended = self.serve(&orion);
                        self.node = None;
                        self.time.send_replace(TimeOffer::NotOffered);
                        if self.stopped() {
                            break;
                        }
                        match ended {
                            Some(reason) => self.lost(reason),
                            // A person accepted another key: start again at once.
                            None => {
                                // Calls queued for the old node are not run on the new one.
                                self.refuse_waiting("the node's key was changed by a person");
                                backoff.reset();
                                continue;
                            }
                        }
                    }
                    // Orion refuses a different key in the handshake, so this is not expected. It
                    // is still refused here, before any call is made on the session.
                    Ok(node) => self.replaced(Some(node.public_key)),
                    Err(error) => self.lost(error.to_string()),
                },
                Err(error) => match self.other_key(&error) {
                    Some(found) => self.replaced(Some(found)),
                    None => self.lost(error.to_string()),
                },
            }
            let down = if self.replacement.is_some() {
                REPLACED_WORDS
            } else {
                "the node is not connected"
            };
            self.refuse_waiting(down);
            // A session that stays down past the board's lease has lapsed, whether or not the
            // board ever answers again: a holder that waits must hear it now, not at a reconnect
            // that may never come (seen on a board, 2026-11-23: a 300 s hold over a link that went after
            // 40 s ended "0 lapses"). Only for a board whose bridge this session has seen.
            if self.device.is_some() {
                self.check_lapse();
            }
            self.pause.pause(backoff.next_delay(), &self.stop);
        }
        self.refuse_waiting("the monitor for this node has stopped");
    }

    /// Connects to the address, pinned to the key the session holds when there is one.
    fn connect(&self) -> Result<Orion, orion::Error> {
        let mut address = self.address.clone();
        if let Address::Network { key, .. } | Address::Through { key, .. } = &mut address {
            *key = self.pin;
        }
        let options = Options {
            timeout: self.bound,
            identity: Some(Identity::from_secret(&self.secret)),
            // One try: the monitor keeps trying itself (its backoff, its stop, and "the node is
            // not connected" said meanwhile). Orion's default since d4010a45 tries until welcomed.
            patience: Patience::Once,
            ..Options::default()
        };
        Orion::connect_with(&address, PROGRAM, options)
    }

    /// Whether `node` is the node this session is pinned to. A node is accepted when nothing is
    /// pinned yet, or when its key is the pinned one.
    fn accepts(&self, node: &Node) -> bool {
        self.pin.is_none_or(|pin| pin == node.public_key)
    }

    /// The key another node proved it holds, when a pinned connect was refused because another key
    /// answered at the address. Both keys are in Orion's error: the one asked for and the one
    /// answered. Only the answered key is kept here; the pinned key is `expected`.
    fn other_key(&self, error: &orion::Error) -> Option<[u8; 32]> {
        match error {
            orion::Error::Client(ClientError::OtherKey { answered, .. }) if self.pin.is_some() => {
                Some(*answered)
            }
            _ => None,
        }
    }

    /// Takes the orders a person gave while no session was running.
    fn take_orders(&mut self) {
        while let Ok(order) = self.orders.try_recv() {
            self.apply(order);
        }
    }

    fn apply(&mut self, order: Order) {
        match order {
            Order::Accept(key) => {
                self.pin = Some(key);
                self.replacement = None;
                self.sender.send_replace(Presence::Searching);
            }
        }
    }

    /// Records that another key answers at the address.
    fn replaced(&mut self, found: Option<[u8; 32]>) {
        self.replacement = Some(found);
        self.show_replaced();
    }

    fn show_replaced(&self) {
        if let (Some(expected), Some(found)) = (self.pin, self.replacement) {
            self.sender
                .send_replace(Presence::Replaced { expected, found });
        }
    }

    /// The session is down for `reason`, unless another key is what answers the address.
    fn lost(&self, reason: String) {
        if self.replacement.is_some() {
            self.show_replaced();
        } else {
            self.sender.send_replace(Presence::Lost(reason));
        }
    }

    fn stopped(&self) -> bool {
        self.stop.load(Ordering::SeqCst)
    }

    /// Keeps the board's lease alive while holds exist (see [`crate::lease`]). Sends nothing with
    /// no hold, on a node that is not Found, or on a node without a bridge. A holder's own bridge
    /// request counts as the renewal (see [`Keeper::mark_bridge`]). `Err` when the session is lost
    /// during the renewal.
    fn keep_alive(&mut self, orion: &Orion) -> Result<(), String> {
        if self.shared.holds() == 0 {
            self.mark_bridge();
            return Ok(());
        }
        // No lease in force: nothing is sent, nothing is listed and no lapse is recorded.
        if !self.lease.in_force {
            return Ok(());
        }
        // Another board answers at this address: the holds are on the board that was pinned, so the
        // renewal is not sent to the other one (see `a_replaced_board_gets_no_renewal`).
        if self.replacement.is_some() {
            return Ok(());
        }
        let Some(node) = self.node.as_ref() else {
            return Ok(());
        };
        let node_name = node.name.clone();
        // No bridge, no lease: a node that lists no Lemnos device is an Orion node that is not ours.
        let Some(device) = self.bridge_device(orion)? else {
            return Ok(());
        };
        self.check_lapse();
        // The bench's lapse check renews once, to read the period, and never again (see `Lease::keep_renewing`).
        if !self.lease.keep_renewing && self.period_read {
            return Ok(());
        }
        let silent = self.since(self.last_bridge);
        let renew_after = self.lease.renew_after(self.shared.period());
        // After a renewal that did not succeed, the next try comes on the short backoff (a refusal) or at
        // once (one that ran out of its wait), not a full period.
        let retry_after = self.renew_wait.unwrap_or(renew_after);
        // Until a describe has given the board's period, the first renewal is due at once: a silence
        // cannot lapse before the period is known.
        let due = (!self.period_read || silent >= renew_after)
            && self
                .last_try
                .is_none_or(|tried| self.since(tried) >= retry_after);
        if !due {
            return Ok(());
        }
        let sent = self.clock.now();
        self.last_try = Some(sent);
        let Ok(name) = node_name.parse::<NodeName>() else {
            return Ok(());
        };
        let began = Instant::now();
        let renewal = lease::renew(orion, &name, &device, self.lease.renew_wait);
        self.record_work(RENEWAL_WORK, began);
        match renewal {
            // Renewed only when the bridge answered it successfully. A refusal or a silence is not renewed,
            // and is tried again on the backoff. Each attempt is recorded for observers (`Handle::renewals`).
            Ok(lease::Renewal {
                renewed: true,
                period,
                ..
            }) => {
                self.renew_backoff.reset();
                self.renew_wait = None;
                if let Some(period) = period {
                    self.shared.set_period(period);
                }
                self.period_read = true;
                self.mark_bridge_at(sent);
                self.shared.record_renewal(sent, true, period);
                Ok(())
            }
            // Out of its wait: the board is slow, not refusing. The next try goes at once, so the
            // tries that `lease::renew_cadence` makes room for all fit before the lease runs out.
            Ok(lease::Renewal {
                renewed: false,
                timed_out: true,
                ..
            }) => {
                self.renew_wait = Some(Duration::ZERO);
                self.shared.record_renewal(sent, false, None);
                Ok(())
            }
            Ok(lease::Renewal { renewed: false, .. }) => {
                self.renew_wait = Some(self.renew_backoff.next_delay());
                self.shared.record_renewal(sent, false, None);
                Ok(())
            }
            Err(error) if link_dead(&error) => Err(error.to_string()),
            Err(_) => {
                self.renew_wait = Some(self.renew_backoff.next_delay());
                self.shared.record_renewal(sent, false, None);
                Ok(())
            }
        }
    }

    /// The device whose bridge renews the lease, as the node lists it. The listing is kept for the
    /// session; a node that lists none is asked again once per renewal period (`Ok(None)`). Only a
    /// lost session is an error. The listing is a read of the node, not a request to the bridge.
    fn bridge_device(&mut self, orion: &Orion) -> Result<Option<String>, String> {
        if let Some(device) = &self.device {
            return Ok(Some(device.clone()));
        }
        if self
            .last_listed
            .is_some_and(|listed| self.since(listed) < self.lease.renew_after(self.shared.period()))
        {
            return Ok(None);
        }
        self.last_listed = Some(self.clock.now());
        match lease::device_for_renewal(orion) {
            Ok(device) => {
                self.device.clone_from(&device);
                Ok(device)
            }
            Err(error) if link_dead(&error) => Err(error.to_string()),
            Err(_) => Ok(None),
        }
    }

    /// Records a lapse when the session has been silent for longer than the lease period while
    /// holds exist, on a board whose lease is in force. Once per silence (see `lapse_marked`).
    fn check_lapse(&mut self) {
        if !self.lease.in_force || self.shared.holds() == 0 {
            return;
        }
        if self.since(self.last_bridge) >= self.shared.period() && !self.lapse_marked {
            // Silent for longer than the board's lease: the board may have dropped the holds.
            self.lapse_marked = true;
            self.shared.lapse();
        }
    }

    /// On connect, with holds that were taken before it: a session that was silent (down, or its
    /// machine asleep) past the lease period has a lapse, recorded before the node is announced as
    /// Found, so a holder that waits for the node sees it when it resumes. Only on a board with a
    /// bridge, as `keep_alive` decides it.
    fn lapse_on_connect(&mut self, orion: &Orion) {
        if self.lease.in_force
            && self.shared.holds() > 0
            && self.bridge_device(orion).ok().flatten().is_some()
        {
            self.check_lapse();
        }
    }

    /// A request reached the board's bridge from this session: the lease is renewed, and a lapse
    /// that was recorded for the silence before is over.
    /// Records a piece of the monitor's own work that began at `began` and ends now.
    fn record_work(&mut self, what: &'static str, began: Instant) {
        if self.work.len() >= WORK_KEPT {
            self.work.pop_front();
        }
        self.work.push_back(Work {
            what,
            began,
            took: began.elapsed(),
        });
    }

    /// What a job queued at `queued_at` waited behind: the work since then that took the longest.
    fn behind(&self, queued_at: Instant) -> Option<&'static str> {
        self.work
            .iter()
            .filter(|work| work.began + work.took > queued_at)
            .max_by_key(|work| {
                (work.began + work.took).saturating_duration_since(queued_at.max(work.began))
            })
            .map(|work| work.what)
    }

    /// The time since `at`, on this session's clock.
    fn since(&self, at: Duration) -> Duration {
        self.clock.now().saturating_sub(at)
    }

    fn mark_bridge(&mut self) {
        self.mark_bridge_at(self.clock.now());
    }

    /// A request that reached the board at `at` (the clock when it was sent) renews the lease as of then.
    fn mark_bridge_at(&mut self, at: Duration) {
        self.last_bridge = at;
        self.lapse_marked = false;
    }

    /// Keeps the session up until it breaks, the monitor is stopped, or a person accepts another
    /// key. Runs calls and long operations on the way. Returns why it broke, or `None` when it was
    /// re-pinned. Every operation still running ends with the same reason: none is stepped on a
    /// session after its own has ended.
    fn serve(&mut self, orion: &Orion) -> Option<String> {
        let mut ops: Vec<Box<dyn Op>> = Vec::new();
        // A connection starts with the session's own reply bound (see `connect`).
        let mut reply = Reply::Timeout;
        let ended = self.turns(orion, &mut reply, &mut ops);
        let reason = ended
            .clone()
            .unwrap_or_else(|| CHANGED_BY_A_PERSON.to_owned());
        for op in ops {
            op.end(&reason);
        }
        ended
    }

    /// The session's turns, as described in [`crate::long`]: queued calls, then one step of each
    /// operation. Returns as [`Keeper::serve`] does.
    fn turns(
        &mut self,
        orion: &Orion,
        reply: &mut Reply,
        ops: &mut Vec<Box<dyn Op>>,
    ) -> Option<String> {
        while !self.stopped() {
            if let Ok(order) = self.orders.try_recv() {
                self.apply(order);
                return None;
            }
            // The lease comes first in a turn: a renewal is one short call, so it is never
            // queued behind a turn's calls or steps. It waits as a call does.
            set_reply(orion, reply, CALL_REPLY);
            if let Err(reason) = self.keep_alive(orion) {
                return Some(reason);
            }
            // The board asks for the time on this session; the count is kept for whoever shows it.
            let asked = time::asked(&self.time.borrow(), orion);
            if let Some(now) = asked {
                self.time.send_replace(now);
            }
            // The calls of this turn: parked operations first (they waited for a slot), then
            // every call queued now. A call that arrives during the turn waits for the next one.
            let mut batch: VecDeque<Box<dyn Job>> = std::mem::take(&mut self.parked);
            while let Ok(job) = self.calls.try_recv() {
                batch.push_back(job);
            }
            while let Some(job) = batch.pop_front() {
                if job.is_long() && ops.len() >= MAX_LONG_OPERATIONS {
                    self.parked.push_back(job);
                    continue;
                }
                // A bridge request renews the lease only once the node has answered it. It counts from
                // when it was sent: a call that waits on the node must not move the stamp to its end.
                let bridge = job.bridge();
                let sent = self.clock.now();
                // A call waits for its answer while the node is heard from (CALL_REPLY), whatever
                // a step set before: a slow answer never ends the session, a dead link does.
                set_reply(orion, reply, CALL_REPLY);
                let mut job = job;
                let behind = self.behind(job.queued_at());
                job.hand_over(behind);
                let began = Instant::now();
                let ran = job.run(orion, ops);
                self.record_work(CALL_WORK, began);
                match ran {
                    Ok(answered) => {
                        if bridge && answered {
                            self.mark_bridge_at(sent);
                        }
                    }
                    Err(reason) => {
                        // The session broke under this call: the rest of the turn is refused.
                        for rest in batch {
                            rest.refuse(&reason);
                        }
                        return Some(reason);
                    }
                }
            }
            let mut index = 0;
            while index < ops.len() {
                // A step waits on the node under its own bound (see `step_reply`), and is told which.
                let wanted = step_reply(ops[index].as_ref());
                set_reply(orion, reply, wanted);
                let bound = answer_bound(wanted, self.bound);
                let began = Instant::now();
                let turned = ops[index].turn(bound);
                self.record_work(STEP_WORK, began);
                match turned {
                    Turn::Stepped => index += 1,
                    Turn::Finished => {
                        ops.remove(index);
                    }
                    Turn::Lost(reason) => {
                        ops.remove(index);
                        return Some(reason);
                    }
                }
            }
            // With nothing to step, the thread waits on the session for frames. Otherwise it only
            // takes the frames that are already here, at most MAX_FRAMES_PER_TURN, so a session
            // that broke is noticed between steps and a flood of frames cannot starve the steps.
            if ops.is_empty() && self.parked.is_empty() {
                if let Err(error) = orion.pump(IDLE_POLL) {
                    return Some(error.to_string());
                }
            } else {
                for _ in 0..MAX_FRAMES_PER_TURN {
                    match orion.pump(Duration::ZERO) {
                        Ok(true) => {}
                        Ok(false) => break,
                        Err(error) => return Some(error.to_string()),
                    }
                }
            }
            if let Err(reason) = self.run_watchers(orion) {
                return Some(reason);
            }
        }
        Some(String::new())
    }

    /// Takes the watchers handed over since the last turn, and runs each once on what the pump took
    /// in. A watcher that returns `false` is dropped. The frames already here are taken first (at
    /// most MAX_FRAMES_PER_TURN): a topic's fields come as one frame each, and a watcher run between
    /// them would see a sample half in (seen on a board: 920 wakes for 516 orientation samples).
    /// `Err` when the session broke, with the reason.
    fn run_watchers(&mut self, orion: &Orion) -> Result<(), String> {
        while let Ok(watcher) = self.watches.try_recv() {
            self.watchers.push(watcher);
        }
        if self.watchers.is_empty() {
            return Ok(());
        }
        for _ in 0..MAX_FRAMES_PER_TURN {
            match orion.pump(Duration::ZERO) {
                Ok(true) => {}
                Ok(false) => break,
                Err(error) => return Err(error.to_string()),
            }
        }
        self.watchers.retain_mut(|watcher| watcher(orion));
        Ok(())
    }

    /// Answers every call that is waiting with `reason`, so none is run later by surprise. The
    /// session's watchers go with it: they watched that session.
    fn refuse_waiting(&mut self, reason: &str) {
        self.watchers.clear();
        while self.watches.try_recv().is_ok() {}
        for job in std::mem::take(&mut self.parked) {
            job.refuse(reason);
        }
        while let Ok(job) = self.calls.try_recv() {
            job.refuse(reason);
        }
    }
}

#[cfg(test)]
mod reply_tests {
    use super::*;

    /// An operation that needs `ceiling` for its answers, and finishes on its first turn.
    struct Fake(Option<Duration>);

    impl Op for Fake {
        fn turn(&mut self, _bound: AnswerBound) -> Turn {
            Turn::Finished
        }
        fn end(self: Box<Self>, _reason: &str) {}
        fn reply_ceiling(&self) -> Option<Duration> {
            self.0
        }
    }

    const CEILING: Duration = Duration::from_secs(900);

    #[test]
    fn an_operation_without_a_ceiling_steps_under_the_sessions_bound() {
        assert_eq!(step_reply(&Fake(None)), Reply::Timeout);
    }

    #[test]
    fn two_running_operations_each_step_under_their_own_ceiling() {
        // Each step sets the reply for itself, so one operation ending cannot reset another's.
        let alive = Reply::Alive {
            ceiling: Some(CEILING),
        };
        assert_eq!(step_reply(&Fake(Some(CEILING))), alive);
        assert_eq!(step_reply(&Fake(Some(CEILING))), alive);
    }

    #[test]
    fn a_step_takes_its_own_ceiling_and_a_step_without_one_the_short_bound() {
        let short = Duration::from_secs(30);
        assert_eq!(
            step_reply(&Fake(Some(short))),
            Reply::Alive {
                ceiling: Some(short)
            }
        );
        // A call, a step without a ceiling, and the next step with one: each takes its own.
        assert_eq!(step_reply(&Fake(None)), Reply::Timeout);
        assert_eq!(
            step_reply(&Fake(Some(CEILING))),
            Reply::Alive {
                ceiling: Some(CEILING)
            }
        );
    }
}
