//! A simulated helios-api on the simulated node: its own Orion program beside the node logic, as
//! helios-api is beside lemnosd on a board. It offers the board API over Orion in the shape HeliOS
//! gives it (HeliOS `crates/helios-api/src/orion_api.rs`, `api/board.toml`), for the calls Atlas's
//! Logs and Restart use:
//!
//! - the board is the resource `helios-<family>-<serial>` ([`resource_name`]), with a record listing its
//!   actions by full name (`<resource>.<call>`);
//! - each call is an action of the same name on that resource, JSON in and out; a failed call fails
//!   with its error as the detail;
//! - `board.journal` (`unit`, `lines`, `after`, `before`): the newest lines of one unit or of all, oldest
//!   first; with `after`, the oldest lines after it; with `before`, the newest lines before it; not both. `next`
//!   (and `cursor`) is the last line's cursor, `older` the first's while an older line is there (HeliOS
//!   `crates/helios-api/src/journal.rs`); its answers have room for any page, so `truncated` is false. One line is
//!   added every [`LINE_EVERY`], so following finds new lines;
//! - `board.journal.units`: the units with lines, sorted;
//! - `board.software.restart`: answers null and adds the line a restart leaves;
//! - `board.nt4.get`, `.set`, `.reset` and `board.hostname.get`, `.set`: the NT4 link and the network name
//!   the board keeps, in helios-api's shapes (`orion_bridge.rs` `nt4_now_json`, `hostname_now_json`). A
//!   set changes what it is given and leaves the rest as it is; `off` switches client mode off;
//! - `board.pipeline.list` and `.catalog`: no daedalusd, in helios-api's `pipeline_list` and
//!   `pipeline_catalog` shapes (`available` false, with the reason, and `next` null). Started with catalog
//!   nodes ([`SimHelios::start_with_catalog`]), the catalog is paged as helios-api pages it (HeliOS 268f9226
//!   `api/board.toml` `board.pipeline.catalog`, `pipeline_bridge.rs` `cmd_catalog`): `after` a node id (empty:
//!   the first page), `count` the nodes on the page, `next` the id to ask after, null on the last page. The whole
//!   catalog is served page for page as HeliOS recorded it ([`FIXTURE`]); a shorter one (its first nodes) is paged
//!   by [`CATALOG_PER_PAGE`] nodes where helios-api pages by 32 KiB, so a short list spans pages. With a
//!   catalog it runs daedalusd: `.list` gives its stored pipelines ([`GRAPHS`]) and the running one; `.activate`
//!   and `.stop` start and stop one; `.patch` holds a run's settings and reports them back, refusing one out of
//!   range in helios-api's words, with no effect on what the run finds; `.heatmap` gives the running one's step
//!   timings ([`STEPS`]) and its run as daedalusd reports it ([`FIXTURE`]); `.detections` its one tag
//!   ([`TAG_ID`]), all in helios/api/board.toml's shapes.
//!
//! - `calibration.*`: one session at a time, in helios-api's shapes and words as Raze #2 gave them (HeliOS dev.1142,
//!   2026-12-05), see [`crate::calibration`]. By default the simulated camera sees no target, so every frame says
//!   `not_detected` and a capture is refused; [`SimHelios::set_calibration_target`] puts one in view.
//!
//! The checks and their words are helios-api's (`journal.rs` `Ask::from_args`, `orion_bridge.rs`
//! `Nt4Request::from_args` and `hostname_request` at HeliOS 4ca583c2). It is a test aid for the
//! app's pages; nothing here stands for a board's behaviour beyond these shapes.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use orion::actions::{ActionDecl, Outcome, Registration, Request, Target};
use orion::provider::ResourceState;
use orion::records::{RecordClass, RecordEntry};
use orion::topics::{Field, FieldId, FieldType, OnSubscribe, Publisher, SampleTime, TopicDecl};
use orion::types::{HlcTimestamp, ResourceName};
use orion::{Address, Orion};
use orion_msg_records::{Offered, ResourceDescription, ResourceRecord};
use orion_wire::body::encode_fields;
use orion_wire::{Bytes, List};
use serde_json::{Value, json};

/// The program name it connects as (a board's is `helios-api`).
pub const PROGRAM: &str = "helios-api";
/// The calls it offers.
pub const CALLS: [&str; 66] = [
    "board.journal",
    "board.journal.units",
    "board.software.restart",
    "board.nt4.get",
    "board.nt4.set",
    "board.nt4.reset",
    "board.hostname.get",
    "board.hostname.set",
    "board.pipeline.list",
    "board.pipeline.catalog",
    "board.pipeline.activate",
    "board.pipeline.heatmap",
    "board.pipeline.detections",
    "board.pipeline.mesh",
    "board.pipeline.stop",
    "board.pipeline.patch",
    "board.pipeline.deploy",
    "board.pipeline.graph",
    "board.pipeline.tag_map",
    "board.pipeline.trigger",
    "calibration.start",
    "calibration.frames",
    "calibration.capture",
    "calibration.drop_views",
    "calibration.view",
    "calibration.reset",
    "calibration.solve",
    "calibration.save",
    "calibration.get",
    "calibration.put",
    "camera.mount.get",
    "camera.mount.set",
    "calibration.stop",
    "imu.stream.start",
    "imu.stream.stop",
    "imu.calibration.get",
    "imu.calibration.set",
    "imu.calibration.clear",
    // The LED manager (crate::led).
    "led.states",
    "led.state.set",
    "led.state.restore",
    "led.request",
    "led.release",
    "led.status",
    "board.ring.set",
    // The add-on manager (crate::addons, HeliOS's own store).
    "addon.list",
    "addon.keys",
    "addon.upload",
    "addon.install",
    "addon.enable",
    "addon.disable",
    "addon.remove",
    "addon.rollback",
    "addon.verify",
    "addon.logs",
    "addon.describe",
    "addon.icon",
    "addon.settings.get",
    "addon.settings.set",
    "addon.claims.get",
    "addon.claims.set",
    "addon.cameras.set",
    "addon.nt4.set",
    "board.diagnostics.capture",
    "board.diagnostics.fetch",
    "board.clock.peers",
];
/// The stream a simulated calibration session reads, and its frame size (the simulated camera's).
pub const CALIBRATION_STREAM: &str = crate::calibration::STREAM;
pub const CALIBRATION_SIZE: (u32, u32) = crate::calibration::SIZE;
/// Why the simulated board has no pipelines: it runs no daedalusd.
pub const NO_PIPELINES: &str = "daedalusd is not running on the simulated board";
/// The network name the simulated board has from its image.
pub const IMAGE_HOSTNAME: &str = "sim-board";
/// The pipelines a simulated daedalusd has stored, by name: the ones HeliOS builds, which every board lists, in the
/// order helios-api lists them in `pipelines` ([`FIXTURE`] `pipeline_list`; its `graphs` are the same names sorted).
pub const GRAPHS: [&str; 7] = [
    "apriltag-live",
    "mapping-3d-live",
    "mono-depth-live",
    "stereo-depth-live",
    "stereo-mapping-3d-live",
    "ml-detect-live",
    "ml-classify-live",
];
/// The steps of an active simulated tag pipeline and their average time, in µs: its heatmap's rows, by the names
/// its run report gives its nodes ([`FIXTURE`]).
pub const STEPS: [(&str, f64); 2] = [("Camera Input", 1200.0), ("AprilTag Pose", 800.0)];
/// The board.pipeline answers of a host built as daedalusd builds one, with the plugins an image loads, kept as
/// HeliOS wrote them (`board-pipeline.json`, helios-api `conformance::simulator_fixture` at HeliOS aa0ba5c9; its
/// `from` names each library's commit and that it was built on a PC, not a board): the catalog's pages, the list,
/// and for each preset its document (`board.pipeline.graph`) and a run's report (`board.pipeline.heatmap` `run`).
pub const FIXTURE: &str = include_str!("board-pipeline.json");

fn fixture() -> &'static Value {
    static PARSED: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
    PARSED.get_or_init(|| serde_json::from_str(FIXTURE).unwrap_or(Value::Null))
}

/// The catalog's nodes, in the order its recorded pages give them.
fn fixture_nodes() -> impl Iterator<Item = &'static Value> {
    fixture()["catalog_pages"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|page| page["nodes"].as_array().into_iter().flatten())
}

/// The plan a run of a graph of the user's own reports, as daedalusd explains one it planned from that document with
/// nothing inserted: each node at its document index, of its kind (`id`; `host` for the host bridge), named by its
/// label, and the document's edges. */
fn plan_of_document(document: &Value) -> Value {
    let nodes = document["graph"]["nodes"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let kind = |node: &Value| {
        if node["kind"] == "host_bridge" {
            "host".to_owned()
        } else {
            node["id"].as_str().unwrap_or_default().to_owned()
        }
    };
    let edges: Vec<Value> = document["graph"]["edges"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|edge| {
            json!({
                "from_node": edge["from"]["node"], "from_port": edge["from"]["port"],
                "to_node": edge["to"]["node"], "to_port": edge["to"]["port"],
                "conversion": [], "transfer": [],
            })
        })
        .collect();
    json!({
        "nodes": nodes.iter().enumerate().map(|(at, node)| json!({ "id": kind(node), "node": at })).collect::<Vec<_>>(),
        "labels": nodes.iter().enumerate().map(|(at, node)| node["label"].as_str().map_or_else(|| format!("{}#{at}", kind(node)), str::to_owned)).collect::<Vec<_>>(),
        "edges": edges,
        "ports": [],
    })
}

/// The document a preset runs as, as `board.pipeline.graph` gave it ([`FIXTURE`]); null for a name that is no preset.
fn preset_document(graph: &str) -> Value {
    fixture()["presets"][graph]["graph"]["document"].clone()
}
/// The tag an active simulated pipeline sees.
pub const TAG_ID: u64 = 7;
/// The first simulated tag and how far ahead of the camera it is, in metres, unless told otherwise.
const TAG_AT: (u64, f64) = (TAG_ID, 1.5);

/// How the simulated board takes a pipeline start or stop (`board.pipeline.activate` / `.stop`): as asked, refused
/// with a reason, or never answered (the call runs out its wait), so the app's tests see each.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PipelineFault {
    None,
    Refuse,
    Silent,
}

impl PipelineFault {
    /// `none`, `refuse` or `silent`.
    #[must_use]
    pub fn parse(words: &str) -> Option<Self> {
        match words {
            "none" => Some(Self::None),
            "refuse" => Some(Self::Refuse),
            "silent" => Some(Self::Silent),
            _ => None,
        }
    }

    fn encode(self) -> u8 {
        self as u8
    }

    fn decode(bits: u8) -> Self {
        match bits {
            1 => Self::Refuse,
            2 => Self::Silent,
            _ => Self::None,
        }
    }
}

/// The refusal the simulated board gives under [`PipelineFault::Refuse`].
pub const PIPELINE_REFUSAL: &str = "the board refused the pipeline change (simulated)";

/// How many tags each frame's result carries: `Fixed(n)` every frame (1 unless told otherwise), or `Cycle(max)`: 0, 1,
/// ... `max` and again, one step a second, so a viewer sees results go from none to many and back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tags {
    Fixed(u32),
    Cycle(u32),
}

impl Tags {
    /// `3` or `cycle:5`.
    #[must_use]
    pub fn parse(words: &str) -> Option<Self> {
        match words.strip_prefix("cycle:") {
            Some(max) => max.parse().ok().filter(|max| *max <= 16).map(Self::Cycle),
            None => words.parse().ok().filter(|n| *n <= 16).map(Self::Fixed),
        }
    }

    const CYCLE: u32 = 1 << 31;

    fn encode(self) -> u32 {
        match self {
            Self::Fixed(n) => n,
            Self::Cycle(max) => max | Self::CYCLE,
        }
    }

    fn decode(bits: u32) -> Self {
        if bits & Self::CYCLE == 0 {
            Self::Fixed(bits)
        } else {
            Self::Cycle(bits & !Self::CYCLE)
        }
    }

    /// The tags in the frame with this sequence number, at `rate_hz` frames a second.
    fn count_at(self, sequence: u64, rate_hz: f64) -> u32 {
        match self {
            Self::Fixed(n) => n,
            Self::Cycle(max) => {
                let per_step = rate_hz.round().max(1.0) as u64;
                ((sequence / per_step) % (u64::from(max) + 1)) as u32
            }
        }
    }
}
/// A tag in a simulated camera's view, as a result gives its pose: from the camera's optical frame (x right, y down,
/// z forward, metres), with `quat` [w, x, y, z] the tag's own axes in it (the identity faces the camera).
#[derive(Debug, Clone)]
pub struct PlacedTag {
    pub id: u64,
    pub translation: [f64; 3],
    pub quat: [f64; 4],
}

/// What the simulated board takes from a test: what its cameras see, the robot pose solved from it, and the boards
/// its clock hears.
#[derive(Debug, Clone)]
struct InView {
    /// The first tag's id and how far ahead of the camera it is, in metres.
    tag_at: (u64, f64),
    /// What single cameras see instead, by their streams; `None` for one that gives no results.
    cameras: BTreeMap<String, Option<Vec<PlacedTag>>>,
    /// The robot pose the tag graph solves from what it sees, as a test gives it (the sim solves none of its own);
    /// it goes out through HeliOS's ambiguity floor ([`refuse_ambiguous`]).
    robot_pose: Option<Value>,
    /// `board.clock.peers`' answer, as a test gives it: none by default (the board hears no peer), so the sim makes
    /// up no offset.
    clock_peers: Vec<Value>,
    /// Each run's latest daedalusd fault by its graph, as a test gives it (`{node, reason, consecutive}`): on its
    /// `runs[]` entry until the test clears it (HeliOS f3849c86: until the run's next result). None by default.
    run_faults: BTreeMap<String, Value>,
    /// Whether mono depth runs an AI depth model (Eidos `ml.depth`): its depth goes out relative (`kind`
    /// `relative_inverse`, source `ml`, no points) instead of the mapper's metric depth. Off by default.
    ml_depth: bool,
}

impl Default for InView {
    fn default() -> Self {
        Self {
            tag_at: TAG_AT,
            cameras: BTreeMap::new(),
            robot_pose: None,
            clock_peers: Vec::new(),
            run_faults: BTreeMap::new(),
            ml_depth: false,
        }
    }
}

/// The robot pose ambiguity at and above which HeliOS does not call the pose valid (helios-api `pipeline_bridge.rs`
/// `AMBIGUITY_REFUSED`, HeliOS 1ba356c5).
const AMBIGUITY_REFUSED: f64 = 0.4;

/// `pose` as HeliOS sends it on (helios-api `pipeline_bridge.rs` `refuse_ambiguous`, HeliOS 1ba356c5): with `valid`
/// false, `refused` "ambiguity" and `why` when its `ambiguity` is [`AMBIGUITY_REFUSED`] or more; its numbers kept.
fn refuse_ambiguous(mut pose: Value) -> Value {
    let ambiguity = pose["ambiguity"].as_f64().unwrap_or(0.0);
    if pose["valid"] == true && ambiguity >= AMBIGUITY_REFUSED {
        pose["valid"] = json!(false);
        pose["refused"] = json!("ambiguity");
        pose["why"] = json!(format!(
            "ambiguity {ambiguity:.2} is {AMBIGUITY_REFUSED} or more: its tags may be solved as their mirror"
        ));
    }
    pose
}

/// The stream a camera socket carries (helios-api `calibration.rs` `stream_of`).
fn stream_of(socket: &str) -> String {
    let name = socket.rsplit('/').next().unwrap_or(socket);
    name.strip_suffix(".sock").unwrap_or(name).to_owned()
}

/// How many catalog nodes a page of the simulated catalog holds.
pub const CATALOG_PER_PAGE: usize = 2;
/// How often a new journal line comes.
pub const LINE_EVERY: Duration = Duration::from_secs(1);
/// helios-api's most lines in one answer (`journal.rs` `MAX_LINES`).
const MAX_LINES: u64 = 5000;
/// How often the loop wakes when nothing is asked: under a frame period of the simulated camera, so each frame's
/// tag result and calibration message go out as that frame comes (helios-api's loop wakes every 5 ms).
const TICK: Duration = Duration::from_millis(5);
/// The live topics after the resource's name, their largest sample and the samples each keeps, as helios-api
/// declares them (`orion_api.rs` `TOPICS` at HeliOS aad1ad1b): `detections` one sample per tag result, `calibration`
/// one per calibration frame message or solve result; `imu` one per sensor batch of the IMU's sample stream
/// (HeliOS 57f10d20 api/board.toml `imu:*`, `imu_batch`); `addons` the add-on list on each change (HeliOS a9dea729).
const TOPICS: [(&str, u32, u32); 4] = [
    ("detections", 64 * 1024, 8),
    ("calibration", 256 * 1024, 8),
    ("imu", 64 * 1024, 8),
    ("addons", 256 * 1024, 2),
];
/// [`TOPICS`]' index of `addons`.
const ADDONS_TOPIC: usize = 3;
/// How often the add-on list is read again for a change nobody asked for (helios-api's watcher, a9dea729).
const ADDONS_WATCH: Duration = Duration::from_secs(2);
/// Each topic's one field: the JSON text.
const FIELDS: [Field<'static>; 1] = [Field {
    name: "json",
    ty: FieldType::Text,
    unit: "",
    type_name: "",
}];

/// The board's resource: `helios-` and its board id (`<family>:<serial>`), every character a resource
/// name may not hold, and the `:`, made a `-`; at most 48 bytes (HeliOS `orion_api.rs`
/// `resource_name`).
#[must_use]
pub fn resource_name(board_id: &str) -> String {
    let mut name = String::from("helios-");
    name.extend(board_id.chars().map(|c| {
        if c.is_ascii_alphanumeric() || "._-".contains(c) {
            c
        } else {
            '-'
        }
    }));
    name.truncate(48);
    name
}

/// One journal line.
#[derive(Clone, Debug)]
struct Line {
    ts_ms: u64,
    unit: &'static str,
    level: &'static str,
    text: String,
}

/// The journal: the lines the board starts with, one more each [`LINE_EVERY`]; and the NT4 link and
/// network name it keeps.
#[derive(Debug)]
struct Journal {
    lines: Vec<Line>,
    started: Instant,
    ticks: u64,
    link: Link,
    hostname: Option<String>,
    /// The catalog's nodes; none when the board has no daedalusd.
    catalog: Vec<Value>,
    /// Concurrently running pipelines, as helios-api keeps them (`active` is the newest/primary).
    active_runs: Vec<Active>,
    /// The user's own graphs the board keeps (`board.pipeline.deploy`), by name: their documents.
    stored: Vec<(String, Value)>,
    /// The last run id given.
    runs: u64,
    /// The calibration session and the calibrations saved.
    calibration: crate::calibration::Calibration,
    /// The IMU's sample stream and calibration store, shared with [`SimHelios::set_imu`].
    imu: Arc<Mutex<crate::imu_cal::ImuCal>>,
    /// How many tags a result carries (see [`Tags`]).
    tags: Tags,
    /// Active board AprilTag field map (`board.pipeline.tag_map` / Orion `field.tag_map`).
    tag_map: TagMapState,
    in_view: InView,
    leds: crate::led::Leds,
}

#[derive(Debug, Clone)]
struct SavedTagMap {
    id: String,
    name: String,
    tag_size_m: f64,
    field_length_m: f64,
    field_width_m: f64,
    tags: Vec<Value>,
}

#[derive(Debug, Clone)]
struct TagMapState {
    id: String,
    name: String,
    tag_size_m: f64,
    field_length_m: f64,
    field_width_m: f64,
    tags: Vec<Value>,
    saved_maps: BTreeMap<String, SavedTagMap>,
}

impl Default for TagMapState {
    fn default() -> Self {
        Self {
            id: "2026-rebuilt-welded".into(),
            name: "FRC 2026 REBUILT (Welded)".into(),
            tag_size_m: 0.1651,
            field_length_m: 16.541,
            field_width_m: 8.069,
            tags: Vec::new(),
            saved_maps: BTreeMap::new(),
        }
    }
}

/// A running pipeline: what `board.pipeline.activate` started (helios-api `pipeline_bridge.rs` `Active`).
#[derive(Debug, Clone)]
struct Active {
    graph: String,
    run_id: u64,
    family: String,
    tracked: bool,
    pyramid_level: u64,
    tag_size_m: f64,
    /// The run's other settings, held as a board holds them ([`Settings`]).
    settings: Settings,
    /// The stream of the camera it runs on.
    camera: String,
    /// The capture time of the newest frame when it started: a mapping run's map grows from it.
    started_ns: u64,
}

/// A tag a run found in a frame: its middle and side in pixels, and where it is from the camera.
struct Found {
    id: u64,
    at: (f64, f64),
    side: f64,
    translation: [f64; 3],
    quat: [f64; 4],
}

impl Active {
    /// `pipeline_active` (helios/api/board.toml).
    fn json(&self) -> Value {
        json!({
            "graph": self.graph,
            "run_id": self.run_id,
            "family": self.family,
            "tracked": self.tracked,
            "pyramid_level": self.pyramid_level,
            "tag_size_m": self.tag_size_m,
            "socket": Value::Null,
            "model_path": self.settings.model_path,
            "labels_path": self.settings.labels_path,
            "confidence": self.settings.confidence,
            "top_k": self.settings.top_k,
            "accelerator": self.settings.accelerator,
        })
    }
}

/// A run's settings beyond the tag ones, as helios-api's `Settings` holds them (`pipeline_store.rs` at d55819d5): a
/// run reports them whether or not its preset uses them.
#[derive(Clone, Debug, PartialEq)]
struct Settings {
    model_path: Option<String>,
    labels_path: Option<String>,
    confidence: f64,
    top_k: u64,
    accelerator: String,
    layout: String,
    swap_eyes: bool,
}

impl Default for Settings {
    /// helios/api/board.toml's defaults for `board.pipeline.activate`.
    fn default() -> Self {
        Self {
            model_path: None,
            labels_path: None,
            confidence: 0.25,
            top_k: 5,
            accelerator: "auto".into(),
            layout: "field".into(),
            swap_eyes: true,
        }
    }
}

/// The family name a board keeps for `raw` (helios-api `normalize_family`): `tag36h11` and `36h11` are
/// `apriltag_36h11`, and so on; another name stays as given.
fn normalize_family(raw: &str) -> String {
    let s = raw.trim().to_ascii_lowercase();
    let named = match s.as_str() {
        "36h11" | "tag36h11" | "apriltag36h11" | "apriltag_36h11" => "apriltag_36h11",
        "16h5" | "tag16h5" | "apriltag16h5" | "apriltag_16h5" => "apriltag_16h5",
        "25h9" | "tag25h9" | "apriltag25h9" | "apriltag_25h9" => "apriltag_25h9",
        "36h10" | "tag36h10" | "apriltag36h10" | "apriltag_36h10" => "apriltag_36h10",
        "4x4_50" | "aruco4x4" | "aruco_4x4_50" => "aruco_4x4_50",
        "5x5_50" | "aruco5x5" | "aruco_5x5_50" => "aruco_5x5_50",
        "6x6_50" | "aruco6x6" | "aruco_6x6_50" => "aruco_6x6_50",
        _ => return s,
    };
    named.to_owned()
}

/// Refuses a setting in `args` out of its range or of the wrong kind, in helios-api's words (HeliOS 2eeca442,
/// `Settings::check` in pipeline_store.rs: `activate`, `patch` and `deploy` refuse before anything runs):
/// "`<key>` is <range>, not <value>". An empty text or null names nothing.
fn check_settings(args: &Value) -> Result<(), String> {
    let refuse =
        |key: &str, range: &str, value: &Value| Err(format!("`{key}` is {range}, not {value}"));
    let given = |key: &str| {
        args.get(key)
            .filter(|v| !v.is_null() && v.as_str() != Some(""))
    };
    if let Some(v) = given("pyramid_level")
        && !v.as_u64().is_some_and(|n| n <= 3)
    {
        return refuse("pyramid_level", "a whole number from 0 to 3", v);
    }
    if let Some(v) = given("top_k")
        && !v.as_u64().is_some_and(|n| (1..=50).contains(&n))
    {
        return refuse("top_k", "a whole number from 1 to 50", v);
    }
    if let Some(v) = given("confidence")
        && !v.as_f64().is_some_and(|c| c > 0.0 && c < 1.0)
    {
        return refuse("confidence", "a number over 0 and under 1", v);
    }
    if let Some(v) = given("tag_size_m")
        && !v.as_f64().is_some_and(|s| s.is_finite() && s > 0.0)
    {
        return refuse("tag_size_m", "a size in metres over 0", v);
    }
    if let Some(v) = given("layout")
        && !v.as_str().is_some_and(|l| ["field", "none"].contains(&l))
    {
        return refuse("layout", "one of field, none", v);
    }
    if let Some(v) = given("accelerator")
        && !v
            .as_str()
            .is_some_and(|a| ["auto", "cpu", "npu"].contains(&a))
    {
        return refuse("accelerator", "one of auto, cpu, npu", v);
    }
    for key in ["tracked", "swap_eyes"] {
        if let Some(v) = given(key)
            && !v.is_boolean()
        {
            return refuse(key, "true or false", v);
        }
    }
    Ok(())
}

/// The settings `args` gives over `run`'s, as a board takes them (helios-api `Settings::take`), once
/// [`check_settings`] has passed them: an empty text names nothing. Nothing else about the run changes: what its
/// frames give is the same.
fn take_settings(run: &mut Active, args: &Value) {
    let text = |key: &str| {
        args.get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
    };
    if let Some(family) = text("family") {
        run.family = normalize_family(family);
    }
    if let Some(tracked) = args.get("tracked").and_then(Value::as_bool) {
        run.tracked = tracked;
    }
    if let Some(level) = args.get("pyramid_level").and_then(Value::as_u64) {
        run.pyramid_level = level;
    }
    if let Some(size) = args
        .get("tag_size_m")
        .and_then(Value::as_f64)
        .filter(|s| s.is_finite() && *s > 0.0)
    {
        run.tag_size_m = size;
    }
    let s = &mut run.settings;
    if let Some(path) = text("model_path") {
        s.model_path = Some(path.to_owned());
    }
    if let Some(path) = text("labels_path") {
        s.labels_path = Some(path.to_owned());
    }
    if let Some(confidence) = args
        .get("confidence")
        .and_then(Value::as_f64)
        .filter(|c| *c > 0.0 && *c < 1.0)
    {
        s.confidence = confidence;
    }
    if let Some(top_k) = args.get("top_k").and_then(Value::as_u64) {
        s.top_k = top_k.clamp(1, 50);
    }
    if let Some(accelerator) = text("accelerator").filter(|a| ["auto", "cpu", "npu"].contains(a)) {
        s.accelerator = accelerator.to_owned();
    }
    if let Some(layout) = text("layout").filter(|l| ["field", "none"].contains(l)) {
        s.layout = layout.to_owned();
    }
    if let Some(swap) = args.get("swap_eyes").and_then(Value::as_bool) {
        s.swap_eyes = swap;
    }
}

/// The NT4 link as Orion keeps it: what was set, Orion's defaults for the rest when read.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
struct Link {
    server: Option<String>,
    name: Option<String>,
    period_ms: Option<u32>,
    max_payload: Option<u32>,
    publish: Vec<String>,
    accept: Vec<String>,
    overridden: bool,
}

impl Link {
    /// As helios-api's `nt4_now_json` gives it, with Orion's defaults (name `orion`, 20 ms, 1024 B) in
    /// client mode and zeros when off.
    fn json(&self) -> Value {
        let client = self.server.is_some();
        let peer = self.server.as_deref().and_then(|server| {
            if server.starts_with("team/") {
                Some("192.0.2.42:5810".to_owned())
            } else {
                server
                    .parse::<std::net::SocketAddr>()
                    .ok()
                    .map(|at| at.to_string())
            }
        });
        json!({
            "supported": true,
            "mode": if client { "client" } else { "off" },
            "server": self.server,
            "connected_server": peer,
            "name": if client { self.name.clone().unwrap_or_else(|| "orion".to_owned()) } else { String::new() },
            "period_ms": if client { self.period_ms.unwrap_or(20) } else { 0 },
            "max_payload": if client { self.max_payload.unwrap_or(1024) } else { 0 },
            "connected": client,
            "overridden": self.overridden,
            "publish": self.publish,
            "accept": self.accept,
            "sent": 0, "taken": 0, "expired": 0, "refused": 0,
            "status": if client { "connected" } else { "off" },
        })
    }

    /// `board.nt4.set`, checked and applied as helios-api does: what is given changes, the rest is left.
    fn set(&mut self, args: &Value) -> Result<(), String> {
        let text = |key: &str| {
            args.get(key)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        };
        let number = |key: &str| -> Result<Option<u32>, String> {
            match args.get(key).and_then(Value::as_u64) {
                None | Some(0) => Ok(None),
                Some(n) => u32::try_from(n)
                    .map(Some)
                    .map_err(|_| format!("`{key}` {n} is too large")),
            }
        };
        let list = |key: &str| -> Vec<String> {
            args.get(key)
                .and_then(Value::as_array)
                .map(|items| {
                    items
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default()
        };
        let off = args.get("off").and_then(Value::as_bool) == Some(true);
        let team = args.get("team").and_then(Value::as_u64).unwrap_or(0);
        if off && (text("server").is_some() || team != 0) {
            return Err(
                "`off` switches client mode off: it does not go with a server or team".into(),
            );
        }
        let mut server = text("server");
        if server.is_none() {
            match team {
                0 => {}
                team @ 1..=25599 => server = Some(format!("team/{team}")),
                team => return Err(format!("team {team} is not a team number (1 to 25599)")),
            }
        }
        let name = text("name");
        let period_ms = number("period_ms")?;
        let max_payload = number("max_payload")?;
        let publish = list("publish");
        let accept = list("accept");
        if !off
            && server.is_none()
            && name.is_none()
            && period_ms.is_none()
            && max_payload.is_none()
            && publish.is_empty()
            && accept.is_empty()
        {
            return Err(
                "nothing to change: give a server or team, a name, a period, a payload size, rules or off".into(),
            );
        }
        if off {
            self.server = None;
        } else if server.is_some() {
            self.server = server;
        }
        self.name = name.or(self.name.take());
        self.period_ms = period_ms.or(self.period_ms);
        self.max_payload = max_payload.or(self.max_payload);
        if !publish.is_empty() {
            self.publish = publish;
        }
        if !accept.is_empty() {
            self.accept = accept;
        }
        self.overridden = true;
        Ok(())
    }
}

/// The name `board.hostname.set` gives, checked as one DNS label as helios-api checks it; an empty name
/// gives back the image's.
fn hostname_request(args: &Value) -> Result<Option<String>, String> {
    let Some(name) = args
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    else {
        return Ok(None);
    };
    let label = name.len() <= 63
        && !name.starts_with('-')
        && !name.ends_with('-')
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    if !label {
        return Err(format!(
            "`{name}` is not a network name: up to 63 letters, digits and `-`, not starting or ending with `-`"
        ));
    }
    Ok(Some(name.to_ascii_lowercase()))
}

fn wall_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

impl Journal {
    fn new() -> Self {
        let at = wall_ms().saturating_sub(10_000);
        let line = |n: u64, unit, level, text: &str| Line {
            ts_ms: at + n * 100,
            unit,
            level,
            text: text.to_owned(),
        };
        Self {
            lines: vec![
                line(0, "kernel", "info", "Booting Linux on physical CPU 0x0"),
                line(1, "lemnosd.service", "info", "lemnosd: 6 devices ready"),
                line(
                    2,
                    "orion-comm.service",
                    "info",
                    "orion: listening on 0.0.0.0:9200",
                ),
                line(
                    3,
                    "styx-service.service",
                    "warn",
                    "styx: cam1 has no processed stream",
                ),
                line(
                    4,
                    "helios-api.service",
                    "info",
                    "helios-api: serving on :5800",
                ),
                line(
                    5,
                    "helios-api.service",
                    "error",
                    "helios-api: calibration: no session",
                ),
            ],
            started: Instant::now(),
            ticks: 0,
            link: Link::default(),
            hostname: None,
            catalog: Vec::new(),
            active_runs: Vec::new(),
            stored: Vec::new(),
            tags: Tags::Fixed(1),
            tag_map: TagMapState::default(),
            in_view: InView::default(),
            leds: crate::led::Leds::default(),
            runs: 0,
            calibration: crate::calibration::Calibration::default(),
            imu: Arc::default(),
        }
    }

    /// `board.pipeline.tag_map`: get, select, save, or delete board AprilTag field maps (published on Orion `field.tag_map`).
    fn tag_map_rpc(&mut self, args: &Value) -> Value {
        let action = args
            .get("action")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("");
        let preset_arg = args
            .get("preset")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());

        if action == "delete" {
            if let Some(target_id) = preset_arg {
                self.tag_map.saved_maps.remove(target_id);
                if self.tag_map.id == target_id {
                    self.tag_map.id = "2026-rebuilt-welded".into();
                    self.tag_map.name = "FRC 2026 REBUILT (Welded)".into();
                    self.tag_map.tag_size_m = 0.1651;
                    self.tag_map.field_length_m = 16.541;
                    self.tag_map.field_width_m = 8.069;
                    self.tag_map.tags.clear();
                }
            }
        } else {
            if let Some(preset) = preset_arg {
                match preset {
                    "2026-rebuilt-welded" => {
                        self.tag_map.id = "2026-rebuilt-welded".into();
                        self.tag_map.name = "FRC 2026 REBUILT (Welded)".into();
                        self.tag_map.tag_size_m = 0.1651;
                        self.tag_map.field_length_m = 16.541;
                        self.tag_map.field_width_m = 8.069;
                        self.tag_map.tags.clear();
                    }
                    "2026-rebuilt-andymark" => {
                        self.tag_map.id = "2026-rebuilt-andymark".into();
                        self.tag_map.name = "FRC 2026 REBUILT (AndyMark)".into();
                        self.tag_map.tag_size_m = 0.1651;
                        self.tag_map.field_length_m = 16.518;
                        self.tag_map.field_width_m = 8.043;
                        self.tag_map.tags.clear();
                    }
                    "2025-2026-ftc-decode" => {
                        self.tag_map.id = "2025-2026-ftc-decode".into();
                        self.tag_map.name = "FTC 2025–2026 DECODE".into();
                        self.tag_map.tag_size_m = 0.1016;
                        self.tag_map.field_length_m = 3.6368;
                        self.tag_map.field_width_m = 3.6368;
                        self.tag_map.tags.clear();
                    }
                    "2026-2027-ftc-biobuzz" => {
                        self.tag_map.id = "2026-2027-ftc-biobuzz".into();
                        self.tag_map.name = "FTC 2026–2027 BIOBUZZ".into();
                        self.tag_map.tag_size_m = 0.1016;
                        self.tag_map.field_length_m = 3.6368;
                        self.tag_map.field_width_m = 3.6368;
                        self.tag_map.tags.clear();
                    }
                    "2025-reefscape-welded" => {
                        self.tag_map.id = "2025-reefscape-welded".into();
                        self.tag_map.name = "FRC 2025 REEFSCAPE (Welded)".into();
                        self.tag_map.tag_size_m = 0.1651;
                        self.tag_map.field_length_m = 17.548;
                        self.tag_map.field_width_m = 8.052;
                        self.tag_map.tags.clear();
                    }
                    "none" => {
                        self.tag_map.id = "none".into();
                        self.tag_map.name = "None (Open World)".into();
                        self.tag_map.tags.clear();
                    }
                    other => {
                        if action != "save" {
                            if let Some(saved) = self.tag_map.saved_maps.get(other).cloned() {
                                self.tag_map.id = saved.id;
                                self.tag_map.name = saved.name;
                                self.tag_map.tag_size_m = saved.tag_size_m;
                                self.tag_map.field_length_m = saved.field_length_m;
                                self.tag_map.field_width_m = saved.field_width_m;
                                self.tag_map.tags = saved.tags;
                            } else {
                                self.tag_map.id = other.to_owned();
                                if other == "custom" {
                                    self.tag_map.name = "Custom Tag Map".into();
                                }
                            }
                        } else {
                            self.tag_map.id = other.to_owned();
                        }
                    }
                }
            }
            if let Some(name) = args
                .get("name")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                self.tag_map.name = name.to_owned();
            }
            if let Some(sz) = args
                .get("tag_size_m")
                .and_then(Value::as_f64)
                .filter(|s| s.is_finite() && *s > 0.0)
            {
                self.tag_map.tag_size_m = sz;
            }
            if let Some(fl) = args
                .get("field_length_m")
                .and_then(Value::as_f64)
                .filter(|s| s.is_finite() && *s > 0.0)
            {
                self.tag_map.field_length_m = fl;
            }
            if let Some(fw) = args
                .get("field_width_m")
                .and_then(Value::as_f64)
                .filter(|s| s.is_finite() && *s > 0.0)
            {
                self.tag_map.field_width_m = fw;
            }
            if let Some(tags) = args.get("tags").and_then(Value::as_array) {
                self.tag_map.tags = tags.clone();
                if preset_arg.is_none() {
                    self.tag_map.id = "custom".into();
                }
            }
            if action == "save" {
                let save_id = self.tag_map.id.clone();
                self.tag_map.saved_maps.insert(
                    save_id.clone(),
                    SavedTagMap {
                        id: save_id,
                        name: self.tag_map.name.clone(),
                        tag_size_m: self.tag_map.tag_size_m,
                        field_length_m: self.tag_map.field_length_m,
                        field_width_m: self.tag_map.field_width_m,
                        tags: self.tag_map.tags.clone(),
                    },
                );
            }
        }
        let tag_count = if !self.tag_map.tags.is_empty() {
            self.tag_map.tags.len()
        } else {
            match self.tag_map.id.as_str() {
                "2026-rebuilt-welded" | "2026-rebuilt-andymark" => 32,
                "2025-2026-ftc-decode" => 5,
                "2026-2027-ftc-biobuzz" => 0,
                "2025-reefscape-welded" => 22,
                "none" => 0,
                _ => self.tag_map.tags.len(),
            }
        };
        let saved_list: Vec<Value> = self
            .tag_map
            .saved_maps
            .values()
            .map(|m| {
                json!({
                    "id": m.id,
                    "name": m.name,
                    "tag_count": m.tags.len(),
                    "tag_size_m": m.tag_size_m,
                    "field_length_m": m.field_length_m,
                    "field_width_m": m.field_width_m,
                })
            })
            .collect();
        json!({
            "ok": true,
            "id": self.tag_map.id,
            "name": self.tag_map.name,
            "tag_size_m": self.tag_map.tag_size_m,
            "field_length_m": self.tag_map.field_length_m,
            "field_width_m": self.tag_map.field_width_m,
            "tag_count": tag_count,
            "tags": self.tag_map.tags,
            "saved_maps": saved_list,
            "presets": [
                { "id": "2026-rebuilt-welded", "name": "FRC 2026 REBUILT (Welded)", "tag_count": 32 },
                { "id": "2026-rebuilt-andymark", "name": "FRC 2026 REBUILT (AndyMark)", "tag_count": 32 },
                { "id": "2025-2026-ftc-decode", "name": "FTC 2025–2026 DECODE", "tag_count": 5 },
                { "id": "2026-2027-ftc-biobuzz", "name": "FTC 2026–2027 BIOBUZZ", "tag_count": 0 },
                { "id": "2025-reefscape-welded", "name": "FRC 2025 REEFSCAPE (Welded)", "tag_count": 22 },
                { "id": "none", "name": "None (Open World)", "tag_count": 0 }
            ]
        })
    }

    /// A calibration call, in helios-api's shapes and words (see [`crate::calibration`]).
    fn calibrate(&mut self, name: &str, args: &Value) -> Result<Value, String> {
        self.calibration.set_graph(!self.active_runs.is_empty());
        self.calibration.answer(name, args)
    }

    /// Whether the board runs daedalusd: a simulated one has a catalog.
    fn daedalus(&self) -> bool {
        !self.catalog.is_empty()
    }

    /// `board.pipeline.activate`: runs pipeline `name` (helios-api's defaults for the rest).
    /// `board.pipeline.deploy {graph_json, name, activate}`: keeps a graph document of the user's own under `name`, as
    /// daedalusd's `put_graph` does: a `daedalus.graph` document with a `graph` of `nodes` and `edges`, else refused
    /// with nothing kept. Running a graph of the user's own is not simulated: `activate` is refused, after keeping it.
    fn deploy(&mut self, args: &Value) -> Result<Value, String> {
        if !self.daedalus() {
            return Err(NO_PIPELINES.to_owned());
        }
        let name = args
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .ok_or("put_graph failed: a graph is stored under a name")?
            .to_owned();
        let document: Value = args
            .get("graph_json")
            .and_then(Value::as_str)
            .ok_or("put_graph failed: graph_json is the document as a JSON string")
            .and_then(|text| {
                serde_json::from_str(text).map_err(|_| "put_graph failed: graph_json is not JSON")
            })?;
        if document["format"] != "daedalus.graph"
            || !document["graph"]["nodes"].is_array()
            || !document["graph"]["edges"].is_array()
        {
            return Err(format!(
                "put_graph failed: graph `{name}` was not stored: not a daedalus.graph document"
            ));
        }
        // A setting outside the limits its kind declares is refused as the call's error in daedalusd's words, and
        // what was stored under the name stays (HeliOS aa0ba5c9, Daedalus e2c0a8fb).
        if let Some(refused) = self.range_refusal(&document) {
            return Err(format!("graph `{name}` was not stored: {refused}"));
        }
        self.stored.retain(|(kept, _)| *kept != name);
        self.stored.push((name.clone(), document));
        if args.get("activate").and_then(Value::as_bool) != Some(true) {
            return Ok(json!({ "ok": true, "graph": name, "run_id": Value::Null }));
        }
        // Stored, then run under its name: a full restart of that pipeline's run, beside the others only when
        // `additive` (else in place of the running one, as an activate).
        self.active_runs.retain(|run| run.graph != name);
        let mut start = json!({ "name": name, "additive": args.get("additive").cloned().unwrap_or(json!(false)) });
        if let Some(socket) = args.get("socket") {
            start["socket"] = socket.clone();
        }
        let started = self.activate(&start)?;
        Ok(json!({ "ok": true, "graph": name, "run_id": started["run_id"] }))
    }

    /// The first setting in `document` outside its kind's declared `min`/`max` (or even where `odd`), in daedalusd's
    /// words: "const `<kind>#<index>.<key>` was refused: node `<kind>` port `<key>`: <v> breaks max <max>".
    fn range_refusal(&self, document: &Value) -> Option<String> {
        let nodes = document["graph"]["nodes"].as_array()?;
        for (index, node) in nodes.iter().enumerate() {
            let kind = node["id"].as_str().unwrap_or_default();
            let Some(entry) = self.catalog.iter().find(|entry| entry["id"] == kind) else {
                continue;
            };
            let ports = entry["inputs"].as_array().into_iter().flatten().chain(
                entry["config"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .flat_map(|group| group["fields"].as_array().into_iter().flatten()),
            );
            let Some(consts) = node["consts"].as_object() else {
                continue;
            };
            for port in ports {
                let Some(key) = port["name"].as_str() else {
                    continue;
                };
                let Some(value) = consts.get(key).and_then(|c| c["value"].as_f64()) else {
                    continue;
                };
                let at = format!(
                    "const `{kind}#{index}.{key}` was refused: node `{kind}` port `{key}`: {value}"
                );
                if let Some(min) = port["min"].as_f64().filter(|min| value < *min) {
                    return Some(format!("{at} breaks min {min}"));
                }
                if let Some(max) = port["max"].as_f64().filter(|max| value > *max) {
                    return Some(format!("{at} breaks max {max}"));
                }
                if port["odd"] == true && value.rem_euclid(2.0) != 1.0 {
                    return Some(format!("{at} breaks odd"));
                }
            }
        }
        None
    }

    /// The document a graph of the user's own is kept as, by name.
    fn stored_document(&self, name: &str) -> Option<&Value> {
        self.stored
            .iter()
            .find(|(kept, _)| kept == name)
            .map(|(_, document)| document)
    }

    /// `board.pipeline.graph {name}` (no name: the active one): `{name, preset, document}`.
    fn graph_document(&self, args: &Value) -> Result<Value, String> {
        if !self.daedalus() {
            return Err(NO_PIPELINES.to_owned());
        }
        let name = args
            .get("name")
            .and_then(Value::as_str)
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
            .or_else(|| self.active_runs.last().map(|run| run.graph.clone()))
            .ok_or("no pipeline is running")?;
        if let Some(document) = self.stored_document(&name) {
            return Ok(json!({ "name": name, "preset": Value::Null, "document": document }));
        }
        if !GRAPHS.contains(&name.as_str()) {
            return Err(format!("no pipeline `{name}` is stored"));
        }
        let document = preset_document(&name);
        if document.is_null() {
            return Err(format!("`{name}`'s document is not simulated"));
        }
        Ok(json!({ "name": name, "preset": name, "document": document }))
    }

    fn activate(&mut self, args: &Value) -> Result<Value, String> {
        if !self.daedalus() {
            return Err(NO_PIPELINES.to_owned());
        }
        let text = |key: &str, default: &str| {
            args.get(key)
                .and_then(Value::as_str)
                .filter(|text| !text.is_empty())
                .unwrap_or(default)
                .to_owned()
        };
        check_settings(args)?;
        self.runs += 1;
        let mut active = Active {
            graph: text("name", "apriltag-live"),
            run_id: self.runs,
            family: "apriltag_36h11".into(),
            tracked: true,
            pyramid_level: 1,
            tag_size_m: 0.1651,
            settings: Settings::default(),
            camera: stream_of(&text("socket", CALIBRATION_STREAM)),
            started_ns: crate::calibration::newest_frame_ns(),
        };
        take_settings(&mut active, args);
        let additive = args
            .get("additive")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if additive {
            self.active_runs.retain(|r| r.graph != active.graph);
        } else {
            self.active_runs.clear();
        }
        let mut answer = active.json();
        answer["ok"] = json!(true);
        self.active_runs.push(active);
        if additive || self.active_runs.len() > 1 {
            answer["active_runs"] = json!(
                self.active_runs
                    .iter()
                    .map(Active::json)
                    .collect::<Vec<_>>()
            );
        }
        Ok(answer)
    }

    /// `pipeline_heatmap`: one row per step of the active pipeline, as Daedalus's `heatmap_row`.
    fn heatmap(&self, args: &Value) -> Value {
        let req_name = args
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let active = req_name
            .and_then(|n| self.active_runs.iter().find(|r| r.graph == n))
            .or_else(|| self.active_runs.last());
        let Some(active) = active else {
            return json!({ "active": false, "heatmap": [], "plan_explain": Value::Null });
        };
        let lower = active.graph.to_ascii_lowercase();
        let ml_steps: &[(&str, f64)] = &[
            ("styx.camera_source", 92.0),
            ("eidos:ml.classify", 9090.0),
            ("eidos:export.detections_2d_json", 6.0),
        ];
        let depth_steps: &[(&str, f64)] = &[
            ("styx.stereo_source", 1240.0),
            ("eidos:depth.stereo_sgbm", 3860.0),
            ("eidos:export.depth_json", 140.0),
        ];
        let steps: &[(&str, f64)] =
            if lower.contains("ml-") || lower.contains("classify") || lower.contains("yolo") {
                ml_steps
            } else if lower.contains("depth") || lower.contains("stereo") {
                depth_steps
            } else {
                &STEPS
            };
        let rows: Vec<Value> = steps
            .iter()
            .enumerate()
            .map(|(step, (node, avg_us))| {
                json!({
                    "node_id": node, "step": step, "nodes": [node], "calls": 300, "timed_runs": 300,
                    "avg_us": avg_us, "p50_us": avg_us * 0.95, "p90_us": avg_us * 1.2,
                    "p99_us": avg_us * 1.4, "max_us": avg_us * 1.6, "pct_of_tick": 0.0, "runs_per_sec": 30.0,
                })
            })
            .collect();
        json!({
            "active": true,
            "graph": active.graph,
            "run_id": active.run_id,
            "family": active.family,
            "heatmap": rows,
            "run": run_report(active, self.stored_document(&active.graph)),
            "telemetry": Value::Null,
        })
    }

    /// `board.pipeline.patch`: the named pipeline's settings (else the newest run's, else the default pipeline's),
    /// as helios-api takes them (`cmd_patch` at d55819d5): the run starts again with them, so its number is new, on
    /// the camera it ran on; one not running starts, beside the others only when more than one runs. A setting its
    /// preset does not use is held and reported all the same. Answers `pipeline_patched`.
    fn patch(&mut self, args: &Value) -> Result<Value, String> {
        if !self.daedalus() {
            return Err(NO_PIPELINES.to_owned());
        }
        let named = args
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let name = named
            .map(str::to_owned)
            .or_else(|| self.active_runs.last().map(|run| run.graph.clone()))
            .unwrap_or_else(|| GRAPHS[0].to_owned());
        check_settings(args)?;
        let several = args
            .get("cameras")
            .and_then(Value::as_array)
            .is_some_and(|c| c.len() > 1);
        if several && name != GRAPHS[0] {
            return Err(format!("pipeline {name} runs on one camera"));
        }
        self.runs += 1;
        let run_id = self.runs;
        let at = self.active_runs.iter().position(|run| run.graph == name);
        let run = if let Some(at) = at {
            &mut self.active_runs[at]
        } else {
            if self.active_runs.len() <= 1 {
                self.active_runs.clear();
            }
            self.active_runs.push(Active {
                graph: name.clone(),
                run_id,
                family: "apriltag_36h11".into(),
                tracked: true,
                pyramid_level: 1,
                tag_size_m: 0.1651,
                settings: Settings::default(),
                camera: CALIBRATION_STREAM.to_owned(),
                started_ns: crate::calibration::newest_frame_ns(),
            });
            self.active_runs.last_mut().expect("just pushed")
        };
        run.run_id = run_id;
        take_settings(run, args);
        let mut answer = run.json();
        answer["ok"] = json!(true);
        if let Some(fields) = answer.as_object_mut() {
            fields.remove("socket");
        }
        Ok(answer)
    }

    /// The mapping run, if one runs: its id and how long it has run at `timestamp_ns`.
    fn mapping_run(&self, timestamp_ns: u64) -> Option<(u64, u64)> {
        self.active_runs
            .iter()
            .find(|run| run.graph.to_ascii_lowercase().contains("mapping"))
            .map(|run| (run.run_id, timestamp_ns.saturating_sub(run.started_ns)))
    }

    /// `pipeline_detections`: the active pipeline's result for the newest camera frame (what the detections topic
    /// carried last, as helios-api answers it).
    fn detections(&self) -> Value {
        self.detections_at(crate::calibration::newest_frame_ns())
    }

    /// The active pipeline's result for the simulated camera frame captured at `timestamp_ns` (with several running,
    /// the newest one's).
    fn detections_at(&self, timestamp_ns: u64) -> Value {
        match self.active_runs.last() {
            Some(active) => self.result_of(active, timestamp_ns),
            None => json!({ "active": false, "detections": [], "poses": [] }),
        }
    }

    /// The tags a run finds in its camera's frame captured at `timestamp_ns`: those [`InView`] puts in that
    /// camera's view, else one moving across the frame (and any more [`Tags`] asks for).
    fn found(&self, active: &Active, timestamp_ns: u64) -> Vec<Found> {
        let (width, height) = crate::calibration::SIZE;
        let (width, height) = (f64::from(width), f64::from(height));
        if let Some(Some(placed)) = self.in_view.cameras.get(&active.camera) {
            let focal = width * 0.9;
            return placed
                .iter()
                .map(|tag| {
                    let [x, y, z] = tag.translation;
                    let z = z.max(0.05);
                    Found {
                        id: tag.id,
                        at: (width / 2.0 + focal * x / z, height / 2.0 + focal * y / z),
                        side: focal * active.tag_size_m / z,
                        translation: tag.translation,
                        quat: tag.quat,
                    }
                })
                .collect();
        }
        let period = crate::styx::frame_period_ns(crate::styx::CAM0_FPS_MILLI);
        let rate_hz = f64::from(crate::styx::CAM0_FPS_MILLI) / 1000.0;
        let phase = (timestamp_ns % 6_000_000_000) as f64 / 6e9 * std::f64::consts::TAU;
        // The first tag moves across the middle; any more stand in a row above and below it, each a little further.
        (0..self.tags.count_at(timestamp_ns / period, rate_hz))
            .map(|k| {
                let k = u64::from(k);
                let slot = k as f64;
                let (at, across) = if k == 0 {
                    let at = (width * (0.5 + 0.25 * phase.sin()), height * 0.5);
                    (at, 0.25 * phase.sin())
                } else {
                    let x = width * (0.12 + 0.11 * ((slot - 1.0) % 8.0));
                    let y = if k % 2 == 0 {
                        height * 0.8
                    } else {
                        height * 0.2
                    };
                    ((x, y), -0.6 + 0.15 * slot)
                };
                Found {
                    id: self.in_view.tag_at.0 + k,
                    at,
                    side: 20.0,
                    translation: [across, -0.05, self.in_view.tag_at.1 + 0.2 * slot],
                    // The tag faces the camera head-on; without a rotation Atlas cannot place the robot on the field.
                    quat: [1.0, 0.0, 0.0, 0.0],
                }
            })
            .collect()
    }

    /// One run's result for its camera's frame captured at `timestamp_ns`, stamped with that frame's capture time and
    /// sequence so a viewer draws it on that very preview frame.
    fn result_of(&self, active: &Active, timestamp_ns: u64) -> Value {
        let period = crate::styx::frame_period_ns(crate::styx::CAM0_FPS_MILLI);
        let rate_hz = f64::from(crate::styx::CAM0_FPS_MILLI) / 1000.0;
        let (width, height) = crate::calibration::SIZE;
        let r = |v: f64| (v * 100.0).round() / 100.0;
        let sequence = timestamp_ns / period;
        let found = self.found(active, timestamp_ns);
        let detections: Vec<Value> = found
            .iter()
            .map(|tag| {
                let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(dx, dy)| {
                    json!([
                        r(tag.at.0 + dx * tag.side / 2.0),
                        r(tag.at.1 + dy * tag.side / 2.0)
                    ])
                });
                json!({ "id": tag.id, "family": active.family, "hamming": 0, "decision_margin": 61.5, "corners": corners })
            })
            .collect();
        // The camera-to-tag pose as Eidos's AprilTag export writes it: translation and `quat` [w, x, y, z] in the
        // tag's own axes (+x right, +y down, +z into the tag).
        let poses: Vec<Value> = found
            .iter()
            .map(|tag| {
                let pose = json!({ "translation": tag.translation.map(r), "quat": tag.quat });
                json!({ "id": tag.id, "pose": pose })
            })
            .collect();
        let mut out = json!({
            "active": true,
            "graph": active.graph,
            "run_id": active.run_id,
            "camera": active.camera,
            "apriltag_camera": active.camera,
            "family": active.family,
            "tracked": active.tracked,
            "sequence": sequence,
            "timestamp_ns": timestamp_ns,
            "frame_width": width,
            "frame_height": height,
            "rate_hz": rate_hz,
            "at_ms": wall_ms(),
            "detections": detections,
            "poses": poses,
        });
        if let Some(pose) = &self.in_view.robot_pose {
            out["robot_pose"] = refuse_ambiguous(pose.clone());
        }
        // HeliOS always says every run; the sim says them with more than one run, or a fault to carry.
        if self.active_runs.len() > 1 || !self.in_view.run_faults.is_empty() {
            let runs: Vec<Value> = self
                .active_runs
                .iter()
                .map(|run| {
                    json!({
                        "graph": run.graph,
                        "run_id": run.run_id,
                        "camera": run.camera,
                        "rate_hz": rate_hz,
                        "fault": self.in_view.run_faults.get(&run.graph).cloned().unwrap_or(Value::Null),
                    })
                })
                .collect();
            out["runs"] = json!(runs);
        }
        let has_ml = self.active_runs.iter().any(|run| {
            let g = run.graph.to_ascii_lowercase();
            g.contains("ml-") || g.contains("yolo") || g.contains("classify")
        });
        if has_ml {
            out["ml"] = json!({
                "camera": CALIBRATION_STREAM,
                "accelerator": "neon",
                "fps": 104.0,
                "width": width,
                "height": height,
                "timing_us": { "prep": 92, "h2d": 70, "infer": 9090, "d2h": 1, "post": 6 },
                "classes": [
                    { "class_id": 0, "label": "fuel", "confidence": 0.91 },
                    { "class_id": 1, "label": "robot", "confidence": 0.07 }
                ]
            });
        }
        let depth_run = self.active_runs.iter().find(|run| {
            let g = run.graph.to_ascii_lowercase();
            g.contains("depth") || g.contains("mapping")
        });
        if let Some(depth_run) = depth_run {
            // HeliOS `depth.source`, from the graph (2026-12-11): stereo graphs are stereo; mono depth is the
            // mapper's, or an AI model's when the test says so, and then relative.
            let stereo = depth_run.graph.to_ascii_lowercase().contains("stereo");
            let relative = !stereo && self.in_view.ml_depth;
            let source = if stereo {
                "stereo"
            } else if relative {
                "ml"
            } else {
                "mapping"
            };
            // Eidos's depth grid (f9fc85d6): at most 144 a side, the frame's aspect, each cell u16 little-endian
            // millimetres and 0 for none (the border here). A bowl, 0.8 m in the middle to 9 m at the edges.
            let gw = 144usize;
            let gh =
                ((gw * height as usize + width as usize / 2) / width.max(1) as usize).clamp(2, 108);
            let mut grid = Vec::with_capacity(gw * gh * 2);
            for y in 0..gh {
                for x in 0..gw {
                    let edge = x == 0 || y == 0 || x == gw - 1 || y == gh - 1;
                    let dx = (x as f32 - gw as f32 * 0.5) / (gw as f32 * 0.5);
                    let dy = (y as f32 - gh as f32 * 0.5) / (gh as f32 * 0.5);
                    let r = (dx * dx + dy * dy).sqrt().min(1.0);
                    let depth_m = 0.8 + r * 8.2;
                    // Relative: Eidos's `relative_inverse` cell, 1 + 65534 * r / r_max of the inverse depth (r_max at
                    // the nearest, 0.8 m), so it grows toward the camera and carries no metres.
                    let cell: u16 = if edge {
                        0
                    } else if relative {
                        (1.0 + 65534.0 * (0.8 / depth_m)).round() as u16
                    } else {
                        (depth_m * 1000.0) as u16
                    };
                    grid.extend_from_slice(&cell.to_le_bytes());
                }
            }
            // Minimal base64 encoder (avoids adding a crate dependency to sim-node)
            const B64: &[u8; 64] =
                b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
            let mut b64 = String::with_capacity(grid.len().div_ceil(3) * 4);
            for chunk in grid.chunks(3) {
                let b0 = chunk[0];
                let b1 = chunk.get(1).copied().unwrap_or(0);
                let b2 = chunk.get(2).copied().unwrap_or(0);
                let n = (u32::from(b0) << 16) | (u32::from(b1) << 8) | u32::from(b2);
                b64.push(B64[((n >> 18) & 63) as usize] as char);
                b64.push(B64[((n >> 12) & 63) as usize] as char);
                b64.push(if chunk.len() > 1 {
                    B64[((n >> 6) & 63) as usize] as char
                } else {
                    '='
                });
                b64.push(if chunk.len() > 2 {
                    B64[(n & 63) as usize] as char
                } else {
                    '='
                });
            }
            // A saved calibration's lens numbers, else the uncalibrated nominal lens (HeliOS 32724b82: `intrinsics`
            // says which).
            let saved = self.calibration.saved_at((width, height));
            let lens =
                |key: &str, nominal: f64| saved.and_then(|c| c[key].as_f64()).unwrap_or(nominal);
            out["depth"] = json!({
                "kind": if relative { "relative_inverse" } else { "metric" },
                "scale": 1.0,
                "shift": 0.0,
                "source": source,
                "run_id": depth_run.run_id,
                "camera": CALIBRATION_STREAM,
                "intrinsics": if saved.is_some() { "calibration" } else { "default" },
                "min_m": 0.5,
                "max_m": 10.0,
                "grid_w": gw,
                "grid_h": gh,
                "grid_b64": b64,
                // The camera's pinhole over the full frame (the grid is a scaled copy): a view unprojects the grid
                // into a cloud and a surface mesh with these.
                "width": width,
                "height": height,
                "fx": lens("fx", f64::from(width) * 0.9),
                "fy": lens("fy", f64::from(width) * 0.9),
                "cx": lens("cx", f64::from(width) * 0.5),
                "cy": lens("cy", f64::from(height) * 0.5),
                // Relative depth has no metres to unproject: no points (Eidos).
                "points": if relative { json!([]) } else { json!([[0.0, 0.0, 1.4], [-0.3, 0.1, 1.8], [0.35, -0.1, 2.2]]) },
            });
        }
        if let Some((run_id, elapsed_ns)) = self.mapping_run(timestamp_ns) {
            out["map"] =
                crate::map::map_json(CALIBRATION_STREAM, elapsed_ns, period, width, height);
            if let Some(mesh) = crate::map::mesh_json(elapsed_ns, run_id) {
                out["mesh"] = mesh;
            }
        }
        out
    }

    /// One page of the catalog after node `after` (empty: from the first), as helios-api gives it: the whole
    /// catalog's recorded page, or a page of a shorter one.
    fn catalog_page(&self, args: &Value) -> Value {
        if self.catalog.is_empty() {
            return json!({
                "available": false,
                "reason": NO_PIPELINES,
                "count": 0,
                "nodes": [],
                "next": Value::Null,
            });
        }
        let after = args.get("after").and_then(Value::as_str).unwrap_or("");
        if self.catalog.len() == fixture_nodes().count() {
            let pages = fixture()["catalog_pages"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            let at = if after.is_empty() {
                Some(0)
            } else {
                pages
                    .iter()
                    .position(|page| page["next"] == after)
                    .map(|at| at + 1)
            };
            return at.and_then(|at| pages.get(at).cloned()).unwrap_or_else(
                || json!({ "available": true, "count": 0, "nodes": [], "next": Value::Null }),
            );
        }
        let start = if after.is_empty() {
            0
        } else {
            self.catalog
                .iter()
                .position(|node| node["id"] == after)
                .map_or(self.catalog.len(), |at| at + 1)
        };
        let page: Vec<Value> = self
            .catalog
            .iter()
            .skip(start)
            .take(CATALOG_PER_PAGE)
            .cloned()
            .collect();
        let more = start + page.len() < self.catalog.len();
        let next = page
            .last()
            .filter(|_| more)
            .map_or(Value::Null, |node| node["id"].clone());
        json!({ "available": true, "count": page.len(), "nodes": page, "next": next })
    }

    /// Adds the lines that came since the last look.
    fn tick(&mut self) {
        let due = self.started.elapsed().as_millis() / LINE_EVERY.as_millis();
        while u128::from(self.ticks) < due {
            self.ticks += 1;
            self.lines.push(Line {
                ts_ms: wall_ms(),
                unit: "helios-api.service",
                level: "info",
                text: format!("helios-api: heartbeat {}", self.ticks),
            });
        }
    }

    /// A line's cursor: its place, as one printable word.
    fn cursor(index: usize) -> String {
        format!("s=sim;i={index:x}")
    }

    fn after(cursor: &str) -> Option<usize> {
        let hex = cursor.strip_prefix("s=sim;i=")?;
        usize::from_str_radix(hex, 16).ok()
    }

    /// `board.journal`, checked as helios-api checks it.
    fn read(&self, args: &Value) -> Result<Value, String> {
        let text = |key: &str| {
            args.get(key)
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
        };
        let unit = text("unit");
        if let Some(unit) = unit
            && !unit
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"@._-:\\".contains(&b))
        {
            return Err(format!("`{unit}` is not a unit name"));
        }
        let cursor = |key: &str| match text(key) {
            Some(cursor) => Self::after(cursor)
                .map(Some)
                .ok_or_else(|| "the cursor is not one the journal gave".to_owned()),
            None => Ok(None),
        };
        let (after, before) = (cursor("after")?, cursor("before")?);
        if after.is_some() && before.is_some() {
            return Err("ask for the lines `after` a cursor or `before` one, not both".into());
        }
        let lines = args
            .get("lines")
            .and_then(Value::as_u64)
            .unwrap_or(300)
            .clamp(1, MAX_LINES);
        let lines = usize::try_from(lines).unwrap_or(usize::MAX);
        let picked: Vec<(usize, &Line)> = self
            .lines
            .iter()
            .enumerate()
            .filter(|(_, line)| unit.is_none_or(|unit| line.unit == unit))
            .collect();
        let window: Vec<&(usize, &Line)> = picked
            .iter()
            .filter(|(index, _)| {
                after.is_none_or(|after| *index > after)
                    && before.is_none_or(|before| *index < before)
            })
            .collect();
        let newest = if after.is_some() {
            &window[..lines.min(window.len())]
        } else {
            &window[window.len().saturating_sub(lines)..]
        };
        let cursor = newest
            .last()
            .map(|(index, _)| Self::cursor(*index))
            .or_else(|| text("after").map(str::to_owned));
        let older = newest.first().and_then(|(first, _)| {
            picked
                .iter()
                .any(|(index, _)| index < first)
                .then(|| Self::cursor(*first))
        });
        let entries: Vec<Value> = newest
            .iter()
            .map(|(_, line)| {
                json!({
                    "source": "journal",
                    "ts_ms": line.ts_ms,
                    "unit": line.unit,
                    "ident": Value::Null,
                    "level": line.level,
                    "text": line.text,
                })
            })
            .collect();
        Ok(json!({
            "entries": entries,
            "cursor": cursor,
            "older": older,
            "next": cursor,
            "truncated": false,
        }))
    }

    fn units(&self) -> Value {
        let mut units: Vec<&str> = self.lines.iter().map(|line| line.unit).collect();
        units.sort_unstable();
        units.dedup();
        json!({ "units": units })
    }

    fn hostname_json(&self) -> Value {
        json!({
            "supported": true,
            "hostname": self.hostname.as_deref().unwrap_or(IMAGE_HOSTNAME),
            "default_hostname": IMAGE_HOSTNAME,
            "said": "",
        })
    }

    fn answer(&mut self, name: &str, args: &[u8]) -> Result<Value, String> {
        let args: Value = if args.is_empty() {
            json!({})
        } else {
            serde_json::from_slice(args).map_err(|e| format!("the arguments are not JSON: {e}"))?
        };
        self.tick();
        match name {
            "board.ring.set" => self.leds.call(name, &args, false),
            _ if name.starts_with("led.") => {
                self.leds.call(name, &args, !self.active_runs.is_empty())
            }
            "board.journal" => self.read(&args),
            "board.clock.peers" => Ok(json!(self.in_view.clock_peers)),
            "board.journal.units" => Ok(self.units()),
            "board.software.restart" => {
                self.lines.push(Line {
                    ts_ms: wall_ms(),
                    unit: "helios-api.service",
                    level: "info",
                    text: "helios-api: restart asked; the board's applications restart".to_owned(),
                });
                Ok(Value::Null)
            }
            "board.nt4.get" => Ok(self.link.json()),
            "board.nt4.set" => {
                self.link.set(&args)?;
                Ok(self.link.json())
            }
            "board.nt4.reset" => {
                self.link = Link::default();
                Ok(self.link.json())
            }
            "board.hostname.get" => Ok(self.hostname_json()),
            "board.hostname.set" => {
                self.hostname = hostname_request(&args)?;
                Ok(self.hostname_json())
            }
            // A board with a catalog runs daedalusd: its stored pipelines and the running one.
            "board.pipeline.list" if self.daedalus() => {
                // `nodes`: the node count of the document the board keeps for a graph of the user's own (host
                // bridge included); null for a preset, whose document the board makes when it runs (HeliOS
                // 2026-12-11).
                let running = |name: &str| self.active_runs.iter().any(|run| run.graph == name);
                let presets = GRAPHS.iter().map(|graph| {
                    json!({ "name": graph, "preset": graph, "running": running(graph), "nodes": Value::Null })
                });
                let own = self.stored.iter().map(|(name, document)| {
                    let nodes = document["graph"]["nodes"].as_array().map_or(0, Vec::len);
                    json!({ "name": name, "preset": Value::Null, "running": running(name), "nodes": nodes })
                });
                let pipelines: Vec<Value> = presets
                    .chain(own)
                    .enumerate()
                    .map(|(at, mut entry)| {
                        entry["id"] = json!(at + 1);
                        entry
                    })
                    .collect();
                let mut graphs: Vec<&str> = pipelines
                    .iter()
                    .filter_map(|p| p["name"].as_str())
                    .collect();
                graphs.sort_unstable();
                let mut out = json!({
                    "available": true,
                    "camera_socket": Value::Null,
                    "graphs": graphs,
                    "pipelines": pipelines,
                    "runs": self.active_runs.iter().map(Active::json).collect::<Vec<_>>(),
                    "active": self.active_runs.last().map(Active::json),
                });
                if self.active_runs.len() > 1 {
                    out["active_runs"] = out["runs"].clone();
                }
                Ok(out)
            }
            "board.pipeline.list" => Ok(json!({
                "available": false,
                "reason": NO_PIPELINES,
                "pipelines": [],
                "active": Value::Null,
            })),
            "board.pipeline.catalog" => Ok(self.catalog_page(&args)),
            "board.pipeline.activate" => self.activate(&args),
            "board.pipeline.deploy" => self.deploy(&args),
            "board.pipeline.graph" => self.graph_document(&args),
            "board.pipeline.tag_map" => Ok(self.tag_map_rpc(&args)),
            "board.pipeline.trigger" => {
                let topic = args
                    .get("topic")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| "board.pipeline.trigger requires `topic`".to_owned())?;
                let value = args.get("value").cloned().unwrap_or(json!(true));
                Ok(json!({ "ok": true, "topic": topic, "value": value, "triggered": true }))
            }
            "board.pipeline.heatmap" => Ok(self.heatmap(&args)),
            "board.pipeline.patch" => self.patch(&args),
            "board.pipeline.detections" => Ok(self.detections()),
            "board.pipeline.mesh" => Ok(crate::map::mesh_page(
                self.mapping_run(crate::calibration::newest_frame_ns()),
                &args,
            )),
            "board.pipeline.stop" => {
                let target_name = args
                    .get("name")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty());
                let stopped = if let Some(name) = target_name {
                    if let Some(pos) = self.active_runs.iter().position(|r| r.graph == name) {
                        Some(self.active_runs.remove(pos))
                    } else {
                        None
                    }
                } else {
                    let last = self.active_runs.last().cloned();
                    self.active_runs.clear();
                    last
                };
                let mut out = json!({
                    "ok": true,
                    "stopped": stopped.as_ref().map(|active| active.graph.clone()),
                    "run_id": stopped.map(|active| active.run_id),
                });
                if target_name.is_some() || !self.active_runs.is_empty() {
                    out["active_runs"] = json!(
                        self.active_runs
                            .iter()
                            .map(Active::json)
                            .collect::<Vec<_>>()
                    );
                }
                Ok(out)
            }
            imu if imu.starts_with("imu.") => self
                .imu
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .answer(imu, &args)
                .unwrap_or_else(|| Err(format!("no call named `{imu}`"))),
            calibration
                if calibration.starts_with("calibration.")
                    || calibration.starts_with("camera.mount.") =>
            {
                self.calibrate(calibration, &args)
            }
            other => Err(format!("no call named `{other}`")),
        }
    }
}

/// A running simulated helios-api. Dropping it stops it; its actions go with its session.
#[derive(Debug)]
pub struct SimHelios {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    /// Whether the simulated camera sees a calibration target.
    target: Arc<AtomicBool>,
    /// The simulated IMU, shared with the serving thread.
    imu: Arc<Mutex<crate::imu_cal::ImuCal>>,
    /// How many tags a result carries ([`Tags`], encoded), shared with the serving thread.
    tags: Arc<std::sync::atomic::AtomicU32>,
    /// What the cameras see, shared with the serving thread.
    in_view: Arc<Mutex<InView>>,
    /// How a pipeline start or stop is taken ([`PipelineFault`], encoded), shared with the serving thread.
    pipeline_fault: Arc<std::sync::atomic::AtomicU8>,
    /// What to do with the add-ons, taken by the serving thread.
    addon_orders: Arc<Mutex<Vec<AddonOrder>>>,
    /// What the diagnostics capture is made to do ([`crate::diagnostics::Faults`]).
    diagnostics: Arc<crate::diagnostics::Faults>,
}

/// Something the simulated board's add-ons are made to do.
#[derive(Debug)]
enum AddonOrder {
    /// This one fails by itself.
    Fail(String),
    /// The showcase's take the place of the test ones.
    Showcase,
    /// Packages made for this board family, signed with one of these keys, are taken.
    Accept {
        family: Option<String>,
        keys: String,
    },
}

impl SimHelios {
    /// Connects to the comm core at `socket` as the board `board_id` and serves until dropped.
    ///
    /// # Errors
    ///
    /// If it cannot connect, register its actions or write its record.
    pub fn start(socket: &std::path::Path, board_id: &str) -> Result<Self, String> {
        Self::start_with_catalog(socket, board_id, 0, crate::styx::Claims::default())
    }

    /// As [`SimHelios::start`], with a pipeline catalog of `nodes` nodes (the first of the real board's entries, [`catalog_nodes`]), paged
    /// [`CATALOG_PER_PAGE`] at a time. The cameras its add-ons hold are claimed in `claims`.
    ///
    /// # Errors
    ///
    /// If it cannot connect, register its actions or write its record.
    pub fn start_with_catalog(
        socket: &std::path::Path,
        board_id: &str,
        nodes: usize,
        claims: crate::styx::Claims,
    ) -> Result<Self, String> {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        let target = Arc::new(AtomicBool::new(false));
        let target_in_view = Arc::clone(&target);
        let tags = Arc::new(std::sync::atomic::AtomicU32::new(Tags::Fixed(1).encode()));
        let served_tags = Arc::clone(&tags);
        let in_view = Arc::new(Mutex::new(InView::default()));
        let served_in_view = Arc::clone(&in_view);
        let pipeline_fault = Arc::new(std::sync::atomic::AtomicU8::new(
            PipelineFault::None.encode(),
        ));
        let served_fault = Arc::clone(&pipeline_fault);
        let addon_orders: Arc<Mutex<Vec<AddonOrder>>> = Arc::default();
        let served_orders = Arc::clone(&addon_orders);
        let diagnostics: Arc<crate::diagnostics::Faults> = Arc::default();
        let served_diagnostics = Arc::clone(&diagnostics);
        let board = board_id.to_owned();
        let imu: Arc<Mutex<crate::imu_cal::ImuCal>> = Arc::default();
        let served_imu = Arc::clone(&imu);
        let socket = socket.to_path_buf();
        let resource = resource_name(board_id);
        let (ready_tx, ready_rx) = std::sync::mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("sim-helios".into())
            .spawn(move || {
                match Served::open(
                    &socket,
                    &resource,
                    &board,
                    nodes,
                    served_imu,
                    served_diagnostics,
                    claims,
                ) {
                    Ok(mut served) => {
                        let _ = ready_tx.send(Ok(()));
                        served.run(
                            &flag,
                            &target_in_view,
                            &served_tags,
                            &served_in_view,
                            &served_fault,
                            &served_orders,
                        );
                    }
                    Err(error) => {
                        let _ = ready_tx.send(Err(error));
                    }
                }
            })
            .map_err(|error| error.to_string())?;
        ready_rx
            .recv_timeout(crate::DEADLINE)
            .map_err(|_| "the simulated helios-api did not start".to_owned())??;
        Ok(Self {
            stop,
            thread: Some(thread),
            target,
            imu,
            tags,
            in_view,
            pipeline_fault,
            addon_orders,
            diagnostics,
        })
    }

    /// What the board's diagnostics capture is made to do: each fault given is set, the others are kept.
    pub fn set_diagnostics(
        &self,
        security_on: Option<bool>,
        styx_silent: Option<bool>,
        corrupt: Option<bool>,
        caller: Option<String>,
    ) {
        if let Some(caller) = caller {
            *self
                .diagnostics
                .caller
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) =
                (!caller.is_empty()).then_some(caller);
        }
        for (flag, on) in [
            (&self.diagnostics.security_on, security_on),
            (&self.diagnostics.styx_silent, styx_silent),
            (&self.diagnostics.corrupt, corrupt),
        ] {
            if let Some(on) = on {
                flag.store(on, Ordering::SeqCst);
            }
        }
    }

    /// Makes add-on `name` fail by itself on the board (see [`crate::addons::SimAddons::fail`]).
    pub fn fail_addon(&self, name: &str) {
        self.order(AddonOrder::Fail(name.to_owned()));
    }

    /// Puts the showcase's add-ons in place of the test ones (see [`crate::addons::SimAddons::showcase`]).
    pub fn showcase_addons(&self) {
        self.order(AddonOrder::Showcase);
    }

    /// Makes the board take real packages (see [`crate::addons::SimAddons::accept`]).
    pub fn accept_addons(&self, family: Option<String>, keys: String) {
        self.order(AddonOrder::Accept { family, keys });
    }

    fn order(&self, order: AddonOrder) {
        self.addon_orders
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(order);
    }

    /// Sets how a pipeline start or stop is taken (see [`PipelineFault`]).
    pub fn set_pipeline_fault(&self, fault: PipelineFault) {
        self.pipeline_fault.store(fault.encode(), Ordering::SeqCst);
    }

    /// Sets how many tags each result carries (see [`Tags`]).
    pub fn set_tags(&self, tags: Tags) {
        self.tags.store(tags.encode(), Ordering::SeqCst);
    }

    /// Sets which tag the simulated camera finds first and how far ahead of it that tag is, in metres.
    pub fn set_tag_at(&self, id: u64, ahead_m: f64) {
        self.in_view
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .tag_at = (id, ahead_m);
    }

    /// Sets what the camera `name` (any of its names) sees: these tags, each where it is from the camera; or with
    /// `None`, that it gives no results at all, as a camera that died.
    pub fn set_camera_tags(&self, name: &str, tags: Option<Vec<PlacedTag>>) {
        let stream = crate::calibration::stream_for(name).to_owned();
        self.in_view
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .cameras
            .insert(stream, tags);
    }

    /// Sets the robot pose the tag pipeline gives (`None`: none), as the tag graph solves it; HeliOS's ambiguity floor
    /// applies to it on the way out.
    pub fn set_robot_pose(&self, pose: Option<Value>) {
        self.in_view
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .robot_pose = pose;
    }

    /// Sets `board.clock.peers`' answer: each peer as helios-api gives it (`clock_peer`).
    pub fn set_clock_peers(&self, peers: Vec<Value>) {
        self.in_view
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clock_peers = peers;
    }

    /// Makes mono depth an AI depth model's (relative, source `ml`), or the mapper's again.
    pub fn set_ml_depth(&self, on: bool) {
        self.in_view
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .ml_depth = on;
    }

    /// Gives the run of `graph` its latest daedalusd fault (`{node, reason, consecutive}`), or clears it (`None`).
    pub fn set_run_fault(&self, graph: &str, fault: Option<Value>) {
        let mut in_view = self
            .in_view
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        match fault {
            Some(fault) => in_view.run_faults.insert(graph.to_owned(), fault),
            None => in_view.run_faults.remove(graph),
        };
    }

    /// Puts a calibration target in view of the simulated camera, or takes it away.
    pub fn set_calibration_target(&self, on: bool) {
        self.target.store(on, Ordering::SeqCst);
    }

    /// Sets what the simulated board is doing for its IMU, and whether it has a magnetometer.
    pub fn set_imu(&self, motion: Option<crate::imu_cal::Motion>, has_mag: Option<bool>) {
        let mut imu = self
            .imu
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(motion) = motion {
            imu.set_motion(motion);
        }
        if let Some(has_mag) = has_mag {
            imu.has_mag = has_mag;
        }
    }
}

impl Drop for SimHelios {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct Served {
    _orion: Orion,
    requests: Registration,
    journal: Journal,
    /// The `detections` and `calibration` topics, in [`TOPICS`]' order.
    topics: Vec<Publisher>,
    /// The capture time of the last camera frame whose updates went out.
    last_frame: u64,
    /// The add-on manager and the running add-ons' own sessions.
    addons: crate::addons::SimAddons,
    /// The add-on list last published on `addons`, and when the list was last read.
    addons_said: Value,
    addons_looked: Instant,
    /// The cameras the add-ons hold, as the simulated Styx gives them.
    claims: crate::styx::Claims,
    /// The diagnostics capture, HeliOS's own code on the simulated board's folders.
    diagnostics: crate::diagnostics::SimDiagnostics,
}

impl Served {
    fn open(
        socket: &std::path::Path,
        name: &str,
        board: &str,
        nodes: usize,
        imu: Arc<Mutex<crate::imu_cal::ImuCal>>,
        diagnostics: Arc<crate::diagnostics::Faults>,
        claims: crate::styx::Claims,
    ) -> Result<Self, String> {
        let orion = Orion::connect(&Address::Local(socket.to_path_buf()), PROGRAM)
            .map_err(|e| e.to_string())?;
        let resource: ResourceName = name
            .parse()
            .map_err(|e| format!("{name:?} is not a resource name: {e}"))?;
        let mut requests = None;
        for call in CALLS {
            requests = Some(
                orion
                    .register_action(
                        &ActionDecl {
                            name: call,
                            target: Target::Resource(resource.clone()),
                            description: "simulated helios-api",
                        },
                        crate::bridge::policy(),
                    )
                    .map_err(|e| e.to_string())?,
            );
        }
        let mut topics = Vec::with_capacity(TOPICS.len());
        for (topic, max_payload, history) in TOPICS {
            let full = format!("{name}.{topic}");
            topics.push(
                orion
                    .declare(&TopicDecl {
                        name: &full,
                        fields: &FIELDS,
                        history,
                        expiry_ms: 0,
                        max_payload,
                        on_subscribe: OnSubscribe::Latest,
                    })
                    .map_err(|e| format!("declare {full}: {e}"))?,
            );
        }
        write_record(&orion, &resource)?;
        // The board's add-ons live beside its comm core's socket, fresh at every start.
        let mut addons = crate::addons::SimAddons::start(
            socket,
            &socket
                .parent()
                .unwrap_or_else(|| std::path::Path::new("."))
                .join("helios-addons"),
        )?;
        addons.follow();
        let diagnostics = crate::diagnostics::SimDiagnostics::start(
            &crate::diagnostics::root_beside(socket),
            board,
            diagnostics,
        )?;
        Ok(Self {
            diagnostics,
            _orion: orion,
            topics,
            last_frame: 0,
            addons,
            addons_said: Value::Null,
            addons_looked: Instant::now(),
            claims,
            requests: requests.expect("CALLS is not empty"),
            journal: Journal {
                catalog: catalog_nodes(nodes),
                imu,
                ..Journal::new()
            },
        })
    }

    fn run(
        &mut self,
        stop: &AtomicBool,
        target: &AtomicBool,
        tags: &std::sync::atomic::AtomicU32,
        in_view: &Mutex<InView>,
        pipeline_fault: &std::sync::atomic::AtomicU8,
        addon_orders: &Mutex<Vec<AddonOrder>>,
    ) {
        self.say_addons();
        while !stop.load(Ordering::SeqCst) {
            let orders = std::mem::take(
                &mut *addon_orders
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner),
            );
            for order in &orders {
                match order {
                    AddonOrder::Fail(name) => self.addons.fail(name),
                    AddonOrder::Accept { family, keys } => {
                        self.addons.accept(family.as_deref(), keys);
                    }
                    AddonOrder::Showcase => {
                        if let Err(error) = self.addons.showcase() {
                            eprintln!("sim add-ons: {error}");
                        }
                        self.addons.follow();
                    }
                }
            }
            self.journal.tags = Tags::decode(tags.load(Ordering::SeqCst));
            self.journal.in_view.clone_from(
                &in_view
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner),
            );
            self.journal
                .calibration
                .set_target(target.load(Ordering::SeqCst));
            match self.requests.wait(TICK) {
                Ok(Some(Request::Run {
                    call,
                    name,
                    args,
                    caller,
                    ..
                })) => {
                    let changes_a_pipeline = name == "board.pipeline.activate"
                        || name == "board.pipeline.stop"
                        || name == "board.pipeline.deploy";
                    let fault = PipelineFault::decode(pipeline_fault.load(Ordering::SeqCst));
                    // Never answered: the caller's own wait runs out (the board took it and went quiet).
                    if changes_a_pipeline && fault == PipelineFault::Silent {
                        continue;
                    }
                    // A capture runs on its own thread, as helios-api runs it; its answer is given when it ends.
                    if name.starts_with("board.diagnostics.") {
                        let args: Value =
                            serde_json::from_slice(&args).unwrap_or_else(|_| json!({}));
                        if let Some(answered) = self.diagnostics.call(call, &name, &args, &caller)
                            && self.finish(call, answered).is_err()
                        {
                            return;
                        }
                        continue;
                    }
                    let answered = if changes_a_pipeline && fault == PipelineFault::Refuse {
                        Err(PIPELINE_REFUSAL.to_owned())
                    } else if name.starts_with("addon.") {
                        let args: Value = if args.is_empty() {
                            json!({})
                        } else {
                            serde_json::from_slice(&args).unwrap_or(Value::Null)
                        };
                        let answered = self.addons.call(&name, &args);
                        // A package comes in 40 kB pieces, none of which changes the list.
                        if name != "addon.upload" {
                            self.say_addons();
                        }
                        answered
                    } else {
                        self.journal.answer(&name, &args)
                    };
                    // A solve's result goes out on the calibration topic as it is made.
                    if name == "calibration.solve"
                        && answered.is_ok()
                        && let Some(update) = self.journal.calibration.result_update()
                    {
                        self.give(1, &update);
                    }
                    if self.finish(call, answered).is_err() {
                        return;
                    }
                }
                Ok(_) => {}
                Err(_) => return,
            }
            for (call, answered) in self.diagnostics.done() {
                if self.finish(call, answered).is_err() {
                    return;
                }
            }
            self.addons.serve();
            if !orders.is_empty() || self.addons_looked.elapsed() >= ADDONS_WATCH {
                self.say_addons();
            }
            self.each_frame();
            let batches = self
                .journal
                .imu
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .batches(Instant::now());
            for batch in batches {
                self.give(2, &batch);
            }
        }
    }

    /// Ends run `call` with its answer.
    fn finish(&mut self, call: u64, answered: Result<Value, String>) -> Result<(), ()> {
        let (outcome, output, detail) = match answered {
            Ok(value) => (Outcome::Succeeded, value.to_string(), String::new()),
            Err(detail) => (Outcome::Failed, String::new(), detail),
        };
        self.requests
            .finish_with_code(call, outcome, 0, output.as_bytes(), &detail)
            .map(|_| ())
            .map_err(|_| ())
    }

    /// Once per simulated camera frame: the running pipeline's tag result and the calibration session's frame
    /// message for it, each on its topic, as helios-api gives them from daedalusd's output watch.
    fn each_frame(&mut self) {
        let at = crate::calibration::newest_frame_ns();
        if at == self.last_frame {
            return;
        }
        self.last_frame = at;
        let results: Vec<Value> = self
            .journal
            .active_runs
            .iter()
            .filter(|run| !matches!(self.journal.in_view.cameras.get(&run.camera), Some(None)))
            .map(|run| self.journal.result_of(run, at))
            .collect();
        for result in &results {
            self.give(0, result);
        }
        if let Some(update) = self.journal.calibration.update_at(at) {
            self.give(1, &update);
        }
    }

    /// Publishes the add-on list on `addons` when it differs from the last one published, as helios-api's watcher.
    fn say_addons(&mut self) {
        self.addons_looked = Instant::now();
        *self
            .claims
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = self.addons.held_cameras();
        let Ok(list) = self.addons.call("addon.list", &json!({})) else {
            return;
        };
        if list != self.addons_said {
            self.give(ADDONS_TOPIC, &list);
            self.addons_said = list;
        }
    }

    /// Publishes `value` on topic `index` of [`TOPICS`], stamped now. A sample that does not go out is left: the
    /// next frame's does.
    fn give(&mut self, index: usize, value: &Value) {
        let _ = self.topics[index].publish(
            FieldId(0),
            SampleTime::from_nanos(crate::styx::monotonic_ns()),
            value.to_string().as_bytes(),
        );
    }
}

/// The resource's record, as helios-api writes it: kind `device`, its actions by full name.
fn write_record(orion: &Orion, resource: &ResourceName) -> Result<(), String> {
    let name = resource.as_str();
    let actions: Vec<String> = CALLS.iter().map(|call| format!("{name}.{call}")).collect();
    let actions: Vec<Offered<'_>> = actions.iter().map(|name| Offered { name }).collect();
    let topics: Vec<String> = TOPICS
        .iter()
        .map(|(topic, ..)| format!("{name}.{topic}"))
        .collect();
    let topics: Vec<Offered<'_>> = topics.iter().map(|name| Offered { name }).collect();
    let description = ResourceDescription {
        topics: List::new(&topics),
        actions: List::new(&actions),
        labels: List::default(),
    };
    let too_long = |_| format!("{name}: too much for a record");
    let mut attributes = vec![0_u8; 4096];
    let len = encode_fields(&description, &mut attributes).map_err(too_long)?;
    let record = ResourceRecord {
        name: resource.clone(),
        kind: "device",
        node: orion.welcomed().node,
        state: ResourceState::Ready,
        attributes: Bytes(&attributes[..len]),
    };
    let mut value = vec![0_u8; len + 512];
    let len = encode_fields(&record, &mut value).map_err(too_long)?;
    orion
        .records()
        .put(&[RecordEntry {
            class: RecordClass::Resource,
            key: name,
            stamp: HlcTimestamp::ZERO,
            deleted: false,
            value: Bytes(&value[..len]),
        }])
        .map_err(|e| format!("record {name}: {e}"))?;
    Ok(())
}

/// The simulated catalog's first `count` nodes ([`FIXTURE`]'s, as helios-api lists them); all with `count` at or
/// above their number.
fn catalog_nodes(count: usize) -> Vec<Value> {
    fixture_nodes().take(count).cloned().collect()
}

/// A run as `board.pipeline.heatmap` reports it in `run` (Daedalus's run report): a preset's as HeliOS recorded it
/// ([`FIXTURE`]), with this run's graph and number; a graph of the user's own planned from its document with nothing
/// inserted; null for neither.
fn run_report(active: &Active, document: Option<&Value>) -> Value {
    let Some(document) = document else {
        let mut run = fixture()["presets"][active.graph.as_str()]["heatmap"]["run"].clone();
        if run.is_object() {
            run["graph"] = json!(active.graph);
            run["run"] = json!(active.run_id);
        }
        return run;
    };
    let plan = plan_of_document(document);
    if plan.is_null() {
        return Value::Null;
    }
    json!({
        "graph": active.graph,
        "run": active.run_id,
        "session": "default",
        "state": "running",
        "auto_step": true,
        "faults": 0,
        "nodes": plan["labels"],
        "ports": plan["ports"],
        "plan_explain": { "nodes": plan["nodes"], "edges": plan["edges"], "added": [] },
    })
}

#[cfg(test)]
mod tests {

    /// A calibration session as Raze #2 runs one with no target in view: started, every frame `not_detected`, a
    /// capture refused in its words, reset, stopped; then no session.
    #[test]
    fn a_calibration_session_with_no_target_in_view() {
        let mut journal = Journal::new();
        let run =
            |journal: &mut Journal, name: &str, args: &str| journal.answer(name, args.as_bytes());
        run(&mut journal, "calibration.frames", "").unwrap_err();
        let started = run(
            &mut journal,
            "calibration.start",
            r#"{"target":{"kind":"chessboard","cols":9,"rows":6,"square_m":0.025},"lens":"auto","capture":"manual"}"#,
        )
        .unwrap();
        assert_eq!(started["session"], "cal-1");
        assert_eq!(
            (started["width"].clone(), started["height"].clone()),
            (json!(160), json!(120))
        );
        let frame = run(&mut journal, "calibration.frames", r#"{"session":"cal-1"}"#).unwrap();
        assert_eq!(frame["frame"]["detected"], false);
        assert_eq!(frame["frame"]["reason"], "not_detected");
        assert!(
            run(
                &mut journal,
                "calibration.capture",
                r#"{"session":"cal-1"}"#
            )
            .unwrap_err()
            .starts_with("no calibration target in view")
        );
        assert_eq!(
            run(&mut journal, "calibration.reset", r#"{"session":"cal-1"}"#).unwrap(),
            Value::Null
        );
        assert_eq!(
            run(&mut journal, "calibration.stop", r#"{"session":"cal-1"}"#).unwrap()["stopped"],
            "cal-1"
        );
        assert_eq!(
            run(&mut journal, "calibration.frames", "").unwrap_err(),
            "no calibration session is running: calibration.start begins one"
        );
        run(&mut journal, "calibration.start", r#"{"target":{}}"#).unwrap_err();
    }

    use super::*;

    /// The API the simulated helios-api stands in for: HeliOS's `api/board.toml` at the pinned `helios` submodule.
    fn board_api() -> toml::Table {
        let file = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../helios/api/board.toml"
        );
        std::fs::read_to_string(file)
            .unwrap_or_else(|error| panic!("{file}: {error}"))
            .parse()
            .expect("board.toml parses")
    }

    /// Every call it offers is a call of the API, and every answer it gives has only the fields of the call's answer
    /// shape, each one that may not be absent there: what Atlas is tested against is what a board answers.
    #[test]
    fn every_answer_fits_the_board_api() {
        let api = board_api();
        let calls = api["call"].as_array().unwrap();
        let shapes = api["shape"].as_table().unwrap();
        let mut journal = Journal::new();
        let mut paged = Journal {
            catalog: catalog_nodes(3),
            ..Journal::new()
        };
        for name in CALLS {
            if matches!(name, "board.pipeline.tag_map" | "board.pipeline.trigger") {
                continue;
            }
            let call = calls
                .iter()
                .find(|call| call["name"].as_str() == Some(name))
                .unwrap_or_else(|| panic!("{name} is not in helios/api/board.toml"));
            let ok = call["ok"].as_str().unwrap();
            let answers: Vec<Value> = [&mut journal, &mut paged]
                .into_iter()
                .filter_map(|state| state.answer(name, b"").ok())
                .collect();
            for answer in answers {
                if let Some(shape) = ok.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
                    // A list: each of it has the shape's fields, and no other.
                    let fields = shapes[shape]["fields"].as_array().unwrap();
                    for item in answer.as_array().unwrap() {
                        let keys: Vec<_> = item.as_object().unwrap().keys().collect();
                        assert_eq!(keys.len(), fields.len(), "{name}: {item}");
                        for field in fields {
                            assert!(
                                !item[field["name"].as_str().unwrap()].is_null(),
                                "{name}: {item}"
                            );
                        }
                    }
                    continue;
                }
                let Some(shape) = shapes.get(ok.trim_start_matches('?')) else {
                    assert!(
                        ok == "null" && answer.is_null(),
                        "{name}: answers {answer}, the API {ok}"
                    );
                    continue;
                };
                let fields = shape["fields"].as_array().unwrap();
                let object = answer
                    .as_object()
                    .unwrap_or_else(|| panic!("{name}: {answer} is not an object"));
                for key in object.keys() {
                    if name == "led.status" && matches!(key.as_str(), "pixels" | "animating") {
                        continue;
                    }
                    assert!(
                        fields
                            .iter()
                            .any(|field| field["name"].as_str() == Some(key)),
                        "{name}: `{key}` is not a field of {ok}"
                    );
                }
                for field in fields {
                    let (field_name, ty) = (
                        field["name"].as_str().unwrap(),
                        field["type"].as_str().unwrap(),
                    );
                    assert!(
                        ty.starts_with('?') || object.contains_key(field_name),
                        "{name}: {ok} field `{field_name}` is left out"
                    );
                }
            }
        }
    }

    /// `value` has only the fields of shape `shape` in board.toml, and each that may not be absent.
    fn assert_fits(api: &toml::Table, shape: &str, value: &Value) {
        let fields = api["shape"][shape]["fields"].as_array().unwrap();
        let object = value
            .as_object()
            .unwrap_or_else(|| panic!("{shape}: {value} is not an object"));
        for key in object.keys() {
            assert!(
                fields.iter().any(|f| f["name"].as_str() == Some(key)),
                "`{key}` is not a field of {shape}"
            );
        }
        for field in fields {
            let (name, ty) = (
                field["name"].as_str().unwrap(),
                field["type"].as_str().unwrap(),
            );
            assert!(
                ty.starts_with('?') || object.contains_key(name),
                "{shape} field `{name}` is left out"
            );
        }
    }

    /// A graph whose setting is outside its kind's declared limits is refused as the call's error, in daedalusd's
    /// words, and nothing is stored (HeliOS aa0ba5c9); every preset's own document is within them.
    #[test]
    fn a_deploy_outside_a_declared_range_is_refused_naming_the_node_port_and_limit() {
        let mut journal = Journal {
            catalog: catalog_nodes(usize::MAX),
            ..Journal::new()
        };
        for preset in GRAPHS {
            let document = preset_document(preset);
            if !document.is_null() {
                assert_eq!(journal.range_refusal(&document), None, "{preset}");
            }
        }
        let mut document = preset_document("stereo-depth-live");
        let index = document["graph"]["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .position(|node| node["id"] == "eidos:depth.stereo")
            .unwrap();
        document["graph"]["nodes"][index]["consts"]["num_disparities"]["value"] = json!(999);
        let args =
            json!({ "name": "too-wide", "graph_json": document.to_string(), "activate": true });
        let refused = journal
            .answer("board.pipeline.deploy", args.to_string().as_bytes())
            .unwrap_err();
        assert_eq!(
            refused,
            format!(
                "graph `too-wide` was not stored: const `eidos:depth.stereo#{index}.num_disparities` was refused: node `eidos:depth.stereo` port `num_disparities`: 999 breaks max 256"
            )
        );
        assert!(journal.stored_document("too-wide").is_none());
    }

    /// A depth sample says where its lens numbers came from (HeliOS 32724b82 `intrinsics`): the nominal lens before a
    /// calibration is saved for the stream's size, the saved calibration's numbers after.
    #[test]
    fn a_depth_sample_names_its_lens_default_until_a_calibration_is_saved() {
        let mut journal = Journal {
            catalog: catalog_nodes(1),
            ..Journal::new()
        };
        journal
            .answer(
                "board.pipeline.activate",
                br#"{"name":"stereo-depth-live"}"#,
            )
            .unwrap();
        let period = crate::styx::frame_period_ns(crate::styx::CAM0_FPS_MILLI);
        let depth = journal.detections_at(40 * period)["depth"].clone();
        assert_eq!(depth["intrinsics"], "default");
        let (width, _) = crate::calibration::SIZE;
        assert_eq!(depth["fx"].as_f64(), Some(f64::from(width) * 0.9));

        journal.calibration.set_target(true);
        journal
            .answer(
                "calibration.start",
                br#"{"target":{"kind":"chessboard","cols":9,"rows":6,"square_m":0.025},"capture":"auto"}"#,
            )
            .unwrap();
        for n in 0..(9_000_000_000 / period) {
            journal.calibration.update_at(n * period).unwrap();
        }
        journal.answer("calibration.solve", b"").unwrap();
        journal.calibration.result_update().unwrap();
        journal
            .answer("calibration.save", br#"{"force":true}"#)
            .unwrap();
        let saved = journal
            .calibration
            .saved_at(crate::calibration::SIZE)
            .unwrap()
            .clone();
        let depth = journal.detections_at(41 * period)["depth"].clone();
        assert_eq!(depth["intrinsics"], "calibration");
        for key in ["fx", "fy", "cx", "cy"] {
            assert_eq!(depth[key], saved[key], "{key}");
        }
    }

    /// `calibration.get` says where the pipeline's calibration uncertainty comes from, by helios-api's rule (HeliOS
    /// 2026-12-11): a saved solve's own (`solved`), the stated default for an import that carries none (`default`),
    /// another an import carries (`given`); the nominal lens, nothing calibrated, `none`.
    #[test]
    fn calibration_get_says_where_its_uncertainty_comes_from() {
        let mut journal = Journal::new();
        // Nothing saved at the nominal lens's own size: the nominal lens.
        let nominal = journal
            .answer(
                "calibration.get",
                br#"{"camera":"cam0","width":1280,"height":800}"#,
            )
            .unwrap();
        assert_eq!(
            (
                nominal["nominal"].clone(),
                nominal["uncertainty_from"].clone()
            ),
            (json!(true), json!("none"))
        );

        let period = crate::styx::frame_period_ns(crate::styx::CAM0_FPS_MILLI);
        journal.calibration.set_target(true);
        journal
            .answer(
                "calibration.start",
                br#"{"target":{"kind":"chessboard","cols":9,"rows":6,"square_m":0.025},"capture":"auto"}"#,
            )
            .unwrap();
        for n in 0..(9_000_000_000 / period) {
            journal.calibration.update_at(n * period).unwrap();
        }
        journal.answer("calibration.solve", b"").unwrap();
        journal
            .answer("calibration.save", br#"{"force":true}"#)
            .unwrap();
        let (width, height) = crate::calibration::SIZE;
        let get = |journal: &mut Journal| {
            journal
                .answer(
                    "calibration.get",
                    json!({"camera": "cam0", "width": width, "height": height})
                        .to_string()
                        .as_bytes(),
                )
                .unwrap()
        };
        let solved = get(&mut journal);
        assert_eq!(solved["uncertainty_from"], "solved", "{solved}");
        assert!(
            solved["calibration"]["uncertainty"]["views"].as_u64() > Some(0),
            "{solved}"
        );

        let put = |journal: &mut Journal, calibration: &Value| {
            journal
                .answer(
                    "calibration.put",
                    json!({"camera": "cam0", "width": width, "height": height, "calibration": calibration})
                        .to_string()
                        .as_bytes(),
                )
                .unwrap();
        };
        let mut bare = solved["calibration"].clone();
        bare.as_object_mut().unwrap().remove("uncertainty");
        put(&mut journal, &bare);
        assert_eq!(get(&mut journal)["uncertainty_from"], "default");
        let mut given = bare.clone();
        given["uncertainty"] = json!({"kind": "stated", "sigma": {"fx": 1.0}});
        put(&mut journal, &given);
        assert_eq!(get(&mut journal)["uncertainty_from"], "given");
    }

    /// The tag count the app's tests set: a fixed number, or 0 to max and again one step a second, every result still
    /// in the board API's shape with its tags in id order and a pose for each.
    #[test]
    fn a_result_carries_as_many_tags_as_set_and_a_cycle_goes_from_none_to_many() {
        assert_eq!(Tags::parse("3"), Some(Tags::Fixed(3)));
        assert_eq!(Tags::parse("cycle:5"), Some(Tags::Cycle(5)));
        assert_eq!(Tags::parse("cycle:x"), None);
        assert_eq!(Tags::parse("99"), None);
        assert_eq!(Tags::decode(Tags::Cycle(5).encode()), Tags::Cycle(5));
        let api = board_api();
        let mut journal = Journal {
            catalog: catalog_nodes(1),
            ..Journal::new()
        };
        journal
            .answer("board.pipeline.activate", br#"{"name":"apriltag-live"}"#)
            .unwrap();
        let period = crate::styx::frame_period_ns(crate::styx::CAM0_FPS_MILLI);
        let ids = |result: &Value| -> Vec<u64> {
            result["detections"]
                .as_array()
                .unwrap()
                .iter()
                .map(|d| d["id"].as_u64().unwrap())
                .collect()
        };
        journal.tags = Tags::Fixed(3);
        let result = journal.detections_at(40 * period);
        assert_fits(&api, "pipeline_detections", &result);
        assert_eq!(ids(&result), vec![TAG_ID, TAG_ID + 1, TAG_ID + 2]);
        assert_eq!(result["poses"].as_array().unwrap().len(), 3);
        journal.tags = Tags::Cycle(3);
        let rate = (f64::from(crate::styx::CAM0_FPS_MILLI) / 1000.0).round() as u64;
        let counts: Vec<usize> = (0..5)
            .map(|step| ids(&journal.detections_at(step * rate * period)).len())
            .collect();
        assert_eq!(counts, vec![0, 1, 2, 3, 0]);
        journal.tags = Tags::Fixed(2);
        journal.in_view.tag_at = (20, 2.3);
        let placed = journal.detections_at(40 * period);
        assert_eq!(ids(&placed), vec![20, 21]);
        assert_eq!(placed["poses"][0]["pose"]["translation"][2], 2.3);
        journal.tags = Tags::Fixed(0);
        assert_fits(
            &api,
            "pipeline_detections",
            &journal.detections_at(40 * period),
        );
    }

    /// A robot pose goes out through HeliOS's ambiguity floor (HeliOS 1ba356c5): at 0.4 or more it is not valid,
    /// `refused` "ambiguity", with `why`, its numbers kept; below it, or already not valid, as it came; and the result
    /// still fits the board API.
    #[test]
    fn an_ambiguous_robot_pose_goes_out_refused_with_its_numbers() {
        let api = board_api();
        let mut journal = Journal {
            catalog: catalog_nodes(1),
            ..Journal::new()
        };
        journal
            .answer("board.pipeline.activate", br#"{"name":"apriltag-live"}"#)
            .unwrap();
        let period = crate::styx::frame_period_ns(crate::styx::CAM0_FPS_MILLI);
        assert!(
            journal
                .detections_at(40 * period)
                .get("robot_pose")
                .is_none()
        );
        let pose = |a: f64| json!({ "valid": true, "ambiguity": a, "translation": [3.1, 2.4, 0.0], "inlier_tags": 1 });
        journal.in_view.robot_pose = Some(pose(0.94));
        let result = journal.detections_at(40 * period);
        assert_fits(&api, "pipeline_detections", &result);
        let refused = &result["robot_pose"];
        assert_eq!(refused["valid"], false);
        assert_eq!(refused["refused"], "ambiguity");
        assert_eq!(
            refused["why"],
            "ambiguity 0.94 is 0.4 or more: its tags may be solved as their mirror"
        );
        assert_eq!(refused["translation"], json!([3.1, 2.4, 0.0]));
        assert_eq!(refuse_ambiguous(pose(0.4))["valid"], false);
        assert_eq!(refuse_ambiguous(pose(0.39)), pose(0.39));
        let invalid = json!({ "valid": false, "ambiguity": 0.9 });
        assert_eq!(refuse_ambiguous(invalid.clone()), invalid);
    }

    /// Mono depth goes out metric from the mapper, or relative from an AI model when the test says so: Eidos's
    /// `relative_inverse` grid (growing toward the camera), source `ml`, and no points.
    #[test]
    fn mono_depth_is_the_mappers_metric_depth_or_an_ai_models_relative_depth() {
        let api = board_api();
        let mut journal = Journal {
            catalog: catalog_nodes(3),
            ..Journal::new()
        };
        journal
            .answer("board.pipeline.activate", br#"{"name":"mono-depth-live"}"#)
            .unwrap();
        let period = crate::styx::frame_period_ns(crate::styx::CAM0_FPS_MILLI);
        let metric = journal.detections_at(40 * period);
        assert_fits(&api, "pipeline_detections", &metric);
        assert_eq!(metric["depth"]["kind"], "metric");
        assert_eq!(metric["depth"]["source"], "mapping");
        assert!(!metric["depth"]["points"].as_array().unwrap().is_empty());

        journal.in_view.ml_depth = true;
        let relative = journal.detections_at(41 * period);
        assert_fits(&api, "pipeline_detections", &relative);
        let depth = &relative["depth"];
        assert_eq!(depth["kind"], "relative_inverse");
        assert_eq!(depth["source"], "ml");
        assert_eq!(depth["points"], json!([]));
        assert_eq!(depth["run_id"], relative["run_id"]);
        // The grid's middle (the nearest, 0.8 m) is the largest value; the edge cells say no depth.
        let b64 = depth["grid_b64"].as_str().unwrap();
        assert!(
            b64.starts_with("AAAA"),
            "the first cells are the border's 0"
        );
    }

    /// A run's fault goes out on its `runs[]` entry as HeliOS f3849c86 gives it; a run without one says null.
    #[test]
    fn a_runs_fault_goes_out_on_its_runs_entry() {
        let api = board_api();
        let mut journal = Journal {
            catalog: catalog_nodes(3),
            ..Journal::new()
        };
        journal
            .answer("board.pipeline.activate", br#"{"name":"ml-classify-live"}"#)
            .unwrap();
        let period = crate::styx::frame_period_ns(crate::styx::CAM0_FPS_MILLI);
        assert!(journal.detections_at(40 * period).get("runs").is_none());
        let fault = json!({
            "node": "AI Image Classifier",
            "reason": "the NPU link to lemnosd failed; retrying after a backoff",
            "consecutive": 25,
        });
        journal
            .in_view
            .run_faults
            .insert("ml-classify-live".to_owned(), fault.clone());
        let result = journal.detections_at(41 * period);
        assert_fits(&api, "pipeline_detections", &result);
        assert_eq!(result["runs"][0]["graph"], "ml-classify-live");
        assert_eq!(result["runs"][0]["fault"], fault);
        journal.in_view.run_faults.clear();
        assert!(journal.detections_at(42 * period).get("runs").is_none());
    }

    /// `board.clock.peers` hears no peer until a test gives one, and gives each as helios-api's `clock_peer`.
    #[test]
    fn the_clock_hears_no_peer_until_one_is_given() {
        let api = board_api();
        let mut journal = Journal::new();
        assert_eq!(journal.answer("board.clock.peers", b"").unwrap(), json!([]));
        let peer = json!({
            "node": "raze-b", "at_ns": 5_000_000_000_u64, "offset_ns": 12_400.0, "sigma_ns": 800.0,
            "drift_ppb": 3.1, "drift_sigma_ppb": 0.4, "using": "orion_exchange",
            "methods": [{ "method": "orion_exchange", "accepted": 40, "refused": 2 }]
        });
        journal.in_view.clock_peers = vec![peer.clone()];
        let answer = journal.answer("board.clock.peers", b"").unwrap();
        assert_eq!(answer, json!([peer]));
        assert_fits(&api, "clock_peer", &answer[0]);
    }

    /// The live topics and `calibration.view` give helios-api's shapes (HeliOS aad1ad1b): a tag result stamped with
    /// its frame's capture time and sequence; a calibration frame message per frame, its kept views listed with
    /// their frames' times; a solve's result with each view's pose; a kept view's corners as kept and reprojected,
    /// with its frame's image.
    #[test]
    fn the_live_topics_and_a_kept_view_fit_the_board_api() {
        let api = board_api();
        let mut journal = Journal {
            catalog: catalog_nodes(1),
            ..Journal::new()
        };
        journal
            .answer("board.pipeline.activate", br#"{"name":"apriltag-live"}"#)
            .unwrap();
        let period = crate::styx::frame_period_ns(crate::styx::CAM0_FPS_MILLI);
        let result = journal.detections_at(40 * period);
        assert_fits(&api, "pipeline_detections", &result);
        assert_eq!(
            (result["timestamp_ns"].as_u64(), result["sequence"].as_u64()),
            (Some(40 * period), Some(40))
        );

        assert!(
            journal.calibration.update_at(period).is_none(),
            "no session, no update"
        );
        journal.calibration.set_target(true);
        journal
            .answer(
                "calibration.start",
                br#"{"target":{"kind":"chessboard","cols":9,"rows":6,"square_m":0.025},"capture":"auto"}"#,
            )
            .unwrap();
        // Auto capture keeps each new pose as its frame comes: walk the target's sweep a frame at a time.
        let mut last = Value::Null;
        for n in 0..(9_000_000_000 / period) {
            last = journal.calibration.update_at(n * period).unwrap();
            assert_fits(&api, "calibration_update", &last);
        }
        let kept = last["frame"]["kept"].as_array().unwrap().clone();
        assert!(
            kept.len() >= crate::calibration::MIN_VIEWS,
            "{} views kept",
            kept.len()
        );
        assert!(kept[1]["timestamp_ns"].as_u64() > kept[0]["timestamp_ns"].as_u64());

        let view = br#"{"view_id":1}"#;
        let before = journal.answer("calibration.view", view).unwrap();
        assert_fits(&api, "calibration_view", &before);
        assert_fits(&api, "calibration_image", &before["image"]);
        assert_eq!(
            before["reprojected"],
            json!([]),
            "no solve has fitted it yet"
        );
        assert_eq!(before["timestamp_ns"], kept[1]["timestamp_ns"]);

        journal.answer("calibration.solve", b"").unwrap();
        let solved = journal.calibration.result_update().unwrap();
        assert_fits(&api, "calibration_update", &solved);
        let pose = &solved["result"]["report"]["per_view"][0]["camera_from_target"];
        assert!(pose["translation"]["z"].as_f64().unwrap() > 0.1, "{pose}");
        let after = journal.answer("calibration.view", view).unwrap();
        assert_eq!(
            after["reprojected"].as_array().unwrap().len(),
            after["detected"].as_array().unwrap().len()
        );
        assert!(after["rms_px"].is_number());
        assert_eq!(
            journal
                .answer("calibration.view", br#"{"view_id":999}"#)
                .unwrap_err(),
            "no kept view has the id 999"
        );
    }

    /// With no daedalusd the catalog is one empty page; with nodes it is paged as helios-api pages it, every
    /// node once, `next` null on the last page.
    #[test]
    fn the_catalog_is_paged_as_helios_api_pages_it() {
        let mut journal = Journal::new();
        let none = journal.answer("board.pipeline.catalog", b"").unwrap();
        assert_eq!(none["available"], false);
        assert_eq!(none["next"], Value::Null);
        assert_eq!(none["nodes"], json!([]));

        journal.catalog = catalog_nodes(5);
        assert_eq!(journal.catalog.len(), 5);
        let mut after = String::new();
        let mut seen = Vec::new();
        let mut pages = 0;
        loop {
            let page = journal
                .answer(
                    "board.pipeline.catalog",
                    json!({ "after": after }).to_string().as_bytes(),
                )
                .unwrap();
            pages += 1;
            assert_eq!(page["count"], page["nodes"].as_array().unwrap().len());
            seen.extend(
                page["nodes"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|n| n["id"].clone()),
            );
            match page["next"].as_str() {
                Some(next) => after = next.to_owned(),
                None => break,
            }
        }
        // The first 5 of the real board's entries, two a page.
        assert_eq!(pages, 3);
        assert_eq!(
            seen,
            catalog_nodes(5)
                .iter()
                .map(|n| n["id"].clone())
                .collect::<Vec<_>>()
        );
    }

    /// The whole catalog, the list, each preset's document and each preset's run report are HeliOS's fixture, unchanged.
    #[test]
    fn it_serves_the_fixture_as_helios_recorded_it() {
        let recorded = fixture();
        let mut journal = Journal {
            catalog: catalog_nodes(usize::MAX),
            ..Journal::new()
        };
        // The catalog: page for page as recorded, so its node ids are the fixture's.
        let mut after = String::new();
        let mut pages = Vec::new();
        loop {
            let page = journal
                .answer(
                    "board.pipeline.catalog",
                    json!({ "after": after }).to_string().as_bytes(),
                )
                .unwrap();
            let next = page["next"].as_str().map(str::to_owned);
            pages.push(page);
            match next {
                Some(next) => after = next,
                None => break,
            }
        }
        assert_eq!(Value::Array(pages.clone()), recorded["catalog_pages"]);
        let ids = |pages: &[Value]| -> Vec<Value> {
            pages
                .iter()
                .flat_map(|p| {
                    p["nodes"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|n| n["id"].clone())
                })
                .collect()
        };
        assert_eq!(
            ids(&pages),
            ids(recorded["catalog_pages"].as_array().unwrap())
        );
        assert_eq!(
            ids(&pages).len() as u64,
            recorded["catalog_nodes"].as_u64().unwrap()
        );
        // The list: the presets helios-api lists, in its order, none running.
        let list = journal.answer("board.pipeline.list", b"{}").unwrap();
        assert_eq!(list["graphs"], recorded["pipeline_list"]["graphs"]);
        assert_eq!(list["pipelines"], recorded["pipeline_list"]["pipelines"]);
        // Each preset's document as board.pipeline.graph gave it, and its run as the heatmap reported it.
        for graph in GRAPHS {
            let got = journal
                .answer(
                    "board.pipeline.graph",
                    json!({ "name": graph }).to_string().as_bytes(),
                )
                .unwrap();
            assert_eq!(got, recorded["presets"][graph]["graph"], "{graph}");
            journal
                .answer(
                    "board.pipeline.activate",
                    json!({ "name": graph }).to_string().as_bytes(),
                )
                .unwrap();
            let heatmap = journal.answer("board.pipeline.heatmap", b"{}").unwrap();
            let mut want = recorded["presets"][graph]["heatmap"]["run"].clone();
            want["run"] = heatmap["run"]["run"].clone();
            assert_eq!(heatmap["run"], want, "{graph}");
        }
    }

    /// A patch holds what it is given as a board does, reports it back, and starts the run again; a value out of
    /// its range leaves the old one, and its preset's plan is what the heatmap reports.
    #[test]
    fn a_deployed_graph_is_kept_and_listed_with_its_node_count() {
        let mut journal = Journal::new();
        journal.catalog = catalog_nodes(1);
        let deploy = |journal: &mut Journal, document: &Value| {
            journal.answer(
                "board.pipeline.deploy",
                json!({ "name": "my-tags", "graph_json": document.to_string() })
                    .to_string()
                    .as_bytes(),
            )
        };
        let refused = deploy(&mut journal, &json!({ "format": "other" })).unwrap_err();
        assert!(refused.contains("was not stored"), "{refused}");
        let document = json!({
            "format": "daedalus.graph",
            "graph": { "nodes": [{ "id": "host" }, { "id": "styx.source" }], "edges": [] },
        });
        assert_eq!(deploy(&mut journal, &document).unwrap()["graph"], "my-tags");
        let list = journal.answer("board.pipeline.list", b"{}").unwrap();
        let entry = |name: &str| {
            list["pipelines"]
                .as_array()
                .unwrap()
                .iter()
                .find(|p| p["name"] == name)
                .cloned()
                .unwrap()
        };
        assert_eq!(entry("my-tags")["nodes"], 2);
        assert_eq!(entry("my-tags")["preset"], Value::Null);
        assert_eq!(entry("apriltag-live")["nodes"], Value::Null);

        // Read back as kept; a preset's document is made from the plan it runs.
        let kept = journal
            .answer("board.pipeline.graph", br#"{"name":"my-tags"}"#)
            .unwrap();
        assert_eq!(kept["preset"], Value::Null);
        assert_eq!(kept["document"], document);
        let preset = journal
            .answer("board.pipeline.graph", br#"{"name":"apriltag-live"}"#)
            .unwrap();
        assert_eq!(
            preset["document"]["graph"]["nodes"][0]["kind"],
            "host_bridge"
        );
        assert_eq!(
            preset["document"]["graph"]["nodes"][2]["id"],
            "eidos:detectors.apriltag_pose"
        );

        // Deployed with `activate`: it runs in place of the running one, and its run reports its own document's plan.
        journal
            .answer("board.pipeline.activate", br#"{"name":"apriltag-live"}"#)
            .unwrap();
        let ran = journal
            .answer(
                "board.pipeline.deploy",
                json!({ "name": "my-tags", "graph_json": document.to_string(), "activate": true })
                    .to_string()
                    .as_bytes(),
            )
            .unwrap();
        assert!(ran["run_id"].is_u64());
        let list = journal.answer("board.pipeline.list", b"{}").unwrap();
        assert_eq!(list["active"]["graph"], "my-tags");
        assert_eq!(list["runs"].as_array().unwrap().len(), 1);
        let heatmap = journal
            .answer("board.pipeline.heatmap", br#"{"name":"my-tags"}"#)
            .unwrap();
        assert_eq!(
            heatmap["run"]["plan_explain"]["nodes"],
            json!([{ "id": "host", "node": 0 }, { "id": "styx.source", "node": 1 }])
        );
    }

    #[test]
    fn a_patch_is_held_and_reported_back() {
        let mut journal = Journal::new();
        journal.catalog = catalog_nodes(1);
        let call = |journal: &mut Journal, name: &str, args: Value| {
            journal.answer(name, args.to_string().as_bytes())
        };
        let started = call(
            &mut journal,
            "board.pipeline.activate",
            json!({ "name": "apriltag-live" }),
        )
        .unwrap();
        let patched = call(
            &mut journal,
            "board.pipeline.patch",
            json!({ "name": "apriltag-live", "family": "tag16h5", "pyramid_level": 3, "tag_size_m": "", "confidence": 0.5 }),
        )
        .unwrap();
        assert_eq!(patched["ok"], true);
        assert_eq!(patched["family"], "apriltag_16h5");
        assert_eq!(patched["pyramid_level"], 3);
        assert_eq!(patched["tag_size_m"], 0.1651);
        // A value out of its range is refused in the board's words, and nothing changes.
        let out = call(
            &mut journal,
            "board.pipeline.patch",
            json!({ "name": "apriltag-live", "pyramid_level": 7 }),
        );
        assert_eq!(
            out.unwrap_err(),
            "`pyramid_level` is a whole number from 0 to 3, not 7"
        );
        let out = call(
            &mut journal,
            "board.pipeline.patch",
            json!({ "tag_size_m": -1.0 }),
        );
        assert_eq!(
            out.unwrap_err(),
            "`tag_size_m` is a size in metres over 0, not -1.0"
        );
        assert_eq!(patched["confidence"], 0.5);
        assert_ne!(patched["run_id"], started["run_id"]);
        assert!(patched.get("socket").is_none());
        let list = call(&mut journal, "board.pipeline.list", json!({})).unwrap();
        assert_eq!(list["active"]["family"], "apriltag_16h5");
        assert_eq!(list["pipelines"][0]["preset"], "apriltag-live");
        let heatmap = call(&mut journal, "board.pipeline.heatmap", json!({})).unwrap();
        assert_eq!(heatmap["run"]["nodes"][2], "AprilTag Pose");
        assert_eq!(
            heatmap["run"]["plan_explain"]["nodes"][2]["id"],
            "eidos:detectors.apriltag_pose"
        );
        assert_eq!(heatmap["heatmap"][1]["node_id"], "AprilTag Pose");
        // Several cameras are refused on any preset but the tag one.
        let refused = call(
            &mut journal,
            "board.pipeline.patch",
            json!({ "name": "mono-depth-live", "cameras": ["a", "b"] }),
        );
        assert_eq!(
            refused.unwrap_err(),
            "pipeline mono-depth-live runs on one camera"
        );
    }

    #[test]
    fn the_journal_reads_as_helios_api_gives_it() {
        let mut journal = Journal::new();
        let all = journal.answer("board.journal", b"").unwrap();
        assert_eq!(all["entries"].as_array().unwrap().len(), 6);
        let cursor = all["cursor"].as_str().unwrap().to_owned();
        let api = journal
            .answer(
                "board.journal",
                br#"{"unit":"helios-api.service","lines":1}"#,
            )
            .unwrap();
        assert_eq!(api["entries"][0]["level"], "error");
        // Paged back with `older` to the first line, two at a time; both cursors at once are refused.
        assert_eq!(all["older"], Value::Null);
        let mut page = journal.answer("board.journal", br#"{"lines":2}"#).unwrap();
        let mut texts = Vec::new();
        while let Some(older) = page["older"].as_str().map(str::to_owned) {
            texts.extend(page["entries"].as_array().unwrap().iter().rev().cloned());
            page = journal
                .answer(
                    "board.journal",
                    format!(r#"{{"lines":2,"before":"{older}"}}"#).as_bytes(),
                )
                .unwrap();
        }
        texts.extend(page["entries"].as_array().unwrap().iter().rev().cloned());
        texts.reverse();
        assert_eq!(texts, *all["entries"].as_array().unwrap());
        assert_eq!(page["truncated"], false);
        assert!(
            journal
                .answer(
                    "board.journal",
                    br#"{"after":"s=sim;i=1","before":"s=sim;i=2"}"#
                )
                .is_err()
        );
        let after = journal
            .answer(
                "board.journal",
                format!(r#"{{"after":"{cursor}"}}"#).as_bytes(),
            )
            .unwrap();
        assert_eq!(after["entries"].as_array().unwrap().len(), 0);
        assert_eq!(after["cursor"], cursor.as_str());
        journal.answer("board.software.restart", b"").unwrap();
        let after = journal
            .answer(
                "board.journal",
                format!(r#"{{"after":"{cursor}"}}"#).as_bytes(),
            )
            .unwrap();
        assert!(
            after["entries"][0]["text"]
                .as_str()
                .unwrap()
                .contains("restart asked")
        );
        assert_eq!(
            journal
                .answer("board.journal", br#"{"unit":"a b"}"#)
                .unwrap_err(),
            "`a b` is not a unit name"
        );
        assert_eq!(
            journal
                .answer("board.journal", br#"{"after":"x"}"#)
                .unwrap_err(),
            "the cursor is not one the journal gave"
        );
        assert_eq!(
            journal.answer("board.journal.units", b"").unwrap()["units"][0],
            "helios-api.service"
        );
    }

    /// The NT4 link and the network name are checked with helios-api's words, and a set leaves what it
    /// is not given (HeliOS `an_nt4_set_is_checked_before_it_goes_to_orion`, `a_host_name_is_one_label...`).
    #[test]
    fn the_settings_are_checked_and_kept_as_helios_api_does() {
        let mut api = Journal::new();
        let set = |api: &mut Journal, args: &str| api.answer("board.nt4.set", args.as_bytes());
        let now = set(&mut api, r#"{"team":6390,"period_ms":0}"#).unwrap();
        assert_eq!(now["server"], "team/6390");
        assert_eq!(now["connected_server"], "192.0.2.42:5810");
        assert_eq!(now["period_ms"], 20);
        let now = set(&mut api, r#"{"period_ms":10}"#).unwrap();
        assert_eq!(
            now["server"], "team/6390",
            "a period alone leaves the server"
        );
        assert_eq!(now["period_ms"], 10);
        assert_eq!(
            set(&mut api, r#"{"team":25600}"#).unwrap_err(),
            "team 25600 is not a team number (1 to 25599)"
        );
        assert!(
            set(&mut api, r#"{"server":"","publish":[]}"#)
                .unwrap_err()
                .starts_with("nothing to change")
        );
        assert!(
            set(&mut api, r#"{"off":true,"team":1}"#)
                .unwrap_err()
                .starts_with("`off` switches")
        );
        let literal = set(&mut api, r#"{"server":"10.63.90.2:5810"}"#).unwrap();
        assert_eq!(literal["server"], "10.63.90.2:5810");
        assert_eq!(literal["connected_server"], literal["server"]);
        let off = set(&mut api, r#"{"off":true}"#).unwrap();
        assert_eq!(off["mode"], "off");
        assert!(off["server"].is_null() && off["connected_server"].is_null());

        assert_eq!(
            api.answer("board.hostname.set", br#"{"name":"bench.local"}"#)
                .unwrap_err(),
            "`bench.local` is not a network name: up to 63 letters, digits and `-`, not starting or ending with `-`"
        );
        assert_eq!(
            api.answer("board.hostname.set", br#"{"name":" Bench-2 "}"#)
                .unwrap()["hostname"],
            "bench-2"
        );
        assert_eq!(
            api.answer("board.hostname.set", br#"{"name":""}"#).unwrap()["hostname"],
            IMAGE_HOSTNAME
        );
    }

    #[test]
    fn the_resource_is_named_as_helios_api_names_it() {
        assert_eq!(
            resource_name("simulated:0123456789abcdef"),
            "helios-simulated-0123456789abcdef"
        );
        assert_eq!(resource_name(&"x".repeat(80)).len(), 48);
    }
}
