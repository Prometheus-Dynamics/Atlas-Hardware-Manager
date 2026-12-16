//! The board page's work (F4): one board's readings, hardware, logs, actions and slots, read
//! through its Orion node's session and published as the topic `board:<id>`.
//!
//! A page that opens calls `board.open`, which starts a reader for that board, and calls it
//! again every few seconds while it is shown; the reader stops by itself once nobody has asked
//! for a while, so a page that went away without saying so leaves nothing running. The reader
//! never blocks a call: every call here returns once the board answered or refused, and the
//! state it changed arrives with the next publish.
//!
//! Everything goes through the libraries: `atlas-topics` (readings, hardware, logs),
//! `atlas-actions` (what the board offers to run, read from its resource list and its devices'
//! descriptions), `atlas-board-slots` (slots, installs, trials).
//! What a library does not have is not made up here: the page says it is not in this build.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt::Write as _;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use atlas_actions::{
    Action, ActionError, BoardActions, Reported as ActionReported, Restart, Route, follow_restart,
    restart_in_doubt,
};
use atlas_board_data::{BoardData, EntryKind};
use atlas_board_slots::{
    BoardSlots, Follower, InstallRequest, SlotError, SlotInstalls, Source, TrialStart,
};
use atlas_jobs::JobId;
use atlas_session::lemnos::actions::REBOOT_REBOOT as REBOOT_ACTION;
use atlas_session::{Handle, Presence, SessionError, lemnos};
use atlas_slots::{Resolution, SlotList, Stage, TrialLast};
use atlas_topics::description::DescriptionState;
use atlas_topics::{Connection, Hardware, Reported, Scalar, Snapshot};
use atlas_types::{CapabilityKind, CapabilitySet, DeviceKey, LinkId, Reading as Granted};
use orion::actions::{ActionCall, Outcome, Target as OrionTarget};
use orion::node::{Nt4ConfigNow, Nt4ConfigUpdate};
use orion::{Address, ClientError, Error as OrionError};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::{Notify, watch};

use crate::call::{CallError, CallResult, args};
use crate::core::{Core, Mode, now_ms};

/// How often an open board publishes a full metadata/slots/logs view.
const READ_EVERY: Duration = Duration::from_secs(1);
/// How often an open real board publishes fast live IMU + sensor telemetry (30 Hz) between full reads,
/// while it has no orientation topic to follow.
const READ_FAST: Duration = Duration::from_millis(33);
/// The fast topic of a board whose orientation is followed: published as each orientation sample
/// comes (`Hardware::watch_sample_times`), so the 3D view lags the board by the link and a read, not by a
/// read timer on top of the board's own rate (the user, 2026-12-05: "super laggy"; a 33 ms timer on a
/// 30 Hz source measured 39 ms between publishes, Raze #2 round 9). With no sample for this long it
/// is published anyway, so the other numbers on it stay live.
const PUSH_QUIET: Duration = Duration::from_millis(250);
/// The next read while a read says topics' first samples are due (`Snapshot::first_samples_due`):
/// a board just opened shows its readings as they arrive, not a whole [`READ_EVERY`] later.
const READ_SOON: Duration = Duration::from_millis(100);
/// A reader with nobody asking for this long stops.
const KEEP_FOR: Duration = Duration::from_secs(12);
/// Samples kept per reading: the last minute at one read a second.
const HISTORY: usize = 60;
/// Log lines sent to the page, newest first.
const LOG_LINES: usize = 120;

/// The topic one board's page reads.
#[must_use]
pub fn topic(id: &str) -> String {
    format!("board:{id}")
}

/// The high-rate live telemetry topic (20 Hz IMU + scalars) that feeds WebGL & Canvas charts
/// without forcing full-page reactive DOM updates.
#[must_use]
pub fn fast_topic(id: &str) -> String {
    format!("board_fast:{id}")
}

/// Asks the person for a file. The window opens the system's file dialog; a build without a
/// window (the UI bridge) answers with the file the simulated world queued, or with none.
pub trait Picker: Send + Sync {
    /// The chosen file, or `None` when the person chose nothing.
    fn pick(&self, title: &str, extensions: &[&str]) -> Option<PathBuf>;

    /// Whether this picker opens a real native OS dialog (vs headless test queue).
    fn has_native_dialog(&self) -> bool {
        false
    }

    /// Opens a native OS Save File dialog with a suggested filename, returning `None` if cancelled.
    fn pick_save(
        &self,
        _title: &str,
        _suggested_name: &str,
        _extensions: &[&str],
    ) -> Option<PathBuf> {
        None
    }
}

/// The last thing an action or a slot call said, shown on the page until the next one.
#[derive(Clone, Debug)]
struct Said {
    what: String,
    ok: bool,
    words: String,
    at_ms: u64,
}

/// One install the page follows.
#[derive(Clone, Debug)]
struct Following {
    job: JobId,
    file: String,
    /// The image, so an install refused for another product can be sent again asking to keep the data.
    path: PathBuf,
}

/// How far one board's reader has got. A read numbered after a moment began after it (see
/// [`read_after`]).
#[derive(Clone, Copy, Debug, Default)]
struct Reads {
    /// The read it is on.
    started: u64,
    /// The last read it published.
    published: u64,
    /// The last read that read the slots while the board answered (or found it has none to read).
    slots: u64,
    /// Whether the last published read holds the board's answer: no Orion reach to read, or the
    /// board found and answering, with its readings' first samples in.
    answered: bool,
    /// Whether the last slots read found a trial's restart still to come: the board says
    /// `rebooting` (a trial was asked and is not resolved) and is not running the trial yet.
    restarting: bool,
}

/// One open board.
struct Open {
    asked: Instant,
    dirty: Arc<Notify>,
    reads: Arc<watch::Sender<Reads>>,
    said: Option<Said>,
    install: Option<Following>,
}

/// Per-board NT4 bridge settings and live telemetry (backed by Orion protocol level 12
/// `nt4_config` / `set_nt4_config` / `reset_nt4_config`, and simulated in `Mode::Sim`).
#[derive(Clone, Debug, Serialize)]
struct Nt4Config {
    mode: String,
    server: Option<String>,
    connected_server: Option<String>,
    listen: Option<String>,
    name: String,
    period_ms: u32,
    max_payload: u32,
    publish: Vec<String>,
    accept: Vec<String>,
    connected: bool,
    overridden: bool,
    sent: u64,
    taken: u64,
    expired: u64,
    refused: u64,
    status: String,
    supported: bool,
}

impl Nt4Config {
    fn from_orion(now: Nt4ConfigNow) -> Self {
        let is_server = now.mode == "server";
        let is_client = now.mode == "client";
        let server_val = (!now.server.trim().is_empty()).then_some(now.server.clone());
        let connected_server = if is_client && now.connected {
            // An older node only identifies its peer when the configured endpoint is a literal socket.
            (!now.connected_server.is_empty())
                .then_some(now.connected_server)
                .or_else(|| {
                    now.server
                        .parse::<std::net::SocketAddr>()
                        .ok()
                        .map(|at| at.to_string())
                })
        } else {
            None
        };
        let status = match now.mode.as_str() {
            "off" => "off".to_owned(),
            "server" => format!("listening ({})", now.server),
            "client" if now.connected => "connected".to_owned(),
            "client" => format!("connecting to {}", now.server),
            other => other.to_owned(),
        };
        Self {
            mode: now.mode,
            server: if is_client { server_val.clone() } else { None },
            connected_server,
            listen: if is_server { server_val } else { None },
            name: now.name,
            period_ms: now.period_ms,
            max_payload: now.max_payload,
            publish: now.publish,
            accept: now.accept,
            connected: now.connected,
            overridden: now.overridden,
            sent: now.sent,
            taken: now.taken,
            expired: now.expired,
            refused: now.refused,
            status,
            supported: true,
        }
    }

    /// A simulated board's NT4 settings until they are set: no server.
    fn sim(board_name: &str) -> Self {
        Self {
            mode: "off".to_owned(),
            server: None,
            connected_server: None,
            listen: None,
            name: board_name.to_owned(),
            period_ms: 20,
            max_payload: 65_536,
            publish: vec!["lemnos.*".to_owned(), "styx.*".to_owned()],
            accept: vec!["robot.*".to_owned()],
            connected: false,
            overridden: false,
            sent: 0,
            taken: 0,
            expired: 0,
            refused: 0,
            status: "no NT4 server set".to_owned(),
            supported: true,
        }
    }
}

/// Orion takes a whole configuration. Merge each change with the current settings,
/// never with the peer the client happens to have found for a team.
#[derive(Deserialize)]
struct Nt4Patch {
    #[serde(default)]
    off: bool,
    team: Option<u32>,
    server: Option<String>,
    name: Option<String>,
    period_ms: Option<u32>,
    max_payload: Option<u32>,
    publish: Option<Vec<String>>,
    accept: Option<Vec<String>>,
}

impl Nt4Patch {
    fn selector(&self) -> Result<Option<String>, CallError> {
        let explicit = self
            .server
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let team = self.team.unwrap_or(0);
        if self.off && (explicit.is_some() || team != 0) {
            return Err(CallError(
                "`off` switches client mode off: it does not go with a server or team".into(),
            ));
        }
        match (explicit, team) {
            (Some(server), _) => Ok(Some(server.to_owned())),
            (None, 0) => Ok(None),
            (None, 1..=25599) => Ok(Some(format!("team/{team}"))),
            _ => Err(CallError(format!(
                "team {team} is not a team number (1 to 25599)"
            ))),
        }
    }

    fn apply(&self, cfg: &mut Nt4Config, selector: Option<String>) {
        if self.off {
            cfg.server = None;
        } else if selector.is_some() {
            cfg.server = selector;
        }
        if let Some(name) = self
            .name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            cfg.name = name.to_owned();
        }
        if let Some(period) = self.period_ms.filter(|&n| n != 0) {
            cfg.period_ms = period;
        }
        if let Some(payload) = self.max_payload.filter(|&n| n != 0) {
            cfg.max_payload = payload;
        }
        if let Some(rules) = &self.publish {
            cfg.publish.clone_from(rules);
        }
        if let Some(rules) = &self.accept {
            cfg.accept.clone_from(rules);
        }
    }
}

/// The board, when its helios-api offers `call` over Orion (its `helios-*` resource): then the call goes
/// there as it is, and the board's answer or words are the call's (see `crate::helios`). `None` for a
/// node without it, which is reached by Orion's own features instead.
async fn by_helios(core: &Core, target: &Target, id: &str, call: &str) -> Option<Handle> {
    let handle = connected(core, target).ok()?;
    let offers = crate::helios::offers(&handle, id).await.ok()?;
    offers
        .iter()
        .any(|offered| offered == call)
        .then_some(handle)
}

/// The state the board pages share. Held by the core.
pub struct Boards {
    open: Mutex<BTreeMap<String, Open>>,
    installs: tokio::sync::OnceCell<Option<Arc<SlotInstalls>>>,
    follower: Option<Arc<Follower>>,
    picker: Mutex<Option<Arc<dyn Picker>>>,
    /// One hardware reader per node address, kept for the app's life: it holds the node's
    /// subscriptions and its log ring, so a page that is opened again still has the lines.
    hardware: Mutex<BTreeMap<String, Arc<Hardware>>>,
    /// The version of each board's default slot, as last read: the device list's Default column.
    defaults: Mutex<BTreeMap<String, String>>,
    /// Per-board NT4 configuration cache (live in `Mode::Sim`, fallback when offline).
    nt4: Mutex<BTreeMap<String, Nt4Config>>,
    /// Per-board simulated hostname overrides (used only in `Mode::Sim`).
    sim_hostnames: Mutex<BTreeMap<String, String>>,
    /// Last applied RGBW pixel buffer per board (synced into `board.ring`).
    ring_pixels: Mutex<BTreeMap<String, Vec<[u8; 4]>>>,
    /// Ephemeral local loopback MJPEG proxy port (`127.0.0.1:<port>`), lazily bound on first stream.
    mjpeg_port: tokio::sync::OnceCell<u16>,
    mjpeg_stop: Arc<std::sync::atomic::AtomicBool>,
    mjpeg_stats: crate::mjpeg::StreamStatsMap,
}

impl Drop for Boards {
    fn drop(&mut self) {
        self.mjpeg_stop
            .store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

impl std::fmt::Debug for Boards {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Boards").finish_non_exhaustive()
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|error| error.into_inner())
}

impl Boards {
    #[must_use]
    pub fn new(data_dir: Option<&std::path::Path>) -> Self {
        Self {
            open: Mutex::new(BTreeMap::new()),
            installs: tokio::sync::OnceCell::new(),
            follower: data_dir.map(|dir| Arc::new(Follower::open(dir))),
            picker: Mutex::new(None),
            hardware: Mutex::new(BTreeMap::new()),
            defaults: Mutex::new(BTreeMap::new()),
            nt4: Mutex::new(BTreeMap::new()),
            sim_hostnames: Mutex::new(BTreeMap::new()),
            ring_pixels: Mutex::new(BTreeMap::new()),
            mjpeg_port: tokio::sync::OnceCell::new(),
            mjpeg_stop: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            mjpeg_stats: crate::mjpeg::StreamStatsMap::default(),
        }
    }

    pub(crate) fn mjpeg_stats(&self) -> &crate::mjpeg::StreamStatsMap {
        &self.mjpeg_stats
    }

    pub(crate) async fn ensure_mjpeg_port(&self, core: &Core) -> Result<u16, String> {
        let port = self
            .mjpeg_port
            .get_or_try_init(|| {
                let core_clone = core.clone();
                let stop = Arc::clone(&self.mjpeg_stop);
                async move { crate::mjpeg::spawn_listener(core_clone, stop).await }
            })
            .await?;
        Ok(*port)
    }

    pub fn set_picker(&self, picker: Arc<dyn Picker>) {
        *lock(&self.picker) = Some(picker);
    }

    /// What asks the person for a file, when the app has a way to.
    #[must_use]
    pub fn picker(&self) -> Option<Arc<dyn Picker>> {
        lock(&self.picker).clone()
    }

    /// The default slot's version of each board whose slots were read.
    #[must_use]
    pub fn defaults(&self) -> BTreeMap<String, String> {
        lock(&self.defaults).clone()
    }

    /// Wakes every open board reader immediately (e.g. after `scan.now` or a board reboot).
    pub fn wake_all(&self) {
        let open = lock(&self.open);
        for entry in open.values() {
            entry.dirty.notify_one();
        }
    }
}

/// What the page needs to reach one board.
pub(crate) struct Target {
    id: String,
    key: DeviceKey,
    pub(crate) address: String,
    link: LinkId,
    family: String,
    capabilities: CapabilitySet,
    /// The resource of a device a host serves (a microcontroller on the app's local server): the page reads
    /// that resource, never the host node ([`atlas_board::hosted`]).
    hosted: Option<String>,
}

pub(crate) fn target(core: &Core, id: &str) -> Result<Target, CallError> {
    let key =
        DeviceKey::parse(id).ok_or_else(|| CallError(format!("`{id}` is not a device key")))?;
    core.with_inventory(|inventory| {
        let record = inventory
            .get(&key)
            .ok_or_else(|| CallError(format!("no device {id}")))?;
        Ok(Target {
            id: id.to_owned(),
            key: record.key.clone(),
            // A hosted device's address names its resource after the host's: the session is the host's.
            address: atlas_board::hosted::host_of(&record.identity.address).to_owned(),
            link: record.identity.link.clone(),
            family: record
                .key
                .family()
                .map(|family| family.as_str().to_owned())
                .unwrap_or_default(),
            capabilities: record.capabilities.clone(),
            hosted: record
                .identity
                .attributes
                .get(atlas_board::hosted::RESOURCE)
                .cloned(),
        })
    })
}

/// Friendly hostname/name fallback for a board target.
fn board_display_name(core: &Core, target: &Target) -> String {
    core.with_inventory(|inv| {
        inv.get(&target.key).and_then(|rec| {
            rec.label
                .clone()
                .or_else(|| rec.identity.name.clone())
                .filter(|s| !s.trim().is_empty())
        })
    })
    .unwrap_or_else(|| target.id.clone())
}

/// The session the scan keeps with this board, when it is an Orion node the scan has reached.
/// Falls back across all recorded link addresses for multi-homed boards (e.g. USB + Ethernet),
/// preferring a live session over a stale disconnected handle after a reboot.
fn handle(core: &Core, target: &Target) -> Option<Handle> {
    let sessions = core.sessions()?;
    let mut candidates = Vec::new();
    if !target.address.is_empty() {
        candidates.push(target.address.clone());
    }
    let alt_addresses: Vec<String> = core.with_inventory(|inv| {
        inv.get(&target.key)
            .map(|rec| {
                rec.links
                    .iter()
                    .rev()
                    .map(|l| l.address.clone())
                    .filter(|addr| addr != &target.address && !addr.is_empty())
                    .collect()
            })
            .unwrap_or_default()
    });
    candidates.extend(alt_addresses);

    let mut fallback: Option<Handle> = None;
    for addr in &candidates {
        if let Some(h) = sessions.existing(addr) {
            if matches!(h.presence(), Presence::Found(_)) {
                return Some(h);
            }
            if fallback.is_none() {
                fallback = Some(h);
            }
        }
    }
    if fallback.is_some() {
        return fallback;
    }
    // If an online Orion board lost its session entry across a reboot/link flap, re-acquire it.
    for addr in &candidates {
        if addr.starts_with("orion")
            && let Ok(parsed) = addr.parse::<Address>()
            && let Some(h) = sessions.handle(&parsed)
        {
            return Some(h);
        }
    }
    None
}

pub(crate) fn connected(core: &Core, target: &Target) -> Result<Handle, CallError> {
    handle(core, target)
        .ok_or_else(|| CallError("this board is not reached through Orion now".to_owned()))
}

/// The open board's session's last calls, as `sim.session_calls` gives them to a test that failed:
/// each call's queue time and what it was behind, its answer time, and its busy retries, in ms.
#[cfg(feature = "sim")]
pub(crate) fn recent_calls(core: &Core, id: &str) -> CallResult {
    let handle = connected(core, &target(core, id)?)?;
    let ms = |d: std::time::Duration| u64::try_from(d.as_millis()).unwrap_or(u64::MAX);
    Ok(Value::Array(
        handle
            .recent_calls()
            .into_iter()
            .map(|call| {
                json!({
                    "queued_ms": ms(call.queued),
                    "behind": call.behind,
                    "answered_ms": call.answered.map(ms),
                    "busy_retries": call.busy_retries,
                })
            })
            .collect(),
    ))
}

fn slots_of(handle: Handle, target: &Target) -> BoardSlots {
    BoardSlots::for_capabilities(handle, target.family.clone(), &target.capabilities)
}

fn action_words(error: &ActionError) -> String {
    error
        .board_reason()
        .map_or_else(|| error.to_string(), str::to_owned)
}

fn slot_words(error: &SlotError) -> String {
    match error {
        SlotError::Board(error) => action_words(error),
        other => other.to_string(),
    }
}

// ----- what is published -----------------------------------------------------------------------

/// The samples of every reading of one board, by device and item.
#[derive(Default)]
struct History {
    series: BTreeMap<(String, String), VecDeque<f64>>,
}

impl History {
    fn note(&mut self, device: &str, item: &str, value: f64) -> Vec<f64> {
        let series = self
            .series
            .entry((device.to_owned(), item.to_owned()))
            .or_default();
        series.push_back(value);
        while series.len() > HISTORY {
            series.pop_front();
        }
        series.iter().copied().collect()
    }
}

fn reported<T: Clone + Into<Value>>(value: &Reported<T>) -> Value {
    value.get().cloned().map_or(Value::Null, Into::into)
}

/// Lightweight high-rate telemetry frame (IMU quaternion/accel/gyro/mag/euler + numeric scalars)
/// extracted directly from a live Orion `Snapshot` with zero extra RPCs.
/// Matches Lemnos `orientation/1` (`quaternion.{w,x,y,z}`, `roll`/`pitch`/`yaw` in rad or deg),
/// `imu` (`acceleration.{x,y,z}`, `angular_rate.{x,y,z}`), and `magnetometer` (`magnetic_field.{x,y,z}`).
fn fast_json(snapshot: &Snapshot) -> Value {
    if snapshot.connection != Connection::Live {
        // What a lost link last read is not what the board reads now.
        return json!({
            "ts_ms": now_ms(),
            "live": false,
            "imu": { "quat": null, "accel": null, "gyro": null, "mag": null, "euler": null, "euler_fused": false },
            "scalars": {},
        });
    }
    let mut quat: Option<[f64; 4]> = None;
    let mut accel: Option<[f64; 3]> = None;
    let mut gyro: Option<[f64; 3]> = None;
    let mut mag: Option<[f64; 3]> = None;
    let mut euler_deg: Option<[f64; 3]> = None;
    let (mut qw, mut qx, mut qy, mut qz) = (None, None, None, None);
    let (mut ax, mut ay, mut az) = (None, None, None);
    let (mut gx, mut gy, mut gz) = (None, None, None);
    let mut gyro_is_deg = false;
    let (mut mx, mut my, mut mz) = (None, None, None);
    let (mut roll, mut pitch, mut yaw) = (None, None, None);
    let mut euler_is_rad = false;
    let mut euler_fused = false;
    let mut scalars = serde_json::Map::new();

    for device in &snapshot.devices {
        let dev_lo = device.name.to_ascii_lowercase();
        let is_orient_dev = dev_lo.contains("orientation")
            || dev_lo.contains("attitude")
            || device
                .contracts
                .iter()
                .any(|c| c.tag.get().is_some_and(|t| t.starts_with("orientation/")));
        for reading in &device.readings {
            let key = format!("{}:{}", device.name, reading.name);
            let lo = reading.name.to_ascii_lowercase();
            let unit_lo = reading
                .unit
                .get()
                .map(|u| u.to_ascii_lowercase())
                .unwrap_or_default();
            match &reading.value {
                Some(Scalar::Number(v)) => {
                    if v.is_finite() {
                        scalars.insert(key, json!(*v));
                        match lo.as_str() {
                            "quaternion.w" | "qw" | "quat_w" | "orientation_w"
                            | "orientation.w" => qw = Some(*v),
                            "quaternion.x" | "qx" | "quat_x" | "orientation_x"
                            | "orientation.x" => qx = Some(*v),
                            "quaternion.y" | "qy" | "quat_y" | "orientation_y"
                            | "orientation.y" => qy = Some(*v),
                            "quaternion.z" | "qz" | "quat_z" | "orientation_z"
                            | "orientation.z" => qz = Some(*v),
                            "acceleration.x" | "accel_x" | "accel.x" | "ax" | "linear_accel_x" => {
                                ax = Some(*v);
                            }
                            "acceleration.y" | "accel_y" | "accel.y" | "ay" | "linear_accel_y" => {
                                ay = Some(*v);
                            }
                            "acceleration.z" | "accel_z" | "accel.z" | "az" | "linear_accel_z" => {
                                az = Some(*v);
                            }
                            "angular_rate.x" | "gyro_x" | "gyro.x" | "gx" | "angular_vel_x" => {
                                gx = Some(*v);
                                if unit_lo.contains("deg") || unit_lo.contains('°') {
                                    gyro_is_deg = true;
                                }
                            }
                            "angular_rate.y" | "gyro_y" | "gyro.y" | "gy" | "angular_vel_y" => {
                                gy = Some(*v);
                                if unit_lo.contains("deg") || unit_lo.contains('°') {
                                    gyro_is_deg = true;
                                }
                            }
                            "angular_rate.z" | "gyro_z" | "gyro.z" | "gz" | "angular_vel_z" => {
                                gz = Some(*v);
                                if unit_lo.contains("deg") || unit_lo.contains('°') {
                                    gyro_is_deg = true;
                                }
                            }
                            "magnetic_field.x" | "mag_x" | "mag.x" | "mx" => mx = Some(*v),
                            "magnetic_field.y" | "mag_y" | "mag.y" | "my" => my = Some(*v),
                            "magnetic_field.z" | "mag_z" | "mag.z" | "mz" => mz = Some(*v),
                            "roll" | "roll_rad" | "roll_deg" | "orientation.roll" => {
                                roll = Some(*v);
                                if is_orient_dev {
                                    euler_fused = true;
                                }
                                if unit_lo.contains("rad") || lo.ends_with("_rad") {
                                    euler_is_rad = true;
                                }
                            }
                            "pitch" | "pitch_rad" | "pitch_deg" | "orientation.pitch" => {
                                pitch = Some(*v);
                                if is_orient_dev {
                                    euler_fused = true;
                                }
                                if unit_lo.contains("rad") || lo.ends_with("_rad") {
                                    euler_is_rad = true;
                                }
                            }
                            "yaw" | "yaw_rad" | "yaw_deg" | "heading" | "orientation.yaw" => {
                                yaw = Some(*v);
                                if is_orient_dev {
                                    euler_fused = true;
                                }
                                if unit_lo.contains("rad") || lo.ends_with("_rad") {
                                    euler_is_rad = true;
                                }
                            }
                            _ => {}
                        }
                    }
                }
                Some(Scalar::Numbers(nums)) => {
                    if nums.len() >= 4
                        && (lo.contains("quat") || lo == "orientation" || lo == "q")
                        && nums.iter().take(4).all(|n| n.is_finite())
                    {
                        quat = Some([nums[0], nums[1], nums[2], nums[3]]);
                    } else if nums.len() >= 3
                        && lo.contains("accel")
                        && nums.iter().take(3).all(|n| n.is_finite())
                    {
                        accel = Some([nums[0], nums[1], nums[2]]);
                    } else if nums.len() >= 3
                        && (lo.contains("gyro") || lo.contains("angular"))
                        && nums.iter().take(3).all(|n| n.is_finite())
                    {
                        let scale = if unit_lo.contains("deg") || unit_lo.contains('°') {
                            std::f64::consts::PI / 180.0
                        } else {
                            1.0
                        };
                        gyro = Some([nums[0] * scale, nums[1] * scale, nums[2] * scale]);
                    } else if nums.len() >= 3
                        && lo.contains("mag")
                        && nums.iter().take(3).all(|n| n.is_finite())
                    {
                        mag = Some([nums[0], nums[1], nums[2]]);
                    } else if nums.len() >= 3
                        && (lo.contains("euler") || lo.contains("rpy"))
                        && nums.iter().take(3).all(|n| n.is_finite())
                    {
                        if is_orient_dev {
                            euler_fused = true;
                        }
                        let scale = if unit_lo.contains("rad") {
                            180.0 / std::f64::consts::PI
                        } else {
                            1.0
                        };
                        euler_deg = Some([nums[0] * scale, nums[1] * scale, nums[2] * scale]);
                    }
                }
                _ => {}
            }
        }
    }
    if quat.is_none()
        && let (Some(w), Some(x), Some(y), Some(z)) = (qw, qx, qy, qz)
    {
        quat = Some([w, x, y, z]);
    }
    if accel.is_none()
        && let (Some(x), Some(y), Some(z)) = (ax, ay, az)
    {
        accel = Some([x, y, z]);
    }
    if gyro.is_none()
        && let (Some(x), Some(y), Some(z)) = (gx, gy, gz)
    {
        let scale = if gyro_is_deg {
            std::f64::consts::PI / 180.0
        } else {
            1.0
        };
        gyro = Some([x * scale, y * scale, z * scale]);
    }
    if mag.is_none()
        && let (Some(x), Some(y), Some(z)) = (mx, my, mz)
    {
        mag = Some([x, y, z]);
    }
    if euler_deg.is_none()
        && let (Some(roll), Some(pitch), Some(yaw)) = (roll, pitch, yaw)
    {
        let scale = if euler_is_rad {
            180.0 / std::f64::consts::PI
        } else {
            1.0
        };
        euler_deg = Some([roll * scale, pitch * scale, yaw * scale]);
    }

    json!({
        "ts_ms": now_ms(),
        "live": true,
        "imu": {
            "quat": quat,
            "accel": accel,
            "gyro": gyro,
            "mag": mag,
            "euler": euler_deg,
            "euler_fused": euler_fused,
        },
        "scalars": Value::Object(scalars),
    })
}

/// The reading names `fast_json` takes as an IMU's acceleration, angular rate or quaternion axes.
const IMU_AXES: &[&str] = &[
    "quaternion.w",
    "qw",
    "quat_w",
    "orientation_w",
    "orientation.w",
    "quaternion.x",
    "qx",
    "quat_x",
    "orientation_x",
    "orientation.x",
    "quaternion.y",
    "qy",
    "quat_y",
    "orientation_y",
    "orientation.y",
    "quaternion.z",
    "qz",
    "quat_z",
    "orientation_z",
    "orientation.z",
    "acceleration.x",
    "accel_x",
    "accel.x",
    "ax",
    "linear_accel_x",
    "acceleration.y",
    "accel_y",
    "accel.y",
    "ay",
    "linear_accel_y",
    "acceleration.z",
    "accel_z",
    "accel.z",
    "az",
    "linear_accel_z",
    "angular_rate.x",
    "gyro_x",
    "gyro.x",
    "gx",
    "angular_vel_x",
    "angular_rate.y",
    "gyro_y",
    "gyro.y",
    "gy",
    "angular_vel_y",
    "angular_rate.z",
    "gyro_z",
    "gyro.z",
    "gz",
    "angular_vel_z",
];

/// Whether `fast_json` reads a reading of this name as one of an IMU's axes.
fn is_imu_axis(name: &str) -> bool {
    IMU_AXES.contains(&name.to_ascii_lowercase().as_str())
}

fn hardware_json(snapshot: &Snapshot, history: &mut History, live: bool) -> Value {
    let devices: Vec<Value> = snapshot
        .devices
        .iter()
        .map(|device| {
            let readings: Vec<Value> = device
                .readings
                .iter()
                .map(|reading| {
                    let (number, text) = match &reading.value {
                        Some(Scalar::Number(number)) => (Some(*number), None),
                        Some(Scalar::Switch(on)) => {
                            (None, Some(if *on { "on" } else { "off" }.to_owned()))
                        }
                        Some(Scalar::Text(text)) => (None, Some(text.clone())),
                        Some(Scalar::Numbers(numbers)) => (
                            None,
                            Some(
                                numbers
                                    .iter()
                                    .map(|n| format!("{n:.2}"))
                                    .collect::<Vec<_>>()
                                    .join(", "),
                            ),
                        ),
                        None => (None, None),
                    };
                    // A sample is added only on a read that was made: a stale read repeats the
                    // last value and would draw a flat line that was never measured.
                    let series = match number {
                        Some(number) if live => history.note(&device.name, &reading.name, number),
                        _ => history
                            .series
                            .get(&(device.name.clone(), reading.name.clone()))
                            .map(|series| series.iter().copied().collect())
                            .unwrap_or_default(),
                    };
                    json!({
                        "name": reading.name,
                        "number": number,
                        "text": text,
                        "unit": reported(&reading.unit),
                        "kind": reading.reading.get().map(|kind| format!("{kind:?}").to_lowercase()),
                        // What the item is: a value it reads, a control it can be set by, or an
                        // action it runs (the board's description; null when not described).
                        "item": reading.item_kind.get().map(|kind| format!("{kind:?}").to_lowercase()),
                        "low": reading.range.get().map(|range| range.min),
                        "high": reading.range.get().map(|range| range.max),
                        "warn_low": reading.warn_low.get(),
                        "warn_high": reading.warn_high.get(),
                        "settable": reading.settable.get(),
                        "history": series,
                    })
                })
                .collect();
            let contracts: Vec<String> = device
                .contracts
                .iter()
                .filter_map(|c| c.tag.get().cloned())
                .collect();
            json!({
                "name": device.name,
                "shown": device.shown_name(),
                "bus": reported(&device.bus),
                "kind": reported(&device.kind),
                "state": device.state.get().map(|state| format!("{state:?}").to_lowercase()),
                "reason": reported(&device.state_reason),
                "health": reported(&device.health),
                "health_reason": reported(&device.health_reason),
                "contracts": contracts,
                "listed": device.listed,
                // How long the board has not answered this device's description, as the time stands now
                // (rebuilt on every read, so it counts up); null when it is answering or off.
                "not_answering_for": match &device.description {
                    DescriptionState::NotYet { since, .. } => {
                        Value::String(atlas_session::words::duration(since.elapsed()))
                    }
                    _ => Value::Null,
                },
                "readings": readings,
            })
        })
        .collect();
    Value::Array(devices)
}

/// Aggregate board health summary (`lemnos.health`) computed from every listed device's status
/// topic (`health` and `health_reason`) and state (`retrying`), in HeliOS's `board_health` shape (board.toml at
/// b641e837). A device whose health is `held` (Lemnos: a stream whose consumer holds every buffer, so no frame can be
/// made until it gives one back) is not a fault: it is listed in `held` with its reason, not in `issues` nor
/// `ok_count`, and the status is `held` only when nothing else is wrong.
fn health_json(snapshot: &Snapshot) -> Value {
    let mut ok_count = 0usize;
    let mut total_count = 0usize;
    let mut worst = "unknown";
    let mut issues = Vec::new();
    let mut held = Vec::new();
    for device in &snapshot.devices {
        if !device.listed {
            continue;
        }
        total_count += 1;
        let shown = device.shown_name().trim_start_matches("lemnos.").to_owned();
        let health = device.health.get().map(|s| s.to_ascii_lowercase());
        match health.as_deref() {
            Some("ok" | "healthy") => {
                ok_count += 1;
                if worst == "unknown" {
                    worst = "ok";
                }
            }
            Some("held") => {
                if matches!(worst, "unknown" | "ok") {
                    worst = "held";
                }
                held.push(json!({
                    "device": shown,
                    "reason": device.health_reason.get().cloned().or_else(|| device.state_reason.get().cloned()),
                }));
            }
            Some("degraded" | "warn" | "warning") => {
                if worst != "faulted" {
                    worst = "degraded";
                }
                issues.push(json!({
                    "device": shown,
                    "health": "degraded",
                    "reason": device.health_reason.get().cloned().or_else(|| device.state_reason.get().cloned()),
                }));
            }
            Some(other) => {
                worst = "faulted";
                issues.push(json!({
                    "device": shown,
                    "health": other,
                    "reason": device.health_reason.get().cloned().or_else(|| device.state_reason.get().cloned()),
                }));
            }
            None => {
                if matches!(
                    device.state.get(),
                    Some(atlas_topics::DeviceState::Retrying)
                ) {
                    if worst != "faulted" {
                        worst = "degraded";
                    }
                    issues.push(json!({
                        "device": shown,
                        "health": "retrying",
                        "reason": device.state_reason.get().cloned(),
                    }));
                }
            }
        }
    }
    json!({
        "status": worst,
        "ok_count": ok_count,
        "total_count": total_count,
        "issues": issues,
        "held": held,
    })
}

/// Camera preview sources on this node: Styx's cameras first, in its listing's order, each with
/// its preview topic and what Styx says of it (`styx`); then a device's own `Bytes` frames; then
/// any HTTP/MJPEG stream URLs published in device readings (e.g. `preview_url`, `stream_url`,
/// `mjpeg_url`).
fn cameras_json(snapshot: &Snapshot) -> Value {
    let mut cameras = Vec::new();
    let mut topics: Vec<&atlas_topics::CameraTopic> = snapshot.camera_topics.iter().collect();
    // A stable sort: Styx's cameras keep their listing's order ahead of the rest.
    topics.sort_by_key(|topic| topic.styx.is_none());
    for topic in topics {
        let (name, styx) = match &topic.styx {
            Some(camera) => (
                camera.id.clone(),
                json!({
                    "camera": camera.id,
                    "processed": camera.processed,
                    "state": camera.state,
                    "label": camera.label,
                    "replay": camera.replay,
                }),
            ),
            None => (
                topic
                    .resource
                    .strip_prefix("lemnos.")
                    .unwrap_or(&topic.resource)
                    .to_owned(),
                Value::Null,
            ),
        };
        cameras.push(json!({
            "id": format!("topic:{}:{}", topic.topic, topic.field),
            "name": name,
            "kind": "topic",
            "topic": topic.topic,
            "field": topic.field,
            "live": topic.live,
            "styx": styx,
        }));
    }
    for device in &snapshot.devices {
        if !device.listed {
            continue;
        }
        let dev_name = device.shown_name().trim_start_matches("lemnos.");
        for reading in &device.readings {
            let Some(Scalar::Text(text)) = &reading.value else {
                continue;
            };
            let is_url = text.starts_with("http://") || text.starts_with("https://");
            let lower = reading.name.to_ascii_lowercase();
            let is_cam = lower.contains("preview")
                || lower.contains("stream")
                || lower.contains("mjpeg")
                || device
                    .kind
                    .get()
                    .is_some_and(|k| k.eq_ignore_ascii_case("camera"));
            if is_url && is_cam {
                cameras.push(json!({
                    "id": format!("http:{}:{}", device.name, reading.name),
                    "name": dev_name,
                    "kind": "http",
                    "url": text,
                }));
            }
        }
    }
    Value::Array(cameras)
}

/// Probes PhotonVision's MJPEG stream ports (1181..=1184) on a board, so Cameras, Pipelines, and
/// Calibration show its streams beside Styx's cameras. A board's streams are found by answering,
/// on any board, never by its product's name; a board without them refuses the connects at once.
async fn probe_pv_mjpeg_streams(address: &str) -> Vec<Value> {
    let host = address
        .split_once("://")
        .map_or(address, |(_, rest)| rest)
        .split(':')
        .next()
        .unwrap_or("")
        .trim();
    if host.is_empty() || host.parse::<std::net::IpAddr>().is_err() {
        return Vec::new();
    }
    let mut found = Vec::new();
    for port in [1181_u16, 1182, 1183, 1184] {
        let sock_addr = format!("{host}:{port}");
        let ok = tokio::task::spawn_blocking(move || {
            use std::net::{SocketAddr, TcpStream};
            let Ok(sa) = sock_addr.parse::<SocketAddr>() else {
                return false;
            };
            TcpStream::connect_timeout(&sa, Duration::from_millis(200)).is_ok()
        })
        .await
        .unwrap_or(false);
        if ok {
            found.push(json!({
                "id": format!("http:pv:{port}"),
                "name": format!("Stream :{port}"),
                "kind": "http",
                "url": format!("http://{host}:{port}/stream.mjpg"),
            }));
        }
    }
    found
}

/// Parses a hex RGBW pixel buffer string (8 hex chars per pixel) into `[[r,g,b,w], ...]`.
fn parse_hex_rgbw(text: &str) -> Option<Vec<[u8; 4]>> {
    let hex: String = text.chars().filter(|c| !c.is_ascii_whitespace()).collect();
    if hex.len() < 8 || !hex.len().is_multiple_of(8) || !hex.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return None;
    }
    let mut out = Vec::with_capacity(hex.len() / 8);
    for chunk in hex.as_bytes().as_chunks::<8>().0 {
        let s = std::str::from_utf8(chunk).ok()?;
        let r = u8::from_str_radix(&s[0..2], 16).ok()?;
        let g = u8::from_str_radix(&s[2..4], 16).ok()?;
        let b = u8::from_str_radix(&s[4..6], 16).ok()?;
        let w = u8::from_str_radix(&s[6..8], 16).ok()?;
        out.push([r, g, b, w]);
    }
    Some(out)
}

/// Discovers an addressable pixel ring/strip (`pixels/1` or `indicator/1`) from the live snapshot,
/// returning its resource name, contract tag, reported pixel count, and live Lemnos hardware
/// readback (`frame` raw RGBW bytes, `brightness`, `locating`, `layer`, `state`, `pattern`, `look`).
fn ring_json(
    snapshot: &Snapshot,
    live_frame_bytes: Option<&[u8]>,
    synced_pixels: Option<&[[u8; 4]]>,
) -> Value {
    for device in &snapshot.devices {
        if !device.listed {
            continue;
        }
        let contract = device
            .contracts
            .iter()
            .filter_map(|c| c.tag.get())
            .find(|tag| tag.starts_with("pixels/") || tag.starts_with("indicator/"));
        let Some(tag) = contract else {
            continue;
        };
        let pixel_count = device.readings.iter().find_map(|r| {
            let lo = r.name.to_ascii_lowercase();
            if matches!(lo.as_str(), "pixels" | "pixel_count" | "count" | "leds")
                && let Some(Scalar::Number(v)) = r.value
                && v.is_finite()
                && v >= 1.0
            {
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                return Some((v.round() as usize).clamp(1, 256));
            }
            None
        });
        let brightness = device.readings.iter().find_map(|r| {
            if r.name.eq_ignore_ascii_case("brightness")
                && let Some(Scalar::Number(v)) = r.value
                && v.is_finite()
            {
                return Some(v.clamp(0.0, 255.0));
            }
            None
        });
        let locating = device.readings.iter().find_map(|r| {
            if r.name.eq_ignore_ascii_case("locating")
                && let Some(Scalar::Switch(on)) = r.value
            {
                return Some(on);
            }
            None
        });
        let text_reading = |wanted: &str| -> Option<String> {
            device.readings.iter().find_map(|r| {
                if r.name.eq_ignore_ascii_case(wanted)
                    && let Some(Scalar::Text(text)) = &r.value
                    && !text.is_empty()
                {
                    return Some(text.clone());
                }
                None
            })
        };
        let layer = text_reading("layer");
        let state_text = text_reading("state");
        let pattern = text_reading("pattern");
        let look = text_reading("look");

        // Priority 1: Live binary `frame` (`Bytes`, 4 * pixel_count `[r, g, b, w]`) from `lemnos.<indicator>.values`.
        let binary_pixels: Option<Vec<[u8; 4]>> = live_frame_bytes
            .filter(|b| b.len() >= 4 && b.len().is_multiple_of(4))
            .map(|b| b.as_chunks::<4>().0.iter().take(256).copied().collect());
        // Priority 2: Text/hex pixel reading if published.
        let lemnos_pixels: Option<Vec<[u8; 4]>> = binary_pixels.or_else(|| {
            device.readings.iter().find_map(|r| {
                let lo = r.name.to_ascii_lowercase();
                if matches!(
                    lo.as_str(),
                    "pixels_rgbw" | "rgbw" | "frame" | "buffer" | "state"
                ) && let Some(Scalar::Text(text)) = &r.value
                {
                    return parse_hex_rgbw(text);
                }
                None
            })
        });
        let (pixels_val, source) = if let Some(px) = lemnos_pixels {
            (json!(px), "lemnos")
        } else if let Some(px) = synced_pixels {
            (json!(px), "synced")
        } else {
            (Value::Null, "not_reported")
        };
        return json!({
            "resource": device.name,
            "contract": tag,
            "pixel_count": pixel_count.or_else(|| pixels_val.as_array().map(Vec::len)),
            "pixels": pixels_val,
            "brightness": brightness,
            "locating": locating,
            "layer": layer,
            "state": state_text,
            "pattern": pattern,
            "look": look,
            "state_source": source,
        });
    }
    Value::Null
}

/// Fetches a single JPEG frame from a board HTTP MJPEG (`multipart/x-mixed-replace`) or
/// snapshot endpoint (e.g. `http://172.31.12.81:1181/stream.mjpg`), stopping as soon as the
/// first complete `FF D8 FF ... FF D9` JPEG image arrives.
async fn fetch_http_mjpeg_frame(url: &str) -> Result<Vec<u8>, String> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let rest = url
        .strip_prefix("http://")
        .ok_or_else(|| format!("only http:// board camera streams are supported ({url})"))?;
    let (host_port, path_part) = match rest.split_once('/') {
        Some((hp, p)) => (hp, format!("/{p}")),
        None => (rest, "/".to_owned()),
    };
    let connect_addr = if host_port.contains(':') {
        host_port.to_owned()
    } else {
        format!("{host_port}:80")
    };
    let mut stream = tokio::time::timeout(
        Duration::from_millis(1200),
        tokio::net::TcpStream::connect(&connect_addr),
    )
    .await
    .map_err(|_| format!("timed out connecting to {connect_addr}"))?
    .map_err(|e| format!("could not connect to {connect_addr}: {e}"))?;

    let req = format!(
        "GET {path_part} HTTP/1.1\r\nHost: {host_port}\r\nUser-Agent: atlas\r\nAccept: */*\r\nConnection: close\r\n\r\n"
    );
    stream
        .write_all(req.as_bytes())
        .await
        .map_err(|e| format!("failed sending HTTP request to {connect_addr}: {e}"))?;

    let mut buf: Vec<u8> = Vec::with_capacity(64 * 1024);
    let mut chunk = [0u8; 8192];
    let deadline = tokio::time::Instant::now() + Duration::from_millis(2500);
    let mut soi: Option<usize> = None;

    while buf.len() < 2 * 1024 * 1024 {
        let rem = deadline.saturating_duration_since(tokio::time::Instant::now());
        if rem.is_zero() {
            break;
        }
        let n = match tokio::time::timeout(rem, stream.read(&mut chunk)).await {
            Ok(Ok(0)) => break,
            Ok(Ok(n)) => n,
            Ok(Err(e)) => return Err(format!("HTTP read error from {connect_addr}: {e}")),
            Err(_) => break,
        };
        let prev_len = buf.len();
        buf.extend_from_slice(&chunk[..n]);

        if soi.is_none() {
            let search_from = prev_len.saturating_sub(2);
            if let Some(pos) = buf[search_from..]
                .windows(3)
                .position(|w| w == [0xFF, 0xD8, 0xFF])
            {
                soi = Some(search_from + pos);
            }
        }
        if let Some(start) = soi {
            let search_from = prev_len.max(start + 3).saturating_sub(1);
            if let Some(pos) = buf[search_from..]
                .windows(2)
                .position(|w| w == [0xFF, 0xD9])
            {
                let end = search_from + pos + 2;
                return Ok(buf[start..end].to_vec());
            }
        }
    }
    if let Some(start) = soi
        && buf.len() > start + 256
    {
        return Ok(buf[start..].to_vec());
    }
    Err(format!("no JPEG frame received from {url}"))
}

/// A Styx camera preview's header, as Styx writes it (Styx c5a7d61e
/// `crates/tools/preview/src/header.rs`): little-endian, magic `SPV1`, its own length at bytes
/// 6..8 (56 for version 1, 64 for version 2), the JPEG's length at 52..56, and the JPEG at once
/// after the header. A newer version's header is taken by its length and the fields known here.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct PreviewHeader {
    pub(crate) width: u32,
    pub(crate) height: u32,
    /// The source frame's capture time, `CLOCK_MONOTONIC` ns of the board: the clock a reader of the same frames
    /// names them by (Eidos's calibration `frame_json.timestamp_ns`), so an overlay is drawn on its own frame.
    pub(crate) timestamp_ns: u64,
    /// Previews published before this one.
    sequence: u64,
    /// Frames offered and not published, before this one.
    dropped: u64,
    /// The camera's delivered rate, milli-fps (0: not known).
    fps_milli: u32,
    /// Exposure, µs (0: not known).
    exposure_us: u32,
    /// Analogue gain, thousandths (0: not known).
    gain_milli: u32,
    /// The capture time on the board's wall clock, ns since 1970: `None` from a version 1 header,
    /// or when the board did not know it (0).
    pub(crate) capture_wall_ns: Option<u64>,
}

/// Version 1's header length: the shortest header taken.
const PREVIEW_V1_LEN: usize = 56;
/// From this header length on, bytes 56..64 are the capture time on the board's wall clock.
const PREVIEW_V2_LEN: usize = 64;

/// The preview header at the start of `sample` and the image after it, or `None` when `sample`
/// is not a preview (another magic, a header length under version 1's, or an image past its end).
fn read_preview(sample: &[u8]) -> Option<(PreviewHeader, &[u8])> {
    if sample.get(..4)? != b"SPV1" || sample.len() < PREVIEW_V1_LEN {
        return None;
    }
    let u16_at = |at: usize| u16::from_le_bytes([sample[at], sample[at + 1]]);
    let u32_at = |at: usize| {
        u32::from_le_bytes([sample[at], sample[at + 1], sample[at + 2], sample[at + 3]])
    };
    let u64_at = |at: usize| u64::from(u32_at(at)) | (u64::from(u32_at(at + 4)) << 32);
    let len = usize::from(u16_at(6));
    if len < PREVIEW_V1_LEN || sample.len() < len {
        return None;
    }
    let capture_wall_ns = if len >= PREVIEW_V2_LEN {
        Some(u64_at(56)).filter(|ns| *ns != 0)
    } else {
        None
    };
    let header = PreviewHeader {
        width: u32_at(8),
        height: u32_at(12),
        timestamp_ns: u64_at(16),
        sequence: u64_at(24),
        dropped: u64_at(32),
        fps_milli: u32_at(40),
        exposure_us: u32_at(44),
        gain_milli: u32_at(48),
        capture_wall_ns,
    };
    let image_len = usize::try_from(u32_at(52)).ok()?;
    let image = sample.get(len..len.checked_add(image_len)?)?;
    Some((header, image))
}

/// The image's MIME type, from its first bytes: JPEG, PNG or WebP.
fn image_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        Some("image/png")
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
    }
}

/// A camera frame's image and MIME type, and its preview header when it came as a Styx preview.
/// Before, a preview's image was searched for in its first 64 bytes, so a version 2 preview (whose
/// image starts at byte 64) was never shown, and header bytes that happened to read as an image's
/// start were taken for it.
/// Returns the live Orion [`Hardware`] reader for a non-hosted board's camera preview topics.
pub(crate) fn camera_hardware(core: &Core, id: &str) -> Result<Arc<Hardware>, CallError> {
    let target = target(core, id)?;
    if target.hosted.is_some() {
        return Err(CallError(
            "hosted board cameras stream via board.camera.frame".into(),
        ));
    }
    let handle = connected(core, &target)?;
    let reader = Arc::clone(
        lock(&core.boards().hardware)
            .entry(target.address.clone())
            .or_insert_with(|| Arc::new(Hardware::new(handle.clone(), target.link.clone()))),
    );
    Ok(reader)
}

pub(crate) fn extract_image_payload(
    bytes: &[u8],
) -> Option<(&'static str, &[u8], Option<PreviewHeader>)> {
    if bytes.starts_with(b"SPV1") {
        let (header, image) = read_preview(bytes)?;
        return Some((image_mime(image)?, image, Some(header)));
    }
    Some((image_mime(bytes)?, bytes, None))
}

/// This computer's wall clock, ns since 1970.
fn wall_now_ns() -> i128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| {
            i128::try_from(since.as_nanos()).unwrap_or(i128::MAX)
        })
}

/// Capture to now, in milliseconds, for a preview captured at `capture_wall_ns` on the board's wall
/// clock: this computer's wall clock moved onto the board's by `offset_ns` (the board's less this
/// computer's), less the capture time (Styx `header.rs`).
#[allow(clippy::cast_precision_loss)]
fn preview_latency_ms(capture_wall_ns: u64, offset_ns: i64, wall_now_ns: i128) -> f64 {
    let latency_ns = wall_now_ns + i128::from(offset_ns) - i128::from(capture_wall_ns);
    latency_ns as f64 / 1e6
}

pub(crate) fn compute_preview_latency_ms(capture_wall_ns: u64, offset_ns: i64) -> f64 {
    preview_latency_ms(capture_wall_ns, offset_ns, wall_now_ns())
}

/// Rejects transient >25 ms single-RPC RTT spikes in `clock_offset_ns` unless persistent across
/// 3 consecutive reads, and applies median + light EMA smoothing for a rock-steady clock offset.
#[derive(Debug, Default)]
pub(crate) struct ClockOffsetSmoother {
    window: std::collections::VecDeque<i64>,
    smoothed: Option<i64>,
    pending_jump: Option<(i64, u8)>,
}

impl ClockOffsetSmoother {
    const SPIKE_THRESHOLD_NS: i64 = 25_000_000; // 25 ms
    const PERSIST_COUNT: u8 = 3;

    pub(crate) fn push(&mut self, raw_ns: i64) -> i64 {
        let Some(cur) = self.smoothed else {
            self.window.clear();
            self.window.push_back(raw_ns);
            self.smoothed = Some(raw_ns);
            self.pending_jump = None;
            return raw_ns;
        };

        if (raw_ns - cur).abs() > Self::SPIKE_THRESHOLD_NS {
            let next_count = match self.pending_jump {
                Some((prev_jump, count))
                    if (raw_ns - prev_jump).abs() <= Self::SPIKE_THRESHOLD_NS =>
                {
                    count.saturating_add(1)
                }
                _ => 1,
            };
            if next_count >= Self::PERSIST_COUNT {
                self.window.clear();
                self.window.push_back(raw_ns);
                self.smoothed = Some(raw_ns);
                self.pending_jump = None;
                return raw_ns;
            }
            self.pending_jump = Some((raw_ns, next_count));
            return cur;
        }

        self.pending_jump = None;
        if self.window.len() >= 5 {
            self.window.pop_front();
        }
        self.window.push_back(raw_ns);
        let mut sorted: Vec<i64> = self.window.iter().copied().collect();
        sorted.sort_unstable();
        let median = sorted[sorted.len() / 2];
        #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
        let next = (cur as f64 * 0.7 + median as f64 * 0.3).round() as i64;
        self.smoothed = Some(next);
        next
    }

    pub(crate) fn current(&self) -> Option<i64> {
        self.smoothed
    }

    pub(crate) fn reset(&mut self) {
        self.window.clear();
        self.smoothed = None;
        self.pending_jump = None;
    }
}

/// Drops bogus negative / >2000 ms clock-step glitches and applies light EMA smoothing to latency.
#[derive(Debug, Default)]
pub(crate) struct LatencySmoother {
    smoothed_ms: Option<f64>,
}

impl LatencySmoother {
    pub(crate) fn push(&mut self, raw_ms: f64) -> Option<f64> {
        if !raw_ms.is_finite() || !(-50.0..=2000.0).contains(&raw_ms) {
            return self.smoothed_ms;
        }
        let clamped = raw_ms.max(0.0);
        let next = match self.smoothed_ms {
            Some(prev) => prev * 0.72 + clamped * 0.28,
            None => clamped,
        };
        self.smoothed_ms = Some(next);
        Some(next)
    }

    pub(crate) fn reset(&mut self) {
        self.smoothed_ms = None;
    }
}

/// The board's boot history for the page, oldest first, each entry's fields as the board wrote them
/// (`utc` is `YYYY-MM-DDTHH:MM:SSZ`, or the epoch when the board's clock was not set).
fn boots_json(boots: &[atlas_board_slots::BootEntry]) -> Value {
    Value::Array(
        boots
            .iter()
            .map(|entry| {
                json!({
                    "n": entry.n,
                    "utc": entry.utc,
                    "slot": entry.slot,
                    "outcome": entry.outcome,
                    "reset": entry.reset,
                    "requested": entry.requested,
                })
            })
            .collect(),
    )
}

fn slots_json(list: &SlotList) -> Value {
    let slots: Vec<Value> = list
        .slots
        .iter()
        .map(|slot| {
            json!({
                "id": slot.id,
                "product": slot.product,
                "board": slot.board,
                "version": slot.version,
                "display_name": slot.display_name,
                "good": slot.good,
                "signed": slot.signed,
                "size": slot.size,
                "pinned": slot.pinned,
                "failed": slot.failed,
                "failures": slot.failures,
                "running": slot.id == list.running,
                "default": slot.id == list.default,
                "previous": slot.id == list.previous,
                "trial": slot.id == list.trial_slot,
            })
        })
        .collect();
    let trial = list.trial.as_ref().map(|trial| {
        json!({
            "slot": trial.slot,
            "attempts_left": trial.attempts_left,
            "attempts": trial.attempts.iter().map(|a| json!({ "n": a.n, "time": a.time })).collect::<Vec<_>>(),
            "last": trial.last.as_ref().map(|last| match last {
                TrialLast::PowerLostBeforeDaemon => "power lost before the board's daemon started".to_owned(),
                TrialLast::DaemonReachedNotYetConfirmed => "started, not confirmed yet".to_owned(),
                TrialLast::Confirmed => "confirmed".to_owned(),
                TrialLast::FellBack => "fell back".to_owned(),
                TrialLast::Other(word) => word.clone(),
            }),
            "last_time": trial.last_time,
            "reason": trial.reason,
            "record_error": trial.record_error,
            "auto_confirm": trial.auto_confirm,
            "confirm_in_s": trial.confirm_in_s,
            "deadline_in_s": trial.deadline_in_s,
        })
    });
    let resolved = list.resolved.as_ref().map(|resolved| {
        json!({
            "slot": resolved.slot,
            "outcome": match &resolved.outcome {
                Resolution::Confirmed => "confirmed".to_owned(),
                Resolution::FellBack => "fell-back".to_owned(),
                Resolution::Other(word) => word.clone(),
            },
            "by": resolved.by,
            "caller": resolved.caller,
            "reason": resolved.reason,
            "time": resolved.time,
        })
    });
    json!({
        "running": list.running,
        "default": list.default,
        "previous": list.previous,
        "trial_slot": list.trial_slot,
        "state": list.state,
        "error": list.error,
        "free_bytes": list.free_bytes,
        "keep": list.keep,
        "slots": slots,
        "trial": trial,
        "resolved": resolved,
    })
}

/// The title of an install's row: the image's own version, never its file name (the file is
/// the image's name, not the slot's). Until the image's version is read, the row says what it is.
fn install_title(version: Option<&str>) -> String {
    version.map_or_else(|| "New slot".to_string(), str::to_string)
}

fn stage_json(stage: &Stage, file: &str) -> Value {
    let (word, percent, detail, done): (&str, Option<f64>, String, bool) = match stage {
        Stage::Preparing => (
            "preparing",
            None,
            "reading the slot out of the image".into(),
            false,
        ),
        Stage::WaitingForBoard { reason } => ("waiting", None, reason.clone(), false),
        Stage::Sending { sent, total, .. } => (
            "sending",
            #[allow(clippy::cast_precision_loss)]
            Some(if *total == 0 {
                0.0
            } else {
                *sent as f64 * 100.0 / *total as f64
            }),
            format!("{sent} of {total} bytes sent"),
            false,
        ),
        Stage::Installing { percent, message } => {
            ("installing", percent.map(f64::from), message.clone(), false)
        }
        Stage::Unknown { reason, checking } => (
            "unknown",
            None,
            format!("{reason}; checking {checking}"),
            false,
        ),
        Stage::Done { slot } => ("done", Some(100.0), slot.clone(), true),
        Stage::Failed { reason } => ("failed", None, reason.clone(), true),
        Stage::Cancelled => ("cancelled", None, String::new(), true),
    };
    let mut json = json!({ "stage": word, "percent": percent, "detail": detail, "final": done, "file": file,
            "sent": match stage { Stage::Sending { sent, .. } => Some(*sent), _ => None },
            "total": match stage { Stage::Sending { total, .. } => Some(*total), _ => None } });
    if let Stage::Done { slot } = stage {
        json["slot"] = json!(slot);
    }
    // A board that takes nothing more says so in the install's line, where a busy board's wait is said.
    if let Stage::Sending {
        stalled: Some(line),
        ..
    } = stage
    {
        json["busy"] = json!(line);
    }
    json
}

fn actions_json(actions: &[Action]) -> Value {
    Value::Array(
        actions
            .iter()
            .map(|action| {
                json!({
                    "name": action.name,
                    "label": match &action.label { ActionReported::Known(label) => Some(label.clone()), ActionReported::NotReported => None },
                    "description": match &action.description { ActionReported::Known(text) => Some(text.clone()), ActionReported::NotReported => None },
                    "direct": action.route() == Route::Direct,
                    "args": match &action.args { ActionReported::Known(args) => Some(args.len()), ActionReported::NotReported => None },
                })
            })
            .collect(),
    )
}

// ----- the reader ------------------------------------------------------------------------------

/// Starts (or keeps) the reader of one board.
fn open(core: &Core, id: &str) -> Result<(), CallError> {
    let target = target(core, id)?;
    let boards = core.boards();
    {
        let mut open = lock(&boards.open);
        if let Some(entry) = open.get_mut(id) {
            entry.asked = Instant::now();
            return Ok(());
        }
        open.insert(
            id.to_owned(),
            Open {
                asked: Instant::now(),
                dirty: Arc::new(Notify::new()),
                reads: Arc::new(watch::Sender::new(Reads::default())),
                said: None,
                install: None,
            },
        );
    }
    tokio::spawn(read(core.clone(), target));
    Ok(())
}

/// Active source for a board's dedicated `board_fast:<id>` streamer task.
#[derive(Clone)]
enum FastSource {
    Idle,
    Hosted {
        handle: Handle,
        resource: String,
    },
    Orion {
        read_at: String,
        handle: Option<Handle>,
        real: bool,
    },
}

impl FastSource {
    fn key(&self) -> (u8, &str) {
        match self {
            Self::Idle => (0, ""),
            Self::Hosted { resource, .. } => (1, resource.as_str()),
            Self::Orion { read_at, .. } => (2, read_at.as_str()),
        }
    }
}

/// Parses live 16-LED `ring_pixels` (`[[r,g,b,w], ...]`) from a HeliOS `<resource>.board_fast` JSON payload.
fn parse_helios_fast_ring_pixels(bytes: &[u8]) -> Option<Vec<[u8; 4]>> {
    let val = serde_json::from_slice::<Value>(bytes).ok()?;
    let arr = val.get("ring_pixels")?.as_array()?;
    if arr.is_empty() {
        return None;
    }
    let mut out = Vec::with_capacity(arr.len().min(256));
    for item in arr.iter().take(256) {
        let px = item.as_array()?;
        if px.len() < 3 {
            return None;
        }
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let ch =
            |idx: usize| -> u8 { px.get(idx).and_then(Value::as_u64).unwrap_or(0).min(255) as u8 };
        out.push([ch(0), ch(1), ch(2), ch(3)]);
    }
    (!out.is_empty()).then_some(out)
}

/// Reads the board's live LED ring RGBW pixels:
/// 1. Direct HeliOS `<helios-resource>.board_fast` Orion subscription (60 Hz live readback, zero RPC lag!)
/// 2. Last synced `board.ring.set` pixels when HeliOS has not published `ring_pixels` yet.
async fn read_live_ring_pixels(
    handle: Option<&Handle>,
    helios_fast_topic: &str,
    synced: Option<Vec<[u8; 4]>>,
    miss_until: &mut Option<Instant>,
) -> Option<Vec<[u8; 4]>> {
    if miss_until.is_some_and(|t| Instant::now() < t) {
        return synced;
    }
    if let Some(h) = handle {
        if let Some(bytes) = helios_sample(h, helios_fast_topic.to_owned()).await {
            *miss_until = None;
            if let Some(px) = parse_helios_fast_ring_pixels(&bytes) {
                return Some(px);
            }
        } else {
            *miss_until = Some(Instant::now() + Duration::from_secs(5));
        }
    }
    synced
}

fn with_ring_pixels(mut frame: Value, ring_pixels: Option<Vec<[u8; 4]>>) -> Value {
    if let (Some(obj), Some(px)) = (frame.as_object_mut(), ring_pixels) {
        obj.insert("ring_pixels".into(), json!(px));
    }
    frame
}

/// Streams `board_fast:<id>` independently of the 1 Hz full metadata/slots/boots cycle in `read()`
/// so slow RPCs (`helios_settings`, `catalog`, `slots.list`, `slots.boots`) never stall live IMU
/// or telemetry delivery.
async fn stream_fast(core: Core, id: String, mut rx: watch::Receiver<FastSource>) {
    let fast_key = fast_topic(&id);
    let mut followed: Option<Followed> = None;
    let mut last_hosted_ts: Option<u64> = None;
    loop {
        let source = rx.borrow_and_update().clone();
        match source {
            FastSource::Idle => {
                followed = None;
                if rx.changed().await.is_err() {
                    break;
                }
            }
            FastSource::Hosted { handle, resource } => {
                followed = None;
                let fast_topic_name = format!("{resource}.{HELIOS_FAST}");
                loop {
                    tokio::select! {
                        changed = rx.changed() => {
                            if changed.is_err() {
                                return;
                            }
                            break;
                        }
                        () = tokio::time::sleep(READ_FAST) => {
                            if let Some(bytes) = helios_sample(&handle, fast_topic_name.clone()).await
                                && let Some(frame) = hosted_fast_frame(&bytes, &resource)
                            {
                                let ts = frame["ts_ms"].as_u64();
                                if ts != last_hosted_ts {
                                    last_hosted_ts = ts;
                                    core.publish(&fast_key, frame);
                                }
                            }
                        }
                    }
                }
            }
            FastSource::Orion {
                read_at,
                handle,
                real,
            } => {
                // Push-driven on BOTH real and simulated boards: wakes immediately when a new IMU/orientation
                // sample arrives on Orion, rate-capped to 30 Hz (`REAL_MIN_EMIT = 33 ms`) to keep WebKitGTK
                // IPC light. Uses dirty-change comparison on IMU/scalars + `ring_pixels`: when nothing
                // changed, backs off to `150 ms` (~6.6 Hz) and skips redundant Tauri IPC emits (except a
                // 1 s keepalive heartbeat). While LED animations are actively changing on a stationary
                // board, polls at `40 ms` (25 Hz) for smooth live ring playback.
                let helios_fast_topic =
                    format!("{}.{HELIOS_FAST}", crate::helios::resource_name(&id));
                let mut cached_reader = lock(&core.boards().hardware).get(&read_at).cloned();
                let mut last_real_emit: Option<Instant> = None;
                let mut helios_fast_miss_until: Option<Instant> = None;
                type FastSig = (Value, Value, Value, Option<Vec<[u8; 4]>>);
                let mut last_sig: Option<FastSig> = None;
                let mut ring_animating = false;
                const REAL_MIN_EMIT: Duration = Duration::from_millis(33);
                const REAL_RING_ACTIVE: Duration = Duration::from_millis(40);
                const REAL_QUIET: Duration = Duration::from_millis(150);
                const REAL_HEARTBEAT: Duration = Duration::from_secs(1);
                loop {
                    if cached_reader.is_none() {
                        cached_reader = lock(&core.boards().hardware).get(&read_at).cloned();
                    }
                    let reader = &cached_reader;
                    if followed.is_none()
                        && let Some(reader) = reader
                    {
                        let snap = reader.snapshot().await;
                        followed = follow_orientation(reader, &snap);
                    }
                    let current = match (&followed, reader) {
                        (Some(followed), Some(reader)) if followed.session == reader.session() => {
                            Some(Arc::clone(&followed.state))
                        }
                        _ => None,
                    };
                    let pushed = current.clone();
                    let quiet = if real {
                        if ring_animating {
                            REAL_RING_ACTIVE
                        } else {
                            REAL_QUIET
                        }
                    } else if pushed.is_some() {
                        PUSH_QUIET
                    } else {
                        READ_EVERY
                    };
                    let sample = async {
                        match &pushed {
                            Some(state) => state.wake.notified().await,
                            None => std::future::pending().await,
                        }
                    };
                    tokio::select! {
                        changed = rx.changed() => {
                            if changed.is_err() {
                                return;
                            }
                            followed = None;
                            break;
                        }
                        () = sample => {
                            if real && last_real_emit.is_some_and(|t| t.elapsed() < REAL_MIN_EMIT) {
                                continue;
                            }
                            if let Some(reader) = reader {
                                let snap = reader.snapshot().await;
                                let synced = lock(&core.boards().ring_pixels).get(&id).cloned();
                                let ring_px = if snap.connection == Connection::Live {
                                    read_live_ring_pixels(
                                        handle.as_ref(),
                                        &helios_fast_topic,
                                        synced,
                                        &mut helios_fast_miss_until,
                                    )
                                    .await
                                } else {
                                    None
                                };
                                let frame = stamped(fast_json(&snap), current.as_deref());
                                let next_sig = (
                                    frame.get("live").cloned().unwrap_or(Value::Null),
                                    frame.get("imu").cloned().unwrap_or(Value::Null),
                                    frame.get("scalars").cloned().unwrap_or(Value::Null),
                                    ring_px.clone(),
                                );
                                let ring_changed = last_sig.as_ref().is_none_or(|p| p.3 != next_sig.3);
                                let payload_changed = last_sig.as_ref() != Some(&next_sig);
                                ring_animating = ring_changed;
                                let heartbeat_due = last_real_emit.is_none_or(|t| t.elapsed() >= REAL_HEARTBEAT);
                                if !real || payload_changed || heartbeat_due {
                                    last_sig = Some(next_sig);
                                    core.publish(&fast_key, with_ring_pixels(frame, ring_px));
                                    if real {
                                        last_real_emit = Some(Instant::now());
                                    }
                                }
                            }
                        }
                        () = tokio::time::sleep(quiet) => {
                            cached_reader = lock(&core.boards().hardware).get(&read_at).cloned();
                            if let Some(reader) = &cached_reader {
                                let snap = reader.snapshot().await;
                                if real || pushed.is_some() {
                                    let synced = lock(&core.boards().ring_pixels).get(&id).cloned();
                                    let ring_px = if snap.connection == Connection::Live {
                                        read_live_ring_pixels(
                                            handle.as_ref(),
                                            &helios_fast_topic,
                                            synced,
                                            &mut helios_fast_miss_until,
                                        )
                                        .await
                                    } else {
                                        None
                                    };
                                    let frame = stamped(fast_json(&snap), current.as_deref());
                                    let next_sig = (
                                        frame.get("live").cloned().unwrap_or(Value::Null),
                                        frame.get("imu").cloned().unwrap_or(Value::Null),
                                        frame.get("scalars").cloned().unwrap_or(Value::Null),
                                        ring_px.clone(),
                                    );
                                    let ring_changed = last_sig.as_ref().is_none_or(|p| p.3 != next_sig.3);
                                    let payload_changed = last_sig.as_ref() != Some(&next_sig);
                                    ring_animating = ring_changed;
                                    let heartbeat_due = last_real_emit.is_none_or(|t| t.elapsed() >= REAL_HEARTBEAT);
                                    if !real || payload_changed || heartbeat_due {
                                        last_sig = Some(next_sig);
                                        core.publish(&fast_key, with_ring_pixels(frame, ring_px));
                                        if real {
                                            last_real_emit = Some(Instant::now());
                                        }
                                    }
                                }
                                if current.is_none() {
                                    followed = follow_orientation(reader, &snap);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Reads one board until nobody asks for it any more.
async fn read(core: Core, first: Target) {
    let id = first.id.clone();
    let topic = topic(&id);
    let mut history = History::default();
    let mut read_at = String::new();
    let mut catalog: Option<Vec<Action>> = None;
    let mut slots: Value = Value::Null;
    let mut pv_cameras: Option<Vec<Value>> = None;
    let mut tick: u64 = 0;
    let (fast_tx, fast_rx) = watch::channel(FastSource::Idle);
    let fast_task = tokio::spawn(stream_fast(core.clone(), id.clone(), fast_rx));
    let mut last_fast: (u8, String) = (0, String::new());
    loop {
        // Set by a read whose topics' first samples are on their way: the next read comes soon.
        let mut soon = false;
        let (dirty, reads, said, following) = {
            let mut open = lock(&core.boards().open);
            let Some(entry) = open.get(&id) else { break };
            if entry.asked.elapsed() > KEEP_FOR {
                open.remove(&id);
                break;
            }
            (
                Arc::clone(&entry.dirty),
                Arc::clone(&entry.reads),
                entry.said.clone(),
                entry.install.clone(),
            )
        };
        let number = {
            let mut number = 0;
            reads.send_modify(|reads| {
                reads.started += 1;
                number = reads.started;
            });
            number
        };
        // The record may have moved to another link or address since the page opened.
        let Ok(target) = target(&core, &id) else {
            break;
        };
        let handle = handle(&core, &target);
        // No reach through Orion: there is nothing more to read than this.
        let no_reach = handle.is_none();
        let mut answered = no_reach;
        let mut slots_read = no_reach;
        let mut restarting = false;
        let mut view = json!({
            "id": id,
            "reach": if handle.is_some() { "orion" } else { "none" },
            "said": said.map(|said| json!({ "what": said.what, "ok": said.ok, "words": said.words, "at_ms": said.at_ms })),
            "read_ms": now_ms(),
            "read": number,
        });
        let hosted_fast = target
            .hosted
            .clone()
            .and_then(|resource| handle.clone().map(|h| (h, resource)));
        if let (Some(handle), Some(resource)) = (&handle, &target.hosted) {
            hosted_view(&core, &id, resource, handle, &mut history, &mut view).await;
            answered = true;
            slots_read = true;
        } else if let Some(ref handle) = handle {
            let found = matches!(handle.presence(), Presence::Found(_));
            // A call that the board keeps answering busy is being sent again, with no end of its
            // own: said on the page with how long so far, so nobody waits on a silent button, and
            // stopped from there (`board.busy.stop`).
            if let Some(wait) = *handle.busy_wait().borrow() {
                view["busy"] = json!({ "for_s": wait.since.elapsed().as_secs() });
            }
            if read_at != target.address {
                read_at.clone_from(&target.address);
                history = History::default();
            }
            let reader = Arc::clone(
                lock(&core.boards().hardware)
                    .entry(target.address.clone())
                    .or_insert_with(|| {
                        Arc::new(Hardware::new(handle.clone(), target.link.clone()))
                    }),
            );
            let snapshot = reader.snapshot().await;
            soon = snapshot.first_samples_due;
            let live = snapshot.connection == Connection::Live;
            core.publish(&fast_topic(&id), fast_json(&snapshot));
            view["connection"] = match &snapshot.connection {
                Connection::Live => json!({ "live": true }),
                Connection::Stale { since, reason } => json!({
                    "live": false,
                    "reason": reason,
                    "stale_ms": u64::try_from(since.elapsed().as_millis()).unwrap_or(u64::MAX),
                }),
            };
            view["hardware"] = hardware_json(&snapshot, &mut history, live);
            view["health"] = health_json(&snapshot);
            // The board API's settings (Brightness on the page), when the board has helios-api: its resource's topic.
            if found {
                view["board_settings"] =
                    helios_settings(handle, &crate::helios::resource_name(&id)).await;
            }
            if pv_cameras.is_none() && *core.mode() == crate::core::Mode::Real {
                pv_cameras = Some(probe_pv_mjpeg_streams(&target.address).await);
            }
            let mut cams = cameras_json(&snapshot);
            if let (Some(arr), Some(extra)) = (cams.as_array_mut(), pv_cameras.as_ref()) {
                arr.extend(extra.iter().cloned());
            }
            view["cameras"] = cams;
            let ring_resource = snapshot.devices.iter().find_map(|d| {
                (d.listed
                    && d.contracts
                        .iter()
                        .filter_map(|c| c.tag.get())
                        .any(|t| t.starts_with("pixels/") || t.starts_with("indicator/")))
                .then(|| d.name.clone())
            });
            let live_ring_frame = if let Some(res) = ring_resource.as_deref() {
                reader
                    .read_frame(&format!("{res}.values"), "frame")
                    .await
                    .ok()
                    .flatten()
            } else {
                None
            };
            let synced_ring = lock(&core.boards().ring_pixels).get(&id).cloned();
            let ring = ring_json(
                &snapshot,
                live_ring_frame.as_deref(),
                synced_ring.as_deref(),
            );
            let has_ring = !ring.is_null();
            view["ring"] = ring;
            view["logs"] = Value::Array(
                snapshot
                    .logs
                    .iter()
                    .rev()
                    .take(LOG_LINES)
                    .map(|line| {
                        // The line's time is the board's monotonic clock: with the board's clock
                        // synced it is a wall time, else only the time since the board started.
                        let wall_ms = snapshot.clock.wall_ns(line.time).map(|ns| ns / 1_000_000);
                        json!({ "wall_ms": wall_ms, "boot_ms": line.time / 1_000_000, "text": line.text })
                    })
                    .collect(),
            );
            view["logs_missed"] = json!(snapshot.logs_missed);

            // What the board offers to run: the methods its devices describe, under the devices its
            // resource list gives a `call`. Read with every sample, so a device that comes or goes
            // is seen; the descriptions are the session's kept ones, so no device is asked for it.
            if found {
                match BoardActions::new(handle.clone()).catalog().await {
                    Ok(list) => catalog = Some(list.actions().to_vec()),
                    Err(error) => {
                        catalog = None;
                        view["actions_error"] = json!(action_words(&error));
                    }
                }
            }
            let has_locate_action = catalog
                .as_deref()
                .is_some_and(|list| list.iter().any(|a| a.name == "locate"));
            view["can_locate"] = json!(has_locate_action || has_ring);
            view["actions"] = catalog.as_deref().map_or(Value::Null, actions_json);

            // Slots: every other read, and at once after a call that changed them.
            let board_slots = slots_of(handle.clone(), &target);
            answered = found && live && !soon;
            if found && (tick.is_multiple_of(2) || slots.is_null()) {
                slots_read = live;
                slots = match target.capabilities.reading(CapabilityKind::Slots) {
                    Granted::NotGranted => json!({ "state": "none" }),
                    Granted::NotReported => json!({ "state": "not-reported" }),
                    Granted::Granted => match board_slots.list().await {
                        Ok(list) => {
                            // Lemnos says `rebooting` from the trial call until the trial is
                            // confirmed or falls back: while the board still runs another slot, the
                            // trial's restart has not happened yet. board: Lemnos b32cff0d
                            // drivers/system-slots/src/lib.rs:2669 (set), resolve.rs:457,477,489 (left).
                            restarting = list.state == "rebooting"
                                && !list.trial_slot.is_empty()
                                && list.running != list.trial_slot;
                            if let Some(default) = list.get(&list.default) {
                                let changed = lock(&core.boards().defaults)
                                    .insert(id.clone(), default.version.clone())
                                    .as_deref()
                                    != Some(default.version.as_str());
                                if changed {
                                    core.republish_inventory();
                                }
                            }
                            let mut read = json!({ "state": "ok", "list": slots_json(&list) });
                            // The boot history, read with the list: Last boots on the page.
                            match board_slots.boots().await {
                                Ok(boots) => read["boots"] = boots_json(&boots),
                                Err(error) => read["boots_error"] = json!(slot_words(&error)),
                            }
                            read
                        }
                        Err(error) => json!({ "state": "error", "error": slot_words(&error) }),
                    },
                };
            }
            view["slots"] = slots.clone();
            if let Some(following) = following
                && let Some(Some(installs)) = core.boards().installs.get()
                && let Some(stage) = installs.stage(following.job)
            {
                view["install"] = stage_json(&stage, &following.file);
                view["install"]["title"] =
                    json!(install_title(installs.version(following.job).as_deref()));
                // Refused for another product than the board runs: the page offers to send it again keeping the data.
                if let Some((image, running)) = installs.other_product(following.job) {
                    view["install"]["other_product"] =
                        json!({ "image": image, "running": running });
                }
                // An install that is waiting out a busy board says so in its own line, in the chip's
                // words: one story on the page, not "starting" beside a chip that says busy.
                if let Some(busy) = view.get("busy").cloned()
                    && view["install"]["final"] == json!(false)
                {
                    view["install"]["busy"] = json!(format!(
                        "the board is busy; trying again ({} s so far)",
                        busy["for_s"]
                    ));
                }
            }
        }
        core.publish(&topic, view);
        reads.send_modify(|reads| {
            reads.published = number;
            reads.answered = answered;
            if slots_read {
                reads.slots = number;
                reads.restarting = restarting;
            }
        });
        // A soon read is not a tick: the slots' every-other-read pace stays at READ_EVERY's.
        if !soon {
            tick += 1;
        }
        let wait = if soon { READ_SOON } else { READ_EVERY };
        let real = *core.mode() == crate::core::Mode::Real;
        let next_fast = if let Some((handle, resource)) = hosted_fast {
            FastSource::Hosted { handle, resource }
        } else if !no_reach && !soon && !read_at.is_empty() {
            FastSource::Orion {
                read_at: read_at.clone(),
                handle: handle.clone(),
                real,
            }
        } else {
            FastSource::Idle
        };
        let next_key = next_fast.key();
        if last_fast.0 != next_key.0 || last_fast.1 != next_key.1 {
            last_fast = (next_key.0, next_key.1.to_owned());
            let _ = fast_tx.send(next_fast);
        }
        tokio::select! {
            () = tokio::time::sleep(wait) => {}
            () = dirty.notified() => { slots = Value::Null; }
        }
    }
    drop(fast_tx);
    let _ = fast_task.await;
    core.retire(&fast_topic(&id));
    core.retire(&topic);
}

/// What a board's followed orientation (or IMU) devices last did: the newest sample's time, as the board took it
/// (its own clock, microseconds; 0 before the first), and a wake told of each new sample.
struct FollowState {
    sampled_us: AtomicU64,
    wake: Notify,
}

/// A watch on a board's orientation devices (`follow_orientation`), for the session it is on.
struct Followed {
    session: u64,
    state: Arc<FollowState>,
}

/// `frame` (a live `fast_json` frame) with the time its IMU's newest sample was taken (`imu_sample_us`, the board's
/// clock): the fast topic sends the last reading again between samples, and only this time tells the page whether
/// a sample is new. Unchanged when nothing is followed or no sample came yet.
fn stamped(mut frame: Value, followed: Option<&FollowState>) -> Value {
    let us = followed.map_or(0, |state| state.sampled_us.load(Ordering::SeqCst));
    if us > 0 && frame["live"].as_bool() == Some(true) {
        frame["imu_sample_us"] = json!(us);
    }
    frame
}

/// Follows the orientation devices of `snapshot` (a contract `orientation/…`) on `reader`'s session:
/// the returned state keeps the time of each new sample (the board's own) and wakes on it, for the session
/// whose number comes with it. A board with no orientation device has its IMU followed instead
/// (`accelerometer/…` or `gyroscope/…`, from which the 3D view fuses its own orientation), so its view moves on
/// each sample too. `None` when the board has neither, or the session is not up.
fn follow_orientation(reader: &Hardware, snapshot: &Snapshot) -> Option<Followed> {
    let with = |prefixes: &[&str]| -> Vec<String> {
        snapshot
            .devices
            .iter()
            .filter(|device| {
                device.contracts.iter().any(|contract| {
                    contract
                        .tag
                        .get()
                        .is_some_and(|tag| prefixes.iter().any(|p| tag.starts_with(p)))
                })
            })
            .map(|device| device.name.clone())
            .collect()
    };
    let mut resources = with(&["orientation/"]);
    if resources.is_empty() {
        resources = with(&["accelerometer/", "gyroscope/"]);
    }
    // A device with no IMU contract whose readings `fast_json` still takes as the IMU's axes (by their names) is
    // followed too: else the 3D view of such a board moves only at the full read's pace (1 Hz in the simulation).
    if resources.is_empty() {
        resources = snapshot
            .devices
            .iter()
            .filter(|device| {
                device
                    .readings
                    .iter()
                    .any(|reading| is_imu_axis(&reading.name))
            })
            .map(|device| device.name.clone())
            .collect();
    }
    if resources.is_empty() {
        return None;
    }
    let state = Arc::new(FollowState {
        sampled_us: AtomicU64::new(0),
        wake: Notify::new(),
    });
    let told = Arc::downgrade(&state);
    // A device's readings are its `<resource>.values` topic; its status and description topics are not samples.
    let topics: Vec<String> = resources
        .iter()
        .map(|resource| format!("{resource}.values"))
        .collect();
    let session = reader
        .watch_sample_times(topics, move |taken_ns| {
            told.upgrade().is_some_and(|state| {
                state
                    .sampled_us
                    .store((taken_ns / 1000).max(1), Ordering::SeqCst);
                state.wake.notify_one();
                true
            })
        })
        .ok()?;
    Some(Followed { session, state })
}

/// The page of a device a host serves (a microcontroller on the app's local server), from its resource, its
/// port, and the HeliOS board topics/calls it offers: hardware (from `<resource>.board` or paginated
/// `board.hardware`, falling back to live `board_fast` scalars), cameras, LED ring, slots, actions, health,
/// settings, live `board_fast:<id>` telemetry, and its port's last fault. Nothing of the host itself is read.
async fn hosted_view(
    core: &Core,
    id: &str,
    resource: &str,
    handle: &Handle,
    history: &mut History,
    view: &mut Value,
) {
    let found = matches!(handle.presence(), Presence::Found(_));
    let offers = if found {
        crate::helios::offers(handle, id).await
    } else {
        Ok(Vec::new())
    };
    let port = core.device_ports().port_of(resource);
    let fault = core
        .device_ports()
        .ports()
        .into_iter()
        .find(|seen| port.as_ref().is_some_and(|port| port.path == seen.path))
        .and_then(|port| port.last_fault);
    view["connection"] = match &offers {
        Ok(offers) if offers.is_empty() => {
            json!({ "live": false, "reason": "the board is not served on its port now" })
        }
        Ok(_) => json!({ "live": true }),
        Err(reason) => json!({ "live": false, "reason": reason }),
    };
    let offers = offers.unwrap_or_default();
    view["can_locate"] = json!(offers.iter().any(|call| call == "board.locate"));

    let (fast_raw, settings, board_entry) = if found {
        (
            helios_sample(handle, format!("{resource}.{HELIOS_FAST}")).await,
            helios_settings(handle, resource).await,
            helios_board(handle, resource).await,
        )
    } else {
        (None, Value::Null, None)
    };

    let fast = fast_raw.as_deref().map_or(Value::Null, fast_of);
    if let Some(bytes) = fast_raw.as_deref()
        && let Some(frame) = hosted_fast_frame(bytes, resource)
    {
        core.publish(&fast_topic(id), frame);
    }

    let last_panic = board_entry
        .as_ref()
        .and_then(|board| board["last_panic"].as_str())
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned);
    if let Some(text) = &last_panic {
        note_last_panic(core, id, text);
    }

    let mut raw_hardware: Vec<Value> = board_entry
        .as_ref()
        .and_then(|board| board["hardware"].as_array())
        .cloned()
        .unwrap_or_default();
    if found && raw_hardware.is_empty() && offers.iter().any(|call| call == "board.hardware") {
        raw_hardware = fetch_hosted_hardware(handle, id).await;
    }

    let shown_name = board_entry
        .as_ref()
        .and_then(|board| board["shown"].as_str())
        .filter(|name| !name.is_empty());
    let fast_scalars = fast["scalars"].as_object();
    view["hardware"] =
        hosted_hardware_json(&raw_hardware, resource, shown_name, fast_scalars, history);

    let board_cameras = board_entry
        .as_ref()
        .and_then(|board| board["cameras"].as_array())
        .filter(|items| !items.is_empty());
    if let Some(cameras) = board_cameras {
        view["cameras"] = Value::Array(cameras.clone());
    } else if offers.iter().any(|call| call == "board.camera.frame") {
        view["cameras"] = json!([{
            "id": "camera",
            "name": format!("{resource}.camera"),
            "kind": "topic",
            "topic": format!("{resource}.camera"),
            "field": "frame",
            "source": "Board camera",
        }]);
    }
    if let Some(ring) = board_entry
        .as_ref()
        .map(|board| &board["ring"])
        .filter(|value| value.is_object())
    {
        view["ring"] = ring.clone();
    }
    if let Some(health) = board_entry
        .as_ref()
        .map(|board| &board["health"])
        .filter(|value| value.is_object())
    {
        view["health"] = health.clone();
    }
    view["slots"] = board_entry
        .as_ref()
        .map(|board| &board["slots"])
        .filter(|value| value.is_object())
        .cloned()
        .unwrap_or_else(
            || json!({ "state": if board_entry.is_some() { "none" } else { "not-reported" } }),
        );
    view["actions"] = board_entry
        .as_ref()
        .and_then(|board| board["actions"].as_array())
        .map_or(Value::Null, |items| Value::Array(items.clone()));

    view["board_settings"] = settings;
    view["hosted"] = json!({
        "resource": resource,
        "offers": offers,
        "port": port.as_ref().map(|port| port.path.clone()),
        "last_fault": fault,
        "last_panic": last_panic,
        "fast": fast,
    });
    view["logs"] = json!([]);
}

/// A HeliOS board's live numbers, the topic `<resource>.board_fast` (HeliOS api/board.toml `shape.board_fast`): one
/// JSON field with `ts_ms` (the board's milliseconds since it started), `live`, `imu`, `scalars` and `pipeline`.
const HELIOS_FAST: &str = "board_fast";
/// A HeliOS board's UI settings, the topic `<resource>.settings` (board.toml `shape.settings`): one JSON field.
const HELIOS_SETTINGS: &str = "settings";
/// A HeliOS board's entry, the topic `<resource>.board` (board.toml `shape.board`): one JSON field.
const HELIOS_BOARD: &str = "board";

/// The newest `<resource>.board` JSON object (HeliOS api/board.toml `shape.board`), or None before the first sample.
async fn helios_board(handle: &Handle, resource: &str) -> Option<Value> {
    let bytes = helios_sample(handle, format!("{resource}.{HELIOS_BOARD}")).await?;
    serde_json::from_slice::<Value>(&bytes)
        .ok()
        .filter(Value::is_object)
}

/// Paginated `board.hardware` fetch for a hosted board that advertises `board.hardware` (bounded to 16 pages).
async fn fetch_hosted_hardware(handle: &Handle, id: &str) -> Vec<Value> {
    let mut out = Vec::new();
    let mut after = String::new();
    for _ in 0..16 {
        let Ok(page) =
            crate::helios::call(handle, id, "board.hardware", &json!({ "after": after })).await
        else {
            break;
        };
        if let Some(items) = page["hardware"].as_array() {
            out.extend(items.iter().cloned());
        }
        match page["next"].as_str().filter(|next| !next.is_empty()) {
            Some(next) if next != after => after = next.to_owned(),
            _ => break,
        }
    }
    out
}

/// Builds a `board_fast:<id>` frame from a hosted board's `<resource>.board_fast` sample so live IMU viewers
/// and high-rate scalar charts work identically on hosted MCUs and Linux boards.
fn hosted_fast_frame(bytes: &[u8], resource: &str) -> Option<Value> {
    let sample = serde_json::from_slice::<Value>(bytes).ok()?;
    if sample["live"].as_bool() != Some(true) {
        return None;
    }
    let ts_ms = sample["ts_ms"].as_u64()?;
    let mut scalars = serde_json::Map::new();
    if let Some(map) = sample["scalars"].as_object() {
        for (name, value) in map {
            if value.is_number() {
                scalars.insert(name.clone(), value.clone());
                scalars.insert(format!("{resource}:{name}"), value.clone());
            }
        }
    }
    let imu = sample.get("imu").filter(|value| value.is_object());
    let imu_json = json!({
        "quat": imu.and_then(|v| v.get("quat")).cloned().unwrap_or(Value::Null),
        "accel": imu.and_then(|v| v.get("accel")).cloned().unwrap_or(Value::Null),
        "gyro": imu.and_then(|v| v.get("gyro")).cloned().unwrap_or(Value::Null),
        "mag": imu.and_then(|v| v.get("mag")).cloned().unwrap_or(Value::Null),
        "euler": imu.and_then(|v| v.get("euler")).cloned().unwrap_or(Value::Null),
        "euler_fused": imu.and_then(|v| v["euler_fused"].as_bool()).unwrap_or(false),
    });
    let mut frame = json!({
        "ts_ms": ts_ms,
        "live": true,
        "imu": imu_json,
        "scalars": scalars,
        "pipeline": sample.get("pipeline").cloned().unwrap_or(Value::Null),
    });
    if let Some(ring_px) = sample.get("ring_pixels").filter(|v| v.is_array())
        && let Some(obj) = frame.as_object_mut()
    {
        obj.insert("ring_pixels".into(), ring_px.clone());
    }
    Some(frame)
}

/// The unit a reading's own name ends in.
fn infer_scalar_unit(name: &str) -> Option<&'static str> {
    let lo = name.to_ascii_lowercase();
    if lo.ends_with("_c") {
        Some("°C")
    } else if lo.ends_with("_ms") {
        Some("ms")
    } else if lo.ends_with("_us") {
        Some("µs")
    } else if lo.ends_with("_kb") {
        Some("KB")
    } else if lo.ends_with("_kib") {
        Some("KiB")
    } else if lo.ends_with("_mb") {
        Some("MB")
    } else if lo.ends_with("_mib") {
        Some("MiB")
    } else if lo == "fps" || lo.ends_with("_fps") {
        Some("fps")
    } else if lo.ends_with("_hz") {
        Some("Hz")
    } else if lo.ends_with("_v") {
        Some("V")
    } else if lo.ends_with("_a") {
        Some("A")
    } else if lo.ends_with("_w") {
        Some("W")
    } else if lo.ends_with("_pct") || lo.ends_with("_percent") {
        Some("%")
    } else {
        None
    }
}

/// Normalizes hosted hardware entries into the `BoardDevice[]` shape `HardwareCharts` expects, maintaining
/// rolling history for numeric readings. When the board has not published hardware entries yet, falls back
/// to its live `board_fast` scalars so the Hardware tab always renders real telemetry.
fn hosted_hardware_json(
    raw: &[Value],
    resource: &str,
    shown_name: Option<&str>,
    fast_scalars: Option<&serde_json::Map<String, Value>>,
    history: &mut History,
) -> Value {
    if !raw.is_empty() {
        let devices: Vec<Value> = raw
            .iter()
            .filter_map(|entry| {
                let obj = entry.as_object()?;
                let name = obj.get("name").and_then(Value::as_str)?.to_owned();
                let shown = obj
                    .get("shown")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&name)
                    .to_owned();
                let kind = obj
                    .get("kind")
                    .and_then(Value::as_str)
                    .map(str::to_owned);
                let health = obj
                    .get("health")
                    .and_then(|h| h.as_str().or_else(|| h.get("status").and_then(Value::as_str)))
                    .map(str::to_owned);
                let health_reason = obj
                    .get("health_reason")
                    .and_then(Value::as_str)
                    .or_else(|| {
                        obj.get("health")
                            .and_then(|h| h.get("reason").and_then(Value::as_str))
                    })
                    .map(str::to_owned);
                let contracts = obj
                    .get("contracts")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                let readings: Vec<Value> = obj
                    .get("readings")
                    .and_then(Value::as_array)
                    .map(|list| {
                        list.iter()
                            .filter_map(|r| {
                                let ro = r.as_object()?;
                                let rname = ro.get("name").and_then(Value::as_str)?;
                                let mut number = ro.get("number").and_then(Value::as_f64);
                                let mut text =
                                    ro.get("text").and_then(Value::as_str).map(str::to_owned);
                                let mut unit =
                                    ro.get("unit").and_then(Value::as_str).map(str::to_owned);
                                if number.is_none()
                                    && text.is_none()
                                    && let Some(val) = ro.get("value")
                                {
                                    if let Some(n) = val.as_f64() {
                                        number = Some(n);
                                    } else if let Some(s) = val.as_str() {
                                        let trimmed = s.trim();
                                        let mut parts = trimmed.split_whitespace();
                                        if let Some(first) = parts.next()
                                            && let Ok(parsed) = first.parse::<f64>()
                                            && parsed.is_finite()
                                        {
                                            number = Some(parsed);
                                            if unit.is_none() {
                                                let rest: Vec<&str> = parts.collect();
                                                if !rest.is_empty() {
                                                    unit = Some(rest.join(" "));
                                                }
                                            }
                                        } else {
                                            text = Some(trimmed.to_owned());
                                        }
                                    }
                                }
                                if unit.is_none() && number.is_some() {
                                    unit = infer_scalar_unit(rname).map(str::to_owned);
                                }
                                let hist: Vec<f64> = ro
                                    .get("history")
                                    .and_then(Value::as_array)
                                    .map(|arr| {
                                        arr.iter().filter_map(Value::as_f64).collect::<Vec<f64>>()
                                    })
                                    .filter(|h| !h.is_empty())
                                    .unwrap_or_else(|| {
                                        number.map_or_else(Vec::new, |n| {
                                            history.note(&name, rname, n)
                                        })
                                    });
                                Some(json!({
                                    "name": rname,
                                    "number": number,
                                    "text": text,
                                    "unit": unit,
                                    "kind": ro.get("kind").cloned().unwrap_or(Value::Null),
                                    "item": ro.get("item").cloned().unwrap_or(Value::Null),
                                    "low": ro.get("low").cloned().unwrap_or(Value::Null),
                                    "high": ro.get("high").cloned().unwrap_or(Value::Null),
                                    "warn_low": ro.get("warn_low").cloned().unwrap_or(Value::Null),
                                    "warn_high": ro.get("warn_high").cloned().unwrap_or(Value::Null),
                                    "settable": ro.get("settable").cloned().unwrap_or(Value::Null),
                                    "history": hist,
                                }))
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                Some(json!({
                    "name": name,
                    "shown": shown,
                    "bus": obj.get("bus").cloned().unwrap_or(Value::Null),
                    "kind": kind,
                    "state": obj.get("state").cloned().unwrap_or(Value::Null),
                    "reason": obj.get("reason").cloned().unwrap_or(Value::Null),
                    "health": health,
                    "health_reason": health_reason,
                    "contracts": contracts,
                    "listed": obj.get("listed").and_then(Value::as_bool).unwrap_or(true),
                    "not_answering_for": obj.get("not_answering_for").cloned().unwrap_or(Value::Null),
                    "readings": readings,
                }))
            })
            .collect();
        return Value::Array(devices);
    }

    let Some(scalars) = fast_scalars.filter(|map| !map.is_empty()) else {
        return json!([]);
    };
    let readings: Vec<Value> = scalars
        .iter()
        .filter_map(|(name, value)| {
            let n = value.as_f64().filter(|v| v.is_finite())?;
            let hist = history.note(resource, name, n);
            Some(json!({
                "name": name,
                "number": n,
                "text": Value::Null,
                "unit": infer_scalar_unit(name),
                "kind": Value::Null,
                "item": "value",
                "low": Value::Null,
                "high": Value::Null,
                "warn_low": Value::Null,
                "warn_high": Value::Null,
                "settable": false,
                "history": hist,
            }))
        })
        .collect();
    if readings.is_empty() {
        return json!([]);
    }
    json!([{
        "name": resource,
        "shown": shown_name.unwrap_or("Board Telemetry"),
        "bus": "usb",
        "kind": "mcu",
        "state": Value::Null,
        "reason": Value::Null,
        "health": Value::Null,
        "health_reason": Value::Null,
        "contracts": [],
        "listed": true,
        "not_answering_for": Value::Null,
        "readings": readings,
    }])
}

/// One app log line for each panic text a board says it ended its boot before with, the text whole on one line.
fn note_last_panic(core: &Core, id: &str, text: &str) {
    static NOTED: Mutex<BTreeSet<(String, String)>> = Mutex::new(BTreeSet::new());
    let new = lock(&NOTED).insert((id.to_owned(), text.to_owned()));
    if new {
        core.log()
            .breadcrumb(&format!("board {id}: previous boot panicked: {text:?}"));
    }
}

thread_local! {
    /// The subscription to each HeliOS board topic read on this client thread, by node address, session and topic.
    /// A new session of the same node subscribes again; the old session's subscriptions go.
    static HELIOS_SUBSCRIBED: std::cell::RefCell<BTreeMap<(String, u64, String), orion::topics::Subscriber>> =
        const { std::cell::RefCell::new(BTreeMap::new()) };
}

/// The newest sample of HeliOS board topic `topic` (`<resource>.<name>`, one JSON field), subscribed at the first
/// read. None until a sample has come.
pub(crate) async fn helios_sample(handle: &Handle, topic: String) -> Option<Vec<u8>> {
    let key = (handle.address().to_string(), handle.session(), topic);
    handle
        .with_client(move |orion| {
            HELIOS_SUBSCRIBED.with(|subscribed| {
                let mut subscribed = subscribed.borrow_mut();
                subscribed
                    .retain(|(address, session, _), _| *address != key.0 || *session == key.1);
                if !subscribed.contains_key(&key) {
                    let subscriber = orion.subscribe(&key.2)?;
                    subscribed.insert(key.clone(), subscriber);
                }
                Ok(subscribed.get_mut(&key).and_then(|subscriber| {
                    subscriber
                        .latest(orion::topics::FieldId(0))
                        .map(|sample| sample.payload.to_vec())
                }))
            })
        })
        .await
        .ok()
        .flatten()
}

/// The board's UI settings (an object), or null until its `settings` topic has said them. Every helios-api session
/// publishes each topic's data as it begins (HeliOS 9854579b `Served::current`), so the topic has a sample with no
/// setting ever changed, on a Lemnos board as on an MCU board.
async fn helios_settings(handle: &Handle, resource: &str) -> Value {
    helios_sample(handle, format!("{resource}.{HELIOS_SETTINGS}"))
        .await
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .filter(Value::is_object)
        .unwrap_or(Value::Null)
}

/// `ts_ms` and `scalars` of one `board_fast` sample, or null when it is not live or not the API's shape.
fn fast_of(bytes: &[u8]) -> Value {
    let Ok(sample) = serde_json::from_slice::<Value>(bytes) else {
        return Value::Null;
    };
    match (
        sample["live"].as_bool(),
        sample["ts_ms"].as_u64(),
        sample["scalars"].as_object(),
    ) {
        (Some(true), Some(ts_ms), Some(scalars)) => {
            let numbers: serde_json::Map<String, Value> = scalars
                .iter()
                .filter(|(_, value)| value.is_number())
                .map(|(name, value)| (name.clone(), value.clone()))
                .collect();
            json!({ "ts_ms": ts_ms, "scalars": numbers })
        }
        _ => Value::Null,
    }
}

/// Reads the open board `id` again, the slots too, and answers the number of the first read that
/// holds the board's answer once it is published (the view's `read`): a read that began after this
/// call, with the board answering (or not reached through Orion at all) and its slots read since,
/// and no trial's restart still to come (a board that said `rebooting` has restarted into the trial,
/// or it fell back). The click tests wait for it
/// (the UI bridge's `/ready`), so a test asks what the page shows only once the app has read the
/// board after the test's change, however slow the computer is.
///
/// # Errors
/// When the board is not open, or stops being read before the read is published.
pub async fn read_after(core: &Core, id: &str) -> Result<u64, CallError> {
    let (dirty, mut reads) = {
        let open = lock(&core.boards().open);
        let entry = open
            .get(id)
            .ok_or_else(|| CallError(format!("the board {id} is not open")))?;
        (Arc::clone(&entry.dirty), entry.reads.subscribe())
    };
    // A read already under way began before now: the one after it is the first that counts. The
    // board may be restarting or the app reconnecting: the wait lasts until a read holds the board's
    // answer, with its slots read since.
    let after = reads.borrow().started;
    dirty.notify_one();
    let published = reads
        .wait_for(|reads| {
            reads.published > after && reads.slots > after && reads.answered && !reads.restarting
        })
        .await
        .map_err(|_| CallError(format!("the board {id} stopped being read")))?
        .published;
    Ok(published)
}

/// Notes what a call said and wakes the board's reader, so the page shows it at once.
fn say(core: &Core, id: &str, what: &str, result: &Result<String, String>) {
    let (ok, words) = match result {
        Ok(words) => (true, words.trim()),
        Err(words) => (false, words.trim()),
    };
    let line = match (ok, words.is_empty()) {
        (true, true) => format!("{what}: done"),
        (false, true) => format!("{what}: failed"),
        (_, false) => format!("{what}: {words}"),
    };
    note(core, id, ok, line);
    if let Some(entry) = lock(&core.boards().open).get_mut(id) {
        entry.said = Some(Said {
            what: what.to_owned(),
            ok: result.is_ok(),
            words: match result {
                Ok(words) | Err(words) => words.clone(),
            },
            at_ms: now_ms(),
        });
        entry.dirty.notify_one();
    }
}

/// Keeps a line in the board's history, so it shows in Recent events and on the page after the
/// moment has passed.
fn note(core: &Core, id: &str, ok: bool, line: String) {
    if let Some(key) = DeviceKey::parse(id) {
        core.change_inventory(|inventory, now| inventory.note_action(&key, ok, line, now));
    }
}

fn finish(core: &Core, id: &str, what: &str, result: Result<String, String>) -> CallResult {
    say(core, id, what, &result);
    result.map(Value::String).map_err(CallError)
}

async fn installs(core: &Core) -> Result<Arc<SlotInstalls>, CallError> {
    let opened = core
        .boards()
        .installs
        .get_or_init(|| async {
            let sessions = core.sessions()?.clone();
            let dir = core.dirs()?.data.join("slot-installs");
            std::fs::create_dir_all(&dir).ok()?;
            SlotInstalls::open(
                dir.join("jobs.json"),
                sessions,
                core.events().clone(),
                // The jobs' own timing: a step bound past the board's commit ceiling, not the
                // engine's default, which ended an install the board was still committing.
                core.job_timing(),
                core.holds().clone(),
                String::new(),
                dir.join("scratch"),
            )
            .await
            .map_err(|error| {
                core.log()
                    .failed_call("slot-installs.open", "", &error.to_string());
            })
            .ok()
            .map(Arc::new)
        })
        .await;
    opened.clone().ok_or_else(|| {
        CallError("installs cannot be saved on this computer, so none is started".into())
    })
}

/// Follows a trial to its outcome in the background. The board decides; Atlas only reads.
fn follow_trial(core: &Core, id: &str, slots: BoardSlots, handle: Handle) {
    let (Some(follower), Some(key)) = (core.boards().follower.clone(), handle.node_key()) else {
        return;
    };
    let (core, id) = (core.clone(), id.to_owned());
    tokio::spawn(async move {
        if let Some(ended) = follower.follow(&slots, &handle, key).await {
            core.log()
                .breadcrumb(&format!("trial on {id} ended: {:?}", ended.state));
            if let Some((ok, line)) = ended.state.ended_line() {
                note(&core, &id, ok, line);
            }
            if let Some(entry) = lock(&core.boards().open).get(&id) {
                entry.dirty.notify_one();
            }
        }
    });
}

#[derive(Deserialize)]
struct OnBoard {
    id: String,
}

#[derive(Deserialize)]
struct OnSlot {
    id: String,
    slot: String,
}

/// The `board.*` calls.
pub async fn call(core: &Core, name: &str, arguments: Value) -> CallResult {
    match name {
        "board.open" => {
            let OnBoard { id } = args(name, arguments)?;
            open(core, &id)?;
            Ok(Value::Null)
        }
        "board.close" => {
            let OnBoard { id } = args(name, arguments)?;
            lock(&core.boards().open).remove(&id);
            Ok(Value::Null)
        }
        // A person stops waiting for a busy board: each call being sent again ends now, as the
        // refusal the board last gave, in the board's words.
        "board.busy.stop" => {
            let OnBoard { id } = args(name, arguments)?;
            let target = target(core, &id)?;
            if let Some(handle) = handle(core, &target) {
                handle.stop_busy();
            }
            Ok(Value::Null)
        }
        // Runs one short action the board offers, by its name in the list read from the board,
        // or directly as a node-level Orion action (e.g. `styx.*`, `daedalus.*`) when not in the
        // Lemnos device catalog.
        "board.action" => {
            #[derive(Deserialize)]
            struct Run {
                id: String,
                action: String,
                #[serde(default)]
                args: Option<Value>,
            }
            let Run {
                id,
                action,
                args: raw_args,
            } = args(name, arguments)?;
            let raw_payload: Vec<u8> = match &raw_args {
                None | Some(Value::Null) => Vec::new(),
                Some(Value::String(s)) => s.as_bytes().to_vec(),
                Some(other) => serde_json::to_vec(other).unwrap_or_default(),
            };
            let arg_words: Vec<String> = match raw_args {
                None | Some(Value::Null) => Vec::new(),
                Some(Value::String(s)) => s.split_whitespace().map(str::to_owned).collect(),
                Some(Value::Array(items)) => items
                    .into_iter()
                    .filter_map(|v| match v {
                        Value::String(s) => Some(s),
                        Value::Number(n) => Some(n.to_string()),
                        Value::Bool(b) => Some(b.to_string()),
                        _ => None,
                    })
                    .collect(),
                Some(other) => vec![other.to_string()],
            };
            let target = target(core, &id)?;
            let handle = connected(core, &target)?;
            let actions = BoardActions::new(handle.clone());
            core.log().breadcrumb(&format!("{action} on {id}"));
            let result = async {
                let catalog = actions.catalog().await.map_err(|e| action_words(&e))?;
                if let Some(entry) = catalog.get(&action) {
                    let asked = (actions.handle().session(), Instant::now());
                    let done = match actions.run(entry, &arg_words).await {
                        Ok(done) => done,
                        // A restart takes its own answer with it: the board's state decides.
                        Err(error) if action == REBOOT_ACTION && restart_in_doubt(&error) => {
                            let handle = actions.handle();
                            let restart =
                                follow_restart(handle, asked.0, asked.1, handle.lease_period())
                                    .await;
                            let words = format!(
                                "{} (its answer went with the restart: {})",
                                restart.words(),
                                action_words(&error)
                            );
                            return match restart {
                                Restart::Back { .. } => Ok(words),
                                Restart::Stayed(_) | Restart::Unwatched => Err(words),
                            };
                        }
                        Err(error) => return Err(action_words(&error)),
                    };
                    let output = String::from_utf8_lossy(&done.output).trim().to_owned();
                    Ok(if output.is_empty() {
                        done.detail
                    } else {
                        output
                    })
                } else if action.starts_with("styx.")
                    || action.starts_with("daedalus.")
                    || action.starts_with("eidos.")
                {
                    // Non-Lemnos Orion node service action (e.g. `styx.list`, `styx.controls`,
                    // `styx.modes`, `styx.set_control`, `styx.switch_mode`, `styx.set_preview`,
                    // `styx.record.*`). Pass exact UTF-8/JSON bytes untouched.
                    let out = run_orion_node_action(&handle, &action, &raw_payload).await?;
                    Ok(String::from_utf8_lossy(&out).trim().to_owned())
                } else {
                    Err(format!("this board does not offer {action}"))
                }
            }
            .await;
            finish(core, &id, &action, result)
        }
        "board.slots.default"
        | "board.slots.remove"
        | "board.slots.pin"
        | "board.slots.unpin"
        | "board.slots.trial"
        | "board.slots.confirm"
        | "board.slots.rollback" => {
            let OnSlot { id, slot } = args(name, arguments)?;
            let target = target(core, &id)?;
            let handle = connected(core, &target)?;
            let slots = slots_of(handle.clone(), &target);
            core.log().breadcrumb(&format!("{name} {slot} on {id}"));
            let result = match name {
                "board.slots.default" => slots.set_default(&slot, false).await,
                "board.slots.remove" => slots.remove(&slot, false).await,
                "board.slots.pin" => slots.set_starred(&slot, true).await,
                "board.slots.unpin" => slots.set_starred(&slot, false).await,
                // `slot` is the trial the page shows, for the words; the board confirms or rolls back
                // what it runs.
                "board.slots.confirm" => slots.confirm().await,
                "board.slots.rollback" => slots.roll_back().await,
                _ => match core.boards().follower.clone() {
                    Some(follower) => {
                        let started = follower
                            .start_trial(
                                &slots,
                                &handle,
                                TrialStart {
                                    id: &slot,
                                    keep_default: false,
                                    keep_old: false,
                                    force: false,
                                    now_ms: now_ms(),
                                },
                            )
                            .await
                            .map(drop);
                        follow_trial(core, &id, slots.clone(), handle.clone());
                        started
                    }
                    None => slots.start_trial(&slot, false, false, false).await,
                },
            };
            let what = match name.trim_start_matches("board.slots.") {
                "rollback" => "roll back",
                other => other,
            };
            finish(
                core,
                &id,
                &format!("{what} {slot}"),
                result.map(|()| String::new()).map_err(|e| slot_words(&e)),
            )
        }
        "board.slots.keep" => {
            #[derive(Deserialize)]
            struct Keep {
                id: String,
                keep: u32,
            }
            let Keep { id, keep } = args(name, arguments)?;
            let target = target(core, &id)?;
            let slots = slots_of(connected(core, &target)?, &target);
            let result = slots.set_keep(keep).await;
            finish(
                core,
                &id,
                &format!("keep last {keep}"),
                result.map(|()| String::new()).map_err(|e| slot_words(&e)),
            )
        }
        // Asks for the OS image (the same .img.xz a first flash writes) and installs its slot as a job.
        // Accepts an optional explicit `path` (e.g. from a downloaded release) or opens the file picker.
        // Answers null when no file was chosen.
        "board.slots.install" => {
            #[derive(Deserialize)]
            struct InstallArgs {
                id: String,
                #[serde(default)]
                path: Option<String>,
            }
            let InstallArgs { id, path } = args(name, arguments)?;
            install_slot(core, &id, path, false).await
        }
        // Sends the refused install again, its image the same, asking to keep the board's data under another
        // product (the person's explicit choice after the refusal said what it keeps).
        "board.slots.install.keep_data" => {
            let OnBoard { id } = args(name, arguments)?;
            let path = lock(&core.boards().open)
                .get(&id)
                .and_then(|entry| entry.install.as_ref().map(|following| following.path.clone()))
                .ok_or_else(|| CallError("no install to send again on this board".into()))?;
            install_slot(core, &id, Some(path.display().to_string()), true).await
        }
        // Clears a finished install's line from the page.
        "board.slots.install.dismiss" => {
            let OnBoard { id } = args(name, arguments)?;
            if let Some(entry) = lock(&core.boards().open).get_mut(&id) {
                entry.install = None;
                entry.dirty.notify_one();
            }
            Ok(Value::Null)
        }
        "board.slots.install.cancel" => {
            let OnBoard { id } = args(name, arguments)?;
            let job = lock(&core.boards().open)
                .get(&id)
                .and_then(|entry| entry.install.as_ref().map(|following| following.job));
            if let (Some(job), Some(Some(installs))) = (job, core.boards().installs.get()) {
                installs.cancel(job).await;
            }
            Ok(Value::Null)
        }
        "board.open_url" => {
            #[derive(Deserialize)]
            struct OpenUrl {
                url: String,
            }
            let OpenUrl { url } = args(name, arguments)?;
            if !url.starts_with("http://") && !url.starts_with("https://") {
                return Err(CallError(
                    "only http:// and https:// board URLs can be opened".into(),
                ));
            }
            core.log().breadcrumb(&format!("open board URL {url}"));
            core.opener().open(&url).map_err(CallError)?;
            Ok(Value::Null)
        }
        "board.camera.stream_url" => {
            #[derive(Deserialize)]
            struct StreamReq {
                id: String,
                topic: String,
                #[serde(default)]
                field: String,
            }
            let StreamReq { id, topic, field } = args(name, arguments)?;
            let target = target(core, &id)?;
            if target.hosted.is_some() || topic.trim().is_empty() {
                return Ok(json!({ "url": Value::Null }));
            }
            let _ = connected(core, &target)?;
            let port = crate::mjpeg::ensure_port(core).await.map_err(CallError)?;
            let field_name = if field.trim().is_empty() {
                "frame"
            } else {
                field.trim()
            };
            let url = format!(
                "http://127.0.0.1:{port}/mjpeg?id={}&topic={}&field={}",
                crate::mjpeg::percent_encode(&id),
                crate::mjpeg::percent_encode(topic.trim()),
                crate::mjpeg::percent_encode(field_name),
            );
            Ok(json!({ "url": url }))
        }
        "board.camera.stream_stats" => {
            #[derive(Deserialize)]
            struct StatsReq {
                id: String,
                topic: String,
                #[serde(default)]
                field: String,
            }
            let StatsReq { id, topic, field } = args(name, arguments)?;
            let field_name = if field.trim().is_empty() {
                "frame"
            } else {
                field.trim()
            };
            let key = crate::mjpeg::stats_key(&id, topic.trim(), field_name);
            match core.boards().mjpeg_stats().get(&key) {
                Some(stats) => serde_json::to_value(stats).map_err(|e| CallError(e.to_string())),
                None => Ok(Value::Null),
            }
        }
        "board.camera.frame" => {
            use base64::Engine as _;
            #[derive(Deserialize)]
            struct FrameReq {
                #[serde(default)]
                id: String,
                #[serde(default)]
                topic: String,
                #[serde(default)]
                field: String,
                #[serde(default)]
                url: Option<String>,
            }
            let FrameReq {
                id,
                topic,
                field,
                url,
            } = args(name, arguments)?;
            if let Some(http_url) = url.filter(|u| !u.trim().is_empty()) {
                let jpeg = fetch_http_mjpeg_frame(http_url.trim())
                    .await
                    .map_err(CallError)?;
                let encoded = base64::engine::general_purpose::STANDARD.encode(&jpeg);
                return Ok(json!({
                    "mime": "image/jpeg",
                    "data_base64": encoded,
                    "bytes": jpeg.len(),
                    "at_ms": now_ms(),
                }));
            }
            let target = target(core, &id)?;
            let handle = connected(core, &target)?;
            if target.hosted.is_some() {
                let mut answer = crate::helios::call(
                    &handle,
                    &id,
                    "board.camera.frame",
                    &json!({ "topic": topic, "field": field }),
                )
                .await
                .map_err(CallError)?;
                if let Some(obj) = answer.as_object_mut() {
                    if !obj.contains_key("mime") {
                        obj.insert("mime".into(), json!("image/jpeg"));
                    }
                    if !obj.contains_key("data_base64")
                        && let Some(data) = obj.get("data").cloned()
                    {
                        obj.insert("data_base64".into(), data);
                    }
                }
                return Ok(answer);
            }
            let reader = Arc::clone(
                lock(&core.boards().hardware)
                    .entry(target.address.clone())
                    .or_insert_with(|| {
                        Arc::new(Hardware::new(handle.clone(), target.link.clone()))
                    }),
            );
            let bytes = reader.read_frame(&topic, &field).await.map_err(CallError)?;
            match bytes {
                Some(data) => {
                    let (mime, img, header) = extract_image_payload(&data).ok_or_else(|| {
                        CallError(format!(
                            "camera frame on {topic} ({} bytes) is not a JPEG, PNG or WebP image, nor a Styx preview whose header reads",
                            data.len()
                        ))
                    })?;
                    let encoded = base64::engine::general_purpose::STANDARD.encode(img);
                    let preview = match header {
                        Some(header) => {
                            // Latency needs the board's clock compared with this computer's; a
                            // comparison that fails leaves it out and says why.
                            let (latency_ms, latency_unknown) = match header.capture_wall_ns {
                                None => (
                                    None,
                                    Some(
                                        "the board did not stamp the capture on its wall clock"
                                            .to_owned(),
                                    ),
                                ),
                                Some(capture) => match reader.clock_offset_ns().await {
                                    Ok(offset) => {
                                        let raw = preview_latency_ms(capture, offset, wall_now_ns());
                                        if raw.is_finite() && (-50.0..=2000.0).contains(&raw) {
                                            (Some(raw.max(0.0)), None)
                                        } else {
                                            (None, None)
                                        }
                                    }
                                    Err(reason) => (
                                        None,
                                        Some(format!(
                                            "the board's clock was not compared: {reason}"
                                        )),
                                    ),
                                },
                            };
                            json!({
                                "width": header.width,
                                "height": header.height,
                                "timestamp_ns": header.timestamp_ns,
                                "sequence": header.sequence,
                                "dropped": header.dropped,
                                // Styx writes 0 for what it does not know.
                                "fps_milli": (header.fps_milli != 0).then_some(header.fps_milli),
                                "exposure_us": (header.exposure_us != 0).then_some(header.exposure_us),
                                "gain_milli": (header.gain_milli != 0).then_some(header.gain_milli),
                                "capture_wall_ns": header.capture_wall_ns,
                                "latency_ms": latency_ms,
                                "latency_unknown": latency_unknown,
                            })
                        }
                        None => Value::Null,
                    };
                    Ok(json!({
                        "mime": mime,
                        "data_base64": encoded,
                        "bytes": img.len(),
                        "at_ms": now_ms(),
                        "preview": preview,
                    }))
                }
                None => Ok(Value::Null),
            }
        }
        "board.locate" => {
            let OnBoard { id } = args(name, arguments)?;
            let target = target(core, &id)?;
            // A board whose resource offers it (a HeliOS board's, a microcontroller's) flashes its own lights.
            if let Some(handle) = by_helios(core, &target, &id, name).await {
                core.log().breadcrumb(&format!("locate on {id}"));
                let result = crate::helios::call(&handle, &id, name, &json!({}))
                    .await
                    .map(|answer| {
                        answer
                            .as_str()
                            .map_or_else(|| answer.to_string(), str::to_owned)
                    });
                return finish(core, &id, "locate", result);
            }
            let handle = connected(core, &target)?;
            core.log().breadcrumb(&format!("locate on {id}"));
            let result = run_locate(handle).await;
            finish(core, &id, "locate", result)
        }
        "board.ring.get" => {
            let OnBoard { id } = args(name, arguments)?;
            let target = target(core, &id)?;
            let handle = connected(core, &target)?;
            let res = find_contract_resource(&handle, "pixels/1")
                .await
                .map_err(CallError)?;
            let Some(res) = res else {
                return Ok(Value::Null);
            };
            let pixel_count = call_device_method(&handle, &res, "pixels/1", "pixel_count", &[])
                .await
                .ok()
                .and_then(|b| String::from_utf8_lossy(&b).trim().parse::<usize>().ok())
                .map(|n| n.clamp(1, 256));
            let synced = lock(&core.boards().ring_pixels).get(&id).cloned();
            Ok(json!({
                "resource": res,
                "contract": "pixels/1",
                "pixel_count": pixel_count,
                "pixels": synced,
                "state_source": if synced.is_some() { "synced" } else { "not_reported" },
            }))
        }
        "board.ring.set" => {
            #[derive(Deserialize, serde::Serialize, Clone)]
            struct RingAnimFrame {
                pixels: Vec<[u8; 4]>,
                duration_ms: u32,
                #[serde(default, skip_serializing_if = "Option::is_none")]
                easing: Option<String>,
            }
            #[derive(Deserialize)]
            struct RingSetArgs {
                id: String,
                #[serde(default)]
                pixels: Option<Vec<[u8; 4]>>,
                #[serde(default)]
                look: Option<String>,
                #[serde(default)]
                frames: Option<Vec<RingAnimFrame>>,
                #[serde(default, rename = "loop")]
                loop_anim: Option<bool>,
                #[serde(default)]
                resource: Option<String>,
                /// How long the frame/animation shows where the board has an LED manager (seconds; 0: until it is released).
                #[serde(default)]
                hold_s: Option<u32>,
            }
            let RingSetArgs {
                id,
                pixels,
                look,
                frames,
                loop_anim,
                resource,
                hold_s,
            } = args(name, arguments)?;
            let look = look.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty());
            if let Some(ref px) = pixels
                && (px.is_empty() || px.len() > 256)
            {
                return Err(CallError(
                    "pixels must contain between 1 and 256 RGBW entries".into(),
                ));
            }
            if let Some(ref flist) = frames {
                if flist.is_empty() || flist.len() > 256 {
                    return Err(CallError(
                        "frames must contain between 1 and 256 animation frames".into(),
                    ));
                }
                for f in flist {
                    if f.pixels.is_empty() || f.pixels.len() > 256 {
                        return Err(CallError(
                            "each animation frame must contain between 1 and 256 RGBW entries"
                                .into(),
                        ));
                    }
                }
            }
            if pixels.is_none() && frames.is_none() && look.is_none() {
                return Err(CallError(
                    "board.ring.set requires `pixels`, `frames`, or `look`".into(),
                ));
            }
            let target = target(core, &id)?;
            // On a board with an LED manager (HeliOS docs/led-states.md) the manager holds the ring and refuses
            // any other writer: the frame/animation/look is asked of it.
            if let Some(handle) = by_helios(core, &target, &id, name).await {
                let mut payload = serde_json::Map::new();
                payload.insert("hold_s".into(), json!(hold_s.unwrap_or(60)));
                if let Some(ref px) = pixels {
                    payload.insert("pixels".into(), json!(px));
                }
                if let Some(ref lk) = look {
                    payload.insert("look".into(), json!(lk));
                }
                if let Some(ref flist) = frames {
                    payload.insert("frames".into(), json!(flist));
                    payload.insert("loop".into(), json!(loop_anim.unwrap_or(true)));
                }
                let answer = crate::helios::call(&handle, &id, name, &Value::Object(payload))
                    .await
                    .map_err(CallError)?;
                let preview_px = pixels
                    .clone()
                    .or_else(|| frames.as_ref().and_then(|f| f.first().map(|x| x.pixels.clone())));
                if let Some(ref px) = preview_px {
                    lock(&core.boards().ring_pixels).insert(id.clone(), px.clone());
                } else {
                    lock(&core.boards().ring_pixels).remove(&id);
                }
                let count = preview_px
                    .as_ref()
                    .map(Vec::len)
                    .or_else(|| answer["count"].as_u64().map(|n| n as usize))
                    .unwrap_or(0);
                return Ok(json!({
                    "ok": true,
                    "resource": answer["resource"],
                    "count": count,
                    "pixels": preview_px,
                    "animating": frames.as_ref().is_some_and(|f| f.len() > 1) || look.is_some(),
                }));
            }
            let fallback_px = pixels
                .or_else(|| frames.and_then(|mut f| f.drain(..).next().map(|x| x.pixels)))
                .ok_or_else(|| {
                    CallError(
                        "this board does not support native LED `look` patterns without HeliOS"
                            .into(),
                    )
                })?;
            let handle = connected(core, &target)?;
            let res = match resource {
                Some(r) if !r.trim().is_empty() => r,
                _ => find_contract_resource(&handle, "pixels/1")
                    .await
                    .map_err(CallError)?
                    .ok_or_else(|| {
                        CallError("this board has no addressable LED ring (pixels/1)".into())
                    })?,
            };
            let count = fallback_px.len();
            send_ring_pixels(&handle, &res, &fallback_px)
                .await
                .map_err(CallError)?;
            lock(&core.boards().ring_pixels).insert(id.clone(), fallback_px.clone());
            if let Some(entry) = lock(&core.boards().open).get(&id) {
                entry.dirty.notify_one();
            }
            Ok(json!({ "ok": true, "resource": res, "count": count, "pixels": fallback_px }))
        }
        "board.power_switch.set" => {
            #[derive(Deserialize)]
            struct PowerSwitchArgs {
                id: String,
                resource: String,
                on: bool,
            }
            let PowerSwitchArgs { id, resource, on } = args(name, arguments)?;
            if !resource.starts_with(lemnos::RESOURCE_PREFIX) {
                return Err(CallError(format!(
                    "`{resource}` is not a Lemnos device resource"
                )));
            }
            let target = target(core, &id)?;
            let handle = connected(core, &target)?;
            core.log().breadcrumb(&format!(
                "power_switch {resource} -> {} on {id}",
                if on { "on" } else { "off" }
            ));
            let arg = if on {
                b"true".as_slice()
            } else {
                b"false".as_slice()
            };
            let result = call_device_method(&handle, &resource, "power-switch/1", "set", arg)
                .await
                .map(|_| {
                    if on {
                        "turned on".to_owned()
                    } else {
                        "turned off".to_owned()
                    }
                });
            finish(
                core,
                &id,
                &format!(
                    "{} {}",
                    resource.trim_start_matches(lemnos::RESOURCE_PREFIX),
                    if on { "on" } else { "off" }
                ),
                result,
            )
        }
        "board.logs.fetch" => {
            #[derive(Deserialize)]
            struct LogsFetchArgs {
                id: String,
                #[serde(default)]
                limit: Option<usize>,
            }
            let LogsFetchArgs { id, limit } = args(name, arguments)?;
            let target = target(core, &id)?;
            let handle = connected(core, &target)?;
            let max_lines = limit.unwrap_or(300).clamp(20, 2000);
            fetch_root_logs(handle, max_lines).await.map_err(CallError)
        }
        "board.nt4.get" => {
            let OnBoard { id } = args(name, arguments.clone())?;
            let target = target(core, &id)?;
            if let Some(handle) = by_helios(core, &target, &id, name).await {
                return crate::helios::call(&handle, &id, name, &arguments)
                    .await
                    .map_err(CallError);
            }
            let is_sim = *core.mode() == Mode::Sim;
            let board_name = board_display_name(core, &target);
            if !is_sim {
                let now = connected(core, &target)?
                    .with_bridge(|orion| orion.nt4_config())
                    .await
                    .map_err(|e| {
                        CallError(format!("the board's NT4 settings were not read: {e}"))
                    })?;
                return serde_json::to_value(Nt4Config::from_orion(now))
                    .map_err(|e| CallError(e.to_string()));
            }
            let cfg = {
                let mut map = lock(&core.boards().nt4);
                map.entry(id.clone())
                    .or_insert_with(|| Nt4Config::sim(&board_name))
                    .clone()
            };
            serde_json::to_value(cfg).map_err(|e| CallError(e.to_string()))
        }
        "board.nt4.set" => {
            let OnBoard { id } = args(name, arguments.clone())?;
            let target = target(core, &id)?;
            if let Some(handle) = by_helios(core, &target, &id, name).await {
                return crate::helios::call(&handle, &id, name, &arguments)
                    .await
                    .map_err(CallError);
            }
            let patch: Nt4Patch = args(name, arguments)?;
            let selector = patch.selector()?;
            core.log().breadcrumb(&format!("board.nt4.set on {id}"));
            if *core.mode() != Mode::Sim {
                let handle = connected(core, &target)?;
                let now = handle
                    .with_bridge(move |orion| {
                        let mut whole = Nt4Config::from_orion(orion.nt4_config()?);
                        patch.apply(&mut whole, selector.clone());
                        let publish: Vec<&str> = whole.publish.iter().map(String::as_str).collect();
                        let accept: Vec<&str> = whole.accept.iter().map(String::as_str).collect();
                        orion.set_nt4_config(&Nt4ConfigUpdate {
                            server: whole.server.as_deref(),
                            name: Some(&whole.name),
                            period_ms: Some(whole.period_ms),
                            max_payload: Some(whole.max_payload),
                            publish: &publish,
                            accept: &accept,
                        })
                    })
                    .await
                    .map_err(|e| {
                        CallError(format!("the board did not take the NT4 change: {e}"))
                    })?;
                return serde_json::to_value(Nt4Config::from_orion(now)).map_err(|e| CallError(e.to_string()));
            }
            // The simulated node's comm core keeps no NT4 link: Orion's meaning is kept here.
            let board_name = board_display_name(core, &target);
            let cfg = {
                let mut map = lock(&core.boards().nt4);
                let entry = map
                    .entry(id)
                    .or_insert_with(|| Nt4Config::sim(&board_name));
                patch.apply(entry, selector);
                entry.connected = entry.server.is_some();
                entry.mode = if entry.connected { "client" } else { "off" }.to_owned();
                entry.status = if entry.connected { "connected" } else { "off" }.to_owned();
                entry.connected_server = entry.server.as_deref().and_then(|server| {
                    // A simulated team discovers an endpoint outside its conventional subnet.
                    if server.starts_with("team/") {
                        Some("192.0.2.42:5810".to_owned())
                    } else {
                        server.parse::<std::net::SocketAddr>().ok().map(|at| at.to_string())
                    }
                });
                entry.supported = true;
                entry.overridden = true;
                entry.clone()
            };
            serde_json::to_value(cfg).map_err(|e| CallError(e.to_string()))
        }
        "board.nt4.reset" => {
            let OnBoard { id } = args(name, arguments.clone())?;
            let target = target(core, &id)?;
            if let Some(handle) = by_helios(core, &target, &id, name).await {
                return crate::helios::call(&handle, &id, name, &arguments)
                    .await
                    .map_err(CallError);
            }
            let is_sim = *core.mode() == Mode::Sim;
            let board_name = board_display_name(core, &target);
            core.log().breadcrumb(&format!("board.nt4.reset on {id}"));
            if !is_sim {
                let handle = connected(core, &target)?;
                let live = handle
                    .with_bridge(|orion| orion.reset_nt4_config())
                    .await
                    .map_err(|e| CallError(format!("could not reset board NT4 config: {e}")))?;
                return serde_json::to_value(Nt4Config::from_orion(live)).map_err(|e| CallError(e.to_string()));
            }
            let cfg = Nt4Config::sim(&board_name);
            lock(&core.boards().nt4).insert(id, cfg.clone());
            serde_json::to_value(cfg).map_err(|e| CallError(e.to_string()))
        }
        "board.hostname.get" => {
            let OnBoard { id } = args(name, arguments.clone())?;
            let target = target(core, &id)?;
            if let Some(handle) = by_helios(core, &target, &id, name).await {
                return crate::helios::call(&handle, &id, name, &arguments)
                    .await
                    .map_err(CallError);
            }
            let default_name = board_display_name(core, &target);
            if *core.mode() == Mode::Sim {
                let current = lock(&core.boards().sim_hostnames)
                    .get(&id)
                    .cloned()
                    .unwrap_or_else(|| default_name.clone());
                return Ok(json!({
                    "hostname": current,
                    "default_hostname": default_name,
                    "supported": true,
                }));
            }
            let handle = connected(core, &target)?;
            let ans = handle
                .with_bridge(|orion| orion.host_name())
                .await
                .map_err(|e| e.to_string());
            match ans {
                Ok(now) => Ok(json!({
                    "hostname": now.name,
                    "default_hostname": now.default,
                    "said": now.said,
                    "supported": true,
                })),
                Err(_) => Ok(json!({
                    "hostname": null,
                    "default_hostname": null,
                    "supported": false,
                })),
            }
        }
        "board.hostname.set" => {
            #[derive(Deserialize)]
            struct HostnameSetArgs {
                id: String,
                #[serde(default)]
                name: Option<String>,
            }
            let HostnameSetArgs {
                id,
                name: next_name,
            } = args(name, arguments.clone())?;
            let target = target(core, &id)?;
            if let Some(handle) = by_helios(core, &target, &id, name).await {
                return crate::helios::call(&handle, &id, name, &arguments)
                    .await
                    .map_err(CallError);
            }
            let default_name = board_display_name(core, &target);
            let cleaned = next_name
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty());
            core.log().breadcrumb(&format!(
                "board.hostname.set {} -> {:?}",
                id,
                cleaned.as_deref().unwrap_or("<default>")
            ));
            if *core.mode() == Mode::Sim {
                let final_name = match cleaned {
                    Some(n) => {
                        lock(&core.boards().sim_hostnames).insert(id, n.clone());
                        n
                    }
                    None => {
                        lock(&core.boards().sim_hostnames).remove(&id);
                        default_name.clone()
                    }
                };
                return Ok(json!({
                    "hostname": final_name,
                    "default_hostname": default_name,
                    "said": "",
                    "supported": true,
                }));
            }
            let handle = connected(core, &target)?;
            let requested = cleaned.unwrap_or_default();
            let now = handle
                .with_bridge(move |orion| orion.set_host_name(Some(requested.as_str())))
                .await
                .map_err(|e| CallError(format!("the board did not take the name: {e}")))?;
            Ok(json!({
                "hostname": now.name,
                "default_hostname": now.default,
                "said": now.said,
                "supported": true,
            }))
        }
        // The board API's calls over Orion, as actions of the board's `helios-*` resource: the board checks
        // them and its words are the answer (see `crate::helios`).
        "board.helios.offers" => {
            let OnBoard { id } = args(name, arguments)?;
            let target = target(core, &id)?;
            let handle = connected(core, &target)?;
            let calls = crate::helios::offers(&handle, &id)
                .await
                .map_err(CallError)?;
            Ok(json!({ "calls": calls }))
        }
        // The board's own UI settings (board.toml `settings.set`; the app's own are `settings.set`): the arguments
        // are the settings to change, a null one going back to its default.
        "board.settings.set" => {
            let OnBoard { id } = args(name, arguments.clone())?;
            let target = target(core, &id)?;
            let handle = connected(core, &target)?;
            core.log()
                .breadcrumb(&format!("{name} on {id}: {arguments}"));
            crate::helios::call(&handle, &id, "settings.set", &arguments)
                .await
                .map_err(CallError)
        }
        "board.journal"
        | "board.journal.units"
        | "board.software.restart"
        | "board.pipeline.list"
        | "board.pipeline.catalog"
        | "board.pipeline.activate"
        | "board.pipeline.stop"
        | "board.pipeline.patch"
        | "board.pipeline.deploy"
        | "board.pipeline.graph"
        | "board.pipeline.tag_map"
        | "board.pipeline.trigger"
        | "board.pipeline.rename"
        | "board.pipeline.delete"
        | "board.pipeline.heatmap"
        | "board.pipeline.mesh"
        | "board.pipeline.detections"
        | "board.pipeline.channels"
        | "board.pipeline.tap"
        | "board.pipeline.tap_read"
        | "board.pipeline.untap"
        | "board.orion.read" => {
            let OnBoard { id } = args(name, arguments.clone())?;
            let target = target(core, &id)?;
            let handle = connected(core, &target)?;
            if !matches!(
                name,
                "board.pipeline.detections"
                    | "board.pipeline.channels"
                    | "board.pipeline.tap_read"
                    | "board.pipeline.heatmap"
                    | "board.orion.read"
            ) {
                core.log().breadcrumb(&format!("{name} on {id}"));
            }
            crate::helios::call(&handle, &id, name, &arguments)
                .await
                .map_err(CallError)
        }
        // The board's calibration session (HeliOS board.toml `calibration.*`, Eidos docs/calibration-session.md), an
        // imported calibration (`calibration.put`) and where a camera sits on the robot (`camera.mount.*`), asked as
        // `board.<call>` with the board's `id`: the Calibration tab.
        "board.calibration.start"
        | "board.calibration.frames"
        | "board.calibration.capture"
        | "board.calibration.drop_views"
        | "board.calibration.view"
        | "board.calibration.get"
        | "board.calibration.reset"
        | "board.calibration.solve"
        | "board.calibration.save"
        | "board.calibration.put"
        | "board.calibration.stop"
        | "board.camera.mount.get"
        | "board.camera.mount.set"
        // The IMU calibration tool (HeliOS 57f10d20 board.toml `imu.*`): the sample stream's lease and the stored
        // calibration per sensor.
        | "board.imu.stream.start"
        | "board.imu.stream.stop"
        | "board.imu.calibration.get"
        | "board.imu.calibration.set"
        | "board.imu.calibration.clear"
        // The board's LED states & graph-driven named animation library (HeliOS docs/led-states.md).
        | "board.led.states"
        | "board.led.state.set"
        | "board.led.state.restore"
        | "board.led.request"
        | "board.led.release"
        | "board.led.status"
        | "board.led.animations"
        | "board.led.animation.save"
        | "board.led.animation.delete"
        | "board.led.queue"
        | "board.led.brightness.set" => {
            let OnBoard { id } = args(name, arguments.clone())?;
            let target = target(core, &id)?;
            let handle = connected(core, &target)?;
            let call = &name["board.".len()..];
            // The calls a page repeats (a frame's views, a stream lease's renewal) leave no breadcrumb each time.
            if !matches!(call, "calibration.frames" | "imu.stream.start" | "led.status") {
                core.log().breadcrumb(&format!("{call} on {id}"));
            }
            crate::helios::call(&handle, &id, call, &arguments)
                .await
                .map_err(CallError)
        }
        // This board's clock against each peer it hears (HeliOS docs/two-board-sync.md): the Overview asks it once a
        // second while it is open, so it leaves no breadcrumb each time.
        "board.clock.peers" => {
            let OnBoard { id } = args(name, arguments.clone())?;
            let target = target(core, &id)?;
            let handle = connected(core, &target)?;
            crate::helios::call(&handle, &id, name, &arguments)
                .await
                .map_err(CallError)
        }
        "board.live.watch" => crate::board_live::call(core, name, arguments),
        _ if name.starts_with("board.files.") => {
            crate::board_files::call(core, name, arguments).await
        }
        _ if name.starts_with("board.terminal.") => {
            crate::board_terminal::call(core, name, arguments).await
        }
        _ => Err(CallError(format!("no call named `{name}` in this build"))),
    }
}

/// Lemnos `pixels/1` accepts up to 64 bytes per `set` call (14 RGBW LEDs = 56 bytes).
const MAX_PIXELS_PER_CALL: usize = 14;

/// Runs a node-level Orion action (e.g. `styx.list`, `styx.controls`, `styx.modes`,
/// `styx.set_control`, `styx.switch_mode`, `styx.set_preview`, `styx.record.*`) passing raw
/// UTF-8/JSON argument bytes untouched.
async fn run_orion_node_action(
    handle: &Handle,
    action: &str,
    raw_args: &[u8],
) -> Result<Vec<u8>, String> {
    let call_wait = handle.call_wait();
    let wait = call_wait
        .saturating_sub(atlas_session::ANSWER_MARGIN)
        .max(call_wait / 2)
        .min(atlas_session::BRIDGE_RUN_WAIT);
    let action_owned = action.to_owned();
    let payload = raw_args.to_vec();
    enum Reply {
        Ok(Vec<u8>),
        Err(String),
    }
    let answered = handle
        .with_bridge(move |orion| {
            let node_raw = orion.node()?.name;
            let Ok(node_name) = orion::types::NodeName::new(&node_raw) else {
                return Ok(Reply::Err(format!("invalid Orion node name `{node_raw}`")));
            };
            let mut run = orion.run(&ActionCall {
                name: &action_owned,
                target: OrionTarget::Node(node_name),
                args: &payload,
                deadline_ms: 0,
                detached: false,
            })?;
            match run.finish(wait) {
                Ok(finished) => match finished.outcome {
                    Outcome::Succeeded => Ok(Reply::Ok(finished.output)),
                    other => {
                        let detail = finished.detail.trim();
                        if detail.is_empty() {
                            Ok(Reply::Err(format!("board returned {other:?}")))
                        } else {
                            Ok(Reply::Err(detail.to_owned()))
                        }
                    }
                },
                Err(error) if error.is_busy() => Err(OrionError::Client(error)),
                Err(ClientError::Refused { detail, error }) => {
                    Ok(Reply::Err(if detail.is_empty() {
                        format!("{error:?}")
                    } else {
                        detail
                    }))
                }
                Err(ClientError::Io(err)) if err.kind() == ErrorKind::TimedOut => {
                    let _ = run.cancel();
                    Ok(Reply::Err(format!(
                        "board did not answer within {} s",
                        wait.as_secs()
                    )))
                }
                Err(error) => Err(OrionError::Client(error)),
            }
        })
        .await;
    match answered {
        Ok(Reply::Ok(bytes)) => Ok(bytes),
        Ok(Reply::Err(reason)) => Err(reason),
        Err(SessionError::Gone(reason)) => Err(reason),
        Err(SessionError::Failed(failure)) => Err(failure.to_string()),
    }
}

/// Calls a single Lemnos contract method directly on `resource` (`lemnos.<device>`).
async fn call_device_method(
    handle: &Handle,
    resource: &str,
    contract: &str,
    method: &str,
    words: &[u8],
) -> Result<Vec<u8>, String> {
    let call = lemnos::method_call(resource, contract, method, words)?;
    run_action(handle, &call.name, call.target, call.args).await
}

/// Runs action `name` on `target` with `args` and gives its output, or the board's words.
///
/// # Errors
///
/// The board's detail when the run did not succeed, or why it did not reach the board or come back.
pub(crate) async fn run_action(
    handle: &Handle,
    name: &str,
    target: OrionTarget,
    args: Vec<u8>,
) -> Result<Vec<u8>, String> {
    run_action_for(handle, name, target, args, None).await
}

/// As [`run_action`], for a run whose own bound on the board is `run_wait` (one longer than a short action's): the
/// run is waited that long, and the call the margin more, so the board's own answer, or its own limit's, comes first.
pub(crate) async fn run_action_for(
    handle: &Handle,
    name: &str,
    target: OrionTarget,
    args: Vec<u8>,
    run_wait: Option<std::time::Duration>,
) -> Result<Vec<u8>, String> {
    let long = run_wait.map(|run| handle.waiting(run.saturating_add(atlas_session::ANSWER_MARGIN)));
    let handle = long.as_ref().unwrap_or(handle);
    let call_wait = handle.call_wait();
    let wait = run_wait.unwrap_or_else(|| {
        call_wait
            .saturating_sub(atlas_session::ANSWER_MARGIN)
            .max(call_wait / 2)
            .min(atlas_session::BRIDGE_RUN_WAIT)
    });
    let name = name.to_owned();
    enum Reply {
        Ok(Vec<u8>),
        Err(String),
    }
    let answered = handle
        .with_bridge(move |orion| {
            let mut run = orion.run(&ActionCall {
                name: &name,
                target: target.clone(),
                args: &args,
                deadline_ms: 0,
                detached: false,
            })?;
            match run.finish(wait) {
                Ok(finished) => match finished.outcome {
                    Outcome::Succeeded => Ok(Reply::Ok(finished.output)),
                    other => {
                        let detail = finished.detail.trim();
                        if detail.is_empty() {
                            Ok(Reply::Err(format!("board returned {other:?}")))
                        } else {
                            Ok(Reply::Err(detail.to_owned()))
                        }
                    }
                },
                Err(error) if error.is_busy() => Err(OrionError::Client(error)),
                Err(ClientError::Refused { detail, error }) => {
                    Ok(Reply::Err(if detail.is_empty() {
                        format!("{error:?}")
                    } else {
                        detail
                    }))
                }
                Err(ClientError::Io(err)) if err.kind() == ErrorKind::TimedOut => {
                    let _ = run.cancel();
                    Ok(Reply::Err(format!(
                        "board did not answer within {} s",
                        wait.as_secs()
                    )))
                }
                Err(error) => Err(OrionError::Client(error)),
            }
        })
        .await;
    match answered {
        Ok(Reply::Ok(bytes)) => Ok(bytes),
        Ok(Reply::Err(reason)) => Err(reason),
        Err(SessionError::Gone(reason)) => Err(reason),
        Err(SessionError::Failed(failure)) => Err(failure.to_string()),
    }
}

/// Finds the device resource (`lemnos.<device>`) on this board that implements `contract`.
async fn find_contract_resource(handle: &Handle, contract: &str) -> Result<Option<String>, String> {
    let session = handle.session();
    let wanted = contract.to_owned();
    let lookup = handle
        .with_client(move |orion| lemnos::resource_cached(orion, session, &wanted))
        .await
        .map_err(|error| match error {
            SessionError::Gone(reason) => reason,
            SessionError::Failed(failure) => failure.to_string(),
        })?;
    match lookup {
        lemnos::Lookup::Found(resource) => Ok(Some(resource)),
        lemnos::Lookup::NoContract | lemnos::Lookup::NoDevices => Ok(None),
        lemnos::Lookup::NotYet(words) => Err(words),
        lemnos::Lookup::Unanswered(failure) => Err(failure.to_string()),
    }
}

/// Writes an RGBW frame to a `pixels/1` resource in 14-LED chunks and calls `show`.
async fn send_ring_pixels(
    handle: &Handle,
    resource: &str,
    pixels: &[[u8; 4]],
) -> Result<(), String> {
    for (chunk_idx, chunk) in pixels.chunks(MAX_PIXELS_PER_CALL).enumerate() {
        let offset = chunk_idx * MAX_PIXELS_PER_CALL;
        let mut payload = String::with_capacity(8 + chunk.len() * 8);
        let _ = write!(payload, "{offset} ");
        for [r, g, b, w] in chunk {
            let _ = write!(payload, "{r:02x}{g:02x}{b:02x}{w:02x}");
        }
        call_device_method(handle, resource, "pixels/1", "set", payload.as_bytes()).await?;
    }
    call_device_method(handle, resource, "pixels/1", "show", &[]).await?;
    Ok(())
}

/// Duration in seconds for `indicator/1` `locate` (bounded by Lemnos `MAX_LOCATE_SECONDS = 600`).
const LOCATE_SECONDS: u16 = 5;

/// Encodes the Lemnos `indicator/1` `locate` call (`<resource>.call` with `indicator/1:locate <seconds>`).
fn locate_indicator_call(resource: &str, seconds: u16) -> Result<lemnos::Call, String> {
    let words = seconds.to_string();
    lemnos::method_call(resource, "indicator/1", "locate", words.as_bytes())
}

/// Runs locate on a board: prefers Lemnos's layered `indicator/1` (`locate 5`) so Locate cleanly
/// overrides app-layer LED animations at the driver layer, then falls back to a board-provided
/// `locate` action (simulated boards / custom handlers), and finally to flashing `pixels/1`.
async fn run_locate(handle: Handle) -> Result<String, String> {
    if let Ok(Some(indicator_res)) = find_contract_resource(&handle, "indicator/1").await {
        let call = locate_indicator_call(&indicator_res, LOCATE_SECONDS)?;
        run_action(&handle, &call.name, call.target, call.args).await?;
        return Ok(format!(
            "locate indicator active on {} ({LOCATE_SECONDS} s)",
            indicator_res.trim_start_matches(lemnos::RESOURCE_PREFIX)
        ));
    }
    let actions = BoardActions::new(handle.clone());
    if let Ok(catalog) = actions.catalog().await
        && let Some(entry) = catalog.get("locate")
    {
        let done = actions
            .run(entry, &[])
            .await
            .map_err(|e| action_words(&e))?;
        let out = String::from_utf8_lossy(&done.output).trim().to_owned();
        return Ok(if out.is_empty() {
            if done.detail.is_empty() {
                "flashed locate signal".to_owned()
            } else {
                done.detail
            }
        } else {
            out
        });
    }
    let Some(resource) = find_contract_resource(&handle, "pixels/1").await? else {
        return Err("this board has no locate indicator or LED ring".to_owned());
    };
    let count = call_device_method(&handle, &resource, "pixels/1", "pixel_count", &[])
        .await
        .ok()
        .and_then(|bytes| String::from_utf8_lossy(&bytes).trim().parse::<usize>().ok())
        .map(|n| n.clamp(1, 256))
        .ok_or("this board's LED ring does not say how many LEDs it has")?;
    let crimson = vec![[255_u8, 16, 16, 40]; count];
    let bright = vec![[255_u8, 255, 255, 220]; count];
    let off = vec![[0_u8, 0, 0, 0]; count];
    // Sustained 10-step high-cadence alternating burst (~2.2 s) so Locate visibly takes over
    // even on boards where an app-level LED daemon periodically refreshes the ring.
    for _ in 0..5 {
        send_ring_pixels(&handle, &resource, &crimson).await?;
        tokio::time::sleep(Duration::from_millis(140)).await;
        send_ring_pixels(&handle, &resource, &bright).await?;
        tokio::time::sleep(Duration::from_millis(120)).await;
        send_ring_pixels(&handle, &resource, &off).await?;
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    Ok(format!(
        "flashed {} ({count} LEDs)",
        resource.trim_start_matches(lemnos::RESOURCE_PREFIX)
    ))
}

/// Reads plain-text `.log` / `.txt` files exposed under Orion `logs` and `app` file roots.
async fn fetch_root_logs(handle: Handle, limit: usize) -> Result<Value, String> {
    let data = BoardData::new(handle);
    let roots = match data.roots().await {
        Ok(roots) => roots,
        Err(err) => {
            let msg = err.to_string();
            if msg.to_ascii_lowercase().contains("not offered")
                || msg.to_ascii_lowercase().contains("unknown action")
            {
                return Ok(json!({
                    "entries": [],
                    "roots_checked": [],
                    "files_read": [],
                }));
            }
            return Err(msg);
        }
    };
    let mut roots_checked = Vec::new();
    let mut files_read = Vec::new();
    let mut entries = Vec::new();

    for root in roots {
        let lo = root.name.to_ascii_lowercase();
        let is_log_root = matches!(
            lo.as_str(),
            "logs" | "app" | "var" | "system" | "boot" | "kernel" | "dmesg" | "proc"
        ) || lo.contains("log")
            || lo.contains("kern");
        if !is_log_root {
            continue;
        }
        roots_checked.push(root.name.clone());
        let Ok(top) = data.list(&root.name, "").await else {
            continue;
        };
        let mut candidates: Vec<String> = Vec::new();
        for item in &top {
            if item.kind == EntryKind::File && is_log_filename(&item.name) {
                candidates.push(item.name.clone());
            } else if item.kind == EntryKind::Dir && candidates.len() < 16 {
                let dir_lo = item.name.to_ascii_lowercase();
                if (dir_lo.contains("log")
                    || dir_lo.contains("kern")
                    || dir_lo.contains("dmesg")
                    || dir_lo.contains("photon")
                    || dir_lo.contains("helios")
                    || dir_lo.contains("styx")
                    || dir_lo.contains("daedalus"))
                    && let Ok(sub) = data.list(&root.name, &item.name).await
                {
                    for child in sub {
                        if child.kind == EntryKind::File && is_log_filename(&child.name) {
                            candidates.push(format!("{}/{}", item.name, child.name));
                        }
                    }
                }
            }
        }
        for rel in candidates.into_iter().take(10) {
            let Ok(text) = data.read_text(&root.name, &rel, 64 * 1024).await else {
                continue;
            };
            let source = format!("{}/{rel}", root.name);
            files_read.push(source.clone());
            let file_unit = infer_unit_from_name(&rel);
            let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
            let start = lines.len().saturating_sub(limit);
            for line in &lines[start..] {
                let unit = infer_unit_from_line(line).unwrap_or_else(|| file_unit.clone());
                let level = infer_log_level(line);
                entries.push(json!({
                    "source": source,
                    "unit": unit,
                    "level": level,
                    "text": line.trim_end(),
                }));
            }
        }
    }
    if entries.len() > limit {
        let keep_from = entries.len() - limit;
        entries.drain(0..keep_from);
    }
    Ok(json!({
        "entries": entries,
        "roots_checked": roots_checked,
        "files_read": files_read,
    }))
}

fn is_log_filename(name: &str) -> bool {
    let lo = name.to_ascii_lowercase();
    lo.ends_with(".log")
        || lo.ends_with(".txt")
        || lo.ends_with(".out")
        || lo.ends_with(".err")
        || lo.contains("log")
        || lo.contains("dmesg")
        || lo.contains("kern")
        || lo.contains("messages")
        || lo.contains("syslog")
        || lo.contains("boot")
        || lo.contains("journal")
}

fn infer_unit_from_name(path: &str) -> String {
    let lo = path.to_ascii_lowercase();
    for unit in [
        "photonvision",
        "lemnosd",
        "styx-service",
        "daedalusd",
        "orion-comm",
        "helios-api",
        "systemd",
        "kernel",
    ] {
        if lo.contains(unit) {
            return unit.to_owned();
        }
    }
    if lo.contains("photon") {
        return "photonvision".to_owned();
    }
    if lo.contains("styx") {
        return "styx-service".to_owned();
    }
    if lo.contains("daedalus") {
        return "daedalusd".to_owned();
    }
    if lo.contains("orion") {
        return "orion-comm".to_owned();
    }
    if lo.contains("helios") {
        return "helios-api".to_owned();
    }
    if lo.contains("dmesg") || lo.contains("kern") {
        return "kernel".to_owned();
    }
    path.rsplit('/')
        .next()
        .unwrap_or(path)
        .split('.')
        .next()
        .unwrap_or("system")
        .to_owned()
}

fn infer_unit_from_line(line: &str) -> Option<String> {
    let lo = line.to_ascii_lowercase();
    for unit in [
        "lemnosd",
        "styx-service",
        "daedalusd",
        "photonvision",
        "orion-comm",
        "helios-api",
        "systemd",
        "kernel",
    ] {
        if lo.contains(unit) {
            return Some(unit.to_owned());
        }
    }
    // Linux dmesg / kernel ring buffer lines (e.g. `[   12.345678] rkisp ...`, `dmesg`, `v4l2`, `usb 1-1:`)
    let trimmed = line.trim_start();
    if trimmed.starts_with('[')
        && let Some(close) = trimmed.find(']')
        && close > 2
        && close < 16
        && trimmed[1..close]
            .trim()
            .chars()
            .all(|c| c.is_ascii_digit() || c == '.')
    {
        return Some("kernel".to_owned());
    }
    if lo.contains("dmesg")
        || lo.contains("rkisp")
        || lo.contains("mmcblk")
        || lo.contains("v4l2")
        || lo.contains("linux version")
        || lo.contains("usb ")
        || lo.contains("ext4-fs")
        || lo.contains("i2c ")
        || lo.contains("spi ")
        || lo.contains("thermal")
        || lo.contains("drm:")
        || lo.contains("kernel:")
    {
        return Some("kernel".to_owned());
    }
    None
}

fn infer_log_level(line: &str) -> &'static str {
    let up = line.to_ascii_uppercase();
    if up.contains("ERROR") || up.contains("FATAL") || up.contains("PANIC") || up.contains("CRIT") {
        "ERROR"
    } else if up.contains("WARN") {
        "WARN"
    } else {
        "INFO"
    }
}

/// Wakes every open board's reader at once: the simulated world calls this after a test hook
/// changed the board (`sim.node`), so the page shows the change at the next read instead of up
/// to [`READ_EVERY`] later. Only in a build with the simulated devices; a real board's changes
/// wait for the next read as before.
#[cfg(feature = "sim")]
pub(crate) fn wake_readers(core: &Core) {
    for entry in lock(&core.boards().open).values() {
        entry.dirty.notify_one();
    }
}

/// Saves a camera snapshot directly to disk (`~/Pictures/Atlas/` or fallback `~/Downloads/Atlas/`)
/// so the desktop WebView never navigates to a `data:` / `blob:` / MJPEG URL.
pub async fn save_snapshot(core: &Core, arguments: Value) -> CallResult {
    use base64::Engine as _;

    #[derive(Deserialize)]
    struct SnapshotReq {
        #[serde(default)]
        filename: Option<String>,
        #[serde(default)]
        data_base64: Option<String>,
        #[serde(default)]
        bytes: Option<Vec<u8>>,
        #[serde(default)]
        board_id: Option<String>,
        #[serde(default)]
        topic: Option<String>,
        #[serde(default)]
        field: Option<String>,
        #[serde(default)]
        url: Option<String>,
    }

    let req: SnapshotReq = args("camera.snapshot.save", arguments)?;
    let (img_bytes, default_ext): (Vec<u8>, &str) = if let Some(raw) = req.bytes
        && !raw.is_empty()
    {
        (raw, "jpg")
    } else if let Some(b64_raw) = req.data_base64.filter(|s| !s.trim().is_empty()) {
        let trimmed = b64_raw.trim();
        let (ext, b64) = if let Some((header, payload)) = trimmed.split_once(",")
            && header.starts_with("data:")
        {
            let ext = if header.contains("image/png") {
                "png"
            } else if header.contains("image/webp") {
                "webp"
            } else {
                "jpg"
            };
            (ext, payload)
        } else {
            ("jpg", trimmed)
        };
        let decoded = base64::engine::general_purpose::STANDARD
            .decode(b64.trim())
            .map_err(|e| CallError(format!("invalid snapshot image encoding: {e}")))?;
        (decoded, ext)
    } else if let Some(http_url) = req.url.filter(|u| !u.trim().is_empty()) {
        let jpeg = fetch_http_mjpeg_frame(http_url.trim())
            .await
            .map_err(CallError)?;
        (jpeg, "jpg")
    } else if let (Some(bid), Some(topic), Some(field)) = (
        req.board_id.filter(|s| !s.trim().is_empty()),
        req.topic.filter(|s| !s.trim().is_empty()),
        req.field.filter(|s| !s.trim().is_empty()),
    ) {
        let target = target(core, &bid)?;
        let handle = connected(core, &target)?;
        let reader = Arc::clone(
            lock(&core.boards().hardware)
                .entry(target.address.clone())
                .or_insert_with(|| Arc::new(Hardware::new(handle.clone(), target.link.clone()))),
        );
        let raw = reader
            .read_frame(&topic, &field)
            .await
            .map_err(CallError)?
            .ok_or_else(|| CallError(format!("no live frame available on {topic}.{field}")))?;
        let (mime, img, _) = extract_image_payload(&raw)
            .ok_or_else(|| CallError(format!("frame on {topic}.{field} is not an image")))?;
        let ext = if mime == "image/png" {
            "png"
        } else if mime == "image/webp" {
            "webp"
        } else {
            "jpg"
        };
        (img.to_vec(), ext)
    } else {
        return Err(CallError(
            "camera.snapshot.save requires `data_base64`, `bytes`, `url`, or `board_id`+`topic`+`field`"
                .into(),
        ));
    };

    if img_bytes.is_empty() {
        return Err(CallError("snapshot image is empty".into()));
    }

    let raw_name = req
        .filename
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| format!("atlas-snapshot-{}.{default_ext}", now_ms()));
    let mut safe: String = raw_name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect();
    while safe.starts_with('.') {
        safe.remove(0);
    }
    if safe.is_empty() {
        safe = format!("atlas-snapshot-{}.{default_ext}", now_ms());
    }
    let lower = safe.to_ascii_lowercase();
    if !lower.ends_with(".jpg")
        && !lower.ends_with(".jpeg")
        && !lower.ends_with(".png")
        && !lower.ends_with(".webp")
    {
        safe.push('.');
        safe.push_str(default_ext);
    }

    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    let out_dir = if let Some(pic) = std::env::var_os("XDG_PICTURES_DIR")
        .filter(|v| !v.is_empty())
        .map(std::path::PathBuf::from)
    {
        pic.join("Atlas")
    } else if let Some(ref h) = home {
        let pictures = h.join("Pictures");
        if pictures.is_dir() || std::fs::create_dir_all(&pictures).is_ok() {
            pictures.join("Atlas")
        } else {
            h.join("Downloads").join("Atlas")
        }
    } else {
        core.dirs().map_or_else(
            || std::env::temp_dir().join("atlas-snapshots"),
            |d| d.data.join("snapshots"),
        )
    };

    let dest = out_dir.join(&safe);
    let bytes_len = img_bytes.len();
    let dest_bg = dest.clone();
    tokio::task::spawn_blocking(move || -> std::io::Result<()> {
        if let Some(parent) = dest_bg.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&dest_bg, &img_bytes)
    })
    .await
    .map_err(|e| CallError(format!("snapshot save task failed: {e}")))?
    .map_err(|e| CallError(format!("could not write snapshot {}: {e}", dest.display())))?;

    let full_path = dest.display().to_string();
    let display_path = home
        .as_deref()
        .and_then(|h| dest.strip_prefix(h).ok())
        .map_or_else(|| full_path.clone(), |rel| format!("~/{}", rel.display()));

    core.log().breadcrumb(&format!(
        "saved camera snapshot {display_path} ({bytes_len} B)"
    ));

    Ok(json!({
        "path": full_path,
        "display_path": display_path,
        "bytes": bytes_len,
    }))
}

#[cfg(all(test, feature = "sim"))]
mod tests {
    use crate::paths::Dirs;
    use crate::{Core, Mode, Options};

    #[test]
    fn nt4_patches_keep_the_configured_selector_separate_from_the_connected_peer() {
        use super::{Nt4Config, Nt4ConfigNow, Nt4Patch};
        use serde_json::json;

        let mut now = Nt4ConfigNow {
            mode: "client".into(),
            server: "team/6390:5900".into(),
            connected_server: "192.0.2.17:5900".into(),
            name: "board".into(),
            period_ms: 20,
            max_payload: 2048,
            connected: true,
            overridden: false,
            publish: vec!["a".into()],
            accept: vec!["b".into()],
            sent: 0,
            taken: 0,
            expired: 0,
            refused: 0,
            skipped: 0,
            missed: 0,
            fragments: vec![],
            woken: 0,
        };
        let patch = |args| serde_json::from_value::<Nt4Patch>(args).unwrap();
        let mut cfg = Nt4Config::from_orion(now.clone());
        assert_eq!(cfg.connected_server.as_deref(), Some("192.0.2.17:5900"));
        let period = patch(json!({"period_ms": 45}));
        period.apply(&mut cfg, period.selector().unwrap());
        assert_eq!(cfg.server.as_deref(), Some("team/6390:5900"));
        assert_eq!((cfg.period_ms, cfg.max_payload), (45, 2048));
        assert_eq!(cfg.publish, ["a"]);
        assert_eq!(cfg.accept, ["b"]);
        assert_eq!(
            patch(json!({"team": 6390})).selector().unwrap().as_deref(),
            Some("team/6390")
        );
        assert!(patch(json!({"team": 25600})).selector().is_err());
        assert!(
            patch(json!({"team": 6390, "off": true}))
                .selector()
                .is_err()
        );
        let literal = patch(json!({"team": 6390, "server": "10.63.90.2:5810"}));
        literal.apply(&mut cfg, literal.selector().unwrap());
        assert_eq!(cfg.server.as_deref(), Some("10.63.90.2:5810"));
        let off = patch(json!({"off": true}));
        off.apply(&mut cfg, off.selector().unwrap());
        assert!(cfg.server.is_none());

        now.connected_server.clear();
        for server in ["team/6390", "controller.local:5810"] {
            now.server = server.into();
            assert!(
                Nt4Config::from_orion(now.clone())
                    .connected_server
                    .is_none()
            );
        }
        now.server = "10.63.90.2:5810".into();
        assert_eq!(
            Nt4Config::from_orion(now.clone())
                .connected_server
                .as_deref(),
            Some("10.63.90.2:5810")
        );
        now.connected = false;
        assert!(
            Nt4Config::from_orion(now.clone())
                .connected_server
                .is_none()
        );
        now.connected = true;
        now.mode = "server".into();
        let listener = Nt4Config::from_orion(now);
        assert!(listener.connected_server.is_none() && listener.server.is_none());
    }

    /// A hosted board's vitals are its live board_fast sample's milliseconds and numbers: the sample the bench's
    /// ESP32-C3 sent on 2026-12-05, cut. A sample that is not live, or not the API's shape, gives none.
    #[test]
    fn a_hosted_boards_vitals_are_its_board_fast_numbers() {
        let sample = br#"{"ts_ms":154282,"live":true,"imu":{"quat":null,"euler":[118.4,33.9,-17.7]},"scalars":{"fps":72.6,"p99_ms":14.84,"heap_free_kb":212,"note":"x"},"pipeline":{"camera":""}}"#;
        assert_eq!(
            super::fast_of(sample),
            serde_json::json!({ "ts_ms": 154_282, "scalars": { "fps": 72.6, "p99_ms": 14.84, "heap_free_kb": 212 } })
        );
        assert!(super::fast_of(br#"{"ts_ms":1,"live":false,"scalars":{}}"#).is_null());
        assert!(super::fast_of(br#"{"uptime_ms":5}"#).is_null());
        assert!(super::fast_of(b"E\xff\xfe{").is_null());

        // `hosted_fast_frame` forwards imu + scalars (bare and resource-qualified) for live charts/IMU.
        let frame = super::hosted_fast_frame(sample, "helios-c5-abc").expect("live frame");
        assert_eq!(
            frame["imu"]["euler"],
            serde_json::json!([118.4, 33.9, -17.7])
        );
        assert_eq!(
            frame["scalars"]["helios-c5-abc:fps"],
            serde_json::json!(72.6)
        );

        // `hosted_hardware_json` falls back to live scalars when no `board.hardware` entries exist,
        // and normalizes `shape.hardware` readings when present.
        let mut hist = super::History::default();
        let scalars = super::fast_of(sample)["scalars"].as_object().cloned();
        let fallback = super::hosted_hardware_json(
            &[],
            "helios-c5-abc",
            Some("ESP32-C5"),
            scalars.as_ref(),
            &mut hist,
        );
        let fallback_arr = fallback.as_array().expect("fallback array");
        assert_eq!(fallback_arr.len(), 1);
        assert_eq!(fallback_arr[0]["shown"], "ESP32-C5");

        let raw_hw = vec![serde_json::json!({
            "name": "mcu.led",
            "shown": "Status LED",
            "kind": "pixels",
            "health": "ok",
            "contracts": ["pixels/1"],
            "readings": [{ "name": "temp_c", "value": "41.5 °C" }]
        })];
        let normalized = super::hosted_hardware_json(
            &raw_hw,
            "helios-c5-abc",
            Some("ESP32-C5"),
            scalars.as_ref(),
            &mut hist,
        );
        let norm_arr = normalized.as_array().expect("normalized array");
        assert_eq!(norm_arr.len(), 1);
        assert_eq!(
            norm_arr[0]["readings"][0]["number"],
            serde_json::json!(41.5)
        );
        assert_eq!(norm_arr[0]["readings"][0]["unit"], serde_json::json!("°C"));
    }

    /// What the board does not say is null, never a value: no state or health for a device record without them, no
    /// unit its reading's name does not end in.
    #[test]
    fn a_hosted_device_that_says_nothing_shows_nothing() {
        let mut hist = super::History::default();
        let raw = [
            serde_json::json!({ "name": "mcu.x", "readings": [{ "name": "power", "value": 3.0 }, { "name": "temperature" }] }),
        ];
        let shown = super::hosted_hardware_json(&raw, "mcu", None, None, &mut hist);
        for key in ["state", "health", "kind", "bus"] {
            assert!(shown[0][key].is_null(), "{key}: {shown}");
        }
        assert!(shown[0]["readings"][0]["unit"].is_null(), "{shown}");
        assert!(shown[0]["readings"][1]["number"].is_null(), "{shown}");

        let scalars = serde_json::json!({ "fps": 72.6 });
        let shown = super::hosted_hardware_json(&[], "mcu", None, scalars.as_object(), &mut hist);
        assert!(
            shown[0]["state"].is_null() && shown[0]["health"].is_null(),
            "{shown}"
        );
    }

    #[test]
    fn an_install_row_is_titled_by_the_images_version() {
        assert_eq!(super::install_title(Some("2026.11.14")), "2026.11.14");
        assert_eq!(super::install_title(None), "New slot");
    }

    #[test]
    fn extract_image_payload_takes_raw_images() {
        let raw = [0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10];
        assert_eq!(
            super::extract_image_payload(&raw),
            Some(("image/jpeg", raw.as_slice(), None))
        );
        assert_eq!(super::extract_image_payload(b"SPV1notanimage"), None);
        assert_eq!(super::extract_image_payload(b"GIF89a"), None);
    }

    /// A Styx preview as Styx c5a7d61e writes it (`crates/tools/preview/src/header.rs`): `len`
    /// bytes of header, then `image`.
    fn preview(version: u16, len: u16, capture_wall_ns: u64, image: &[u8]) -> Vec<u8> {
        let mut out = vec![0u8; usize::from(len)];
        out[0..4].copy_from_slice(b"SPV1");
        out[4..6].copy_from_slice(&version.to_le_bytes());
        out[6..8].copy_from_slice(&len.to_le_bytes());
        out[8..12].copy_from_slice(&640u32.to_le_bytes());
        out[12..16].copy_from_slice(&480u32.to_le_bytes());
        // A capture time whose bytes read as a JPEG's start: the image must not be found there.
        out[16..24].copy_from_slice(&[0xFF, 0xD8, 0xFF, 0xE0, 0, 0, 0, 0]);
        out[24..32].copy_from_slice(&7u64.to_le_bytes());
        out[32..40].copy_from_slice(&2u64.to_le_bytes());
        out[40..44].copy_from_slice(&30_000u32.to_le_bytes());
        out[44..48].copy_from_slice(&8_000u32.to_le_bytes());
        out[48..52].copy_from_slice(&1_500u32.to_le_bytes());
        out[52..56].copy_from_slice(&u32::try_from(image.len()).unwrap().to_le_bytes());
        if len >= 64 {
            out[56..64].copy_from_slice(&capture_wall_ns.to_le_bytes());
        }
        out.extend_from_slice(image);
        out
    }

    /// The image of a version 2 preview starts at byte 64, its header's length; a version 1
    /// preview's at 56. Before, the image was searched for in the first 64 bytes: a version 2
    /// preview was refused, and a version 1 preview gave the capture time's bytes as its image.
    #[test]
    fn a_preview_is_read_by_its_header_length() {
        let jpeg = [0xFF, 0xD8, 0xFF, 0xDB, 0x00, 0x43, 0x00, 0xFF, 0xD9];
        let v2 = preview(2, 64, 1_764_000_000_123_456_789, &jpeg);
        let (mime, image, header) = super::extract_image_payload(&v2).expect("a version 2 preview");
        assert_eq!((mime, image), ("image/jpeg", jpeg.as_slice()));
        let header = header.unwrap();
        assert_eq!(
            header,
            super::PreviewHeader {
                width: 640,
                height: 480,
                // Bytes 16..24, the source frame's capture time (here the bytes that look like a JPEG start).
                timestamp_ns: u64::from_le_bytes([0xFF, 0xD8, 0xFF, 0xE0, 0, 0, 0, 0]),
                sequence: 7,
                dropped: 2,
                fps_milli: 30_000,
                exposure_us: 8_000,
                gain_milli: 1_500,
                capture_wall_ns: Some(1_764_000_000_123_456_789),
            }
        );

        let v1 = preview(1, 56, 0, &jpeg);
        let (_, image, header) = super::extract_image_payload(&v1).expect("a version 1 preview");
        assert_eq!(image, jpeg.as_slice());
        assert_eq!(header.unwrap().capture_wall_ns, None);

        // A newer, longer header is taken by its length.
        let v3 = preview(3, 80, 5, &jpeg);
        let (_, image, header) = super::extract_image_payload(&v3).expect("a longer header");
        assert_eq!(image, jpeg.as_slice());
        assert_eq!(header.unwrap().capture_wall_ns, Some(5));

        // A board that did not know its wall time writes 0: no capture time.
        let unstamped = preview(2, 64, 0, &jpeg);
        assert_eq!(
            super::extract_image_payload(&unstamped)
                .unwrap()
                .2
                .unwrap()
                .capture_wall_ns,
            None
        );

        // An image cut short, or a header length under version 1's, is not a preview.
        assert_eq!(super::extract_image_payload(&v2[..v2.len() - 1]), None);
        let mut short = v2.clone();
        short[6..8].copy_from_slice(&40u16.to_le_bytes());
        assert_eq!(super::extract_image_payload(&short), None);
    }

    /// Latency is this computer's wall clock moved onto the board's, less the capture time.
    #[test]
    fn preview_latency_moves_this_clock_onto_the_boards() {
        let capture = 1_764_000_000_000_000_000u64;
        // The board's clock is 250 ms ahead of this one; this one reads 50 ms after the capture
        // by the board's clock less the offset.
        let now = i128::from(capture) - 250_000_000 + 50_000_000;
        assert!((super::preview_latency_ms(capture, 250_000_000, now) - 50.0).abs() < 1e-9);
        assert!(
            (super::preview_latency_ms(capture, -250_000_000, now + 500_000_000) - 50.0).abs()
                < 1e-9
        );
    }

    /// A preview header as a real board sent it: Raze #2 on helios-raze 2026.1.0-dev.1129, topic
    /// `styx.lemnos:cam0-sensor.preview`, read over Orion on 2026-12-05 (`orion-run --topic`), with the
    /// computer's wall time when it came and Orion's clock offset asked right after. The picture is
    /// not kept (it showed the room); zeros of the same length stand in for it.
    #[test]
    fn a_real_boards_preview_header_reads_with_its_latency() {
        const HEADER: &str = "535056310200400080020000900100009a893eb73c000000c34e000000000000\
                              00000000000000009fd40100a31f0000230f00007d3300007a48310c9158ee18";
        let mut sample: Vec<u8> = (0..HEADER.len() / 2)
            .map(|i| u8::from_str_radix(&HEADER[2 * i..2 * i + 2], 16).unwrap())
            .collect();
        assert_eq!(sample.len(), super::PREVIEW_V2_LEN);
        sample.resize(super::PREVIEW_V2_LEN + 13_181, 0);
        let (header, image) = super::read_preview(&sample).expect("the board's header reads");
        assert_eq!((header.width, header.height), (640, 400));
        assert_eq!((header.sequence, header.dropped), (20_163, 0));
        assert_eq!(header.fps_milli, 119_967);
        assert_eq!((header.exposure_us, header.gain_milli), (8_099, 3_875));
        assert_eq!(image.len(), 13_181);
        let capture = header
            .capture_wall_ns
            .expect("version 2 carries the capture time");
        assert_eq!(capture, 1_796_470_681_365_465_210);
        let latency = super::preview_latency_ms(capture, 695_886, 1_796_470_681_389_819_930);
        assert!((latency - 25.05).abs() < 0.01, "{latency}");
    }

    /// The board page's slot installs run with the jobs' timing, whose step bound lets a push run
    /// to the board's commit ceiling. The engine's default (600 s) ended an install the board was
    /// still committing (ceiling 900 s).
    #[tokio::test(flavor = "multi_thread")]
    async fn the_board_pages_installs_run_on_the_jobs_timing() {
        let dir = tempfile::tempdir().unwrap();
        let core = Core::open(Options::new(Some(Dirs::under(dir.path())), Mode::Sim)).await;
        let installs = super::installs(&core).await.unwrap();
        assert_eq!(installs.jobs().timing(), core.job_timing());
        assert_eq!(
            installs.jobs().timing().step_timeout,
            atlas_files::JOB_STEP_TIMEOUT
        );
        assert!(atlas_files::JOB_STEP_TIMEOUT > atlas_files::BOARD_COMMIT_CEILING);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn camera_snapshot_save_decodes_data_url_to_disk() {
        let dir = tempfile::tempdir().unwrap();
        let core = Core::open(Options::new(Some(Dirs::under(dir.path())), Mode::Sim)).await;
        // Minimal valid JPEG SOI+EOI bytes base64-encoded inside a data URL.
        let res = super::save_snapshot(
            &core,
            serde_json::json!({
                "filename": "../../cam0-test.jpg",
                "data_base64": "data:image/jpeg;base64,/9j/2Q=="
            }),
        )
        .await
        .expect("snapshot save succeeds");
        let path = res["path"].as_str().expect("path string");
        assert_eq!(res["bytes"].as_u64(), Some(4));
        let written = std::fs::read(path).expect("snapshot file written");
        assert_eq!(written, [0xFF, 0xD8, 0xFF, 0xD9]);
        let _ = std::fs::remove_file(path);
    }

    /// Verifies `run_locate`'s `indicator/1` call encoding matches Lemnos's Orion bridge contract
    /// (`service/orion/src/calls.rs:10-18` and `contracts/indicator/src/lib.rs:72,91`):
    /// action `<resource>.call`, targeted to the resource, args `indicator/1:locate <seconds>` with
    /// `seconds` within `1..=600` (`MAX_LOCATE_SECONDS`).
    #[test]
    fn indicator_locate_call_matches_lemnos_contract() {
        let call = super::locate_indicator_call("lemnos.lights", super::LOCATE_SECONDS)
            .expect("valid indicator resource call");
        assert_eq!(call.name, "lemnos.lights.call");
        assert_eq!(
            call.target,
            orion::actions::Target::Resource(
                orion::types::ResourceName::new("lemnos.lights").expect("valid resource name")
            )
        );
        let text = std::str::from_utf8(&call.args).expect("UTF-8 text call");
        assert_eq!(text, "indicator/1:locate 5");
        let (method, secs_word) = text.split_once(' ').expect("method and seconds argument");
        assert_eq!(method, "indicator/1:locate");
        let secs: u16 = secs_word.parse().expect("u16 seconds");
        assert!((1..=600).contains(&secs));
    }
}

/// Installs the slot of an OS image on board `id` (`board.slots.install`): the file given, or the one the person
/// picks. `keep_data`: install even when the image is of another product than the board runs, keeping its data.
async fn install_slot(core: &Core, id: &str, path: Option<String>, keep_data: bool) -> CallResult {
    let target = target(core, id)?;
    let handle = connected(core, &target)?;
    let chosen = if let Some(explicit) = path.filter(|p| !p.trim().is_empty()) {
        Some(PathBuf::from(explicit))
    } else {
        let picker = lock(&core.boards().picker).clone();
        let Some(picker) = picker else {
            return Err(CallError("this build has no way to choose a file".into()));
        };
        tokio::task::spawn_blocking(move || {
            picker.pick("Choose an OS image to install", &["flash", "xz", "img"])
        })
        .await
        .map_err(|error| CallError(error.to_string()))?
    };
    let Some(path) = chosen else {
        return Ok(Value::Null);
    };
    let file = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let installs = installs(core).await?;
    let address: Address = target
        .address
        .parse()
        .map_err(|_| CallError(format!("{} is not an Orion address", target.address)))?;
    drop(handle);
    let offered = target.capabilities.reading(CapabilityKind::Slots) == Granted::Granted;
    core.log().breadcrumb(&format!(
        "install {file} on {id}{}",
        if keep_data { " (keeping its data)" } else { "" }
    ));
    let job = installs
        .submit(
            target.key.clone(),
            &address,
            &target.family,
            offered,
            InstallRequest {
                source: Source::image(path.clone()),
                starred: false,
                running_product: running_product(core, id),
                keep_data,
            },
        )
        .await
        .map_err(|error| CallError(slot_words(&error)))?;
    if let Some(entry) = lock(&core.boards().open).get_mut(id) {
        entry.install = Some(Following { job, file, path });
        entry.dirty.notify_one();
    }
    Ok(json!({ "job": job.0 }))
}

/// The product board `id` runs (its `version.product` fact), when it says one.
fn running_product(core: &Core, id: &str) -> Option<String> {
    let key = DeviceKey::parse(id)?;
    core.with_inventory(|inventory| {
        inventory
            .get(&key)
            .and_then(|record| record.identity.versions.get("product").cloned())
    })
    .filter(|product| !product.is_empty())
}
