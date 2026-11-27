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

/// Per-board verdict inside [`SoakGateReport`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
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
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub failures: Vec<String>,
}

/// Overall fail-closed soak-gate report returned by [`evaluate_soak_gate`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SoakGateReport {
    pub capture_dir: PathBuf,
    pub board_count: usize,
    pub total_lines: u64,
    pub pass: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub summary_failures: Vec<String>,
    pub boards: Vec<SoakBoardVerdict>,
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
}
