//! The simulated board's IMU calibration surface, in the shapes HeliOS serves (agreed 2026-12-09 between Atlas,
//! Lemnos and HeliOS): `imu.stream.start {lease_ms}` / `imu.stream.stop`, the `imu` topic's batches of corrected
//! samples, and `imu.calibration.get` / `set {sensor, settings}` / `clear {sensor}`.
//!
//! The sensors have a known error (bias, scale and cross-axis terms, a magnetometer's hard and soft iron), so a fit
//! made from their samples can be checked against it. What the board is doing is set from the test (`Motion`): lying
//! still, resting on one face, or turning slowly through every direction (or only half of them, for a refused fit).
//!
//! The correction (corrected = matrix · (raw − offset)) and its id (FNV-1a 32 over the twelve values as f32, little
//! endian, offset then matrix by rows, 0 given as 1) are stand-ins for Lemnos's `lemnos-axis-cal` until Atlas pins
//! it; then this module uses the crate.

use std::f64::consts::PI;
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};

/// The three sensors, in the order their batches go out.
pub const SENSORS: [&str; 3] = ["accel", "gyro", "mag"];
/// Each sensor's rate (Hz) and unit, as `imu.stream.start` reports them.
const RATES: [(u32, &str); 3] = [(100, "m/s2"), (100, "rad/s"), (30, "T")];
/// The twelve keys after the sensor's prefix: the offset, then the matrix by rows.
pub const KEYS: [&str; 12] = [
    "cal_offset_x",
    "cal_offset_y",
    "cal_offset_z",
    "cal_matrix_xx",
    "cal_matrix_xy",
    "cal_matrix_xz",
    "cal_matrix_yx",
    "cal_matrix_yy",
    "cal_matrix_yz",
    "cal_matrix_zx",
    "cal_matrix_zy",
    "cal_matrix_zz",
];
/// A stored matrix's determinant must lie in this range (lemnos-axis-cal `DETERMINANT`).
const DETERMINANT: (f64, f64) = (0.5, 2.0);
/// How often a batch goes out per sensor while the stream is open.
const BATCH_EVERY: Duration = Duration::from_millis(100);
/// The longest lease a start may ask for.
const MAX_LEASE_MS: u64 = 10_000;
/// Standard gravity, m/s².
const G: f64 = 9.806_65;
/// The Earth's field where the bench is, in the world frame (x north, y west, z up), tesla.
const EARTH: [f64; 3] = [18.0e-6, 0.0, -48.0e-6];
/// How long a full slow turn through every direction takes.
pub const TURN: Duration = Duration::from_secs(24);
/// The unit-settings file the board keeps the calibration in (named by `get`).
// board: HeliOS 57f10d20 devices/boards/raze/lemnos-board.toml:36 (`unit_settings`)
const FILE: &str = "/data/board/lemnos/unit-settings.toml";

/// What the simulated board is doing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Motion {
    /// Flat and still, face +z up.
    Still,
    /// Resting still on one face: 0..6 = +x, −x, +y, −y, +z, −z up.
    Face(usize),
    /// Turning slowly: through every direction over [`TURN`], or (`full` false) through the upper half only.
    Turn { full: bool },
    /// Picked up and moved about: not still.
    Moving,
}

impl Motion {
    /// The motion a test names: `still`, `face:+x` … `face:-z`, `turn`, `turn-half`, `moving`.
    pub fn parse(words: &str) -> Option<Self> {
        Some(match words {
            "still" => Self::Still,
            "turn" => Self::Turn { full: true },
            "turn-half" => Self::Turn { full: false },
            "moving" => Self::Moving,
            face => Self::Face(
                [
                    "face:+x", "face:-x", "face:+y", "face:-y", "face:+z", "face:-z",
                ]
                .iter()
                .position(|f| *f == face)?,
            ),
        })
    }
}

type M3 = [[f64; 3]; 3];

/// Each sensor's true error: raw = scale · true + bias (gyro and accel), raw = soft · true + hard (mag).
const TRUE_ERROR: [([f64; 3], M3); 3] = [
    (
        [0.12, -0.08, 0.21],
        [
            [1.012, 0.004, -0.003],
            [0.002, 0.991, 0.005],
            [-0.004, 0.003, 1.007],
        ],
    ),
    (
        [0.011, -0.007, 0.004],
        [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
    ),
    (
        [22.0e-6, -14.0e-6, 31.0e-6],
        [[1.08, 0.03, -0.02], [0.03, 0.94, 0.01], [-0.02, 0.01, 1.02]],
    ),
];
/// Each sensor's noise, one standard deviation, in its unit.
const NOISE: [f64; 3] = [0.02, 0.002, 0.3e-6];

/// The simulated IMU and its calibration store.
#[derive(Debug)]
pub struct ImuCal {
    /// Whether the board has a magnetometer (the Raze does; most microcontroller boards do not).
    pub has_mag: bool,
    motion: Motion,
    since: Instant,
    lease_until: Option<Instant>,
    last_batch: Option<Instant>,
    seq: u64,
    stored: [Option<[f64; 12]>; 3],
    noise: u64,
    started: Instant,
}

impl Default for ImuCal {
    fn default() -> Self {
        let now = Instant::now();
        Self {
            has_mag: true,
            motion: Motion::Still,
            since: now,
            lease_until: None,
            last_batch: None,
            seq: 0,
            stored: [None; 3],
            noise: 0x2545_f491_4f6c_dd1d,
            started: now,
        }
    }
}

impl ImuCal {
    /// Sets what the board is doing from now on.
    pub fn set_motion(&mut self, motion: Motion) {
        self.motion = motion;
        self.since = Instant::now();
    }

    fn present(&self, sensor: usize) -> bool {
        sensor < 2 || self.has_mag
    }

    fn sensor_index(&self, args: &Value) -> Result<usize, String> {
        let name = args
            .get("sensor")
            .and_then(Value::as_str)
            .ok_or("no sensor given")?;
        let i = SENSORS
            .iter()
            .position(|s| *s == name)
            .ok_or_else(|| format!("no sensor named `{name}`"))?;
        if !self.present(i) {
            return Err(format!("this board has no {name}"));
        }
        Ok(i)
    }

    /// The answer to an `imu.*` call, or `None` for another name.
    pub fn answer(&mut self, name: &str, args: &Value) -> Option<Result<Value, String>> {
        Some(match name {
            "imu.stream.start" => {
                let lease = args
                    .get("lease_ms")
                    .and_then(Value::as_u64)
                    .unwrap_or(3000)
                    .clamp(500, MAX_LEASE_MS);
                self.lease_until = Some(Instant::now() + Duration::from_millis(lease));
                let mut sensors = Map::new();
                for (i, s) in SENSORS.iter().enumerate().filter(|(i, _)| self.present(*i)) {
                    sensors.insert(
                        (*s).into(),
                        json!({ "hz": RATES[i].0, "unit": RATES[i].1, "cal_id": self.cal_id(i) }),
                    );
                }
                Ok(json!({ "lease_ms": lease, "sensors": sensors }))
            }
            "imu.stream.stop" => {
                self.lease_until = None;
                Ok(Value::Null)
            }
            "imu.calibration.get" => Ok(self.get()),
            "imu.calibration.set" => (|| {
                let i = self.sensor_index(args)?;
                let settings = args
                    .get("settings")
                    .and_then(Value::as_object)
                    .ok_or("no settings given")?;
                let mut values = [0.0; 12];
                for (k, key) in KEYS.iter().enumerate() {
                    let full = format!("{}_{key}", SENSORS[i]);
                    let v = settings
                        .get(&full)
                        .ok_or_else(|| format!("`{full}` is missing"))?;
                    values[k] = v
                        .as_f64()
                        .filter(|v| v.is_finite())
                        .ok_or_else(|| format!("`{full}` is not a finite number"))?;
                }
                let det = det(&matrix(&values));
                if !(DETERMINANT.0..=DETERMINANT.1).contains(&det) {
                    return Err(format!(
                        "the {} matrix's determinant {det:.3} is outside 0.5 to 2",
                        SENSORS[i]
                    ));
                }
                self.stored[i] = Some(values);
                Ok(self.get())
            })(),
            "imu.calibration.clear" => (|| {
                let i = self.sensor_index(args)?;
                self.stored[i] = None;
                Ok(self.get())
            })(),
            _ => return None,
        })
    }

    fn get(&self) -> Value {
        let mut sensors = Map::new();
        for (i, s) in SENSORS.iter().enumerate() {
            let entry = if self.present(i) {
                let keys: Map<String, Value> = self.stored[i]
                    .map(|v| {
                        KEYS.iter()
                            .zip(v)
                            .map(|(k, v)| (format!("{s}_{k}"), json!(v)))
                            .collect()
                    })
                    .unwrap_or_default();
                json!({ "present": true, "part": "SIM-IMU", "cal_id": self.cal_id(i), "keys": keys })
            } else {
                json!({ "present": false })
            };
            sensors.insert((*s).into(), entry);
        }
        let mode = if self.has_mag && self.stored[2].is_some() {
            "9axis"
        } else {
            "6axis"
        };
        json!({ "sensors": sensors, "mode": mode, "file": FILE, "health": "ok" })
    }

    /// The sensor's calibration id: 0 when it has none.
    pub fn cal_id(&self, sensor: usize) -> u32 {
        self.stored[sensor].map_or(0, |v| id_of(&v))
    }

    /// The batches due now, one per present sensor, while a stream's lease holds; none once it lapses.
    pub fn batches(&mut self, now: Instant) -> Vec<Value> {
        match self.lease_until {
            Some(until) if now < until => {}
            _ => {
                self.lease_until = None;
                self.last_batch = None;
                return Vec::new();
            }
        }
        let from = match self.last_batch {
            Some(last) if now.duration_since(last) < BATCH_EVERY => return Vec::new(),
            Some(last) => last,
            None => now - BATCH_EVERY,
        };
        self.last_batch = Some(now);
        let mut out = Vec::new();
        let present: Vec<usize> = (0..3).filter(|i| self.present(*i)).collect();
        for i in present {
            let hz = f64::from(RATES[i].0);
            let span = now.duration_since(from).as_secs_f64();
            let n = (span * hz).round().max(1.0) as usize;
            let (mut t_ns, mut xs, mut ys, mut zs) =
                (Vec::new(), Vec::new(), Vec::new(), Vec::new());
            for k in 0..n {
                let at = from + Duration::from_secs_f64((k + 1) as f64 / hz);
                let raw = self.raw(i, at);
                let v = self.stored[i].map_or(raw, |c| apply(&c, raw));
                t_ns.push(at.duration_since(self.started).as_nanos() as u64);
                xs.push(v[0]);
                ys.push(v[1]);
                zs.push(v[2]);
            }
            self.seq += 1;
            out.push(json!({
                "seq": self.seq, "sensor": SENSORS[i], "cal_id": self.cal_id(i),
                "t_ns": t_ns, "x": xs, "y": ys, "z": zs,
            }));
        }
        out
    }

    /// The board's orientation at `at` (world from board) and its turn rate in the board frame (rad/s).
    fn pose(&self, at: Instant) -> (M3, [f64; 3]) {
        let t = at.saturating_duration_since(self.since).as_secs_f64();
        match self.motion {
            Motion::Still => (IDENTITY, [0.0; 3]),
            Motion::Face(f) => (FACES[f], [0.0; 3]),
            Motion::Moving => {
                let a = 0.6 * (3.1 * t).sin();
                (
                    mul(&rz(a), &rx(0.4 * (2.3 * t).sin())),
                    [1.3 * (2.3 * t).cos(), 0.2, 1.9 * (3.1 * t).cos()],
                )
            }
            Motion::Turn { full } => {
                // A spiral through the directions: tilt from level to upside down (half: to on its side) while it
                // spins about up eight times over one turn, then again from the start.
                let u = (t / TURN.as_secs_f64()).fract();
                let tilt = if full { PI * u } else { 0.5 * PI * u };
                let spin = 16.0 * PI * u;
                let rate = 16.0 * PI / TURN.as_secs_f64();
                (mul(&rz(spin), &rx(tilt)), [0.0, 0.0, rate])
            }
        }
    }

    /// One raw sample of sensor `i` at `at`, in its unit, with its true error and noise.
    fn raw(&mut self, i: usize, at: Instant) -> [f64; 3] {
        let (world_from_board, rate) = self.pose(at);
        let board_from_world = transpose(&world_from_board);
        let truth = match i {
            0 => mulv(&board_from_world, [0.0, 0.0, G]),
            1 => rate,
            _ => mulv(&board_from_world, EARTH),
        };
        let (bias, scale) = TRUE_ERROR[i];
        let v = mulv(&scale, truth);
        [0, 1, 2].map(|k| v[k] + bias[k] + NOISE[i] * self.gauss())
    }

    fn gauss(&mut self) -> f64 {
        // Sum of uniforms (Irwin-Hall, 12 terms): mean 0, deviation 1. Deterministic.
        let mut s = 0.0;
        for _ in 0..12 {
            self.noise ^= self.noise << 13;
            self.noise ^= self.noise >> 7;
            self.noise ^= self.noise << 17;
            s += (self.noise >> 11) as f64 / (1u64 << 53) as f64;
        }
        s - 6.0
    }
}

/// corrected = matrix · (raw − offset).
pub fn apply(values: &[f64; 12], raw: [f64; 3]) -> [f64; 3] {
    let d = [raw[0] - values[0], raw[1] - values[1], raw[2] - values[2]];
    mulv(&matrix(values), d)
}

/// FNV-1a 32 over the twelve values as f32, little endian; 0 is given as 1.
pub fn id_of(values: &[f64; 12]) -> u32 {
    let mut h: u32 = 0x811c_9dc5;
    for v in values {
        for b in (*v as f32).to_le_bytes() {
            h ^= u32::from(b);
            h = h.wrapping_mul(0x0100_0193);
        }
    }
    if h == 0 { 1 } else { h }
}

fn matrix(v: &[f64; 12]) -> M3 {
    [[v[3], v[4], v[5]], [v[6], v[7], v[8]], [v[9], v[10], v[11]]]
}

const IDENTITY: M3 = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
/// World from board for each face up: +x, −x, +y, −y, +z, −z.
const FACES: [M3; 6] = [
    [[0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]],
    [[0.0, 0.0, 1.0], [0.0, 1.0, 0.0], [-1.0, 0.0, 0.0]],
    [[1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]],
    [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, -1.0, 0.0]],
    IDENTITY,
    [[1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, -1.0]],
];

fn rz(a: f64) -> M3 {
    [
        [a.cos(), -a.sin(), 0.0],
        [a.sin(), a.cos(), 0.0],
        [0.0, 0.0, 1.0],
    ]
}
fn rx(a: f64) -> M3 {
    [
        [1.0, 0.0, 0.0],
        [0.0, a.cos(), -a.sin()],
        [0.0, a.sin(), a.cos()],
    ]
}
fn mul(a: &M3, b: &M3) -> M3 {
    [0, 1, 2].map(|i| [0, 1, 2].map(|j| (0..3).map(|k| a[i][k] * b[k][j]).sum()))
}
fn mulv(a: &M3, v: [f64; 3]) -> [f64; 3] {
    [0, 1, 2].map(|i| a[i][0] * v[0] + a[i][1] * v[1] + a[i][2] * v[2])
}
fn transpose(a: &M3) -> M3 {
    [0, 1, 2].map(|i| [0, 1, 2].map(|j| a[j][i]))
}
fn det(m: &M3) -> f64 {
    m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
        - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
        + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn identity_settings(sensor: &str) -> Value {
        let v = [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
        Value::Object(
            KEYS.iter()
                .zip(v)
                .map(|(k, v)| (format!("{sensor}_{k}"), json!(v)))
                .collect(),
        )
    }

    #[test]
    fn a_stream_gives_batches_per_sensor_and_lapses_without_renewal() {
        let mut imu = ImuCal::default();
        assert!(
            imu.batches(Instant::now()).is_empty(),
            "no stream, no batches"
        );
        let started = imu
            .answer("imu.stream.start", &json!({ "lease_ms": 600 }))
            .unwrap()
            .unwrap();
        assert_eq!(started["sensors"]["mag"]["unit"], "T");
        let now = Instant::now();
        let first = imu.batches(now);
        assert_eq!(
            first
                .iter()
                .map(|b| b["sensor"].as_str().unwrap())
                .collect::<Vec<_>>(),
            SENSORS
        );
        assert_eq!(
            first[0]["x"].as_array().unwrap().len(),
            10,
            "100 Hz over 100 ms"
        );
        assert!(
            imu.batches(now + Duration::from_millis(50)).is_empty(),
            "not due yet"
        );
        assert!(
            imu.batches(now + Duration::from_millis(900)).is_empty(),
            "the lease lapsed"
        );
    }

    #[test]
    fn still_flat_reads_gravity_on_z_through_the_true_error() {
        let mut imu = ImuCal::default();
        imu.answer("imu.stream.start", &json!({})).unwrap().unwrap();
        let b = &imu.batches(Instant::now())[0];
        let z = b["z"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_f64().unwrap())
            .sum::<f64>()
            / 10.0;
        assert!((z - (1.007 * G + 0.21)).abs() < 0.05, "{z}");
    }

    #[test]
    fn set_corrects_the_batches_and_gives_its_id_and_clear_takes_it_away() {
        let mut imu = ImuCal::default();
        let got = imu
            .answer(
                "imu.calibration.set",
                &json!({ "sensor": "gyro", "settings": identity_settings("gyro") }),
            )
            .unwrap()
            .unwrap();
        let id = got["sensors"]["gyro"]["cal_id"].as_u64().unwrap();
        assert_ne!(id, 0);
        assert_eq!(
            id,
            u64::from(id_of(&[
                0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0
            ]))
        );
        assert_eq!(got["mode"], "6axis");
        imu.answer("imu.stream.start", &json!({})).unwrap().unwrap();
        assert_eq!(
            imu.batches(Instant::now())[1]["cal_id"].as_u64().unwrap(),
            id
        );
        let cleared = imu
            .answer("imu.calibration.clear", &json!({ "sensor": "gyro" }))
            .unwrap()
            .unwrap();
        assert_eq!(cleared["sensors"]["gyro"]["cal_id"], 0);
        let mag = imu
            .answer(
                "imu.calibration.set",
                &json!({ "sensor": "mag", "settings": identity_settings("mag") }),
            )
            .unwrap()
            .unwrap();
        assert_eq!(mag["mode"], "9axis");
    }

    #[test]
    fn a_bad_setting_is_refused_with_its_reason() {
        let mut imu = ImuCal::default();
        let mut s = identity_settings("accel");
        s["accel_cal_matrix_zz"] = json!(5.0);
        let e = imu
            .answer(
                "imu.calibration.set",
                &json!({ "sensor": "accel", "settings": s }),
            )
            .unwrap()
            .unwrap_err();
        assert!(e.contains("determinant"), "{e}");
        s.as_object_mut().unwrap().remove("accel_cal_offset_y");
        let e = imu
            .answer(
                "imu.calibration.set",
                &json!({ "sensor": "accel", "settings": s }),
            )
            .unwrap()
            .unwrap_err();
        assert!(e.contains("accel_cal_offset_y"), "{e}");
        imu.has_mag = false;
        let e = imu
            .answer("imu.calibration.clear", &json!({ "sensor": "mag" }))
            .unwrap()
            .unwrap_err();
        assert!(e.contains("no mag"), "{e}");
        assert_eq!(
            imu.answer("imu.calibration.get", &json!({}))
                .unwrap()
                .unwrap()["sensors"]["mag"]["present"],
            false
        );
    }

    #[test]
    fn each_face_puts_gravity_on_its_axis_and_a_full_turn_points_the_field_everywhere() {
        let mut imu = ImuCal::default();
        let now = Instant::now();
        for (f, (axis, sign)) in [
            (0, 1.0),
            (0, -1.0),
            (1, 1.0),
            (1, -1.0),
            (2, 1.0),
            (2, -1.0),
        ]
        .into_iter()
        .enumerate()
        {
            imu.set_motion(Motion::Face(f));
            let (w, _) = imu.pose(now);
            let up = mulv(&transpose(&w), [0.0, 0.0, 1.0]);
            assert!((up[axis] - sign).abs() < 1e-9, "face {f}: {up:?}");
        }
        for (full, want_down) in [(true, true), (false, false)] {
            imu.set_motion(Motion::Turn { full });
            let start = imu.since;
            let most_down = (0..240)
                .map(|k| {
                    let (w, _) = imu.pose(start + TURN.mul_f64(k as f64 / 240.0));
                    mulv(&transpose(&w), [0.0, 0.0, 1.0])[2]
                })
                .fold(f64::MAX, f64::min);
            assert_eq!(most_down < -0.9, want_down, "full {full}: {most_down}");
        }
        assert_eq!(Motion::parse("face:-y"), Some(Motion::Face(3)));
        assert_eq!(
            Motion::parse("turn-half"),
            Some(Motion::Turn { full: false })
        );
    }
}
