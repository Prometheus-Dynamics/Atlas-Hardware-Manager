//! The devices a Lemnos node describes, as the bridge publishes them at e5c0ff0e (I6h).
//!
//! Each device is one Orion resource named `lemnos.<device>` of the kind `lemnos.device`, with:
//! - a values topic (one field per item it publishes, in the item's type);
//! - a status topic (`health` and `reason`), when the device has one;
//! - a description topic (`lemnos.<device>.description`, one `generation` field): a counter that
//!   moves once per change of the device's description, as Lemnos's generation topic does.
//!
//! The description itself is not labels: `call describe` on the device's `.call` action answers
//! the text of `describe 1` (see [`crate::describe`]), rendered from the device's model here. An
//! off device refuses `describe` ("the device isn't running"), as Lemnos does; a device the node
//! withdraws is "no such device". Its readings are topics, as they are on a real bridge.
//!
//! `hold_devices(true)` withdraws every device resource, the way the bridge's session is
//! published again when a fact appears or disappears; `hold_devices(false)` lists them again.
//! Each listing is a new appearance, so the generation moves. Their topics stay declared, as they
//! do on a real bridge.
//!
//! // The status and the generation are provider topics (`Describing::topic`). At Orion e51e6dcd that call
//! // declares every topic with `on_subscribe: FromNow` and takes no argument for it
//! // (`crates/client/provider/src/lib.rs:124`, and :130-136 refuses `Latest` there), so a late subscriber gets
//! // nothing until the next write. They are written on every tick until the provider can declare `Latest`;
//! // the readings, hardware and hello topics are `TopicDecl`s and use `OnSubscribe::Latest`.

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use orion::Orion;
use orion::provider::{Describing, Resource, ResourceState};
use orion::topics::{Field, FieldId, FieldType, Publisher, SampleTime};

use crate::describe::{self, ItemKind, Reading, UnitState};

/// The kind every device resource is written as. A provider's own word, not an Orion one.
// board: Lemnos 6716ee04 service/orion/src/lib.rs:54 (RESOURCE_KIND)
pub const DEVICE_KIND: &str = "lemnos.device";
/// The values topic's last field (READINGS-AGREE): true when its values are real readings.
// board: Lemnos 6716ee04 service/orion/src/publish.rs:166 (LIVE_FIELD)
pub const LIVE_FIELD: &str = "live";
/// How many samples of each value the values topic keeps.
const HISTORY: u32 = 16;
/// The largest sample the values topic carries: covers scalar arrays and tiny simulated preview frames.
const MAX_PAYLOAD: u32 = 512;
/// The name of a device's description topic (under the device's resource).
pub const DESCRIPTION_TOPIC: &str = "description";
/// The description reply's bound through the bridge: a reply over it is refused by name.
pub const REPLY_MAX: usize = 60 * 1024;

/// The field type an item's value is published as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A float.
    Float,
    /// A flag.
    Bool,
    /// Text.
    Text,
    /// An array of floats.
    FloatArray,
    /// Raw bytes (e.g. a camera preview image frame).
    Bytes,
}

/// What an item reads at a tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sample {
    /// A float that moves between `base` and `base + span`, once every `period` ticks.
    Float { base: f64, span: f64, period: u64 },
    /// A flag that is on at every other tick.
    Switch,
    /// Text.
    Text(&'static str),
    /// Three floats.
    Floats([f64; 3]),
    /// Raw bytes.
    Bytes(&'static [u8]),
    /// A count that only grows: `base`, and `per_tick` more at every tick (a netdev's byte and packet
    /// counters).
    Counter { base: f64, per_tick: f64 },
    /// A flag that stays as it is.
    Flag(bool),
    /// A power switch's state: on until a `power-switch/1` `set` turns it off (see [`Control::set_switch`]).
    PowerSwitch,
    /// A float that swings smoothly about `base` by up to `span`, once every `period` ticks (a sine): an
    /// IMU axis on a board that sways, so a view that follows it moves without jumps.
    Wave { base: f64, span: f64, period: u64 },
}

/// One item of a simulated device: its description, its value field and what it reads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Item {
    /// The item's name.
    pub name: &'static str,
    /// The topic field its value is published in, when it is published.
    pub field: Option<&'static str>,
    /// The type of that field.
    pub kind: Kind,
    /// What it reads.
    pub sample: Sample,
    /// Whether it is a value, a control or an action.
    pub item_kind: ItemKind,
    /// Its unit (empty when none).
    pub unit: &'static str,
    /// Its unit state.
    pub unit_state: UnitState,
    /// The power of ten its integer figures are scaled by.
    pub exponent: i8,
    /// The raw least and greatest value.
    pub min: Option<i64>,
    /// See `min`.
    pub max: Option<i64>,
    /// The real least and greatest value in the unit, when the description gives them.
    pub real: Option<(f64, f64)>,
    /// The real step in the unit, when given.
    pub real_step: Option<f64>,
    /// The raw step.
    pub step: Option<i64>,
    /// The raw lower warning limit.
    pub warn_low: Option<i64>,
    /// The raw upper warning limit.
    pub warn_high: Option<i64>,
    /// The method the item is read or set through, in the device's one contract.
    pub method: Option<u32>,
    /// Its reading kind.
    pub reading: Option<Reading>,
    /// The group (a three-axis vector) it is one part of.
    pub group: Option<&'static str>,
}

/// A method of a device's one contract.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MethodSpec {
    /// Its id.
    pub id: u32,
    /// Its name.
    pub name: &'static str,
    /// Its parameters: name and shape.
    pub params: &'static [(&'static str, &'static str)],
    /// The shape it returns.
    pub returns: &'static str,
    /// Whether it is a long job.
    pub job: bool,
    /// Whether it returns through an out buffer: its caller may give the buffer's size as the last word.
    pub out_buffer: bool,
}

/// One simulated device as the node describes it: the description's fields, and its items.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spec {
    /// Its id: the device's resource is `lemnos.<id>`.
    pub id: &'static str,
    /// The board's name for it. Empty when none.
    pub label: &'static str,
    /// Its bus. Empty when none.
    pub bus: &'static str,
    /// Its 7-bit address, when the driver names one.
    pub address: Option<u8>,
    /// Where it is, in words. Empty when none.
    pub location: &'static str,
    /// Its kind. Empty when none.
    pub kind: &'static str,
    /// `0` running, `1` retrying, `2` off; `None` when unknown.
    pub state: Option<u8>,
    /// Why it is retrying or off. Empty when none.
    pub reason: &'static str,
    /// Its one contract: tag, kind and hash. `None` for a device with no contract.
    pub contract: Option<(&'static str, &'static str, u64)>,
    /// Its methods, of that contract.
    pub methods: &'static [MethodSpec],
    /// Its health and reason, on its status topic. `None` when it has no status topic.
    pub status: Option<(&'static str, &'static str)>,
    /// Its items.
    pub items: &'static [Item],
}

const PLAIN: Item = Item {
    name: "",
    field: None,
    kind: Kind::Float,
    sample: Sample::Float {
        base: 0.0,
        span: 0.0,
        period: 1,
    },
    item_kind: ItemKind::Value,
    unit: "",
    unit_state: UnitState::Unknown,
    exponent: 0,
    min: None,
    max: None,
    real: None,
    real_step: None,
    step: None,
    warn_low: None,
    warn_high: None,
    method: None,
    reading: None,
    group: None,
};

const VANE_METHODS: &[MethodSpec] = &[
    MethodSpec {
        id: 1,
        name: "angle",
        params: &[],
        returns: "f64",
        job: false,
        out_buffer: false,
    },
    MethodSpec {
        id: 2,
        name: "speed",
        params: &[("value", "f64")],
        returns: "()",
        job: false,
        out_buffer: false,
    },
    MethodSpec {
        id: 3,
        name: "heater",
        params: &[("on", "bool")],
        returns: "()",
        job: false,
        out_buffer: false,
    },
    MethodSpec {
        id: 4,
        name: "level",
        params: &[],
        returns: "f64",
        job: false,
        out_buffer: false,
    },
];

const VANE: &[Item] = &[
    Item {
        name: "angle",
        field: Some("angle"),
        kind: Kind::Float,
        unit: "deg",
        unit_state: UnitState::Known,
        min: Some(0),
        max: Some(360),
        method: Some(1),
        reading: Some(Reading::Number),
        sample: Sample::Float {
            base: 0.0,
            span: 360.0,
            period: 360,
        },
        ..PLAIN
    },
    Item {
        name: "speed",
        field: Some("speed"),
        kind: Kind::Float,
        item_kind: ItemKind::Control,
        unit: "m/s",
        unit_state: UnitState::Known,
        exponent: -1,
        min: Some(0),
        max: Some(300),
        step: Some(1),
        warn_high: Some(250),
        method: Some(2),
        reading: Some(Reading::Range),
        sample: Sample::Float {
            base: 1.5,
            span: 1.0,
            period: 10,
        },
        ..PLAIN
    },
    Item {
        name: "heater",
        field: Some("heater"),
        kind: Kind::Bool,
        item_kind: ItemKind::Control,
        unit_state: UnitState::Dimensionless,
        method: Some(3),
        reading: Some(Reading::Switch),
        sample: Sample::Switch,
        ..PLAIN
    },
    Item {
        name: "level",
        field: Some("level"),
        kind: Kind::Float,
        method: Some(4),
        reading: Some(Reading::Number),
        sample: Sample::Float {
            base: 0.5,
            span: 0.0,
            period: 1,
        },
        ..PLAIN
    },
];

const GAUGE_METHODS: &[MethodSpec] = &[
    MethodSpec {
        id: 1,
        name: "pressure",
        params: &[],
        returns: "f64",
        job: false,
        out_buffer: false,
    },
    MethodSpec {
        id: 2,
        name: "temperature",
        params: &[],
        returns: "f64",
        job: false,
        out_buffer: false,
    },
];

const GAUGE: &[Item] = &[
    Item {
        name: "pressure",
        field: Some("pressure"),
        kind: Kind::Float,
        unit: "kPa",
        unit_state: UnitState::Known,
        min: Some(90),
        max: Some(110),
        warn_high: Some(105),
        method: Some(1),
        reading: Some(Reading::Number),
        sample: Sample::Float {
            base: 101.3,
            span: 0.05,
            period: 5,
        },
        ..PLAIN
    },
    Item {
        name: "temperature",
        field: Some("temperature"),
        kind: Kind::Float,
        unit: "°C",
        unit_state: UnitState::Known,
        warn_low: Some(5),
        warn_high: Some(45),
        method: Some(2),
        reading: Some(Reading::Number),
        sample: Sample::Float {
            base: 21.0,
            span: 1.0,
            period: 20,
        },
        ..PLAIN
    },
];

const UNIT_METHODS: &[MethodSpec] = &[
    MethodSpec {
        id: 1,
        name: "accel-x",
        params: &[],
        returns: "f64",
        job: false,
        out_buffer: false,
    },
    MethodSpec {
        id: 2,
        name: "accel-y",
        params: &[],
        returns: "f64",
        job: false,
        out_buffer: false,
    },
    MethodSpec {
        id: 3,
        name: "accel-z",
        params: &[],
        returns: "f64",
        job: false,
        out_buffer: false,
    },
    MethodSpec {
        id: 4,
        name: "colour",
        params: &[],
        returns: "[f64]",
        job: false,
        out_buffer: false,
    },
    MethodSpec {
        id: 5,
        name: "position",
        params: &[("mm", "f64")],
        returns: "()",
        job: false,
        out_buffer: false,
    },
    MethodSpec {
        id: 6,
        name: "note",
        params: &[],
        returns: "str",
        job: false,
        out_buffer: false,
    },
];

// The motion unit's acceleration is the simulated board's resting IMU, as the app reads it for the 3D view: a
// simulated board is drawn as the Raze, whose IMU sits turned in the case (Atlas `CASE_IN_IMU`: 180° about the
// x = -y axis, so (x, y, z) in the case reads (-y, -x, -z) in the IMU). The case stands upright, tilted 6° about its
// x, so the IMU reads gravity as (-9.81 sin 6°, 0, -9.81 cos 6°) and sways by a few tenths, a new sample every tick.
// Read upright (+9.8 on z), the case was drawn upside down.
const UNIT: &[Item] = &[
    Item {
        name: "accel_x",
        field: Some("accel_x"),
        kind: Kind::Float,
        unit: "m/s^2",
        unit_state: UnitState::Known,
        min: Some(-20),
        max: Some(20),
        group: Some("accel"),
        method: Some(1),
        reading: Some(Reading::ThreeAxes),
        sample: Sample::Wave {
            base: -1.03,
            span: 0.3,
            period: 150,
        },
        ..PLAIN
    },
    Item {
        name: "accel_y",
        field: Some("accel_y"),
        kind: Kind::Float,
        unit: "m/s^2",
        unit_state: UnitState::Known,
        min: Some(-20),
        max: Some(20),
        group: Some("accel"),
        method: Some(2),
        reading: Some(Reading::ThreeAxes),
        sample: Sample::Wave {
            base: 0.0,
            span: 0.3,
            period: 200,
        },
        ..PLAIN
    },
    Item {
        name: "accel_z",
        field: Some("accel_z"),
        kind: Kind::Float,
        unit: "m/s^2",
        unit_state: UnitState::Known,
        min: Some(-20),
        max: Some(20),
        group: Some("accel"),
        method: Some(3),
        reading: Some(Reading::ThreeAxes),
        sample: Sample::Wave {
            base: -9.76,
            span: 0.05,
            period: 100,
        },
        ..PLAIN
    },
    Item {
        name: "colour",
        field: Some("colour"),
        kind: Kind::FloatArray,
        unit_state: UnitState::Dimensionless,
        method: Some(4),
        reading: Some(Reading::ColourArray),
        sample: Sample::Floats([0.2, 0.4, 0.6]),
        ..PLAIN
    },
    Item {
        name: "position",
        field: Some("position"),
        kind: Kind::Float,
        item_kind: ItemKind::Control,
        unit: "mm",
        unit_state: UnitState::Known,
        min: Some(0),
        max: Some(100),
        step: Some(5),
        // The real range wins over the integer one: 0.5 to 99.5 in millimetres, in steps of 0.5.
        real: Some((0.5, 99.5)),
        real_step: Some(0.5),
        method: Some(5),
        reading: Some(Reading::Range),
        sample: Sample::Float {
            base: 0.0,
            span: 100.0,
            period: 100,
        },
        ..PLAIN
    },
    Item {
        name: "note",
        field: Some("note"),
        kind: Kind::Text,
        unit_state: UnitState::Dimensionless,
        method: Some(6),
        reading: Some(Reading::Text),
        sample: Sample::Text("ready"),
        ..PLAIN
    },
];

const OFF_METHODS: &[MethodSpec] = &[MethodSpec {
    id: 1,
    name: "count",
    params: &[],
    returns: "f64",
    job: false,
    out_buffer: false,
}];

const OFF: &[Item] = &[Item {
    name: "count",
    field: Some("count"),
    kind: Kind::Float,
    unit: "count",
    unit_state: UnitState::Known,
    min: Some(0),
    max: Some(10),
    method: Some(1),
    reading: Some(Reading::Number),
    sample: Sample::Float {
        base: 0.0,
        span: 0.0,
        period: 1,
    },
    ..PLAIN
}];

const BARE: &[Item] = &[Item {
    name: "count",
    field: Some("count"),
    kind: Kind::Float,
    sample: Sample::Float {
        base: 1.0,
        span: 0.0,
        period: 1,
    },
    ..PLAIN
}];

/// The devices a simulated Lemnos node describes. One is healthy; one is retrying with a reason;
/// one is a three-axis unit with every reading kind; one is off with a reason; one has every
/// optional field unknown.
/// `system.slots/1`'s methods the node answers, with the bridge's ids (Lemnos contracts/system-slots).
const SLOTS_METHODS: &[MethodSpec] = &[
    MethodSpec {
        id: 1,
        name: "list",
        params: &[],
        returns: "text",
        job: false,
        out_buffer: true,
    },
    MethodSpec {
        id: 4,
        name: "set_default",
        params: &[("id", "text"), ("force", "bool")],
        returns: "()",
        job: false,
        out_buffer: false,
    },
    MethodSpec {
        id: 5,
        name: "trial",
        params: &[
            ("id", "text"),
            ("keep_default", "bool"),
            ("keep_old", "bool"),
            ("force", "bool"),
        ],
        returns: "()",
        job: false,
        out_buffer: false,
    },
    MethodSpec {
        id: 6,
        name: "confirm",
        params: &[],
        returns: "()",
        job: false,
        out_buffer: false,
    },
    MethodSpec {
        id: 7,
        name: "remove",
        params: &[("id", "text")],
        returns: "()",
        job: false,
        out_buffer: false,
    },
    MethodSpec {
        id: 8,
        name: "pin",
        params: &[("id", "text"), ("pinned", "bool")],
        returns: "()",
        job: false,
        out_buffer: false,
    },
    MethodSpec {
        id: 9,
        name: "set_keep",
        params: &[("keep", "u32")],
        returns: "()",
        job: false,
        out_buffer: false,
    },
    MethodSpec {
        id: 10,
        name: "accept",
        params: &[("size", "u64")],
        returns: "()",
        job: false,
        out_buffer: false,
    },
    MethodSpec {
        id: 11,
        name: "install_file",
        params: &[("name", "text"), ("pin", "bool"), ("keep_old", "bool")],
        returns: "text",
        job: true,
        out_buffer: false,
    },
    MethodSpec {
        id: 12,
        name: "boots",
        params: &[],
        returns: "text",
        job: false,
        out_buffer: true,
    },
    MethodSpec {
        id: 14,
        name: "info",
        params: &[],
        returns: "text",
        job: false,
        out_buffer: true,
    },
];

/// `system.reboot/1`'s methods the node answers, with the bridge's ids (Lemnos contracts/system-reboot).
const REBOOT_METHODS: &[MethodSpec] = &[
    MethodSpec {
        id: 1,
        name: "reboot",
        params: &[],
        returns: "()",
        job: false,
        out_buffer: false,
    },
    MethodSpec {
        id: 2,
        name: "reboot_to",
        params: &[("target", "text")],
        returns: "()",
        job: false,
        out_buffer: false,
    },
];

/// The contract hash of `system.slots/1` (see the session's names test, which checks it).
pub const SLOTS_CONTRACT_HASH: u64 = 0xab19a1e7d0b755c6;
/// The contract hash of `system.reboot/1` (see the session's names test, which checks it).
pub const REBOOT_CONTRACT_HASH: u64 = 0xface08cdca5b68c0;

/// The ids of the [`DEVICES`] that are healthy: running (a known state), with no status or an `ok` one. A node
/// started with only these (`SimNode::start_with_devices`) has nothing degraded, retrying, off or unknown to show.
#[must_use]
pub fn healthy_devices() -> Vec<&'static str> {
    DEVICES
        .iter()
        .filter(|spec| spec.state == Some(0))
        .filter(|spec| matches!(spec.status, None | Some(("ok", _))))
        .map(|spec| spec.id)
        .collect()
}

pub const DEVICES: &[Spec] = &[
    Spec {
        id: "vane0",
        label: "Wind vane",
        bus: "i2c",
        address: Some(0x44),
        location: "",
        kind: "sensor",
        state: Some(0),
        reason: "",
        contract: Some(("sim.vane/1", "sensor", 0x51a0)),
        methods: VANE_METHODS,
        status: Some(("ok", "")),
        items: VANE,
    },
    Spec {
        id: "gauge1",
        label: "",
        bus: "spi",
        address: None,
        location: "",
        kind: "sensor",
        state: Some(1),
        reason: "sensor drifting",
        contract: Some(("sim.gauge/1", "sensor", 0x9b07)),
        methods: GAUGE_METHODS,
        status: Some(("degraded", "sensor drifting")),
        items: GAUGE,
    },
    Spec {
        id: "unit3",
        label: "Motion unit",
        bus: "i2c",
        address: Some(104),
        location: "",
        kind: "motion",
        state: Some(0),
        reason: "",
        contract: Some(("sim.motion/1", "motion", 0x3c44)),
        methods: UNIT_METHODS,
        status: Some(("ok", "")),
        items: UNIT,
    },
    Spec {
        id: "off0",
        label: "",
        bus: "uart",
        address: None,
        location: "",
        kind: "",
        state: Some(2),
        reason: "disabled by its board file",
        contract: Some(("sim.counter/1", "other", 0x7e10)),
        methods: OFF_METHODS,
        status: Some(("ok", "")),
        items: OFF,
    },
    Spec {
        id: "bare0",
        label: "",
        bus: "",
        address: None,
        location: "",
        kind: "",
        state: None,
        reason: "",
        contract: None,
        methods: &[],
        status: None,
        items: BARE,
    },
    Spec {
        id: "slots",
        label: "Slots",
        bus: "",
        address: None,
        location: "",
        kind: "slots",
        state: Some(0),
        reason: "",
        contract: Some(("system.slots/1", "slots", SLOTS_CONTRACT_HASH)),
        methods: SLOTS_METHODS,
        status: Some(("ok", "")),
        items: &[],
    },
    Spec {
        id: "reboot",
        label: "Restart",
        bus: "",
        address: None,
        location: "",
        kind: "system",
        state: Some(0),
        reason: "",
        contract: Some(("system.reboot/1", "reboot", REBOOT_CONTRACT_HASH)),
        methods: REBOOT_METHODS,
        status: Some(("ok", "")),
        items: &[],
    },
    // A neural accelerator, as Lemnos lists one (`npu/1`, kind compute): running and healthy until a test gives it
    // another health (a chip whose runs fail stays degraded with how it failed, Lemnos 63891fc0). No values: the sim
    // runs nothing on it.
    Spec {
        id: "npu",
        label: "",
        bus: "usb",
        address: None,
        location: "",
        kind: "compute",
        state: Some(0),
        reason: "",
        contract: Some(("npu/1", "compute", 0x6e70)),
        methods: &[],
        status: Some(("ok", "")),
        items: &[],
    },
];

/// Valid 1x1 teal PNG (68 bytes) for simulated camera preview frames.
const SIM_CAMERA_PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53,
    0xDE, 0x00, 0x00, 0x00, 0x0C, 0x49, 0x44, 0x41, 0x54, 0x08, 0xD7, 0x63, 0x60, 0xB8, 0xC6, 0x00,
    0x00, 0x01, 0x80, 0x00, 0x81, 0x4B, 0x7E, 0x65, 0xB6, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E,
    0x44, 0xAE, 0x42, 0x60, 0x82,
];

/// `system.netdev/1`'s one method (Lemnos contracts/system-netdev).
const NETDEV_METHODS: &[MethodSpec] = &[MethodSpec {
    id: 1,
    name: "read",
    params: &[],
    returns: "NetdevStats",
    job: false,
    out_buffer: false,
}];

/// `power-switch/1`'s methods (Lemnos contracts/power-switch: `set`, `is_on`).
const SWITCH_METHODS: &[MethodSpec] = &[
    MethodSpec {
        id: 1,
        name: "set",
        params: &[("on", "bool")],
        returns: "()",
        job: false,
        out_buffer: false,
    },
    MethodSpec {
        id: 2,
        name: "is_on",
        params: &[],
        returns: "bool",
        job: false,
        out_buffer: false,
    },
];

const STATS_METHODS: &[MethodSpec] = &[MethodSpec {
    id: 1,
    name: "read",
    params: &[],
    returns: "Stats",
    job: false,
    out_buffer: false,
}];

const CAMERA_METHODS: &[MethodSpec] = &[MethodSpec {
    id: 1,
    name: "preview",
    params: &[],
    returns: "bytes",
    job: false,
    out_buffer: false,
}];

/// The ring's `pixels/1` methods, by Lemnos 6716ee04 contracts/pixels/src/lib.rs:20-30 (`pixel_count`, `set`
/// with an LED offset and 4 bytes per LED, `show`). The bridge answers them (see `crate::bridge`).
const RING_METHODS: &[MethodSpec] = &[
    MethodSpec {
        id: 1,
        name: "pixel_count",
        params: &[],
        returns: "u16",
        job: false,
        out_buffer: false,
    },
    MethodSpec {
        id: 2,
        name: "set",
        params: &[("offset", "u16"), ("pixels", "bytes")],
        returns: "null",
        job: false,
        out_buffer: false,
    },
    MethodSpec {
        id: 3,
        name: "show",
        params: &[],
        returns: "null",
        job: false,
        out_buffer: false,
    },
];

/// How many LEDs the simulated ring has.
pub const RING_LEDS: u16 = 16;

const IMU_METHODS: &[MethodSpec] = &[
    imu_method(1, "accel_x"),
    imu_method(2, "accel_y"),
    imu_method(3, "accel_z"),
    imu_method(4, "gyro_x"),
    imu_method(5, "gyro_y"),
    imu_method(6, "gyro_z"),
];

const fn imu_method(id: u32, name: &'static str) -> MethodSpec {
    MethodSpec {
        id,
        name,
        params: &[],
        returns: "f64",
        job: false,
        out_buffer: false,
    }
}

/// One IMU axis: `name` in `unit`, in its `group` (`accel` or `gyro`), swaying as `sample` says.
const fn imu_axis(
    name: &'static str,
    method: u32,
    unit: &'static str,
    group: &'static str,
    sample: Sample,
) -> Item {
    Item {
        name,
        field: Some(name),
        kind: Kind::Float,
        unit,
        unit_state: UnitState::Known,
        method: Some(method),
        reading: Some(Reading::ThreeAxes),
        group: Some(group),
        sample,
        ..PLAIN
    }
}

/// Opt-in simulated devices (not listed by default so existing demo tests see the baseline 7
/// devices; enabled on demand by tests via [`Control::enable`]).
pub const OPTIONAL_DEVICES: &[Spec] = &[
    Spec {
        id: "stats",
        label: "System stats",
        bus: "host",
        address: None,
        location: "proc",
        kind: "system",
        state: Some(0),
        reason: "",
        contract: Some(("system.stats/1", "system", 0x6e93_b511_f8a6_b439)),
        methods: STATS_METHODS,
        status: Some(("ok", "")),
        items: &[
            Item {
                name: "cpu_busy",
                field: Some("cpu_busy"),
                kind: Kind::Float,
                sample: Sample::Float {
                    base: 0.35,
                    span: 0.12,
                    period: 8,
                },
                unit_state: UnitState::Dimensionless,
                exponent: -3,
                min: Some(0),
                max: Some(1000),
                method: Some(1),
                reading: Some(Reading::Number),
                ..PLAIN
            },
            Item {
                name: "mem_total_kib",
                field: Some("mem_total_kib"),
                kind: Kind::Float,
                sample: Sample::Float {
                    base: 4_194_304.0,
                    span: 0.0,
                    period: 1,
                },
                unit_state: UnitState::Dimensionless,
                method: Some(1),
                reading: Some(Reading::Number),
                ..PLAIN
            },
            Item {
                name: "mem_available_kib",
                field: Some("mem_available_kib"),
                kind: Kind::Float,
                sample: Sample::Float {
                    base: 2_936_013.0,
                    span: 65_536.0,
                    period: 10,
                },
                unit_state: UnitState::Dimensionless,
                method: Some(1),
                reading: Some(Reading::Number),
                ..PLAIN
            },
            Item {
                name: "load_1m",
                field: Some("load_1m"),
                kind: Kind::Float,
                sample: Sample::Float {
                    base: 1.40,
                    span: 0.25,
                    period: 10,
                },
                unit_state: UnitState::Dimensionless,
                exponent: -2,
                method: Some(1),
                reading: Some(Reading::Number),
                ..PLAIN
            },
            Item {
                name: "uptime_s",
                field: Some("uptime_s"),
                kind: Kind::Float,
                sample: Sample::Float {
                    base: 7920.0,
                    span: 10.0,
                    period: 10,
                },
                unit: "s",
                unit_state: UnitState::Known,
                exponent: -3,
                method: Some(1),
                reading: Some(Reading::Number),
                ..PLAIN
            },
        ],
    },
    Spec {
        id: "cam0",
        label: "Front camera",
        bus: "csi-0",
        address: None,
        location: "front",
        kind: "camera",
        state: Some(0),
        reason: "",
        contract: Some(("camera.preview/1", "camera", 0x5a79_21cb_a5b3_4a20)),
        methods: CAMERA_METHODS,
        status: Some(("ok", "")),
        items: &[
            Item {
                name: "fps",
                field: Some("fps"),
                kind: Kind::Float,
                sample: Sample::Float {
                    base: 29.8,
                    span: 0.4,
                    period: 6,
                },
                unit: "fps",
                unit_state: UnitState::Known,
                method: Some(1),
                reading: Some(Reading::Number),
                ..PLAIN
            },
            Item {
                name: "preview",
                field: Some("preview"),
                kind: Kind::Bytes,
                sample: Sample::Bytes(SIM_CAMERA_PNG),
                unit_state: UnitState::Dimensionless,
                method: Some(1),
                ..PLAIN
            },
        ],
    },
    // A network interface (`system.netdev/1`, kind `system`, as Lemnos's linux-netdev driver gives it on a
    // SystemCore: `lemnos.net-<iface>`), its counters growing as traffic would; the hash is the sim's own.
    Spec {
        id: "net-eth0",
        label: "",
        bus: "",
        address: None,
        location: "",
        kind: "system",
        state: Some(0),
        reason: "",
        contract: Some(("system.netdev/1", "system", 0x006e_6574_6465_7631)),
        methods: NETDEV_METHODS,
        status: Some(("ok", "")),
        items: &[
            Item {
                name: "operstate",
                field: Some("operstate"),
                kind: Kind::Float,
                sample: Sample::Float {
                    base: 1.0,
                    span: 0.0,
                    period: 1,
                },
                unit_state: UnitState::Dimensionless,
                method: Some(1),
                reading: Some(Reading::Number),
                ..PLAIN
            },
            Item {
                name: "carrier",
                field: Some("carrier"),
                kind: Kind::Bool,
                sample: Sample::Flag(true),
                unit_state: UnitState::Dimensionless,
                method: Some(1),
                reading: Some(Reading::Switch),
                ..PLAIN
            },
            Item {
                name: "if_type",
                field: Some("if_type"),
                kind: Kind::Float,
                sample: Sample::Float {
                    base: 1.0,
                    span: 0.0,
                    period: 1,
                },
                unit_state: UnitState::Dimensionless,
                method: Some(1),
                reading: Some(Reading::Number),
                ..PLAIN
            },
            Item {
                name: "speed_mbps",
                field: Some("speed_mbps"),
                kind: Kind::Float,
                sample: Sample::Float {
                    base: 1000.0,
                    span: 0.0,
                    period: 1,
                },
                unit_state: UnitState::Dimensionless,
                method: Some(1),
                reading: Some(Reading::Number),
                ..PLAIN
            },
            Item {
                name: "mtu",
                field: Some("mtu"),
                kind: Kind::Float,
                sample: Sample::Float {
                    base: 1500.0,
                    span: 0.0,
                    period: 1,
                },
                unit_state: UnitState::Dimensionless,
                method: Some(1),
                reading: Some(Reading::Number),
                ..PLAIN
            },
            Item {
                name: "rx_bytes",
                field: Some("rx_bytes"),
                kind: Kind::Float,
                sample: Sample::Counter {
                    base: 360_638_193.0,
                    per_tick: 2_500.0,
                },
                unit_state: UnitState::Dimensionless,
                method: Some(1),
                reading: Some(Reading::Number),
                ..PLAIN
            },
            Item {
                name: "tx_bytes",
                field: Some("tx_bytes"),
                kind: Kind::Float,
                sample: Sample::Counter {
                    base: 1_409_670_848.0,
                    per_tick: 800.0,
                },
                unit_state: UnitState::Dimensionless,
                method: Some(1),
                reading: Some(Reading::Number),
                ..PLAIN
            },
            Item {
                name: "rx_packets",
                field: Some("rx_packets"),
                kind: Kind::Float,
                sample: Sample::Counter {
                    base: 2_840_199.0,
                    per_tick: 3.0,
                },
                unit_state: UnitState::Dimensionless,
                method: Some(1),
                reading: Some(Reading::Number),
                ..PLAIN
            },
            Item {
                name: "tx_packets",
                field: Some("tx_packets"),
                kind: Kind::Float,
                sample: Sample::Counter {
                    base: 3_041_891.0,
                    per_tick: 1.0,
                },
                unit_state: UnitState::Dimensionless,
                method: Some(1),
                reading: Some(Reading::Number),
                ..PLAIN
            },
            Item {
                name: "rx_errors",
                field: Some("rx_errors"),
                kind: Kind::Float,
                sample: Sample::Float {
                    base: 0.0,
                    span: 0.0,
                    period: 1,
                },
                unit_state: UnitState::Dimensionless,
                method: Some(1),
                reading: Some(Reading::Number),
                ..PLAIN
            },
            Item {
                name: "tx_errors",
                field: Some("tx_errors"),
                kind: Kind::Float,
                sample: Sample::Float {
                    base: 0.0,
                    span: 0.0,
                    period: 1,
                },
                unit_state: UnitState::Dimensionless,
                method: Some(1),
                reading: Some(Reading::Number),
                ..PLAIN
            },
            Item {
                name: "rx_dropped",
                field: Some("rx_dropped"),
                kind: Kind::Float,
                sample: Sample::Float {
                    base: 12.0,
                    span: 0.0,
                    period: 1,
                },
                unit_state: UnitState::Dimensionless,
                method: Some(1),
                reading: Some(Reading::Number),
                ..PLAIN
            },
            Item {
                name: "tx_dropped",
                field: Some("tx_dropped"),
                kind: Kind::Float,
                sample: Sample::Float {
                    base: 0.0,
                    span: 0.0,
                    period: 1,
                },
                unit_state: UnitState::Dimensionless,
                method: Some(1),
                reading: Some(Reading::Number),
                ..PLAIN
            },
        ],
    },
    // A USB port's power switch (`power-switch/1`, kind `power`, as a Raze's `lemnos.usb-a-power`): `set`
    // turns it on and off and `power.on` follows.
    Spec {
        id: "usb-a-power",
        label: "",
        bus: "",
        address: None,
        location: "",
        kind: "power",
        state: Some(0),
        reason: "",
        contract: Some(("power-switch/1", "power", 0x0070_7772_7377_3100)),
        methods: SWITCH_METHODS,
        status: Some(("ok", "")),
        items: &[Item {
            name: "power.on",
            field: Some("power.on"),
            kind: Kind::Bool,
            sample: Sample::PowerSwitch,
            unit_state: UnitState::Dimensionless,
            method: Some(2),
            reading: Some(Reading::Switch),
            ..PLAIN
        }],
    },
    // An IMU as a SystemCore's Lemnos serves it (`lemnos.imu`, kind `sensor`, read off the bench controller
    // 2026-12-05): three acceleration axes in m/s² and three rates in rad/s, a new sample every tick (50 a
    // second). The real device has two contracts, `accelerometer/1` and `gyroscope/1`; a simulated device
    // carries one, so it is `accelerometer/1`. It rests tilted about 22° about x, as the bench controller
    // does, and sways a few degrees, its rates following. The hash is the sim's own.
    Spec {
        id: "imu",
        label: "",
        bus: "",
        address: None,
        location: "",
        kind: "sensor",
        state: Some(0),
        reason: "",
        contract: Some(("accelerometer/1", "sensor", 0x0061_6363_656c_3100)),
        methods: IMU_METHODS,
        status: Some(("ok", "")),
        items: &[
            imu_axis(
                "accel_x",
                1,
                "m/s²",
                "accel",
                Sample::Wave {
                    base: 0.44,
                    span: 1.0,
                    period: 200,
                },
            ),
            imu_axis(
                "accel_y",
                2,
                "m/s²",
                "accel",
                Sample::Wave {
                    base: 3.78,
                    span: 0.8,
                    period: 150,
                },
            ),
            imu_axis(
                "accel_z",
                3,
                "m/s²",
                "accel",
                Sample::Wave {
                    base: 9.19,
                    span: 0.1,
                    period: 100,
                },
            ),
            imu_axis(
                "gyro_x",
                4,
                "rad/s",
                "gyro",
                Sample::Wave {
                    base: 0.0,
                    span: 0.07,
                    period: 150,
                },
            ),
            imu_axis(
                "gyro_y",
                5,
                "rad/s",
                "gyro",
                Sample::Wave {
                    base: 0.0,
                    span: 0.06,
                    period: 200,
                },
            ),
            imu_axis(
                "gyro_z",
                6,
                "rad/s",
                "gyro",
                Sample::Wave {
                    base: 0.0,
                    span: 0.01,
                    period: 300,
                },
            ),
        ],
    },
    // An addressable LED ring (`pixels/1`, kind `light` as Lemnos declares it). The hash is the sim's own:
    // nothing in Atlas compares it.
    Spec {
        id: "ring",
        label: "LED ring",
        bus: "spi",
        address: None,
        location: "",
        kind: "light",
        state: Some(0),
        reason: "",
        contract: Some(("pixels/1", "light", 0x7178_656c_7331)),
        methods: RING_METHODS,
        status: Some(("ok", "")),
        items: &[Item {
            name: "pixel_count",
            field: Some("pixel_count"),
            kind: Kind::Float,
            sample: Sample::Float {
                base: RING_LEDS as f64,
                span: 0.0,
                period: 1,
            },
            unit_state: UnitState::Dimensionless,
            method: Some(1),
            reading: Some(Reading::Number),
            ..PLAIN
        }],
    },
];

/// A change to a simulated device's description: its state and reason, or its label. Each one
/// moves the device's generation once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    /// A new state (`0` running, `1` retrying, `2` off) and reason. The resource follows: running
    /// is ready, retrying is failed, off is pending.
    State {
        /// The new state.
        state: u8,
        /// The new reason.
        reason: String,
    },
    /// A new label.
    Label(String),
    /// A new health and reason on the device's status topic (Lemnos's words: `ok`, `degraded`, `held`, ...). The
    /// description does not change, so its generation stays.
    Health {
        /// The new health.
        health: String,
        /// Why.
        reason: String,
    },
}

/// The switches the test holds: while `hold` is set the device resources are withdrawn; while
/// `refuse` is set `describe` is refused on every device (a board that does not answer it, as
/// the bridge at Lemnos d6b9361d does not).
#[derive(Clone, Debug, Default)]
pub struct Control {
    hold: Arc<AtomicBool>,
    refuse: Arc<AtomicBool>,
    changes: Arc<Mutex<Vec<(String, Change)>>>,
    /// The devices a test took off the node for good (see [`Control::remove`]).
    removed: Arc<Mutex<BTreeSet<String>>>,
    /// Opt-in devices enabled by a test (from [`OPTIONAL_DEVICES`]).
    enabled: Arc<Mutex<BTreeSet<String>>>,
    /// The power switches turned off (`power-switch/1` `set false`); every other switch is on.
    switched_off: Arc<Mutex<BTreeSet<String>>>,
    /// A steady roll sweep the `imu` device reads in place of its sway (see [`Control::imu_sweep`]).
    sweep: Arc<Mutex<Option<ImuSweep>>>,
    /// While set, the motion devices (the `imu` and the motion unit: those with acceleration or rate axes) publish
    /// no sample: a motion stream gone quiet (see [`Control::imu_quiet`]).
    quiet: Arc<AtomicBool>,
    /// While set, the motion devices go on publishing a sample each tick, each at its own new time, all with the
    /// values of the tick the hold began (see [`Control::imu_hold`]).
    motion_held: Arc<AtomicBool>,
}

/// A steady roll of the `imu` device about its x axis at `deg_per_s`, from level at `from`, read `hz` times a
/// second: each sample holds until the next one is due, as a board that publishes at that rate gives it. With an
/// `amplitude_deg` the roll turns back at ±that many degrees (a triangle at the same speed), else it goes on. A test
/// aid for a view that has to move smoothly between slow samples (the user, 2026-12-05: the SystemCore IMU "bounces
/// between a few positions" at 4 Hz).
#[derive(Clone, Copy, Debug)]
pub struct ImuSweep {
    pub hz: f64,
    pub deg_per_s: f64,
    pub amplitude_deg: f64,
    pub from: std::time::Instant,
}

impl ImuSweep {
    /// The six `imu` fields (accel x, y, z in m/s², gyro x, y, z in rad/s) of the sample due at `now`: gravity
    /// (+9.81 on z when level) turned by the roll so far, and the roll's rate.
    #[must_use]
    pub fn fields(&self, now: std::time::Instant) -> [f64; 6] {
        let held = (now.duration_since(self.from).as_secs_f64() * self.hz).floor() / self.hz;
        let a = self.amplitude_deg;
        let (deg, rate) = if a > 0.0 {
            // Up from level to +a, down to -a, up again: `s` runs over the four quarter turns.
            let s = (self.deg_per_s * held + a).rem_euclid(4.0 * a);
            if s < 2.0 * a {
                (s - a, self.deg_per_s)
            } else {
                (3.0 * a - s, -self.deg_per_s)
            }
        } else {
            (self.deg_per_s * held, self.deg_per_s)
        };
        let roll = deg.to_radians();
        let g = 9.81;
        [
            0.0,
            g * roll.sin(),
            g * roll.cos(),
            rate.to_radians(),
            0.0,
            0.0,
        ]
    }
}

impl Control {
    /// Turns power switch `device` on or off: its `power.on` says so from the next tick.
    pub fn set_switch(&self, device: &str, on: bool) {
        let mut off = self
            .switched_off
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if on {
            off.remove(device);
        } else {
            off.insert(device.to_owned());
        }
    }

    /// Whether power switch `device` is on.
    pub fn switch(&self, device: &str) -> bool {
        !self
            .switched_off
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .contains(device)
    }

    /// Withdraws the devices (`true`) or lists them again (`false`).
    pub fn hold(&self, hold: bool) {
        self.hold.store(hold, Ordering::SeqCst);
    }

    /// Refuses `describe` on every device (`true`), or answers it again (`false`).
    pub fn refuse_describe(&self, refuse: bool) {
        self.refuse.store(refuse, Ordering::SeqCst);
    }

    /// Queues a change of device `device`'s description. The node applies it on its next tick.
    pub fn change(&self, device: &str, change: Change) {
        if let Ok(mut queue) = self.changes.lock() {
            queue.push((device.to_owned(), change));
        }
    }

    /// Takes device `device` off the node for good: it is withdrawn on the next tick and never listed
    /// again, as on a board whose file has no such device.
    pub fn remove(&self, device: &str) {
        if let Ok(mut removed) = self.removed.lock() {
            removed.insert(device.to_owned());
        }
    }

    /// Makes the `imu` device sweep (see [`ImuSweep`]), or sway again with `None`. From the next tick.
    pub fn imu_sweep(&self, sweep: Option<ImuSweep>) {
        if let Ok(mut held) = self.sweep.lock() {
            *held = sweep;
        }
    }

    /// Stops the motion devices' samples (`true`), as a board whose motion stream pauses, or starts them again.
    pub fn imu_quiet(&self, quiet: bool) {
        self.quiet.store(quiet, Ordering::SeqCst);
    }

    /// Holds the motion devices' values (`true`): they still send a new sample each tick, at its own time, with the
    /// very same values, as a board at rest with a coarse output or a filtered reading does; or lets them move again.
    pub fn imu_hold(&self, hold: bool) {
        self.motion_held.store(hold, Ordering::SeqCst);
    }

    fn sweep(&self) -> Option<ImuSweep> {
        self.sweep.lock().ok().and_then(|held| *held)
    }

    /// Enables an opt-in device from [`OPTIONAL_DEVICES`] (for example `"stats"`, `"cam0"` or `"ring"`).
    /// Listed on the next tick.
    pub fn enable(&self, device: &str) {
        if let Ok(mut enabled) = self.enabled.lock() {
            enabled.insert(device.to_owned());
        }
    }

    fn is_enabled(&self, device: &str) -> bool {
        self.enabled
            .lock()
            .is_ok_and(|enabled| enabled.contains(device))
    }

    fn is_removed(&self, device: &str) -> bool {
        self.removed
            .lock()
            .is_ok_and(|removed| removed.contains(device))
    }

    fn held(&self) -> bool {
        self.hold.load(Ordering::SeqCst)
    }

    fn refused(&self) -> bool {
        self.refuse.load(Ordering::SeqCst)
    }

    fn take_changes(&self) -> Vec<(String, Change)> {
        self.changes
            .lock()
            .map(|mut queue| std::mem::take(&mut *queue))
            .unwrap_or_default()
    }
}

/// One simulated device's description model, which changes with the tests.
#[derive(Debug)]
struct Model {
    spec: &'static Spec,
    device: describe::Device,
    generation: u64,
    /// The health and reason a test gave the device ([`Change::Health`]), in place of its spec's.
    health: Option<(String, String)>,
}

impl Model {
    fn new(spec: &'static Spec) -> Self {
        Self {
            spec,
            device: described(spec),
            generation: 0,
            health: None,
        }
    }
}

/// One listed device: its resource, and the publishers it writes through.
#[derive(Debug)]
struct Listed {
    model: usize,
    resource: Resource,
    /// The values topic, when the device has an item that publishes a value. A device with none (a slot
    /// list, a restart) declares no values topic, as a board does.
    values: Option<Publisher>,
    status: Option<Publisher>,
    description: Publisher,
}

/// The simulated devices of one node. Ticked by the node's own loop.
#[derive(Debug)]
pub struct Devices {
    control: Control,
    models: Vec<Model>,
    listed: Vec<Listed>,
    /// Whether the devices are listed now (not withdrawn by the hold).
    live: bool,
    ticks: u64,
    /// The tick whose values the motion devices send while held ([`Control::imu_hold`]).
    held_tick: Option<u64>,
}

impl Devices {
    /// Lists every device on `orion`'s session, unless the control holds them.
    ///
    /// # Errors
    ///
    /// If the comm core refuses a resource or a topic.
    pub fn declare(orion: &Orion, control: Control) -> Result<Self, String> {
        let mut models: Vec<Model> = DEVICES
            .iter()
            .chain(OPTIONAL_DEVICES.iter())
            .map(Model::new)
            .collect();
        let live = !control.held();
        let listed = if live {
            list(orion, &mut models, &control)?
        } else {
            Vec::new()
        };
        Ok(Self {
            control,
            models,
            listed,
            live,
            ticks: 0,
            held_tick: None,
        })
    }

    /// Applies the changes the tests queued, publishes the values, and withdraws or lists the
    /// devices as the control says.
    pub fn tick(&mut self, orion: &Orion, now: SampleTime) {
        self.ticks += 1;
        for (device, change) in self.control.take_changes() {
            if let Some(index) = self.models.iter().position(|model| model.spec.id == device) {
                self.apply(index, change, now);
            }
        }
        if self.control.held() {
            if self.live {
                for listed in self.listed.drain(..) {
                    let _ = listed.resource.withdraw();
                }
                self.live = false;
            }
            return;
        }
        if !self.live {
            if let Ok(listed) = list(orion, &mut self.models, &self.control) {
                self.listed = listed;
                self.live = true;
            }
            return;
        }
        // A device a test took off the node is withdrawn, and stays so.
        let mut at = 0;
        while at < self.listed.len() {
            if self
                .control
                .is_removed(self.models[self.listed[at].model].spec.id)
            {
                let _ = self.listed.remove(at).resource.withdraw();
            } else {
                at += 1;
            }
        }
        // Any opt-in device newly enabled by a test is listed now.
        for index in 0..self.models.len() {
            let id = self.models[index].spec.id;
            if is_optional(id)
                && self.control.is_enabled(id)
                && !self.control.is_removed(id)
                && !self.listed.iter().any(|l| l.model == index)
                && let Ok(entry) = list_one(orion, index, &mut self.models[index], now)
            {
                self.listed.push(entry);
            }
        }
        let tick = self.ticks;
        let sweep = self
            .control
            .sweep()
            .map(|s| s.fields(std::time::Instant::now()));
        let quiet = self.control.quiet.load(Ordering::SeqCst);
        self.held_tick = if self.control.motion_held.load(Ordering::SeqCst) {
            Some(self.held_tick.unwrap_or(tick))
        } else {
            None
        };
        for listed in &mut self.listed {
            let spec = self.models[listed.model].spec;
            let motion = spec
                .items
                .iter()
                .any(|item| matches!(item.group, Some("accel" | "gyro")));
            if quiet && motion {
                continue;
            }
            let tick = match self.held_tick {
                Some(held) if motion => held,
                _ => tick,
            };
            let sweep = sweep.filter(|_| !(motion && self.held_tick.is_some()));
            // The values topic numbers its fields in the order the items that publish one give them.
            let published = spec.items.iter().filter(|item| item.field.is_some());
            let mut count = 0u16;
            for (field, item) in published.enumerate() {
                let payload = if item.sample == Sample::PowerSwitch {
                    vec![u8::from(self.control.switch(spec.id))]
                } else if let (Some(fields), "imu", Some(axis)) = (sweep, spec.id, item.method) {
                    // The imu's methods 1..=6 are its six axes in field order (`IMU_METHODS`).
                    fields[(axis as usize).saturating_sub(1).min(5)]
                        .to_le_bytes()
                        .to_vec()
                } else {
                    payload(item.sample, tick)
                };
                if let Some(values) = listed.values.as_mut() {
                    let _ = values.publish(FieldId(field as u16), now, &payload);
                }
                count += 1;
            }
            // `live`, the last field: these are real readings.
            if let Some(values) = listed.values.as_mut() {
                let _ = values.publish(FieldId(count), now, &[1]);
            }
            // Provider topics declare `FromNow` at Orion e51e6dcd (provider lib.rs:124); see the module note.
            // The status and the generation are written on every tick until they can declare Latest.
            // Every declared field, `pushes` too: a reader that subscribes after the first write waits for each one.
            let health = self.models[listed.model].health.as_ref();
            if let (Some(status), Some(values)) = (&mut listed.status, status_values(spec, health))
            {
                for (index, text) in values.iter().enumerate() {
                    let _ = status.publish(FieldId(index as u16), now, text.as_bytes());
                }
            }
            let generation = self.models[listed.model].generation;
            let _ = listed
                .description
                .publish(FieldId(0), now, &(generation as i64).to_le_bytes());
        }
    }

    /// Applies one change: the model moves, its generation moves once, and when the device is
    /// listed its generation topic and (for a state) its resource say so.
    fn apply(&mut self, index: usize, change: Change, now: SampleTime) {
        let model = &mut self.models[index];
        let mut state = None;
        if let Change::Health { health, reason } = &change {
            model.health = Some((health.clone(), reason.clone()));
            return;
        }
        match &change {
            Change::State {
                state: word,
                reason,
            } => {
                model.device.state = Some(*word);
                model.device.reason.clone_from(reason);
                state = Some(*word);
            }
            Change::Label(label) => model.device.label.clone_from(label),
            Change::Health { .. } => {}
        }
        model.generation += 1;
        let generation = model.generation;
        if let Some(listed) = self.listed.iter_mut().find(|listed| listed.model == index) {
            let _ = listed
                .description
                .publish(FieldId(0), now, &(generation as i64).to_le_bytes());
            if let Some(word) = state {
                let _ = listed.resource.set_state(resource_state(word));
            }
        }
    }

    /// Where the runs of the devices' actions arrive: the requests of a listed device. One registration
    /// carries the runs of every action this program registered. `None` while no device is listed.
    pub fn requests(&mut self) -> Option<&mut orion::actions::Registration> {
        self.listed
            .iter_mut()
            .find_map(|listed| listed.resource.requests())
    }

    /// What `call describe` on device `device` answers, or why it is refused.
    ///
    /// # Errors
    ///
    /// The refusal's words: the board does not answer `describe`, the device is not listed, or
    /// the device is not running (an off device has no description).
    pub fn describe(&self, device: &str, lease: Option<u64>) -> Result<String, String> {
        if self.control.refused() {
            return Err("this board does not answer describe".to_owned());
        }
        let Some(index) = self.models.iter().position(|model| model.spec.id == device) else {
            return Err("no such device".to_owned());
        };
        if !self.live || !self.listed.iter().any(|listed| listed.model == index) {
            return Err("no such device: it is not listed".to_owned());
        }
        let model = &self.models[index];
        if model.device.state == Some(2) {
            return Err("the device isn't running".to_owned());
        }
        let text = describe::render(&model.device, Some(model.generation), lease);
        if text.len() > REPLY_MAX {
            return Err(format!(
                "the description is {} bytes; the reply carries at most {REPLY_MAX}, and a partial one is never sent",
                text.len()
            ));
        }
        Ok(text)
    }
}

/// The resource state a device's state word shows: running is ready, retrying is failed, off is
/// pending (Lemnos's status says the same).
fn resource_state(state: u8) -> ResourceState {
    match state {
        0 => ResourceState::Ready,
        1 => ResourceState::Failed,
        _ => ResourceState::Pending,
    }
}

/// The device a spec describes, as its model starts.
fn described(spec: &Spec) -> describe::Device {
    describe::Device {
        label: spec.label.to_owned(),
        kind: spec.kind.to_owned(),
        bus: spec.bus.to_owned(),
        address: spec.address,
        location: spec.location.to_owned(),
        state: spec.state,
        reason: spec.reason.to_owned(),
        contracts: spec
            .contract
            .map(|(tag, kind, hash)| describe::Contract {
                tag: tag.to_owned(),
                kind: kind.to_owned(),
                hash,
                methods: spec
                    .methods
                    .iter()
                    .map(|method| describe::Method {
                        id: method.id,
                        name: method.name.to_owned(),
                        params: method
                            .params
                            .iter()
                            .map(|(name, shape)| ((*name).to_owned(), (*shape).to_owned()))
                            .collect(),
                        returns: method.returns.to_owned(),
                        out_buffer: method.out_buffer,
                        job: method.job,
                    })
                    .collect(),
            })
            .into_iter()
            .collect(),
        items: spec.items.iter().map(described_item).collect(),
    }
}

fn described_item(item: &Item) -> describe::Item {
    describe::Item {
        kind: item.item_kind,
        name: item.name.to_owned(),
        unit: item.unit.to_owned(),
        unit_state: item.unit_state,
        exponent: item.exponent,
        min: item.min,
        max: item.max,
        real_min: item.real.map(|(min, _)| min),
        real_max: item.real.map(|(_, max)| max),
        real_step: item.real_step,
        step: item.step,
        warn_low: item.warn_low,
        warn_high: item.warn_high,
        contract: item.method.map(|_| 0),
        method: item.method,
        field: item.field.map(str::to_owned),
        reading: item.reading,
        group: item.group.map(str::to_owned),
    }
}

/// A device's status fields in their declared order (state, health, reason, refusal, pushes); `None` when it
/// has no status topic. `pushes` is `accepted` for a device whose contract takes files (it has `accept`). A
/// health a test gave (`given`) stands in for the spec's.
fn status_values<'a>(spec: &'a Spec, given: Option<&'a (String, String)>) -> Option<[&'a str; 5]> {
    let (health, reason) = spec.status?;
    let (health, reason) = given.map_or((health, reason), |(h, r)| (h.as_str(), r.as_str()));
    let pushes = if spec.methods.iter().any(|method| method.name == "accept") {
        "accepted"
    } else {
        ""
    };
    Some(["ready", health, reason, "0", pushes])
}

/// The payload of one sample at `tick`, in its field's type.
fn payload(sample: Sample, tick: u64) -> Vec<u8> {
    match sample {
        Sample::Float { base, span, period } => {
            let step = (tick % period) as f64 / period as f64;
            (base + span * step).to_le_bytes().to_vec()
        }
        Sample::Switch => vec![u8::from(tick.is_multiple_of(2))],
        Sample::Text(text) => text.as_bytes().to_vec(),
        Sample::Floats(values) => values.iter().flat_map(|v| v.to_le_bytes()).collect(),
        Sample::Bytes(bytes) => bytes.to_vec(),
        Sample::Counter { base, per_tick } => {
            (base + per_tick * tick as f64).to_le_bytes().to_vec()
        }
        Sample::Flag(on) => vec![u8::from(on)],
        // The switch's state is the control's; `tick` publishes it from there.
        Sample::PowerSwitch => vec![1],
        Sample::Wave { base, span, period } => {
            let turn = (tick % period) as f64 / period as f64;
            (base + span * (turn * std::f64::consts::TAU).sin())
                .to_le_bytes()
                .to_vec()
        }
    }
}

fn field_type(kind: Kind) -> FieldType {
    match kind {
        Kind::Float => FieldType::Float,
        Kind::Bool => FieldType::Bool,
        Kind::Text => FieldType::Text,
        Kind::FloatArray => FieldType::FloatArray,
        Kind::Bytes => FieldType::Bytes,
    }
}

fn is_optional(id: &str) -> bool {
    OPTIONAL_DEVICES.iter().any(|spec| spec.id == id)
}

/// Lists every active device, and each listing is an appearance: its generation moves once.
fn list(orion: &Orion, models: &mut [Model], control: &Control) -> Result<Vec<Listed>, String> {
    let now = SampleTime::from_nanos(1);
    let mut listed = Vec::new();
    for (index, model) in models.iter_mut().enumerate() {
        let id = model.spec.id;
        if control.is_removed(id) || (is_optional(id) && !control.is_enabled(id)) {
            continue;
        }
        listed.push(list_one(orion, index, model, now)?);
    }
    Ok(listed)
}

fn list_one(
    orion: &Orion,
    index: usize,
    model: &mut Model,
    now: SampleTime,
) -> Result<Listed, String> {
    let provider = orion.provider();
    model.generation += 1;
    let spec = model.spec;
    let builder: Describing = provider
        .resource(&format!("lemnos.{}", spec.id), DEVICE_KIND)
        .map_err(|error| error.to_string())?;
    let fields: Vec<Field<'_>> = spec
        .items
        .iter()
        .filter_map(|item| {
            item.field.map(|field| Field {
                name: field,
                ty: field_type(item.kind),
                unit: item.unit,
                type_name: "",
            })
        })
        .collect();
    // The values topic's last field says its values are real readings (READINGS-AGREE):
    // board: Lemnos 6716ee04 service/orion/src/publish.rs:1774
    // It is true with every write here, as on a bridge that has read the device.
    let mut fields = fields;
    if !fields.is_empty() {
        fields.push(Field {
            name: LIVE_FIELD,
            ty: FieldType::Bool,
            unit: "",
            type_name: "",
        });
    }
    let mut builder = builder;
    let values = if fields.is_empty() {
        None
    } else {
        Some(
            builder
                .topic("values", &fields, HISTORY, MAX_PAYLOAD)
                .map_err(|error| error.to_string())?,
        )
    };
    let generation_field = [Field {
        name: "generation",
        ty: FieldType::Int,
        unit: "",
        type_name: "",
    }];
    let mut description = builder
        .topic(DESCRIPTION_TOPIC, &generation_field, 1, 8)
        .map_err(|error| error.to_string())?;
    description
        .publish(FieldId(0), now, &(model.generation as i64).to_le_bytes())
        .map_err(|error| error.to_string())?;
    let status = match status_values(spec, None) {
        Some(values) => {
            // The pin's status fields (Lemnos 6716ee04 service/orion/src/publish.rs:318-323): `refusal` is
            // the refusal kind in decimal, 0 for none, which a running device says; `pushes` is empty for a
            // device that takes no files and `accepted` for one the bridge has a place for (the slots
            // device, whose contract has `accept`: Lemnos engine/wire/src/text.rs, `takes_files`).
            let status_fields = [
                text_field("state"),
                text_field("health"),
                text_field("reason"),
                text_field("refusal"),
                text_field("pushes"),
            ];
            let mut status = builder
                .topic("status", &status_fields, 1, 256)
                .map_err(|error| error.to_string())?;
            for (index, text) in values.iter().enumerate() {
                status
                    .publish(FieldId(index as u16), now, text.as_bytes())
                    .map_err(|error| error.to_string())?;
            }
            Some(status)
        }
        None => None,
    };
    // The device's actions are declared on its resource, as the bridge declares them: `set`, `call`
    // and `power`, each `lemnos.<device>.<verb>` on `Target::Resource("lemnos.<device>")`.
    for (verb, description) in crate::bridge::VERBS {
        builder
            .action(verb, description, crate::bridge::policy())
            .map_err(|error| error.to_string())?;
    }
    let resource = builder
        .publish(resource_state(spec.state.unwrap_or(0)))
        .map_err(|error| error.to_string())?;
    Ok(Listed {
        model: index,
        resource,
        values,
        status,
        description,
    })
}

fn text_field(name: &'static str) -> Field<'static> {
    Field {
        name,
        ty: FieldType::Text,
        unit: "",
        type_name: "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_healthy_devices_are_the_running_ones_with_an_ok_or_no_status() {
        let healthy = healthy_devices();
        for spec in DEVICES {
            let expected = spec.state == Some(0) && matches!(spec.status, None | Some(("ok", _)));
            assert_eq!(healthy.contains(&spec.id), expected, "{}", spec.id);
        }
        // The demo's degraded, off and unknown devices are left out; the slots and reboot devices stay.
        for id in ["gauge1", "off0", "bare0"] {
            assert!(!healthy.contains(&id), "{id}");
        }
        for id in ["slots", "reboot"] {
            assert!(healthy.contains(&id), "{id}");
        }
    }

    #[test]
    fn every_device_has_a_unique_id_and_every_item_method_is_one_of_its_methods() {
        let mut ids: Vec<&str> = DEVICES.iter().map(|spec| spec.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), DEVICES.len());
        for spec in DEVICES {
            for item in spec.items {
                if let Some(method) = item.method {
                    assert!(
                        spec.methods.iter().any(|m| m.id == method),
                        "{} item {} names method {method}, which the device does not have",
                        spec.id,
                        item.name
                    );
                }
            }
        }
    }

    #[test]
    fn the_modelled_description_renders_and_the_off_device_has_its_reason() {
        let vane = described(&DEVICES[0]);
        let text = describe::render(&vane, Some(1), None);
        assert!(
            text.starts_with("describe 1\ndevice generation=1 label=\"Wind vane\""),
            "{text}"
        );
        let off = described(&DEVICES[3]);
        assert_eq!(off.reason, "disabled by its board file");
        assert_eq!(off.state, Some(2));
    }

    #[test]
    fn a_switch_is_one_byte_a_number_eight_and_three_floats_twenty_four() {
        assert_eq!(payload(Sample::Switch, 2).len(), 1);
        assert_eq!(
            payload(
                Sample::Float {
                    base: 1.0,
                    span: 0.0,
                    period: 1
                },
                2
            )
            .len(),
            8
        );
        assert_eq!(payload(Sample::Floats([0.1, 0.2, 0.3]), 0).len(), 24);
    }
}
