//! Fail-closed anomaly diagnostics over a `fleet-capture` directory.
//!
//! [`analyze_capture_diagnostics`] scans `fleet-capture-summary.json` and every referenced
//! `<serial>.jsonl` (refusing symlinks and path traversal `..`) for operational anomalies:
//! - ROM/watchdog resets and USB reconnects
//! - Frame underruns and drops (`ur>0`, `drp>0`, `drops>0`, `underrun=true`)
//! - Silicon die thermal excursions (`die >= max_die_c`)
//! - Sustained free-heap downward drift (SRAM leak detection)
//! - P99/MAX frame-time spikes (`p99 > max_p99_ms`)
//!
//! Strictly omits `min` latency everywhere (structs, JSON, and findings).

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::EspError;
use crate::capture::CaptureRecord;
use crate::fleet_ops::{FLEET_CAPTURE_SUMMARY_FILE, FleetCaptureSummary};

/// Schema identifier for serialized [`DiagnosticsReport`] JSON output.
pub const DIAGNOSTICS_FORMAT: &str = "atlas.esp-diagnostics";
/// Schema version for [`DiagnosticsReport`].
pub const DIAGNOSTICS_VERSION: u32 = 1;

/// Default silicon die temperature failure threshold (°C).
pub const DEFAULT_MAX_DIE_C: f64 = 85.0;
/// Thermal warning margin below `max_die_c` (°C).
const THERMAL_WARN_MARGIN_C: f64 = 5.0;
/// Default sustained free-heap downward drift failure threshold (bytes).
pub const DEFAULT_MAX_HEAP_DROP_BYTES: u64 = 16_384;
/// Minimum sustained heap drop (bytes) to emit a warning when still within `max_heap_drop_bytes`.
const HEAP_WARN_DROP_BYTES: u64 = 4_096;

/// Structured severity for a diagnostic finding, board, or overall report.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DiagnosticsSeverity {
    Ok,
    Warn,
    Fail,
}

impl DiagnosticsSeverity {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Warn => "warn",
            Self::Fail => "fail",
        }
    }
}

/// Threshold configuration for [`analyze_capture_diagnostics`].
#[derive(Clone, Debug, PartialEq)]
pub struct DiagnosticsConfig {
    /// Die temperature (°C) at or above which a `fail` finding is emitted (default `Some(85.0)`).
    pub max_die_c: Option<f64>,
    /// Sustained downward free-heap drift (bytes) above which a `fail` finding is emitted
    /// (default `Some(16_384)`).
    pub max_heap_drop_bytes: Option<u64>,
    /// Optional P99 frame-time ceiling (ms) above which a `fail` finding is emitted.
    pub max_p99_ms: Option<f64>,
}

impl Default for DiagnosticsConfig {
    fn default() -> Self {
        Self {
            max_die_c: Some(DEFAULT_MAX_DIE_C),
            max_heap_drop_bytes: Some(DEFAULT_MAX_HEAP_DROP_BYTES),
            max_p99_ms: None,
        }
    }
}

/// One structured anomaly finding detected on a captured board.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiagnosticsFinding {
    pub severity: DiagnosticsSeverity,
    /// Machine-readable category: `"reset"`, `"reconnect"`, `"underrun"`, `"drop"`, `"thermal"`,
    /// `"heap_leak"`, `"latency_spike"`, or `"capture_error"`.
    pub category: String,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_seq: Option<u64>,
}

/// Per-board diagnostics summary & anomaly findings (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DiagnosticsBoardReport {
    pub serial: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bound_image: Option<String>,
    pub port: String,
    pub path: String,
    pub severity: DiagnosticsSeverity,
    pub lines: u64,
    pub reconnects: u32,
    pub reset_count: u64,
    pub underrun_events: u64,
    pub drop_events: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peak_die_c: Option<f64>,
    pub heap_samples: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_heap_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_heap_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heap_drop_bytes: Option<u64>,
    pub heap_sustained_drop: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fps_avg: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avg_ms: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub p50_ms: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub p90_ms: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub p99_ms: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_ms: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub findings: Vec<DiagnosticsFinding>,
}

/// Full fleet diagnostics report over a `fleet-capture` directory.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DiagnosticsReport {
    pub format: String,
    pub version: u32,
    pub severity: DiagnosticsSeverity,
    pub capture_dir: PathBuf,
    pub board_count: usize,
    pub total_lines: u64,
    pub warn_count: usize,
    pub fail_count: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_die_c: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_heap_drop_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_p99_ms: Option<f64>,
    pub boards: Vec<DiagnosticsBoardReport>,
}

fn round2(v: f64) -> f64 {
    let r = (v * 100.0).round() / 100.0;
    if r == 0.0 { 0.0 } else { r }
}

fn validate_single_jsonl_filename(name: &str) -> Result<PathBuf, EspError> {
    if name.is_empty() || name.contains('/') || name.contains('\\') || name.contains('\0') {
        return Err(EspError::Manifest(format!(
            "capture file path {name:?} must be a single relative filename without separators"
        )));
    }
    let path = Path::new(name);
    let mut comps = path.components();
    match (comps.next(), comps.next()) {
        (Some(Component::Normal(_)), None) if name.ends_with(".jsonl") => Ok(path.to_path_buf()),
        _ => Err(EspError::Manifest(format!(
            "capture file path {name:?} must be a clean `.jsonl` filename without traversal"
        ))),
    }
}

fn check_regular_non_symlink(path: &Path, label: &str) -> Result<(), EspError> {
    let meta = std::fs::symlink_metadata(path).map_err(|err| {
        EspError::Manifest(format!("{label}: cannot stat {}: {err}", path.display()))
    })?;
    if meta.file_type().is_symlink() {
        return Err(EspError::Manifest(format!(
            "{label}: refusing symlink {}",
            path.display()
        )));
    }
    if !meta.file_type().is_file() {
        return Err(EspError::Manifest(format!(
            "{label}: {} is not a regular file",
            path.display()
        )));
    }
    Ok(())
}

fn parse_duration_ms(raw: &str) -> Option<f64> {
    let lower = raw.to_ascii_lowercase();
    let (num, scale) = if let Some(s) = lower.strip_suffix("ns") {
        (s, 1.0 / 1_000_000.0)
    } else if let Some(s) = lower.strip_suffix("us") {
        (s, 1.0 / 1_000.0)
    } else if let Some(s) = lower.strip_suffix("ms") {
        (s, 1.0)
    } else {
        let s = lower.strip_suffix('s')?;
        (s, 1_000.0)
    };
    let val: f64 = num.parse().ok()?;
    if !val.is_finite() || val < 0.0 {
        return None;
    }
    Some(val * scale)
}

fn parse_bytes(raw: &str) -> Option<u64> {
    let first = raw.split('/').next().unwrap_or(raw).trim();
    if first.is_empty() {
        return None;
    }
    let lower = first.to_ascii_lowercase();
    let (num_str, mult) = if let Some(s) = lower.strip_suffix("mb") {
        (s, 1024.0 * 1024.0)
    } else if let Some(s) = lower.strip_suffix('m') {
        (s, 1024.0 * 1024.0)
    } else if let Some(s) = lower.strip_suffix("kb") {
        (s, 1024.0)
    } else if let Some(s) = lower.strip_suffix('k') {
        (s, 1024.0)
    } else if let Some(s) = lower.strip_suffix('b') {
        (s, 1.0)
    } else {
        (lower.as_str(), 1.0)
    };
    let val: f64 = num_str.parse().ok()?;
    if !val.is_finite() || val < 0.0 {
        return None;
    }
    Some((val * mult).round() as u64)
}

fn parse_temp_c(raw: &str, require_c_suffix: bool) -> Option<f64> {
    let trimmed = raw.trim();
    let lower = trimmed.to_ascii_lowercase();
    let num_str = if let Some(s) = lower.strip_suffix("°c") {
        s
    } else if let Some(s) = lower.strip_suffix('c') {
        s
    } else if require_c_suffix {
        return None;
    } else {
        lower.as_str()
    };
    let val: f64 = num_str.parse().ok()?;
    if !val.is_finite() || !(-50.0..=200.0).contains(&val) {
        return None;
    }
    Some(val)
}

fn is_reset_or_crash_line(line: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    lower.contains("rst:0x")
        || lower.contains("watchdog reset")
        || lower.contains("sw_cpu_reset")
        || lower.contains("tg0wdt_sys_reset")
        || lower.contains("tg1wdt_sys_reset")
        || lower.contains("rtc_wdt_reset")
        || lower.contains("guru meditation error")
        || lower.contains("abort() was called")
        || lower.contains("panicked at")
}

fn mean(values: &[f64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    Some(round2(values.iter().sum::<f64>() / values.len() as f64))
}

fn percentile(values: &mut [f64], pct: f64) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    values.sort_by(f64::total_cmp);
    let idx = (((values.len() - 1) as f64) * pct).round() as usize;
    Some(round2(values[idx.min(values.len() - 1)]))
}

fn max_val(values: &[f64]) -> Option<f64> {
    values.iter().copied().reduce(f64::max).map(round2)
}

/// Detects sustained downward free-heap drift across captured samples.
///
/// Returns `(sustained_downward, net_drop_bytes)` when `samples.len() >= 2` and `first > last`.
/// Requires non-increasing trend (allowing at most tiny <= 512 B allocator jitter without
/// rebounding toward the initial level) and at least 60% of steps non-increasing.
fn evaluate_heap_drift(samples: &[u64]) -> (bool, Option<u64>) {
    if samples.len() < 2 {
        return (false, None);
    }
    let first = samples[0];
    let last = *samples.last().unwrap();
    if last >= first {
        return (false, Some(0));
    }
    let drop_bytes = first - last;
    let mut non_increasing = 0usize;
    let mut major_rebound = false;
    for pair in samples.windows(2) {
        if pair[1] <= pair[0] {
            non_increasing += 1;
        } else if pair[1] - pair[0] > 512 {
            major_rebound = true;
        }
    }
    let steps = samples.len() - 1;
    let sustained = !major_rebound && (non_increasing * 10 >= steps * 6);
    (sustained, Some(drop_bytes))
}

fn validate_config(config: &DiagnosticsConfig) -> Result<(), EspError> {
    if let Some(t) = config.max_die_c
        && (!t.is_finite() || t <= 0.0)
    {
        return Err(EspError::InvalidArg(
            "max_die_c must be a finite positive temperature (°C)".into(),
        ));
    }
    if let Some(p) = config.max_p99_ms
        && (!p.is_finite() || p <= 0.0)
    {
        return Err(EspError::InvalidArg(
            "max_p99_ms must be a finite positive duration (ms)".into(),
        ));
    }
    Ok(())
}

/// Fail-closed anomaly diagnostics across every board captured in `capture_dir`.
///
/// Refuses symlinks and parent traversal (`..`) on `capture_dir`, `fleet-capture-summary.json`,
/// and every referenced `<serial>.jsonl`. Strictly omits `min` latency.
pub fn analyze_capture_diagnostics(
    capture_dir: &Path,
    config: &DiagnosticsConfig,
) -> Result<DiagnosticsReport, EspError> {
    validate_config(config)?;
    if capture_dir.as_os_str().is_empty()
        || capture_dir
            .components()
            .any(|c| matches!(c, Component::ParentDir))
    {
        return Err(EspError::InvalidArg(format!(
            "refusing unsafe capture_dir {}",
            capture_dir.display()
        )));
    }
    let dir_meta = std::fs::symlink_metadata(capture_dir).map_err(|err| {
        EspError::Manifest(format!(
            "cannot stat capture dir {}: {err}",
            capture_dir.display()
        ))
    })?;
    if dir_meta.file_type().is_symlink() || !dir_meta.file_type().is_dir() {
        return Err(EspError::Manifest(format!(
            "capture dir {} must be a real non-symlink directory",
            capture_dir.display()
        )));
    }

    let summary_path = capture_dir.join(FLEET_CAPTURE_SUMMARY_FILE);
    check_regular_non_symlink(&summary_path, FLEET_CAPTURE_SUMMARY_FILE)?;
    let raw_summary = std::fs::read_to_string(&summary_path)
        .map_err(|err| EspError::Io(format!("reading {}: {err}", summary_path.display())))?;
    let summary: FleetCaptureSummary = serde_json::from_str(&raw_summary).map_err(|err| {
        EspError::Manifest(format!("invalid {FLEET_CAPTURE_SUMMARY_FILE} JSON: {err}"))
    })?;

    let mut logs = BTreeMap::new();
    for board in &summary.boards {
        let rel = validate_single_jsonl_filename(&board.path)?;
        let file_path = capture_dir.join(&rel);
        check_regular_non_symlink(&file_path, &board.path)?;
        let raw_jsonl = std::fs::read_to_string(&file_path)
            .map_err(|err| EspError::Io(format!("reading {}: {err}", file_path.display())))?;
        logs.insert(board.path.clone(), raw_jsonl);
    }

    analyze_capture_diagnostics_from_memory(capture_dir, &summary, &logs, config)
}

pub(crate) fn analyze_capture_diagnostics_from_memory(
    capture_dir: &Path,
    summary: &FleetCaptureSummary,
    logs: &BTreeMap<String, String>,
    config: &DiagnosticsConfig,
) -> Result<DiagnosticsReport, EspError> {
    validate_config(config)?;
    let mut boards = Vec::with_capacity(summary.boards.len());
    let mut total_lines = 0u64;
    let mut warn_count = 0usize;
    let mut fail_count = 0usize;
    let mut overall = DiagnosticsSeverity::Ok;

    for board in &summary.boards {
        let _ = validate_single_jsonl_filename(&board.path)?;
        let raw_jsonl = logs.get(&board.path).ok_or_else(|| {
            EspError::Manifest(format!(
                "missing capture log {:?} referenced by {FLEET_CAPTURE_SUMMARY_FILE}",
                board.path
            ))
        })?;

        let mut line_count = 0u64;
        let mut reset_count = 0u64;
        let mut first_reset_seq: Option<u64> = None;
        let mut underrun_events = 0u64;
        let mut first_underrun_seq: Option<u64> = None;
        let mut drop_events = 0u64;
        let mut first_drop_seq: Option<u64> = None;
        let mut peak_die_c: Option<f64> = None;
        let mut peak_die_seq: Option<u64> = None;
        let mut heap_samples = Vec::<u64>::new();
        let mut fps_vals = Vec::<f64>::new();
        let mut avg_vals = Vec::<f64>::new();
        let mut p50_vals = Vec::<f64>::new();
        let mut p90_vals = Vec::<f64>::new();
        let mut p99_vals = Vec::<f64>::new();
        let mut max_vals = Vec::<f64>::new();
        let mut p99_spike_seq: Option<u64> = None;

        for (idx, raw_line) in raw_jsonl.lines().enumerate() {
            let trimmed = raw_line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let rec: CaptureRecord = serde_json::from_str(trimmed).map_err(|err| {
                EspError::Manifest(format!(
                    "{}: line {} invalid JSONL: {err}",
                    board.path,
                    idx + 1
                ))
            })?;
            line_count += 1;

            if is_reset_or_crash_line(&rec.line) {
                reset_count += 1;
                if first_reset_seq.is_none() {
                    first_reset_seq = Some(rec.seq);
                }
            }

            let mut line_underrun = false;
            let mut line_drop = false;
            let mut prev_num: Option<f64> = None;

            for raw_tok in rec.line.split_ascii_whitespace() {
                let tok = raw_tok
                    .trim_matches(|c: char| matches!(c, ',' | ';' | '|' | '(' | ')' | '[' | ']'));
                if tok.is_empty() {
                    prev_num = None;
                    continue;
                }
                if let Some((k, v)) = tok.split_once('=') {
                    prev_num = None;
                    match k.to_ascii_lowercase().as_str() {
                        "fps" => {
                            if let Ok(fps) = v.parse::<f64>()
                                && fps.is_finite()
                                && fps >= 0.0
                            {
                                fps_vals.push(fps);
                            }
                        }
                        "avg" => {
                            if let Some(ms) = parse_duration_ms(v) {
                                avg_vals.push(ms);
                            }
                        }
                        "p50" => {
                            if let Some(ms) = parse_duration_ms(v) {
                                p50_vals.push(ms);
                            }
                        }
                        "p90" => {
                            if let Some(ms) = parse_duration_ms(v) {
                                p90_vals.push(ms);
                            }
                        }
                        "p99" => {
                            if let Some(ms) = parse_duration_ms(v) {
                                p99_vals.push(ms);
                                if let Some(cap) = config.max_p99_ms
                                    && ms > cap
                                    && p99_spike_seq.is_none()
                                {
                                    p99_spike_seq = Some(rec.seq);
                                }
                            }
                        }
                        "max" => {
                            if let Some(ms) = parse_duration_ms(v) {
                                max_vals.push(ms);
                            }
                        }
                        "ur" | "underrun" | "underruns" => {
                            let lower_v = v.to_ascii_lowercase();
                            if lower_v == "true" || lower_v.parse::<u64>().is_ok_and(|n| n > 0) {
                                line_underrun = true;
                            }
                        }
                        "drp" | "drop" | "drops" => {
                            if v.parse::<u64>().is_ok_and(|n| n > 0) {
                                line_drop = true;
                            }
                        }
                        "die" | "die_c" | "temp" | "temp_c" | "soc" => {
                            if let Some(temp) = parse_temp_c(v, false)
                                && peak_die_c.is_none_or(|cur| temp > cur)
                            {
                                peak_die_c = Some(round2(temp));
                                peak_die_seq = Some(rec.seq);
                            }
                        }
                        "t" => {
                            if let Some(temp) = parse_temp_c(v, true)
                                && peak_die_c.is_none_or(|cur| temp > cur)
                            {
                                peak_die_c = Some(round2(temp));
                                peak_die_seq = Some(rec.seq);
                            }
                        }
                        "heap" | "free_heap" | "heap_bytes" => {
                            if let Some(bytes) = parse_bytes(v) {
                                heap_samples.push(bytes);
                            }
                        }
                        // Strictly ignore `min` and unrelated key=value telemetry tokens.
                        _ => {}
                    }
                } else {
                    let lower = tok.to_ascii_lowercase();
                    if lower == "fps" {
                        if let Some(fps) = prev_num {
                            fps_vals.push(fps);
                        }
                        prev_num = None;
                    } else if let Some(num) = lower.strip_suffix("fps")
                        && let Ok(fps) = num.parse::<f64>()
                        && fps.is_finite()
                        && fps >= 0.0
                    {
                        fps_vals.push(fps);
                        prev_num = None;
                    } else if let Ok(n) = tok.parse::<f64>()
                        && n.is_finite()
                        && n >= 0.0
                    {
                        prev_num = Some(n);
                    } else {
                        prev_num = None;
                    }
                }
            }

            if line_underrun {
                underrun_events += 1;
                if first_underrun_seq.is_none() {
                    first_underrun_seq = Some(rec.seq);
                }
            }
            if line_drop {
                drop_events += 1;
                if first_drop_seq.is_none() {
                    first_drop_seq = Some(rec.seq);
                }
            }
        }
        total_lines += line_count;

        let mut findings = Vec::new();
        if !board.ok {
            findings.push(DiagnosticsFinding {
                severity: DiagnosticsSeverity::Fail,
                category: "capture_error".into(),
                message: format!(
                    "capture error: {}",
                    board.error.as_deref().unwrap_or("unknown error")
                ),
                line_seq: None,
            });
        }
        if reset_count > 0 {
            findings.push(DiagnosticsFinding {
                severity: DiagnosticsSeverity::Fail,
                category: "reset".into(),
                message: format!("detected {reset_count} reset/crash event(s) in serial log"),
                line_seq: first_reset_seq,
            });
        } else if board.reconnects > 0 {
            findings.push(DiagnosticsFinding {
                severity: DiagnosticsSeverity::Warn,
                category: "reconnect".into(),
                message: format!("USB serial reconnected {} time(s)", board.reconnects),
                line_seq: None,
            });
        }
        if underrun_events > 0 {
            findings.push(DiagnosticsFinding {
                severity: DiagnosticsSeverity::Warn,
                category: "underrun".into(),
                message: format!("detected {underrun_events} underrun event(s) (ur>0 / underrun)"),
                line_seq: first_underrun_seq,
            });
        }
        if drop_events > 0 {
            findings.push(DiagnosticsFinding {
                severity: DiagnosticsSeverity::Warn,
                category: "drop".into(),
                message: format!("detected {drop_events} frame drop event(s) (drp>0)"),
                line_seq: first_drop_seq,
            });
        }

        if let (Some(die_c), Some(limit_c)) = (peak_die_c, config.max_die_c) {
            if die_c >= limit_c {
                findings.push(DiagnosticsFinding {
                    severity: DiagnosticsSeverity::Fail,
                    category: "thermal".into(),
                    message: format!(
                        "peak die temperature {die_c:.1}C reached/exceeded limit {limit_c:.1}C"
                    ),
                    line_seq: peak_die_seq,
                });
            } else if die_c >= limit_c - THERMAL_WARN_MARGIN_C {
                findings.push(DiagnosticsFinding {
                    severity: DiagnosticsSeverity::Warn,
                    category: "thermal".into(),
                    message: format!(
                        "peak die temperature {die_c:.1}C approaching limit {limit_c:.1}C"
                    ),
                    line_seq: peak_die_seq,
                });
            }
        }

        let (heap_sustained_drop, heap_drop_bytes) = evaluate_heap_drift(&heap_samples);
        if heap_sustained_drop && let Some(drop_b) = heap_drop_bytes {
            match config.max_heap_drop_bytes {
                Some(cap) if drop_b > cap => {
                    findings.push(DiagnosticsFinding {
                        severity: DiagnosticsSeverity::Fail,
                        category: "heap_leak".into(),
                        message: format!(
                            "sustained free-heap drop of {drop_b}B across {} samples exceeds cap {cap}B",
                            heap_samples.len()
                        ),
                        line_seq: None,
                    });
                }
                _ if drop_b >= HEAP_WARN_DROP_BYTES => {
                    findings.push(DiagnosticsFinding {
                        severity: DiagnosticsSeverity::Warn,
                        category: "heap_leak".into(),
                        message: format!(
                            "sustained free-heap downward drift of {drop_b}B across {} samples",
                            heap_samples.len()
                        ),
                        line_seq: None,
                    });
                }
                _ => {}
            }
        }

        let fps_avg = mean(&fps_vals);
        let avg_ms = mean(&avg_vals);
        let p50_ms = percentile(&mut p50_vals, 0.50);
        let p90_ms = match (percentile(&mut p90_vals, 0.90), p50_ms) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (a, _) => a,
        };
        let p99_ms = match (max_val(&p99_vals), p90_ms.or(p50_ms)) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (a, _) => a,
        };
        let max_ms = match (max_val(&max_vals), p99_ms.or(p90_ms).or(p50_ms)) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (a, _) => a,
        };

        if let Some(cap) = config.max_p99_ms {
            if let Some(p99) = p99_ms
                && p99 > cap
            {
                findings.push(DiagnosticsFinding {
                    severity: DiagnosticsSeverity::Fail,
                    category: "latency_spike".into(),
                    message: format!("p99 frame latency {p99:.2}ms exceeds max_p99_ms {cap:.2}ms"),
                    line_seq: p99_spike_seq,
                });
            } else if let Some(max_lat) = max_ms
                && max_lat > cap * 1.5
            {
                findings.push(DiagnosticsFinding {
                    severity: DiagnosticsSeverity::Warn,
                    category: "latency_spike".into(),
                    message: format!(
                        "max frame latency {max_lat:.2}ms exceeded 1.5x max_p99_ms ({cap:.2}ms)"
                    ),
                    line_seq: None,
                });
            }
        }

        let mut board_sev = DiagnosticsSeverity::Ok;
        for f in &findings {
            if f.severity > board_sev {
                board_sev = f.severity;
            }
            match f.severity {
                DiagnosticsSeverity::Warn => warn_count += 1,
                DiagnosticsSeverity::Fail => fail_count += 1,
                DiagnosticsSeverity::Ok => {}
            }
        }
        if board_sev > overall {
            overall = board_sev;
        }

        boards.push(DiagnosticsBoardReport {
            serial: board.serial.clone(),
            bound_image: board.bound_image.clone(),
            port: board.port.clone(),
            path: board.path.clone(),
            severity: board_sev,
            lines: line_count,
            reconnects: board.reconnects,
            reset_count,
            underrun_events,
            drop_events,
            peak_die_c,
            heap_samples: heap_samples.len(),
            first_heap_bytes: heap_samples.first().copied(),
            last_heap_bytes: heap_samples.last().copied(),
            heap_drop_bytes,
            heap_sustained_drop,
            fps_avg,
            avg_ms,
            p50_ms,
            p90_ms,
            p99_ms,
            max_ms,
            findings,
        });
    }

    Ok(DiagnosticsReport {
        format: DIAGNOSTICS_FORMAT.into(),
        version: DIAGNOSTICS_VERSION,
        severity: overall,
        capture_dir: capture_dir.to_path_buf(),
        board_count: boards.len(),
        total_lines,
        warn_count,
        fail_count,
        max_die_c: config.max_die_c,
        max_heap_drop_bytes: config.max_heap_drop_bytes,
        max_p99_ms: config.max_p99_ms,
        boards,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fleet_ops::{FleetCaptureBoardSummary, sanitize_serial_stem};

    fn make_capture(boards: &[(&str, &str, u32, &[&str])]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let mut board_summaries = Vec::new();
        let mut total_lines = 0u64;
        let mut total_reconnects = 0u32;
        for (serial, port, reconnects, lines) in boards {
            let filename = format!("{}.jsonl", sanitize_serial_stem(serial));
            let mut raw = String::new();
            for (idx, line) in lines.iter().enumerate() {
                let rec = CaptureRecord {
                    ts_ms: 1_000 + (idx as u64) * 1_000,
                    seq: (idx as u64) + 1,
                    port: (*port).into(),
                    serial: Some((*serial).into()),
                    line: (*line).into(),
                };
                raw.push_str(&serde_json::to_string(&rec).unwrap());
                raw.push('\n');
            }
            std::fs::write(dir.path().join(&filename), raw).unwrap();
            total_lines += lines.len() as u64;
            total_reconnects += *reconnects;
            board_summaries.push(FleetCaptureBoardSummary {
                serial: (*serial).into(),
                bound_image: Some("mcu-fw".into()),
                port: (*port).into(),
                path: filename,
                lines: lines.len() as u64,
                reconnects: *reconnects,
                duration_ms: 10_000,
                ok: true,
                error: None,
            });
        }
        let summary = FleetCaptureSummary {
            out_dir: dir.path().to_path_buf(),
            boards: board_summaries,
            total_lines,
            total_reconnects,
            ok: true,
        };
        std::fs::write(
            dir.path().join(FLEET_CAPTURE_SUMMARY_FILE),
            serde_json::to_string_pretty(&summary).unwrap(),
        )
        .unwrap();
        dir
    }

    #[test]
    fn clean_capture_passes_diagnostics_and_strictly_omits_min() {
        let dir = make_capture(&[(
            "AA:BB:CC:00:00:01",
            "/dev/ttyACM2",
            0,
            &[
                "dash: f=60 fps=50.0 min=3.0ms avg=20.0ms p50=15.0ms p90=28.0ms p99=30.0ms max=32.0ms die=46.2C heap=32768B ur=0 drp=0",
                "dash: f=120 fps=51.0 min=2.5ms avg=19.5ms p50=14.5ms p90=27.5ms p99=31.0ms max=32.5ms die=46.8C heap=32768B ur=0 drp=0",
            ],
        )]);
        let cfg = DiagnosticsConfig {
            max_p99_ms: Some(40.0),
            ..DiagnosticsConfig::default()
        };
        let report = analyze_capture_diagnostics(dir.path(), &cfg).unwrap();
        assert_eq!(report.format, DIAGNOSTICS_FORMAT);
        assert_eq!(report.version, DIAGNOSTICS_VERSION);
        assert_eq!(report.severity, DiagnosticsSeverity::Ok);
        assert_eq!(report.warn_count, 0);
        assert_eq!(report.fail_count, 0);
        assert_eq!(report.boards[0].peak_die_c, Some(46.8));
        assert_eq!(report.boards[0].p99_ms, Some(31.0));
        assert_eq!(report.boards[0].max_ms, Some(32.5));
        let json = serde_json::to_string_pretty(&report).unwrap();
        assert!(!json.contains("\"min"), "{json}");
    }

    #[test]
    fn detects_resets_underruns_drops_thermal_heap_leak_and_p99_spikes() {
        let dir = make_capture(&[(
            "AA:BB:CC:00:00:01",
            "/dev/ttyACM2",
            0,
            &[
                "rst:0x3 (SW_RESET),boot:0x8",
                "dash: f=60 fps=22.0 avg=45.0ms p50=40.0ms p90=60.0ms p99=68.0ms max=75.0ms die=88.5C heap=65536B ur=2 drp=3",
                "dash: f=120 fps=21.0 avg=46.0ms p50=41.0ms p90=62.0ms p99=70.0ms max=78.0ms die=89.0C heap=49152B ur=0 drp=0",
                "dash: f=180 fps=20.0 avg=48.0ms p50=42.0ms p90=64.0ms p99=72.0ms max=80.0ms die=89.5C heap=32768B ur=0 drp=0",
            ],
        )]);
        let cfg = DiagnosticsConfig {
            max_die_c: Some(85.0),
            max_heap_drop_bytes: Some(16_384),
            max_p99_ms: Some(50.0),
        };
        let report = analyze_capture_diagnostics(dir.path(), &cfg).unwrap();
        assert_eq!(report.severity, DiagnosticsSeverity::Fail);
        let b = &report.boards[0];
        assert_eq!(b.reset_count, 1);
        assert_eq!(b.underrun_events, 1);
        assert_eq!(b.drop_events, 1);
        assert_eq!(b.peak_die_c, Some(89.5));
        assert!(b.heap_sustained_drop);
        assert_eq!(b.heap_drop_bytes, Some(32_768));

        let cats: Vec<&str> = b.findings.iter().map(|f| f.category.as_str()).collect();
        for expected in [
            "reset",
            "underrun",
            "drop",
            "thermal",
            "heap_leak",
            "latency_spike",
        ] {
            assert!(cats.contains(&expected), "missing {expected} in {cats:?}");
        }
    }

    #[test]
    fn refuses_traversal_and_symlinks_fail_closed() {
        let dir = make_capture(&[("AA:BB:CC:00:00:01", "/dev/ttyACM2", 0, &["ok"])]);
        assert!(
            analyze_capture_diagnostics(
                &dir.path().join("../escape"),
                &DiagnosticsConfig::default()
            )
            .is_err()
        );

        #[cfg(unix)]
        {
            let target = dir.path().join("external.jsonl");
            let orig = dir.path().join("aa-bb-cc-00-00-01.jsonl");
            std::fs::copy(&orig, &target).unwrap();
            std::fs::remove_file(&orig).unwrap();
            std::os::unix::fs::symlink(&target, &orig).unwrap();
            let err =
                analyze_capture_diagnostics(dir.path(), &DiagnosticsConfig::default()).unwrap_err();
            assert!(err.to_string().contains("symlink"), "{err}");
        }
    }
}
