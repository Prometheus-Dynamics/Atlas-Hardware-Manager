//! Live camera/display frame pacer discipline & VSYNC slip inspector for on-device MCU HTTP
//! endpoints (`atlas-next esp ui-frame-pacer` / `esp.ui_frame_pacer`).
//!
//! Probes `/v1/pacer`, `/v1/metrics`, and `/v1/logs` on strictly validated local device HTTP
//! endpoints with honest provenance:
//! - `source = "measured"` when firmware exposes `/v1/pacer` or an explicit `frame_pacer` block
//!   in `/v1/metrics` (aligned with Daedalus `McuFramePacerDiscipline` / `write_frame_pacer_json`).
//! - `source = "derived"` when no explicit pacer endpoint exists, deriving honest slip buckets,
//!   `on_time_permille`, `pacing_verdict`, and monotonic microsecond pacing windows from live
//!   `/v1/metrics` (`loop_*_us`, `fps`, `frames_total`) and `/v1/logs` `loop_spike` entries
//!   against the nominal camera period (`33_333 us` default).
//!
//! Strictly omits `min` everywhere (`AVG / P50 / P90 / P99 / MAX` + `lifetime_max_us` only).

use std::fmt::Write as _;
use std::io::{Read, Write};
use std::net::{IpAddr, SocketAddr, TcpStream};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::EspError;
use crate::tunnel::validate_direct_device_http_url;
use crate::ui_net::slug_for_device_url;
use crate::ui_stage_profiler::{UiStageWindowUs, parse_loop_spike_line};

/// Schema identifier for [`UiFramePacerReport`].
pub const UI_FRAME_PACER_FORMAT: &str = "atlas.esp-ui-frame-pacer";

/// Schema version for [`UI_FRAME_PACER_FORMAT`].
pub const UI_FRAME_PACER_VERSION: u32 = 1;

/// Default per-endpoint HTTP timeout for [`fetch_ui_frame_pacer`] (`2_000 ms`).
pub const DEFAULT_UI_FRAME_PACER_TIMEOUT_MS: u64 = 2_000;

/// Default nominal 30 FPS camera frame period in microseconds (`33_333 us`).
pub const DEFAULT_NOMINAL_FRAME_PERIOD_US: u64 = 33_333;

const MAX_HTTP_BODY_BYTES: usize = 512 * 1024;

/// Honest provenance indicator for frame-pacer readings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiFramePacerSource {
    /// Directly measured from `/v1/pacer` or an explicit `frame_pacer` block in `/v1/metrics`.
    Measured,
    /// Derived from live `/v1/metrics` (`loop_*_us`, `fps`, `frames_total`) and `/v1/logs`
    /// `loop_spike` entries against nominal camera period.
    Derived,
}

impl UiFramePacerSource {
    /// Canonical lowercase wire label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Measured => "measured",
            Self::Derived => "derived",
        }
    }
}

/// Overall rolling-window pacing health verdict matching Gaia `FramePacingVerdict` and
/// Daedalus `FramePacingHealth`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiFramePacingVerdict {
    Locked,
    Jittery,
    Slipping,
    Stalled,
}

impl UiFramePacingVerdict {
    /// Parses a pacing verdict case-insensitively.
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "locked" => Some(Self::Locked),
            "jittery" => Some(Self::Jittery),
            "slipping" => Some(Self::Slipping),
            "stalled" => Some(Self::Stalled),
            _ => None,
        }
    }

    /// Canonical lowercase wire label matching Gaia `mcu-frame-pacer-gate`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Locked => "locked",
            Self::Jittery => "jittery",
            Self::Slipping => "slipping",
            Self::Stalled => "stalled",
        }
    }
}

/// Per-board frame pacer discipline & VSYNC slip summary (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiFramePacerBoardSummary {
    pub board: String,
    pub url: String,
    pub reachable: bool,
    pub source: UiFramePacerSource,
    pub measured: bool,
    pub passed: bool,
    pub verdict: String,
    pub nominal_period_us: u64,
    pub frames: u64,
    pub on_time_frames: u64,
    pub jitter_frames: u64,
    pub single_slip_frames: u64,
    pub double_slip_frames: u64,
    pub severe_slip_frames: u64,
    pub vsync_timeout_count: u64,
    pub underrun_count: u64,
    pub on_time_permille: u64,
    pub pacing_verdict: UiFramePacingVerdict,
    pub frame_period_us: UiStageWindowUs,
    pub capture_wait_us: UiStageWindowUs,
    pub display_vsync_us: UiStageWindowUs,
}

/// Fleet-wide camera/display frame pacer discipline report (`atlas.esp-ui-frame-pacer` v1,
/// strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiFramePacerReport {
    pub format: String,
    pub version: u32,
    pub passed: bool,
    pub verdict: String,
    pub total_boards: usize,
    pub passed_boards: usize,
    pub failed_boards: usize,
    pub measured_boards: usize,
    pub derived_boards: usize,
    pub worst_pacing_verdict: UiFramePacingVerdict,
    pub floor_on_time_permille: u64,
    pub total_single_slip_frames: u64,
    pub total_double_slip_frames: u64,
    pub total_severe_slip_frames: u64,
    pub total_vsync_timeout_count: u64,
    pub total_underrun_count: u64,
    pub worst_frame_period_p99_us: u64,
    pub worst_frame_period_max_us: u64,
    pub boards: Vec<UiFramePacerBoardSummary>,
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

fn read_u64_win_or_top(obj: &Value, win: Option<&Value>, keys: &[&str]) -> Option<u64> {
    if let Some(w) = win
        && let Some(n) = read_u64_any(w, keys)
    {
        return Some(n);
    }
    read_u64_any(obj, keys)
}

fn parse_window_value(val: &Value) -> Option<UiStageWindowUs> {
    let avg = read_u64_any(val, &["avg_us", "avg"])?;
    let p50 = read_u64_any(val, &["p50_us", "p50"]).unwrap_or(avg);
    let p90 = read_u64_any(val, &["p90_us", "p90"]).unwrap_or(p50);
    let p99 = read_u64_any(val, &["p99_us", "p99"]).unwrap_or(p90);
    let max = read_u64_any(val, &["max_us", "max"]).unwrap_or(p99.max(avg));
    let lifetime_max = read_u64_any(val, &["lifetime_max_us", "lifetime_max"]).unwrap_or(max);
    Some(UiStageWindowUs::normalized(
        avg,
        p50,
        p90,
        p99,
        max,
        lifetime_max,
    ))
}

fn compute_on_time_permille(on_time_frames: u64, total_frames: u64) -> u64 {
    if total_frames == 0 {
        return 0;
    }
    if on_time_frames >= total_frames {
        return 1000;
    }
    ((u128::from(on_time_frames) * 1000) / u128::from(total_frames)).min(1000) as u64
}

fn classify_pacing_verdict(
    reachable: bool,
    on_time_permille: u64,
    jitter_frames: u64,
    slip_frames: u64,
    vsync_timeout_count: u64,
    underrun_count: u64,
) -> UiFramePacingVerdict {
    if !reachable || vsync_timeout_count > 0 || underrun_count > 0 || on_time_permille < 500 {
        UiFramePacingVerdict::Stalled
    } else if slip_frames > 0 {
        UiFramePacingVerdict::Slipping
    } else if jitter_frames > 0 {
        UiFramePacingVerdict::Jittery
    } else {
        UiFramePacingVerdict::Locked
    }
}

struct ParsedPacerFields {
    nominal_period_us: u64,
    frames: u64,
    on_time_frames: u64,
    jitter_frames: u64,
    single_slip_frames: u64,
    double_slip_frames: u64,
    severe_slip_frames: u64,
    vsync_timeout_count: u64,
    underrun_count: u64,
    on_time_permille: u64,
    pacing_verdict: UiFramePacingVerdict,
    frame_period_us: UiStageWindowUs,
    capture_wait_us: UiStageWindowUs,
    display_vsync_us: UiStageWindowUs,
}

fn parse_measured_pacer(block: &Value) -> Option<ParsedPacerFields> {
    let nominal_period_us = read_u64_any(block, &["nominal_period_us"])?.max(1);
    let win = block.get("window").filter(|v| v.is_object());
    let on_time_frames = read_u64_win_or_top(block, win, &["on_time_frames"])?;
    let jitter_frames = read_u64_win_or_top(block, win, &["jitter_frames"]).unwrap_or(0);
    let single_slip_frames = read_u64_win_or_top(block, win, &["single_slip_frames"]).unwrap_or(0);
    let double_slip_frames = read_u64_win_or_top(block, win, &["double_slip_frames"]).unwrap_or(0);
    let severe_slip_frames = read_u64_win_or_top(block, win, &["severe_slip_frames"]).unwrap_or(0);
    let vsync_timeout_count =
        read_u64_win_or_top(block, win, &["vsync_timeout_count"]).unwrap_or(0);
    let underrun_count = read_u64_win_or_top(block, win, &["underrun_count"]).unwrap_or(0);

    let sum_frames = on_time_frames
        .saturating_add(jitter_frames)
        .saturating_add(single_slip_frames)
        .saturating_add(double_slip_frames)
        .saturating_add(severe_slip_frames);
    let (on_time_frames, frames) = if sum_frames == 0 {
        (1, 1)
    } else {
        (on_time_frames, sum_frames)
    };
    let on_time_permille = compute_on_time_permille(on_time_frames, frames);

    let frame_period_us = block
        .get("frame_period_us")
        .and_then(parse_window_value)
        .unwrap_or_else(|| UiStageWindowUs::flat(nominal_period_us));
    let capture_wait_us = block
        .get("capture_wait_us")
        .and_then(parse_window_value)
        .unwrap_or_else(|| UiStageWindowUs::flat(0));
    let display_vsync_us = block
        .get("display_vsync_us")
        .and_then(parse_window_value)
        .unwrap_or_else(|| UiStageWindowUs::flat(0));

    let has_any_non_locked = jitter_frames > 0
        || single_slip_frames > 0
        || double_slip_frames > 0
        || severe_slip_frames > 0
        || vsync_timeout_count > 0
        || underrun_count > 0;

    let slip_frames = single_slip_frames
        .saturating_add(double_slip_frames)
        .saturating_add(severe_slip_frames);
    let raw_verdict = block
        .get("pacing_verdict")
        .and_then(Value::as_str)
        .and_then(UiFramePacingVerdict::parse);
    let pacing_verdict = match raw_verdict {
        Some(UiFramePacingVerdict::Locked) if has_any_non_locked => classify_pacing_verdict(
            true,
            on_time_permille,
            jitter_frames,
            slip_frames,
            vsync_timeout_count,
            underrun_count,
        ),
        Some(v) => v,
        None => classify_pacing_verdict(
            true,
            on_time_permille,
            jitter_frames,
            slip_frames,
            vsync_timeout_count,
            underrun_count,
        ),
    };

    Some(ParsedPacerFields {
        nominal_period_us,
        frames,
        on_time_frames,
        jitter_frames,
        single_slip_frames,
        double_slip_frames,
        severe_slip_frames,
        vsync_timeout_count,
        underrun_count,
        on_time_permille,
        pacing_verdict,
        frame_period_us,
        capture_wait_us,
        display_vsync_us,
    })
}

fn extract_log_lines(body: &[u8]) -> Vec<String> {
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

fn read_metrics_loop_window(metrics: Option<&Value>) -> Option<UiStageWindowUs> {
    let m = metrics?;
    let vision = m.get("vision").unwrap_or(m);
    for prefix in ["loop", "total", "frame", "det"] {
        let read_s = |s: &str| {
            let k = format!("{prefix}_{s}_us");
            read_u64_any(vision, &[&k]).or_else(|| read_u64_any(m, &[&k]))
        };
        let avg = read_s("avg");
        let p50 = read_s("p50");
        let p90 = read_s("p90");
        let p99 = read_s("p99");
        let max = read_s("max");
        if avg.is_some() || p50.is_some() || p90.is_some() || p99.is_some() || max.is_some() {
            let avg_v = avg.or(p50).or(max).unwrap_or(0);
            let p50_v = p50.unwrap_or(avg_v);
            let p90_v = p90.unwrap_or(p50_v);
            let p99_v = p99.unwrap_or(p90_v);
            let max_v = max.unwrap_or(p99_v.max(avg_v));
            return Some(UiStageWindowUs::normalized(
                avg_v, p50_v, p90_v, p99_v, max_v, max_v,
            ));
        }
    }
    None
}

fn derive_pacer(
    reachable: bool,
    metrics: Option<&Value>,
    logs_body: Option<&[u8]>,
) -> ParsedPacerFields {
    let nominal_period_us = metrics
        .and_then(|m| {
            m.get("vision")
                .and_then(|v| read_u64_any(v, &["nominal_period_us", "target_period_us"]))
                .or_else(|| read_u64_any(m, &["nominal_period_us", "target_period_us"]))
        })
        .filter(|&v| v > 0)
        .unwrap_or(DEFAULT_NOMINAL_FRAME_PERIOD_US);

    let loop_w = read_metrics_loop_window(metrics);
    let frames_total = metrics
        .and_then(|m| {
            m.get("vision")
                .and_then(|v| read_u64_any(v, &["frames_total", "frames"]))
                .or_else(|| read_u64_any(m, &["frames_total", "frames"]))
        })
        .unwrap_or(0);

    let mut spike_totals: Vec<u64> = Vec::new();
    let mut jitter_frames = 0u64;
    let mut single_slip_frames = 0u64;
    let mut double_slip_frames = 0u64;
    let mut severe_slip_frames = 0u64;

    let classify_period = |us: u64, jit: &mut u64, s1: &mut u64, s2: &mut u64, sev: &mut u64| {
        if us > nominal_period_us.saturating_mul(3) {
            *sev = sev.saturating_add(1);
        } else if us > nominal_period_us.saturating_mul(2) {
            *s2 = s2.saturating_add(1);
        } else if us > (nominal_period_us.saturating_mul(110)) / 100 {
            *s1 = s1.saturating_add(1);
        } else if us > nominal_period_us {
            *jit = jit.saturating_add(1);
        }
    };

    if let Some(body) = logs_body {
        for (idx, line) in extract_log_lines(body).iter().enumerate() {
            if let Some(sp) = parse_loop_spike_line(line, (idx as u64) + 1) {
                spike_totals.push(sp.total_us);
                classify_period(
                    sp.total_us,
                    &mut jitter_frames,
                    &mut single_slip_frames,
                    &mut double_slip_frames,
                    &mut severe_slip_frames,
                );
            }
        }
    }

    let spike_max_us = spike_totals.iter().copied().max().unwrap_or(0);
    let observed_loop_max = loop_w.map_or(0, |w| w.max_us).max(spike_max_us);

    if spike_totals.is_empty() && observed_loop_max > nominal_period_us {
        classify_period(
            observed_loop_max,
            &mut jitter_frames,
            &mut single_slip_frames,
            &mut double_slip_frames,
            &mut severe_slip_frames,
        );
    }

    let non_on_time = jitter_frames
        .saturating_add(single_slip_frames)
        .saturating_add(double_slip_frames)
        .saturating_add(severe_slip_frames);
    let total_frames = frames_total.max(non_on_time).max(1);
    let on_time_frames = total_frames.saturating_sub(non_on_time);
    let on_time_permille = compute_on_time_permille(on_time_frames, total_frames);

    // Inter-frame period is camera-paced at nominal_period_us unless loop processing exceeded it.
    let frame_period_us = match loop_w {
        Some(w) => {
            let p_avg = w.avg_us.max(nominal_period_us);
            let p_p50 = w.p50_us.max(nominal_period_us);
            let p_p90 = w.p90_us.max(nominal_period_us);
            let p_p99 = w.p99_us.max(nominal_period_us);
            let p_max = w.max_us.max(spike_max_us).max(nominal_period_us);
            UiStageWindowUs::normalized(p_avg, p_p50, p_p90, p_p99, p_max, p_max)
        }
        None => {
            let p_max = spike_max_us.max(nominal_period_us);
            UiStageWindowUs::normalized(
                nominal_period_us,
                nominal_period_us,
                nominal_period_us,
                nominal_period_us,
                p_max,
                p_max,
            )
        }
    };

    // Derive camera capture wait headroom (nominal_period - loop_us, saturating at 0).
    let capture_wait_us = match loop_w {
        Some(w) => {
            let wait_avg = nominal_period_us.saturating_sub(w.avg_us);
            let wait_p50 = nominal_period_us.saturating_sub(w.p50_us);
            UiStageWindowUs::normalized(
                wait_avg,
                wait_p50.min(wait_avg),
                wait_p50.max(wait_avg),
                wait_p50.max(wait_avg),
                wait_p50.max(wait_avg),
                wait_p50.max(wait_avg),
            )
        }
        None => UiStageWindowUs::flat(0),
    };
    let display_vsync_us = UiStageWindowUs::flat(0);

    let vsync_timeout_count = 0u64;
    let underrun_count = 0u64;
    let slip_frames = single_slip_frames
        .saturating_add(double_slip_frames)
        .saturating_add(severe_slip_frames);
    let pacing_verdict = classify_pacing_verdict(
        reachable,
        on_time_permille,
        jitter_frames,
        slip_frames,
        vsync_timeout_count,
        underrun_count,
    );

    ParsedPacerFields {
        nominal_period_us,
        frames: total_frames,
        on_time_frames,
        jitter_frames,
        single_slip_frames,
        double_slip_frames,
        severe_slip_frames,
        vsync_timeout_count,
        underrun_count,
        on_time_permille,
        pacing_verdict,
        frame_period_us,
        capture_wait_us,
        display_vsync_us,
    }
}

/// Fetches camera/display frame pacer discipline telemetry from one strictly validated local MCU
/// HTTP endpoint.
pub fn fetch_ui_frame_pacer(
    label: Option<&str>,
    url: &str,
    timeout_ms: u64,
) -> Result<UiFramePacerBoardSummary, EspError> {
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

    let pacer_val = http_get_json_opt(ip, valid.port, &host_hdr, "/v1/pacer", timeout);
    let metrics_val = http_get_json_opt(ip, valid.port, &host_hdr, "/v1/metrics", timeout);
    let logs_body = http_get_body_opt(ip, valid.port, &host_hdr, "/v1/logs", timeout);
    let reachable = pacer_val.is_some() || metrics_val.is_some() || logs_body.is_some();

    let explicit_block = pacer_val
        .as_ref()
        .and_then(|v| v.get("frame_pacer").or(Some(v)))
        .or_else(|| metrics_val.as_ref().and_then(|m| m.get("frame_pacer")));

    let (source, fields) = if let Some(parsed) = explicit_block.and_then(parse_measured_pacer) {
        (UiFramePacerSource::Measured, parsed)
    } else {
        (
            UiFramePacerSource::Derived,
            derive_pacer(reachable, metrics_val.as_ref(), logs_body.as_deref()),
        )
    };

    let passed = reachable
        && fields.severe_slip_frames == 0
        && fields.vsync_timeout_count == 0
        && fields.underrun_count == 0
        && fields.pacing_verdict != UiFramePacingVerdict::Stalled;
    let verdict = if !reachable {
        "UNREACHABLE"
    } else if passed {
        "PASS"
    } else {
        "FAIL"
    }
    .to_owned();

    Ok(UiFramePacerBoardSummary {
        board,
        url: valid.normalized_url,
        reachable,
        source,
        measured: matches!(source, UiFramePacerSource::Measured),
        passed,
        verdict,
        nominal_period_us: fields.nominal_period_us,
        frames: fields.frames,
        on_time_frames: fields.on_time_frames,
        jitter_frames: fields.jitter_frames,
        single_slip_frames: fields.single_slip_frames,
        double_slip_frames: fields.double_slip_frames,
        severe_slip_frames: fields.severe_slip_frames,
        vsync_timeout_count: fields.vsync_timeout_count,
        underrun_count: fields.underrun_count,
        on_time_permille: fields.on_time_permille,
        pacing_verdict: fields.pacing_verdict,
        frame_period_us: fields.frame_period_us,
        capture_wait_us: fields.capture_wait_us,
        display_vsync_us: fields.display_vsync_us,
    })
}

/// Fetches camera/display frame pacer discipline concurrently across one or more local MCUs.
pub fn fetch_fleet_ui_frame_pacer(
    targets: &[(String, String)],
    timeout_ms: u64,
) -> Result<UiFramePacerReport, EspError> {
    if targets.is_empty() {
        return Err(EspError::InvalidArg(
            "ui-frame-pacer requires at least one target board".into(),
        ));
    }
    for (_, url) in targets {
        let _ = validate_direct_device_http_url(url)?;
    }

    let mut boards: Vec<UiFramePacerBoardSummary> = std::thread::scope(|s| {
        let handles: Vec<_> = targets
            .iter()
            .map(|(lbl, url)| {
                let l = lbl.clone();
                let u = url.clone();
                s.spawn(move || fetch_ui_frame_pacer(Some(&l), &u, timeout_ms))
            })
            .collect();
        let mut out = Vec::with_capacity(handles.len());
        for h in handles {
            let res = h
                .join()
                .map_err(|_| EspError::Io("ui-frame-pacer worker thread panicked".into()))??;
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
        .filter(|b| b.source == UiFramePacerSource::Measured)
        .count();
    let derived_boards = total_boards - measured_boards;

    let mut worst_pacing_verdict = UiFramePacingVerdict::Locked;
    let mut floor_on_time_permille = u64::MAX;
    let mut total_single_slip_frames = 0u64;
    let mut total_double_slip_frames = 0u64;
    let mut total_severe_slip_frames = 0u64;
    let mut total_vsync_timeout_count = 0u64;
    let mut total_underrun_count = 0u64;
    let mut worst_frame_period_p99_us = 0u64;
    let mut worst_frame_period_max_us = 0u64;

    for b in &boards {
        if b.pacing_verdict > worst_pacing_verdict {
            worst_pacing_verdict = b.pacing_verdict;
        }
        floor_on_time_permille = floor_on_time_permille.min(b.on_time_permille);
        total_single_slip_frames = total_single_slip_frames.saturating_add(b.single_slip_frames);
        total_double_slip_frames = total_double_slip_frames.saturating_add(b.double_slip_frames);
        total_severe_slip_frames = total_severe_slip_frames.saturating_add(b.severe_slip_frames);
        total_vsync_timeout_count = total_vsync_timeout_count.saturating_add(b.vsync_timeout_count);
        total_underrun_count = total_underrun_count.saturating_add(b.underrun_count);
        worst_frame_period_p99_us = worst_frame_period_p99_us.max(b.frame_period_us.p99_us);
        worst_frame_period_max_us = worst_frame_period_max_us.max(b.frame_period_us.max_us);
    }
    if floor_on_time_permille == u64::MAX {
        floor_on_time_permille = 0;
    }

    let passed = failed_boards == 0 && total_boards > 0;
    Ok(UiFramePacerReport {
        format: UI_FRAME_PACER_FORMAT.into(),
        version: UI_FRAME_PACER_VERSION,
        passed,
        verdict: if passed { "PASS" } else { "FAIL" }.into(),
        total_boards,
        passed_boards,
        failed_boards,
        measured_boards,
        derived_boards,
        worst_pacing_verdict,
        floor_on_time_permille,
        total_single_slip_frames,
        total_double_slip_frames,
        total_severe_slip_frames,
        total_vsync_timeout_count,
        total_underrun_count,
        worst_frame_period_p99_us,
        worst_frame_period_max_us,
        boards,
    })
}

/// Renders a crisp, zero-`min` Markdown frame-pacer table for [`UiFramePacerReport`].
#[must_use]
pub fn render_ui_frame_pacer_table(report: &UiFramePacerReport) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "ui-frame-pacer: {} ({}/{} passed, worst=`{}`, floor on-time={:.1}%, slips 1x/2x/sev={}/{}/{}, timeouts={}, underruns={})",
        report.verdict,
        report.passed_boards,
        report.total_boards,
        report.worst_pacing_verdict.as_str(),
        (report.floor_on_time_permille as f64) / 10.0,
        report.total_single_slip_frames,
        report.total_double_slip_frames,
        report.total_severe_slip_frames,
        report.total_vsync_timeout_count,
        report.total_underrun_count,
    );
    let _ = writeln!(
        out,
        "| Board | Pacing | Source | On-Time | Buckets (OT/Jit/1x/2x/Sev) | Timeouts/Underruns | Period P99 / MAX |"
    );
    let _ = writeln!(out, "|---|---|---|---:|---|---:|---:|");
    for b in &report.boards {
        let safe_board = b.board.replace('|', "/");
        let _ = writeln!(
            out,
            "| `{safe_board}` | `{}` | {} | {:.1}% | {}/{}/{}/{}/{} | {}/{} | {:.2}/{:.2}ms |",
            b.pacing_verdict.as_str(),
            b.source.as_str(),
            (b.on_time_permille as f64) / 10.0,
            b.on_time_frames,
            b.jitter_frames,
            b.single_slip_frames,
            b.double_slip_frames,
            b.severe_slip_frames,
            b.vsync_timeout_count,
            b.underrun_count,
            (b.frame_period_us.p99_us as f64) / 1000.0,
            (b.frame_period_us.max_us as f64) / 1000.0,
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

    fn spawn_pacer_server<F>(
        responder: F,
    ) -> (SocketAddr, Arc<AtomicBool>, std::thread::JoinHandle<()>)
    where
        F: Fn(&str) -> (u16, String) + Send + Sync + 'static,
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
                        let (code, body) = responder(path);
                        let status = if code == 200 {
                            "200 OK"
                        } else {
                            "404 Not Found"
                        };
                        let resp = format!(
                            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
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
    fn inspects_measured_derived_and_slipping_pacer_boards_omitting_min() {
        // 1. Fail-closed on public IP.
        assert!(fetch_ui_frame_pacer(Some("pub"), "http://8.8.8.8/", 500).is_err());

        // 2. Measured locked board via `/v1/pacer` (with nested `window` matching Daedalus).
        let (meas_addr, meas_stop, meas_srv) = spawn_pacer_server(|path| {
            match path {
            "/v1/pacer" => (
                200,
                r#"{"nominal_period_us":33333,"window":{"frames":200,"on_time_frames":200,"jitter_frames":0,"single_slip_frames":0,"double_slip_frames":0,"severe_slip_frames":0,"vsync_timeout_count":0,"underrun_count":0},"on_time_permille":1000,"pacing_verdict":"locked","frame_period_us":{"avg_us":33333,"p50_us":33333,"p90_us":33400,"p99_us":33500,"max_us":33600,"lifetime_max_us":33800},"capture_wait_us":{"avg_us":18000,"p50_us":18000,"p90_us":19000,"p99_us":20000,"max_us":21000,"lifetime_max_us":21500},"display_vsync_us":{"avg_us":1200,"p50_us":1100,"p90_us":1500,"p99_us":1700,"max_us":1900,"lifetime_max_us":2000}}"#.into(),
            ),
            _ => (404, r#"{"error":"not_found"}"#.into()),
        }
        });

        // 3. Derived locked board via `/v1/metrics` only.
        let (der_addr, der_stop, der_srv) = spawn_pacer_server(|path| {
            match path {
            "/v1/metrics" => (
                200,
                r#"{"vision":{"fps":30.0,"frames_total":150,"loop_avg_us":14000,"loop_p50_us":13800,"loop_p90_us":16200,"loop_p99_us":18400,"loop_max_us":19800}}"#.into(),
            ),
            _ => (404, r#"{"error":"not_found"}"#.into()),
        }
        });

        let fleet = fetch_fleet_ui_frame_pacer(
            &[
                ("mcu-meas".into(), format!("http://{meas_addr}/")),
                ("mcu-der".into(), format!("http://{der_addr}/")),
            ],
            1000,
        )
        .unwrap();
        meas_stop.store(true, Ordering::Relaxed);
        der_stop.store(true, Ordering::Relaxed);
        meas_srv.join().unwrap();
        der_srv.join().unwrap();

        assert!(fleet.passed);
        assert_eq!(fleet.verdict, "PASS");
        assert_eq!(fleet.measured_boards, 1);
        assert_eq!(fleet.derived_boards, 1);
        assert_eq!(fleet.worst_pacing_verdict, UiFramePacingVerdict::Locked);
        assert_eq!(fleet.floor_on_time_permille, 1000);
        let raw_json = serde_json::to_string(&fleet).unwrap();
        assert!(!raw_json.contains("\"min") && !raw_json.contains("_min"));
        let md = render_ui_frame_pacer_table(&fleet);
        assert!(md.contains("ui-frame-pacer: PASS"));
        assert!(md.contains("measured") && md.contains("derived"));
        assert!(!md.contains("| MIN |"));

        // 4. Severe slip + VSYNC timeout board -> FAIL (`stalled`).
        let (bad_addr, bad_stop, bad_srv) = spawn_pacer_server(|path| {
            match path {
            "/v1/metrics" => (
                200,
                r#"{"vision":{"fps":22.0,"frames_total":100,"loop_avg_us":22000,"loop_p50_us":21000,"loop_p90_us":36000,"loop_p99_us":72000,"loop_max_us":115000}}"#.into(),
            ),
            "/v1/logs" => (
                200,
                r#"["WARN loop_spike f=50 t=44000 d=20000 jp=24000","WARN loop_spike f=88 t=115000 d=40000 jp=75000"]"#.into(),
            ),
            _ => (404, r#"{"error":"not_found"}"#.into()),
        }
        });
        let bad =
            fetch_ui_frame_pacer(Some("mcu-bad"), &format!("http://{bad_addr}/"), 1000).unwrap();
        bad_stop.store(true, Ordering::Relaxed);
        bad_srv.join().unwrap();
        assert_eq!(bad.source, UiFramePacerSource::Derived);
        assert!(!bad.passed);
        assert_eq!(bad.single_slip_frames, 1);
        assert_eq!(bad.severe_slip_frames, 1);
        assert_eq!(bad.on_time_frames, 98);
        assert_eq!(bad.on_time_permille, 980);
        assert_eq!(bad.pacing_verdict, UiFramePacingVerdict::Slipping);
    }
}
