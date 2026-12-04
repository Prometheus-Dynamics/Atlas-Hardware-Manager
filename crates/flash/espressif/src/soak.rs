//! Fail-closed local soak-health gate over a `fleet-capture` directory.
//!
//! Validates `fleet-capture-summary.json` and every referenced `<serial>.jsonl` capture file:
//! - Rejects symlinks and path traversal on the capture directory, summary file, and every JSONL
//!   file.
//! - Verifies `summary.ok == true`, non-empty board list, and `summary.total_lines` consistency.
//! - Verifies every JSONL line parses as a [`CaptureRecord`], has strictly monotonic `seq`
//!   (`1..=N`), matches the summary's reported line count, and has non-decreasing `ts_ms`.
//! - Verifies optional `min_duration_secs` (against captured `duration_ms`), optional
//!   `max_gap_ms` (between consecutive `ts_ms` timestamps), minimum line count per board, and
//!   zero matches against default + caller-supplied failure patterns (panics, backtraces,
//!   underruns, CSI errors, frame drops, fatal/abort messages).

use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::EspError;
use crate::capture::CaptureRecord;
use crate::fleet_ops::{FLEET_CAPTURE_SUMMARY_FILE, FleetCaptureSummary};

/// Default case-insensitive failure substrings checked against every captured serial log line.
///
/// Uses `underrun=true` / `underrun:` rather than bare `underrun` so healthy telemetry printing
/// `underrun=false` is never falsely flagged.
pub const DEFAULT_FAIL_PATTERNS: &[&str] = &[
    "panicked at",
    "panic:",
    "stack backtrace:",
    "guru meditation",
    "abort()",
    "underrun=true",
    "underrun:",
    "dma underrun",
    "dpi underrun",
    "frame drop",
    "csi error",
    "csi_err",
    "fatal error",
];

/// Returns the default failure pattern list as owned strings.
#[must_use]
pub fn default_fail_patterns() -> Vec<String> {
    DEFAULT_FAIL_PATTERNS
        .iter()
        .map(|&s| s.to_owned())
        .collect()
}

/// Configuration for [`evaluate_soak_gate`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SoakGateConfig {
    /// Minimum required capture duration per board in seconds (`None` = no duration floor).
    pub min_duration_secs: Option<u64>,
    /// Maximum allowed gap between consecutive log timestamps in milliseconds (`None` = no cap).
    pub max_gap_ms: Option<u64>,
    /// Minimum required captured lines per board (default `1`).
    pub min_lines_per_board: u64,
    /// Case-insensitive substrings that fail the soak gate when found in any captured line.
    pub fail_patterns: Vec<String>,
}

impl Default for SoakGateConfig {
    fn default() -> Self {
        Self {
            min_duration_secs: None,
            max_gap_ms: None,
            min_lines_per_board: 1,
            fail_patterns: default_fail_patterns(),
        }
    }
}

/// Aggregated performance telemetry parsed from captured serial log lines.
///
/// Strictly omits `min` latency: only FPS plus AVG/P50/P90/P99/MAX latency (normalized to ms)
/// are reported.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SoakTelemetrySummary {
    pub samples: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fps_latest: Option<f64>,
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tags_latest: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heap_used_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heap_free_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temp_c: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub board: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chip: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fw: Option<String>,
}

/// Per-board verdict inside [`SoakGateReport`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SoakBoardVerdict {
    pub serial: String,
    pub port: String,
    pub path: String,
    pub lines: u64,
    pub reconnects: u32,
    pub duration_ms: u64,
    pub observed_span_ms: u64,
    pub max_gap_ms: u64,
    pub pass: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub telemetry: Option<SoakTelemetrySummary>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub failures: Vec<String>,
}

/// Overall fail-closed soak-gate report returned by [`evaluate_soak_gate`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SoakGateReport {
    pub capture_dir: PathBuf,
    pub board_count: usize,
    pub total_lines: u64,
    pub pass: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub summary_failures: Vec<String>,
    pub boards: Vec<SoakBoardVerdict>,
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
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
    let (num_str, mult) = if let Some(s) = lower.strip_suffix("gib") {
        (s, 1024.0 * 1024.0 * 1024.0)
    } else if let Some(s) = lower.strip_suffix("mib") {
        (s, 1024.0 * 1024.0)
    } else if let Some(s) = lower.strip_suffix("kib") {
        (s, 1024.0)
    } else if let Some(s) = lower.strip_suffix("mb") {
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

fn parse_temp_c(raw: &str) -> Option<f64> {
    let trimmed = raw.trim().trim_end_matches(['c', 'C', '°']).trim();
    let val: f64 = trimmed.parse().ok()?;
    if !val.is_finite() {
        return None;
    }
    Some(round2(val))
}

#[derive(Default)]
struct LineMetrics {
    fps: Option<f64>,
    avg_ms: Option<f64>,
    p50_ms: Option<f64>,
    p90_ms: Option<f64>,
    p99_ms: Option<f64>,
    max_ms: Option<f64>,
    tags: Option<u32>,
    heap_used_bytes: Option<u64>,
    heap_free_bytes: Option<u64>,
    temp_c: Option<f64>,
    board: Option<String>,
    chip: Option<String>,
    fw: Option<String>,
}

impl LineMetrics {
    fn any(&self) -> bool {
        self.fps.is_some()
            || self.avg_ms.is_some()
            || self.p50_ms.is_some()
            || self.p90_ms.is_some()
            || self.p99_ms.is_some()
            || self.max_ms.is_some()
            || self.tags.is_some()
            || self.heap_used_bytes.is_some()
            || self.heap_free_bytes.is_some()
            || self.temp_c.is_some()
    }
}

fn parse_telemetry_line(line: &str) -> LineMetrics {
    let mut m = LineMetrics::default();
    let mut prev_num: Option<f64> = None;
    for raw_tok in line.split_ascii_whitespace() {
        let tok =
            raw_tok.trim_matches(|c: char| matches!(c, ',' | ';' | '|' | '(' | ')' | '[' | ']'));
        if tok.is_empty() {
            prev_num = None;
            continue;
        }
        if let Some((k, v)) = tok.split_once('=') {
            prev_num = None;
            let key = k.to_ascii_lowercase();
            match key.as_str() {
                "fps" => {
                    if let Ok(fps) = v.parse::<f64>()
                        && fps.is_finite()
                        && fps >= 0.0
                    {
                        m.fps = Some(fps);
                    }
                }
                "avg" => {
                    if let Some(ms) = parse_duration_ms(v) {
                        m.avg_ms = Some(ms);
                    }
                }
                "p50" => {
                    if let Some(ms) = parse_duration_ms(v) {
                        m.p50_ms = Some(ms);
                    }
                }
                "p90" => {
                    if let Some(ms) = parse_duration_ms(v) {
                        m.p90_ms = Some(ms);
                    }
                }
                "p99" => {
                    if let Some(ms) = parse_duration_ms(v) {
                        m.p99_ms = Some(ms);
                    }
                }
                "max" => {
                    if let Some(ms) = parse_duration_ms(v) {
                        m.max_ms = Some(ms);
                    }
                }
                "tags" => {
                    if let Ok(n) = v.parse::<u32>() {
                        m.tags = Some(n);
                    }
                }
                "heap_used" => {
                    if let Some(bytes) = parse_bytes(v) {
                        m.heap_used_bytes = Some(bytes);
                    }
                }
                "heap" | "free_heap" | "heap_free" | "heap_bytes" => {
                    if let Some(bytes) = parse_bytes(v) {
                        m.heap_free_bytes = Some(bytes);
                    }
                }
                "temp" | "temp_c" => {
                    if let Some(c) = parse_temp_c(v) {
                        m.temp_c = Some(c);
                    }
                }
                "board" if !v.is_empty() => {
                    m.board = Some(v.to_owned());
                }
                "chip" if !v.is_empty() => {
                    m.chip = Some(v.to_owned());
                }
                "fw" | "firmware" if !v.is_empty() => {
                    m.fw = Some(v.to_owned());
                }
                // Strictly ignore `min` and unrelated key=value telemetry tokens.
                _ => {}
            }
        } else {
            let lower = tok.to_ascii_lowercase();
            if lower == "fps" {
                if let Some(fps) = prev_num {
                    m.fps = Some(fps);
                }
                prev_num = None;
            } else if let Some(num) = lower.strip_suffix("fps")
                && let Ok(fps) = num.parse::<f64>()
                && fps.is_finite()
                && fps >= 0.0
            {
                m.fps = Some(fps);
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
    m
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

/// Summarizes FPS and AVG/P50/P90/P99/MAX latency across serial telemetry lines.
///
/// Supports both `fps=55.3 avg=19931us p50=...` / `avg=37.4ms` and `45.1FPS AVG=22.1ms P50=...`
/// formats, normalizing all latencies to milliseconds and strictly omitting `min`.
#[must_use]
pub fn summarize_telemetry_lines<'a>(
    lines: impl IntoIterator<Item = &'a str>,
) -> Option<SoakTelemetrySummary> {
    let mut samples = 0u64;
    let mut fps = Vec::new();
    let mut avg = Vec::new();
    let mut p50 = Vec::new();
    let mut p90 = Vec::new();
    let mut p99 = Vec::new();
    let mut max = Vec::new();
    let mut tags_latest = None;
    let mut heap_used_bytes = None;
    let mut heap_free_bytes = None;
    let mut temp_c = None;
    let mut board = None;
    let mut chip = None;
    let mut fw = None;

    for line in lines {
        let m = parse_telemetry_line(line);
        if !m.any() {
            continue;
        }
        samples += 1;
        if let Some(v) = m.fps {
            fps.push(v);
        }
        if let Some(v) = m.avg_ms {
            avg.push(v);
        }
        if let Some(v) = m.p50_ms {
            p50.push(v);
        }
        if let Some(v) = m.p90_ms {
            p90.push(v);
        }
        if let Some(v) = m.p99_ms {
            p99.push(v);
        }
        if let Some(v) = m.max_ms {
            max.push(v);
        }
        if let Some(v) = m.tags {
            tags_latest = Some(v);
        }
        if let Some(v) = m.heap_used_bytes {
            heap_used_bytes = Some(v);
        }
        if let Some(v) = m.heap_free_bytes {
            heap_free_bytes = Some(v);
        }
        if let Some(v) = m.temp_c {
            temp_c = Some(v);
        }
        if let Some(v) = m.board {
            board = Some(v);
        }
        if let Some(v) = m.chip {
            chip = Some(v);
        }
        if let Some(v) = m.fw {
            fw = Some(v);
        }
    }

    if samples == 0 {
        return None;
    }

    let p50_ms = percentile(&mut p50, 0.50);
    let p90_ms = match (percentile(&mut p90, 0.90), p50_ms) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (a, _) => a,
    };
    let p99_ms = match (max_val(&p99), p90_ms.or(p50_ms)) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (a, _) => a,
    };
    let max_ms = match (max_val(&max), p99_ms.or(p90_ms).or(p50_ms)) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (a, _) => a,
    };

    Some(SoakTelemetrySummary {
        samples,
        fps_latest: fps.last().copied().map(round2),
        fps_avg: mean(&fps),
        avg_ms: mean(&avg),
        p50_ms,
        p90_ms,
        p99_ms,
        max_ms,
        tags_latest,
        heap_used_bytes,
        heap_free_bytes,
        temp_c,
        board,
        chip,
        fw,
    })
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

/// Evaluates a `fleet-capture` directory fail-closed against `config`.
///
/// Structural/security violations (missing/symlinked directory or summary, invalid JSON, path
/// traversal) return `Err(EspError)`; semantic soak failures (gap breach, short duration, line
/// count mismatch, panic/underrun/error pattern matches) are collected in [`SoakGateReport`] with
/// `report.pass == false`.
pub fn evaluate_soak_gate(
    capture_dir: &Path,
    config: &SoakGateConfig,
) -> Result<SoakGateReport, EspError> {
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

    let mut summary_failures = Vec::new();
    if summary.boards.is_empty() {
        summary_failures.push("fleet-capture-summary lists 0 boards".into());
    }
    if !summary.ok {
        summary_failures.push("fleet-capture-summary recorded ok=false".into());
    }
    let summed_lines: u64 = summary.boards.iter().map(|b| b.lines).sum();
    if summed_lines != summary.total_lines {
        summary_failures.push(format!(
            "summary total_lines ({}) != sum of board lines ({summed_lines})",
            summary.total_lines
        ));
    }

    let lower_patterns: Vec<(String, String)> = config
        .fail_patterns
        .iter()
        .filter(|p| !p.trim().is_empty())
        .map(|p| (p.clone(), p.to_ascii_lowercase()))
        .collect();
    let min_duration_ms = config.min_duration_secs.map(|s| s.saturating_mul(1000));

    let mut verdicts = Vec::with_capacity(summary.boards.len());
    for board in &summary.boards {
        let mut failures = Vec::new();
        if !board.ok {
            failures.push(format!(
                "capture recorded board failure: {}",
                board.error.as_deref().unwrap_or("unknown")
            ));
        }

        let rel = validate_single_jsonl_filename(&board.path)?;
        let file_path = capture_dir.join(&rel);
        check_regular_non_symlink(&file_path, &board.path)?;
        let raw_jsonl = std::fs::read_to_string(&file_path)
            .map_err(|err| EspError::Io(format!("reading {}: {err}", file_path.display())))?;

        let mut records = Vec::new();
        for (idx, raw_line) in raw_jsonl.lines().enumerate() {
            let trimmed = raw_line.trim();
            if trimmed.is_empty() {
                continue;
            }
            match serde_json::from_str::<CaptureRecord>(trimmed) {
                Ok(rec) => records.push(rec),
                Err(err) => {
                    failures.push(format!("line {} invalid JSONL: {err}", idx + 1));
                }
            }
        }

        let actual_lines = records.len() as u64;
        if actual_lines != board.lines {
            failures.push(format!(
                "line count mismatch: file has {actual_lines} lines, summary claims {}",
                board.lines
            ));
        }
        if actual_lines < config.min_lines_per_board {
            failures.push(format!(
                "captured {actual_lines} lines, below minimum {}",
                config.min_lines_per_board
            ));
        }
        if let Some(min_ms) = min_duration_ms
            && board.duration_ms < min_ms
        {
            failures.push(format!(
                "duration {} ms is below minimum {} ms",
                board.duration_ms, min_ms
            ));
        }

        let mut max_gap_ms = 0u64;
        let mut prev_ts: Option<u64> = None;
        let mut first_ts: Option<u64> = None;
        let mut last_ts: Option<u64> = None;
        let mut seq_error_reported = false;
        let mut pattern_hits = 0usize;
        const MAX_PATTERN_REPORTS: usize = 8;

        for (idx, rec) in records.iter().enumerate() {
            let expected_seq = (idx as u64) + 1;
            if rec.seq != expected_seq && !seq_error_reported {
                failures.push(format!(
                    "non-monotonic seq at record {}: expected {expected_seq}, found {}",
                    idx + 1,
                    rec.seq
                ));
                seq_error_reported = true;
            }
            if first_ts.is_none() {
                first_ts = Some(rec.ts_ms);
            }
            last_ts = Some(rec.ts_ms);
            if let Some(prev) = prev_ts {
                if rec.ts_ms < prev {
                    failures.push(format!(
                        "timestamp regressed at seq {}: {} < {prev}",
                        rec.seq, rec.ts_ms
                    ));
                } else {
                    let gap = rec.ts_ms - prev;
                    if gap > max_gap_ms {
                        max_gap_ms = gap;
                    }
                }
            }
            prev_ts = Some(rec.ts_ms);

            if pattern_hits < MAX_PATTERN_REPORTS {
                let lower_line = rec.line.to_ascii_lowercase();
                for (orig, pat) in &lower_patterns {
                    if lower_line.contains(pat) {
                        failures.push(format!(
                            "matched fail pattern {orig:?} at seq {}: {:?}",
                            rec.seq, rec.line
                        ));
                        pattern_hits += 1;
                        break;
                    }
                }
            }
        }

        if let Some(limit) = config.max_gap_ms
            && max_gap_ms > limit
        {
            failures.push(format!(
                "max timestamp gap {max_gap_ms} ms exceeds limit {limit} ms"
            ));
        }

        let observed_span_ms = match (first_ts, last_ts) {
            (Some(a), Some(b)) if b >= a => b - a,
            _ => 0,
        };
        let telemetry = summarize_telemetry_lines(records.iter().map(|r| r.line.as_str()));
        let pass = failures.is_empty();
        verdicts.push(SoakBoardVerdict {
            serial: board.serial.clone(),
            port: board.port.clone(),
            path: board.path.clone(),
            lines: actual_lines,
            reconnects: board.reconnects,
            duration_ms: board.duration_ms,
            observed_span_ms,
            max_gap_ms,
            pass,
            telemetry,
            failures,
        });
    }

    let pass =
        summary_failures.is_empty() && !verdicts.is_empty() && verdicts.iter().all(|v| v.pass);

    Ok(SoakGateReport {
        capture_dir: capture_dir.to_path_buf(),
        board_count: verdicts.len(),
        total_lines: summary.total_lines,
        pass,
        summary_failures,
        boards: verdicts,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fleet_ops::FleetCaptureBoardSummary;

    fn write_capture_fixture(lines_a: &[(u64, u64, &str)], duration_ms: u64) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let mut raw = String::new();
        for &(ts_ms, seq, line) in lines_a {
            let rec = CaptureRecord {
                ts_ms,
                seq,
                port: "/dev/ttyACM5".into(),
                serial: Some("AA:BB:CC:00:00:01".into()),
                line: line.into(),
            };
            raw.push_str(&serde_json::to_string(&rec).unwrap());
            raw.push('\n');
        }
        std::fs::write(dir.path().join("aa-bb-cc-00-00-01.jsonl"), raw).unwrap();
        let summary = FleetCaptureSummary {
            out_dir: dir.path().to_path_buf(),
            boards: vec![FleetCaptureBoardSummary {
                serial: "AA:BB:CC:00:00:01".into(),
                bound_image: None,
                port: "/dev/ttyACM5".into(),
                path: "aa-bb-cc-00-00-01.jsonl".into(),
                lines: lines_a.len() as u64,
                reconnects: 0,
                duration_ms,
                ok: true,
                error: None,
            }],
            total_lines: lines_a.len() as u64,
            total_reconnects: 0,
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
    fn clean_soak_passes_including_underrun_false() {
        let dir = write_capture_fixture(
            &[
                (1_000, 1, "heartbeat: f=60 fps=24.6 underrun=false"),
                (3_200, 2, "heartbeat: f=120 fps=24.8 underrun=false"),
                (5_500, 3, "heartbeat: f=180 fps=24.7 underrun=false"),
            ],
            10_050,
        );
        let cfg = SoakGateConfig {
            min_duration_secs: Some(10),
            max_gap_ms: Some(3_000),
            ..SoakGateConfig::default()
        };
        let report = evaluate_soak_gate(dir.path(), &cfg).unwrap();
        assert!(report.pass, "{report:?}");
        assert_eq!(report.boards[0].max_gap_ms, 2_300);
        assert_eq!(report.boards[0].observed_span_ms, 4_500);
    }

    #[test]
    fn catches_panic_underrun_true_gap_breach_short_duration_and_seq_skip() {
        let dir = write_capture_fixture(
            &[
                (1_000, 1, "heartbeat: ok underrun=true"),
                (9_000, 3, "thread main panicked at src/main.rs:42"),
            ],
            2_000,
        );
        let cfg = SoakGateConfig {
            min_duration_secs: Some(10),
            max_gap_ms: Some(5_000),
            ..SoakGateConfig::default()
        };
        let report = evaluate_soak_gate(dir.path(), &cfg).unwrap();
        assert!(!report.pass);
        let joined = report.boards[0].failures.join(" | ");
        assert!(joined.contains("duration"), "{joined}");
        assert!(joined.contains("non-monotonic seq"), "{joined}");
        assert!(joined.contains("max timestamp gap"), "{joined}");
        assert!(joined.contains("underrun=true"), "{joined}");
        assert!(joined.contains("panicked at"), "{joined}");
    }

    #[test]
    fn refuses_traversal_path_in_summary_fail_closed() {
        let dir = write_capture_fixture(&[(1_000, 1, "ok")], 10_000);
        let summary_path = dir.path().join(FLEET_CAPTURE_SUMMARY_FILE);
        let bad = std::fs::read_to_string(&summary_path)
            .unwrap()
            .replace("aa-bb-cc-00-00-01.jsonl", "../escape.jsonl");
        std::fs::write(&summary_path, bad).unwrap();
        assert!(evaluate_soak_gate(dir.path(), &SoakGateConfig::default()).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn refuses_symlinked_jsonl_fail_closed() {
        let dir = write_capture_fixture(&[(1_000, 1, "ok")], 10_000);
        let target = dir.path().join("real.txt");
        std::fs::write(&target, "").unwrap();
        let jsonl = dir.path().join("aa-bb-cc-00-00-01.jsonl");
        std::fs::remove_file(&jsonl).unwrap();
        std::os::unix::fs::symlink(&target, &jsonl).unwrap();
        let err = evaluate_soak_gate(dir.path(), &SoakGateConfig::default()).unwrap_err();
        assert!(err.to_string().contains("symlink"), "{err}");
    }

    #[test]
    fn catches_custom_fail_pattern_and_line_count_mismatch() {
        let dir = write_capture_fixture(
            &[
                (1_000, 1, "heartbeat: ok"),
                (2_000, 2, "custom_sensor_timeout=1"),
            ],
            5_000,
        );
        // Append an extra line not accounted for in summary.
        let jsonl = dir.path().join("aa-bb-cc-00-00-01.jsonl");
        let mut raw = std::fs::read_to_string(&jsonl).unwrap();
        let extra = CaptureRecord {
            ts_ms: 3_000,
            seq: 3,
            port: "/dev/ttyACM5".into(),
            serial: Some("AA:BB:CC:00:00:01".into()),
            line: "extra line".into(),
        };
        raw.push_str(&serde_json::to_string(&extra).unwrap());
        raw.push('\n');
        std::fs::write(&jsonl, raw).unwrap();

        let mut cfg = SoakGateConfig::default();
        cfg.fail_patterns.push("custom_sensor_timeout".into());
        let report = evaluate_soak_gate(dir.path(), &cfg).unwrap();
        assert!(!report.pass);
        let joined = report.boards[0].failures.join(" | ");
        assert!(joined.contains("line count mismatch"), "{joined}");
        assert!(joined.contains("custom_sensor_timeout"), "{joined}");
    }

    #[test]
    fn parses_live_fps_and_avg_p50_p90_p99_max_omitting_min_across_formats() {
        let dir = write_capture_fixture(
            &[
                (
                    1_000,
                    1,
                    "dash: f=100 fps=50.0 min=4.2ms avg=20000us p50=15000us p90=33000us p99=34000us max=35000us",
                ),
                (
                    2_000,
                    2,
                    "LIVE f=160 44.0FPS MIN=3.1ms AVG=22.0ms P50=17.0ms P90=35.0ms P99=41.5ms MAX=42.5ms",
                ),
            ],
            5_000,
        );
        let report = evaluate_soak_gate(dir.path(), &SoakGateConfig::default()).unwrap();
        assert!(report.pass, "{report:?}");
        let t = report.boards[0]
            .telemetry
            .as_ref()
            .expect("telemetry parsed");
        assert_eq!(t.samples, 2);
        assert_eq!(t.fps_latest, Some(44.0));
        assert_eq!(t.fps_avg, Some(47.0));
        assert_eq!(t.avg_ms, Some(21.0));
        assert_eq!(t.p50_ms, Some(17.0));
        assert_eq!(t.p90_ms, Some(35.0));
        assert_eq!(t.p99_ms, Some(41.5));
        assert_eq!(t.max_ms, Some(42.5));

        // Strictly verify `min` never appears in serialized JSON.
        let json_str = serde_json::to_string(&report).unwrap();
        assert!(!json_str.contains("\"min"), "{json_str}");

        // Plain non-telemetry lines omit `telemetry` entirely.
        assert!(summarize_telemetry_lines(["boot complete", "ready"]).is_none());

        // Space-separated `<N> FPS` and monotonic MAX >= P99 >= P90 >= P50.
        let t2 = summarize_telemetry_lines([
            "LIVE f=14040 45.2 FPS AVG=22.1ms P50=30ms P90=59ms P99=59ms MAX=58.5ms",
        ])
        .unwrap();
        assert_eq!(t2.fps_avg, Some(45.2));
        assert_eq!(t2.p50_ms, Some(30.0));
        assert_eq!(t2.p90_ms, Some(59.0));
        assert_eq!(t2.p99_ms, Some(59.0));
        assert_eq!(t2.max_ms, Some(59.0));
    }
}
