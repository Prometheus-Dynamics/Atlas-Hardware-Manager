//! Live HTTP telemetry soak & leak-detection runner for on-device MCU HTTP endpoints
//! (`atlas-next esp ui-soak` / `esp.ui_soak`).
//!
//! Polls `GET /v1/metrics` and `GET /v1/health` over a configured soak window, computing rolling
//! `AVG / P50 / P90 / P99 / MAX` quantiles for detection latency (`det_ms`), `fps`, and die
//! temperature (`temp_c`), tracking free SRAM/PSRAM/heap drops (`mem_drop_kb`) to catch memory
//! leaks, and counting faulted ticks. Strictly omits `min` everywhere and fails closed whenever
//! any configured ceiling is breached.

use std::fmt::Write as _;
use std::io::{Read, Write};
use std::net::{IpAddr, SocketAddr, TcpStream};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::EspError;
use crate::tunnel::validate_direct_device_http_url;
use crate::ui_net::slug_for_device_url;

/// Schema identifier for [`UiSoakReport`].
pub const UI_SOAK_FORMAT: &str = "atlas.esp-ui-soak";

/// Schema version for [`UI_SOAK_FORMAT`].
pub const UI_SOAK_VERSION: u32 = 1;

/// Default live soak duration in seconds (`10.0 s`).
pub const DEFAULT_UI_SOAK_DURATION_S: f64 = 10.0;

/// Maximum allowed live soak duration in seconds (`24 h`).
pub const MAX_UI_SOAK_DURATION_S: f64 = 86_400.0;

/// Default polling interval between live soak ticks (`250 ms`).
pub const DEFAULT_UI_SOAK_INTERVAL_MS: u64 = 250;

/// Maximum allowed polling interval (`60_000 ms`).
pub const MAX_UI_SOAK_INTERVAL_MS: u64 = 60_000;

/// Default per-request HTTP timeout during live soak (`2_000 ms`).
pub const DEFAULT_UI_SOAK_TIMEOUT_MS: u64 = 2_000;

/// Default maximum allowed faulted ticks during live soak (`0`).
pub const DEFAULT_UI_SOAK_MAX_FAULTS: usize = 0;

const MAX_HTTP_BODY_BYTES: usize = 256 * 1024;

/// Configuration and fail-closed ceilings for [`run_ui_soak`] and [`run_fleet_ui_soak`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UiSoakConfig {
    pub duration_s: f64,
    pub interval_ms: u64,
    pub timeout_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_det_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_temp_c: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_mem_drop_kb: Option<u64>,
    pub max_faults: usize,
}

impl Default for UiSoakConfig {
    fn default() -> Self {
        Self {
            duration_s: DEFAULT_UI_SOAK_DURATION_S,
            interval_ms: DEFAULT_UI_SOAK_INTERVAL_MS,
            timeout_ms: DEFAULT_UI_SOAK_TIMEOUT_MS,
            max_det_ms: None,
            max_temp_c: None,
            max_mem_drop_kb: None,
            max_faults: DEFAULT_UI_SOAK_MAX_FAULTS,
        }
    }
}

impl UiSoakConfig {
    /// Validates soak timing and ceilings fail-closed.
    pub fn validate(&self) -> Result<(), EspError> {
        if !self.duration_s.is_finite()
            || self.duration_s <= 0.0
            || self.duration_s > MAX_UI_SOAK_DURATION_S
        {
            return Err(EspError::InvalidArg(format!(
                "invalid duration_s {} (expected finite value in (0.0, {MAX_UI_SOAK_DURATION_S}])",
                self.duration_s
            )));
        }
        if self.interval_ms > MAX_UI_SOAK_INTERVAL_MS {
            return Err(EspError::InvalidArg(format!(
                "invalid interval_ms {} (expected 0..={MAX_UI_SOAK_INTERVAL_MS})",
                self.interval_ms
            )));
        }
        if !(50..=30_000).contains(&self.timeout_ms) {
            return Err(EspError::InvalidArg(format!(
                "invalid timeout_ms {} (expected 50..=30000)",
                self.timeout_ms
            )));
        }
        if let Some(v) = self.max_det_ms
            && (!v.is_finite() || v <= 0.0)
        {
            return Err(EspError::InvalidArg(format!(
                "invalid max_det_ms {v} (expected finite value > 0.0)"
            )));
        }
        if let Some(v) = self.max_temp_c
            && (!v.is_finite() || v <= 0.0)
        {
            return Err(EspError::InvalidArg(format!(
                "invalid max_temp_c {v} (expected finite value > 0.0)"
            )));
        }
        Ok(())
    }
}

/// Rolling `AVG / P50 / P90 / P99 / MAX` quantiles (strictly omitting `min`).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct UiSoakQuantiles {
    pub avg: f64,
    pub p50: f64,
    pub p90: f64,
    pub p99: f64,
    pub max: f64,
}

/// Per-board live HTTP soak summary (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UiSoakBoardReport {
    pub label: String,
    pub url: String,
    pub passed: bool,
    pub verdict: String,
    pub samples_total: usize,
    pub samples_ok: usize,
    pub samples_error: usize,
    pub fault_ticks: usize,
    pub elapsed_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fps: Option<UiSoakQuantiles>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub det_ms: Option<UiSoakQuantiles>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loop_ms: Option<UiSoakQuantiles>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub temp_c: Option<UiSoakQuantiles>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mem_start_kb: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mem_end_kb: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mem_floor_kb: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mem_drop_kb: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_fault: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub failures: Vec<String>,
}

/// Complete fleet live HTTP soak report (`atlas.esp-ui-soak` v1, strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UiSoakReport {
    pub format: String,
    pub version: u32,
    pub passed: bool,
    pub verdict: String,
    pub config: UiSoakConfig,
    pub total: usize,
    pub passed_boards: usize,
    pub failed_boards: usize,
    pub boards: Vec<UiSoakBoardReport>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub failures: Vec<String>,
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn percentile_sorted(sorted: &[f64], p: f64) -> f64 {
    debug_assert!(!sorted.is_empty());
    let n = sorted.len();
    if n == 1 {
        return sorted[0];
    }
    let idx = ((n as f64 - 1.0) * p).ceil() as usize;
    sorted[idx.min(n - 1)]
}

fn summarize_quantiles(samples: &[f64]) -> Option<UiSoakQuantiles> {
    let mut vals: Vec<f64> = samples
        .iter()
        .copied()
        .filter(|v| v.is_finite() && *v >= 0.0)
        .collect();
    if vals.is_empty() {
        return None;
    }
    vals.sort_by(|a, b| a.total_cmp(b));
    let sum: f64 = vals.iter().sum();
    let avg = round2(sum / vals.len() as f64);
    let p50 = round2(percentile_sorted(&vals, 0.50));
    let p90 = round2(percentile_sorted(&vals, 0.90).max(p50));
    let p99 = round2(percentile_sorted(&vals, 0.99).max(p90));
    let max = round2(vals[vals.len() - 1].max(p99).max(avg));
    Some(UiSoakQuantiles {
        avg: avg.min(max),
        p50: p50.min(max),
        p90: p90.min(max),
        p99: p99.min(max),
        max,
    })
}

fn http_get_json(
    ip: IpAddr,
    host: &str,
    port: u16,
    path: &str,
    timeout: Duration,
) -> Result<(u16, Value), EspError> {
    let addr = SocketAddr::new(ip, port);
    let mut stream = TcpStream::connect_timeout(&addr, timeout)
        .map_err(|err| EspError::Io(format!("connect {addr} {path}: {err}")))?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));

    let req = format!(
        "GET {path} HTTP/1.1\r\nHost: {host}:{port}\r\nAccept: application/json\r\nConnection: close\r\n\r\n"
    );
    stream
        .write_all(req.as_bytes())
        .map_err(|err| EspError::Io(format!("write {addr} {path}: {err}")))?;

    let mut buf = Vec::with_capacity(2048);
    let mut chunk = [0u8; 4096];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                if buf.len() + n > MAX_HTTP_BODY_BYTES {
                    return Err(EspError::InvalidArg(format!(
                        "HTTP response from {addr}{path} exceeded {MAX_HTTP_BODY_BYTES} bytes"
                    )));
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
            Err(err) => return Err(EspError::Io(format!("read {addr} {path}: {err}"))),
        }
    }

    let Some(split) = buf.windows(4).position(|w| w == b"\r\n\r\n") else {
        return Err(EspError::Io(format!(
            "malformed HTTP response from {addr}{path} (missing header terminator)"
        )));
    };
    let head = std::str::from_utf8(&buf[..split])
        .map_err(|err| EspError::Io(format!("non-UTF8 HTTP header from {addr}{path}: {err}")))?;
    let status_line = head.lines().next().unwrap_or("");
    let status = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .ok_or_else(|| {
            EspError::Io(format!(
                "invalid HTTP status line from {addr}{path}: {status_line:?}"
            ))
        })?;
    let body = &buf[split + 4..];
    let val: Value = serde_json::from_slice(body)
        .map_err(|err| EspError::Io(format!("parsing JSON from {addr}{path}: {err}")))?;
    Ok((status, val))
}

fn read_f64(obj: &Value, key: &str) -> Option<f64> {
    obj.get(key)
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite())
}

fn read_u64(obj: &Value, key: &str) -> Option<u64> {
    if let Some(u) = obj.get(key).and_then(Value::as_u64) {
        return Some(u);
    }
    let f = obj.get(key).and_then(Value::as_f64)?;
    if f.is_finite() && f >= 0.0 {
        Some(f.round() as u64)
    } else {
        None
    }
}

fn extract_free_mem_kb(metrics: &Value, health: Option<&Value>) -> Option<u64> {
    let from_obj = |root: &Value| -> Option<u64> {
        let mem = root.get("memory").or_else(|| root.get("heap"));

        // Prefer explicit SRAM + PSRAM free counters when present (bytes or KB).
        let sram_b = mem
            .and_then(|m| read_u64(m, "free_sram_bytes").or_else(|| read_u64(m, "sram_free_bytes")))
            .or_else(|| read_u64(root, "free_sram_bytes"))
            .or_else(|| read_u64(root, "sram_free_bytes"));
        let psram_b = mem
            .and_then(|m| {
                read_u64(m, "free_psram_bytes").or_else(|| read_u64(m, "psram_free_bytes"))
            })
            .or_else(|| read_u64(root, "free_psram_bytes"))
            .or_else(|| read_u64(root, "psram_free_bytes"));
        if sram_b.is_some() || psram_b.is_some() {
            let total_b = sram_b.unwrap_or(0).saturating_add(psram_b.unwrap_or(0));
            return Some(total_b / 1024);
        }

        let sram_kb = mem
            .and_then(|m| read_u64(m, "free_sram_kb").or_else(|| read_u64(m, "sram_free_kb")))
            .or_else(|| read_u64(root, "free_sram_kb"))
            .or_else(|| read_u64(root, "sram_free_kb"));
        let psram_kb = mem
            .and_then(|m| read_u64(m, "free_psram_kb").or_else(|| read_u64(m, "psram_free_kb")))
            .or_else(|| read_u64(root, "free_psram_kb"))
            .or_else(|| read_u64(root, "psram_free_kb"));
        if sram_kb.is_some() || psram_kb.is_some() {
            return Some(sram_kb.unwrap_or(0).saturating_add(psram_kb.unwrap_or(0)));
        }

        // Fallback to total free heap counters (bytes or KB).
        if let Some(bytes) = mem
            .and_then(|m| {
                read_u64(m, "free_heap_bytes")
                    .or_else(|| read_u64(m, "heap_free_bytes"))
                    .or_else(|| read_u64(m, "free_bytes"))
            })
            .or_else(|| read_u64(root, "free_heap_bytes"))
            .or_else(|| read_u64(root, "heap_free_bytes"))
            .or_else(|| read_u64(root, "heap_bytes"))
        {
            return Some(bytes / 1024);
        }

        mem.and_then(|m| read_u64(m, "free_heap_kb").or_else(|| read_u64(m, "free_kb")))
            .or_else(|| read_u64(root, "free_heap_kb"))
            .or_else(|| read_u64(root, "heap_free_kb"))
    };

    from_obj(metrics).or_else(|| health.and_then(from_obj))
}

fn extract_temp_c(metrics: &Value, health: Option<&Value>) -> Option<f64> {
    let from_obj = |root: &Value| {
        read_f64(root, "temperature_c")
            .or_else(|| read_f64(root, "temp_c"))
            .or_else(|| {
                root.get("thermal").and_then(|t| {
                    read_f64(t, "die_c")
                        .or_else(|| read_f64(t, "temperature_c"))
                        .or_else(|| read_f64(t, "temp_c"))
                })
            })
    };
    from_obj(metrics).or_else(|| health.and_then(from_obj))
}

/// Runs a live HTTP soak test against one strictly validated local MCU endpoint, polling
/// `/v1/metrics` and `/v1/health` across `cfg.duration_s` and enforcing latency, thermal,
/// memory-drop, and fault ceilings (strictly omitting `min`).
pub fn run_ui_soak(
    label: Option<&str>,
    base_url: &str,
    cfg: &UiSoakConfig,
) -> Result<UiSoakBoardReport, EspError> {
    let valid = validate_direct_device_http_url(base_url)?;
    cfg.validate()?;

    let ip: IpAddr = valid
        .host
        .parse()
        .map_err(|_| EspError::InvalidArg(format!("invalid host IP {:?}", valid.host)))?;
    let board_label = label
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| slug_for_device_url(&valid.normalized_url));

    let duration = Duration::from_secs_f64(cfg.duration_s);
    let interval = Duration::from_millis(cfg.interval_ms);
    let timeout = Duration::from_millis(cfg.timeout_ms);
    let started = Instant::now();
    let deadline = started + duration;

    let mut samples_total = 0usize;
    let mut samples_ok = 0usize;
    let mut samples_error = 0usize;
    let mut fault_ticks = 0usize;
    let mut last_fault: Option<String> = None;

    let mut fps_samples: Vec<f64> = Vec::new();
    let mut det_avg_samples: Vec<f64> = Vec::new();
    let mut det_p99_peak: Option<f64> = None;
    let mut det_max_peak: Option<f64> = None;
    let mut loop_avg_samples: Vec<f64> = Vec::new();
    let mut loop_p50_samples: Vec<f64> = Vec::new();
    let mut loop_p90_peak: Option<f64> = None;
    let mut loop_p99_peak: Option<f64> = None;
    let mut loop_max_peak: Option<f64> = None;
    let mut temp_samples: Vec<f64> = Vec::new();
    let mut mem_start_kb: Option<u64> = None;
    let mut mem_end_kb: Option<u64> = None;
    let mut mem_floor_kb: Option<u64> = None;

    loop {
        let tick_start = Instant::now();
        samples_total += 1;

        let metrics_res = http_get_json(ip, &valid.host, valid.port, "/v1/metrics", timeout);
        let health_res = http_get_json(ip, &valid.host, valid.port, "/v1/health", timeout);

        let mut tick_fault: Option<String> = None;

        let metrics_val = match metrics_res {
            Ok((code, val)) if (200..=299).contains(&code) => Some(val),
            Ok((code, _)) => {
                tick_fault = Some(format!("/v1/metrics returned HTTP {code}"));
                None
            }
            Err(err) => {
                tick_fault = Some(err.to_string());
                None
            }
        };

        let health_val = match health_res {
            Ok((code, val)) if (200..=299).contains(&code) => Some(val),
            Ok((code, _)) => {
                if tick_fault.is_none() {
                    tick_fault = Some(format!("/v1/health returned HTTP {code}"));
                }
                None
            }
            Err(err) => {
                if tick_fault.is_none() {
                    tick_fault = Some(err.to_string());
                }
                None
            }
        };

        if let Some(m) = metrics_val.as_ref() {
            samples_ok += 1;
            let vision = m.get("vision").unwrap_or(m);
            if let Some(fps) = read_f64(vision, "fps").or_else(|| read_f64(m, "fps"))
                && fps >= 0.0
            {
                fps_samples.push(fps);
            }

            let det_avg_ms = read_f64(vision, "det_avg_us")
                .or_else(|| read_f64(m, "det_avg_us"))
                .map(|u| u / 1000.0)
                .or_else(|| read_f64(vision, "det_avg_ms"))
                .or_else(|| read_f64(m, "det_avg_ms"))
                .or_else(|| read_f64(vision, "det_p50_us").map(|u| u / 1000.0))
                .or_else(|| read_f64(m, "det_p50_us").map(|u| u / 1000.0))
                .or_else(|| read_f64(vision, "det_max_us").map(|u| u / 1000.0))
                .or_else(|| read_f64(m, "det_max_us").map(|u| u / 1000.0))
                .or_else(|| read_f64(vision, "det_ms"))
                .or_else(|| read_f64(m, "det_ms"));
            if let Some(v) = det_avg_ms
                && v >= 0.0
            {
                det_avg_samples.push(v);
            }
            if let Some(p99_ms) = read_f64(vision, "det_p99_us")
                .or_else(|| read_f64(m, "det_p99_us"))
                .map(|u| u / 1000.0)
                .or_else(|| read_f64(vision, "det_p99_ms"))
                .or_else(|| read_f64(m, "det_p99_ms"))
                && p99_ms >= 0.0
            {
                det_p99_peak = Some(det_p99_peak.map_or(p99_ms, |prev| prev.max(p99_ms)));
            }
            if let Some(max_ms) = read_f64(vision, "det_max_us")
                .or_else(|| read_f64(m, "det_max_us"))
                .map(|u| u / 1000.0)
                .or_else(|| read_f64(vision, "det_max_ms"))
                .or_else(|| read_f64(m, "det_max_ms"))
                && max_ms >= 0.0
            {
                det_max_peak = Some(det_max_peak.map_or(max_ms, |prev| prev.max(max_ms)));
            }

            let loop_avg_ms = read_f64(vision, "loop_avg_us")
                .or_else(|| read_f64(m, "loop_avg_us"))
                .map(|u| u / 1000.0)
                .or_else(|| read_f64(vision, "loop_avg_ms"))
                .or_else(|| read_f64(m, "loop_avg_ms"))
                .or_else(|| read_f64(vision, "loop_p50_us").map(|u| u / 1000.0))
                .or_else(|| read_f64(m, "loop_p50_us").map(|u| u / 1000.0))
                .or_else(|| read_f64(vision, "loop_max_us").map(|u| u / 1000.0))
                .or_else(|| read_f64(m, "loop_max_us").map(|u| u / 1000.0));
            if let Some(v) = loop_avg_ms
                && v >= 0.0
            {
                loop_avg_samples.push(v);
            }
            if let Some(p50_ms) = read_f64(vision, "loop_p50_us")
                .or_else(|| read_f64(m, "loop_p50_us"))
                .map(|u| u / 1000.0)
                .or_else(|| read_f64(vision, "loop_p50_ms"))
                .or_else(|| read_f64(m, "loop_p50_ms"))
                && p50_ms >= 0.0
            {
                loop_p50_samples.push(p50_ms);
            }
            if let Some(p90_ms) = read_f64(vision, "loop_p90_us")
                .or_else(|| read_f64(m, "loop_p90_us"))
                .map(|u| u / 1000.0)
                .or_else(|| read_f64(vision, "loop_p90_ms"))
                .or_else(|| read_f64(m, "loop_p90_ms"))
                && p90_ms >= 0.0
            {
                loop_p90_peak = Some(loop_p90_peak.map_or(p90_ms, |prev| prev.max(p90_ms)));
            }
            if let Some(p99_ms) = read_f64(vision, "loop_p99_us")
                .or_else(|| read_f64(m, "loop_p99_us"))
                .map(|u| u / 1000.0)
                .or_else(|| read_f64(vision, "loop_p99_ms"))
                .or_else(|| read_f64(m, "loop_p99_ms"))
                && p99_ms >= 0.0
            {
                loop_p99_peak = Some(loop_p99_peak.map_or(p99_ms, |prev| prev.max(p99_ms)));
            }
            if let Some(max_ms) = read_f64(vision, "loop_max_us")
                .or_else(|| read_f64(m, "loop_max_us"))
                .map(|u| u / 1000.0)
                .or_else(|| read_f64(vision, "loop_max_ms"))
                .or_else(|| read_f64(m, "loop_max_ms"))
                && max_ms >= 0.0
            {
                loop_max_peak = Some(loop_max_peak.map_or(max_ms, |prev| prev.max(max_ms)));
            }

            if let Some(temp) = extract_temp_c(m, health_val.as_ref()) {
                temp_samples.push(temp);
            }

            if let Some(mem_kb) = extract_free_mem_kb(m, health_val.as_ref()) {
                if mem_start_kb.is_none() {
                    mem_start_kb = Some(mem_kb);
                }
                mem_end_kb = Some(mem_kb);
                mem_floor_kb = Some(mem_floor_kb.map_or(mem_kb, |prev| prev.min(mem_kb)));
            }

            // Detect camera/runtime faults reported inside `/v1/metrics`.
            if tick_fault.is_none()
                && let Some(cf) = m.get("camera_fault").or_else(|| m.get("fault_detector"))
            {
                let active_faults = read_u64(cf, "active_faults").unwrap_or(0);
                let state = cf
                    .get("state")
                    .and_then(Value::as_str)
                    .map(|s| s.trim().to_ascii_lowercase());
                if active_faults > 0 {
                    tick_fault = Some(format!("camera_fault active_faults={active_faults}"));
                } else if let Some(st) = state
                    && !matches!(st.as_str(), "healthy" | "ok")
                {
                    tick_fault = Some(format!("camera_fault state={st}"));
                }
            }
        } else {
            samples_error += 1;
        }

        if tick_fault.is_none()
            && let Some(h) = health_val.as_ref()
        {
            if let Some(f) = h
                .get("fault")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                tick_fault = Some(f.to_owned());
            } else if let Some(st) = h
                .get("status")
                .and_then(Value::as_str)
                .map(|s| s.trim().to_ascii_lowercase())
                .filter(|s| !s.is_empty() && !matches!(s.as_str(), "ok" | "healthy"))
            {
                tick_fault = Some(format!("health status={st}"));
            }
        }

        if let Some(f) = tick_fault {
            fault_ticks += 1;
            last_fault = Some(f);
        }

        let now = Instant::now();
        if now >= deadline {
            break;
        }
        if !interval.is_zero() {
            let elapsed_tick = now.saturating_duration_since(tick_start);
            if let Some(wait) = interval.checked_sub(elapsed_tick) {
                let remaining = deadline.saturating_duration_since(now);
                let sleep_dur = wait.min(remaining);
                if !sleep_dur.is_zero() {
                    std::thread::sleep(sleep_dur);
                }
            }
            if Instant::now() >= deadline {
                break;
            }
        }
    }

    let elapsed_ms = started.elapsed().as_millis() as u64;
    let fps = summarize_quantiles(&fps_samples);
    let temp_c = summarize_quantiles(&temp_samples);
    let det_ms = summarize_quantiles(&det_avg_samples).map(|mut q| {
        if let Some(p99) = det_p99_peak {
            q.p99 = round2(q.p99.max(p99));
        }
        if let Some(mx) = det_max_peak {
            q.max = round2(q.max.max(mx));
        }
        q.p99 = q.p99.max(q.p90);
        q.max = q.max.max(q.p99).max(q.avg);
        q
    });
    let loop_ms = summarize_quantiles(&loop_avg_samples).map(|mut q| {
        if let Some(p50_q) = summarize_quantiles(&loop_p50_samples) {
            q.p50 = round2(p50_q.p50);
        }
        if let Some(p90) = loop_p90_peak {
            q.p90 = round2(q.p90.max(p90));
        }
        if let Some(p99) = loop_p99_peak {
            q.p99 = round2(q.p99.max(p99));
        }
        if let Some(mx) = loop_max_peak {
            q.max = round2(q.max.max(mx));
        }
        q.p90 = q.p90.max(q.p50);
        q.p99 = q.p99.max(q.p90);
        q.max = q.max.max(q.p99).max(q.avg);
        q
    });

    let mem_drop_kb = match (mem_start_kb, mem_floor_kb) {
        (Some(start), Some(floor)) => Some(start.saturating_sub(floor)),
        _ => None,
    };

    let mut failures = Vec::new();
    if samples_ok == 0 {
        failures.push(format!(
            "{board_label}: 0 successful /v1/metrics samples collected ({samples_error} error(s))"
        ));
    }
    if fault_ticks > cfg.max_faults {
        let detail = last_fault
            .as_deref()
            .map_or(String::new(), |f| format!(" (last: {f})"));
        failures.push(format!(
            "{board_label}: fault_ticks {fault_ticks} exceeded ceiling {}{detail}",
            cfg.max_faults
        ));
    }
    if let (Some(max_det_ceiling), Some(det)) = (cfg.max_det_ms, det_ms)
        && det.max > max_det_ceiling
    {
        failures.push(format!(
            "{board_label}: det MAX {:.2}ms exceeded ceiling {:.2}ms",
            det.max, max_det_ceiling
        ));
    }
    if let (Some(max_temp_ceiling), Some(temp)) = (cfg.max_temp_c, temp_c)
        && temp.max > max_temp_ceiling
    {
        failures.push(format!(
            "{board_label}: temp MAX {:.1}C exceeded ceiling {:.1}C",
            temp.max, max_temp_ceiling
        ));
    }
    if let (Some(max_drop_ceiling), Some(drop_kb)) = (cfg.max_mem_drop_kb, mem_drop_kb)
        && drop_kb > max_drop_ceiling
    {
        failures.push(format!(
            "{board_label}: memory dropped {drop_kb}KB (start {}KB -> floor {}KB), exceeding ceiling {max_drop_ceiling}KB",
            mem_start_kb.unwrap_or(0),
            mem_floor_kb.unwrap_or(0)
        ));
    }

    let passed = failures.is_empty();
    Ok(UiSoakBoardReport {
        label: board_label,
        url: valid.normalized_url,
        passed,
        verdict: if passed { "PASS".into() } else { "FAIL".into() },
        samples_total,
        samples_ok,
        samples_error,
        fault_ticks,
        elapsed_ms,
        fps,
        det_ms,
        loop_ms,
        temp_c,
        mem_start_kb,
        mem_end_kb,
        mem_floor_kb,
        mem_drop_kb,
        last_fault,
        failures,
    })
}

/// Runs [`run_ui_soak`] concurrently across a fleet of strictly validated local MCU endpoints.
pub fn run_fleet_ui_soak(
    targets: &[(String, String)],
    cfg: &UiSoakConfig,
) -> Result<UiSoakReport, EspError> {
    cfg.validate()?;
    if targets.is_empty() {
        return Err(EspError::InvalidArg(
            "ui-soak requires at least one target board".into(),
        ));
    }
    for (_, url) in targets {
        let _ = validate_direct_device_http_url(url)?;
    }

    let mut boards: Vec<UiSoakBoardReport> = std::thread::scope(|scope| {
        let mut handles = Vec::with_capacity(targets.len());
        for (label, url) in targets {
            handles.push(scope.spawn(move || run_ui_soak(Some(label.as_str()), url, cfg)));
        }
        let mut out = Vec::with_capacity(handles.len());
        for h in handles {
            let res = h
                .join()
                .map_err(|_| EspError::Io("ui-soak worker thread panicked".into()))?;
            out.push(res?);
        }
        Ok::<_, EspError>(out)
    })?;

    boards.sort_by(|a, b| a.label.cmp(&b.label));
    let total = boards.len();
    let passed_boards = boards.iter().filter(|b| b.passed).count();
    let failed_boards = total - passed_boards;
    let mut failures = Vec::new();
    for b in &boards {
        failures.extend(b.failures.iter().cloned());
    }
    let passed = failed_boards == 0 && total > 0;

    Ok(UiSoakReport {
        format: UI_SOAK_FORMAT.into(),
        version: UI_SOAK_VERSION,
        passed,
        verdict: if passed { "PASS".into() } else { "FAIL".into() },
        config: cfg.clone(),
        total,
        passed_boards,
        failed_boards,
        boards,
        failures,
    })
}

/// Renders a concise Markdown scorecard table for [`UiSoakReport`] (strictly omitting `min`).
#[must_use]
pub fn render_ui_soak_table(report: &UiSoakReport) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "ui-soak: {} ({}/{} passed, duration={:.1}s, interval={}ms)\n",
        report.verdict,
        report.passed_boards,
        report.total,
        report.config.duration_s,
        report.config.interval_ms
    );
    let _ = writeln!(
        out,
        "| Board | Verdict | Samples | FPS AVG | det AVG | det P50 | det P90 | det P99 | det MAX | loop P50/P99/MAX | Temp MAX | Mem Drop | Faults |"
    );
    let _ = writeln!(
        out,
        "|---|---|---:|---:|---:|---:|---:|---:|---:|---|---:|---:|---:|"
    );
    let fmt_opt = |v: Option<f64>, unit: &str, d: usize| {
        v.map_or_else(|| "-".into(), |x| format!("{x:.d$}{unit}"))
    };
    for b in &report.boards {
        let mem_s = b
            .mem_drop_kb
            .map_or_else(|| "-".into(), |kb| format!("{kb}KB"));
        let loop_s = b.loop_ms.map_or_else(
            || "-".into(),
            |l| format!("{:.2}/{:.2}/{:.2}ms", l.p50, l.p99, l.max),
        );
        let _ = writeln!(
            out,
            "| {} | {} | {}/{} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |",
            b.label,
            b.verdict,
            b.samples_ok,
            b.samples_total,
            fmt_opt(b.fps.map(|f| f.avg), "", 1),
            fmt_opt(b.det_ms.map(|d| d.avg), "ms", 2),
            fmt_opt(b.det_ms.map(|d| d.p50), "ms", 2),
            fmt_opt(b.det_ms.map(|d| d.p90), "ms", 2),
            fmt_opt(b.det_ms.map(|d| d.p99), "ms", 2),
            fmt_opt(b.det_ms.map(|d| d.max), "ms", 2),
            loop_s,
            fmt_opt(b.temp_c.map(|t| t.max), "C", 1),
            mem_s,
            b.fault_ticks,
        );
    }
    if !report.failures.is_empty() {
        let _ = writeln!(out, "\nFailures:");
        for f in &report.failures {
            let _ = writeln!(out, "- {f}");
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    fn spawn_soak_server<F>(
        responder: F,
    ) -> (SocketAddr, Arc<AtomicBool>, std::thread::JoinHandle<()>)
    where
        F: Fn(&str, usize) -> String + Send + Sync + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let tick = Arc::new(AtomicUsize::new(0));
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
                        let t = if path == "/v1/metrics" {
                            tick.fetch_add(1, Ordering::Relaxed)
                        } else {
                            tick.load(Ordering::Relaxed)
                        };
                        let body = responder(path, t);
                        let resp = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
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
    fn ui_soak_passes_healthy_board_and_fails_on_thermal_leak_latency_and_faults() {
        // 1. Fail-closed on invalid config and public URLs.
        assert!(
            UiSoakConfig {
                duration_s: 0.0,
                ..UiSoakConfig::default()
            }
            .validate()
            .is_err()
        );
        assert!(
            run_ui_soak(
                Some("pub"),
                "http://8.8.8.8/",
                &UiSoakConfig {
                    duration_s: 0.1,
                    ..UiSoakConfig::default()
                }
            )
            .is_err()
        );

        // 2. Healthy board soak -> PASS with strictly zero min keys.
        let (ok_addr, ok_stop, ok_srv) = spawn_soak_server(|path, _t| {
            if path == "/v1/metrics" {
                r#"{"temperature_c":46.5,"memory":{"free_sram_bytes":262144,"free_psram_bytes":16777216},"vision":{"fps":38.2,"det_avg_us":11200,"det_p50_us":10800,"det_p90_us":13000,"det_p99_us":14500,"det_max_us":16000,"loop_avg_us":15200,"loop_p50_us":14800,"loop_p90_us":17400,"loop_p99_us":19200,"loop_max_us":21000},"camera_fault":{"state":"healthy","active_faults":0}}"#.into()
            } else {
                r#"{"status":"ok"}"#.into()
            }
        });

        let cfg = UiSoakConfig {
            duration_s: 0.12,
            interval_ms: 25,
            timeout_ms: 1000,
            max_det_ms: Some(25.0),
            max_temp_c: Some(75.0),
            max_mem_drop_kb: Some(256),
            max_faults: 0,
        };
        let pass_rep =
            run_fleet_ui_soak(&[("mcu-ok".into(), format!("http://{ok_addr}/"))], &cfg).unwrap();
        ok_stop.store(true, Ordering::Relaxed);
        ok_srv.join().unwrap();

        assert!(pass_rep.passed, "{:?}", pass_rep.failures);
        assert_eq!(pass_rep.verdict, "PASS");
        assert!(pass_rep.boards[0].samples_ok >= 3);
        assert_eq!(pass_rep.boards[0].fault_ticks, 0);
        assert_eq!(pass_rep.boards[0].mem_drop_kb, Some(0));
        assert_eq!(pass_rep.boards[0].det_ms.unwrap().max, 16.0);
        let loop_q = pass_rep.boards[0].loop_ms.unwrap();
        assert_eq!(loop_q.max, 21.0);
        assert!(loop_q.p50 <= loop_q.p90 && loop_q.p90 <= loop_q.p99 && loop_q.p99 <= loop_q.max);
        let raw_json = serde_json::to_string(&pass_rep).unwrap();
        assert!(!raw_json.contains("\"min") && !raw_json.contains("_min"));
        let md = render_ui_soak_table(&pass_rep);
        assert!(md.contains("ui-soak: PASS"));
        assert!(md.contains("loop P50/P99/MAX"));
        assert!(!md.contains("| MIN |"));

        // 3. Injected thermal spike + SRAM/PSRAM leak + det MAX breach + fault tick -> FAIL.
        let (bad_addr, bad_stop, bad_srv) = spawn_soak_server(|path, t| {
            if path == "/v1/metrics" {
                let free_sram = 512 * 1024u64;
                let free_psram = 16_777_216u64.saturating_sub((t as u64) * 200 * 1024);
                let det_max = if t >= 2 { 42_000 } else { 15_000 };
                let temp = if t >= 2 { 83.5 } else { 52.0 };
                format!(
                    r#"{{"temperature_c":{temp},"memory":{{"free_sram_bytes":{free_sram},"free_psram_bytes":{free_psram}}},"vision":{{"fps":31.0,"det_avg_us":14000,"det_p99_us":22000,"det_max_us":{det_max}}},"camera_fault":{{"state":"healthy","active_faults":0}}}}"#
                )
            } else if t >= 2 {
                r#"{"status":"degraded","fault":"csi_timeout"}"#.into()
            } else {
                r#"{"status":"ok"}"#.into()
            }
        });

        let fail_rep =
            run_fleet_ui_soak(&[("mcu-bad".into(), format!("http://{bad_addr}/"))], &cfg).unwrap();
        bad_stop.store(true, Ordering::Relaxed);
        bad_srv.join().unwrap();

        assert!(!fail_rep.passed);
        assert_eq!(fail_rep.verdict, "FAIL");
        let joined = fail_rep.failures.join(" | ");
        assert!(joined.contains("det MAX"), "{joined}");
        assert!(joined.contains("temp MAX"), "{joined}");
        assert!(joined.contains("memory dropped"), "{joined}");
        assert!(joined.contains("fault_ticks"), "{joined}");
    }
}
