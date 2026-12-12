//! The simulated node: an Orion comm core running in this process, with node logic that
//! answers the board's actions, topics and files the way a board does.
//!
//! Three parts, each one Orion's own code:
//! - the comm core is `orion-stubs`' [`Board`]: the real server, broker, hello and keys on a
//!   real socket and a real network port, with stand-ins for the record store, the action
//!   router, the file receiver and the workload tracker. A detached run survives its caller's
//!   session and can be attached to again; a cancel reaches the run only from the session and
//!   call that started it (the stub's router does both, as Orion's own does);
//! - the node logic is an `orion` client on that socket. It publishes the hello facts, lists its
//!   devices with their `lemnos.<device>.{set,call,power}` actions (what a board with Lemnos at
//!   a6251ecf offers, and nothing else: it registers no action of its own on the node), declares the
//!   topics, and answers each run;
//! - a loopback link proxy sits in front of the network port, so a connection can be cut
//!   mid-transfer or held still. That is the only piece here that is not Orion's.
//!
//! A slot install over Orion is `accept <size>`, a file push of the bundle into the device's inbox,
//! [`names::inbox`] (the stub's file receiver holds it on the [`Shelf`]), then
//! `install_file <name> <pin> <keep_old>`, a long job. The job's progress is bundle bytes over
//! verify and unpack. The file is removed when the job ends, however it ends.
//!
//! Other runs are applied to the [`Model`] when they finish, never before, so a run that is
//! refused, fails or is cancelled before it finishes changes nothing.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, mpsc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use orion::actions::{ActionCall, Finished, Outcome, Registration, Request, Target};
use orion::node::OperatorState;
use orion::topics::{FieldId, OnSubscribe, Publisher, SampleTime, TopicDecl};
use orion::types::KeyId;
use orion::{Address, Orion, fields};
use orion_stubs::{Board, Options, Security};

use crate::bundle;
use crate::lease;
use crate::model::Model;
use crate::names;
use crate::readings;
use crate::script::{Behaviour, LinkFault, Script};
use crate::slots::trial;
use crate::slots::{NewSlot, State, Status, code, valid_id};

/// The name the simulated board gives itself.
pub const NODE_NAME: &str = "board";
/// The contract ids of the devices a running sim node runs (Lemnos's names for them): its
/// identity, its reboot and its slots.
const OFFERS: &[&str] = &["system.identity/1", "system.reboot/1", "system.slots/1"];
/// How often the node logic moves runs on and publishes readings.
const TICK: Duration = Duration::from_millis(20);

/// When the tick after one due at `last` counts from, the node having woken for it at `now`: a fixed cadence of
/// [`TICK`], so a 50 Hz feed is 50 a second. Counting from each wake made every period 20 ms plus the wake's lateness,
/// and under load the IMU's 50 Hz sweep read 48 (gate 2026-12-12). A wake more than a tick late starts afresh from
/// `now` instead of bursting the ticks it missed.
fn next_tick(last: Instant, now: Instant) -> Instant {
    let next = last + TICK;
    if now.saturating_duration_since(next) >= TICK {
        now
    } else {
        next
    }
}

/// The comm core's heartbeat: Orion's default, a session is asked to ping every two seconds.
const HEARTBEAT_MS: u32 = 2_000;
/// How long a session may go unheard before the comm core drops it. Orion's default is three
/// heartbeats (6 s), which a loaded test machine (load 80 and up) can exceed for a healthy session:
/// a starved process is not a lost one. Fifteen heartbeats keeps a test's session up through that.
/// A test that wants a session gone drops it itself (a dropped connection, or the node stopped).
const IDLE_MS: u32 = 30_000;
/// The one overall deadline for anything the sim waits on: a call's outcome, a run's end, a
/// condition a test polls for. Nothing here is a fixed delay standing in for "it should have
/// happened by now"; this only ever matters when something is truly stuck, so it is generous.
pub const DEADLINE: Duration = Duration::from_secs(60);
/// How many bundle bytes an install verifies and unpacks per tick.
pub const INSTALL_STEP: u64 = 64 * 1024;

/// The node's own target. The node registers no action on it (a board publishes none), so a run
/// against it is answered "not found"; the device actions run against their device's resource.
#[must_use]
pub fn target() -> Target {
    Target::Node(
        NODE_NAME
            .parse()
            .expect("the simulated node's name is a valid name"),
    )
}

/// Runs `name` with `args` (UTF-8 words) on the node `orion` is connected to, and waits for how
/// it ended.
///
/// # Errors
///
/// If the connection breaks. A refused or failed run is an `Ok` with its outcome.
pub fn call(orion: &Orion, name: &str, args: &[u8]) -> Result<Finished, orion::Error> {
    // A Lemnos method is named here by its simulated action; it goes to the node as the bridge takes it:
    // the device's `call` on its resource, with `TAG:METHOD` and the words (see `crate::bridge`).
    let (name, target, args) = match crate::bridge::request(name, args) {
        Some((name, target, args)) => (name, target, args),
        None => (name.to_owned(), target(), args.to_vec()),
    };
    let mut run = orion.run(&ActionCall {
        name: &name,
        target,
        args: &args,
        deadline_ms: 0,
        detached: false,
    })?;
    Ok(run.finish(DEADLINE)?)
}

/// The state a node is in. Since Orion R2 the comm core writes the hello `state` fact itself, from
/// its own state (`orion_hello`, `hello/src/lib.rs`), and a program's `state` fact is dropped. The
/// simulated comm core (`orion-stubs`) starts as a plain comm core, so it always says `running`.
/// `Recovery` and `Flasher` are not produced: putting a comm core in recovery needs `orion-comm-app`'s
/// recovery start (`recover`), which the simulated node does not run (see docs/prs/A17.md).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Booted and running its own software.
    Running,
    /// Waiting in a recovery mode. Not produced by the simulated node (see the type's note).
    Recovery,
    /// A freshly loaded flasher image. Not produced by the simulated node (see the type's note).
    Flasher,
}

impl Mode {
    /// The word the `state` fact carries.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Recovery => "recovery",
            Self::Flasher => "flasher",
        }
    }
}

/// The facts the node publishes about itself, as a board's own program publishes them (see
/// [`names`] for each fact's owner). An empty text is a fact the device does not give: it is not
/// published, so Atlas reads it as not reported.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hello {
    /// `hello.family`: the board's name, `[a-z0-9-]`.
    pub family: String,
    /// `hello.serial`: lowercase hex, 8 to 32 digits.
    pub serial: String,
    /// `hello.state`, Orion's own fact: the mode the node is in.
    pub mode: Mode,
    /// `hello.model`.
    pub model: String,
    /// `hello.version.slot`: the running slot. It is written when the node starts, the way a boot
    /// writes it, and no confirm changes it.
    pub slot: String,
    /// `hello.version.product`.
    pub product: String,
    /// `hello.version.os`: the running slot's version.
    pub os_version: String,
    /// `hello.version.lemnos`: the daemon's version.
    pub lemnos_version: String,
    /// `hello.offers`: the contract ids of the devices running now. Published sorted, distinct
    /// and space-separated; changing this list is a live change, not a restart.
    pub offers: Vec<String>,
}

impl Default for Hello {
    /// A running simulated node: a simulated board with its slot, product and Lemnos, offering the
    /// contracts its devices run.
    fn default() -> Self {
        Self {
            family: "simulated".into(),
            serial: "0123456789abcdef".into(),
            mode: Mode::Running,
            model: "simulated-board".into(),
            slot: "slot-1".into(),
            // The product of the slots this sim makes (`bundle::manifest`, `image::build` in tests): an install of
            // its own images is the same product, so it keeps the board's data without asking.
            product: "sim".into(),
            os_version: "1.0.0".into(),
            lemnos_version: "1.0.0".into(),
            offers: OFFERS.iter().map(|offer| (*offer).to_string()).collect(),
        }
    }
}

impl Hello {
    /// Each hello topic that is published, and the text it carries. An empty text is left out.
    fn facts(&self) -> Vec<(&'static str, String)> {
        let mut offers = self.offers.clone();
        offers.sort();
        offers.dedup();
        let facts = [
            (names::HELLO_FAMILY, self.family.clone()),
            (names::HELLO_SERIAL, self.serial.clone()),
            (names::HELLO_MODEL, self.model.clone()),
            (names::HELLO_VERSION_SLOT, self.slot.clone()),
            (names::HELLO_VERSION_PRODUCT, self.product.clone()),
            (names::HELLO_VERSION_OS, self.os_version.clone()),
            (names::HELLO_VERSION_LEMNOS, self.lemnos_version.clone()),
            (names::HELLO_OFFERS, offers.join(" ")),
        ];
        facts
            .into_iter()
            .filter(|(_, value)| !value.is_empty())
            .collect()
    }
}

/// What kind of Orion node this is. A node with Lemnos publishes its hardware facts and offers, and
/// serves the slot and reboot surface. A plain Orion node has none of that: it is normal (a PC, a
/// board of someone else's, a controller without our package) and still serves Orion's own things:
/// files and its logs. It offers no action. Its identity is its key fingerprint from the hello document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A node with Lemnos, publishing these facts.
    WithLemnos(Hello),
    /// A plain Orion node: no hardware facts, no offers, no Lemnos actions or readings.
    Plain,
}

impl Default for Kind {
    fn default() -> Self {
        Self::WithLemnos(Hello::default())
    }
}

/// The state shared between the test and the node logic.
#[derive(Clone, Debug)]
struct Shared {
    model: Arc<Mutex<Model>>,
    /// Set while the hello's `version.slot` follows the model's running slot (a boot moves it).
    /// Off by default: a node keeps the slot its hello was built with, as before.
    follow_boot: Arc<AtomicBool>,
    /// The hello facts as they are now. A test changes them with [`SimNode::change_hello`]; the
    /// node logic publishes the change. Only a node with Lemnos publishes them.
    hello: Arc<Mutex<Hello>>,
    script: Arc<Mutex<Script>>,
    /// The device whose next `describe` ends the session instead of answering it (see
    /// [`SimNode::drop_session_at_describe`]). Cleared once it has fired.
    drop_session_at_describe: Arc<Mutex<Option<String>>>,
    stop: Arc<AtomicBool>,
    restart: Arc<AtomicBool>,
    /// Set while Lemnos is stopped on a node that has it: the node stays up and its Lemnos calls
    /// fail. That is not the same as Lemnos being absent.
    lemnos_down: Arc<AtomicBool>,
    /// Set while an install job is held where it is: it still runs, but moves no bytes until a
    /// test lets it go. Holding is how a test makes "the install is still running" true for as
    /// long as it needs, whatever the machine's load.
    hold_installs: Arc<AtomicBool>,
    /// How late the next bytes the node sends through the link arrive (see
    /// [`SimNode::answer_late`]). Taken once.
    answer_late: Arc<Mutex<Option<Duration>>>,
    /// Whether the board's clock is synced, as its `orion.time` says. On by default: a board on a
    /// network takes its time. A test turns it off to show a board whose clock is not set.
    clock_synced: Arc<AtomicBool>,
    /// How many runs have been stalled by the script (see [`Behaviour::Stall`]).
    stalled: Arc<AtomicUsize>,
    /// How many calls the node logic has been asked to start (every run request it received).
    calls: Arc<AtomicUsize>,
    /// How many runs the node logic has ended, whatever their outcome (their answer handed to the comm core).
    ended: Arc<AtomicUsize>,
    /// Withdraws the device resources while set (see [`readings`]).
    devices: readings::Control,
    /// How many runs have been asked for, by action name, refused ones included.
    runs: Arc<Mutex<BTreeMap<String, usize>>>,
    /// The lease per caller identity, on a simulated clock (see [`crate::lease`]).
    leases: Arc<lease::Leases>,
}

/// A simulated board. Dropping it stops the node logic, the link and the comm core, and frees
/// its network port. Starting one again in the same directory on the same port brings it back
/// as the same device: a lost node is found again.
#[derive(Debug)]
pub struct SimNode {
    board: Arc<Board>,
    link: SocketAddr,
    shared: Shared,
    node: Option<JoinHandle<()>>,
    proxy: Option<JoinHandle<()>>,
    /// The simulated Styx, while one runs (see [`SimNode::start_styx`]).
    styx: Mutex<Option<crate::styx::SimStyx>>,
    /// The cameras the simulated add-ons hold, which Styx gives to nobody else.
    claims: crate::styx::Claims,
    /// The simulated helios-api, while one runs (see [`SimNode::start_helios`]).
    helios: Mutex<Option<crate::helios::SimHelios>>,
    /// The directory given by [`SimNode::start_owned`], removed after the node stops (declared last).
    owned: Option<atlas_types::socket::NodeDir>,
}

impl SimNode {
    /// Starts a running node with Lemnos in `dir` on a free port. See [`SimNode::start_with`].
    ///
    /// # Errors
    ///
    /// As [`SimNode::start_with`].
    pub fn start(dir: &Path) -> Result<Self, String> {
        Self::start_with(dir, &Kind::default(), None)
    }

    /// Starts a simulated Orion node in `dir`, which is created if it is missing. Its socket lives
    /// there, so the path must stay short enough for a Unix socket: make `dir` with
    /// [`atlas_types::socket::node_dir`], which is short whatever the name. `kind` says whether it runs
    /// Lemnos ([`Kind::WithLemnos`], publishing that hello) or is plain Orion ([`Kind::Plain`]).
    /// It listens on `port` (any free port when `None`).
    ///
    /// # Errors
    ///
    /// If the socket path in `dir` is too long for a Unix socket (named in the error, nothing is
    /// bound), the directory cannot be made, the port cannot be taken, or the node logic cannot
    /// connect to the comm core or declare its facts.
    pub fn start_with(dir: &Path, kind: &Kind, port: Option<u16>) -> Result<Self, String> {
        Self::start_inner(dir, kind, port, Security::Off, None)
    }

    /// As [`SimNode::start_with`], with security on, as a board runs by default: a session that
    /// does not sign is refused, and a signed client may do only what the trust list grants it.
    /// Keys the board does not know get the session but no grant (`Denied` on each action).
    /// Use [`SimNode::trusted`], [`SimNode::grant_as_root`] and [`SimNode::revoke`] to change
    /// the trust list.
    ///
    /// # Errors
    ///
    /// As [`SimNode::start_with`].
    pub fn start_secured(dir: &Path, kind: &Kind, port: Option<u16>) -> Result<Self, String> {
        Self::start_inner(dir, kind, port, Security::On, None)
    }

    /// As [`SimNode::start_with`], for a directory made by [`atlas_types::socket::node_dir`]: the
    /// directory is removed when the node drops, panics included.
    ///
    /// # Errors
    ///
    /// As [`SimNode::start_with`].
    pub fn start_owned(
        dir: atlas_types::socket::NodeDir,
        kind: &Kind,
        port: Option<u16>,
    ) -> Result<Self, String> {
        let mut node = Self::start_inner(&dir, kind, port, Security::Off, None)?;
        node.owned = Some(dir);
        Ok(node)
    }

    /// The trust list's state for `key`: `None` when the board holds no record of it.
    #[must_use]
    pub fn trusted(&self, key: &[u8; 32]) -> Option<OperatorState> {
        self.board
            .keys()
            .lock()
            .operator(&KeyId(*key))
            .map(|operator| operator.state)
    }

    /// What an administrator on the board does to trust `key` with every action: enrols it as an
    /// operator and grants it every action and read. The same two calls the board's own store
    /// makes for an administrator's approval.
    ///
    /// # Errors
    ///
    /// If the trust store cannot be saved.
    pub fn grant_as_root(&self, key: [u8; 32], name: &str) -> Result<(), String> {
        let mut keys = self.board.keys().lock();
        keys.approve_operator(key, name)
            .map_err(|error| error.to_string())?;
        keys.grant(&KeyId(key), true, Vec::new(), true)
            .map(|_| ())
            .map_err(|error| error.to_string())
    }

    /// Stops trusting `key` on the board, for good.
    ///
    /// # Errors
    ///
    /// If the trust store cannot be saved.
    pub fn revoke(&self, key: [u8; 32]) -> Result<(), String> {
        self.board
            .keys()
            .lock()
            .revoke(key)
            .map_err(|error| error.to_string())
    }

    /// As [`SimNode::start_with`], with only `devices` (ids of [`readings::DEVICES`] or of the opt-in devices)
    /// from its first listing on: another kind of board, such as a controller whose Lemnos serves one IMU.
    ///
    /// # Errors
    ///
    /// As [`SimNode::start_with`].
    pub fn start_with_devices(
        dir: &Path,
        kind: &Kind,
        port: Option<u16>,
        devices: &[&str],
    ) -> Result<Self, String> {
        Self::start_inner(dir, kind, port, Security::Off, Some(devices))
    }

    fn start_inner(
        dir: &Path,
        kind: &Kind,
        port: Option<u16>,
        security: Security,
        only: Option<&[&str]>,
    ) -> Result<Self, String> {
        // The stub panics inside its own thread when the socket path is too long: refuse here, typed,
        // before anything is made or bound.
        atlas_types::socket::check_socket_path(&dir.join(atlas_types::socket::NODE_SOCKET))
            .map_err(|error| error.to_string())?;
        std::fs::create_dir_all(dir).map_err(|error| format!("{}: {error}", dir.display()))?;
        // A node that names no port gets one outside the ephemeral range, so a restart on the same
        // port cannot lose it to an outgoing connect (see `crate::ports`).
        let port = Some(port.unwrap_or_else(crate::ports::node_port));
        let board = Arc::new(Board::start_with(
            dir,
            Options {
                security,
                port,
                // A node keeps its key across a restart in the same directory, as a board does.
                on_disk: true,
                heartbeat_ms: HEARTBEAT_MS,
                idle_ms: IDLE_MS,
                ..Options::default()
            },
        ));
        let hello = match kind {
            Kind::WithLemnos(hello) => hello.clone(),
            Kind::Plain => Hello::default(),
        };
        let shared = Shared {
            model: Arc::new(Mutex::new(Model::new())),
            hello: Arc::new(Mutex::new(hello)),
            script: Arc::new(Mutex::new(Script::new())),
            drop_session_at_describe: Arc::new(Mutex::new(None)),
            stop: Arc::new(AtomicBool::new(false)),
            restart: Arc::new(AtomicBool::new(false)),
            lemnos_down: Arc::new(AtomicBool::new(false)),
            hold_installs: Arc::new(AtomicBool::new(false)),
            answer_late: Arc::default(),
            clock_synced: Arc::new(AtomicBool::new(true)),
            stalled: Arc::new(AtomicUsize::new(0)),
            calls: Arc::new(AtomicUsize::new(0)),
            ended: Arc::new(AtomicUsize::new(0)),
            devices: readings::Control::default(),
            runs: Arc::new(Mutex::new(BTreeMap::new())),
            follow_boot: Arc::new(AtomicBool::new(false)),
            leases: Arc::new(lease::Leases::new()),
        };
        // A node given its devices lists only those, from the first listing on.
        if let Some(devices) = only {
            for spec in readings::DEVICES {
                if !devices.contains(&spec.id) {
                    shared.devices.remove(spec.id);
                }
            }
            for device in devices {
                shared.devices.enable(device);
            }
        }

        let (ready, started) = mpsc::channel();
        let socket = board.socket().to_path_buf();
        let node_shared = shared.clone();
        let node_kind = kind.clone();
        let node_board = Arc::clone(&board);
        let node = thread::spawn(move || {
            serve(&socket, &node_shared, &node_kind, &node_board, &ready);
        });
        started
            .recv()
            .map_err(|_| "the node logic stopped before it started".to_string())??;

        let listener = TcpListener::bind("127.0.0.1:0").map_err(|error| error.to_string())?;
        let link = listener.local_addr().map_err(|error| error.to_string())?;
        let upstream = board.network();
        let proxy_shared = shared.clone();
        let proxy = thread::spawn(move || proxy(&listener, upstream, &proxy_shared));

        Ok(Self {
            board,
            link,
            shared,
            node: Some(node),
            proxy: Some(proxy),
            styx: Mutex::new(None),
            claims: crate::styx::Claims::default(),
            helios: Mutex::new(None),
            owned: None,
        })
    }

    /// Connects to the board's socket, as a program on the board would.
    ///
    /// # Errors
    ///
    /// If the comm core turns the session away.
    pub fn connect(&self, name: &str) -> Result<Orion, orion::Error> {
        Orion::connect(&Address::Local(self.board.socket().to_path_buf()), name)
    }

    /// Connects through the loopback link, as a program on the network would. Faults
    /// queued in [`SimNode::script`] apply to the connection this makes.
    ///
    /// # Errors
    ///
    /// If the comm core turns the session away.
    pub fn connect_through_link(&self, name: &str) -> Result<Orion, orion::Error> {
        Orion::connect(
            &Address::Network {
                host: self.link.to_string(),
                key: None,
            },
            name,
        )
    }

    /// Where the loopback link listens: a client that connects here goes through the link, and the
    /// link's faults apply to it.
    #[must_use]
    pub fn link(&self) -> SocketAddr {
        self.link
    }

    /// Makes the next bytes the node sends through the link, and everything behind them, arrive
    /// `after` later, as from a starved board: the answer to a call in flight comes late, the link
    /// is not cut, and the node is heard again once the pause ends.
    pub fn answer_late(&self, after: Duration) {
        *lock(&self.shared.answer_late) = Some(after);
    }

    /// The board's state, for a test to read or set.
    pub fn model(&self) -> MutexGuard<'_, Model> {
        lock(&self.shared.model)
    }

    /// What the next runs and connections do, for a test to queue failures in.
    pub fn script(&self) -> MutexGuard<'_, Script> {
        lock(&self.shared.script)
    }

    /// Holds an install job where it is (`true`) or lets it move on (`false`). A held install is
    /// still running: it can be cancelled, restarted or attached to, and it finishes only once it
    /// is let go.
    pub fn hold_installs(&self, hold: bool) {
        self.shared.hold_installs.store(hold, Ordering::SeqCst);
    }

    /// Sets whether the board's clock is synced, as its `orion.time` says.
    pub fn set_clock_synced(&self, synced: bool) {
        self.shared.clock_synced.store(synced, Ordering::SeqCst);
    }

    /// How many calls this node has been asked to start, since it started. A test that must show
    /// a node saw nothing reads this: a session that refused a node sends it no call.
    #[must_use]
    pub fn calls_received(&self) -> usize {
        self.shared.calls.load(Ordering::SeqCst)
    }

    /// How many runs this node has ended so far, whatever their outcome: each one's answer is with the
    /// comm core. A test waits on this to know a run has finished on the board, rather than on a delay.
    #[must_use]
    pub fn ended_runs(&self) -> usize {
        self.shared.ended.load(Ordering::SeqCst)
    }

    /// How many runs the script has stalled so far. A test waits on this to know a stalled run
    /// has started, rather than on a delay.
    #[must_use]
    pub fn stalled_runs(&self) -> usize {
        self.shared.stalled.load(Ordering::SeqCst)
    }

    /// Withdraws the device resources (`true`) or lists them again (`false`), the way the
    /// bridge's session is published again when a fact appears or disappears.
    pub fn hold_devices(&self, hold: bool) {
        self.shared.devices.hold(hold);
    }

    /// Takes device `device` (its id, for example `reboot`) off the node for good: its resource is
    /// withdrawn on the next tick and it is not listed again, as on a board whose file has no such
    /// device. Its description is then refused.
    pub fn remove_device(&self, device: &str) {
        self.shared.devices.remove(device);
    }

    /// Starts a simulated Styx beside the node logic, as its own Orion program (see
    /// [`crate::styx`]): the `styx.*` actions, the `styx.cameras` topic and two cameras' previews.
    /// One that runs already is kept.
    ///
    /// # Errors
    ///
    /// If it cannot connect to the comm core or register its actions and topics.
    pub fn start_styx(&self) -> Result<(), String> {
        let mut styx = lock(&self.styx);
        if styx.is_none() {
            *styx = Some(crate::styx::SimStyx::start(
                self.board.socket(),
                Arc::clone(&self.claims),
            )?);
        }
        Ok(())
    }

    /// How many subscribers each simulated Styx camera's preview has, in its cameras' order; `None`
    /// while no simulated Styx runs.
    #[must_use]
    pub fn styx_preview_subscribers(&self) -> Option<Vec<u32>> {
        lock(&self.styx)
            .as_ref()
            .map(crate::styx::SimStyx::preview_subscribers)
    }

    /// Makes the simulated Styx fail as `fault` says (see [`crate::styx::Fault`]).
    ///
    /// # Errors
    ///
    /// If no simulated Styx runs.
    pub fn set_styx_fault(&self, fault: crate::styx::Fault) -> Result<(), String> {
        lock(&self.styx)
            .as_ref()
            .map(|styx| styx.set_fault(fault))
            .ok_or_else(|| "no simulated Styx runs".to_owned())
    }

    /// Gives a simulated Styx camera a label, as Styx's config `label = "..."` does, and makes it a replay of
    /// `replay_frames` frames a pass when given; an empty label takes both off.
    ///
    /// # Errors
    ///
    /// If no simulated Styx runs.
    pub fn set_styx_label(
        &self,
        camera: &str,
        label: &str,
        replay_frames: Option<u64>,
    ) -> Result<(), String> {
        lock(&self.styx)
            .as_ref()
            .map(|styx| styx.set_label(camera, label, replay_frames))
            .ok_or_else(|| "no simulated Styx runs".to_owned())
    }

    /// Stops the simulated Styx: its actions and topics go with its session.
    pub fn stop_styx(&self) {
        lock(&self.styx).take();
    }

    /// Starts a simulated helios-api beside the node logic, as its own Orion program (see
    /// [`crate::helios`]): the board's `helios-<family>-<serial>` resource with its journal and restart
    /// calls. One that runs already is kept.
    ///
    /// # Errors
    ///
    /// If it cannot connect to the comm core, register its actions or write its record.
    pub fn start_helios(&self) -> Result<(), String> {
        self.start_helios_with_catalog(0)
    }

    /// As [`Node::start_helios`], with a pipeline catalog of `nodes` nodes (see
    /// [`crate::helios::SimHelios::start_with_catalog`]). One that runs already is kept.
    ///
    /// # Errors
    ///
    /// If it cannot connect to the comm core, register its actions or write its record.
    pub fn start_helios_with_catalog(&self, nodes: usize) -> Result<(), String> {
        let mut helios = lock(&self.helios);
        if helios.is_none() {
            let board_id = {
                let hello = lock(&self.shared.hello);
                format!("{}:{}", hello.family, hello.serial)
            };
            *helios = Some(crate::helios::SimHelios::start_with_catalog(
                self.board.socket(),
                &board_id,
                nodes,
                Arc::clone(&self.claims),
            )?);
        }
        Ok(())
    }

    /// Puts a calibration target in view of the simulated helios-api's camera, or takes it away.
    ///
    /// # Errors
    ///
    /// When no simulated helios-api runs.
    pub fn set_calibration_target(&self, on: bool) -> Result<(), String> {
        let helios = lock(&self.helios);
        let helios = helios.as_ref().ok_or("no simulated helios-api runs")?;
        helios.set_calibration_target(on);
        Ok(())
    }

    /// Sets how the simulated board takes a pipeline start or stop (see [`crate::helios::PipelineFault`]).
    ///
    /// # Errors
    ///
    /// When no simulated helios-api runs.
    pub fn set_pipeline_fault(&self, fault: crate::helios::PipelineFault) -> Result<(), String> {
        let helios = lock(&self.helios);
        let helios = helios.as_ref().ok_or("no simulated helios-api runs")?;
        helios.set_pipeline_fault(fault);
        Ok(())
    }

    /// Makes add-on `name` of the simulated helios-api fail by itself (see [`crate::addons::SimAddons::fail`]).
    ///
    /// # Errors
    ///
    /// When no simulated helios-api runs.
    pub fn fail_addon(&self, name: &str) -> Result<(), String> {
        let helios = lock(&self.helios);
        let helios = helios.as_ref().ok_or("no simulated helios-api runs")?;
        helios.fail_addon(name);
        Ok(())
    }

    /// Puts the showcase's add-ons in place of the test ones (see [`crate::addons::SimAddons::showcase`]).
    ///
    /// # Errors
    ///
    /// When no simulated helios-api runs.
    pub fn showcase_addons(&self) -> Result<(), String> {
        let helios = lock(&self.helios);
        let helios = helios.as_ref().ok_or("no simulated helios-api runs")?;
        helios.showcase_addons();
        Ok(())
    }

    /// Makes the simulated helios-api take real add-on packages (see [`crate::addons::SimAddons::accept`]).
    ///
    /// # Errors
    ///
    /// When no simulated helios-api runs.
    pub fn accept_addons(&self, family: Option<String>, keys: String) -> Result<(), String> {
        let helios = lock(&self.helios);
        let helios = helios.as_ref().ok_or("no simulated helios-api runs")?;
        helios.accept_addons(family, keys);
        Ok(())
    }

    /// Sets what the board's diagnostics capture is made to do (see [`crate::diagnostics::Faults`]); each given is
    /// set, the others kept (an empty `caller` goes back to Orion's).
    ///
    /// # Errors
    ///
    /// When no simulated helios-api runs.
    pub fn set_diagnostics(
        &self,
        security_on: Option<bool>,
        styx_silent: Option<bool>,
        corrupt: Option<bool>,
        caller: Option<String>,
    ) -> Result<(), String> {
        let helios = lock(&self.helios);
        let helios = helios.as_ref().ok_or("no simulated helios-api runs")?;
        helios.set_diagnostics(security_on, styx_silent, corrupt, caller);
        Ok(())
    }

    /// Sets how many tags the simulated pipeline finds per frame (see [`crate::helios::Tags`]).
    ///
    /// # Errors
    ///
    /// When no simulated helios-api runs.
    pub fn set_tags(&self, tags: crate::helios::Tags) -> Result<(), String> {
        let helios = lock(&self.helios);
        let helios = helios.as_ref().ok_or("no simulated helios-api runs")?;
        helios.set_tags(tags);
        Ok(())
    }

    /// Sets the first tag the simulated pipeline finds and its distance (see [`crate::helios::SimHelios::set_tag_at`]).
    ///
    /// # Errors
    ///
    /// When no simulated helios-api runs.
    pub fn set_tag_at(&self, id: u64, ahead_m: f64) -> Result<(), String> {
        let helios = lock(&self.helios);
        let helios = helios.as_ref().ok_or("no simulated helios-api runs")?;
        helios.set_tag_at(id, ahead_m);
        Ok(())
    }

    /// Sets the peers the board's clock hears (see [`crate::helios::SimHelios::set_clock_peers`]).
    ///
    /// # Errors
    ///
    /// When no simulated helios-api runs.
    pub fn set_clock_peers(&self, peers: Vec<serde_json::Value>) -> Result<(), String> {
        let helios = lock(&self.helios);
        let helios = helios.as_ref().ok_or("no simulated helios-api runs")?;
        helios.set_clock_peers(peers);
        Ok(())
    }

    /// Makes mono depth an AI model's, relative (see [`crate::helios::SimHelios::set_ml_depth`]).
    ///
    /// # Errors
    ///
    /// When no simulated helios-api runs.
    pub fn set_ml_depth(&self, on: bool) -> Result<(), String> {
        let helios = lock(&self.helios);
        let helios = helios.as_ref().ok_or("no simulated helios-api runs")?;
        helios.set_ml_depth(on);
        Ok(())
    }

    /// Gives a run its latest fault, or clears it (see [`crate::helios::SimHelios::set_run_fault`]).
    ///
    /// # Errors
    ///
    /// When no simulated helios-api runs.
    pub fn set_run_fault(
        &self,
        graph: &str,
        fault: Option<serde_json::Value>,
    ) -> Result<(), String> {
        let helios = lock(&self.helios);
        let helios = helios.as_ref().ok_or("no simulated helios-api runs")?;
        helios.set_run_fault(graph, fault);
        Ok(())
    }

    /// Sets the robot pose the tag pipeline gives (see [`crate::helios::SimHelios::set_robot_pose`]).
    ///
    /// # Errors
    ///
    /// When no simulated helios-api runs.
    pub fn set_robot_pose(&self, pose: Option<serde_json::Value>) -> Result<(), String> {
        let helios = lock(&self.helios);
        let helios = helios.as_ref().ok_or("no simulated helios-api runs")?;
        helios.set_robot_pose(pose);
        Ok(())
    }

    /// Sets what one camera sees (see [`crate::helios::SimHelios::set_camera_tags`]).
    ///
    /// # Errors
    ///
    /// When no simulated helios-api runs.
    pub fn set_camera_tags(
        &self,
        camera: &str,
        tags: Option<Vec<crate::helios::PlacedTag>>,
    ) -> Result<(), String> {
        let helios = lock(&self.helios);
        let helios = helios.as_ref().ok_or("no simulated helios-api runs")?;
        helios.set_camera_tags(camera, tags);
        Ok(())
    }

    /// Sets what the simulated board is doing for its IMU (`motion`) and whether it has a magnetometer.
    ///
    /// # Errors
    ///
    /// When no simulated helios-api runs.
    pub fn set_imu(
        &self,
        motion: Option<crate::imu_cal::Motion>,
        has_mag: Option<bool>,
    ) -> Result<(), String> {
        let helios = lock(&self.helios);
        let helios = helios.as_ref().ok_or("no simulated helios-api runs")?;
        helios.set_imu(motion, has_mag);
        Ok(())
    }

    /// Stops the simulated helios-api: its actions go with its session.
    pub fn stop_helios(&self) {
        lock(&self.helios).take();
    }

    /// Makes the `imu` device roll steadily (see [`readings::ImuSweep`]), or sway again with `None`.
    pub fn imu_sweep(&self, sweep: Option<readings::ImuSweep>) {
        self.shared.devices.imu_sweep(sweep);
    }

    /// Stops the motion devices' samples (`true`), as a board whose motion stream pauses, or starts them again.
    pub fn imu_quiet(&self, quiet: bool) {
        self.shared.devices.imu_quiet(quiet);
    }

    /// Holds the motion devices' values while they go on sending samples (see [`readings::Control::imu_hold`]).
    pub fn imu_hold(&self, hold: bool) {
        self.shared.devices.imu_hold(hold);
    }

    /// Enables an opt-in simulated device (`"stats"`, `"cam0"`). Listed on the next tick.
    pub fn enable_device(&self, device: &str) {
        self.shared.devices.enable(device);
    }

    /// Changes a simulated device's description: its state and reason, or its label. Its
    /// description generation moves once, its generation topic says so, and a state moves its
    /// resource. The node applies it on its next tick.
    pub fn change_device(&self, device: &str, change: readings::Change) {
        self.shared.devices.change(device, change);
    }

    /// Ends the node's session when the next `describe` of device `device` (its id, as in
    /// `lemnos.<device>`) arrives: that call is not answered, and the node is published again on
    /// a new session. Used once. A client that was waiting for the answer sees its connection end.
    pub fn drop_session_at_describe(&self, device: &str) {
        *lock(&self.shared.drop_session_at_describe) = Some(device.to_owned());
    }

    /// Refuses `describe` on every device (`true`), as a board does whose Lemnos has no describe
    /// through the bridge (the lock at d6b9361d), or answers it again (`false`).
    pub fn refuse_describe(&self, refuse: bool) {
        self.shared.devices.refuse_describe(refuse);
    }

    /// Restarts the service now: running jobs are lost, and nothing resumes.
    pub fn restart_daemon(&self) {
        self.shared.restart.store(true, Ordering::SeqCst);
    }

    /// Stops Lemnos on this node while the node stays up: its facts stay published, and every
    /// Lemnos call fails as "not answering" (`-4`). Only a node with Lemnos has anything to stop.
    pub fn stop_lemnos(&self) {
        self.shared.lemnos_down.store(true, Ordering::SeqCst);
    }

    /// Lemnos answers again after [`SimNode::stop_lemnos`].
    pub fn resume_lemnos(&self) {
        self.shared.lemnos_down.store(false, Ordering::SeqCst);
    }

    /// Changes the hello facts while the node runs. A changed value is published as it changes,
    /// on the same session. A fact that went away is withdrawn on the same session. A fact that
    /// appeared republishes the node's own session: its topics and actions are said again on a new
    /// session, and a client sees a short gap in them. A client's own connection is not dropped.
    pub fn change_hello(&self, change: impl FnOnce(&mut Hello)) {
        change(&mut lock(&self.shared.hello));
    }

    /// The files the comm core has received and committed, by destination. A bundle pushed for
    /// `install_file` is here until its job ends.
    #[must_use]
    pub fn shelf(&self) -> &orion_stubs::Shelf {
        self.board.shelf()
    }

    /// Advances the simulated slot clock by `secs`, then runs the trial's rules: a trial whose
    /// daemon has been up for `confirm_uptime_s` confirms, and at `confirm_deadline_s` with a
    /// condition unmet, falls back. Nothing else moves the clock.
    pub fn slot_clock_advance(&self, secs: u64) {
        lock(&self.shared.model).slots.advance_clock(secs);
    }

    /// Sets whether the board is healthy. A trial confirms only while it is.
    pub fn slot_set_healthy(&self, healthy: bool) {
        lock(&self.shared.model).slots.healthy = healthy;
    }

    /// Leaves the slot called `id` out of `list` (`None` lists every slot). A board that has lost
    /// a slot it just installed shows this; a test uses it to reach an unexpected state.
    pub fn slot_hide_from_list(&self, id: Option<&str>) {
        lock(&self.shared.model).slots.hide_from_list = id.map(str::to_owned);
    }

    /// Sets how many of the next trial boots do not reach the daemon. Each such boot spends one
    /// attempt; after `trial_attempts` of them the trial falls back. Each boot is a restart: `trial`
    /// starts the first one, and the reboot action or [`SimNode::slot_power_cut`] starts the next.
    pub fn slot_boots_without_daemon(&self, count: u32) {
        lock(&self.shared.model).slots.boots_without_daemon = count;
    }

    /// Cuts the power while a trial's boot runs. A boot that reached the daemon is cut short: no
    /// attempt is spent, and the next restart boots the trial again.
    pub fn slot_power_cut(&self) {
        lock(&self.shared.model).slots.power_cut();
    }

    /// Makes the driver's writes of the trial record fail (`true`) or succeed (`false`). A pending
    /// trial then carries `record_error`, and a fall back keeps its reason in `trial_reason`.
    pub fn slot_fail_record_writes(&self, fail: bool) {
        lock(&self.shared.model).slots.set_record_writes_fail(fail);
    }

    /// Makes the hello's `version.slot` follow the model's running slot: a boot (a trial's, a
    /// reboot, a power cut) moves it, and a confirm does not. Off by default, so a test that does
    /// not ask keeps the slot its hello was built with.
    pub fn slot_follow_boot(&self, follow: bool) {
        self.shared.follow_boot.store(follow, Ordering::SeqCst);
    }

    /// Changes the trial's config keys (I5f), for example `trial_attempts`, `confirm_uptime_s`,
    /// `confirm_deadline_s` or `auto_confirm`.
    pub fn slot_config(&self, change: impl FnOnce(&mut trial::Config)) {
        change(&mut lock(&self.shared.model).slots.trial_config);
    }

    /// Sets the free space the install gate sees, so a test can have an install refused for room.
    pub fn slot_set_free_bytes(&self, bytes: u64) {
        lock(&self.shared.model).slots.free_bytes = bytes;
    }

    /// How many runs of `name` the node has been asked to start, refused ones included. A run is
    /// counted when the node takes it, so a test can tell that an install was not issued twice.
    #[must_use]
    pub fn runs_started(&self, name: &str) -> usize {
        lock(&self.shared.runs).get(name).copied().unwrap_or(0)
    }

    /// How many runs of a device's `.call` the node took, over all devices: the bridge's requests
    /// that renew a lease (see `crate::lease`). Refused ones included.
    #[must_use]
    pub fn bridge_calls_started(&self) -> usize {
        lock(&self.shared.runs)
            .iter()
            .filter(|(name, _)| is_device_call(name))
            .map(|(_, count)| *count)
            .sum()
    }

    /// Moves the simulated lease clock by `secs`. A caller silent for longer than the lease period
    /// loses its lease: its running runs end with the lease's words, and [`SimNode::lease_drops`]
    /// counts it. Nothing else moves the clock.
    pub fn lease_advance(&self, secs: u64) {
        self.shared.leases.advance(Duration::from_secs(secs));
    }

    /// Sets the simulated lease period and stall time, shorter for a test. The defaults are
    /// [`lease::PERIOD`] and [`lease::STALL`].
    pub fn lease_set(&self, period: Duration, stall: Duration) {
        self.shared.leases.set(period, stall);
    }

    /// How many drops the lease has applied: callers that lost their lease and stalled runs that
    /// were dropped, counted when the node applied them.
    #[must_use]
    pub fn lease_drops(&self) -> usize {
        self.shared.leases.dropped()
    }

    /// Where the network port is, for a client that does not use the link.
    #[must_use]
    pub fn network(&self) -> SocketAddr {
        self.board.network()
    }
}

impl Drop for SimNode {
    fn drop(&mut self) {
        // Styx's session goes first, while the comm core is still there to end it.
        self.stop_styx();
        self.stop_helios();
        self.shared.stop.store(true, Ordering::SeqCst);
        if let Some(node) = self.node.take() {
            let _ = node.join();
        }
        if let Some(proxy) = self.proxy.take() {
            // Wakes the proxy's blocking accept, which then sees `stop`.
            let _ = TcpStream::connect(self.link);
            let _ = proxy.join();
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|error| error.into_inner())
}

/// The node logic's thread: connect, register, publish, then serve until stopped.
fn serve(
    socket: &Path,
    shared: &Shared,
    kind: &Kind,
    board: &Arc<Board>,
    ready: &mpsc::Sender<Result<(), String>>,
) {
    let mut ready = Some(ready);
    loop {
        match Node::open(socket, shared.clone(), kind, Arc::clone(board)) {
            Ok(mut node) => {
                if let Some(ready) = ready.take() {
                    let _ = ready.send(Ok(()));
                }
                node.run();
                // A fact came or went: the session is published again, on a new session.
                if !node.reopen || shared.stop.load(Ordering::SeqCst) {
                    return;
                }
            }
            Err(error) => {
                if let Some(ready) = ready.take() {
                    let _ = ready.send(Err(error));
                }
                return;
            }
        }
    }
}

/// One hello topic the node publishes, and the text it last carried.
struct HelloTopic {
    name: &'static str,
    publisher: Publisher,
    value: String,
}

/// A timed run the node is moving along.
#[derive(Debug)]
struct Run {
    call: u64,
    name: String,
    args: Vec<u8>,
    /// Who asked for the run (the audit name Orion gives it).
    caller: String,
    left: u32,
    total: u32,
    stalled: bool,
    /// The run takes effect, and its answer is lost ([`Behaviour::AnswerLost`]).
    answer_lost: bool,
    /// When lemnosd ends the run `TIMED_OUT` ([`Behaviour::Starved`]); it makes no progress before.
    starved_until: Option<std::time::Instant>,
    /// A late answer instead: at `starved_until` the run succeeds with these bytes (a describe the
    /// script delayed, [`Script::push_describe`](crate::script::Script::push_describe)).
    late_output: Option<Vec<u8>>,
}

/// The slot install in progress: the bundle file it works on, and how far it has got.
#[derive(Debug)]
struct Install {
    call: u64,
    /// The caller that started it: its lease is kept while the install runs.
    caller: String,
    /// The device whose inbox holds the bundle.
    device: String,
    name: String,
    size: u64,
    done: u64,
    pin: bool,
    keep_old: bool,
}

/// The node logic: one Orion session, with its actions, topics and runs.
struct Node {
    // Kept alive for the session: dropping it closes the connection.
    _orion: Orion,
    logs: Publisher,
    /// The board's `orion.time`, and what it last said (synced, and the wall-less-monotonic offset).
    clock: Publisher,
    clock_said: Option<(bool, i64)>,
    shared: Shared,
    board: Arc<Board>,
    /// Readings, on a node with Lemnos only.
    readings: Option<Publisher>,
    /// The hello facts, one topic each, on a node with Lemnos only. Kept alive for the session.
    hello: Vec<HelloTopic>,
    /// Whether the node publishes hello facts (a node with Lemnos).
    live: bool,
    /// Set when the topics must be published again on a new session (a fact came or went).
    reopen: bool,
    /// The devices a Lemnos node describes, on a node with Lemnos only.
    devices: Option<readings::Devices>,
    active: Vec<Run>,
    /// The calls whose reply carries the lease note (their caller's lease ended before them).
    noted: BTreeSet<u64>,
    install: Option<Install>,
    started: Instant,
}

impl std::fmt::Debug for Node {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Node")
            .field("active", &self.active)
            .finish_non_exhaustive()
    }
}

/// Where the runs of the node's device actions arrive, and where their progress and end are said: the
/// requests of a listed device (one registration carries the runs of every action the program
/// registered). `None` while no device is listed (a plain node, or devices withdrawn by a test): there
/// is then no action to run, and a run in flight waits for the devices to be listed again.
fn requests(devices: &mut Option<readings::Devices>) -> Option<&mut Registration> {
    devices.as_mut().and_then(readings::Devices::requests)
}

impl Node {
    fn open(socket: &Path, shared: Shared, kind: &Kind, board: Arc<Board>) -> Result<Self, String> {
        // The driver clears its incoming directory when it starts.
        clear_incoming(&board);
        let orion = Orion::connect(&Address::Local(socket.to_path_buf()), "sim-node")
            .map_err(|error| error.to_string())?;
        let logs = orion
            .declare(&TopicDecl {
                name: names::LOGS,
                fields: &fields![line: Text],
                history: 64,
                expiry_ms: 0,
                max_payload: 256,
                // A log is a stream of events, not a state: a late subscriber is not sent the last line.
                on_subscribe: OnSubscribe::FromNow,
            })
            .map_err(|e| e.to_string())?;
        // Orion's time sync publishes this on every board. The sim publishes the two fields that
        // turn a sample time into a wall time, under Orion's names; a reader finds them by name.
        // board: Orion 3d0c3d26 crates/comm/time/src/lib.rs:77-89 (`synced`, `monotonic_to_wall_ns`)
        let clock = orion
            .declare(&TopicDecl {
                name: names::CLOCK,
                fields: &fields![synced: Bool, monotonic_to_wall_ns: Int "ns"],
                history: 4,
                expiry_ms: 0,
                max_payload: 8,
                on_subscribe: OnSubscribe::Latest,
            })
            .map_err(|e| e.to_string())?;

        // The slot table knows its board: the hello `family` fact of a node with Lemnos.
        let live = matches!(kind, Kind::WithLemnos(_));
        let hello = lock(&shared.hello).clone();
        if live {
            lock(&shared.model).slots.board.clone_from(&hello.family);
        }
        let devices = match kind {
            Kind::WithLemnos(_) => {
                Some(readings::Devices::declare(&orion, shared.devices.clone())?)
            }
            Kind::Plain => None,
        };
        // A node with Lemnos declares its devices' actions with the devices (`readings::Devices`), as the
        // bridge does; see `crate::bridge::VERBS`.
        // Only a node with Lemnos has readings, a hardware description and hello facts.
        let mut readings = None;
        let mut hello_topics = Vec::new();
        if live {
            readings = Some(
                orion
                    .declare(&TopicDecl {
                        name: names::READINGS,
                        fields: &fields![temperature: Float "C", voltage: Float "V", fan: Int "rpm"],
                        history: 64,
                        expiry_ms: 0,
                        max_payload: 8,
                        on_subscribe: OnSubscribe::Latest,
                    })
                    .map_err(|e| e.to_string())?,
            );
            let mut hardware = orion
                .declare(&TopicDecl {
                    name: names::HARDWARE,
                    fields: &fields![description: Text],
                    history: 1,
                    expiry_ms: 0,
                    max_payload: 256,
                    on_subscribe: OnSubscribe::Latest,
                })
                .map_err(|e| e.to_string())?;
            let description = format!(
                "model={} serial={} os={}",
                hello.model, hello.serial, hello.os_version
            );
            hardware
                .publish(
                    FieldId(0),
                    SampleTime::from_nanos(1),
                    description.as_bytes(),
                )
                .map_err(|e| e.to_string())?;
            for (name, value) in hello.facts() {
                let mut publisher = orion
                    .declare(&TopicDecl {
                        name,
                        fields: &fields![value: Text],
                        history: 2,
                        expiry_ms: 0,
                        max_payload: 256,
                        on_subscribe: OnSubscribe::Latest,
                    })
                    .map_err(|e| e.to_string())?;
                publisher
                    .publish(FieldId(0), SampleTime::from_nanos(1), value.as_bytes())
                    .map_err(|e| e.to_string())?;
                hello_topics.push(HelloTopic {
                    name,
                    publisher,
                    value,
                });
            }
        }
        Ok(Self {
            _orion: orion,
            readings,
            logs,
            clock,
            clock_said: None,
            shared,
            board,
            hello: hello_topics,
            live,
            reopen: false,
            devices,
            active: Vec::new(),
            noted: BTreeSet::new(),
            install: None,
            started: Instant::now(),
        })
    }

    fn run(&mut self) {
        let mut last_tick = Instant::now();
        while !self.shared.stop.load(Ordering::SeqCst) && !self.reopen {
            // Up to the next tick: a request ends the wait at once, so nothing is answered later.
            // A fixed 5 ms woke the node 200 times a second with nothing to do (2026-11-27: an
            // idle demo bridge used 7% of a CPU, these loops most of it).
            let wait = TICK
                .saturating_sub(last_tick.elapsed())
                .max(Duration::from_millis(1));
            let request = match requests(&mut self.devices) {
                Some(registration) => registration.wait(wait).map_err(|_| ()),
                // No device is listed, so nothing can be asked: the session is still served.
                None => self._orion.pump(wait).map(|_| None).map_err(|_| ()),
            };
            match request {
                Ok(Some(Request::Run {
                    call,
                    name,
                    args,
                    caller,
                    ..
                })) => {
                    self.shared.calls.fetch_add(1, Ordering::SeqCst);
                    self.shared.leases.request(&caller);
                    self.start(call, &name, args, &caller);
                }
                Ok(Some(Request::Cancel { call, .. })) => {
                    if let Some(caller) = self
                        .active
                        .iter()
                        .find(|run| run.call == call)
                        .map(|run| run.caller.clone())
                    {
                        self.shared.leases.request(&caller);
                    }
                    self.cancel(call);
                }
                // The leases here are kept per caller name, not per session, so a session ending
                // has nothing to let go of in this node.
                Ok(Some(Request::CallerGone { .. })) => {}
                Ok(None) => {}
                // The comm core went away: nothing more can be answered.
                Err(()) => break,
            }
            if last_tick.elapsed() >= TICK {
                last_tick = next_tick(last_tick, Instant::now());
                self.tick();
            }
        }
    }

    /// Publishes the board's clock state when it changed: its synced flag, and its wall clock less
    /// the sample clock (`now`), moved by more than a millisecond, as Orion publishes it.
    fn publish_clock(&mut self, now: SampleTime) {
        let synced = self.shared.clock_synced.load(Ordering::SeqCst);
        let wall = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| {
                i64::try_from(since.as_nanos()).unwrap_or(i64::MAX)
            });
        let offset = wall.saturating_sub(i64::try_from(now.as_nanos()).unwrap_or(i64::MAX));
        let unchanged = self
            .clock_said
            .is_some_and(|(was, at)| was == synced && (at - offset).abs() <= 1_000_000);
        if unchanged {
            return;
        }
        let _ = self.clock.publish(FieldId(0), now, &[u8::from(synced)]);
        let _ = self.clock.publish(FieldId(1), now, &offset.to_le_bytes());
        self.clock_said = Some((synced, offset));
    }

    fn now(&self) -> SampleTime {
        let nanos = u64::try_from(self.started.elapsed().as_nanos()).unwrap_or(u64::MAX);
        SampleTime::from_nanos(nanos.saturating_add(1))
    }

    fn finish(&mut self, call: u64, outcome: Outcome, output: &[u8], detail: &str) {
        self.finish_coded(call, outcome, 0, output, detail);
    }

    /// Ends a run with its status `code` (zero for none). The reply's detail carries the lease note
    /// once, when the caller's lease ended before it (see [`lease::with_note`]).
    fn finish_coded(
        &mut self,
        call: u64,
        outcome: Outcome,
        code: u32,
        output: &[u8],
        detail: &str,
    ) {
        let detail = if self.noted.remove(&call) {
            lease::with_note(detail)
        } else {
            detail.to_owned()
        };
        if let Some(registration) = requests(&mut self.devices) {
            let _ = registration.finish_with_code(call, outcome, code, output, &detail);
        }
        self.shared.ended.fetch_add(1, Ordering::SeqCst);
    }

    fn finish_status(&mut self, call: u64, status: &Status) {
        let (outcome, code) = ending_for(status.code);
        self.finish_coded(call, outcome, code, &[], &status.to_string());
    }

    /// Applies the lease's decisions: a silent caller with nothing in flight loses its lease (its
    /// holds are released, and its next reply says so); a caller with a run in flight keeps it. A
    /// stalled run past the stall time is dropped with its words.
    fn apply_lease_drops(&mut self) {
        let mut busy: BTreeSet<String> = self.active.iter().map(|run| run.caller.clone()).collect();
        if let Some(install) = &self.install {
            busy.insert(install.caller.clone());
        }
        self.shared.leases.expire(&busy);
        for drop in self.shared.leases.take() {
            match drop {
                // Nothing of the caller's is in flight (see `expire`): nothing is ended here.
                lease::Drop::Caller(_) => {}
                lease::Drop::Run(call) => {
                    if let Some(at) = self.active.iter().position(|run| run.call == call) {
                        self.active.remove(at);
                        self.finish(call, Outcome::Failed, &[], lease::STALL_WORDS);
                    }
                }
            }
        }
    }

    fn start(&mut self, call: u64, orion_name: &str, args: Vec<u8>, caller: &str) {
        *lock(&self.shared.runs)
            .entry(orion_name.to_string())
            .or_default() += 1;
        if self.shared.leases.take_note(caller) {
            self.noted.insert(call);
        }
        // A device action is the bridge's: its words are checked and routed here. Anything else is a board
        // action the node registered under its own name.
        let routed = crate::bridge::route(orion_name, &args);
        let device_run = routed.is_some();
        // The device the run names (`lemnos.<device>.<verb>`): the inbox an install reads from.
        let device = crate::bridge::split(orion_name).map_or("", |(id, _)| id);
        let (name, args): (String, Vec<u8>) = match &routed {
            Some(Ok(crate::bridge::Routed::Action { name, args })) => {
                *lock(&self.shared.runs)
                    .entry((*name).to_string())
                    .or_default() += 1;
                ((*name).to_string(), args.clone())
            }
            _ => (orion_name.to_owned(), args),
        };
        if (names::is_lemnos(&name) || device_run) && self.shared.lemnos_down.load(Ordering::SeqCst)
        {
            // Lemnos is stopped on this node: the node is up, its Lemnos calls are not answered.
            self.finish_status(
                call,
                &Status::new(code::INTERRUPTED, "lemnos is not answering on this node"),
            );
            return;
        }
        match routed {
            Some(Err(reason)) => {
                self.finish(call, Outcome::Rejected, &[], &reason);
                return;
            }
            Some(Ok(crate::bridge::Routed::Reply(bytes))) => {
                self.finish(call, Outcome::Succeeded, &bytes, "");
                return;
            }
            Some(Ok(crate::bridge::Routed::Switch { device, on })) => {
                self.shared.devices.set_switch(device, on);
                self.finish(call, Outcome::Succeeded, &[], "");
                return;
            }
            Some(Ok(crate::bridge::Routed::Describe { device })) => {
                // The session ends with this call unanswered: the node is published again on a new
                // session, as a node that reconnects is (the old connection is closed by the drop).
                let dropped = {
                    let mut armed = lock(&self.shared.drop_session_at_describe);
                    if armed.as_deref() == Some(device) {
                        *armed = None;
                        true
                    } else {
                        false
                    }
                };
                if dropped {
                    self.reopen = true;
                    return;
                }
                // The device's description as `describe 1` text (Lemnos I6h, e5c0ff0e). It changes
                // nothing, so the session's lease renewal is the same call.
                let answer = match self.devices.as_ref() {
                    Some(devices) => {
                        devices.describe(device, Some(self.shared.leases.period_secs()))
                    }
                    None => Err("no such device".to_owned()),
                };
                let late = lock(&self.shared.script).take_describe();
                match (answer, late) {
                    (Ok(text), Some(after)) => self.active.push(Run {
                        call,
                        name: name.to_string(),
                        args,
                        caller: caller.to_string(),
                        left: 1,
                        total: 1,
                        stalled: false,
                        answer_lost: false,
                        starved_until: Some(std::time::Instant::now() + after),
                        late_output: Some(text.into_bytes()),
                    }),
                    (Ok(text), None) => self.finish(call, Outcome::Succeeded, text.as_bytes(), ""),
                    (Err(reason), _) => self.finish(call, Outcome::Rejected, &[], &reason),
                }
                return;
            }
            Some(Ok(crate::bridge::Routed::Action { .. })) | None => {}
        }
        let behaviour = lock(&self.shared.script).take_action(&name);
        match behaviour {
            Behaviour::Refuse(reason) => self.finish(call, Outcome::Rejected, &[], &reason),
            Behaviour::Fail(reason) => self.finish(call, Outcome::Failed, &[], &reason),
            Behaviour::Stall => {
                self.shared.leases.stalled(call);
                self.shared.stalled.fetch_add(1, Ordering::SeqCst);
                self.active.push(Run {
                    call,
                    name: name.to_string(),
                    args,
                    caller: caller.to_string(),
                    left: 1,
                    total: 1,
                    stalled: true,
                    answer_lost: false,
                    starved_until: None,
                    late_output: None,
                });
            }
            Behaviour::Starved(after) => {
                self.active.push(Run {
                    call,
                    name: name.to_string(),
                    args,
                    caller: caller.to_string(),
                    left: 1,
                    total: 1,
                    stalled: false,
                    answer_lost: false,
                    starved_until: Some(std::time::Instant::now() + after),
                    late_output: None,
                });
            }
            Behaviour::RestartDaemon => {
                self.restart();
                self.finish(call, Outcome::Failed, &[], "-4: the service restarted");
            }
            Behaviour::Answer if name == names::SLOTS_ACCEPT => self.accept(call, &args),
            Behaviour::Answer if name == names::SLOTS_INSTALL_FILE => {
                self.install_start(call, caller, device, &args);
            }
            behaviour @ (Behaviour::Answer | Behaviour::Slow(_) | Behaviour::AnswerLost) => {
                // One tick, or as many as the test asked this run to take (it says how far it is on
                // each one).
                let total = match behaviour {
                    Behaviour::Slow(ticks) => ticks.max(1),
                    _ => 1,
                };
                self.active.push(Run {
                    call,
                    name: name.to_string(),
                    args,
                    caller: caller.to_string(),
                    left: total,
                    total,
                    stalled: false,
                    answer_lost: behaviour == Behaviour::AnswerLost,
                    starved_until: None,
                    late_output: None,
                });
            }
        }
    }

    /// `system.slots.accept <size>`: checks there is room for a bundle of `size` bytes. Nothing
    /// is written: the sender pushes the file next.
    fn accept(&mut self, call: u64, args: &[u8]) {
        if self.install.is_some() {
            self.finish_status(call, &Status::new(code::BUSY, "an install is running"));
            return;
        }
        let size = match words(args)
            .first()
            .and_then(|word| word.parse::<u64>().ok())
        {
            Some(size) => size,
            None => {
                self.finish_status(
                    call,
                    &Status::new(code::INVALID_ARGUMENT, "accept takes the bundle's size"),
                );
                return;
            }
        };
        let checked = lock(&self.shared.model).slots.check_install_start(size);
        match checked {
            Ok(()) => self.finish(call, Outcome::Succeeded, &[], ""),
            Err(status) => {
                lock(&self.shared.model)
                    .slots
                    .error
                    .clone_from(&status.message);
                self.finish_status(call, &status);
            }
        }
    }

    /// `system.slots.install_file <name> <pin> <keep_old>` on device `device`: starts the long job that
    /// installs the bundle pushed into that device's inbox as `<name>`. A name not there is refused
    /// NOT_FOUND, the way lemnosd refuses a start with no pushed file.
    fn install_start(&mut self, call: u64, caller: &str, device: &str, args: &[u8]) {
        if self.install.is_some() {
            self.finish_status(call, &Status::new(code::BUSY, "an install is running"));
            return;
        }
        let parsed = (|| -> Result<(String, bool, bool), Status> {
            let found = words(args);
            let name = found.first().cloned().unwrap_or_default();
            if !names::valid_name(&name) {
                return Err(Status::new(
                    code::INVALID_ARGUMENT,
                    format!("{name:?} is not one file name"),
                ));
            }
            Ok((name, flag(&found, 1)?, flag(&found, 2)?))
        })();
        let (name, pin, keep_old) = match parsed {
            Ok(parsed) => parsed,
            Err(status) => {
                self.finish_status(call, &status);
                return;
            }
        };
        let size = {
            let committed = lock_shelf(&self.board);
            committed
                .get(&pushed(device, &name))
                .map(|bytes| bytes.len() as u64)
        };
        let Some(size) = size else {
            self.finish_status(
                call,
                &Status::new(code::NOT_FOUND, "the job could not be started"),
            );
            return;
        };
        let checked = {
            let mut model = lock(&self.shared.model);
            model
                .slots
                .check_install_start(size)
                .map(|()| model.slots.staging())
        };
        match checked {
            Ok(()) => {
                self.install = Some(Install {
                    caller: caller.to_owned(),
                    call,
                    device: device.to_owned(),
                    name,
                    size,
                    done: 0,
                    pin,
                    keep_old,
                });
            }
            Err(status) => {
                lock(&self.shared.model)
                    .slots
                    .error
                    .clone_from(&status.message);
                self.finish_status(call, &status);
            }
        }
    }

    /// The install job's last step: verify and unpack the file, install it or say why not. The
    /// file goes whatever the outcome.
    fn complete_install(&mut self) {
        let Some(install) = self.install.take() else {
            return;
        };
        let bytes = lock_shelf(&self.board).remove(&pushed(&install.device, &install.name));
        let result = {
            let mut model = lock(&self.shared.model);
            let outcome = match bytes {
                None => Err(Status::new(
                    code::IO,
                    "the pushed file went away mid-install",
                )),
                Some(bytes) => {
                    let trusted = model.slots.trusted.clone();
                    let board = model.slots.board.clone();
                    bundle::verify(&bytes, &trusted, &board).and_then(|verified| {
                        model.slots.check_signed(&verified.signed)?;
                        model
                            .slots
                            .install_done(new_slot(verified), install.pin, install.keep_old)
                    })
                }
            };
            if let Err(status) = &outcome {
                model.slots.state = State::Error;
                model.slots.error.clone_from(&status.message);
            }
            model.slots.note_install(&outcome);
            outcome
        };
        match result {
            Ok(id) => self.finish(install.call, Outcome::Succeeded, id.as_bytes(), ""),
            Err(status) => self.finish_status(install.call, &status),
        }
    }

    /// Cancelling: an install job removes its file and changes nothing else; a timed run changed
    /// nothing. Orion only sends a cancel from the run's own starter.
    fn cancel(&mut self, call: u64) {
        if self
            .install
            .as_ref()
            .is_some_and(|install| install.call == call)
        {
            if let Some(install) = self.install.take() {
                lock_shelf(&self.board).remove(&pushed(&install.device, &install.name));
            }
            lock(&self.shared.model).slots.cancelled();
            self.finish(
                call,
                Outcome::Cancelled,
                &[],
                "cancelled before the slot was written",
            );
        } else if let Some(index) = self.active.iter().position(|run| run.call == call) {
            self.active.remove(index);
            self.finish(
                call,
                Outcome::Cancelled,
                &[],
                "cancelled before any change was made",
            );
        }
    }

    /// A service restart: every running job is lost. An install cut short is recorded, and the
    /// incoming directory is cleared as the driver does when it starts.
    fn restart(&mut self) {
        let mut lost = Vec::new();
        if let Some(install) = self.install.take() {
            lock(&self.shared.model).slots.interrupted();
            lost.push(install.call);
        }
        lost.extend(self.active.drain(..).map(|run| run.call));
        clear_incoming(&self.board);
        lock(&self.shared.model).slots.daemon_restarted();
        for call in lost {
            self.finish(
                call,
                Outcome::Failed,
                &[],
                "-4: the service restarted before this finished",
            );
        }
        lock(&self.shared.model).log("the service restarted");
    }

    /// Makes the hello topics say what the hello facts say now. A value that changed is published
    /// as it changes. A fact that went away is withdrawn on this session: its topic is taken back,
    /// so the document no longer carries it. A fact that appeared cannot be declared on a session
    /// that is already published, so the node asks to be published again on a new session, where
    /// every fact is said again.
    fn sync_hello(&mut self) {
        let wanted = lock(&self.shared.hello).facts();
        if wanted
            .iter()
            .any(|(name, _)| !self.hello.iter().any(|topic| topic.name == *name))
        {
            self.reopen = true;
            return;
        }
        let mut kept = Vec::with_capacity(self.hello.len());
        for topic in self.hello.drain(..) {
            if wanted.iter().any(|(name, _)| *name == topic.name) {
                kept.push(topic);
            } else {
                // The fact is gone: the topic is withdrawn, and the document drops it.
                let _ = topic.publisher.withdraw();
            }
        }
        self.hello = kept;
        let now = self.now();
        for (name, value) in wanted {
            if let Some(topic) = self.hello.iter_mut().find(|topic| topic.name == name)
                && topic.value != value
            {
                let _ = topic.publisher.publish(FieldId(0), now, value.as_bytes());
                topic.value = value;
            }
        }
    }

    fn tick(&mut self) {
        if self.shared.restart.swap(false, Ordering::SeqCst) {
            self.restart();
        }
        // With `slot_follow_boot`, the running slot is what the board booted: `version.slot` follows
        // the model's running slot, as a boot writes it (a confirm changes the default, not this). A
        // node whose hello publishes no slot fact (an empty `slot`) keeps publishing none.
        let running = lock(&self.shared.model).slots.active.clone();
        if let Some(running) = running.filter(|_| self.shared.follow_boot.load(Ordering::SeqCst)) {
            let mut hello = lock(&self.shared.hello);
            if !hello.slot.is_empty() {
                hello.slot = running;
            }
        }
        self.apply_lease_drops();
        if self.live {
            self.sync_hello();
        }
        let (readings, lines) = {
            let mut model = lock(&self.shared.model);
            model.ticks += 1;
            model.slots.evaluate();
            (model.readings(), model.take_new_logs())
        };
        let now = self.now();
        if let Some(devices) = self.devices.as_mut() {
            devices.tick(&self._orion, now);
        }
        if let Some(readings_topic) = self.readings.as_mut() {
            let _ = readings_topic.publish(FieldId(0), now, &readings.temperature_c.to_le_bytes());
            let _ = readings_topic.publish(FieldId(1), now, &readings.input_v.to_le_bytes());
            let _ = readings_topic.publish(FieldId(2), now, &readings.fan_rpm.to_le_bytes());
        }
        self.publish_clock(now);
        for line in lines {
            let mut text = line;
            text.truncate(256);
            let _ = self.logs.publish(FieldId(0), now, text.as_bytes());
        }

        // The install job moves over the bundle bytes, and finishes when they are all done.
        let mut finished_install = false;
        let held = self.shared.hold_installs.load(Ordering::SeqCst);
        if let Some(install) = self.install.as_mut().filter(|_| !held) {
            install.done = (install.done + INSTALL_STEP).min(install.size);
            let percent = (install.done * 100)
                .checked_div(install.size)
                .unwrap_or(100) as u8;
            let message = format!("{}/{} bytes", install.done, install.size);
            if let Some(registration) = requests(&mut self.devices) {
                let _ = registration.progress(install.call, percent, &message, &[]);
            }
            finished_install = install.done == install.size;
        }
        if finished_install {
            self.complete_install();
        }

        // A starved run is ended by lemnosd once its time has passed, with nothing done.
        let now_instant = std::time::Instant::now();
        let mut starved = Vec::new();
        self.active.retain(|run| match run.starved_until {
            Some(until) if now_instant >= until => {
                starved.push((run.call, run.late_output.clone()));
                false
            }
            _ => true,
        });
        for (call, late) in starved {
            match late {
                Some(output) => self.finish(call, Outcome::Succeeded, &output, ""),
                None => self.finish_status(
                    call,
                    &Status::new(code::TIMED_OUT, crate::script::STARVED_WORDS),
                ),
            }
        }
        let mut done = Vec::new();
        for (index, run) in self.active.iter_mut().enumerate() {
            if run.stalled || run.starved_until.is_some() {
                continue;
            }
            run.left = run.left.saturating_sub(1);
            if run.left == 0 {
                done.push(index);
            } else {
                let percent = (u64::from(run.total - run.left) * 100 / u64::from(run.total)) as u8;
                let message = format!("{} {}/{}", run.name, run.total - run.left, run.total);
                if let Some(registration) = requests(&mut self.devices) {
                    let _ = registration.progress(run.call, percent, &message, &[]);
                }
            }
        }
        for index in done.into_iter().rev() {
            let run = self.active.remove(index);
            let outcome = {
                let mut model = lock(&self.shared.model);
                apply(&mut model, &run.name, &run.args, &run.caller)
            };
            match outcome {
                // It took effect; node logic ended it before its answer came.
                _ if run.answer_lost => {
                    self.finish(run.call, Outcome::Failed, &[], crate::script::PROVIDER_GONE);
                }
                Ok(output) => self.finish(run.call, Outcome::Succeeded, &output, ""),
                Err(status) => self.finish_status(run.call, &status),
            }
        }
    }
}

/// Whether `name` is a device action of this node (`lemnos.<device>.<verb>`).
fn is_device_call(name: &str) -> bool {
    crate::bridge::split(name).is_some()
}

/// The path a bundle pushed into device `device`'s inbox is kept at on the shelf.
fn pushed(device: &str, name: &str) -> String {
    format!("{}{name}", names::inbox(device))
}

fn lock_shelf(board: &Board) -> MutexGuard<'_, std::collections::BTreeMap<String, Vec<u8>>> {
    lock(&board.shelf().committed)
}

/// Removes every file the bridge keeps in a device inbox (the driver clears them when it starts).
fn clear_incoming(board: &Board) {
    lock_shelf(board).retain(|path, _| !path.starts_with(names::SINK_PREFIX));
}

/// The ending a Lemnos status gives a run, with the status's code (Lemnos M39, calls.rs
/// `ending_of_status`): Cancelled with 125; the refused statuses are Rejected with their code;
/// every other status ran and failed, and is Failed with code zero.
fn ending_for(code_value: i32) -> (Outcome, u32) {
    const REFUSED: [i32; 8] = [
        code::NOT_PERMITTED,
        code::NOT_FOUND,
        code::AGAIN,
        code::BUSY,
        code::NO_DEVICE,
        code::INVALID_ARGUMENT,
        code::NOT_SUPPORTED,
        code::BUFFER_TOO_SMALL,
    ];
    match code_value {
        0 => (Outcome::Succeeded, 0),
        code::CANCELLED => (Outcome::Cancelled, code::CANCELLED.unsigned_abs()),
        // board: Lemnos 6716ee04 service/orion/src/calls.rs:295 (`TIMED_OUT` is `TimedOut`, code 110)
        code::TIMED_OUT => (Outcome::TimedOut, code::TIMED_OUT.unsigned_abs()),
        refused if REFUSED.contains(&refused) => (Outcome::Rejected, refused.unsigned_abs()),
        _ => (Outcome::Failed, 0),
    }
}

/// The words of an argument: UTF-8, separated by whitespace.
fn words(args: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(args)
        .split_whitespace()
        .map(str::to_owned)
        .collect()
}

/// The bool at `index`, as Lemnos's text encoding reads one: true/on/1 or false/off/0.
fn flag(words: &[String], index: usize) -> Result<bool, Status> {
    match words.get(index).map(String::as_str) {
        Some("true" | "on" | "1") => Ok(true),
        Some("false" | "off" | "0") => Ok(false),
        Some(other) => Err(Status::new(
            code::INVALID_ARGUMENT,
            format!("{other:?} is not a bool"),
        )),
        None => Err(Status::new(code::INVALID_ARGUMENT, "a value is missing")),
    }
}

/// The word at `index`, or a refusal naming what it should be.
fn word(words: &[String], index: usize, what: &str) -> Result<String, Status> {
    words
        .get(index)
        .cloned()
        .ok_or_else(|| Status::new(code::INVALID_ARGUMENT, format!("missing {what}")))
}

fn slot_id(words: &[String]) -> Result<String, Status> {
    let id = word(words, 0, "a slot id")?;
    if valid_id(&id) {
        Ok(id)
    } else {
        Err(Status::new(
            code::INVALID_ARGUMENT,
            format!("{id:?} is not a slot id"),
        ))
    }
}

fn new_slot(verified: bundle::Verified) -> NewSlot {
    NewSlot {
        id: verified.id,
        product: verified.product,
        board: verified.board,
        version: verified.version,
        variant: verified.variant,
        kernel: verified.kernel,
        display_name: verified.display_name,
        size: verified.size,
        verity: verified.verity,
        signed: verified.signed,
    }
}

/// The largest reply a method with an out buffer can give (Lemnos M8a: 60 KiB).
const LIST_LIMIT: usize = 60 * 1024;

/// Applies a finished timed run to the board. Its output goes back to the caller.
fn apply(model: &mut Model, name: &str, args: &[u8], caller: &str) -> Result<Vec<u8>, Status> {
    let nothing = Vec::new();
    let found = words(args);
    match name {
        // A reply over the bridge's bound is refused, never sent in part: BUFFER_TOO_SMALL with the words
        // the pinned wire gives (board: Lemnos 6716ee04 engine/wire/src/text.rs:298-308, `too_small`, and
        // service/orion/src/calls.rs:1073-1080, `refused_reply`).
        names::SLOTS_LIST => {
            let listing = model.slots.list_json();
            if listing.len() > LIST_LIMIT {
                Err(Status::new(
                    code::BUFFER_TOO_SMALL,
                    "the reply is larger than 61440 bytes, the most a frame carries",
                ))
            } else {
                Ok(listing.into_bytes())
            }
        }
        names::SLOTS_SET_DEFAULT => model
            .slots
            .set_default(&slot_id(&found)?, flag(&found, 1).unwrap_or(false))
            .map(|()| nothing),
        names::SLOTS_TRIAL => model
            .slots
            .trial(
                &slot_id(&found)?,
                flag(&found, 1)?,
                flag(&found, 2)?,
                flag(&found, 3)?,
            )
            .map(|()| nothing),
        names::SLOTS_CONFIRM => model.slots.confirm(caller).map(|()| nothing),
        names::SLOTS_INFO => Ok(model.slots.info_json().into_bytes()),
        names::SLOTS_BOOTS => Ok(model.slots.boots_text().into_bytes()),
        names::SLOTS_REMOVE => model.slots.remove(&slot_id(&found)?).map(|()| nothing),
        names::SLOTS_PIN => model
            .slots
            .pin(&slot_id(&found)?, flag(&found, 1)?)
            .map(|()| nothing),
        names::SLOTS_SET_KEEP => {
            let keep: u32 = word(&found, 0, "keep")?
                .parse()
                .map_err(|_| Status::new(code::INVALID_ARGUMENT, "keep is not a number"))?;
            model.slots.set_keep(keep);
            Ok(nothing)
        }
        names::REBOOT => {
            // The next boot's entry says who asked (Lemnos: `requested` is `by:<caller>`).
            model.slots.requested_by = Some(caller.to_string());
            model.slots.reboot();
            Ok(model.status_text().into_bytes())
        }
        names::REBOOT_TO => {
            // The board's declared way back is `rpiboot`; any other target is refused before anything restarts.
            let target = word(&found, 0, "target").unwrap_or_default();
            if target != "rpiboot" {
                return Err(Status::new(
                    code::INVALID_ARGUMENT,
                    format!("the way back this board declares is rpiboot, not {target:?}"),
                ));
            }
            model.slots.requested_by = Some(caller.to_string());
            model.slots.reboot();
            Ok(model.status_text().into_bytes())
        }
        other => Err(Status::new(
            code::NOT_FOUND,
            format!("no simulated action {other}"),
        )),
    }
}

/// The loopback link: accepts connections and carries each one to the comm core, with the
/// fault queued for it, if any.
fn proxy(listener: &TcpListener, upstream: SocketAddr, shared: &Shared) {
    // A blocking accept: the node's drop connects once to wake it after setting `stop`. Polling
    // every 5 ms woke this thread 200 times a second for the node's whole life.
    while !shared.stop.load(Ordering::SeqCst) {
        match listener.accept() {
            Ok((client, _)) => {
                if shared.stop.load(Ordering::SeqCst) {
                    break;
                }
                let fault = lock(&shared.script).take_link();
                if let Ok(server) = TcpStream::connect(upstream) {
                    splice(client, server, fault, shared.answer_late.clone());
                }
            }
            Err(_) => thread::sleep(Duration::from_millis(5)),
        }
    }
}

/// Carries bytes both ways until one side closes, or until the fault cuts the link.
fn splice(
    client: TcpStream,
    server: TcpStream,
    fault: Option<LinkFault>,
    late: Arc<Mutex<Option<Duration>>>,
) {
    let pause = match fault {
        Some(LinkFault::Stall { pause }) => pause,
        _ => Duration::ZERO,
    };
    let limit = match fault {
        Some(LinkFault::Drop { after_bytes }) => Some(after_bytes),
        _ => None,
    };
    let (Ok(mut client_in), Ok(mut server_out)) = (client.try_clone(), server.try_clone()) else {
        return;
    };
    let (Ok(client_cut), Ok(server_cut)) = (client.try_clone(), server.try_clone()) else {
        return;
    };
    let (Ok(mut server_in), Ok(mut client_out)) = (server.try_clone(), client.try_clone()) else {
        return;
    };
    thread::spawn(move || {
        thread::sleep(pause);
        let cut = limit.map(|_| (client_cut, server_cut));
        forward(&mut client_in, &mut server_out, limit, cut.as_ref(), None);
    });
    thread::spawn(move || {
        thread::sleep(pause);
        forward(&mut server_in, &mut client_out, None, None, Some(&late));
    });
}

/// Copies from `from` to `to`. With a limit, stops after that many bytes and cuts both
/// sides, as a link that drops mid-transfer would.
fn forward(
    from: &mut TcpStream,
    to: &mut TcpStream,
    limit: Option<u64>,
    cut: Option<&(TcpStream, TcpStream)>,
    late: Option<&Mutex<Option<Duration>>>,
) {
    let mut buffer = [0_u8; 16 * 1024];
    let mut sent: u64 = 0;
    loop {
        let read = match from.read(&mut buffer) {
            Ok(0) | Err(_) => break,
            Ok(read) => read,
        };
        let chunk = &buffer[..read];
        // A late answer: these bytes, and the ones queued behind them, wait out the pause.
        if let Some(pause) = late.and_then(|late| lock(late).take()) {
            thread::sleep(pause);
        }
        if let (Some(limit), Some((client, server))) = (limit, cut) {
            let room = limit.saturating_sub(sent);
            if (chunk.len() as u64) > room {
                let room = usize::try_from(room).unwrap_or(0);
                let _ = to.write_all(&chunk[..room]);
                let _ = client.shutdown(Shutdown::Both);
                let _ = server.shutdown(Shutdown::Both);
                return;
            }
        }
        if to.write_all(chunk).is_err() {
            break;
        }
        sent += read as u64;
    }
    let _ = to.shutdown(Shutdown::Write);
}

#[cfg(test)]
mod tick_tests {
    use super::{TICK, next_tick};
    use std::time::{Duration, Instant};

    #[test]
    fn ticks_keep_their_cadence_when_woken_late() {
        let t0 = Instant::now();
        // Woken 0.9 ms late, as under load: the next tick still counts from t0 + 20 ms, so 50 ticks take 1 s.
        let mut last = t0;
        for n in 1..=50u32 {
            last = next_tick(last, t0 + TICK * n + Duration::from_micros(900));
        }
        assert_eq!(last, t0 + Duration::from_secs(1));
        // A stall longer than a tick starts afresh, no burst of missed ticks.
        let woke = t0 + TICK * 4;
        assert_eq!(next_tick(t0, woke), woke);
    }
}
