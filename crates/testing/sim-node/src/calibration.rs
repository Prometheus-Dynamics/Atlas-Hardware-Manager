//! The simulated helios-api's calibration session (HeliOS `api/board.toml` `calibration.*`, `crates/helios-api/src/
//! calibration.rs`; the payloads are Eidos's, `docs/calibration-session.md`). A test aid for the Calibration tab: the
//! shapes and words are the board's, the numbers are the simulation's own and stand for no lens.
//!
//! With no target in view (the default, as Raze #2 ran it with nothing in front of the camera), every frame says
//! `not_detected` and a capture is refused. With a target in view ([`Calibration::set_target`]), a chessboard of the
//! started target's corners moves through the simulated camera's view, each frame naming the simulated camera frame
//! it read by its capture time (`timestamp_ns`, `CLOCK_MONOTONIC`, the SPV1 preview's bytes 16..24): views are kept
//! on capture unless the pose repeats a kept one, dropped, solved from 12, saved per size and read back.

use serde_json::{Value, json};

use crate::styx::{CAM0_FPS_MILLI, frame_period_ns, frame_time_ns, monotonic_ns};

/// The stream a simulated calibration session reads, and its frame size (the simulated camera's).
pub const STREAM: &str = "lemnos_cam0-sim.isp1";
pub const SIZE: (u32, u32) = (160, 120);
/// The fewest views a solve takes (Eidos `min_views`).
pub const MIN_VIEWS: usize = 12;
/// How long the target takes to pass through every pose once, in ns.
const SWEEP_NS: u64 = 9_000_000_000;

const NO_SESSION: &str = "no calibration session is running: calibration.start begins one";

/// One kept view: its id, its corners' pixels and its tilt.
#[derive(Debug, Clone)]
struct View {
    id: u64,
    corners: Vec<(f64, f64)>,
    centre: (f64, f64),
    scale: f64,
    tilt_deg: f64,
}

/// A running session.
#[derive(Debug)]
struct Session {
    id: String,
    /// The target's inner corners across and down.
    grid: (u32, u32),
    lens: String,
    capture: String,
    views: Vec<View>,
    next_view: u64,
    result: Value,
}

/// The calibration calls' state: the session, the calibrations saved per size, whether a target is in view.
#[derive(Debug, Default)]
pub struct Calibration {
    session: Option<Session>,
    sessions: u64,
    saved: Vec<((u32, u32), Value)>,
    target: bool,
    /// Where the camera sits on the robot (`camera.mount.set`), `None` before one is set.
    mount: Option<Value>,
    /// Whether the board's tag graph runs (a pipeline is active): a store says it reloaded it.
    graph: bool,
}

/// The target's pose in the frame at `t_ns`: its centre, its scale (corner spacing in px) and its tilt.
fn pose(t_ns: u64) -> ((f64, f64), f64, f64) {
    let phase = (t_ns % SWEEP_NS) as f64 / SWEEP_NS as f64 * std::f64::consts::TAU;
    let (w, h) = (f64::from(SIZE.0), f64::from(SIZE.1));
    let centre = (
        w * (0.5 + 0.28 * (phase * 2.0).sin()),
        h * (0.5 + 0.26 * (phase * 3.0).cos()),
    );
    let scale = 6.0 + 1.5 * (phase * 5.0).sin();
    let tilt_deg = 35.0 * (phase * 4.0).sin();
    (centre, scale, tilt_deg)
}

/// The corners of a `grid` target at a pose: rows foreshortened by the tilt.
fn corners(grid: (u32, u32), centre: (f64, f64), scale: f64, tilt_deg: f64) -> Vec<(f64, f64)> {
    let (cols, rows) = grid;
    let squash = tilt_deg.to_radians().cos();
    let mut out = Vec::new();
    for r in 0..rows {
        for c in 0..cols {
            let x = (f64::from(c) - f64::from(cols - 1) / 2.0) * scale;
            let y = (f64::from(r) - f64::from(rows - 1) / 2.0) * scale * squash;
            out.push((round2(centre.0 + x), round2(centre.1 + y)));
        }
    }
    out
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// The inner corners across and down of an `eidos:calibration_target`.
fn grid_of(target: &Value) -> (u32, u32) {
    let n = |key: &str, default: u64| {
        u32::try_from(target.get(key).and_then(Value::as_u64).unwrap_or(default)).unwrap_or(2)
    };
    match target.get("kind").and_then(Value::as_str) {
        Some("chessboard") => (n("cols", 9).max(2), n("rows", 6).max(2)),
        Some("charuco") => (n("squares_x", 7).max(3) - 1, n("squares_y", 5).max(3) - 1),
        _ => (2, 2),
    }
}

impl Session {
    /// The kept corners per cell of an 8 by 8 grid of the image, and how many cells have any.
    fn coverage(&self) -> Value {
        let mut counts = vec![vec![0u64; 8]; 8];
        for view in &self.views {
            for &(x, y) in &view.corners {
                let cx = ((x / f64::from(SIZE.0)) * 8.0).clamp(0.0, 7.0) as usize;
                let cy = ((y / f64::from(SIZE.1)) * 8.0).clamp(0.0, 7.0) as usize;
                counts[cy][cx] += 1;
            }
        }
        let cells = counts.iter().flatten().filter(|&&c| c > 0).count();
        json!({"grid": 8, "cells": cells, "counts": counts})
    }

    fn tilt_spread(&self) -> f64 {
        let tilts = self.views.iter().map(|v| v.tilt_deg);
        let (lo, hi) = tilts.fold((f64::MAX, f64::MIN), |(lo, hi), t| (lo.min(t), hi.max(t)));
        if self.views.is_empty() {
            0.0
        } else {
            round2(hi - lo)
        }
    }

    /// Why the view at this pose would not be kept: it repeats a kept view's pose.
    fn refusal(&self, centre: (f64, f64), scale: f64) -> Option<&'static str> {
        self.views
            .iter()
            .any(|v| {
                (v.centre.0 - centre.0).hypot(v.centre.1 - centre.1) < 10.0
                    && (v.scale - scale).abs() < 1.0
            })
            .then_some("duplicate_pose")
    }
}

impl Calibration {
    /// Whether the simulated camera sees a target.
    pub fn set_target(&mut self, on: bool) {
        self.target = on;
    }

    /// Whether the board's tag graph runs now (the simulated board's one pipeline reads this camera's stream).
    pub fn set_graph(&mut self, running: bool) {
        self.graph = running;
    }

    /// What became of the tag graph after a calibration or the mount was stored, in helios-api's words
    /// (`pipeline_bridge.rs` at HeliOS 5a512da7): it runs again with it when it reads this stream.
    fn tag_graph(&self) -> &'static str {
        if self.graph {
            "reloaded with it"
        } else {
            "not running"
        }
    }

    /// Answers a `calibration.*` or `camera.mount.*` call, in helios-api's shapes and words.
    ///
    /// # Errors
    ///
    /// The board's refusal, in its words.
    pub fn answer(&mut self, name: &str, args: &Value) -> Result<Value, String> {
        let asked = args.get("session").and_then(Value::as_str).unwrap_or("");
        let socket = format!("/run/styx/cameras/{STREAM}.sock");
        match name {
            "calibration.start" => {
                let Some(target) = args
                    .get("target")
                    .filter(|t| t.get("kind").and_then(Value::as_str).is_some())
                else {
                    return Err(
                        "calibration.start: `target` has no `kind` (chessboard, charuco or tags)"
                            .to_owned(),
                    );
                };
                self.sessions += 1;
                let id = format!("cal-{}", self.sessions);
                let lens = args
                    .get("lens")
                    .and_then(Value::as_str)
                    .unwrap_or("auto")
                    .to_owned();
                let capture = args
                    .get("capture")
                    .and_then(Value::as_str)
                    .unwrap_or("manual")
                    .to_owned();
                self.session = Some(Session {
                    id: id.clone(),
                    grid: grid_of(target),
                    lens: lens.clone(),
                    capture: capture.clone(),
                    views: Vec::new(),
                    next_view: 0,
                    result: Value::Null,
                });
                let (width, height) = SIZE;
                return Ok(json!({
                    "session": id, "camera": STREAM, "socket": socket, "width": width, "height": height,
                    "lens": lens, "capture": capture,
                }));
            }
            "calibration.get" => return self.get(args),
            "calibration.put" => return self.put(args),
            "camera.mount.get" => return Ok(json!({"camera": STREAM, "transform": self.mount})),
            "camera.mount.set" => {
                let transform = check_transform(args.get("transform").unwrap_or(&Value::Null))?;
                self.mount = Some(transform.clone());
                return Ok(json!({
                    "camera": STREAM, "transform": transform,
                    "path": format!("/data/calibrations/{STREAM}/mount.json"), "tag_graph": self.tag_graph(),
                }));
            }
            _ => {}
        }
        let target = self.target;
        let session = match self.session.as_mut() {
            Some(session) if asked.is_empty() || asked == session.id => session,
            _ => return Err(NO_SESSION.to_owned()),
        };
        match name {
            "calibration.frames" => {
                let mut frame = frame(session, target, false);
                // Every keepable view is kept as it comes when the capture is `auto`.
                if session.capture == "auto" && frame["acceptable"] == true {
                    frame = frame_kept(session, target);
                }
                Ok(json!({"session": session.id, "frame": frame, "result": session.result}))
            }
            "calibration.capture" => {
                if !target {
                    return Err(
                        "no calibration target in view (the frame says `not_detected`): capture once calibration.frames shows it detected"
                            .to_owned(),
                    );
                }
                Ok(frame_kept(session, target))
            }
            "calibration.drop_views" => {
                let ids: Vec<u64> = args
                    .get("views")
                    .and_then(Value::as_array)
                    .map(|ids| ids.iter().filter_map(Value::as_u64).collect())
                    .unwrap_or_default();
                if ids.is_empty() {
                    return Err("`views` names no view".to_owned());
                }
                session.views.retain(|v| !ids.contains(&v.id));
                Ok(json!({"dropped": ids}))
            }
            "calibration.reset" => {
                session.views.clear();
                Ok(Value::Null)
            }
            "calibration.solve" => {
                session.result = solve(session);
                Ok(session.result.clone())
            }
            "calibration.save" => {
                let force = args.get("force").and_then(Value::as_bool).unwrap_or(false);
                let report = &session.result["report"];
                let calibration = session.result["calibration"].clone();
                if calibration.is_null() {
                    return Err(
                        "there is no solved calibration to save: calibration.solve first"
                            .to_owned(),
                    );
                }
                if report["pass"] != true && !force {
                    return Err("the last solve did not pass its checks: save it with `force` to keep it anyway".to_owned());
                }
                let size = SIZE;
                self.saved.retain(|(s, _)| *s != size);
                self.saved.push((size, calibration));
                let tag_graph = self.tag_graph();
                Ok(json!({
                    "camera": STREAM, "path": format!("/data/calibrations/{STREAM}/{}x{}.json", size.0, size.1),
                    "tag_graph": tag_graph,
                }))
            }
            "calibration.stop" => {
                let id = session.id.clone();
                self.session = None;
                Ok(json!({"stopped": id, "camera": STREAM, "socket": socket}))
            }
            other => Err(format!("no call named `{other}`")),
        }
    }

    /// `calibration.get`: a saved calibration at `width` x `height` (0 and 0: the newest), in helios-api's words.
    fn get(&self, args: &Value) -> Result<Value, String> {
        let size = |key: &str| {
            u32::try_from(args.get(key).and_then(Value::as_u64).unwrap_or(0)).unwrap_or(0)
        };
        let (width, height) = (size("width"), size("height"));
        let found = if width == 0 && height == 0 {
            self.saved.last()
        } else {
            self.saved.iter().find(|(s, _)| *s == (width, height))
        };
        let (_, calibration) = found.ok_or_else(|| {
            if width == 0 && height == 0 {
                format!("no calibration is saved for `{STREAM}`")
            } else {
                format!("no calibration is saved for `{STREAM}` at {width}x{height}")
            }
        })?;
        Ok(json!({
            "camera": STREAM, "width": calibration["width"], "height": calibration["height"], "calibration": calibration,
        }))
    }
}

impl Calibration {
    /// `calibration.put`: an imported calibration of the camera for `width` x `height`, checked as helios-api checks
    /// it and stored as a solve's is.
    fn put(&mut self, args: &Value) -> Result<Value, String> {
        let size = |key: &str| {
            args.get(key)
                .and_then(Value::as_u64)
                .filter(|v| *v > 0 && *v <= u64::from(u32::MAX))
        };
        let (Some(width), Some(height)) = (size("width"), size("height")) else {
            return Err(
                "`width` and `height` are the image size the calibration is for, in pixels".into(),
            );
        };
        let calibration = check_calibration(
            args.get("calibration").unwrap_or(&Value::Null),
            width,
            height,
        )?;
        #[allow(clippy::cast_possible_truncation)]
        let size = (width as u32, height as u32);
        self.saved.retain(|(s, _)| *s != size);
        self.saved.push((size, calibration));
        Ok(json!({
            "camera": STREAM, "path": format!("/data/calibrations/{STREAM}/{width}x{height}.json"),
            "tag_graph": self.tag_graph(),
        }))
    }
}

/// What a mount must be, in helios-api's words (`check_transform` at HeliOS 5a512da7): `rig_from_camera`, the camera's
/// optical frame (x right, y down, z forward) in the robot's frame. Answers it with the quaternion made unit length.
fn check_transform(transform: &Value) -> Result<Value, String> {
    const SHAPE: &str = "`transform` is {\"translation\": {x, y, z} in metres, \"rotation\": {w, x, y, z} a quaternion}: the camera's optical frame (x right, y down, z forward) in the robot's frame";
    let part = |value: &Value, name: &str, keys: &[&str]| -> Result<Vec<f64>, String> {
        let fields = value.as_object().ok_or(SHAPE)?;
        if let Some(other) = fields.keys().find(|k| !keys.contains(&k.as_str())) {
            return Err(format!(
                "`transform.{name}.{other}` is not a field; {SHAPE}"
            ));
        }
        keys.iter()
            .map(|k| {
                fields
                    .get(*k)
                    .and_then(Value::as_f64)
                    .filter(|v| v.is_finite())
                    .ok_or_else(|| format!("`transform.{name}.{k}` is a finite number"))
            })
            .collect()
    };
    let fields = transform.as_object().ok_or(SHAPE)?;
    if let Some(other) = fields
        .keys()
        .find(|k| *k != "translation" && *k != "rotation")
    {
        return Err(format!("`transform.{other}` is not a field; {SHAPE}"));
    }
    let t = part(&transform["translation"], "translation", &["x", "y", "z"])?;
    let q = part(&transform["rotation"], "rotation", &["w", "x", "y", "z"])?;
    let norm = q.iter().map(|v| v * v).sum::<f64>().sqrt();
    if norm < 1e-9 {
        return Err("`transform.rotation` is all zero, no rotation".into());
    }
    Ok(json!({
        "translation": { "x": t[0], "y": t[1], "z": t[2] },
        "rotation": { "w": q[0] / norm, "x": q[1] / norm, "y": q[2] / norm, "z": q[3] / norm },
    }))
}

/// What an imported calibration must be, in helios-api's words (`check_calibration` at HeliOS 5a512da7): an
/// `eidos:camera_calibration` for `width` x `height`. Answers it with its size set.
fn check_calibration(calibration: &Value, width: u64, height: u64) -> Result<Value, String> {
    const NUMBERS: [&str; 13] = [
        "fx", "fy", "cx", "cy", "skew", "k1", "k2", "k3", "k4", "k5", "k6", "p1", "p2",
    ];
    let fields = calibration.as_object().ok_or(
        "`calibration` is an eidos:camera_calibration: {lens, fx, fy, cx, cy, skew, k1 to k6, p1, p2}",
    )?;
    let mut out = serde_json::Map::new();
    for (key, value) in fields {
        match key.as_str() {
            "lens" => match value.as_str() {
                Some(lens @ ("pinhole" | "fisheye")) => {
                    out.insert(key.clone(), json!(lens));
                }
                _ => return Err("`calibration.lens` is pinhole or fisheye".into()),
            },
            "width" | "height" => {
                let given = if key == "width" { width } else { height };
                if value.as_u64() != Some(given) {
                    return Err(format!(
                        "`calibration.{key}` is {value}, not the {key} given ({given})"
                    ));
                }
            }
            "uncertainty" | "prior" if value.is_object() || value.is_null() => {
                out.insert(key.clone(), value.clone());
            }
            name if NUMBERS.contains(&name) => {
                let n = value
                    .as_f64()
                    .filter(|v| v.is_finite())
                    .ok_or_else(|| format!("`calibration.{name}` is a finite number"))?;
                out.insert(key.clone(), json!(n));
            }
            other => {
                return Err(format!(
                    "`calibration.{other}` is not a field of eidos:camera_calibration"
                ));
            }
        }
    }
    if !out.contains_key("lens") {
        return Err("`calibration.lens` is pinhole or fisheye (it says what k1 to k4 mean)".into());
    }
    let number = |key: &str| out.get(key).and_then(Value::as_f64);
    for key in ["fx", "fy"] {
        if !number(key).is_some_and(|v| v > 0.0) {
            return Err(format!(
                "`calibration.{key}` is the focal length in pixels, over 0"
            ));
        }
    }
    for (key, size) in [("cx", width), ("cy", height)] {
        #[allow(clippy::cast_precision_loss)]
        let inside = number(key).is_some_and(|v| v > 0.0 && v < size as f64);
        if !inside {
            return Err(format!(
                "`calibration.{key}` is the principal point in pixels, inside the image (0 to {size})"
            ));
        }
    }
    out.insert("width".into(), json!(width));
    out.insert("height".into(), json!(height));
    Ok(Value::Object(out))
}

/// The newest simulated camera frame a reader has: the frame before the one being captured now.
fn newest_frame_ns() -> u64 {
    frame_time_ns(
        monotonic_ns().saturating_sub(frame_period_ns(CAM0_FPS_MILLI)),
        CAM0_FPS_MILLI,
    )
}

/// The newest frame's `frame_json`, as Eidos gives it.
fn frame(session: &Session, target: bool, accepted: bool) -> Value {
    let (width, height) = SIZE;
    let timestamp_ns = newest_frame_ns();
    let base = |detected: bool| {
        json!({
            "timestamp_ns": timestamp_ns, "width": width, "height": height, "capture_mode": session.capture,
            "detected": detected, "targets": u32::from(detected), "corner_count": 0, "accepted": accepted,
            "acceptable": false, "accepted_count": 0, "view_id": Value::Null, "cells_added": 0, "sharpness": 0.0,
            "reason": Value::Null, "views": session.views.len(), "coverage": session.coverage(),
            "tilt_spread_deg": session.tilt_spread(), "solving": false, "boards": [],
        })
    };
    if !target {
        let mut frame = base(false);
        frame["reason"] = json!("not_detected");
        return frame;
    }
    let (centre, scale, tilt) = pose(timestamp_ns);
    let points = corners(session.grid, centre, scale, tilt);
    let refusal = session.refusal(centre, scale);
    let (cols, rows) = session.grid;
    let at = |c: u32, r: u32| points[(r * cols + c) as usize];
    let outline = [
        at(0, 0),
        at(cols - 1, 0),
        at(cols - 1, rows - 1),
        at(0, rows - 1),
    ];
    let mut frame = base(true);
    frame["corner_count"] = json!(points.len());
    frame["acceptable"] = json!(refusal.is_none());
    frame["reason"] = refusal.map_or(Value::Null, |r| json!(r));
    frame["sharpness"] = json!(0.31);
    frame["boards"] = json!([{
        "tag": 0, "acceptable": refusal.is_none(),
        "corners": points.iter().map(|&(x, y)| json!([x, y])).collect::<Vec<_>>(),
        "outline": outline.iter().map(|&(x, y)| json!([x, y])).collect::<Vec<_>>(),
    }]);
    frame
}

/// Keeps the newest frame's view, if it would be kept, and gives that frame's message.
fn frame_kept(session: &mut Session, target: bool) -> Value {
    let probe = frame(session, target, false);
    if probe["acceptable"] != true {
        return probe;
    }
    let (centre, scale, tilt_deg) = pose(probe["timestamp_ns"].as_u64().unwrap_or(0));
    let before = session.coverage()["cells"].as_u64().unwrap_or(0);
    let id = session.next_view;
    session.next_view += 1;
    session.views.push(View {
        id,
        corners: corners(session.grid, centre, scale, tilt_deg),
        centre,
        scale,
        tilt_deg,
    });
    let mut kept = frame(session, target, true);
    kept["acceptable"] = json!(true);
    kept["reason"] = Value::Null;
    kept["accepted_count"] = json!(1);
    kept["view_id"] = json!(id);
    kept["cells_added"] = json!(
        kept["coverage"]["cells"]
            .as_u64()
            .unwrap_or(0)
            .saturating_sub(before)
    );
    kept
}

/// A solve of the kept views: Eidos's `result_json`. The simulated lens is the simulation's own.
fn solve(session: &Session) -> Value {
    let views = session.views.len();
    let (width, height) = SIZE;
    if views < MIN_VIEWS {
        return json!({"report": {
            "pass": false, "reasons": ["too_few_views"], "error": format!("too few views: {views} of {MIN_VIEWS}"),
            "views": views, "width": width, "height": height,
        }});
    }
    let fisheye = session.lens == "fisheye";
    let (fx, fy, cx, cy) = (141.2, 140.9, 80.4, 59.7);
    let distortion: Vec<f64> = if fisheye {
        vec![-0.031, 0.006, -0.0012, 0.0002]
    } else {
        vec![-0.214, 0.052, 0.0004, -0.0003, -0.0041]
    };
    let fov = |size: f64, f: f64| round2((2.0 * (size / 2.0 / f).atan()).to_degrees());
    let per_view: Vec<Value> = session
        .views
        .iter()
        .map(|v| json!({"view_id": v.id, "tag": 0, "rms_px": 0.14 + 0.013 * (v.id % 7) as f64}))
        .collect();
    let mut calibration = json!({
        "lens": if fisheye { "fisheye" } else { "pinhole" }, "fx": fx, "fy": fy, "cx": cx, "cy": cy,
        "width": width, "height": height,
        // Eidos `uncertainty_value` (daedalus/src/types.rs): the 1-sigmas in `sigma`, the covariance flat.
        "uncertainty": {
            "kind": "solved", "rms_px": 0.183, "views": views,
            "sigma": {"fx": 0.56, "fy": 0.55, "cx": 0.61, "cy": 0.52, "distortion": distortion.iter().map(|_| 0.004).collect::<Vec<_>>()},
            "covariance": [],
        },
    });
    let names: &[&str] = if fisheye {
        &["k1", "k2", "k3", "k4"]
    } else {
        &["k1", "k2", "p1", "p2", "k3"]
    };
    for (name, value) in names.iter().zip(&distortion) {
        calibration[*name] = json!(value);
    }
    json!({
        "report": {
            "pass": true, "reasons": [], "error": Value::Null,
            "lens": if fisheye { "fisheye" } else { "pinhole" },
            "lens_source": if session.lens == "auto" { "auto" } else { "given" },
            "width": width, "height": height, "fx": fx, "fy": fy, "cx": cx, "cy": cy, "distortion": distortion,
            "fov_horizontal_deg": fov(f64::from(width), fx), "fov_vertical_deg": fov(f64::from(height), fy),
            "fov_diagonal_deg": fov(f64::from(width).hypot(f64::from(height)), fx),
            "views": views, "rms_px": 0.183, "mean_px": 0.171, "held_out_px": 0.204,
            "focal_sigma": 0.0040, "principal_sigma_px": [0.61, 0.52], "focal_asymmetry": 0.0021,
            "iterations": 18, "converged": true, "per_view": per_view, "coverage": session.coverage(),
            "tilt_max_deg": 35.0, "tilt_spread_deg": session.tilt_spread(),
        },
        "calibration": calibration,
    })
}
