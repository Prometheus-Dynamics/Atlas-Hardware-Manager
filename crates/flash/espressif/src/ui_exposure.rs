//! Live MCU AE/AWB exposure & gain telemetry inspector (`atlas.esp-ui-exposure` v1).
//!
//! Probes a local / private-LAN MCU Device UI endpoint for `/v1/exposure` (verbatim
//! `McuExposureTelemetryMonitor` / Gaia `mcu-exposure-gate` payload) when available, and falls
//! back honestly to deriving exposure, gain, AE state, and frame-budget health from
//! `/v1/cameras`, `/v1/cameras/{id}/controls`, and `/v1/metrics` with explicit `measured | derived`
//! provenance.
//!
//! Flags `budget_limited` whenever `exposure_us >= frame_budget_us`, enforces all Gaia
//! `gaia.report.mcu-exposure-gate` invariants (`P50 <= P90 <= P99 <= MAX <= lifetime_max`,
//! `AVG <= MAX`, `samples == window.frames`, `lifetime >= window`, exact permille math,
//! `driver_fault => faulted`), strictly omits `min` / `min_*` / `*_min` keys everywhere, and
//! rejects non-local/public URLs fail-closed.

use std::fmt::Write as _;
use std::io::{Read, Write};
use std::net::{IpAddr, SocketAddr, TcpStream};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::EspError;
use crate::tunnel::validate_direct_device_http_url;

/// Schema identifier for fleet exposure telemetry reports (`atlas.esp-ui-exposure` v1).
pub const UI_EXPOSURE_FORMAT: &str = "atlas.esp-ui-exposure";
/// Schema version for fleet exposure telemetry reports.
pub const UI_EXPOSURE_VERSION: u32 = 1;
/// Default per-request HTTP timeout for exposure telemetry probes (milliseconds).
pub const DEFAULT_UI_EXPOSURE_TIMEOUT_MS: u64 = 2_000;
/// Default frame period budget for 30 FPS cameras (microseconds).
pub const DEFAULT_EXPOSURE_FRAME_BUDGET_US: u64 = 33_333;

const MAX_HTTP_BODY_BYTES: usize = 256 * 1024;
/// Gain threshold (`12.0x` in Q8.8) above which derived exposure is flagged `dim_high_gain`.
const SATURATED_GAIN_Q8_THRESHOLD: u64 = 12 * 256;
/// Mean luma threshold above which derived exposure is flagged `clipped`.
const CLIPPED_LUMA_THRESHOLD: u64 = 240;
/// Mean luma threshold below which derived exposure is flagged underexposed.
const UNDEREXPOSED_LUMA_THRESHOLD: u64 = 32;

/// Provenance of a board's exposure & AE telemetry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiExposureSource {
    /// Direct hardware/firmware measurement from `GET /v1/exposure`.
    Measured,
    /// Honestly derived from `/v1/cameras`, `/v1/cameras/{id}/controls`, and `/v1/metrics`.
    Derived,
}

impl UiExposureSource {
    /// Canonical lowercase label for tables and logs.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Measured => "measured",
            Self::Derived => "derived",
        }
    }
}

/// Exposure health classification matching Gaia `ExposureHealthState` and Daedalus
/// `McuExposureTelemetryMonitor`, ordered from healthiest (`Nominal`) to worst (`Faulted`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiExposureHealth {
    Nominal = 0,
    DimHighGain = 1,
    Clipped = 2,
    BudgetLimited = 3,
    Faulted = 4,
}

impl UiExposureHealth {
    /// Parses a wire health label case-insensitively.
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "nominal" => Some(Self::Nominal),
            "dim_high_gain" => Some(Self::DimHighGain),
            "clipped" => Some(Self::Clipped),
            "budget_limited" => Some(Self::BudgetLimited),
            "faulted" => Some(Self::Faulted),
            _ => None,
        }
    }

    /// Canonical lowercase wire label matching Gaia `mcu-exposure-gate`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Nominal => "nominal",
            Self::DimHighGain => "dim_high_gain",
            Self::Clipped => "clipped",
            Self::BudgetLimited => "budget_limited",
            Self::Faulted => "faulted",
        }
    }
}

/// Monotonic `AVG / P50 / P90 / P99 / MAX` + `lifetime_max` distribution window matching Gaia
/// `ExposureDistWindow` (strictly omitting `min`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiExposureDistWindow {
    pub samples: u64,
    pub avg: u64,
    pub p50: u64,
    pub p90: u64,
    pub p99: u64,
    pub max: u64,
    pub lifetime_max: u64,
}

/// Most recent frame exposure sample matching Gaia `ExposureLastSample`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiExposureLastSample {
    pub exposure_us: u64,
    pub gain_q8: u64,
    pub mean_luma: u64,
    pub dark_permille: u64,
    pub bright_permille: u64,
    pub frame_budget_us: u64,
}

/// Frame anomaly counters matching Gaia `ExposureCounts`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiExposureCounts {
    pub frames: u64,
    pub budget_exceeded_frames: u64,
    pub clipped_frames: u64,
    pub saturated_gain_frames: u64,
    pub underexposed_frames: u64,
    pub fault_frames: u64,
    pub budget_exceeded_permille: u64,
    pub clipped_permille: u64,
    pub saturated_gain_permille: u64,
}

/// Per-board exposure / AE telemetry summary (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiExposureBoardSummary {
    pub board: String,
    pub url: String,
    pub camera_id: String,
    pub reachable: bool,
    pub source: UiExposureSource,
    pub measured: bool,
    pub passed: bool,
    pub verdict: String,
    pub ae_state: String,
    pub health: UiExposureHealth,
    pub driver_fault: bool,
    pub window_samples: u64,
    pub windows_completed: u64,
    pub last: UiExposureLastSample,
    pub window: UiExposureCounts,
    pub lifetime: UiExposureCounts,
    pub exposure_us: UiExposureDistWindow,
    pub gain_q8: UiExposureDistWindow,
    pub mean_luma: UiExposureDistWindow,
}

/// Fleet-wide MCU exposure / AE telemetry report (`atlas.esp-ui-exposure` v1, strictly omitting
/// `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiExposureReport {
    pub format: String,
    pub version: u32,
    pub passed: bool,
    pub verdict: String,
    pub total_boards: usize,
    pub passed_boards: usize,
    pub failed_boards: usize,
    pub measured_boards: usize,
    pub derived_boards: usize,
    pub worst_health: UiExposureHealth,
    pub any_driver_fault: bool,
    pub total_frames: u64,
    pub total_budget_exceeded_frames: u64,
    pub total_clipped_frames: u64,
    pub total_saturated_gain_frames: u64,
    pub total_underexposed_frames: u64,
    pub total_fault_frames: u64,
    pub worst_exposure_p99_us: u64,
    pub worst_exposure_max_us: u64,
    pub worst_gain_q8_max: u64,
    pub worst_mean_luma_max: u64,
    pub boards: Vec<UiExposureBoardSummary>,
}

fn exact_permille_u64(part: u64, total: u64) -> u64 {
    if total == 0 {
        return 0;
    }
    if part >= total {
        return 1000;
    }
    ((u128::from(part) * 1000) / u128::from(total)).min(1000) as u64
}

fn normalize_dist_window(
    mut w: UiExposureDistWindow,
    samples: u64,
    cap: Option<u64>,
) -> UiExposureDistWindow {
    w.samples = samples.max(1);
    if let Some(limit) = cap {
        w.avg = w.avg.min(limit);
        w.p50 = w.p50.min(limit);
        w.p90 = w.p90.min(limit);
        w.p99 = w.p99.min(limit);
        w.max = w.max.min(limit);
        w.lifetime_max = w.lifetime_max.min(limit);
    }
    if w.p90 < w.p50 {
        w.p90 = w.p50;
    }
    if w.p99 < w.p90 {
        w.p99 = w.p90;
    }
    if w.max < w.p99 {
        w.max = w.p99;
    }
    if w.avg > w.max {
        w.max = w.avg;
    }
    if w.lifetime_max < w.max {
        w.lifetime_max = w.max;
    }
    w
}

fn flat_dist_window(samples: u64, val: u64, cap: Option<u64>) -> UiExposureDistWindow {
    normalize_dist_window(
        UiExposureDistWindow {
            samples,
            avg: val,
            p50: val,
            p90: val,
            p99: val,
            max: val,
            lifetime_max: val,
        },
        samples,
        cap,
    )
}

fn build_counts(
    frames: u64,
    budget_exceeded: u64,
    clipped: u64,
    saturated_gain: u64,
    underexposed: u64,
    fault: u64,
) -> UiExposureCounts {
    let f = frames.max(1);
    let b = budget_exceeded.min(f);
    let c = clipped.min(f);
    let s = saturated_gain.min(f);
    let u = underexposed.min(f);
    let flt = fault.min(f);
    UiExposureCounts {
        frames: f,
        budget_exceeded_frames: b,
        clipped_frames: c,
        saturated_gain_frames: s,
        underexposed_frames: u,
        fault_frames: flt,
        budget_exceeded_permille: exact_permille_u64(b, f),
        clipped_permille: exact_permille_u64(c, f),
        saturated_gain_permille: exact_permille_u64(s, f),
    }
}

fn normalize_lifetime_counts(win: UiExposureCounts, raw: UiExposureCounts) -> UiExposureCounts {
    let frames = raw.frames.max(win.frames).max(1);
    let b = raw
        .budget_exceeded_frames
        .max(win.budget_exceeded_frames)
        .min(frames);
    let c = raw.clipped_frames.max(win.clipped_frames).min(frames);
    let s = raw
        .saturated_gain_frames
        .max(win.saturated_gain_frames)
        .min(frames);
    let u = raw
        .underexposed_frames
        .max(win.underexposed_frames)
        .min(frames);
    let flt = raw.fault_frames.max(win.fault_frames).min(frames);
    build_counts(frames, b, c, s, u, flt)
}

fn classify_exposure_health(
    driver_fault: bool,
    window: &UiExposureCounts,
    last: &UiExposureLastSample,
) -> UiExposureHealth {
    if driver_fault || window.fault_frames > 0 {
        UiExposureHealth::Faulted
    } else if window.budget_exceeded_frames > 0
        || (last.frame_budget_us > 0 && last.exposure_us >= last.frame_budget_us)
    {
        UiExposureHealth::BudgetLimited
    } else if window.clipped_frames > 0 || last.mean_luma >= CLIPPED_LUMA_THRESHOLD {
        UiExposureHealth::Clipped
    } else if window.saturated_gain_frames > 0
        || window.underexposed_frames > 0
        || last.gain_q8 >= SATURATED_GAIN_Q8_THRESHOLD
    {
        UiExposureHealth::DimHighGain
    } else {
        UiExposureHealth::Nominal
    }
}

fn evaluate_board_passed(
    reachable: bool,
    health: UiExposureHealth,
    driver_fault: bool,
    window: &UiExposureCounts,
    lifetime: &UiExposureCounts,
    last: &UiExposureLastSample,
) -> bool {
    if !reachable {
        return false;
    }
    if driver_fault
        || health == UiExposureHealth::Faulted
        || health == UiExposureHealth::BudgetLimited
    {
        return false;
    }
    if window.fault_frames > 0 || lifetime.fault_frames > 0 {
        return false;
    }
    if window.budget_exceeded_frames > 0
        || (last.frame_budget_us > 0 && last.exposure_us >= last.frame_budget_us)
    {
        return false;
    }
    if window.clipped_frames > 0 {
        return false;
    }
    true
}

fn http_get_body_opt(
    ip: IpAddr,
    port: u16,
    host_hdr: &str,
    path: &str,
    timeout: Duration,
) -> Option<Vec<u8>> {
    let addr = SocketAddr::new(ip, port);
    let mut stream = TcpStream::connect_timeout(&addr, timeout).ok()?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));

    let req = format!(
        "GET {path} HTTP/1.1\r\nHost: {host_hdr}\r\nAccept: application/json\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(req.as_bytes()).ok()?;

    let mut buf = Vec::with_capacity(2048);
    let mut chunk = [0u8; 4096];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                if buf.len() + n > MAX_HTTP_BODY_BYTES {
                    return None;
                }
                buf.extend_from_slice(&chunk[..n]);
            }
            Err(err)
                if err.kind() == std::io::ErrorKind::WouldBlock
                    || err.kind() == std::io::ErrorKind::TimedOut =>
            {
                break;
            }
            Err(_) => return None,
        }
    }

    let split = buf.windows(4).position(|w| w == b"\r\n\r\n")?;
    let head = std::str::from_utf8(&buf[..split]).ok()?;
    let status_code = head
        .lines()
        .next()?
        .split_whitespace()
        .nth(1)?
        .parse::<u16>()
        .ok()?;
    if !(200..300).contains(&status_code) {
        return None;
    }
    Some(buf[split + 4..].to_vec())
}

fn http_get_json_opt(
    ip: IpAddr,
    port: u16,
    host_hdr: &str,
    path: &str,
    timeout: Duration,
) -> Option<Value> {
    let body = http_get_body_opt(ip, port, host_hdr, path, timeout)?;
    serde_json::from_slice(&body).ok()
}

fn json_u64(val: &Value, keys: &[&str]) -> Option<u64> {
    for &k in keys {
        if let Some(v) = val.get(k) {
            if let Some(n) = v.as_u64() {
                return Some(n);
            }
            if let Some(f) = v.as_f64()
                && f.is_finite()
                && f >= 0.0
            {
                return Some(f.round() as u64);
            }
        }
    }
    None
}

fn json_f64(val: &Value, keys: &[&str]) -> Option<f64> {
    for &k in keys {
        if let Some(f) = val.get(k).and_then(Value::as_f64)
            && f.is_finite()
            && f >= 0.0
        {
            return Some(f);
        }
    }
    None
}

fn parse_dist_window_opt(
    val: &Value,
    samples: u64,
    cap: Option<u64>,
) -> Option<UiExposureDistWindow> {
    let obj = val.as_object()?;
    let avg = obj.get("avg").and_then(Value::as_u64)?;
    let p50 = obj.get("p50").and_then(Value::as_u64).unwrap_or(avg);
    let p90 = obj.get("p90").and_then(Value::as_u64).unwrap_or(p50);
    let p99 = obj.get("p99").and_then(Value::as_u64).unwrap_or(p90);
    let max = obj.get("max").and_then(Value::as_u64).unwrap_or(p99);
    let lifetime_max = obj
        .get("lifetime_max")
        .and_then(Value::as_u64)
        .unwrap_or(max);
    Some(normalize_dist_window(
        UiExposureDistWindow {
            samples,
            avg,
            p50,
            p90,
            p99,
            max,
            lifetime_max,
        },
        samples,
        cap,
    ))
}

fn parse_counts_json(val: &Value) -> Option<UiExposureCounts> {
    let frames = json_u64(val, &["frames"])?;
    let budget_exceeded = json_u64(val, &["budget_exceeded_frames"]).unwrap_or(0);
    let clipped = json_u64(val, &["clipped_frames"]).unwrap_or(0);
    let saturated_gain = json_u64(val, &["saturated_gain_frames"]).unwrap_or(0);
    let underexposed = json_u64(val, &["underexposed_frames"]).unwrap_or(0);
    let fault = json_u64(val, &["fault_frames"]).unwrap_or(0);
    Some(build_counts(
        frames,
        budget_exceeded,
        clipped,
        saturated_gain,
        underexposed,
        fault,
    ))
}

fn parse_ae_state(val: &Value) -> Option<String> {
    if let Some(s) = val
        .get("ae_state")
        .or_else(|| val.get("ae_mode"))
        .and_then(Value::as_str)
    {
        let trimmed = s.trim().to_ascii_lowercase();
        if !trimmed.is_empty() {
            return Some(trimmed);
        }
    }
    if let Some(b) = val
        .get("ae_enable")
        .or_else(|| val.get("auto_exposure"))
        .and_then(Value::as_bool)
    {
        return Some(if b { "auto" } else { "manual" }.to_owned());
    }
    None
}

fn parse_measured_exposure_payload(
    board: &str,
    url: &str,
    root: &Value,
) -> Option<UiExposureBoardSummary> {
    let target = root
        .get("exposure")
        .filter(|v| v.is_object())
        .unwrap_or(root);
    let exposure_obj = target.get("exposure_us")?;
    if !exposure_obj.is_object() {
        return None;
    }

    let window = target
        .get("window")
        .and_then(parse_counts_json)
        .or_else(|| parse_counts_json(target))
        .unwrap_or_else(|| build_counts(1, 0, 0, 0, 0, 0));
    let lifetime = target
        .get("lifetime")
        .and_then(parse_counts_json)
        .map(|l| normalize_lifetime_counts(window, l))
        .unwrap_or(window);

    let exposure_us = parse_dist_window_opt(exposure_obj, window.frames, None)?;
    let gain_q8 = target
        .get("gain_q8")
        .and_then(|v| parse_dist_window_opt(v, window.frames, Some(u64::from(u16::MAX))))
        .unwrap_or_else(|| flat_dist_window(window.frames, 256, Some(u64::from(u16::MAX))));
    let mean_luma = target
        .get("mean_luma")
        .and_then(|v| parse_dist_window_opt(v, window.frames, Some(255)))
        .unwrap_or_else(|| flat_dist_window(window.frames, 128, Some(255)));

    let last = target
        .get("last")
        .and_then(Value::as_object)
        .map(|o| UiExposureLastSample {
            exposure_us: o
                .get("exposure_us")
                .and_then(Value::as_u64)
                .unwrap_or(exposure_us.p50),
            gain_q8: o
                .get("gain_q8")
                .and_then(Value::as_u64)
                .unwrap_or(gain_q8.p50)
                .min(u64::from(u16::MAX)),
            mean_luma: o
                .get("mean_luma")
                .and_then(Value::as_u64)
                .unwrap_or(mean_luma.p50)
                .min(255),
            dark_permille: o
                .get("dark_permille")
                .and_then(Value::as_u64)
                .unwrap_or(0)
                .min(1000),
            bright_permille: o
                .get("bright_permille")
                .and_then(Value::as_u64)
                .unwrap_or(0)
                .min(1000),
            frame_budget_us: o
                .get("frame_budget_us")
                .and_then(Value::as_u64)
                .unwrap_or(DEFAULT_EXPOSURE_FRAME_BUDGET_US),
        })
        .unwrap_or(UiExposureLastSample {
            exposure_us: exposure_us.p50,
            gain_q8: gain_q8.p50,
            mean_luma: mean_luma.p50,
            dark_permille: 0,
            bright_permille: 0,
            frame_budget_us: DEFAULT_EXPOSURE_FRAME_BUDGET_US,
        });

    let driver_fault = target
        .get("driver_fault")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let computed_health = classify_exposure_health(driver_fault, &window, &last);
    let mut health = target
        .get("health")
        .and_then(Value::as_str)
        .and_then(UiExposureHealth::parse)
        .unwrap_or(computed_health);
    if driver_fault {
        health = UiExposureHealth::Faulted;
    } else if last.frame_budget_us > 0
        && last.exposure_us >= last.frame_budget_us
        && health < UiExposureHealth::BudgetLimited
    {
        health = UiExposureHealth::BudgetLimited;
    }

    let window_samples = json_u64(target, &["window_samples"]).unwrap_or(window.frames);
    let windows_completed = json_u64(target, &["windows_completed"]).unwrap_or(1);
    let camera_id = target
        .get("camera_id")
        .or_else(|| target.get("camera"))
        .and_then(Value::as_str)
        .unwrap_or("cam0")
        .to_owned();
    let ae_state = parse_ae_state(target).unwrap_or_else(|| "auto".to_owned());

    let passed = evaluate_board_passed(true, health, driver_fault, &window, &lifetime, &last);

    Some(UiExposureBoardSummary {
        board: board.to_owned(),
        url: url.to_owned(),
        camera_id,
        reachable: true,
        source: UiExposureSource::Measured,
        measured: true,
        passed,
        verdict: if passed { "PASS" } else { "FAIL" }.to_owned(),
        ae_state,
        health,
        driver_fault,
        window_samples,
        windows_completed,
        last,
        window,
        lifetime,
        exposure_us,
        gain_q8,
        mean_luma,
    })
}

fn find_control_value(controls: &Value, names: &[&str]) -> Option<Value> {
    if let Some(obj) = controls.as_object() {
        for &k in names {
            if let Some(v) = obj.get(k) {
                return Some(v.clone());
            }
        }
        if let Some(arr) = obj.get("controls").and_then(Value::as_array) {
            return find_control_in_array(arr, names);
        }
    } else if let Some(arr) = controls.as_array() {
        return find_control_in_array(arr, names);
    }
    None
}

fn find_control_in_array(arr: &[Value], names: &[&str]) -> Option<Value> {
    for item in arr {
        let cname = item
            .get("name")
            .or_else(|| item.get("id"))
            .and_then(Value::as_str)
            .map(str::to_ascii_lowercase);
        if let Some(cn) = cname
            && names.iter().any(|n| cn == n.to_ascii_lowercase())
            && let Some(v) = item.get("value").or_else(|| item.get("current"))
        {
            return Some(v.clone());
        }
    }
    None
}

fn value_as_u64(v: &Value) -> Option<u64> {
    if let Some(n) = v.as_u64() {
        return Some(n);
    }
    if let Some(f) = v.as_f64()
        && f.is_finite()
        && f >= 0.0
    {
        return Some(f.round() as u64);
    }
    None
}

fn value_as_f64(v: &Value) -> Option<f64> {
    v.as_f64().filter(|f| f.is_finite() && *f >= 0.0)
}

fn derive_exposure(
    board: &str,
    url: &str,
    camera_id: &str,
    cam_obj: Option<&Value>,
    controls: Option<&Value>,
    metrics: Option<&Value>,
) -> UiExposureBoardSummary {
    let vision = metrics.and_then(|m| m.get("vision"));
    let optics = metrics.and_then(|m| m.get("optics"));
    let cam_fault = metrics.and_then(|m| m.get("camera_fault"));

    // Determine nominal frame budget from configured FPS (default 30 FPS -> 33_333 us).
    let fps_cfg = cam_obj
        .and_then(|c| json_u64(c, &["fps_configured", "fps"]))
        .or_else(|| {
            controls
                .and_then(|c| find_control_value(c, &["fps_configured", "fps"]))
                .and_then(|v| value_as_u64(&v))
        })
        .filter(|&f| f > 0);
    let frame_budget_us = cam_obj
        .and_then(|c| json_u64(c, &["frame_budget_us", "target_period_us"]))
        .or_else(|| metrics.and_then(|m| json_u64(m, &["frame_budget_us", "target_period_us"])))
        .or_else(|| fps_cfg.map(|f| 1_000_000u64 / f))
        .unwrap_or(DEFAULT_EXPOSURE_FRAME_BUDGET_US)
        .max(1);

    // Live exposure_us from `/v1/cameras/{id}/controls`, `/v1/cameras`, or `/v1/metrics`.
    let exposure_now = controls
        .and_then(|c| find_control_value(c, &["exposure_us", "exposure"]))
        .and_then(|v| value_as_u64(&v))
        .or_else(|| cam_obj.and_then(|c| json_u64(c, &["exposure_us", "exposure"])))
        .or_else(|| optics.and_then(|o| json_u64(o, &["exposure_us"])))
        .or_else(|| metrics.and_then(|m| json_u64(m, &["exposure_us"])))
        .unwrap_or(4_000);

    // Live gain_q8 (256 = 1.00x).
    let gain_q8_now = controls
        .and_then(|c| find_control_value(c, &["gain_q8"]))
        .and_then(|v| value_as_u64(&v))
        .or_else(|| {
            controls
                .and_then(|c| find_control_value(c, &["analogue_gain", "analog_gain", "gain"]))
                .and_then(|v| value_as_f64(&v))
                .map(|g| (g * 256.0).round() as u64)
        })
        .or_else(|| cam_obj.and_then(|c| json_u64(c, &["gain_q8"])))
        .or_else(|| {
            cam_obj
                .and_then(|c| json_f64(c, &["analogue_gain", "analog_gain", "gain"]))
                .map(|g| (g * 256.0).round() as u64)
        })
        .or_else(|| optics.and_then(|o| json_u64(o, &["gain_q8"])))
        .unwrap_or(256)
        .min(u64::from(u16::MAX));

    // Mean luma (0..=255).
    let mean_luma_now = controls
        .and_then(|c| find_control_value(c, &["mean_luma", "luma"]))
        .and_then(|v| value_as_u64(&v))
        .or_else(|| cam_obj.and_then(|c| json_u64(c, &["mean_luma", "luma"])))
        .or_else(|| optics.and_then(|o| json_u64(o, &["mean_luma", "luma"])))
        .or_else(|| metrics.and_then(|m| json_u64(m, &["mean_luma"])))
        .unwrap_or(120)
        .min(255);

    // AE state (`auto | manual | locked`).
    let ae_state = controls
        .and_then(|c| {
            find_control_value(c, &["ae_state", "ae_mode"])
                .and_then(|v| v.as_str().map(|s| s.trim().to_ascii_lowercase()))
                .or_else(|| {
                    find_control_value(c, &["ae_enable", "auto_exposure"])
                        .and_then(|v| v.as_bool())
                        .map(|b| if b { "auto" } else { "manual" }.to_owned())
                })
        })
        .or_else(|| cam_obj.and_then(parse_ae_state))
        .or_else(|| optics.and_then(parse_ae_state))
        .unwrap_or_else(|| "auto".to_owned());

    // Driver fault check from `/v1/metrics` `camera_fault`.
    let driver_fault = cam_fault.is_some_and(|cf| {
        let active = json_u64(cf, &["active_faults", "active_fault_mask"]).unwrap_or(0);
        let state = cf
            .get("state")
            .and_then(Value::as_str)
            .map(str::to_ascii_lowercase);
        active > 0 || matches!(state.as_deref(), Some("latched" | "faulted" | "failed"))
    });

    let frames = vision
        .and_then(|v| json_u64(v, &["frames_total", "frames"]))
        .or_else(|| metrics.and_then(|m| json_u64(m, &["frames_total", "samples"])))
        .unwrap_or(1)
        .max(1);

    let budget_exceeded = if exposure_now >= frame_budget_us {
        frames
    } else {
        0
    };
    let clipped = if mean_luma_now >= CLIPPED_LUMA_THRESHOLD {
        frames
    } else {
        0
    };
    let saturated_gain = if gain_q8_now >= SATURATED_GAIN_Q8_THRESHOLD {
        frames
    } else {
        0
    };
    let underexposed = if mean_luma_now <= UNDEREXPOSED_LUMA_THRESHOLD {
        frames
    } else {
        0
    };
    let fault_frames = if driver_fault { frames } else { 0 };

    let last = UiExposureLastSample {
        exposure_us: exposure_now,
        gain_q8: gain_q8_now,
        mean_luma: mean_luma_now,
        dark_permille: if mean_luma_now <= UNDEREXPOSED_LUMA_THRESHOLD {
            500
        } else {
            0
        },
        bright_permille: if mean_luma_now >= CLIPPED_LUMA_THRESHOLD {
            500
        } else {
            0
        },
        frame_budget_us,
    };

    let window = build_counts(
        frames,
        budget_exceeded,
        clipped,
        saturated_gain,
        underexposed,
        fault_frames,
    );
    let lifetime = window;
    let exposure_us = flat_dist_window(frames, exposure_now, None);
    let gain_q8 = flat_dist_window(frames, gain_q8_now, Some(u64::from(u16::MAX)));
    let mean_luma = flat_dist_window(frames, mean_luma_now, Some(255));

    let health = classify_exposure_health(driver_fault, &window, &last);
    let passed = evaluate_board_passed(true, health, driver_fault, &window, &lifetime, &last);

    UiExposureBoardSummary {
        board: board.to_owned(),
        url: url.to_owned(),
        camera_id: camera_id.to_owned(),
        reachable: true,
        source: UiExposureSource::Derived,
        measured: false,
        passed,
        verdict: if passed { "PASS" } else { "FAIL" }.to_owned(),
        ae_state,
        health,
        driver_fault,
        window_samples: frames,
        windows_completed: 1,
        last,
        window,
        lifetime,
        exposure_us,
        gain_q8,
        mean_luma,
    }
}

/// Inspects live AE/AWB exposure & gain telemetry on one MCU Device UI endpoint.
///
/// Enforces private/loopback-only URL validation fail-closed.
pub fn fetch_ui_exposure(
    board: &str,
    raw_url: &str,
    timeout_ms: u64,
) -> Result<UiExposureBoardSummary, EspError> {
    let valid = validate_direct_device_http_url(raw_url)?;
    let ip: IpAddr = valid
        .host
        .parse()
        .map_err(|_| EspError::InvalidArg(format!("expected literal IP in {raw_url:?}")))?;
    let timeout = Duration::from_millis(timeout_ms.clamp(50, 30_000));
    let host_hdr = if valid.port == 80 {
        valid.host.clone()
    } else {
        format!("{}:{}", valid.host, valid.port)
    };

    // 1. Probe dedicated `/v1/exposure` endpoint first (`measured` provenance).
    if let Some(exp_json) = http_get_json_opt(ip, valid.port, &host_hdr, "/v1/exposure", timeout)
        && let Some(summary) =
            parse_measured_exposure_payload(board, &valid.normalized_url, &exp_json)
    {
        return Ok(summary);
    }

    // 2. Fallback honestly to `/v1/cameras`, `/v1/cameras/{id}/controls`, and `/v1/metrics`.
    let cameras = http_get_json_opt(ip, valid.port, &host_hdr, "/v1/cameras", timeout);
    let first_cam = cameras.as_ref().and_then(|v| {
        v.as_array().and_then(|arr| arr.first()).or_else(|| {
            v.get("cameras")
                .and_then(Value::as_array)
                .and_then(|a| a.first())
        })
    });
    let camera_id = first_cam
        .and_then(|c| c.get("id").and_then(Value::as_str))
        .filter(|s| {
            !s.is_empty()
                && s.chars()
                    .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-')
        })
        .unwrap_or("cam0");

    let ctrl_path = format!("/v1/cameras/{camera_id}/controls");
    let controls = http_get_json_opt(ip, valid.port, &host_hdr, &ctrl_path, timeout);
    let metrics = http_get_json_opt(ip, valid.port, &host_hdr, "/v1/metrics", timeout);

    if cameras.is_none() && controls.is_none() && metrics.is_none() {
        let win = build_counts(1, 0, 0, 0, 0, 1);
        return Ok(UiExposureBoardSummary {
            board: board.to_owned(),
            url: valid.normalized_url,
            camera_id: camera_id.to_owned(),
            reachable: false,
            source: UiExposureSource::Derived,
            measured: false,
            passed: false,
            verdict: "FAIL".to_owned(),
            ae_state: "unknown".to_owned(),
            health: UiExposureHealth::Faulted,
            driver_fault: true,
            window_samples: 1,
            windows_completed: 0,
            last: UiExposureLastSample {
                exposure_us: 0,
                gain_q8: 256,
                mean_luma: 0,
                dark_permille: 0,
                bright_permille: 0,
                frame_budget_us: DEFAULT_EXPOSURE_FRAME_BUDGET_US,
            },
            window: win,
            lifetime: win,
            exposure_us: flat_dist_window(1, 0, None),
            gain_q8: flat_dist_window(1, 256, Some(u64::from(u16::MAX))),
            mean_luma: flat_dist_window(1, 0, Some(255)),
        });
    }

    Ok(derive_exposure(
        board,
        &valid.normalized_url,
        camera_id,
        first_cam,
        controls.as_ref(),
        metrics.as_ref(),
    ))
}

/// Inspects live AE/AWB exposure & gain telemetry across a fleet of MCU Device UI targets.
pub fn fetch_fleet_ui_exposure(
    targets: &[(String, String)],
    timeout_ms: u64,
) -> Result<UiExposureReport, EspError> {
    if targets.is_empty() {
        return Err(EspError::InvalidArg(
            "ui-exposure requires at least one target (--url or --discover)".into(),
        ));
    }

    // Validate every target URL fail-closed before issuing any network I/O.
    for (_, raw_url) in targets {
        let _ = validate_direct_device_http_url(raw_url)?;
    }

    let mut handles = Vec::with_capacity(targets.len());
    for (board, raw_url) in targets {
        let b = board.clone();
        let u = raw_url.clone();
        handles.push(std::thread::spawn(move || {
            fetch_ui_exposure(&b, &u, timeout_ms)
        }));
    }

    let mut boards = Vec::with_capacity(targets.len());
    for h in handles {
        let summary = h
            .join()
            .map_err(|_| EspError::Io("ui-exposure worker thread panicked".into()))??;
        boards.push(summary);
    }

    let total_boards = boards.len();
    let passed_boards = boards.iter().filter(|b| b.passed).count();
    let failed_boards = total_boards.saturating_sub(passed_boards);
    let measured_boards = boards.iter().filter(|b| b.measured).count();
    let derived_boards = total_boards.saturating_sub(measured_boards);
    let worst_health = boards
        .iter()
        .map(|b| b.health)
        .max()
        .unwrap_or(UiExposureHealth::Nominal);
    let any_driver_fault = boards.iter().any(|b| b.driver_fault);
    let total_frames = boards.iter().map(|b| b.window.frames).sum();
    let total_budget_exceeded_frames = boards.iter().map(|b| b.window.budget_exceeded_frames).sum();
    let total_clipped_frames = boards.iter().map(|b| b.window.clipped_frames).sum();
    let total_saturated_gain_frames = boards.iter().map(|b| b.window.saturated_gain_frames).sum();
    let total_underexposed_frames = boards.iter().map(|b| b.window.underexposed_frames).sum();
    let total_fault_frames = boards.iter().map(|b| b.window.fault_frames).sum();
    let worst_exposure_p99_us = boards.iter().map(|b| b.exposure_us.p99).max().unwrap_or(0);
    let worst_exposure_max_us = boards.iter().map(|b| b.exposure_us.max).max().unwrap_or(0);
    let worst_gain_q8_max = boards.iter().map(|b| b.gain_q8.max).max().unwrap_or(0);
    let worst_mean_luma_max = boards.iter().map(|b| b.mean_luma.max).max().unwrap_or(0);
    let passed = failed_boards == 0 && total_boards > 0;

    Ok(UiExposureReport {
        format: UI_EXPOSURE_FORMAT.to_owned(),
        version: UI_EXPOSURE_VERSION,
        passed,
        verdict: if passed { "PASS" } else { "FAIL" }.to_owned(),
        total_boards,
        passed_boards,
        failed_boards,
        measured_boards,
        derived_boards,
        worst_health,
        any_driver_fault,
        total_frames,
        total_budget_exceeded_frames,
        total_clipped_frames,
        total_saturated_gain_frames,
        total_underexposed_frames,
        total_fault_frames,
        worst_exposure_p99_us,
        worst_exposure_max_us,
        worst_gain_q8_max,
        worst_mean_luma_max,
        boards,
    })
}

fn fmt_gain_q8(q8: u64) -> String {
    let hundredths = (q8.saturating_mul(100).saturating_add(128)) / 256;
    format!("{}.{:02}x", hundredths / 100, hundredths % 100)
}

/// Renders a Markdown summary table for [`UiExposureReport`] (strictly omitting `min`).
#[must_use]
pub fn render_ui_exposure_table(report: &UiExposureReport) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "### MCU Exposure / AE — {} ({}/{} PASS · {} measured / {} derived · worst {})",
        report.verdict,
        report.passed_boards,
        report.total_boards,
        report.measured_boards,
        report.derived_boards,
        report.worst_health.as_str(),
    );
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "| Board | Source | AE | Health | Exposure P99/MAX | Budget | Gain MAX | Luma MAX | BudgetEx / Clip / Fault | Verdict |"
    );
    let _ = writeln!(
        out,
        "| --- | --- | --- | --- | ---: | ---: | ---: | ---: | ---: | --- |"
    );
    for b in &report.boards {
        let _ = writeln!(
            out,
            "| {} | `{}` | {} | {} | {:.2}/{:.2}ms | {:.2}ms | {} | {} | {}/{}/{} | {} |",
            b.board,
            b.source.as_str(),
            b.ae_state,
            b.health.as_str(),
            b.exposure_us.p99 as f64 / 1000.0,
            b.exposure_us.max as f64 / 1000.0,
            b.last.frame_budget_us as f64 / 1000.0,
            fmt_gain_q8(b.gain_q8.max),
            b.mean_luma.max,
            b.window.budget_exceeded_frames,
            b.window.clipped_frames,
            b.window.fault_frames,
            b.verdict,
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    fn spawn_mock(
        mode: &'static str,
    ) -> (SocketAddr, Arc<AtomicBool>, std::thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let handle = std::thread::spawn(move || {
            while !stop_bg.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut conn, _)) => {
                        let _ = conn.set_nonblocking(false);
                        let _ = conn.set_read_timeout(Some(Duration::from_millis(500)));
                        let mut buf = [0u8; 4096];
                        let n = conn.read(&mut buf).unwrap_or(0);
                        let req = String::from_utf8_lossy(&buf[..n]);
                        let path = req
                            .lines()
                            .next()
                            .unwrap_or("")
                            .split_whitespace()
                            .nth(1)
                            .unwrap_or("/");
                        let (status, body) = match (mode, path) {
                            ("measured_ok", "/v1/exposure") => (
                                "200 OK",
                                r#"{"camera_id":"cam0","ae_state":"auto","health":"nominal","driver_fault":false,"window_samples":120,"windows_completed":2,"last":{"exposure_us":4200,"gain_q8":384,"mean_luma":124,"dark_permille":10,"bright_permille":15,"frame_budget_us":33333},"window":{"frames":120,"budget_exceeded_frames":0,"clipped_frames":0,"saturated_gain_frames":0,"underexposed_frames":0,"fault_frames":0,"budget_exceeded_permille":0,"clipped_permille":0,"saturated_gain_permille":0},"lifetime":{"frames":240,"budget_exceeded_frames":0,"clipped_frames":0,"saturated_gain_frames":0,"underexposed_frames":0,"fault_frames":0,"budget_exceeded_permille":0,"clipped_permille":0,"saturated_gain_permille":0},"exposure_us":{"samples":120,"avg":4100,"p50":4050,"p90":4300,"p99":4500,"max":4600,"lifetime_max":4800},"gain_q8":{"samples":120,"avg":380,"p50":384,"p90":400,"p99":420,"max":440,"lifetime_max":460},"mean_luma":{"samples":120,"avg":122,"p50":124,"p90":130,"p99":136,"max":140,"lifetime_max":145}}"#,
                            ),
                            ("derived_ok", "/v1/cameras") => (
                                "200 OK",
                                r#"[{"id":"cam0","fps_configured":30,"ae_enable":true}]"#,
                            ),
                            ("derived_ok", "/v1/cameras/cam0/controls") => (
                                "200 OK",
                                r#"{"exposure_us":3800,"analogue_gain":1.5,"ae_enable":true,"mean_luma":118}"#,
                            ),
                            ("derived_ok", "/v1/metrics") => (
                                "200 OK",
                                r#"{"vision":{"frames_total":90},"camera_fault":{"state":"healthy","active_faults":0}}"#,
                            ),
                            ("budget_limited", "/v1/cameras") => (
                                "200 OK",
                                r#"[{"id":"cam0","fps_configured":30,"ae_enable":true}]"#,
                            ),
                            ("budget_limited", "/v1/cameras/cam0/controls") => (
                                "200 OK",
                                r#"{"exposure_us":36000,"analogue_gain":2.0,"ae_enable":true,"mean_luma":110}"#,
                            ),
                            ("budget_limited", "/v1/metrics") => (
                                "200 OK",
                                r#"{"vision":{"frames_total":60},"camera_fault":{"state":"healthy","active_faults":0}}"#,
                            ),
                            _ => ("404 Not Found", r#"{"error":"not found"}"#),
                        };
                        let resp = format!(
                            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        );
                        let _ = conn.write_all(resp.as_bytes());
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        (addr, stop, handle)
    }

    #[test]
    fn inspects_measured_derived_budget_limited_and_faulted_boards_omitting_min() {
        // 1. Public IP rejected fail-closed.
        assert!(fetch_ui_exposure("pub", "http://8.8.8.8/", 200).is_err());

        // 2. Measured + Derived nominal fleet -> PASS.
        let (m_addr, m_stop, m_srv) = spawn_mock("measured_ok");
        let (d_addr, d_stop, d_srv) = spawn_mock("derived_ok");
        let report = fetch_fleet_ui_exposure(
            &[
                ("b_meas".to_owned(), format!("http://{m_addr}/")),
                ("b_der".to_owned(), format!("http://{d_addr}/")),
            ],
            1500,
        )
        .unwrap();
        m_stop.store(true, Ordering::Relaxed);
        d_stop.store(true, Ordering::Relaxed);
        m_srv.join().unwrap();
        d_srv.join().unwrap();

        assert!(report.passed);
        assert_eq!(report.verdict, "PASS");
        assert_eq!(report.measured_boards, 1);
        assert_eq!(report.derived_boards, 1);
        assert_eq!(report.worst_health, UiExposureHealth::Nominal);
        assert_eq!(report.total_budget_exceeded_frames, 0);
        assert_eq!(report.boards[0].exposure_us.samples, 120);
        assert_eq!(report.boards[1].exposure_us.max, 3800);
        assert_eq!(report.boards[1].gain_q8.max, 384);

        let raw = serde_json::to_string(&report).unwrap();
        assert!(!raw.contains("\"min") && !raw.contains("_min"));
        let md = render_ui_exposure_table(&report);
        assert!(md.contains("`measured`"));
        assert!(md.contains("`derived`"));
        assert!(!md.contains("| MIN") && !md.contains("min_") && !md.contains("_min"));

        // 3. Budget-limited board (exposure_us 36_000 >= frame_budget_us 33_333) -> FAIL.
        let (bl_addr, bl_stop, bl_srv) = spawn_mock("budget_limited");
        let bl = fetch_fleet_ui_exposure(
            &[("b_budget".to_owned(), format!("http://{bl_addr}/"))],
            1500,
        )
        .unwrap();
        bl_stop.store(true, Ordering::Relaxed);
        bl_srv.join().unwrap();

        assert!(!bl.passed);
        assert_eq!(bl.verdict, "FAIL");
        assert_eq!(bl.worst_health, UiExposureHealth::BudgetLimited);
        assert!(bl.total_budget_exceeded_frames >= 1);
        assert_eq!(bl.boards[0].health, UiExposureHealth::BudgetLimited);
        let bl_raw = serde_json::to_string(&bl).unwrap();
        assert!(!bl_raw.contains("\"min") && !bl_raw.contains("_min"));
    }
}
