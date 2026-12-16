//! A simulated Styx on the simulated node: its own Orion program beside the node logic, as
//! `styx-orion-bridge` is beside lemnosd on a board. It offers what Atlas reads from Styx, in
//! Styx's own shapes (Styx 89fea20d, `crates/out/orion/src/control/wire.rs` and
//! `crates/out/service/src/control.rs`):
//!
//! - topic `styx.cameras`: `generation`, `count`, `cameras_json` (the cameras as `styx.list`
//!   gives them), published again when a camera changes;
//! - node actions `styx.list`, `styx.modes`, `styx.controls`, `styx.set_control`,
//!   `styx.set_preview`, JSON in and out;
//! - each camera's preview topic (`preview_topic`, field `preview`): an SPV1 version 2 header
//!   (64 bytes, the capture time on the wall clock at 56..64) and a JPEG.
//!
//! Two cameras: `lemnos:cam0` has a processed stream, so it takes `rotation` (0|90|180|270, a
//! quarter turn swaps width and height) and `colour` (colour|mono), and its preview shows them;
//! `lemnos:cam1` has none, and refuses both as Styx does ("has no processed stream (isp is not
//! set)"). `lemnos:cam0` also lists white balance and tone as Raze #2's Styx does (2026-12-05): a
//! `colour_temperature` set by hand turns `awb` off, `awb` on (or the temperature `auto`) gives it back;
//! `red_gain`/`blue_gain` are milli; `brightness`, `saturation` and `contrast` are text that Styx marks
//! `auto: true`; the listing carries the gains and temperature in force (`wb_gains`, `colour_temperature`).
//! A gain set by hand turning `awb` off is assumed, as a temperature does; it is not yet seen on a board. Setting `exposure` or `gain` turns
//! `ae` off. A refusal ends the run as Styx ends it: the outcome and code of Styx's
//! `map_control_error`, and the service's words after "control socket: ".
//!
//! It is a test aid for the app's camera pages; nothing here stands for a board's behaviour
//! beyond these shapes.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use orion::actions::{ActionDecl, Outcome, Registration, Request};
use orion::fields;
use orion::topics::{FieldId, OnSubscribe, Publisher, SampleTime, TopicDecl};
use orion::{Address, Orion};
use serde_json::{Value, json};

/// The cameras claimed for an add-on, by id, and the add-on's name: only it may change that camera (Styx
/// `crates/out/service/src/claims.rs`), and the camera's `claimed_by` names it.
pub type Claims = Arc<Mutex<BTreeMap<String, String>>>;

/// Each camera's label, by id: Styx's `label = "..."` on a camera, given as `label` in its listing (Styx
/// 5a353b93), as a board's replay camera says what it replays; and, for a replay, its frames per pass
/// (`replay_frames`, listed only for a replay).
pub type Labels = Arc<Mutex<BTreeMap<String, (String, Option<u64>)>>>;

/// The program name the simulated Styx connects as (a board's is `styx-orion-bridge`).
pub const PROGRAM: &str = "styx-orion-bridge";
/// The node actions it registers.
pub const ACTIONS: [&str; 5] = [
    "styx.list",
    "styx.modes",
    "styx.controls",
    "styx.set_control",
    "styx.set_preview",
];
/// The topic of the camera listing.
pub const CAMERAS_TOPIC: &str = "styx.cameras";

/// Styx's action status codes (`wire.rs`, `mod code`).
mod code {
    pub const NOT_FOUND: u32 = 1;
    pub const RANGE: u32 = 2;
    pub const INVALID: u32 = 4;
    pub const SERVICE: u32 = 8;
}

/// How often the loop wakes when nothing is asked.
const TICK: Duration = Duration::from_millis(20);
/// The preview rate when none was set: Styx's default (15 fps).
const PREVIEW_FPS_MILLI: u32 = 15_000;
/// The SPV1 header: version 2, 64 bytes (Styx `crates/tools/preview/src/header.rs`).
const HEADER_LEN: usize = 64;

/// The board's `CLOCK_MONOTONIC` now, in ns: the clock of a Styx frame's capture time (SPV1 bytes 16..24), and of
/// Eidos's `frame_json.timestamp_ns`, which names the frame it read.
#[must_use]
pub fn monotonic_ns() -> u64 {
    let now = rustix::time::clock_gettime(rustix::time::ClockId::Monotonic);
    u64::try_from(now.tv_sec).unwrap_or(0) * 1_000_000_000 + u64::try_from(now.tv_nsec).unwrap_or(0)
}

/// One frame period of a camera delivering `fps_milli`, in ns.
#[must_use]
pub fn frame_period_ns(fps_milli: u32) -> u64 {
    1_000_000_000_000 / u64::from(fps_milli.max(1))
}

/// The capture time of the simulated camera frame that `monotonic_ns` falls in: frames are captured on a grid of
/// one frame period, so a simulated reader of the same camera (the simulated helios-api's calibration session)
/// names the same frames the previews carry.
#[must_use]
pub fn frame_time_ns(monotonic_ns: u64, fps_milli: u32) -> u64 {
    let period = frame_period_ns(fps_milli);
    monotonic_ns / period * period
}

/// The simulated `lemnos:cam0`'s picture as its preview carries it upright and in colour: the JPEG and its size.
#[must_use]
pub fn cam0_picture() -> (&'static [u8], u32, u32) {
    (CAM0[0], 160, 120)
}

/// The simulated `lemnos:cam0`'s preview rate when none was set, in milli-fps.
pub const CAM0_FPS_MILLI: u32 = PREVIEW_FPS_MILLI;

/// What the simulated AWB settles on: its temperature, and the red and blue gains there (thousandths of green's).
const AWB_KELVIN: u32 = 4_600;
const AWB_GAINS: (u32, u32) = (1_650, 2_010);

/// Exposure as Raze #2's Styx lists it for cam0 (2026-12-09): the sensor's whole `range`, and the `effective`
/// span its current mode allows. At 120 fps the sensor takes at most the frame length less ~25 lines (890 lines,
/// ~8.1 ms); a longer exposure needs a longer frame. On Raze #2 one over `effective` hung the camera; the
/// simulated one refuses it with the reason, as the board is to once Styx and Lemnos have fixed that.
const EXPOSURE_RANGE_US: (u32, u32) = (9, 476_067);
const EXPOSURE_EFFECTIVE_MAX_US: u32 = 8_099;
/// How long Styx's control thread waits for the camera before it gives up ("the camera did not answer").
pub const CONTROL_WAIT: Duration = Duration::from_secs(2);

/// A fault the simulated Styx shows, so the app's pages are tested against a board that fails.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Fault {
    /// None: every run answers at once.
    #[default]
    None,
    /// Every control set is refused, with a reason.
    Refuse,
    /// Every run answers this late.
    Slow(Duration),
    /// The camera does not answer, as Raze #2's cam0 after 2026-12-09 03:53:02Z: a control set waits
    /// [`CONTROL_WAIT`] and fails "the camera did not answer", and its frames stop.
    Silent,
    /// The previews stop (no frame advances); controls still answer.
    StreamStop,
}

impl Fault {
    /// `none`, `refuse`, `slow:<ms>`, `silent` or `stream_stop`.
    #[must_use]
    pub fn parse(words: &str) -> Option<Self> {
        match words {
            "none" => Some(Self::None),
            "refuse" => Some(Self::Refuse),
            "silent" => Some(Self::Silent),
            "stream_stop" => Some(Self::StreamStop),
            _ => words
                .strip_prefix("slow:")
                .and_then(|ms| ms.parse::<u64>().ok())
                .map(|ms| Self::Slow(Duration::from_millis(ms))),
        }
    }

    /// Whether frames stop under it.
    const fn stops_frames(self) -> bool {
        matches!(self, Self::Silent | Self::StreamStop)
    }
}

/// The device control the simulated cameras list, by its V4L2 id (horizontal flip).
const FLIP_ID: u32 = 0x0098_0914;

const CAM0: [&[u8]; 4] = [
    include_bytes!("../assets/styx-cam0-0.jpg"),
    include_bytes!("../assets/styx-cam0-90.jpg"),
    include_bytes!("../assets/styx-cam0-180.jpg"),
    include_bytes!("../assets/styx-cam0-270.jpg"),
];
const CAM0_MONO: [&[u8]; 4] = [
    include_bytes!("../assets/styx-cam0-0-mono.jpg"),
    include_bytes!("../assets/styx-cam0-90-mono.jpg"),
    include_bytes!("../assets/styx-cam0-180-mono.jpg"),
    include_bytes!("../assets/styx-cam0-270-mono.jpg"),
];
const CAM1: &[u8] = include_bytes!("../assets/styx-cam1.jpg");

/// One simulated camera's state.
#[derive(Clone, Debug)]
struct Camera {
    id: &'static str,
    preview_topic: &'static str,
    /// Whether it has a processed stream (an `isp` in its config).
    isp: bool,
    rotation: u32,
    mono: bool,
    exposure_us: u32,
    gain_milli: u32,
    ae: bool,
    /// White balance on the processed stream, as Raze #2's Styx holds it (2026-12-05): `awb` on, or a
    /// `colour_temperature` set by hand, which turns `awb` off; `awb` on again makes the temperature auto.
    awb: bool,
    colour_temperature_k: Option<u32>,
    /// Red and blue gains set by hand, in thousandths of green's (`red_gain`, `blue_gain` manual); setting one
    /// turns `awb` off, `awb` on makes them auto again.
    red_milli: Option<u32>,
    blue_milli: Option<u32>,
    /// `brightness` in hundredths: a text value `-1..1` (`"0.40"`), as Raze #2's Styx lists it.
    brightness_centi: i32,
    /// `saturation` and `contrast` in hundredths: text values `0..4`.
    saturation_centi: i32,
    contrast_centi: i32,
    flip: i64,
    /// Mains flicker avoidance: `off`, `50`, `60` or `auto`, as Raze #2's Styx takes it ("flicker takes off, 50,
    /// 60 or auto"); it lists `off` as the flag false.
    flicker: &'static str,
    fps_milli: u32,
    max_width: u32,
    quality: u8,
    /// Controls changed: moves with each change, as Styx's `controls_seq`.
    controls_seq: u64,
    sequence: u64,
}

impl Camera {
    const fn new(id: &'static str, preview_topic: &'static str, isp: bool) -> Self {
        Self {
            id,
            preview_topic,
            isp,
            rotation: 0,
            mono: false,
            exposure_us: 7_500,
            gain_milli: 1_000,
            ae: true,
            awb: true,
            colour_temperature_k: None,
            red_milli: None,
            blue_milli: None,
            brightness_centi: 0,
            saturation_centi: 100,
            contrast_centi: 100,
            flip: 0,
            flicker: "off",
            fps_milli: PREVIEW_FPS_MILLI,
            max_width: 640,
            quality: 80,
            controls_seq: 1,
            sequence: 0,
        }
    }

    /// The temperature in force: the one set, else what the simulated AWB settles on (4600 K).
    fn temperature_in_force(&self) -> u32 {
        self.colour_temperature_k.unwrap_or(AWB_KELVIN)
    }

    /// The red and blue gains in force (`wb_gains`): the ones set, else the temperature's.
    fn gains_in_force(&self) -> (u32, u32) {
        let k = f64::from(self.temperature_in_force());
        let red = (f64::from(AWB_GAINS.0) * k / f64::from(AWB_KELVIN)).round() as u32;
        let blue = (f64::from(AWB_GAINS.1) * f64::from(AWB_KELVIN) / k).round() as u32;
        (
            self.red_milli.unwrap_or(red.clamp(250, 8_000)),
            self.blue_milli.unwrap_or(blue.clamp(250, 8_000)),
        )
    }

    /// The JPEG it shows now, and its size.
    fn picture(&self) -> (&'static [u8], u32, u32) {
        if !self.isp {
            return (CAM1, 160, 120);
        }
        let turn = (self.rotation / 90) as usize % 4;
        let jpeg = if self.mono {
            CAM0_MONO[turn]
        } else {
            CAM0[turn]
        };
        if turn % 2 == 1 {
            (jpeg, 120, 160)
        } else {
            (jpeg, 160, 120)
        }
    }

    /// The camera as `styx.list` and `styx.cameras` give it (`CameraSummary`).
    fn summary(&self) -> Value {
        let (_, width, height) = self.picture();
        let isp = self.isp.then(|| format!("rotation={}", self.rotation));
        let fps = f64::from(self.fps_milli) / 1000.0;
        json!({
            "id": self.id,
            "resource": format!("styx.{}", self.id),
            "state": "streaming",
            "owner": null,
            "health": "ok",
            "socket": format!("/run/styx/{}.sock", self.id.replace(':', "-")),
            "isp0_socket": self.isp.then(|| format!("/run/styx/{}-isp0.sock", self.id.replace(':', "-"))),
            "isp1_socket": null,
            "frames": self.sequence,
            "last_id": self.sequence,
            "controls_seq": self.controls_seq,
            "requested_milli": 60_000,
            "achieved_milli": 60_000,
            "measured_milli": 59_900,
            "mode_asked": "1280x800",
            "switches": 0,
            "isp": isp,
            "isp_out0": self.isp.then(|| format!("NV12 {width}x{height}")),
            "isp_out1": null,
            "isp_changes": 0,
            "isp_3a": self.isp.then_some("on"),
            "ae_state": if self.ae { "converged" } else { "off" },
            "wb_gains": self.isp.then(|| {
                let (red, blue) = self.gains_in_force();
                json!([red, blue])
            }),
            "colour_temperature": self.isp.then(|| self.temperature_in_force()),
            "flicker": null,
            "gain_requested": self.gain_milli,
            "gain_applied": self.gain_milli,
            "preview_topic": self.preview_topic,
            "preview_viewers": 0,
            "preview_encode_us": 900,
            "preview_bytes_per_sec": 40_000,
            "preview_mbps": 0.32,
            "preview_avg_frame_bytes": 2_600,
            "preview_achieved_fps": fps,
            "last_error": null,
            "recording": false,
        })
    }

    /// The camera's controls as `styx.controls` gives them (`ControlsReply`).
    fn controls(&self) -> Value {
        let mut standard = vec![
            json!({
                "name": "exposure",
                "value": {"kind": "manual", "value": self.exposure_us},
                "unit": "us",
                "range": {"kind": "range", "min": EXPOSURE_RANGE_US.0, "max": EXPOSURE_RANGE_US.1},
                "range_text": format!("{}..{}", EXPOSURE_RANGE_US.0, EXPOSURE_RANGE_US.1),
                "step": null,
                "default": {"kind": "manual", "value": 7_500},
                "effective": [EXPOSURE_RANGE_US.0, EXPOSURE_EFFECTIVE_MAX_US],
                "auto": self.ae,
                "access": "read_write",
            }),
            json!({
                "name": "gain",
                "value": {"kind": "manual", "value": self.gain_milli},
                "unit": "milli",
                "range": {"kind": "range", "min": 1_000, "max": 16_000},
                "step": 1,
                "default": {"kind": "manual", "value": 1_000},
                "effective": null,
                "auto": self.ae,
                "access": "read_write",
            }),
            json!({
                "name": "ae",
                "value": {"kind": "flag", "value": self.ae},
                "unit": null,
                "range": {"kind": "flag"},
                "step": null,
                "default": {"kind": "flag", "value": true},
                "effective": null,
                "auto": null,
                "access": "read_write",
            }),
        ];
        // The processed stream's own controls, listed only where there is one
        // (`processed_lines`): menus, the value in force.
        if self.isp {
            standard.push(json!({
                "name": "rotation",
                "value": {"kind": "manual", "value": self.rotation},
                "unit": "deg",
                "range": null,
                "range_text": "0|90|180|270",
                "step": null,
                "default": {"kind": "manual", "value": 0},
                "effective": null,
                "auto": false,
                "access": "read_write",
            }));
            standard.push(json!({
                "name": "colour",
                "value": {"kind": "text", "value": if self.mono { "mono" } else { "colour" }},
                "unit": null,
                "range": null,
                "range_text": "colour|mono",
                "step": null,
                "default": {"kind": "text", "value": "colour"},
                "effective": null,
                "auto": false,
                "access": "read_write",
            }));
            // White balance and brightness in the shapes Raze #2's Styx gives them (2026-12-05), its `auto: true`
            // on the text-valued brightness included.
            standard.push(json!({
                "name": "awb",
                "value": {"kind": "flag", "value": self.awb},
                "unit": null,
                "range": {"kind": "flag"},
                "range_text": "flag",
                "step": null,
                "default": {"kind": "flag", "value": true},
                "effective": null,
                "auto": false,
                "access": "read_write",
            }));
            standard.push(json!({
                "name": "colour_temperature",
                "value": match self.colour_temperature_k {
                    Some(k) => json!({"kind": "manual", "value": k}),
                    None => json!({"kind": "auto"}),
                },
                "unit": "K",
                "range": {"kind": "range", "min": 1_000, "max": 20_000},
                "range_text": "1000..20000",
                "step": 50,
                "default": {"kind": "auto"},
                "effective": [1_000, 20_000],
                "auto": true,
                "access": "read_write",
            }));
            standard.push(json!({
                "name": "brightness",
                "value": {"kind": "text", "value": format!("{:.2}", f64::from(self.brightness_centi) / 100.0)},
                "unit": null,
                "range": null,
                "range_text": "-1..1",
                "step": null,
                "default": {"kind": "text", "value": "0.00"},
                "effective": null,
                "auto": true,
                "access": "read_write",
            }));
            // Listed as Raze #2's Styx lists it: `off` as the flag false, its choices only in `range_text`.
            standard.push(json!({
                "name": "flicker",
                "value": match self.flicker {
                    "off" => json!({"kind": "flag", "value": false}),
                    "auto" => json!({"kind": "auto"}),
                    hz => json!({"kind": "text", "value": hz}),
                },
                "unit": null,
                "range": null,
                "range_text": "off|50|60|auto",
                "step": null,
                "default": {"kind": "flag", "value": false},
                "effective": null,
                "auto": true,
                "access": "read_write",
            }));
            for (name, held) in [("red_gain", self.red_milli), ("blue_gain", self.blue_milli)] {
                standard.push(json!({
                    "name": name,
                    "value": match held {
                        Some(milli) => json!({"kind": "manual", "value": milli}),
                        None => json!({"kind": "auto"}),
                    },
                    "unit": "milli",
                    "range": {"kind": "range", "min": 250, "max": 8_000},
                    "range_text": "250..8000",
                    "step": 10,
                    "default": {"kind": "auto"},
                    "effective": [250, 8_000],
                    "auto": true,
                    "access": "read_write",
                }));
            }
            for (name, centi) in [
                ("saturation", self.saturation_centi),
                ("contrast", self.contrast_centi),
            ] {
                standard.push(json!({
                    "name": name,
                    "value": {"kind": "text", "value": format!("{:.2}", f64::from(centi) / 100.0)},
                    "unit": null,
                    "range": {"kind": "range", "min": 0, "max": 4},
                    "range_text": "0..4",
                    "step": null,
                    "default": {"kind": "text", "value": "1.00"},
                    "effective": null,
                    "auto": true,
                    "access": "read_write",
                }));
            }
        }
        json!({
            "seq": self.controls_seq,
            "standard": standard,
            "device": [{
                "id": FLIP_ID,
                "name": "Horizontal Flip",
                "kind": "boolean",
                "access": "read_write",
                "min": 0, "max": 1, "step": 1, "default": 0,
                "effective": null,
                "value": self.flip,
                "real_min": null, "real_max": null, "real_default": null, "real_value": null,
                "standard": null,
                "menu": [],
            }],
        })
    }

    /// The preview settings as `styx.set_preview` answers them.
    fn preview(&self) -> Value {
        json!({
            "topic": self.preview_topic,
            "fps_milli": self.fps_milli,
            "max_width": self.max_width,
            "quality": self.quality,
        })
    }
}

/// How a run ends: Styx's outcome, code and words.
type Refusal = (Outcome, u32, String);

/// A refusal from the service, as Styx's control client words it (`Error::from_service`) and
/// its bridge ends the run (`map_control_error`).
fn service(outcome: Outcome, code: u32, why: impl std::fmt::Display) -> Refusal {
    (outcome, code, format!("control socket: {why}"))
}

/// A malformed request, as Styx's bridge refuses one before it reaches the service.
fn invalid(why: impl std::fmt::Display) -> Refusal {
    (
        Outcome::Rejected,
        code::INVALID,
        format!("invalid arguments: {why}"),
    )
}

/// The simulated Styx's state, shared by its runs and its previews.
#[derive(Debug)]
struct Styx {
    cameras: Vec<Camera>,
    claims: Claims,
    labels: Labels,
}

impl Styx {
    fn new(claims: Claims) -> Self {
        Self {
            claims,
            labels: Labels::default(),
            // Preview topics named as Styx names them by default, `styx.<camera id>.preview` (Styx
            // crates/out/service/src/config.rs:581), as a real board publishes them (Raze #2 on
            // helios-raze dev.1129: `styx.lemnos:cam0-sensor.preview`).
            cameras: vec![
                Camera::new("lemnos:cam0", "styx.lemnos:cam0.preview", true),
                Camera::new("lemnos:cam1", "styx.lemnos:cam1.preview", false),
            ],
        }
    }

    fn camera(&mut self, args: &Value) -> Result<&mut Camera, Refusal> {
        let id = args.get("camera").and_then(Value::as_str).unwrap_or("");
        self.cameras
            .iter_mut()
            .find(|camera| camera.id == id)
            .ok_or_else(|| {
                service(
                    Outcome::Rejected,
                    code::NOT_FOUND,
                    format!("no camera {id}"),
                )
            })
    }

    fn claimed_by(&self, camera: &str) -> Option<String> {
        self.claims
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(camera)
            .cloned()
    }

    fn listing(&self) -> Value {
        let mut listing: Vec<Value> = self.cameras.iter().map(Camera::summary).collect();
        let labels = self
            .labels
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        for camera in &mut listing {
            let id = camera["id"].as_str().unwrap_or("").to_owned();
            camera["claimed_by"] = json!(self.claimed_by(&id));
            if let Some((label, replay_frames)) = labels.get(&id) {
                camera["label"] = json!(label);
                if let Some(frames) = replay_frames {
                    camera["replay_frames"] = json!(frames);
                }
            }
        }
        Value::Array(listing)
    }

    /// Answers one run: its output, or how it was refused.
    fn answer(&mut self, name: &str, args: &[u8]) -> Result<Value, Refusal> {
        let args: Value = if args.is_empty() {
            json!({})
        } else {
            serde_json::from_slice(args).map_err(invalid)?
        };
        match name {
            "styx.list" => Ok(json!({"cameras": self.listing(), "copies": []})),
            "styx.modes" => {
                self.camera(&args)?;
                Ok(json!({
                    "modes": [{"index": 0, "width": 1280, "height": 800, "max_fps_milli": 120_000, "bits": 10, "format": "RG10", "current": true}],
                    "ranges": [],
                }))
            }
            "styx.controls" => Ok(self.camera(&args)?.controls()),
            "styx.set_control" => {
                if let Some(by) = self.claimed_by(args["camera"].as_str().unwrap_or("")) {
                    return Err(service(
                        Outcome::Rejected,
                        code::SERVICE,
                        format!("claimed by {by}"),
                    ));
                }
                let camera = self.camera(&args)?;
                set_control(camera, &args)?;
                camera.controls_seq += 1;
                Ok(json!({"ok": true}))
            }
            "styx.set_preview" => {
                let camera = self.camera(&args)?;
                set_preview(camera, &args)?;
                Ok(camera.preview())
            }
            _ => Err((
                Outcome::Rejected,
                code::NOT_FOUND,
                format!("no action {name}"),
            )),
        }
    }
}

/// A control's value as `set` takes it: `{"kind", "value"}` or bare; a bool is `on`/`off`, a
/// number its decimal text, `auto` the word (Styx `ValueWire::text`).
fn value_text(value: &Value) -> Option<String> {
    let value = match value.get("kind").and_then(Value::as_str) {
        Some("auto") => return Some("auto".into()),
        Some(_) => value.get("value")?,
        None => value,
    };
    match value {
        Value::Bool(b) => Some(if *b { "on" } else { "off" }.into()),
        Value::Number(n) => Some(n.to_string()),
        Value::String(s) => Some(s.clone()),
        _ => None,
    }
}

/// `styx.set_control`, by name (`{camera, name, value}`), by device id (`{camera, id, value}`), or
/// tagged (`{camera, kind: named|device, ...}`).
fn set_control(camera: &mut Camera, args: &Value) -> Result<(), Refusal> {
    let value = args
        .get("value")
        .ok_or_else(|| invalid("missing field `value`"))?;
    let text =
        value_text(value).ok_or_else(|| invalid("the value is not a bool, number or text"))?;
    if let Some(id) = args.get("id").and_then(Value::as_u64) {
        if id != u64::from(FLIP_ID) {
            return Err(service(
                Outcome::Rejected,
                code::NOT_FOUND,
                format!("the camera has no device control {id:#x}"),
            ));
        }
        let flip = text
            .parse::<i64>()
            .ok()
            .or(match text.as_str() {
                "on" => Some(1),
                "off" => Some(0),
                _ => None,
            })
            .ok_or_else(|| invalid(format!("device control {id}: {text:?} is not a number")))?;
        if !(0..=1).contains(&flip) {
            return Err(service(
                Outcome::Rejected,
                code::RANGE,
                format!("OutOfRange {flip} (0..=1)"),
            ));
        }
        camera.flip = flip;
        return Ok(());
    }
    let name = args
        .get("name")
        .and_then(Value::as_str)
        .ok_or_else(|| invalid("neither `name` nor `id`"))?;
    let no_processed = || {
        service(
            Outcome::Failed,
            code::SERVICE,
            format!(
                "camera {} has no processed stream (isp is not set)",
                camera.id
            ),
        )
    };
    let number = |range: std::ops::RangeInclusive<u32>| {
        let n = text.parse::<u32>().map_err(|_| {
            service(
                Outcome::Rejected,
                code::INVALID,
                "the value is the wrong kind",
            )
        })?;
        if range.contains(&n) {
            Ok(n)
        } else {
            Err(service(
                Outcome::Rejected,
                code::RANGE,
                format!("OutOfRange {n} ({}..={})", range.start(), range.end()),
            ))
        }
    };
    match name {
        "rotation" => {
            if !camera.isp {
                return Err(no_processed());
            }
            camera.rotation = match text.as_str() {
                "0" => 0,
                "90" => 90,
                "180" => 180,
                "270" => 270,
                _ => {
                    return Err(service(
                        Outcome::Failed,
                        code::SERVICE,
                        format!("rotation={text} is not 0, 90, 180 or 270"),
                    ));
                }
            };
        }
        "colour" => {
            if !camera.isp {
                return Err(no_processed());
            }
            camera.mono = match text.as_str() {
                "colour" | "color" => false,
                "mono" => true,
                _ => {
                    return Err(service(
                        Outcome::Failed,
                        code::SERVICE,
                        "colour takes colour or mono",
                    ));
                }
            };
        }
        "awb" | "colour_temperature" | "red_gain" | "blue_gain" | "brightness" | "saturation"
        | "contrast"
            if !camera.isp =>
        {
            return Err(no_processed());
        }
        "awb" => {
            camera.awb = match text.as_str() {
                "on" => true,
                "off" => false,
                _ => {
                    return Err(service(
                        Outcome::Rejected,
                        code::INVALID,
                        "the value is the wrong kind",
                    ));
                }
            };
            if camera.awb {
                camera.colour_temperature_k = None;
                camera.red_milli = None;
                camera.blue_milli = None;
            }
        }
        "colour_temperature" => {
            if text == "auto" {
                camera.colour_temperature_k = None;
                camera.awb = true;
            } else {
                camera.colour_temperature_k = Some(number(1_000..=20_000)?);
                camera.red_milli = None;
                camera.blue_milli = None;
                camera.awb = false;
            }
        }
        "red_gain" | "blue_gain" => {
            let milli = number(250..=8_000)?;
            // The other gain stays where it is in force.
            let (red, blue) = camera.gains_in_force();
            camera.red_milli = Some(if name == "red_gain" { milli } else { red });
            camera.blue_milli = Some(if name == "blue_gain" { milli } else { blue });
            camera.awb = false;
        }
        "saturation" | "contrast" => {
            let centi = text
                .parse::<f64>()
                .ok()
                .filter(|v| (0.0..=4.0).contains(v))
                .ok_or_else(|| {
                    service(
                        Outcome::Rejected,
                        code::INVALID,
                        "the value is the wrong kind",
                    )
                })?;
            let centi = (centi * 100.0).round() as i32;
            if name == "saturation" {
                camera.saturation_centi = centi;
            } else {
                camera.contrast_centi = centi;
            }
        }
        "brightness" => {
            // A number -1..1, sent as a float or its text. Raze #2's Styx never answers `auto` here; this one
            // refuses it.
            let centi = text
                .parse::<f64>()
                .ok()
                .filter(|v| (-1.0..=1.0).contains(v))
                .ok_or_else(|| {
                    service(
                        Outcome::Rejected,
                        code::INVALID,
                        "the value is the wrong kind",
                    )
                })?;
            camera.brightness_centi = (centi * 100.0).round() as i32;
        }
        "exposure" => {
            let us = number(EXPOSURE_RANGE_US.0..=EXPOSURE_RANGE_US.1)?;
            if us > EXPOSURE_EFFECTIVE_MAX_US {
                return Err(service(
                    Outcome::Rejected,
                    code::RANGE,
                    format!(
                        "exposure {us} us is over this mode's {EXPOSURE_EFFECTIVE_MAX_US} us (a longer one needs a lower frame rate)"
                    ),
                ));
            }
            camera.exposure_us = us;
            camera.ae = false;
        }
        "flicker" => {
            if !camera.isp {
                return Err(no_processed());
            }
            camera.flicker = match text.as_str() {
                "off" => "off",
                "50" => "50",
                "60" => "60",
                "auto" => "auto",
                _ => {
                    return Err(service(
                        Outcome::Rejected,
                        code::INVALID,
                        "flicker takes off, 50, 60 or auto",
                    ));
                }
            };
        }
        "gain" => {
            camera.gain_milli = number(1_000..=16_000)?;
            camera.ae = false;
        }
        "ae" => {
            camera.ae = match text.as_str() {
                "on" | "auto" => true,
                "off" => false,
                _ => {
                    return Err(service(
                        Outcome::Rejected,
                        code::INVALID,
                        "the value is the wrong kind",
                    ));
                }
            };
        }
        other => {
            return Err(service(
                Outcome::Rejected,
                code::INVALID,
                format!("no control named {other}"),
            ));
        }
    }
    Ok(())
}

/// `styx.set_preview`: the fields given change, the rest stay.
fn set_preview(camera: &mut Camera, args: &Value) -> Result<(), Refusal> {
    let field =
        |name: &str, range: std::ops::RangeInclusive<u64>| -> Result<Option<u64>, Refusal> {
            match args.get(name) {
                None | Some(Value::Null) => Ok(None),
                Some(value) => {
                    let n = value
                        .as_u64()
                        .ok_or_else(|| invalid(format!("`{name}` is not a number")))?;
                    if range.contains(&n) {
                        Ok(Some(n))
                    } else {
                        Err(service(
                            Outcome::Rejected,
                            code::RANGE,
                            format!("preview.{name} must be {}..={}", range.start(), range.end()),
                        ))
                    }
                }
            }
        };
    let fps = field("fps_milli", 1..=120_000)?;
    let width = field("max_width", 16..=1920)?;
    let quality = field("quality", 1..=100)?;
    if let Some(fps) = fps {
        camera.fps_milli = u32::try_from(fps).unwrap_or(PREVIEW_FPS_MILLI);
    }
    if let Some(width) = width {
        camera.max_width = u32::try_from(width).unwrap_or(640);
    }
    if let Some(quality) = quality {
        camera.quality = u8::try_from(quality).unwrap_or(80);
    }
    Ok(())
}

/// One preview sample: the SPV1 version 2 header, then the JPEG.
fn preview_sample(camera: &Camera, monotonic_ns: u64, wall_ns: u64) -> Vec<u8> {
    let (jpeg, width, height) = camera.picture();
    let mut out = vec![0u8; HEADER_LEN];
    out[0..4].copy_from_slice(b"SPV1");
    out[4..6].copy_from_slice(&2u16.to_le_bytes());
    out[6..8].copy_from_slice(&(HEADER_LEN as u16).to_le_bytes());
    out[8..12].copy_from_slice(&width.to_le_bytes());
    out[12..16].copy_from_slice(&height.to_le_bytes());
    out[16..24].copy_from_slice(&monotonic_ns.to_le_bytes());
    out[24..32].copy_from_slice(&camera.sequence.to_le_bytes());
    out[32..40].copy_from_slice(&0u64.to_le_bytes());
    out[40..44].copy_from_slice(&60_000u32.to_le_bytes());
    out[44..48].copy_from_slice(&camera.exposure_us.to_le_bytes());
    out[48..52].copy_from_slice(&camera.gain_milli.to_le_bytes());
    out[52..56].copy_from_slice(&u32::try_from(jpeg.len()).unwrap_or(0).to_le_bytes());
    out[56..64].copy_from_slice(&wall_ns.to_le_bytes());
    out.extend_from_slice(jpeg);
    out
}

/// The simulated Styx program, running on its own thread until dropped.
#[derive(Debug)]
pub struct SimStyx {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    /// How many subscribers each camera's preview has, in the cameras' order, as of the last tick.
    subscribers: Arc<Mutex<Vec<u32>>>,
    fault: Arc<Mutex<Fault>>,
    labels: Labels,
}

impl SimStyx {
    /// Connects to the node's comm core at `socket`, registers the actions and topics, and
    /// serves them on a thread.
    ///
    /// # Errors
    ///
    /// If it cannot connect, or the comm core refuses an action or topic.
    pub fn start(socket: &std::path::Path, claims: Claims) -> Result<Self, String> {
        let stop = Arc::new(AtomicBool::new(false));
        let (ready_tx, ready_rx) = std::sync::mpsc::channel();
        let socket = socket.to_path_buf();
        let flag = Arc::clone(&stop);
        let subscribers = Arc::new(Mutex::new(Vec::new()));
        let counts = Arc::clone(&subscribers);
        let fault = Arc::new(Mutex::new(Fault::None));
        let faults = Arc::clone(&fault);
        let labels = Labels::default();
        let named = Arc::clone(&labels);
        let thread = std::thread::Builder::new()
            .name("sim-styx".into())
            .spawn(
                move || match Served::open(&socket, counts, faults, claims, named) {
                    Ok(mut served) => {
                        let _ = ready_tx.send(Ok(()));
                        served.run(&flag);
                    }
                    Err(error) => {
                        let _ = ready_tx.send(Err(error));
                    }
                },
            )
            .map_err(|error| error.to_string())?;
        ready_rx
            .recv_timeout(crate::DEADLINE)
            .map_err(|_| "the simulated Styx did not start".to_owned())??;
        Ok(Self {
            stop,
            thread: Some(thread),
            subscribers,
            fault,
            labels,
        })
    }

    /// Gives `camera` the label Styx lists for it (its config's `label = "..."`), and makes it a replay of
    /// `replay_frames` frames a pass when given; an empty label takes both off.
    pub fn set_label(&self, camera: &str, label: &str, replay_frames: Option<u64>) {
        let mut labels = self
            .labels
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if label.is_empty() {
            labels.remove(camera);
        } else {
            labels.insert(camera.to_owned(), (label.to_owned(), replay_frames));
        }
    }

    /// Makes the simulated Styx fail as [`Fault`] says, until told otherwise.
    pub fn set_fault(&self, fault: Fault) {
        *self
            .fault
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = fault;
    }

    /// How many subscribers each camera's preview has, in the cameras' order: what a test reads to see
    /// whether a reader still holds a preview (the board sends a subscribed preview, read or not).
    #[must_use]
    pub fn preview_subscribers(&self) -> Vec<u32> {
        self.subscribers
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }
}

impl Drop for SimStyx {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// What the thread holds: the session, the registration, the topics and the state.
struct Served {
    _orion: Orion,
    requests: Registration,
    cameras_topic: Publisher,
    previews: Vec<Publisher>,
    generation: i64,
    said: String,
    styx: Styx,
    /// Each camera's last preview's capture time (its frame on the grid, see [`frame_time_ns`]).
    last_preview: Vec<u64>,
    subscribers: Arc<Mutex<Vec<u32>>>,
    fault: Arc<Mutex<Fault>>,
}

impl Served {
    fn open(
        socket: &std::path::Path,
        subscribers: Arc<Mutex<Vec<u32>>>,
        fault: Arc<Mutex<Fault>>,
        claims: Claims,
        labels: Labels,
    ) -> Result<Self, String> {
        let orion = Orion::connect(&Address::Local(socket.to_path_buf()), PROGRAM)
            .map_err(|e| e.to_string())?;
        let mut requests = None;
        for name in ACTIONS {
            requests = Some(
                orion
                    .register_action(
                        &ActionDecl {
                            name,
                            target: crate::node::target(),
                            description: "simulated Styx",
                        },
                        crate::bridge::policy(),
                    )
                    .map_err(|e| e.to_string())?,
            );
        }
        let cameras_topic = orion
            .declare(&TopicDecl {
                name: CAMERAS_TOPIC,
                fields: &fields![generation: Int, count: Int, cameras_json: Text],
                history: 1,
                expiry_ms: 0,
                max_payload: 16 * 1024,
                on_subscribe: OnSubscribe::Latest,
            })
            .map_err(|e| e.to_string())?;
        let mut styx = Styx::new(claims);
        styx.labels = labels;
        let mut previews = Vec::new();
        for camera in &styx.cameras {
            previews.push(
                orion
                    .declare(&TopicDecl {
                        name: camera.preview_topic,
                        fields: &fields![preview: Bytes],
                        history: 2,
                        expiry_ms: 2_000,
                        max_payload: 16 * 1024,
                        on_subscribe: OnSubscribe::Latest,
                    })
                    .map_err(|e| e.to_string())?,
            );
        }
        let last_preview = vec![0; styx.cameras.len()];
        Ok(Self {
            _orion: orion,
            requests: requests.expect("ACTIONS is not empty"),
            cameras_topic,
            previews,
            generation: 0,
            said: String::new(),
            styx,
            last_preview,
            subscribers,
            fault,
        })
    }

    fn run(&mut self, stop: &AtomicBool) {
        while !stop.load(Ordering::SeqCst) {
            if self.publish().is_err() {
                return;
            }
            match self.requests.wait(TICK) {
                Ok(Some(Request::Run {
                    call, name, args, ..
                })) => {
                    let answer = match self.fault() {
                        Fault::Slow(late) => {
                            std::thread::sleep(late);
                            self.styx.answer(&name, &args)
                        }
                        Fault::Silent if name == "styx.set_control" => {
                            std::thread::sleep(CONTROL_WAIT);
                            Err(service(
                                Outcome::Failed,
                                code::SERVICE,
                                "the camera did not answer",
                            ))
                        }
                        Fault::Refuse if name == "styx.set_control" => Err(service(
                            Outcome::Rejected,
                            code::SERVICE,
                            "the camera refused the value",
                        )),
                        _ => self.styx.answer(&name, &args),
                    };
                    let (outcome, code, output, detail) = match answer {
                        Ok(value) => (Outcome::Succeeded, 0, value.to_string(), String::new()),
                        Err((outcome, code, detail)) => (outcome, code, String::new(), detail),
                    };
                    if self
                        .requests
                        .finish_with_code(call, outcome, code, output.as_bytes(), &detail)
                        .is_err()
                    {
                        return;
                    }
                }
                Ok(_) => {}
                Err(_) => return,
            }
        }
    }

    fn fault(&self) -> Fault {
        *self
            .fault
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Publishes the camera listing when it changed, and each camera's preview at its rate (none while a
    /// [`Fault`] stops the frames).
    fn publish(&mut self) -> Result<(), orion::Error> {
        let frames_stopped = self.fault().stops_frames();
        let listing = self.styx.listing();
        // The listing without the counters that move with every frame: a change is a camera's.
        let mut steady = listing.clone();
        for camera in steady.as_array_mut().into_iter().flatten() {
            camera["frames"] = Value::Null;
            camera["last_id"] = Value::Null;
        }
        let steady = steady.to_string();
        let time = SampleTime::now();
        if steady != self.said {
            self.generation += 1;
            let count = i64::try_from(self.styx.cameras.len()).unwrap_or(0);
            self.cameras_topic
                .publish(FieldId(0), time, &self.generation.to_le_bytes())?;
            self.cameras_topic
                .publish(FieldId(1), time, &count.to_le_bytes())?;
            self.cameras_topic
                .publish(FieldId(2), time, listing.to_string().as_bytes())?;
            self.said = steady;
        }
        *self
            .subscribers
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) =
            self.previews.iter().map(Publisher::subscribers).collect();
        let now_mono = monotonic_ns();
        let wall = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| {
                u64::try_from(since.as_nanos()).unwrap_or(u64::MAX)
            });
        for (index, camera) in self.styx.cameras.iter_mut().enumerate() {
            // One preview per frame of the camera's grid, stamped with that frame's capture time.
            let captured = frame_time_ns(now_mono, camera.fps_milli);
            if frames_stopped || self.last_preview[index] == captured {
                continue;
            }
            self.last_preview[index] = captured;
            let sample = preview_sample(camera, captured, wall);
            self.previews[index].publish(FieldId(0), time, &sample)?;
            camera.sequence += 1;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(styx: &mut Styx, name: &str, args: &str) -> Result<Value, Refusal> {
        styx.answer(name, args.as_bytes())
    }

    /// The control shape Atlas sends (`{camera, name|id, value: {kind, value}}`) is taken, a
    /// bare value too, and `styx.controls` reads the change back.
    #[test]
    fn a_control_set_by_name_or_id_reads_back() {
        let mut styx = Styx::new(Claims::default());
        run(
            &mut styx,
            "styx.set_control",
            r#"{"camera":"lemnos:cam0","name":"rotation","value":{"kind":"int","value":90}}"#,
        )
        .unwrap();
        run(
            &mut styx,
            "styx.set_control",
            r#"{"camera":"lemnos:cam0","name":"colour","value":{"kind":"text","value":"mono"}}"#,
        )
        .unwrap();
        run(
            &mut styx,
            "styx.set_control",
            r#"{"camera":"lemnos:cam0","id":9963796,"value":{"kind":"bool","value":true}}"#,
        )
        .unwrap();
        run(
            &mut styx,
            "styx.set_control",
            r#"{"camera":"lemnos:cam0","name":"exposure","value":6000}"#,
        )
        .unwrap();
        let controls = run(&mut styx, "styx.controls", r#"{"camera":"lemnos:cam0"}"#).unwrap();
        let named = |name: &str| {
            controls["standard"]
                .as_array()
                .unwrap()
                .iter()
                .find(|c| c["name"] == name)
                .unwrap()["value"]
                .clone()
        };
        assert_eq!(named("rotation"), json!({"kind": "manual", "value": 90}));
        assert_eq!(named("colour"), json!({"kind": "text", "value": "mono"}));
        assert_eq!(named("exposure"), json!({"kind": "manual", "value": 6000}));
        assert_eq!(controls["device"][0]["value"], 1);
        // A quarter turn swaps width and height.
        let (_, width, height) = styx.cameras[0].picture();
        assert_eq!((width, height), (120, 160));
    }

    /// White balance moves as Raze #2's Styx moves it: a temperature turns `awb` off, `awb` on makes the
    /// temperature auto again, and the temperature `auto` turns `awb` back on. Brightness takes a float or its
    /// text and reads back as text.
    #[test]
    fn a_temperature_turns_awb_off_and_auto_gives_it_back() {
        let mut styx = Styx::new(Claims::default());
        let set = |styx: &mut Styx, name: &str, value: &str| {
            run(
                styx,
                "styx.set_control",
                &format!(r#"{{"camera":"lemnos:cam0","name":"{name}","value":{value}}}"#),
            )
        };
        let named = |styx: &mut Styx, name: &str| {
            run(styx, "styx.controls", r#"{"camera":"lemnos:cam0"}"#).unwrap()["standard"]
                .as_array()
                .unwrap()
                .iter()
                .find(|c| c["name"] == name)
                .unwrap()["value"]
                .clone()
        };
        assert_eq!(
            named(&mut styx, "colour_temperature"),
            json!({"kind": "auto"})
        );
        set(
            &mut styx,
            "colour_temperature",
            r#"{"kind":"int","value":6500}"#,
        )
        .unwrap();
        assert_eq!(
            named(&mut styx, "awb"),
            json!({"kind": "flag", "value": false})
        );
        assert_eq!(
            named(&mut styx, "colour_temperature"),
            json!({"kind": "manual", "value": 6500})
        );
        set(&mut styx, "awb", r#"{"kind":"bool","value":true}"#).unwrap();
        assert_eq!(
            named(&mut styx, "colour_temperature"),
            json!({"kind": "auto"})
        );
        set(
            &mut styx,
            "colour_temperature",
            r#"{"kind":"int","value":3000}"#,
        )
        .unwrap();
        set(&mut styx, "colour_temperature", r#"{"kind":"auto"}"#).unwrap();
        assert_eq!(
            named(&mut styx, "awb"),
            json!({"kind": "flag", "value": true})
        );

        // The gains in force are in the listing; one set by hand turns AWB off and keeps the other in force.
        let in_force = |styx: &mut Styx| {
            let list = run(styx, "styx.list", "{}").unwrap();
            (
                list["cameras"][0]["wb_gains"].clone(),
                list["cameras"][0]["colour_temperature"].clone(),
            )
        };
        assert_eq!(in_force(&mut styx), (json!([1650, 2010]), json!(4600)));
        set(&mut styx, "red_gain", r#"{"kind":"int","value":1400}"#).unwrap();
        assert_eq!(in_force(&mut styx).0, json!([1400, 2010]));
        assert_eq!(
            named(&mut styx, "awb"),
            json!({"kind": "flag", "value": false})
        );
        assert_eq!(
            named(&mut styx, "red_gain"),
            json!({"kind": "manual", "value": 1400})
        );
        set(&mut styx, "awb", r#"{"kind":"bool","value":true}"#).unwrap();
        assert_eq!(named(&mut styx, "red_gain"), json!({"kind": "auto"}));
        set(&mut styx, "saturation", r#"{"kind":"float","value":1.5}"#).unwrap();
        assert_eq!(
            named(&mut styx, "saturation"),
            json!({"kind": "text", "value": "1.50"})
        );

        set(&mut styx, "brightness", r#"{"kind":"float","value":0.4}"#).unwrap();
        assert_eq!(
            named(&mut styx, "brightness"),
            json!({"kind": "text", "value": "0.40"})
        );
        set(
            &mut styx,
            "brightness",
            r#"{"kind":"text","value":"-0.25"}"#,
        )
        .unwrap();
        assert_eq!(
            named(&mut styx, "brightness"),
            json!({"kind": "text", "value": "-0.25"})
        );
        set(&mut styx, "brightness", r#"{"kind":"auto"}"#).unwrap_err();
        set(&mut styx, "brightness", r#"{"kind":"float","value":1.5}"#).unwrap_err();
        // None of it on a camera with no processed stream.
        run(
            &mut styx,
            "styx.set_control",
            r#"{"camera":"lemnos:cam1","name":"awb","value":{"kind":"bool","value":false}}"#,
        )
        .unwrap_err();
    }

    /// A camera with no processed stream refuses rotation and colour in Styx's words, and does
    /// not list them.
    #[test]
    fn a_camera_without_a_processed_stream_refuses_rotation_and_colour() {
        let mut styx = Styx::new(Claims::default());
        for control in [
            r#""rotation","value":{"kind":"int","value":90}"#,
            r#""colour","value":{"kind":"text","value":"mono"}"#,
        ] {
            let refused = run(
                &mut styx,
                "styx.set_control",
                &format!(r#"{{"camera":"lemnos:cam1","name":{control}}}"#),
            )
            .unwrap_err();
            assert_eq!(
                refused,
                (
                    Outcome::Failed,
                    code::SERVICE,
                    "control socket: camera lemnos:cam1 has no processed stream (isp is not set)"
                        .to_owned()
                )
            );
        }
        let controls = run(&mut styx, "styx.controls", r#"{"camera":"lemnos:cam1"}"#).unwrap();
        assert!(
            controls["standard"]
                .as_array()
                .unwrap()
                .iter()
                .all(|c| c["name"] != "rotation" && c["name"] != "colour")
        );
        let refused = run(
            &mut styx,
            "styx.set_control",
            r#"{"camera":"lemnos:cam0","name":"rotation","value":45}"#,
        )
        .unwrap_err();
        assert_eq!(
            refused.2,
            "control socket: rotation=45 is not 0, 90, 180 or 270"
        );
    }

    /// A preview sample is Styx's version 2: 64 bytes of header, the JPEG's length at 52..56, the
    /// wall-clock capture time at 56..64, the JPEG after.
    #[test]
    fn a_preview_is_an_spv1_version_2_sample() {
        let styx = Styx::new(Claims::default());
        let sample = preview_sample(&styx.cameras[0], 5, 1_764_000_000_000_000_000);
        assert_eq!(&sample[0..4], b"SPV1");
        assert_eq!(u16::from_le_bytes([sample[4], sample[5]]), 2);
        assert_eq!(u16::from_le_bytes([sample[6], sample[7]]), 64);
        let len = u32::from_le_bytes(sample[52..56].try_into().unwrap()) as usize;
        assert_eq!(sample.len(), 64 + len);
        assert_eq!(
            u64::from_le_bytes(sample[56..64].try_into().unwrap()),
            1_764_000_000_000_000_000
        );
        assert_eq!(&sample[64..67], &[0xFF, 0xD8, 0xFF]);
    }

    /// Exposure is listed with the span the mode allows (`effective`), and one over it is refused at once with
    /// the reason, never left unanswered (Raze #2, 2026-12-09: 157709 us at 120 fps hung cam0).
    #[test]
    fn an_exposure_over_the_modes_span_is_refused_with_the_reason() {
        let mut styx = Styx::new(Claims::default());
        let controls = run(&mut styx, "styx.controls", r#"{"camera":"lemnos:cam0"}"#).unwrap();
        let exposure = controls["standard"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["name"] == "exposure")
            .unwrap()
            .clone();
        assert_eq!(exposure["effective"], json!([9, 8_099]));
        assert_eq!(exposure["range"]["max"], 476_067);
        let (_, code, words) = run(
            &mut styx,
            "styx.set_control",
            r#"{"camera":"lemnos:cam0","name":"exposure","value":{"kind":"int","value":157709}}"#,
        )
        .unwrap_err();
        assert_eq!(code, code::RANGE);
        assert!(words.contains("over this mode's 8099 us"), "{words}");
        run(
            &mut styx,
            "styx.set_control",
            r#"{"camera":"lemnos:cam0","name":"exposure","value":{"kind":"int","value":8099}}"#,
        )
        .unwrap();
    }

    /// Flicker takes off, 50, 60 or auto as text, and refuses anything else in Styx's words (Atlas sent
    /// "false" on 2026-12-09).
    #[test]
    fn flicker_takes_its_four_words_and_refuses_others() {
        let mut styx = Styx::new(Claims::default());
        for word in ["50", "60", "auto", "off"] {
            run(
                &mut styx,
                "styx.set_control",
                &format!(r#"{{"camera":"lemnos:cam0","name":"flicker","value":{{"kind":"text","value":"{word}"}}}}"#),
            )
            .unwrap();
        }
        let (_, _, words) = run(
            &mut styx,
            "styx.set_control",
            r#"{"camera":"lemnos:cam0","name":"flicker","value":{"kind":"text","value":"false"}}"#,
        )
        .unwrap_err();
        assert_eq!(words, "control socket: flicker takes off, 50, 60 or auto");
    }

    #[test]
    fn faults_are_named_as_the_app_tests_name_them() {
        assert_eq!(Fault::parse("silent"), Some(Fault::Silent));
        assert_eq!(
            Fault::parse("slow:1500"),
            Some(Fault::Slow(Duration::from_millis(1_500)))
        );
        assert_eq!(Fault::parse("refuse"), Some(Fault::Refuse));
        assert_eq!(Fault::parse("stream_stop"), Some(Fault::StreamStop));
        assert_eq!(Fault::parse("none"), Some(Fault::None));
        assert_eq!(Fault::parse("slow"), None);
    }
}
