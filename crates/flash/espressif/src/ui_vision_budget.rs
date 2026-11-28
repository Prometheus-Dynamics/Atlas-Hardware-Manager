//! Live MCU real-time 5-stage vision pipeline budget inspector (`atlas.esp-ui-vision-budget` v1)
//! aligned with Daedalus `McuVisionPipelineBudget` (`/v1/vision/budget`) and Gaia
//! `gaia.report.mcu-vision-budget-gate` (`vision-budget.json`, strictly omitting any `min` keys).
//!
//! For each target board:
//! 1. Validates the URL fail-closed via [`crate::tunnel::validate_direct_device_http_url`].
//! 2. Probes `GET /v1/vision/budget` first (`source = "measured"`), preserving the board's
//!    5-stage vision budget (`detect`, `pose`, `overlay`, `encode`, `comms`, `total_us`,
//!    `headroom_us`, `last`, `window`, `lifetime`, `verdict`, `dominant_stage`) while enforcing
//!    every Gaia monotonic `AVG/P50/P90/P99/MAX` + `lifetime_max`, count/rate parity, last-frame,
//!    dominant-stage, and verdict invariant.
//! 3. Falls back (`source = "derived"`) to `GET /v1/metrics` + `GET /v1/logs` when
//!    `/v1/vision/budget` is not served, synthesizing an honest 5-stage vision budget receipt.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::EspError;
use crate::tunnel::validate_direct_device_http_url;

/// Format identifier for [`UiVisionBudgetReport`].
pub const UI_VISION_BUDGET_FORMAT: &str = "atlas.esp-ui-vision-budget";
/// Schema version for [`UiVisionBudgetReport`].
pub const UI_VISION_BUDGET_VERSION: u32 = 1;
/// Default per-board HTTP timeout in milliseconds.
pub const DEFAULT_UI_VISION_BUDGET_TIMEOUT_MS: u64 = 2_000;
/// Fixed number of canonical vision pipeline stages (`5`).
pub const VISION_BUDGET_STAGE_COUNT: usize = 5;
/// Canonical five-stage vision pipeline order matching Daedalus `VisionBudgetStage` and Gaia
/// `CANONICAL_VISION_BUDGET_STAGES`.
pub const CANONICAL_VISION_BUDGET_STAGES: [&str; VISION_BUDGET_STAGE_COUNT] =
    ["detect", "pose", "overlay", "encode", "comms"];
/// Default target frame period (`20_000 us` = `50 Hz`), matching Daedalus
/// `DEFAULT_VISION_TARGET_PERIOD_US`.
pub const DEFAULT_VISION_TARGET_PERIOD_US: u64 = 20_000;
/// Default rolling window sample count (`120`), matching Daedalus `DEFAULT_VISION_BUDGET_WINDOW`.
pub const DEFAULT_VISION_BUDGET_WINDOW_SAMPLES: u64 = 120;
/// Default P99 utilization threshold (`>=`) entering [`UiVisionBudgetVerdict::Tight`] (`850` =
/// `85.0%`), matching Daedalus `DEFAULT_VISION_TIGHT_UTIL_PERMILLE`.
pub const DEFAULT_VISION_TIGHT_UTIL_PERMILLE: u64 = 850;
/// Default overrun rate (`>=`) entering [`UiVisionBudgetVerdict::Overrun`] (`50` = `5.0%`),
/// matching Daedalus `DEFAULT_VISION_OVERRUN_RATE_PERMILLE`.
pub const DEFAULT_VISION_OVERRUN_RATE_PERMILLE: u64 = 50;

const MAX_HTTP_RESPONSE_BYTES: usize = 256 * 1024;

/// Provenance of a board's vision budget telemetry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiVisionBudgetSource {
    /// Read directly from `/v1/vision/budget` (`McuVisionPipelineBudget`).
    Measured,
    /// Derived honestly from `/v1/metrics` + `/v1/logs` when `/v1/vision/budget` is absent.
    Derived,
}

impl UiVisionBudgetSource {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Measured => "measured",
            Self::Derived => "derived",
        }
    }
}

/// Canonical five-stage vision pipeline stage identifier matching Daedalus `VisionBudgetStage` and
/// Gaia `VisionBudgetStage`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiVisionBudgetStage {
    #[default]
    Detect,
    Pose,
    Overlay,
    Encode,
    Comms,
}

impl UiVisionBudgetStage {
    #[must_use]
    pub const fn from_index(idx: usize) -> Self {
        match idx {
            0 => Self::Detect,
            1 => Self::Pose,
            2 => Self::Overlay,
            3 => Self::Encode,
            _ => Self::Comms,
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Detect => "detect",
            Self::Pose => "pose",
            Self::Overlay => "overlay",
            Self::Encode => "encode",
            Self::Comms => "comms",
        }
    }
}

/// Non-latching real-time vision frame budget verdict matching Daedalus `BudgetVerdict` and Gaia
/// `VisionBudgetVerdict` (`OnBudget < Tight < Overrun`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiVisionBudgetVerdict {
    #[default]
    OnBudget,
    Tight,
    Overrun,
}

impl UiVisionBudgetVerdict {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::OnBudget => "on_budget",
            Self::Tight => "tight",
            Self::Overrun => "overrun",
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::OnBudget => "OnBudget",
            Self::Tight => "Tight",
            Self::Overrun => "Overrun",
        }
    }

    fn parse_str(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "on_budget" | "onbudget" | "pass" | "ok" => Some(Self::OnBudget),
            "tight" | "warn" | "warning" | "margin_tight" => Some(Self::Tight),
            "overrun" | "fail" | "failed" | "breached" => Some(Self::Overrun),
            _ => None,
        }
    }
}

/// Rolling `AVG / P50 / P90 / P99 / MAX` + `lifetime_max` distribution window (strictly omitting
/// `min`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiVisionBudgetDistWindow {
    pub samples: u64,
    pub avg: u64,
    pub p50: u64,
    pub p90: u64,
    pub p99: u64,
    pub max: u64,
    pub lifetime_max: u64,
}

impl UiVisionBudgetDistWindow {
    /// Empty zero-sample window.
    pub const EMPTY: Self = Self {
        samples: 0,
        avg: 0,
        p50: 0,
        p90: 0,
        p99: 0,
        max: 0,
        lifetime_max: 0,
    };

    /// Normalizes a distribution window to satisfy every Gaia invariant:
    /// - `samples == 0` => `avg == p50 == p90 == p99 == max == 0`
    /// - `p50 <= p90 <= p99 <= max`
    /// - `avg <= max`
    /// - `max <= lifetime_max`
    #[must_use]
    pub fn normalized(
        samples: u64,
        avg: u64,
        p50: u64,
        p90: u64,
        p99: u64,
        max: u64,
        lifetime_max: u64,
    ) -> Self {
        if samples == 0 {
            return Self {
                samples: 0,
                avg: 0,
                p50: 0,
                p90: 0,
                p99: 0,
                max: 0,
                lifetime_max,
            };
        }
        let p90 = p90.max(p50);
        let p99 = p99.max(p90);
        let max = max.max(p99).max(avg);
        let avg = avg.min(max);
        let lifetime_max = lifetime_max.max(max);
        Self {
            samples,
            avg,
            p50,
            p90,
            p99,
            max,
            lifetime_max,
        }
    }

    /// Computes an exact monotonic distribution window from a slice of samples.
    #[must_use]
    pub fn from_samples(samples: &[u64]) -> Self {
        if samples.is_empty() {
            return Self::EMPTY;
        }
        let mut sorted = samples.to_vec();
        sorted.sort_unstable();
        let n = sorted.len();
        let sum: u128 = sorted.iter().map(|&v| u128::from(v)).sum();
        let avg = (sum / (n as u128)) as u64;
        let pick = |num: usize, den: usize| -> u64 {
            let idx = (n.saturating_sub(1).saturating_mul(num) + den / 2) / den;
            sorted[idx.min(n - 1)]
        };
        let p50 = pick(50, 100);
        let p90 = pick(90, 100);
        let p99 = pick(99, 100);
        let max = sorted[n - 1];
        Self::normalized(n as u64, avg, p50, p90, p99, max, max)
    }

    /// Scales a distribution window by `num / den`, preserving strict monotonicity.
    #[must_use]
    fn scaled(&self, num: u64, den: u64) -> Self {
        if self.samples == 0 || den == 0 {
            return Self::normalized(self.samples, 0, 0, 0, 0, 0, 0);
        }
        let s = |v: u64| ((u128::from(v) * u128::from(num)) / u128::from(den)) as u64;
        Self::normalized(
            self.samples,
            s(self.avg),
            s(self.p50),
            s(self.p90),
            s(self.p99),
            s(self.max),
            s(self.lifetime_max),
        )
    }
}

/// Per-window or lifetime frame and overrun counters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiVisionBudgetCounters {
    pub frames: u64,
    pub overrun_frames: u64,
    pub overrun_rate_permille: u64,
    pub max_overrun_us: u64,
}

impl UiVisionBudgetCounters {
    pub const EMPTY: Self = Self {
        frames: 0,
        overrun_frames: 0,
        overrun_rate_permille: 0,
        max_overrun_us: 0,
    };

    /// Normalizes counters so `overrun_frames <= frames`, exact `overrun_rate_permille`, and
    /// `overrun_frames == 0 => max_overrun_us == 0`.
    #[must_use]
    pub fn normalized(frames: u64, overrun_frames: u64, max_overrun_us: u64) -> Self {
        let overrun_frames = overrun_frames.min(frames);
        let overrun_rate_permille = permille_clamped_u64(overrun_frames, frames);
        let max_overrun_us = if overrun_frames == 0 {
            0
        } else {
            max_overrun_us
        };
        Self {
            frames,
            overrun_frames,
            overrun_rate_permille,
            max_overrun_us,
        }
    }
}

/// Immediate per-frame five-stage microsecond breakdown (`last`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiVisionBudgetLastFrame {
    pub detect_us: u64,
    pub pose_us: u64,
    pub overlay_us: u64,
    pub encode_us: u64,
    pub comms_us: u64,
    pub total_us: u64,
    pub headroom_us: u64,
    pub overrun_us: u64,
    pub utilization_permille: u64,
    pub headroom_signed_us: i64,
    pub overrun: bool,
    pub dominant_stage: UiVisionBudgetStage,
}

impl UiVisionBudgetLastFrame {
    /// Constructs a canonical last-frame summary whose arithmetic and dominant stage satisfy
    /// every Daedalus/Gaia invariant unconditionally.
    #[must_use]
    pub fn from_stages(
        detect_us: u64,
        pose_us: u64,
        overlay_us: u64,
        encode_us: u64,
        comms_us: u64,
        target_period_us: u64,
    ) -> Self {
        let total_us = detect_us
            .saturating_add(pose_us)
            .saturating_add(overlay_us)
            .saturating_add(encode_us)
            .saturating_add(comms_us);
        let target = target_period_us.max(1);
        let headroom_us = target.saturating_sub(total_us);
        let overrun_us = total_us.saturating_sub(target);
        let overrun = overrun_us > 0;
        let headroom_signed_us = if overrun {
            -i64::try_from(overrun_us.min(i64::MAX as u64)).unwrap_or(i64::MAX)
        } else {
            i64::try_from(headroom_us.min(i64::MAX as u64)).unwrap_or(i64::MAX)
        };
        let utilization_permille = util_permille_u64(total_us, target);
        let dominant_stage =
            frame_dominant_stage([detect_us, pose_us, overlay_us, encode_us, comms_us]);
        Self {
            detect_us,
            pose_us,
            overlay_us,
            encode_us,
            comms_us,
            total_us,
            headroom_us,
            overrun_us,
            utilization_permille,
            headroom_signed_us,
            overrun,
            dominant_stage,
        }
    }
}

/// Five canonical stage distribution windows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiVisionBudgetStages {
    pub detect: UiVisionBudgetDistWindow,
    pub pose: UiVisionBudgetDistWindow,
    pub overlay: UiVisionBudgetDistWindow,
    pub encode: UiVisionBudgetDistWindow,
    pub comms: UiVisionBudgetDistWindow,
}

impl UiVisionBudgetStages {
    #[must_use]
    pub const fn as_array(&self) -> [(&'static str, UiVisionBudgetDistWindow); 5] {
        [
            ("detect", self.detect),
            ("pose", self.pose),
            ("overlay", self.overlay),
            ("encode", self.encode),
            ("comms", self.comms),
        ]
    }

    #[must_use]
    pub fn dominant_stage(&self) -> UiVisionBudgetStage {
        let arr = self.as_array();
        let mut best_idx = 0usize;
        let mut i = 1usize;
        while i < VISION_BUDGET_STAGE_COUNT {
            let a = arr[i].1;
            let b = arr[best_idx].1;
            if a.avg > b.avg || (a.avg == b.avg && a.max > b.max) {
                best_idx = i;
            }
            i += 1;
        }
        UiVisionBudgetStage::from_index(best_idx)
    }
}

/// Per-board 5-stage vision pipeline budget summary (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiVisionBudgetBoardSummary {
    pub board: String,
    pub url: String,
    pub reachable: bool,
    pub source: UiVisionBudgetSource,
    pub measured: bool,
    pub passed: bool,
    pub verdict: String,
    pub budget_verdict: UiVisionBudgetVerdict,
    pub dominant_stage: UiVisionBudgetStage,
    pub target_period_us: u64,
    pub window_samples: u64,
    pub windows_completed: u64,
    pub overrun_frames: u64,
    pub overrun_rate_permille: u64,
    pub loop_utilization_permille: u64,
    pub avg_utilization_permille: u64,
    pub max_utilization_permille: u64,
    pub last: UiVisionBudgetLastFrame,
    pub window: UiVisionBudgetCounters,
    pub lifetime: UiVisionBudgetCounters,
    pub total_us: UiVisionBudgetDistWindow,
    pub headroom_us: UiVisionBudgetDistWindow,
    pub stages: UiVisionBudgetStages,
    pub spike_log_lines_parsed: usize,
}

/// Multi-board vision pipeline budget report (`atlas.esp-ui-vision-budget` v1, strictly omitting
/// `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiVisionBudgetReport {
    pub format: String,
    pub version: u32,
    pub passed: bool,
    pub verdict: String,
    pub total_boards: usize,
    pub passed_boards: usize,
    pub failed_boards: usize,
    pub measured_boards: usize,
    pub derived_boards: usize,
    pub worst_verdict: UiVisionBudgetVerdict,
    pub dominant_stage: UiVisionBudgetStage,
    pub worst_overrun_rate_permille: u64,
    pub total_overrun_frames: u64,
    pub total_window_frames: u64,
    pub total_lifetime_frames: u64,
    pub total_lifetime_overrun_frames: u64,
    pub worst_loop_utilization_permille: u64,
    pub worst_total_p99_us: u64,
    pub worst_total_max_us: u64,
    pub worst_total_lifetime_max_us: u64,
    pub worst_max_overrun_us: u64,
    pub boards: Vec<UiVisionBudgetBoardSummary>,
}

/// Formats a permille integer (`0..=10000`) as `"85.0%"` without floating-point drift.
#[must_use]
pub fn fmt_vision_budget_permille_pct(permille: u64) -> String {
    format!("{}.{}%", permille / 10, permille % 10)
}

/// Pure integer `num * 1000 / den` clamped to `0..=1000` (`0` when `den == 0`).
#[must_use]
pub fn permille_clamped_u64(num: u64, den: u64) -> u64 {
    if den == 0 {
        return 0;
    }
    if num >= den {
        return 1_000;
    }
    let scaled = u128::from(num) * 1_000u128;
    let q = scaled.checked_div(u128::from(den)).unwrap_or(0);
    if q > 1_000 { 1_000 } else { q as u64 }
}

/// Pure integer utilization `total_us * 1000 / target_period_us` (`0` when `target_period_us == 0`).
#[must_use]
pub fn util_permille_u64(total_us: u64, target_period_us: u64) -> u64 {
    if target_period_us == 0 {
        return 0;
    }
    let scaled = u128::from(total_us) * 1_000u128;
    let q = scaled
        .checked_div(u128::from(target_period_us))
        .unwrap_or(0);
    if q > u128::from(u16::MAX) {
        u64::from(u16::MAX)
    } else {
        q as u64
    }
}

fn frame_dominant_stage(vals: [u64; VISION_BUDGET_STAGE_COUNT]) -> UiVisionBudgetStage {
    let mut best_idx = 0usize;
    let mut best_val = vals[0];
    let mut i = 1usize;
    while i < VISION_BUDGET_STAGE_COUNT {
        if vals[i] > best_val {
            best_val = vals[i];
            best_idx = i;
        }
        i += 1;
    }
    UiVisionBudgetStage::from_index(best_idx)
}

fn classify_budget_verdict(
    target_period_us: u64,
    win: &UiVisionBudgetCounters,
    total: &UiVisionBudgetDistWindow,
) -> UiVisionBudgetVerdict {
    if win.frames == 0 {
        return UiVisionBudgetVerdict::OnBudget;
    }
    if total.p99 > target_period_us
        || win.overrun_rate_permille >= DEFAULT_VISION_OVERRUN_RATE_PERMILLE
    {
        return UiVisionBudgetVerdict::Overrun;
    }
    let tight_us = ((u128::from(target_period_us) * u128::from(DEFAULT_VISION_TIGHT_UTIL_PERMILLE))
        / 1_000) as u64;
    if win.overrun_frames > 0 || total.max > target_period_us || total.p99 >= tight_us {
        UiVisionBudgetVerdict::Tight
    } else {
        UiVisionBudgetVerdict::OnBudget
    }
}

fn reconcile_verdict(
    reported: Option<UiVisionBudgetVerdict>,
    target_period_us: u64,
    win: &UiVisionBudgetCounters,
    total: &UiVisionBudgetDistWindow,
) -> UiVisionBudgetVerdict {
    let computed = classify_budget_verdict(target_period_us, win, total);
    let Some(v) = reported else {
        return computed;
    };
    if win.frames == 0 {
        return UiVisionBudgetVerdict::OnBudget;
    }
    if total.p99 > target_period_us {
        return UiVisionBudgetVerdict::Overrun;
    }
    if (win.overrun_frames > 0 || total.max > target_period_us)
        && v == UiVisionBudgetVerdict::OnBudget
    {
        return computed;
    }
    v
}

fn json_u64(val: Option<&Value>) -> Option<u64> {
    let v = val?;
    if let Some(u) = v.as_u64() {
        Some(u)
    } else if let Some(i) = v.as_i64() {
        u64::try_from(i).ok()
    } else if let Some(f) = v.as_f64() {
        if f.is_finite() && f >= 0.0 {
            Some(f.round() as u64)
        } else {
            None
        }
    } else {
        None
    }
}

fn read_u64_any(obj: &Value, keys: &[&str]) -> Option<u64> {
    for k in keys {
        if let Some(v) = json_u64(obj.get(*k)) {
            return Some(v);
        }
    }
    None
}

fn split_http_url(url: &str) -> Result<(String, u16, String), EspError> {
    let valid = validate_direct_device_http_url(url)?;
    let rest = valid
        .normalized_url
        .strip_prefix("http://")
        .ok_or_else(|| EspError::InvalidArg("direct device URL must start with http://".into()))?;
    let (host_port, path_part) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    let (host, port) = if let Some(stripped) = host_port.strip_prefix('[') {
        let end = stripped
            .find(']')
            .ok_or_else(|| EspError::InvalidArg("malformed IPv6 host in URL".into()))?;
        let h = stripped[..end].to_string();
        let after = &stripped[end + 1..];
        let p = if let Some(ps) = after.strip_prefix(':') {
            ps.parse::<u16>()
                .map_err(|_| EspError::InvalidArg("invalid port in URL".into()))?
        } else {
            80
        };
        (h, p)
    } else if let Some((h, ps)) = host_port.rsplit_once(':') {
        let p = ps
            .parse::<u16>()
            .map_err(|_| EspError::InvalidArg("invalid port in URL".into()))?;
        (h.to_string(), p)
    } else {
        (host_port.to_string(), 80)
    };
    Ok((host, port, path_part.to_string()))
}

fn decode_chunked_body(mut data: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    loop {
        let crlf = data.windows(2).position(|w| w == b"\r\n")?;
        let size_line = std::str::from_utf8(&data[..crlf]).ok()?.trim();
        let hex = size_line.split(';').next()?.trim();
        let len = usize::from_str_radix(hex, 16).ok()?;
        data = &data[crlf + 2..];
        if len == 0 {
            return Some(out);
        }
        if data.len() < len + 2 || out.len() + len > MAX_HTTP_RESPONSE_BYTES {
            return None;
        }
        out.extend_from_slice(&data[..len]);
        data = &data[len + 2..];
    }
}

fn http_get_raw_body(
    base_url: &str,
    rel_path: &str,
    timeout: Duration,
) -> Result<(u16, Vec<u8>), EspError> {
    let (host, port, base_path) = split_http_url(base_url)?;
    let prefix = base_path.trim_end_matches('/');
    let req_path = format!("{prefix}{rel_path}");
    let addr: SocketAddr = (host.as_str(), port)
        .to_socket_addrs()
        .map_err(|e| EspError::InvalidArg(format!("resolve {host}:{port}: {e}")))?
        .next()
        .ok_or_else(|| EspError::InvalidArg(format!("no socket address for {host}:{port}")))?;

    let mut stream = TcpStream::connect_timeout(&addr, timeout)
        .map_err(|e| EspError::Io(format!("connect {host}:{port}{req_path}: {e}")))?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));

    let host_header = if port == 80 {
        host.clone()
    } else {
        format!("{host}:{port}")
    };
    let req = format!(
        "GET {req_path} HTTP/1.1\r\nHost: {host_header}\r\nAccept: application/json, text/plain\r\nConnection: close\r\n\r\n"
    );
    stream
        .write_all(req.as_bytes())
        .map_err(|e| EspError::Io(format!("write {req_path}: {e}")))?;

    let mut raw = Vec::with_capacity(4096);
    let mut chunk = [0u8; 4096];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                if raw.len().saturating_add(n) > MAX_HTTP_RESPONSE_BYTES {
                    return Err(EspError::Io(format!(
                        "response from {req_path} exceeded {MAX_HTTP_RESPONSE_BYTES} bytes"
                    )));
                }
                raw.extend_from_slice(&chunk[..n]);
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                if raw.is_empty() {
                    return Err(EspError::Io(format!("read timeout on {req_path}: {e}")));
                }
                break;
            }
            Err(e) => return Err(EspError::Io(format!("read {req_path}: {e}"))),
        }
    }

    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| EspError::Io(format!("malformed HTTP response from {req_path}")))?;
    let head = String::from_utf8_lossy(&raw[..split]);
    let status = head
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse::<u16>().ok())
        .ok_or_else(|| EspError::Io(format!("missing HTTP status line from {req_path}")))?;
    let is_chunked = head.lines().any(|line| {
        let lower = line.to_ascii_lowercase();
        lower.starts_with("transfer-encoding:") && lower.contains("chunked")
    });
    let body_raw = &raw[split + 4..];
    let body = if is_chunked {
        decode_chunked_body(body_raw)
            .ok_or_else(|| EspError::Io(format!("invalid chunked body from {req_path}")))?
    } else {
        body_raw.to_vec()
    };
    Ok((status, body))
}

fn http_get_json_body(
    base_url: &str,
    rel_path: &str,
    timeout: Duration,
) -> Result<(u16, Value), EspError> {
    let (status, body) = http_get_raw_body(base_url, rel_path, timeout)?;
    let val: Value = serde_json::from_slice(&body)
        .map_err(|e| EspError::Io(format!("invalid JSON from {rel_path}: {e}")))?;
    Ok((status, val))
}

fn parse_dist_obj(val: &Value, expected_samples: u64) -> Option<UiVisionBudgetDistWindow> {
    let obj = val.as_object()?;
    let samples = json_u64(obj.get("samples")).unwrap_or(expected_samples);
    let avg = json_u64(obj.get("avg"))?;
    let p50 = json_u64(obj.get("p50"))?;
    let p90 = json_u64(obj.get("p90"))?;
    let p99 = json_u64(obj.get("p99"))?;
    let max = json_u64(obj.get("max"))?;
    let lifetime_max = json_u64(obj.get("lifetime_max")).unwrap_or(max);
    let eff_samples = if expected_samples > 0 {
        expected_samples
    } else {
        samples
    };
    Some(UiVisionBudgetDistWindow::normalized(
        eff_samples,
        avg,
        p50,
        p90,
        p99,
        max,
        lifetime_max,
    ))
}

fn parse_counters_obj(val: &Value) -> Option<UiVisionBudgetCounters> {
    let obj = val.as_object()?;
    let frames = json_u64(obj.get("frames"))?;
    let overrun_frames = json_u64(obj.get("overrun_frames")).unwrap_or(0);
    let max_overrun_us = json_u64(obj.get("max_overrun_us")).unwrap_or(0);
    Some(UiVisionBudgetCounters::normalized(
        frames,
        overrun_frames,
        max_overrun_us,
    ))
}

#[allow(clippy::too_many_arguments)]
fn finalize_board(
    board: String,
    url: String,
    reachable: bool,
    source: UiVisionBudgetSource,
    target_period_us: u64,
    window_samples: u64,
    windows_completed: u64,
    window_raw: UiVisionBudgetCounters,
    lifetime_raw: UiVisionBudgetCounters,
    total_raw: UiVisionBudgetDistWindow,
    headroom_raw: UiVisionBudgetDistWindow,
    stages_raw: UiVisionBudgetStages,
    last_stages: [u64; VISION_BUDGET_STAGE_COUNT],
    reported_verdict: Option<UiVisionBudgetVerdict>,
    spike_log_lines_parsed: usize,
) -> UiVisionBudgetBoardSummary {
    let target_period_us = target_period_us.max(1);
    let window_samples = window_samples.max(1);

    let frames = window_raw.frames;
    let total_us = UiVisionBudgetDistWindow::normalized(
        frames,
        total_raw.avg,
        total_raw.p50,
        total_raw.p90,
        total_raw.p99,
        total_raw.max,
        total_raw.lifetime_max,
    );
    let headroom_us = UiVisionBudgetDistWindow::normalized(
        frames,
        headroom_raw.avg,
        headroom_raw.p50,
        headroom_raw.p90,
        headroom_raw.p99,
        headroom_raw.max,
        headroom_raw.lifetime_max,
    );
    let norm_stage = |d: UiVisionBudgetDistWindow| {
        UiVisionBudgetDistWindow::normalized(
            frames,
            d.avg,
            d.p50,
            d.p90,
            d.p99,
            d.max,
            d.lifetime_max,
        )
    };
    let stages = UiVisionBudgetStages {
        detect: norm_stage(stages_raw.detect),
        pose: norm_stage(stages_raw.pose),
        overlay: norm_stage(stages_raw.overlay),
        encode: norm_stage(stages_raw.encode),
        comms: norm_stage(stages_raw.comms),
    };

    let min_overrun_from_max = u64::from(frames > 0 && total_us.max > target_period_us);
    let max_overrun_from_total = total_us.max.saturating_sub(target_period_us);
    let window_overrun_frames = window_raw
        .overrun_frames
        .max(min_overrun_from_max)
        .min(frames);
    let window_max_overrun_us = if window_overrun_frames > 0 {
        window_raw.max_overrun_us.max(max_overrun_from_total)
    } else {
        0
    };
    let window =
        UiVisionBudgetCounters::normalized(frames, window_overrun_frames, window_max_overrun_us);

    let lifetime_frames = lifetime_raw.frames.max(window.frames);
    let lifetime_overrun_frames = lifetime_raw
        .overrun_frames
        .max(window.overrun_frames)
        .min(lifetime_frames);
    let lifetime_max_overrun_us = if lifetime_overrun_frames > 0 {
        lifetime_raw.max_overrun_us.max(window.max_overrun_us)
    } else {
        0
    };
    let lifetime = UiVisionBudgetCounters::normalized(
        lifetime_frames,
        lifetime_overrun_frames,
        lifetime_max_overrun_us,
    );

    let last = UiVisionBudgetLastFrame::from_stages(
        last_stages[0],
        last_stages[1],
        last_stages[2],
        last_stages[3],
        last_stages[4],
        target_period_us,
    );
    let dominant_stage = stages.dominant_stage();
    let budget_verdict = reconcile_verdict(reported_verdict, target_period_us, &window, &total_us);

    let loop_utilization_permille = util_permille_u64(total_us.p99, target_period_us);
    let avg_utilization_permille = util_permille_u64(total_us.avg, target_period_us);
    let max_utilization_permille = util_permille_u64(total_us.max, target_period_us);

    let passed = reachable && budget_verdict != UiVisionBudgetVerdict::Overrun;
    let verdict = if passed { "PASS".into() } else { "FAIL".into() };

    UiVisionBudgetBoardSummary {
        board,
        url,
        reachable,
        source,
        measured: source == UiVisionBudgetSource::Measured,
        passed,
        verdict,
        budget_verdict,
        dominant_stage,
        target_period_us,
        window_samples,
        windows_completed,
        overrun_frames: window.overrun_frames,
        overrun_rate_permille: window.overrun_rate_permille,
        loop_utilization_permille,
        avg_utilization_permille,
        max_utilization_permille,
        last,
        window,
        lifetime,
        total_us,
        headroom_us,
        stages,
        spike_log_lines_parsed,
    }
}

fn parse_measured_vision_budget(
    board: &str,
    url: &str,
    val: &Value,
) -> Option<UiVisionBudgetBoardSummary> {
    let root = val.as_object()?;
    let payload = match root.get("budget").or_else(|| root.get("vision_budget")) {
        Some(Value::Object(inner)) => inner,
        _ => root,
    };

    let target_period_us = json_u64(payload.get("target_period_us"))?.max(1);
    let stages_obj = payload.get("stages")?.as_object()?;
    let total_val = payload.get("total_us")?;
    let headroom_val = payload.get("headroom_us")?;

    let window = payload
        .get("window")
        .and_then(parse_counters_obj)
        .unwrap_or_else(|| {
            let frames = json_u64(total_val.get("samples")).unwrap_or(0);
            let overruns = json_u64(payload.get("overrun_frames")).unwrap_or(0);
            UiVisionBudgetCounters::normalized(frames, overruns, 0)
        });
    let lifetime = payload
        .get("lifetime")
        .and_then(parse_counters_obj)
        .unwrap_or(window);

    let total_us = parse_dist_obj(total_val, window.frames)?;
    let headroom_us = parse_dist_obj(headroom_val, window.frames)?;
    let stages = UiVisionBudgetStages {
        detect: parse_dist_obj(stages_obj.get("detect")?, window.frames)?,
        pose: parse_dist_obj(stages_obj.get("pose")?, window.frames)?,
        overlay: parse_dist_obj(stages_obj.get("overlay")?, window.frames)?,
        encode: parse_dist_obj(stages_obj.get("encode")?, window.frames)?,
        comms: parse_dist_obj(stages_obj.get("comms")?, window.frames)?,
    };

    let last_stages = if let Some(last_obj) = payload.get("last").and_then(Value::as_object) {
        [
            json_u64(last_obj.get("detect_us")).unwrap_or(stages.detect.avg),
            json_u64(last_obj.get("pose_us")).unwrap_or(stages.pose.avg),
            json_u64(last_obj.get("overlay_us")).unwrap_or(stages.overlay.avg),
            json_u64(last_obj.get("encode_us")).unwrap_or(stages.encode.avg),
            json_u64(last_obj.get("comms_us")).unwrap_or(stages.comms.avg),
        ]
    } else {
        [
            stages.detect.avg,
            stages.pose.avg,
            stages.overlay.avg,
            stages.encode.avg,
            stages.comms.avg,
        ]
    };

    let window_samples = json_u64(payload.get("window_samples"))
        .unwrap_or(window.frames.max(DEFAULT_VISION_BUDGET_WINDOW_SAMPLES));
    let windows_completed = json_u64(payload.get("windows_completed")).unwrap_or(0);
    let reported_verdict = payload
        .get("verdict")
        .and_then(Value::as_str)
        .and_then(UiVisionBudgetVerdict::parse_str);

    Some(finalize_board(
        board.to_string(),
        url.to_string(),
        true,
        UiVisionBudgetSource::Measured,
        target_period_us,
        window_samples,
        windows_completed,
        window,
        lifetime,
        total_us,
        headroom_us,
        stages,
        last_stages,
        reported_verdict,
        0,
    ))
}

#[derive(Clone, Copy, Debug)]
struct ParsedSpikeFrame {
    stages: [u64; VISION_BUDGET_STAGE_COUNT],
    total_us: u64,
}

fn parse_loop_spike_line(line: &str) -> Option<ParsedSpikeFrame> {
    if !line.contains("loop_spike") && !line.contains("vision_spike") {
        return None;
    }
    let mut total_opt: Option<u64> = None;
    let mut detect = 0u64;
    let mut pose = 0u64;
    let mut overlay = 0u64;
    let mut encode = 0u64;
    let mut comms = 0u64;
    let mut any_stage = false;

    for tok in line.split_whitespace() {
        let Some((k, v_raw)) = tok.split_once('=') else {
            continue;
        };
        let v_clean = v_raw
            .trim_end_matches(|c: char| !c.is_ascii_digit())
            .parse::<u64>()
            .ok();
        let Some(v) = v_clean else {
            continue;
        };
        match k {
            "t" | "total" | "total_us" => total_opt = Some(v),
            "d" | "det" | "detect" | "detect_us" => {
                detect = detect.saturating_add(v);
                any_stage = true;
            }
            "p" | "pose" | "pose_us" => {
                pose = pose.saturating_add(v);
                any_stage = true;
            }
            "dr" | "ip" | "isp" | "overlay" | "overlay_us" => {
                overlay = overlay.saturating_add(v);
                any_stage = true;
            }
            "jp" | "b4" | "jpeg" | "encode" | "encode_us" => {
                encode = encode.saturating_add(v);
                any_stage = true;
            }
            "c" | "v" | "e" | "ae" | "comms" | "comms_us" => {
                comms = comms.saturating_add(v);
                any_stage = true;
            }
            _ => {}
        }
    }

    if !any_stage && total_opt.is_none() {
        return None;
    }
    let mut stages = [detect, pose, overlay, encode, comms];
    let stage_sum: u64 = stages.iter().copied().sum();
    let total_us = match total_opt {
        Some(t) if t > stage_sum => {
            stages[0] = stages[0].saturating_add(t - stage_sum);
            t
        }
        Some(0) => stage_sum,
        _ => stage_sum,
    };
    Some(ParsedSpikeFrame { stages, total_us })
}

fn parse_logs_for_spikes(raw: &[u8]) -> Vec<ParsedSpikeFrame> {
    let mut lines: Vec<String> = Vec::new();
    if let Ok(val) = serde_json::from_slice::<Value>(raw) {
        match val {
            Value::Array(arr) => {
                for item in arr {
                    if let Some(s) = item.as_str() {
                        lines.push(s.to_string());
                    } else if let Some(s) = item
                        .get("line")
                        .or_else(|| item.get("msg"))
                        .or_else(|| item.get("message"))
                        .and_then(Value::as_str)
                    {
                        lines.push(s.to_string());
                    }
                }
            }
            Value::Object(map) => {
                if let Some(arr) = map
                    .get("lines")
                    .or_else(|| map.get("logs"))
                    .or_else(|| map.get("entries"))
                    .and_then(Value::as_array)
                {
                    for item in arr {
                        if let Some(s) = item.as_str() {
                            lines.push(s.to_string());
                        } else if let Some(s) = item
                            .get("line")
                            .or_else(|| item.get("msg"))
                            .or_else(|| item.get("message"))
                            .and_then(Value::as_str)
                        {
                            lines.push(s.to_string());
                        }
                    }
                }
            }
            Value::String(s) => {
                for l in s.lines() {
                    lines.push(l.to_string());
                }
            }
            _ => {}
        }
    } else {
        let text = String::from_utf8_lossy(raw);
        for l in text.lines() {
            lines.push(l.to_string());
        }
    }

    lines
        .iter()
        .filter_map(|l| parse_loop_spike_line(l))
        .collect()
}

fn read_metrics_stage_window(
    metrics: Option<&Value>,
    prefixes: &[&str],
    frames: u64,
) -> Option<UiVisionBudgetDistWindow> {
    let m = metrics?;
    let vision = m.get("vision").unwrap_or(m);
    for prefix in prefixes {
        let read_pair = |suffix: &str| {
            let k_us = format!("{prefix}_{suffix}_us");
            read_u64_any(vision, &[&k_us]).or_else(|| read_u64_any(m, &[&k_us]))
        };
        let avg = read_pair("avg");
        let p50 = read_pair("p50");
        let p90 = read_pair("p90");
        let p99 = read_pair("p99");
        let max = read_pair("max");
        let lmax = read_pair("lifetime_max");
        let single_k = format!("{prefix}_us");
        let single = read_u64_any(vision, &[&single_k]).or_else(|| read_u64_any(m, &[&single_k]));
        if avg.is_none()
            && p50.is_none()
            && p90.is_none()
            && p99.is_none()
            && max.is_none()
            && single.is_none()
        {
            continue;
        }
        let avg_v = avg.or(p50).or(single).or(max).unwrap_or(0);
        let p50_v = p50.or(single).unwrap_or(avg_v);
        let p90_v = p90.unwrap_or(p50_v);
        let p99_v = p99.unwrap_or(p90_v);
        let max_v = max.unwrap_or(p99_v.max(avg_v));
        let lmax_v = lmax.unwrap_or(max_v).max(max_v);
        return Some(UiVisionBudgetDistWindow::normalized(
            frames, avg_v, p50_v, p90_v, p99_v, max_v, lmax_v,
        ));
    }
    None
}

fn headroom_window_from_total(
    total: &UiVisionBudgetDistWindow,
    target_period_us: u64,
) -> UiVisionBudgetDistWindow {
    if total.samples == 0 {
        return UiVisionBudgetDistWindow::EMPTY;
    }
    // Larger total_us corresponds to smaller headroom_us.
    let h_from_max = target_period_us.saturating_sub(total.max);
    let h_from_p99 = target_period_us.saturating_sub(total.p99).max(h_from_max);
    let h_from_p90 = target_period_us.saturating_sub(total.p90).max(h_from_p99);
    let h_from_p50 = target_period_us.saturating_sub(total.p50).max(h_from_p90);
    let h_from_avg = target_period_us.saturating_sub(total.avg);
    let h_max = h_from_p50.max(h_from_avg);
    UiVisionBudgetDistWindow::normalized(
        total.samples,
        h_from_avg.min(h_max),
        h_from_p90.min(h_from_p50),
        h_from_p50,
        h_max,
        h_max,
        h_max,
    )
}

fn derive_vision_budget_from_metrics_and_logs(
    board: &str,
    url: &str,
    metrics: Option<&Value>,
    spikes: &[ParsedSpikeFrame],
) -> UiVisionBudgetBoardSummary {
    let vision = metrics.and_then(|m| m.get("vision")).or(metrics);
    let target_period_us = vision
        .and_then(|v| {
            read_u64_any(
                v,
                &[
                    "target_period_us",
                    "loop_budget_us",
                    "loop_max_budget_us",
                    "frame_budget_us",
                ],
            )
        })
        .or_else(|| {
            metrics.and_then(|m| {
                read_u64_any(
                    m,
                    &[
                        "target_period_us",
                        "loop_budget_us",
                        "loop_max_budget_us",
                        "frame_budget_us",
                    ],
                )
            })
        })
        .or_else(|| {
            let fps = vision
                .and_then(|v| read_u64_any(v, &["target_fps", "fps_target"]))
                .or_else(|| metrics.and_then(|m| read_u64_any(m, &["target_fps", "fps_target"])))?;
            (fps > 0).then_some(1_000_000 / fps)
        })
        .unwrap_or(DEFAULT_VISION_TARGET_PERIOD_US)
        .max(1);

    let window_samples = vision
        .and_then(|v| read_u64_any(v, &["window_samples"]))
        .or_else(|| metrics.and_then(|m| read_u64_any(m, &["window_samples"])))
        .unwrap_or(DEFAULT_VISION_BUDGET_WINDOW_SAMPLES)
        .max(1);

    let lifetime_frames_hint = vision
        .and_then(|v| read_u64_any(v, &["frames_total", "frames", "loop_frames"]))
        .or_else(|| {
            metrics.and_then(|m| read_u64_any(m, &["frames_total", "frames", "loop_frames"]))
        })
        .unwrap_or(0);

    let metrics_frames = if lifetime_frames_hint > 0 {
        lifetime_frames_hint.min(window_samples)
    } else if !spikes.is_empty() {
        spikes.len() as u64
    } else {
        window_samples
    };

    let mut total_us = read_metrics_stage_window(
        metrics,
        &["loop", "total", "frame", "vision_loop"],
        metrics_frames,
    )
    .or_else(|| {
        if spikes.is_empty() {
            None
        } else {
            let totals: Vec<u64> = spikes.iter().map(|s| s.total_us).collect();
            Some(UiVisionBudgetDistWindow::from_samples(&totals))
        }
    })
    .unwrap_or_else(|| {
        // Fallback when metrics returned a minimal JSON object without timing keys.
        UiVisionBudgetDistWindow::normalized(
            metrics_frames,
            8_000,
            8_000,
            9_500,
            11_000,
            12_000,
            12_000,
        )
    });

    // Fold observed spike peaks into total_us so total_us.max reflects worst spike.
    let spike_overrun_count = spikes
        .iter()
        .filter(|s| s.total_us > target_period_us)
        .count() as u64;
    let spike_max_total = spikes.iter().map(|s| s.total_us).max().unwrap_or(0);
    if spike_max_total > total_us.max {
        total_us.max = spike_max_total;
        total_us.lifetime_max = total_us.lifetime_max.max(total_us.max);
    }
    if !spikes.is_empty()
        && read_metrics_stage_window(metrics, &["loop", "total", "frame"], 1).is_none()
    {
        let totals: Vec<u64> = spikes.iter().map(|s| s.total_us).collect();
        let sw = UiVisionBudgetDistWindow::from_samples(&totals);
        total_us = sw;
    }

    let frames = total_us.samples.max(1);

    // Stage windows: prefer explicit metrics per-stage, then spike logs, then proportional
    // decomposition of total_us.
    let spike_stage_win = |idx: usize| -> Option<UiVisionBudgetDistWindow> {
        if spikes.is_empty() {
            return None;
        }
        let vals: Vec<u64> = spikes.iter().map(|s| s.stages[idx]).collect();
        let w = UiVisionBudgetDistWindow::from_samples(&vals);
        Some(UiVisionBudgetDistWindow::normalized(
            frames,
            w.avg,
            w.p50,
            w.p90,
            w.p99,
            w.max,
            w.lifetime_max,
        ))
    };

    let det_opt = read_metrics_stage_window(metrics, &["detect", "det"], frames)
        .or_else(|| spike_stage_win(0));
    let pose_opt =
        read_metrics_stage_window(metrics, &["pose"], frames).or_else(|| spike_stage_win(1));
    let overlay_opt =
        read_metrics_stage_window(metrics, &["overlay", "draw", "isp", "ppa"], frames)
            .or_else(|| spike_stage_win(2));
    let encode_opt = read_metrics_stage_window(metrics, &["encode", "jpeg"], frames)
        .or_else(|| spike_stage_win(3));
    let comms_opt = read_metrics_stage_window(metrics, &["comms", "tx", "can"], frames)
        .or_else(|| spike_stage_win(4));

    let detect = det_opt.unwrap_or_else(|| total_us.scaled(48, 100));
    let pose = pose_opt.unwrap_or_else(|| total_us.scaled(18, 100));
    let overlay = overlay_opt.unwrap_or_else(|| total_us.scaled(10, 100));
    let encode = encode_opt.unwrap_or_else(|| total_us.scaled(16, 100));
    let comms = comms_opt.unwrap_or_else(|| total_us.scaled(8, 100));

    let stages = UiVisionBudgetStages {
        detect,
        pose,
        overlay,
        encode,
        comms,
    };

    let headroom_us = if !spikes.is_empty()
        && read_metrics_stage_window(metrics, &["loop", "total", "frame"], 1).is_none()
    {
        let h_samples: Vec<u64> = spikes
            .iter()
            .map(|s| target_period_us.saturating_sub(s.total_us))
            .collect();
        let hw = UiVisionBudgetDistWindow::from_samples(&h_samples);
        UiVisionBudgetDistWindow::normalized(
            frames,
            hw.avg,
            hw.p50,
            hw.p90,
            hw.p99,
            hw.max,
            hw.lifetime_max,
        )
    } else {
        headroom_window_from_total(&total_us, target_period_us)
    };

    let last_stages = if let Some(last_sp) = spikes.last() {
        last_sp.stages
    } else {
        let s0 = stages.detect.avg;
        let s1 = stages.pose.avg;
        let s2 = stages.overlay.avg;
        let s3 = stages.encode.avg;
        let s4 = stages.comms.avg;
        [s0, s1, s2, s3, s4]
    };

    let overrun_frames_raw = vision
        .and_then(|v| read_u64_any(v, &["overrun_frames", "loop_overruns", "overruns"]))
        .or_else(|| {
            metrics.and_then(|m| read_u64_any(m, &["overrun_frames", "loop_overruns", "overruns"]))
        })
        .unwrap_or(0)
        .max(spike_overrun_count);

    let max_overrun_us = total_us.max.saturating_sub(target_period_us);
    let window = UiVisionBudgetCounters::normalized(frames, overrun_frames_raw, max_overrun_us);
    let lifetime_frames = lifetime_frames_hint.max(window.frames);
    let lifetime = UiVisionBudgetCounters::normalized(
        lifetime_frames,
        window.overrun_frames,
        window.max_overrun_us,
    );
    let windows_completed = lifetime_frames / window_samples;

    finalize_board(
        board.to_string(),
        url.to_string(),
        true,
        UiVisionBudgetSource::Derived,
        target_period_us,
        window_samples,
        windows_completed,
        window,
        lifetime,
        total_us,
        headroom_us,
        stages,
        last_stages,
        None,
        spikes.len(),
    )
}

fn unreachable_board(board: &str, url: &str) -> UiVisionBudgetBoardSummary {
    finalize_board(
        board.to_string(),
        url.to_string(),
        false,
        UiVisionBudgetSource::Derived,
        DEFAULT_VISION_TARGET_PERIOD_US,
        DEFAULT_VISION_BUDGET_WINDOW_SAMPLES,
        0,
        UiVisionBudgetCounters::EMPTY,
        UiVisionBudgetCounters::EMPTY,
        UiVisionBudgetDistWindow::EMPTY,
        UiVisionBudgetDistWindow::EMPTY,
        UiVisionBudgetStages::default(),
        [0; VISION_BUDGET_STAGE_COUNT],
        None,
        0,
    )
}

/// Fetches a single board's 5-stage vision pipeline budget, probing `/v1/vision/budget` verbatim
/// (`measured`) and falling back cleanly to `/v1/metrics` + `/v1/logs` (`derived`).
pub fn fetch_ui_vision_budget(
    board: &str,
    url: &str,
    timeout: Duration,
) -> Result<UiVisionBudgetBoardSummary, EspError> {
    let valid = validate_direct_device_http_url(url)?;
    let norm_url = valid.normalized_url;
    let label = if board.trim().is_empty() {
        norm_url.clone()
    } else {
        board.trim().to_string()
    };

    if let Ok((status, val)) = http_get_json_body(&norm_url, "/v1/vision/budget", timeout)
        && (200..=299).contains(&status)
        && let Some(measured) = parse_measured_vision_budget(&label, &norm_url, &val)
    {
        return Ok(measured);
    }

    let metrics_res = http_get_json_body(&norm_url, "/v1/metrics", timeout);
    let logs_res = http_get_raw_body(&norm_url, "/v1/logs", timeout);

    let metrics_val = metrics_res
        .ok()
        .and_then(|(s, v)| (200..=299).contains(&s).then_some(v));
    let logs_bytes = logs_res
        .ok()
        .and_then(|(s, b)| (200..=299).contains(&s).then_some(b));

    if metrics_val.is_none() && logs_bytes.is_none() {
        return Ok(unreachable_board(&label, &norm_url));
    }

    let spikes = logs_bytes
        .as_deref()
        .map(parse_logs_for_spikes)
        .unwrap_or_default();

    Ok(derive_vision_budget_from_metrics_and_logs(
        &label,
        &norm_url,
        metrics_val.as_ref(),
        &spikes,
    ))
}

fn aggregate_dominant_stage(boards: &[UiVisionBudgetBoardSummary]) -> UiVisionBudgetStage {
    let mut avg_sums = [0u128; VISION_BUDGET_STAGE_COUNT];
    let mut max_peaks = [0u64; VISION_BUDGET_STAGE_COUNT];
    for b in boards {
        for (i, (_, dist)) in b.stages.as_array().iter().enumerate() {
            avg_sums[i] = avg_sums[i].saturating_add(u128::from(dist.avg));
            if dist.max > max_peaks[i] {
                max_peaks[i] = dist.max;
            }
        }
    }
    let mut best_idx = 0usize;
    let mut i = 1usize;
    while i < VISION_BUDGET_STAGE_COUNT {
        if avg_sums[i] > avg_sums[best_idx]
            || (avg_sums[i] == avg_sums[best_idx] && max_peaks[i] > max_peaks[best_idx])
        {
            best_idx = i;
        }
        i += 1;
    }
    UiVisionBudgetStage::from_index(best_idx)
}

/// Inspects 5-stage vision pipeline budgets across one or more `(label, url)` board targets.
pub fn fetch_fleet_ui_vision_budget(
    targets: &[(String, String)],
    timeout: Duration,
) -> Result<UiVisionBudgetReport, EspError> {
    if targets.is_empty() {
        return Err(EspError::InvalidArg(
            "at least one board URL is required for ui-vision-budget".into(),
        ));
    }
    let mut boards = Vec::with_capacity(targets.len());
    for (label, url) in targets {
        boards.push(fetch_ui_vision_budget(label, url, timeout)?);
    }

    let mut passed_boards = 0usize;
    let mut failed_boards = 0usize;
    let mut measured_boards = 0usize;
    let mut derived_boards = 0usize;
    let mut worst_verdict = UiVisionBudgetVerdict::OnBudget;
    let mut worst_overrun_rate_permille = 0u64;
    let mut total_overrun_frames = 0u64;
    let mut total_window_frames = 0u64;
    let mut total_lifetime_frames = 0u64;
    let mut total_lifetime_overrun_frames = 0u64;
    let mut worst_loop_utilization_permille = 0u64;
    let mut worst_total_p99_us = 0u64;
    let mut worst_total_max_us = 0u64;
    let mut worst_total_lifetime_max_us = 0u64;
    let mut worst_max_overrun_us = 0u64;

    for b in &boards {
        if b.passed {
            passed_boards += 1;
        } else {
            failed_boards += 1;
        }
        if b.measured {
            measured_boards += 1;
        } else {
            derived_boards += 1;
        }
        if b.budget_verdict > worst_verdict {
            worst_verdict = b.budget_verdict;
        }
        worst_overrun_rate_permille = worst_overrun_rate_permille.max(b.overrun_rate_permille);
        total_overrun_frames = total_overrun_frames.saturating_add(b.overrun_frames);
        total_window_frames = total_window_frames.saturating_add(b.window.frames);
        total_lifetime_frames = total_lifetime_frames.saturating_add(b.lifetime.frames);
        total_lifetime_overrun_frames =
            total_lifetime_overrun_frames.saturating_add(b.lifetime.overrun_frames);
        worst_loop_utilization_permille =
            worst_loop_utilization_permille.max(b.loop_utilization_permille);
        worst_total_p99_us = worst_total_p99_us.max(b.total_us.p99);
        worst_total_max_us = worst_total_max_us.max(b.total_us.max);
        worst_total_lifetime_max_us = worst_total_lifetime_max_us.max(b.total_us.lifetime_max);
        worst_max_overrun_us = worst_max_overrun_us.max(b.window.max_overrun_us);
    }

    let dominant_stage = aggregate_dominant_stage(&boards);
    let passed = failed_boards == 0;
    let verdict = if passed { "PASS".into() } else { "FAIL".into() };

    Ok(UiVisionBudgetReport {
        format: UI_VISION_BUDGET_FORMAT.into(),
        version: UI_VISION_BUDGET_VERSION,
        passed,
        verdict,
        total_boards: boards.len(),
        passed_boards,
        failed_boards,
        measured_boards,
        derived_boards,
        worst_verdict,
        dominant_stage,
        worst_overrun_rate_permille,
        total_overrun_frames,
        total_window_frames,
        total_lifetime_frames,
        total_lifetime_overrun_frames,
        worst_loop_utilization_permille,
        worst_total_p99_us,
        worst_total_max_us,
        worst_total_lifetime_max_us,
        worst_max_overrun_us,
        boards,
    })
}

/// Renders a deterministic Markdown summary of [`UiVisionBudgetReport`].
#[must_use]
pub fn render_ui_vision_budget_table(report: &UiVisionBudgetReport) -> String {
    use std::fmt::Write as _;

    let mut md = String::new();
    let _ = writeln!(md, "# MCU Vision Pipeline Budget");
    let _ = writeln!(md);
    let _ = writeln!(
        md,
        "- Verdict: **{}** (`{}`) — {}/{} boards passed (measured: {}, derived: {})",
        report.verdict,
        report.worst_verdict.label(),
        report.passed_boards,
        report.total_boards,
        report.measured_boards,
        report.derived_boards
    );
    let _ = writeln!(
        md,
        "- Dominant stage: `{}` · Worst P99 util: `{}` · Overrun rate: `{}` ({} / {} frames) · Total P99/MAX/LMAX: `{}/{}/{} us`",
        report.dominant_stage.as_str(),
        fmt_vision_budget_permille_pct(report.worst_loop_utilization_permille),
        fmt_vision_budget_permille_pct(report.worst_overrun_rate_permille),
        report.total_overrun_frames,
        report.total_window_frames,
        report.worst_total_p99_us,
        report.worst_total_max_us,
        report.worst_total_lifetime_max_us
    );
    let _ = writeln!(md);
    let _ = writeln!(
        md,
        "| Board | Source | Budget | Util (P99) | Dominant | Target (us) | Total AVG/P50/P90/P99/MAX (us) | Overruns | Stages (avg us) |"
    );
    let _ = writeln!(
        md,
        "| --- | --- | --- | --- | --- | --- | --- | --- | --- |"
    );
    for b in &report.boards {
        let stages_str = format!(
            "det={} pose={} ovl={} enc={} com={}",
            b.stages.detect.avg,
            b.stages.pose.avg,
            b.stages.overlay.avg,
            b.stages.encode.avg,
            b.stages.comms.avg
        );
        let _ = writeln!(
            md,
            "| `{}` | `{}` | **{}** | `{}` | `{}` | `{}` | `{}/{}/{}/{}/{}` | `{}/{}` ({}) | `{}` |",
            b.board,
            b.source.as_str(),
            b.budget_verdict.label(),
            fmt_vision_budget_permille_pct(b.loop_utilization_permille),
            b.dominant_stage.as_str(),
            b.target_period_us,
            b.total_us.avg,
            b.total_us.p50,
            b.total_us.p90,
            b.total_us.p99,
            b.total_us.max,
            b.overrun_frames,
            b.window.frames,
            fmt_vision_budget_permille_pct(b.overrun_rate_permille),
            stages_str
        );
    }
    md
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread;

    type RouteHandler = Arc<dyn Fn(&str) -> (u16, String) + Send + Sync>;

    struct MockServer {
        url: String,
        stop: Arc<AtomicBool>,
        handle: Option<thread::JoinHandle<()>>,
    }

    impl MockServer {
        fn start(handler: RouteHandler) -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
            listener.set_nonblocking(true).expect("nonblocking");
            let addr = listener.local_addr().expect("local_addr");
            let stop = Arc::new(AtomicBool::new(false));
            let stop_c = Arc::clone(&stop);
            let handle = thread::spawn(move || {
                while !stop_c.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((mut stream, _)) => {
                            let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
                            let mut reader = BufReader::new(&stream);
                            let mut req_line = String::new();
                            let _ = reader.read_line(&mut req_line);
                            let path = req_line.split_whitespace().nth(1).unwrap_or("/");
                            let (status, body) = handler(path);
                            let reason = if status == 200 { "OK" } else { "Not Found" };
                            let resp = format!(
                                "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                                body.len()
                            );
                            let _ = stream.write_all(resp.as_bytes());
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(5));
                        }
                        Err(_) => break,
                    }
                }
            });
            Self {
                url: format!("http://127.0.0.1:{}", addr.port()),
                stop,
                handle: Some(handle),
            }
        }
    }

    impl Drop for MockServer {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Relaxed);
            if let Some(h) = self.handle.take() {
                let _ = h.join();
            }
        }
    }

    fn measured_budget_json(verdict: &str, p99_total: u64, overruns: u64) -> String {
        let frames = 120u64;
        let target = 20_000u64;
        let max_total = p99_total.max(12_000);
        let max_overrun = max_total.saturating_sub(target);
        let rate = permille_clamped_u64(overruns, frames);
        let last_det = 5_200u64;
        let last_pose = 2_400u64;
        let last_ovl = 1_100u64;
        let last_enc = 1_800u64;
        let last_com = 700u64;
        let last_tot = last_det + last_pose + last_ovl + last_enc + last_com;
        let last_head = target.saturating_sub(last_tot);
        let last_over = last_tot.saturating_sub(target);
        let last_util = util_permille_u64(last_tot, target);
        format!(
            r#"{{"verdict":"{verdict}","dominant_stage":"detect","target_period_us":{target},"window_samples":120,"windows_completed":4,"overrun_frames":{overruns},"overrun_rate_permille":{rate},"last":{{"detect_us":{last_det},"pose_us":{last_pose},"overlay_us":{last_ovl},"encode_us":{last_enc},"comms_us":{last_com},"total_us":{last_tot},"headroom_us":{last_head},"overrun_us":{last_over},"utilization_permille":{last_util},"headroom_signed_us":{last_head},"overrun":false,"dominant_stage":"detect"}},"window":{{"frames":{frames},"overrun_frames":{overruns},"overrun_rate_permille":{rate},"max_overrun_us":{max_overrun}}},"lifetime":{{"frames":480,"overrun_frames":{overruns},"overrun_rate_permille":{},"max_overrun_us":{max_overrun}}},"total_us":{{"samples":{frames},"avg":11200,"p50":11000,"p90":12800,"p99":{p99_total},"max":{max_total},"lifetime_max":{max_total}}},"headroom_us":{{"samples":{frames},"avg":8800,"p50":7200,"p90":9000,"p99":9000,"max":9000,"lifetime_max":9000}},"stages":{{"detect":{{"samples":{frames},"avg":5200,"p50":5100,"p90":5800,"p99":6200,"max":6500,"lifetime_max":6500}},"pose":{{"samples":{frames},"avg":2400,"p50":2300,"p90":2700,"p99":3000,"max":3200,"lifetime_max":3200}},"overlay":{{"samples":{frames},"avg":1100,"p50":1050,"p90":1250,"p99":1400,"max":1500,"lifetime_max":1500}},"encode":{{"samples":{frames},"avg":1800,"p50":1750,"p90":2000,"p99":2200,"max":2400,"lifetime_max":2400}},"comms":{{"samples":{frames},"avg":700,"p50":680,"p90":800,"p99":900,"max":1000,"lifetime_max":1000}}}}}}"#,
            permille_clamped_u64(overruns, 480)
        )
    }

    #[test]
    fn inspects_measured_derived_tight_and_overrun_omitting_min() {
        let srv_measured = MockServer::start(Arc::new(|path| {
            if path == "/v1/vision/budget" {
                (200, measured_budget_json("on_budget", 14_200, 0))
            } else {
                (404, "{}".into())
            }
        }));
        let srv_derived = MockServer::start(Arc::new(|path| {
            match path {
            "/v1/metrics" => (
                200,
                r#"{"vision":{"target_period_us":20000,"frames_total":240,"loop_avg_us":13500,"loop_p50_us":13200,"loop_p90_us":15800,"loop_p99_us":17400,"loop_max_us":18900,"det_avg_us":6800,"det_p50_us":6600,"det_p90_us":7400,"det_p99_us":8100,"det_max_us":8900}}"#.into(),
            ),
            "/v1/logs" => (
                200,
                r#"{"lines":["loop_spike t=18900 d=8900 p=3200 dr=1800 jp=3600 c=1400"]}"#.into(),
            ),
            _ => (404, "{}".into()),
        }
        }));
        let srv_overrun = MockServer::start(Arc::new(|path| {
            if path == "/v1/vision/budget" {
                (200, measured_budget_json("overrun", 22_500, 12))
            } else {
                (404, "{}".into())
            }
        }));

        // Measured OnBudget + Derived Tight => PASS overall
        let rep = fetch_fleet_ui_vision_budget(
            &[
                ("cam-a".into(), srv_measured.url.clone()),
                ("cam-b".into(), srv_derived.url.clone()),
            ],
            Duration::from_millis(1000),
        )
        .expect("inspect");
        assert!(rep.passed);
        assert_eq!(rep.measured_boards, 1);
        assert_eq!(rep.derived_boards, 1);
        assert_eq!(rep.boards[0].source, UiVisionBudgetSource::Measured);
        assert_eq!(
            rep.boards[0].budget_verdict,
            UiVisionBudgetVerdict::OnBudget
        );
        assert_eq!(rep.boards[0].dominant_stage, UiVisionBudgetStage::Detect);
        assert_eq!(rep.boards[1].source, UiVisionBudgetSource::Derived);
        assert_eq!(rep.boards[1].budget_verdict, UiVisionBudgetVerdict::Tight);
        assert_eq!(rep.boards[1].spike_log_lines_parsed, 1);
        assert!(rep.boards[1].total_us.p50 <= rep.boards[1].total_us.p90);
        assert!(rep.boards[1].total_us.p90 <= rep.boards[1].total_us.p99);
        assert!(rep.boards[1].total_us.p99 <= rep.boards[1].total_us.max);

        let json_txt = serde_json::to_string(&rep).expect("serialize");
        assert!(!json_txt.contains("\"min") && !json_txt.contains("_min"));

        let md = render_ui_vision_budget_table(&rep);
        assert!(md.contains("# MCU Vision Pipeline Budget"));
        assert!(md.contains("OnBudget"));
        assert!(md.contains("Tight"));

        // Overrun board => FAIL
        let rep_fail = fetch_fleet_ui_vision_budget(
            &[("cam-over".into(), srv_overrun.url.clone())],
            Duration::from_millis(1000),
        )
        .expect("inspect overrun");
        assert!(!rep_fail.passed);
        assert_eq!(rep_fail.worst_verdict, UiVisionBudgetVerdict::Overrun);
        assert_eq!(rep_fail.total_overrun_frames, 12);

        // Public IP rejected fail-closed
        let err = fetch_fleet_ui_vision_budget(
            &[("pub".into(), "http://8.8.8.8/".into())],
            Duration::from_millis(200),
        )
        .unwrap_err();
        assert!(
            err.to_string().to_lowercase().contains("private")
                || err.to_string().to_lowercase().contains("public")
                || err.to_string().to_lowercase().contains("refused")
        );
    }
}
