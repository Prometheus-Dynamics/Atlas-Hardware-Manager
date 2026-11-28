//! Live multi-stage pipeline latency profiler & worst-frame spike attribution inspector for
//! on-device MCU HTTP endpoints (`atlas-next esp ui-stage-profiler` / `esp.ui_stage_profiler`).
//!
//! Probes `/v1/profiler`, `/v1/metrics`, and `/v1/logs` on strictly validated local device HTTP
//! endpoints with honest provenance:
//! - `source = "measured"` when firmware exposes an explicit `stage_profiler` block (Daedalus
//!   `McuPipelineStageProfiler` / `write_stage_profiler_json`).
//! - `source = "spike_logs"` when live `/v1/logs` contain `loop_spike` breakdown lines
//!   (`t= d= ip= jp= b4= ae= dr= p= c= v= e=`), parsing exact per-stage microsecond attribution
//!   for every observed spike and the single worst frame.
//! - `source = "synthesized"` when neither explicit profiler telemetry nor `loop_spike` logs are
//!   present, deriving a clean `det` / `isp` / `other` breakdown from live `/v1/metrics`
//!   (`loop_*_us`, `total_*_us`, `det_*_us`).
//!
//! Strictly omits `min` everywhere (`AVG / P50 / P90 / P99 / MAX` + `lifetime_max_us` only).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::io::{Read, Write};
use std::net::{IpAddr, SocketAddr, TcpStream};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::EspError;
use crate::tunnel::validate_direct_device_http_url;
use crate::ui_net::slug_for_device_url;

/// Schema identifier for [`UiStageProfilerReport`].
pub const UI_STAGE_PROFILER_FORMAT: &str = "atlas.esp-ui-stage-profiler";

/// Schema version for [`UI_STAGE_PROFILER_FORMAT`].
pub const UI_STAGE_PROFILER_VERSION: u32 = 1;

/// Default per-endpoint HTTP timeout for [`fetch_ui_stage_profiler`] (`2_000 ms`).
pub const DEFAULT_UI_STAGE_PROFILER_TIMEOUT_MS: u64 = 2_000;

/// Default frame-budget spike threshold in microseconds (`33_333 us` = 30 FPS period).
pub const DEFAULT_STAGE_SPIKE_THRESHOLD_US: u64 = 33_333;

const MAX_HTTP_BODY_BYTES: usize = 512 * 1024;

/// Honest provenance indicator for stage-profiler readings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiStageProfilerSource {
    /// Directly measured from `/v1/profiler` or an explicit `stage_profiler` block in `/v1/metrics`.
    Measured,
    /// Parsed from live `loop_spike` stage breakdown entries in `/v1/logs`.
    SpikeLogs,
    /// Synthesized cleanly from live `/v1/metrics` (`det_*_us` / `isp_*_us` / `loop_*_us`)
    /// because neither explicit profiler telemetry nor `loop_spike` logs were present.
    Synthesized,
}

impl UiStageProfilerSource {
    /// Canonical lowercase wire label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Measured => "measured",
            Self::SpikeLogs => "spike_logs",
            Self::Synthesized => "synthesized",
        }
    }
}

/// Monotonic microsecond latency window (`AVG / P50 / P90 / P99 / MAX` + `lifetime_max_us`,
/// strictly omitting `min`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiStageWindowUs {
    pub avg_us: u64,
    pub p50_us: u64,
    pub p90_us: u64,
    pub p99_us: u64,
    pub max_us: u64,
    pub lifetime_max_us: u64,
}

impl UiStageWindowUs {
    /// Normalizes a microsecond window so `p50 <= p90 <= p99 <= max <= lifetime_max` and `avg <= max`.
    #[must_use]
    pub fn normalized(
        avg_us: u64,
        p50_us: u64,
        p90_us: u64,
        p99_us: u64,
        max_us: u64,
        lifetime_max_us: u64,
    ) -> Self {
        let p90 = p90_us.max(p50_us);
        let p99 = p99_us.max(p90);
        let max = max_us.max(p99).max(avg_us);
        let lifetime_max = lifetime_max_us.max(max);
        Self {
            avg_us: avg_us.min(max),
            p50_us,
            p90_us: p90,
            p99_us: p99,
            max_us: max,
            lifetime_max_us: lifetime_max,
        }
    }

    /// Flat monotonic microsecond window from a single duration.
    #[must_use]
    pub const fn flat(us: u64) -> Self {
        Self {
            avg_us: us,
            p50_us: us,
            p90_us: us,
            p99_us: us,
            max_us: us,
            lifetime_max_us: us,
        }
    }

    /// Summarizes a slice of microsecond samples into a monotonic window (omitting `min`).
    #[must_use]
    pub fn from_samples(samples: &[u64]) -> Self {
        if samples.is_empty() {
            return Self::flat(0);
        }
        let mut sorted = samples.to_vec();
        sorted.sort_unstable();
        let n = sorted.len();
        let pick = |pct: usize| -> u64 {
            let idx = ((n * pct).div_ceil(100)).saturating_sub(1).min(n - 1);
            sorted[idx]
        };
        let p50 = pick(50);
        let p90 = pick(90).max(p50);
        let p99 = pick(99).max(p90);
        let max = sorted[n - 1].max(p99);
        let sum: u128 = sorted.iter().map(|&v| u128::from(v)).sum();
        let avg = ((sum / (n as u128)) as u64).min(max);
        Self::normalized(avg, p50, p90, p99, max, max)
    }
}

/// Rolling microsecond latency distribution for one pipeline stage (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiStageProfileEntry {
    pub tag: String,
    pub avg_us: u64,
    pub p50_us: u64,
    pub p90_us: u64,
    pub p99_us: u64,
    pub max_us: u64,
    pub lifetime_max_us: u64,
}

/// Exact single-stage microsecond duration captured on the worst frame.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiWorstFrameStageSample {
    pub tag: String,
    pub us: u64,
}

/// Exact spike-attribution snapshot for the single worst `total_us` frame in the window.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiWorstFrameProfile {
    pub frame_idx: u64,
    pub total_us: u64,
    pub dominant_stage: String,
    pub dominant_stage_us: u64,
    pub dominant_share_permille: u64,
    pub unaccounted_us: u64,
    pub stage_us: Vec<UiWorstFrameStageSample>,
}

/// Parsed single `loop_spike` log entry (`t= d= ip= jp= b4= ae= dr= p= c= v= e=`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedLoopSpike {
    pub frame_idx: u64,
    pub total_us: u64,
    pub stages: Vec<(String, u64)>,
}

/// Per-board multi-stage pipeline latency profiler & worst-frame attribution summary
/// (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiStageProfilerBoardSummary {
    pub board: String,
    pub url: String,
    pub reachable: bool,
    pub source: UiStageProfilerSource,
    pub measured: bool,
    pub passed: bool,
    pub verdict: String,
    pub total: UiStageWindowUs,
    pub spike_threshold_us: u64,
    pub spike_count: u64,
    pub stage_count: usize,
    pub stages: Vec<UiStageProfileEntry>,
    pub worst_frame: UiWorstFrameProfile,
    pub spike_log_lines_parsed: usize,
}

/// Fleet-wide multi-stage pipeline profiler & worst-frame spike attribution report
/// (`atlas.esp-ui-stage-profiler` v1, strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiStageProfilerReport {
    pub format: String,
    pub version: u32,
    pub passed: bool,
    pub verdict: String,
    pub total_boards: usize,
    pub passed_boards: usize,
    pub failed_boards: usize,
    pub measured_boards: usize,
    pub spike_log_boards: usize,
    pub synthesized_boards: usize,
    pub total_spike_count: u64,
    pub worst_total_p99_us: u64,
    pub worst_total_max_us: u64,
    pub worst_lifetime_max_us: u64,
    pub worst_unaccounted_us: u64,
    pub worst_dominant_stage: String,
    pub worst_dominant_stage_us: u64,
    pub worst_dominant_share_permille: u64,
    pub boards: Vec<UiStageProfilerBoardSummary>,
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
        "GET {path} HTTP/1.1\r\nHost: {host_hdr}\r\nAccept: application/json, text/plain\r\nConnection: close\r\n\r\n"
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
            Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(err)
                if matches!(
                    err.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) && !buf.is_empty() =>
            {
                break;
            }
            Err(_) => return None,
        }
    }

    let split = buf.windows(4).position(|w| w == b"\r\n\r\n")?;
    let head = std::str::from_utf8(&buf[..split]).ok()?;
    let status = head
        .lines()
        .next()?
        .split_whitespace()
        .nth(1)?
        .parse::<u16>()
        .ok()?;
    if !(200..=299).contains(&status) {
        return None;
    }
    let is_chunked = head.lines().any(|line| {
        let lower = line.to_ascii_lowercase();
        lower.starts_with("transfer-encoding:") && lower.contains("chunked")
    });
    let raw_body = &buf[split + 4..];
    if is_chunked {
        decode_chunked_body(raw_body)
    } else {
        Some(raw_body.to_vec())
    }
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
        if data.len() < len + 2 || out.len() + len > MAX_HTTP_BODY_BYTES {
            return None;
        }
        out.extend_from_slice(&data[..len]);
        data = &data[len + 2..];
    }
}

fn http_get_json_opt(
    ip: IpAddr,
    port: u16,
    host_hdr: &str,
    path: &str,
    timeout: Duration,
) -> Option<Value> {
    let body = http_get_body_opt(ip, port, host_hdr, path, timeout)?;
    serde_json::from_slice::<Value>(&body).ok()
}

fn read_u64_any(obj: &Value, keys: &[&str]) -> Option<u64> {
    for &k in keys {
        if let Some(v) = obj.get(k) {
            if let Some(n) = v.as_u64() {
                return Some(n);
            }
            if let Some(f) = v.as_f64()
                && f.is_finite()
                && f >= 0.0
            {
                return Some(f.round() as u64);
            }
            if let Some(s) = v.as_str()
                && let Ok(n) = s.trim().parse::<u64>()
            {
                return Some(n);
            }
        }
    }
    None
}

fn parse_duration_us_token(raw: &str) -> Option<u64> {
    let trimmed = raw.trim().trim_end_matches([',', ';', ')', ']', '}']);
    if let Some(ms_s) = trimmed.strip_suffix("ms") {
        let v = ms_s.parse::<f64>().ok()?;
        if v.is_finite() && v >= 0.0 {
            return Some((v * 1000.0).round() as u64);
        }
        return None;
    }
    let us_s = trimmed
        .strip_suffix("us")
        .or_else(|| trimmed.strip_suffix("µs"))
        .unwrap_or(trimmed);
    us_s.parse::<u64>().ok()
}

fn canonical_spike_stage_tag(key: &str) -> Option<&'static str> {
    match key {
        "d" | "det" => Some("det"),
        "ip" | "isp" | "ppa" => Some("isp"),
        "jp" | "jpeg" | "jpg" => Some("jpeg"),
        "b4" | "b64" => Some("b4"),
        "ae" => Some("ae"),
        "dr" | "draw" | "ovl" => Some("draw"),
        "p" | "pose" => Some("pose"),
        "c" | "com" => Some("com"),
        "v" | "vs" => Some("vs"),
        "e" | "eth" => Some("eth"),
        "w" | "wait" => Some("wait"),
        _ => None,
    }
}

/// Parses one firmware `loop_spike` log line containing `t= d= ip= jp= b4= ae= dr= p= c= v= e=`
/// microsecond stage tokens into a [`ParsedLoopSpike`].
#[must_use]
pub fn parse_loop_spike_line(line: &str, default_frame_idx: u64) -> Option<ParsedLoopSpike> {
    if !line.contains("loop_spike") {
        return None;
    }
    let mut frame_idx = default_frame_idx;
    let mut total_us: Option<u64> = None;
    let mut seen_order: Vec<String> = Vec::new();
    let mut stage_map: BTreeMap<String, u64> = BTreeMap::new();

    for tok in line.split_whitespace() {
        let clean = tok.trim_matches(['[', ']', '(', ')', ',', ';']);
        let Some((k, v)) = clean.split_once('=') else {
            continue;
        };
        let key = k.trim().to_ascii_lowercase();
        if matches!(key.as_str(), "f" | "frame" | "frame_idx" | "idx") {
            if let Some(n) = parse_duration_us_token(v) {
                frame_idx = n;
            }
            continue;
        }
        if matches!(key.as_str(), "t" | "total" | "total_us" | "loop") {
            if let Some(us) = parse_duration_us_token(v) {
                total_us = Some(us);
            }
            continue;
        }
        if let Some(tag) = canonical_spike_stage_tag(&key)
            && let Some(us) = parse_duration_us_token(v)
        {
            let tag_s = tag.to_owned();
            if !stage_map.contains_key(&tag_s) {
                seen_order.push(tag_s.clone());
            }
            stage_map.insert(tag_s, us);
        }
    }

    let sum_stages: u64 = stage_map.values().copied().sum();
    let total = total_us.unwrap_or(sum_stages);
    if total == 0 && stage_map.is_empty() {
        return None;
    }
    let stages = seen_order
        .into_iter()
        .filter_map(|tag| stage_map.get(&tag).copied().map(|us| (tag, us)))
        .collect();
    Some(ParsedLoopSpike {
        frame_idx,
        total_us: total,
        stages,
    })
}

fn extract_log_lines_from_body(body: &[u8]) -> Vec<String> {
    if let Ok(val) = serde_json::from_slice::<Value>(body) {
        let arr = val
            .as_array()
            .or_else(|| val.get("logs").and_then(Value::as_array))
            .or_else(|| val.get("lines").and_then(Value::as_array))
            .or_else(|| val.get("entries").and_then(Value::as_array))
            .or_else(|| val.get("events").and_then(Value::as_array));
        if let Some(items) = arr {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                if let Some(s) = item.as_str() {
                    out.push(s.to_owned());
                } else if let Some(obj) = item.as_object() {
                    for key in ["line", "msg", "message", "text", "raw"] {
                        if let Some(s) = obj.get(key).and_then(Value::as_str) {
                            out.push(s.to_owned());
                            break;
                        }
                    }
                }
            }
            return out;
        }
    }
    String::from_utf8_lossy(body)
        .lines()
        .map(ToOwned::to_owned)
        .collect()
}

fn parse_window_value(val: &Value) -> Option<UiStageWindowUs> {
    let obj = val.as_object()?;
    let v = Value::Object(obj.clone());
    let avg = read_u64_any(&v, &["avg_us", "avg"])?;
    let p50 = read_u64_any(&v, &["p50_us", "p50"]).unwrap_or(avg);
    let p90 = read_u64_any(&v, &["p90_us", "p90"]).unwrap_or(p50);
    let p99 = read_u64_any(&v, &["p99_us", "p99"]).unwrap_or(p90);
    let max = read_u64_any(&v, &["max_us", "max"]).unwrap_or(p99.max(avg));
    let lifetime_max = read_u64_any(&v, &["lifetime_max_us", "lifetime_max"]).unwrap_or(max);
    Some(UiStageWindowUs::normalized(
        avg,
        p50,
        p90,
        p99,
        max,
        lifetime_max,
    ))
}

fn finalize_worst_frame(
    frame_idx: u64,
    total_us: u64,
    stages: &mut [UiStageProfileEntry],
    raw_stage_us: Vec<UiWorstFrameStageSample>,
) -> UiWorstFrameProfile {
    // Ensure worst_frame.stage_us aligns 1:1 with `stages` and never exceeds each stage's max_us.
    let by_tag: BTreeMap<&str, u64> = raw_stage_us
        .iter()
        .map(|s| (s.tag.as_str(), s.us))
        .collect();
    let mut aligned = Vec::with_capacity(stages.len());
    let mut sum_stage_us = 0u64;
    let mut dominant_stage = String::new();
    let mut dominant_stage_us = 0u64;

    for st in stages.iter_mut() {
        let us = by_tag.get(st.tag.as_str()).copied().unwrap_or(0);
        if us > st.max_us {
            st.max_us = us;
            st.lifetime_max_us = st.lifetime_max_us.max(st.max_us);
        }
        sum_stage_us = sum_stage_us.saturating_add(us);
        if dominant_stage.is_empty() || us > dominant_stage_us {
            dominant_stage = st.tag.clone();
            dominant_stage_us = us;
        }
        aligned.push(UiWorstFrameStageSample {
            tag: st.tag.clone(),
            us,
        });
    }

    let dominant_share_permille = if total_us > 0 {
        ((u128::from(dominant_stage_us) * 1000) / u128::from(total_us)).min(1000) as u64
    } else {
        0
    };
    let unaccounted_us = total_us.saturating_sub(sum_stage_us);

    UiWorstFrameProfile {
        frame_idx,
        total_us,
        dominant_stage,
        dominant_stage_us,
        dominant_share_permille,
        unaccounted_us,
        stage_us: aligned,
    }
}

fn reconcile_spike_threshold_and_count(
    total_max_us: u64,
    spike_threshold_us: u64,
    spike_count: u64,
) -> (u64, u64) {
    if spike_threshold_us == 0 {
        return (0, spike_count);
    }
    if spike_count > 0 && total_max_us <= spike_threshold_us {
        // Maintain Gaia invariant: when spike_count > 0 and spike_threshold_us > 0,
        // total.max_us MUST exceed spike_threshold_us.
        let adjusted = total_max_us.saturating_sub(1);
        return (adjusted, spike_count);
    }
    if spike_count == 0 && total_max_us > spike_threshold_us {
        return (spike_threshold_us, 1);
    }
    (spike_threshold_us, spike_count)
}

fn parse_measured_profiler(
    block: &Value,
) -> Option<(
    UiStageWindowUs,
    u64,
    u64,
    Vec<UiStageProfileEntry>,
    UiWorstFrameProfile,
)> {
    let total = block.get("total").and_then(parse_window_value)?;
    let raw_stages = block.get("stages").and_then(Value::as_array)?;
    if raw_stages.is_empty() {
        return None;
    }

    let mut seen = BTreeSet::new();
    let mut stages = Vec::with_capacity(raw_stages.len());
    for item in raw_stages {
        let tag = item
            .get("tag")
            .or_else(|| item.get("name"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())?
            .to_owned();
        if !seen.insert(tag.clone()) {
            continue;
        }
        let w = parse_window_value(item)?;
        stages.push(UiStageProfileEntry {
            tag,
            avg_us: w.avg_us,
            p50_us: w.p50_us,
            p90_us: w.p90_us,
            p99_us: w.p99_us,
            max_us: w.max_us,
            lifetime_max_us: w.lifetime_max_us,
        });
    }
    if stages.is_empty() {
        return None;
    }

    let mut total = total;
    let wf_obj = block.get("worst_frame")?;
    let frame_idx = read_u64_any(wf_obj, &["frame_idx", "frame"]).unwrap_or(0);
    let wf_total_us = read_u64_any(wf_obj, &["total_us", "total"]).unwrap_or(total.max_us);
    if wf_total_us > total.max_us {
        total.max_us = wf_total_us;
        total.lifetime_max_us = total.lifetime_max_us.max(total.max_us);
    }

    let mut raw_wf_stages: Vec<UiWorstFrameStageSample> = Vec::new();
    if let Some(su) = wf_obj.get("stage_us") {
        match su {
            Value::Array(arr) => {
                if arr.iter().all(Value::is_u64) {
                    for (st, val) in stages.iter().zip(arr.iter()) {
                        raw_wf_stages.push(UiWorstFrameStageSample {
                            tag: st.tag.clone(),
                            us: val.as_u64().unwrap_or(0),
                        });
                    }
                } else {
                    for item in arr {
                        let Some(tag) = item
                            .get("tag")
                            .or_else(|| item.get("name"))
                            .and_then(Value::as_str)
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                        else {
                            continue;
                        };
                        let us = read_u64_any(item, &["us"]).unwrap_or(0);
                        raw_wf_stages.push(UiWorstFrameStageSample {
                            tag: tag.to_owned(),
                            us,
                        });
                    }
                }
            }
            Value::Object(map) => {
                for (k, v) in map {
                    if let Some(us) = v.as_u64() {
                        raw_wf_stages.push(UiWorstFrameStageSample {
                            tag: k.trim().to_owned(),
                            us,
                        });
                    }
                }
            }
            _ => {}
        }
    } else if let Some(arr) = wf_obj.get("stages").and_then(Value::as_array) {
        for item in arr {
            let Some(tag) = item
                .get("tag")
                .or_else(|| item.get("name"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            else {
                continue;
            };
            let us = read_u64_any(item, &["us"]).unwrap_or(0);
            raw_wf_stages.push(UiWorstFrameStageSample {
                tag: tag.to_owned(),
                us,
            });
        }
    }

    let worst_frame = finalize_worst_frame(frame_idx, wf_total_us, &mut stages, raw_wf_stages);
    let raw_thresh =
        read_u64_any(block, &["spike_threshold_us"]).unwrap_or(DEFAULT_STAGE_SPIKE_THRESHOLD_US);
    let raw_count = read_u64_any(block, &["spike_count"]).unwrap_or(0);
    let (spike_threshold_us, spike_count) =
        reconcile_spike_threshold_and_count(total.max_us, raw_thresh, raw_count);

    Some((total, spike_threshold_us, spike_count, stages, worst_frame))
}

fn read_metrics_window(metrics: Option<&Value>, prefix: &str) -> Option<UiStageWindowUs> {
    let m = metrics?;
    let vision = m.get("vision").unwrap_or(m);
    let read_pair = |suffix: &str| {
        let k_us = format!("{prefix}_{suffix}_us");
        read_u64_any(vision, &[&k_us]).or_else(|| read_u64_any(m, &[&k_us]))
    };
    let avg = read_pair("avg");
    let p50 = read_pair("p50");
    let p90 = read_pair("p90");
    let p99 = read_pair("p99");
    let max = read_pair("max");
    if avg.is_none() && p50.is_none() && p90.is_none() && p99.is_none() && max.is_none() {
        return None;
    }
    let avg_v = avg.or(p50).or(max).unwrap_or(0);
    let p50_v = p50.unwrap_or(avg_v);
    let p90_v = p90.unwrap_or(p50_v);
    let p99_v = p99.unwrap_or(p90_v);
    let max_v = max.unwrap_or(p99_v.max(avg_v));
    Some(UiStageWindowUs::normalized(
        avg_v, p50_v, p90_v, p99_v, max_v, max_v,
    ))
}

fn build_from_spike_logs(
    spikes: &[ParsedLoopSpike],
    metrics: Option<&Value>,
) -> (
    UiStageWindowUs,
    u64,
    u64,
    Vec<UiStageProfileEntry>,
    UiWorstFrameProfile,
) {
    let spike_totals: Vec<u64> = spikes.iter().map(|s| s.total_us).collect();
    let spike_window = UiStageWindowUs::from_samples(&spike_totals);

    // Combine rolling metrics loop window (if present) with observed worst spike max so
    // worst_frame.total_us <= total.max_us always holds.
    let mut total = read_metrics_window(metrics, "loop")
        .or_else(|| read_metrics_window(metrics, "total"))
        .unwrap_or(spike_window);
    if spike_window.max_us > total.max_us {
        total.max_us = spike_window.max_us;
        total.lifetime_max_us = total.lifetime_max_us.max(total.max_us);
    }

    // Collect canonical ordered list of all stage tags seen across spikes.
    let mut tag_order: Vec<String> = Vec::new();
    let mut samples_by_tag: BTreeMap<String, Vec<u64>> = BTreeMap::new();
    for sp in spikes {
        for (tag, _) in &sp.stages {
            if !samples_by_tag.contains_key(tag) {
                tag_order.push(tag.clone());
                samples_by_tag.insert(tag.clone(), Vec::new());
            }
        }
    }
    for sp in spikes {
        let local: BTreeMap<&str, u64> = sp.stages.iter().map(|(k, v)| (k.as_str(), *v)).collect();
        for tag in &tag_order {
            let v = local.get(tag.as_str()).copied().unwrap_or(0);
            if let Some(bucket) = samples_by_tag.get_mut(tag) {
                bucket.push(v);
            }
        }
    }

    let mut stages: Vec<UiStageProfileEntry> = tag_order
        .iter()
        .map(|tag| {
            let w = UiStageWindowUs::from_samples(
                samples_by_tag.get(tag).map(Vec::as_slice).unwrap_or(&[]),
            );
            UiStageProfileEntry {
                tag: tag.clone(),
                avg_us: w.avg_us,
                p50_us: w.p50_us,
                p90_us: w.p90_us,
                p99_us: w.p99_us,
                max_us: w.max_us,
                lifetime_max_us: w.lifetime_max_us,
            }
        })
        .collect();

    if stages.is_empty() {
        stages.push(UiStageProfileEntry {
            tag: "loop".into(),
            avg_us: total.avg_us,
            p50_us: total.p50_us,
            p90_us: total.p90_us,
            p99_us: total.p99_us,
            max_us: total.max_us,
            lifetime_max_us: total.lifetime_max_us,
        });
    }

    // Pick single worst spike frame (ties broken by earliest frame_idx for determinism).
    let worst = spikes
        .iter()
        .max_by(|a, b| {
            a.total_us
                .cmp(&b.total_us)
                .then_with(|| b.frame_idx.cmp(&a.frame_idx))
        })
        .expect("spikes non-empty");
    let wf_samples: Vec<UiWorstFrameStageSample> = if worst.stages.is_empty() {
        vec![UiWorstFrameStageSample {
            tag: "loop".into(),
            us: worst.total_us,
        }]
    } else {
        worst
            .stages
            .iter()
            .map(|(tag, us)| UiWorstFrameStageSample {
                tag: tag.clone(),
                us: *us,
            })
            .collect()
    };

    let worst_frame =
        finalize_worst_frame(worst.frame_idx, worst.total_us, &mut stages, wf_samples);
    let min_spike_total = spikes.iter().map(|s| s.total_us).min().unwrap_or(0);
    let raw_thresh = if min_spike_total > 0 && min_spike_total <= DEFAULT_STAGE_SPIKE_THRESHOLD_US {
        min_spike_total.saturating_sub(1)
    } else {
        DEFAULT_STAGE_SPIKE_THRESHOLD_US
    };
    let count_above = spikes.iter().filter(|s| s.total_us > raw_thresh).count() as u64;
    let (spike_threshold_us, spike_count) =
        reconcile_spike_threshold_and_count(total.max_us, raw_thresh, count_above.max(1));

    (total, spike_threshold_us, spike_count, stages, worst_frame)
}

fn build_synthesized(
    metrics: Option<&Value>,
) -> (
    UiStageWindowUs,
    u64,
    u64,
    Vec<UiStageProfileEntry>,
    UiWorstFrameProfile,
) {
    let det_w = read_metrics_window(metrics, "det");
    let isp_w = read_metrics_window(metrics, "isp").or_else(|| read_metrics_window(metrics, "ppa"));
    let loop_w = read_metrics_window(metrics, "loop")
        .or_else(|| read_metrics_window(metrics, "total"))
        .or_else(|| read_metrics_window(metrics, "frame"));

    let mut total = loop_w.or(det_w).unwrap_or_else(|| UiStageWindowUs::flat(1));
    let mut stages = Vec::new();
    let mut wf_samples = Vec::new();

    let mut accounted_max = 0u64;
    if let Some(d) = det_w {
        let clamped_max = d.max_us.min(total.max_us);
        let entry = UiStageWindowUs::normalized(
            d.avg_us.min(clamped_max),
            d.p50_us.min(clamped_max),
            d.p90_us.min(clamped_max),
            d.p99_us.min(clamped_max),
            clamped_max,
            d.lifetime_max_us.max(clamped_max),
        );
        stages.push(UiStageProfileEntry {
            tag: "det".into(),
            avg_us: entry.avg_us,
            p50_us: entry.p50_us,
            p90_us: entry.p90_us,
            p99_us: entry.p99_us,
            max_us: entry.max_us,
            lifetime_max_us: entry.lifetime_max_us,
        });
        wf_samples.push(UiWorstFrameStageSample {
            tag: "det".into(),
            us: entry.max_us,
        });
        accounted_max = accounted_max.saturating_add(entry.max_us);
    }

    if let Some(i) = isp_w {
        let rem = total.max_us.saturating_sub(accounted_max);
        let clamped_max = i.max_us.min(rem);
        let entry = UiStageWindowUs::normalized(
            i.avg_us.min(clamped_max),
            i.p50_us.min(clamped_max),
            i.p90_us.min(clamped_max),
            i.p99_us.min(clamped_max),
            clamped_max,
            i.lifetime_max_us.max(clamped_max),
        );
        stages.push(UiStageProfileEntry {
            tag: "isp".into(),
            avg_us: entry.avg_us,
            p50_us: entry.p50_us,
            p90_us: entry.p90_us,
            p99_us: entry.p99_us,
            max_us: entry.max_us,
            lifetime_max_us: entry.lifetime_max_us,
        });
        wf_samples.push(UiWorstFrameStageSample {
            tag: "isp".into(),
            us: entry.max_us,
        });
        accounted_max = accounted_max.saturating_add(entry.max_us);
    }

    let remaining_max = total.max_us.saturating_sub(accounted_max);
    if remaining_max > 0 || stages.is_empty() {
        let tag = if stages.is_empty() { "loop" } else { "other" };
        let avg_rem = total
            .avg_us
            .saturating_sub(stages.iter().map(|s| s.avg_us).sum::<u64>())
            .min(remaining_max);
        let p50_rem = total
            .p50_us
            .saturating_sub(stages.iter().map(|s| s.p50_us).sum::<u64>())
            .min(remaining_max);
        let p90_rem = total
            .p90_us
            .saturating_sub(stages.iter().map(|s| s.p90_us).sum::<u64>())
            .min(remaining_max);
        let p99_rem = total
            .p99_us
            .saturating_sub(stages.iter().map(|s| s.p99_us).sum::<u64>())
            .min(remaining_max);
        let rem_w = UiStageWindowUs::normalized(
            avg_rem,
            p50_rem,
            p90_rem,
            p99_rem,
            remaining_max,
            remaining_max,
        );
        stages.push(UiStageProfileEntry {
            tag: tag.into(),
            avg_us: rem_w.avg_us,
            p50_us: rem_w.p50_us,
            p90_us: rem_w.p90_us,
            p99_us: rem_w.p99_us,
            max_us: rem_w.max_us,
            lifetime_max_us: rem_w.lifetime_max_us,
        });
        wf_samples.push(UiWorstFrameStageSample {
            tag: tag.into(),
            us: rem_w.max_us,
        });
    }

    let frames_total = metrics
        .and_then(|m| {
            m.get("vision")
                .and_then(|v| read_u64_any(v, &["frames_total", "frames"]))
                .or_else(|| read_u64_any(m, &["frames_total", "frames"]))
        })
        .unwrap_or(0);
    let worst_frame = finalize_worst_frame(frames_total, total.max_us, &mut stages, wf_samples);
    total.lifetime_max_us = total.lifetime_max_us.max(total.max_us);

    let thresh = DEFAULT_STAGE_SPIKE_THRESHOLD_US;
    let raw_count = u64::from(total.max_us > thresh);
    let (spike_threshold_us, spike_count) =
        reconcile_spike_threshold_and_count(total.max_us, thresh, raw_count);

    (total, spike_threshold_us, spike_count, stages, worst_frame)
}

/// Fetches multi-stage pipeline profiler telemetry and worst-frame spike attribution from one
/// strictly validated local MCU HTTP endpoint.
pub fn fetch_ui_stage_profiler(
    label: Option<&str>,
    url: &str,
    timeout_ms: u64,
) -> Result<UiStageProfilerBoardSummary, EspError> {
    let valid = validate_direct_device_http_url(url)?;
    let ip: IpAddr = valid
        .host
        .parse()
        .map_err(|_| EspError::InvalidArg(format!("expected literal IP in {url:?}")))?;
    let host_hdr = if valid.port == 80 {
        valid.host.clone()
    } else {
        format!("{}:{}", valid.host, valid.port)
    };
    let timeout = Duration::from_millis(timeout_ms.clamp(200, 15_000));
    let board = label
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| slug_for_device_url(&valid.normalized_url));

    let profiler_val = http_get_json_opt(ip, valid.port, &host_hdr, "/v1/profiler", timeout);
    let metrics_val = http_get_json_opt(ip, valid.port, &host_hdr, "/v1/metrics", timeout);
    let logs_body = http_get_body_opt(ip, valid.port, &host_hdr, "/v1/logs", timeout);
    let reachable = profiler_val.is_some() || metrics_val.is_some() || logs_body.is_some();

    // 1. Measured explicit profiler JSON (`/v1/profiler` or `/v1/metrics` `stage_profiler`).
    let explicit_block = profiler_val
        .as_ref()
        .and_then(|v| v.get("stage_profiler").or(Some(v)))
        .or_else(|| metrics_val.as_ref().and_then(|m| m.get("stage_profiler")));

    let mut spikes: Vec<ParsedLoopSpike> = Vec::new();
    if let Some(body) = logs_body.as_deref() {
        for (idx, line) in extract_log_lines_from_body(body).iter().enumerate() {
            if let Some(sp) = parse_loop_spike_line(line, (idx as u64) + 1) {
                spikes.push(sp);
            }
        }
    }
    let spike_log_lines_parsed = spikes.len();

    let (source, total, spike_threshold_us, spike_count, stages, worst_frame) =
        if let Some((total, thresh, count, stages, wf)) =
            explicit_block.and_then(parse_measured_profiler)
        {
            (
                UiStageProfilerSource::Measured,
                total,
                thresh,
                count,
                stages,
                wf,
            )
        } else if !spikes.is_empty() {
            let (total, thresh, count, stages, wf) =
                build_from_spike_logs(&spikes, metrics_val.as_ref());
            (
                UiStageProfilerSource::SpikeLogs,
                total,
                thresh,
                count,
                stages,
                wf,
            )
        } else {
            let (total, thresh, count, stages, wf) = build_synthesized(metrics_val.as_ref());
            (
                UiStageProfilerSource::Synthesized,
                total,
                thresh,
                count,
                stages,
                wf,
            )
        };

    let passed = reachable && spike_count == 0;
    let verdict = if passed {
        "PASS"
    } else if !reachable {
        "UNREACHABLE"
    } else {
        "SPIKE"
    }
    .to_owned();

    Ok(UiStageProfilerBoardSummary {
        board,
        url: valid.normalized_url,
        reachable,
        source,
        measured: matches!(source, UiStageProfilerSource::Measured),
        passed,
        verdict,
        total,
        spike_threshold_us,
        spike_count,
        stage_count: stages.len(),
        stages,
        worst_frame,
        spike_log_lines_parsed,
    })
}

/// Fetches multi-stage pipeline profiler telemetry concurrently across one or more local MCUs.
pub fn fetch_fleet_ui_stage_profiler(
    targets: &[(String, String)],
    timeout_ms: u64,
) -> Result<UiStageProfilerReport, EspError> {
    if targets.is_empty() {
        return Err(EspError::InvalidArg(
            "ui-stage-profiler requires at least one target board".into(),
        ));
    }
    for (_, url) in targets {
        let _ = validate_direct_device_http_url(url)?;
    }

    let mut boards: Vec<UiStageProfilerBoardSummary> = std::thread::scope(|s| {
        let handles: Vec<_> = targets
            .iter()
            .map(|(lbl, url)| {
                let l = lbl.clone();
                let u = url.clone();
                s.spawn(move || fetch_ui_stage_profiler(Some(&l), &u, timeout_ms))
            })
            .collect();
        let mut out = Vec::with_capacity(handles.len());
        for h in handles {
            let res = h
                .join()
                .map_err(|_| EspError::Io("ui-stage-profiler worker thread panicked".into()))??;
            out.push(res);
        }
        Ok::<_, EspError>(out)
    })?;
    boards.sort_by(|a, b| a.board.cmp(&b.board));

    let total_boards = boards.len();
    let passed_boards = boards.iter().filter(|b| b.passed).count();
    let failed_boards = total_boards - passed_boards;
    let measured_boards = boards
        .iter()
        .filter(|b| b.source == UiStageProfilerSource::Measured)
        .count();
    let spike_log_boards = boards
        .iter()
        .filter(|b| b.source == UiStageProfilerSource::SpikeLogs)
        .count();
    let synthesized_boards = boards
        .iter()
        .filter(|b| b.source == UiStageProfilerSource::Synthesized)
        .count();

    let mut total_spike_count = 0u64;
    let mut worst_total_p99_us = 0u64;
    let mut worst_total_max_us = 0u64;
    let mut worst_lifetime_max_us = 0u64;
    let mut worst_unaccounted_us = 0u64;
    let mut worst_seen: Option<u64> = None;
    let mut worst_dominant_stage = String::new();
    let mut worst_dominant_stage_us = 0u64;
    let mut worst_dominant_share_permille = 0u64;

    for b in &boards {
        total_spike_count = total_spike_count.saturating_add(b.spike_count);
        worst_total_p99_us = worst_total_p99_us.max(b.total.p99_us);
        worst_total_max_us = worst_total_max_us.max(b.total.max_us);
        worst_lifetime_max_us = worst_lifetime_max_us.max(b.total.lifetime_max_us);
        worst_unaccounted_us = worst_unaccounted_us.max(b.worst_frame.unaccounted_us);
        if worst_seen.is_none_or(|prev| b.worst_frame.total_us > prev) {
            worst_seen = Some(b.worst_frame.total_us);
            worst_dominant_stage = b.worst_frame.dominant_stage.clone();
            worst_dominant_stage_us = b.worst_frame.dominant_stage_us;
            worst_dominant_share_permille = b.worst_frame.dominant_share_permille;
        }
    }

    let passed = failed_boards == 0 && total_boards > 0;
    Ok(UiStageProfilerReport {
        format: UI_STAGE_PROFILER_FORMAT.into(),
        version: UI_STAGE_PROFILER_VERSION,
        passed,
        verdict: if passed { "PASS" } else { "FAIL" }.into(),
        total_boards,
        passed_boards,
        failed_boards,
        measured_boards,
        spike_log_boards,
        synthesized_boards,
        total_spike_count,
        worst_total_p99_us,
        worst_total_max_us,
        worst_lifetime_max_us,
        worst_unaccounted_us,
        worst_dominant_stage,
        worst_dominant_stage_us,
        worst_dominant_share_permille,
        boards,
    })
}

/// Renders a crisp, zero-`min` Markdown stage-attribution table for [`UiStageProfilerReport`].
#[must_use]
pub fn render_ui_stage_profiler_table(report: &UiStageProfilerReport) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "ui-stage-profiler: {} ({}/{} boards passed, {} spikes, worst total P99={:.2}ms MAX={:.2}ms, dominant=`{}` {:.1}%)",
        report.verdict,
        report.passed_boards,
        report.total_boards,
        report.total_spike_count,
        (report.worst_total_p99_us as f64) / 1000.0,
        (report.worst_total_max_us as f64) / 1000.0,
        if report.worst_dominant_stage.is_empty() {
            "none"
        } else {
            &report.worst_dominant_stage
        },
        (report.worst_dominant_share_permille as f64) / 10.0,
    );
    let _ = writeln!(
        out,
        "| Board | Verdict | Source | Total P50 / P99 / MAX | Spikes | Dominant Stage | Share | Unaccounted |"
    );
    let _ = writeln!(out, "|---|---|---|---|---:|---|---:|---:|");
    for b in &report.boards {
        let safe_board = b.board.replace('|', "/");
        let wf = &b.worst_frame;
        let dom = if wf.dominant_stage.is_empty() {
            "-".into()
        } else {
            format!(
                "`{}` ({:.2}ms)",
                wf.dominant_stage,
                (wf.dominant_stage_us as f64) / 1000.0
            )
        };
        let _ = writeln!(
            out,
            "| `{safe_board}` | {} | {} | {:.2} / {:.2} / {:.2}ms | {} | {} | {:.1}% | {:.2}ms |",
            b.verdict,
            b.source.as_str(),
            (b.total.p50_us as f64) / 1000.0,
            (b.total.p99_us as f64) / 1000.0,
            (b.total.max_us as f64) / 1000.0,
            b.spike_count,
            dom,
            (wf.dominant_share_permille as f64) / 10.0,
            (wf.unaccounted_us as f64) / 1000.0,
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

    fn spawn_profiler_server<F>(
        responder: F,
    ) -> (SocketAddr, Arc<AtomicBool>, std::thread::JoinHandle<()>)
    where
        F: Fn(&str) -> (u16, &'static str, String) + Send + Sync + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let responder = Arc::new(responder);

        let handle = std::thread::spawn(move || {
            while !stop_bg.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut conn, _)) => {
                        let _ = conn.set_nonblocking(false);
                        let _ = conn.set_read_timeout(Some(Duration::from_secs(2)));
                        let mut buf = [0u8; 1024];
                        let n = conn.read(&mut buf).unwrap_or(0);
                        let req = String::from_utf8_lossy(&buf[..n]);
                        let path = req.split_whitespace().nth(1).unwrap_or("/");
                        let (code, ctype, body) = responder(path);
                        let status = if code == 200 {
                            "200 OK"
                        } else {
                            "404 Not Found"
                        };
                        let resp = format!(
                            "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                            body.len(),
                            body
                        );
                        let _ = conn.write_all(resp.as_bytes());
                    }
                    Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(2));
                    }
                    Err(_) => break,
                }
            }
        });
        (addr, stop, handle)
    }

    #[test]
    fn parses_loop_spike_log_lines_and_verifies_measured_spike_logs_and_synthesized_provenance() {
        // 1. Reject public IPs fail-closed.
        assert!(fetch_ui_stage_profiler(Some("pub"), "http://8.8.8.8/", 500).is_err());

        // 2. Unit-test loop_spike parser directly.
        let sp = parse_loop_spike_line(
            "[12345] WARN loop_spike f=982 t=44200 d=16800 ip=3100 jp=18400 b4=1200 ae=450 dr=900 p=1100 c=600 v=400 e=350",
            1,
        )
        .unwrap();
        assert_eq!(sp.frame_idx, 982);
        assert_eq!(sp.total_us, 44_200);
        assert_eq!(sp.stages.len(), 10);
        assert_eq!(sp.stages[0], ("det".into(), 16_800));
        assert_eq!(sp.stages[2], ("jpeg".into(), 18_400));

        // 3. Board with live `/v1/logs` loop_spike lines -> source = spike_logs, dominant = jpeg.
        let (spike_addr, spike_stop, spike_srv) = spawn_profiler_server(|path| {
            match path {
            "/v1/metrics" => (
                200,
                "application/json",
                r#"{"vision":{"fps":32.0,"det_avg_us":11000,"det_p50_us":10800,"det_p90_us":13500,"det_p99_us":15200,"det_max_us":16800,"loop_avg_us":18000,"loop_p50_us":17500,"loop_p90_us":22000,"loop_p99_us":28000,"loop_max_us":44200}}"#.into(),
            ),
            "/v1/logs" => (
                200,
                "application/json",
                r#"["INFO boot ok","WARN loop_spike f=410 t=36100 d=14200 ip=2800 jp=13000 b4=1100 ae=400 dr=800 p=900 c=500 v=350 e=250","WARN loop_spike f=982 t=44200 d=16800 ip=3100 jp=18400 b4=1200 ae=450 dr=900 p=1100 c=600 v=400 e=350"]"#.into(),
            ),
            _ => (404, "application/json", r#"{"error":"not_found"}"#.into()),
        }
        });

        let spike_board =
            fetch_ui_stage_profiler(Some("mcu-spike"), &format!("http://{spike_addr}/"), 1000)
                .unwrap();
        spike_stop.store(true, Ordering::Relaxed);
        spike_srv.join().unwrap();

        assert_eq!(spike_board.source, UiStageProfilerSource::SpikeLogs);
        assert!(!spike_board.measured);
        assert_eq!(spike_board.spike_log_lines_parsed, 2);
        assert_eq!(spike_board.spike_count, 2);
        assert_eq!(spike_board.worst_frame.frame_idx, 982);
        assert_eq!(spike_board.worst_frame.total_us, 44_200);
        assert_eq!(spike_board.worst_frame.dominant_stage, "jpeg");
        assert_eq!(spike_board.worst_frame.dominant_stage_us, 18_400);
        assert_eq!(spike_board.worst_frame.dominant_share_permille, 416);
        assert_eq!(spike_board.worst_frame.unaccounted_us, 900);
        assert_eq!(
            spike_board.stages.len(),
            spike_board.worst_frame.stage_us.len()
        );

        // 4. Board with explicit Daedalus `/v1/profiler` JSON -> source = measured.
        let (meas_addr, meas_stop, meas_srv) = spawn_profiler_server(|path| {
            match path {
            "/v1/profiler" => (
                200,
                "application/json",
                r#"{"total":{"avg_us":14200,"p50_us":13900,"p90_us":16100,"p99_us":18400,"max_us":19800,"lifetime_max_us":21200},"spike_threshold_us":33333,"spike_count":0,"stages":[{"tag":"det","avg_us":9100,"p50_us":8900,"p90_us":10400,"p99_us":11800,"max_us":12600,"lifetime_max_us":13100},{"tag":"isp","avg_us":3200,"p50_us":3100,"p90_us":3700,"p99_us":4100,"max_us":4500,"lifetime_max_us":4900},{"tag":"jpeg","avg_us":1900,"p50_us":1800,"p90_us":2200,"p99_us":2500,"max_us":2700,"lifetime_max_us":3200}],"worst_frame":{"frame_idx":128,"total_us":19800,"dominant_stage":"det","dominant_stage_us":12600,"dominant_share_permille":636,"unaccounted_us":0,"stage_us":[{"tag":"det","us":12600},{"tag":"isp","us":4500},{"tag":"jpeg","us":2700}]}}"#.into(),
            ),
            _ => (404, "application/json", r#"{"error":"not_found"}"#.into()),
        }
        });

        // 5. Board with metrics-only fallback -> source = synthesized, clean PASS.
        let (syn_addr, syn_stop, syn_srv) = spawn_profiler_server(|path| {
            match path {
            "/v1/metrics" => (
                200,
                "application/json",
                r#"{"vision":{"fps":38.5,"frames_total":240,"det_avg_us":9200,"det_p50_us":9000,"det_p90_us":11200,"det_p99_us":12900,"det_max_us":13800,"loop_avg_us":12600,"loop_p50_us":12200,"loop_p90_us":15100,"loop_p99_us":17200,"loop_max_us":18500}}"#.into(),
            ),
            _ => (404, "application/json", r#"{"error":"not_found"}"#.into()),
        }
        });

        let fleet = fetch_fleet_ui_stage_profiler(
            &[
                ("mcu-meas".into(), format!("http://{meas_addr}/")),
                ("mcu-syn".into(), format!("http://{syn_addr}/")),
            ],
            1000,
        )
        .unwrap();
        meas_stop.store(true, Ordering::Relaxed);
        syn_stop.store(true, Ordering::Relaxed);
        meas_srv.join().unwrap();
        syn_srv.join().unwrap();

        assert!(fleet.passed);
        assert_eq!(fleet.verdict, "PASS");
        assert_eq!(fleet.measured_boards, 1);
        assert_eq!(fleet.synthesized_boards, 1);
        assert_eq!(fleet.total_spike_count, 0);
        assert_eq!(fleet.worst_dominant_stage, "det");
        assert_eq!(fleet.boards[0].source, UiStageProfilerSource::Measured);
        assert_eq!(fleet.boards[1].source, UiStageProfilerSource::Synthesized);
        assert_eq!(fleet.boards[1].worst_frame.unaccounted_us, 0);

        let raw_json = serde_json::to_string(&fleet).unwrap();
        assert!(!raw_json.contains("\"min") && !raw_json.contains("_min"));
        let md = render_ui_stage_profiler_table(&fleet);
        assert!(md.contains("ui-stage-profiler: PASS"));
        assert!(md.contains("measured") && md.contains("synthesized"));
        assert!(!md.contains("| MIN |"));
    }
}
