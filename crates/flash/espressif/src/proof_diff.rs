//! Fail-closed comparison and regression diff between two verified proof bundles.
//!
//! [`diff_proof_bundles`] cryptographically verifies BOTH baseline and candidate proof bundles
//! via [`verify_proof_bundle`] first (refusing symlinks, path traversal, missing artifacts, or
//! tampered bytes), matches devices across runs, computes per-device FPS / AVG / P50 / P90 /
//! P99 / MAX / Tags / Heap deltas (strictly omitting `min`), and flags regressions exceeding
//! optional percentage caps.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::EspError;
use crate::bench::{BenchTableReport, BenchTableRow};
use crate::proof::{BENCH_TABLE_JSON_FILE, verify_proof_bundle};

/// Schema identifier for serialized [`ProofDiffReport`] JSON output.
pub const PROOF_DIFF_FORMAT: &str = "atlas.esp-proof-diff";
/// Schema version for [`ProofDiffReport`].
pub const PROOF_DIFF_VERSION: u32 = 1;

/// Output rendering format for [`render_proof_diff`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProofDiffFormat {
    Markdown,
    Json,
}

impl ProofDiffFormat {
    /// Parses `md` / `markdown` or `json` (case-insensitive).
    pub fn parse(raw: &str) -> Result<Self, EspError> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "md" | "markdown" => Ok(Self::Markdown),
            "json" => Ok(Self::Json),
            other => Err(EspError::InvalidArg(format!(
                "unknown proof-diff format {other:?}; expected md or json"
            ))),
        }
    }
}

/// Optional regression thresholds for [`diff_proof_bundles`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProofDiffConfig {
    /// Maximum allowed FPS drop percentage relative to baseline (e.g. `5.0` = 5% drop allowed).
    pub max_fps_drop_pct: Option<f64>,
    /// Maximum allowed P99 latency growth percentage relative to baseline (e.g. `10.0` = 10% growth).
    pub max_p99_growth_pct: Option<f64>,
}

/// Baseline vs candidate delta for a floating-point metric (FPS or latency in ms).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FloatDelta {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub baseline: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub candidate: Option<f64>,
    /// `candidate - baseline`, rounded to 2 decimals.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delta: Option<f64>,
    /// `((candidate - baseline) / baseline) * 100.0` when `baseline > 0.0`, rounded to 2 decimals.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delta_pct: Option<f64>,
}

/// Baseline vs candidate delta for an integer metric (tags or heap bytes).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct IntDelta {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub baseline: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub candidate: Option<i64>,
    /// `candidate - baseline`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delta: Option<i64>,
}

/// Per-device baseline vs candidate telemetry delta row.
///
/// Strictly omits `min` latency: only FPS, AVG/P50/P90/P99/MAX latency, tags, and heap bytes
/// are compared.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProofDiffRow {
    pub serial: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bound_image: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub baseline_port: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub candidate_port: Option<String>,
    /// `"matched"`, `"baseline_only"`, or `"candidate_only"`.
    pub status: String,
    pub pass: bool,
    pub fps: FloatDelta,
    pub avg_ms: FloatDelta,
    pub p50_ms: FloatDelta,
    pub p90_ms: FloatDelta,
    pub p99_ms: FloatDelta,
    pub max_ms: FloatDelta,
    pub tags: IntDelta,
    pub heap_bytes: IntDelta,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub regressions: Vec<String>,
}

/// Full comparison report between two verified proof bundles.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProofDiffReport {
    pub format: String,
    pub version: u32,
    pub pass: bool,
    pub baseline_dir: PathBuf,
    pub candidate_dir: PathBuf,
    pub baseline_verified: bool,
    pub candidate_verified: bool,
    pub baseline_pass: bool,
    pub candidate_pass: bool,
    pub baseline_resets: u64,
    pub candidate_resets: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub baseline_manifest_sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub candidate_manifest_sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_fps_drop_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_p99_growth_pct: Option<f64>,
    pub matched_count: usize,
    pub baseline_only_count: usize,
    pub candidate_only_count: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub regressions: Vec<String>,
    pub rows: Vec<ProofDiffRow>,
}

fn round2(v: f64) -> f64 {
    let r = (v * 100.0).round() / 100.0;
    if r == 0.0 { 0.0 } else { r }
}

fn float_delta(baseline: Option<f64>, candidate: Option<f64>) -> FloatDelta {
    let (delta, delta_pct) = match (baseline, candidate) {
        (Some(b), Some(c)) => {
            let d = round2(c - b);
            let pct = if b > 0.0 {
                Some(round2(((c - b) / b) * 100.0))
            } else {
                None
            };
            (Some(d), pct)
        }
        _ => (None, None),
    };
    FloatDelta {
        baseline: baseline.map(round2),
        candidate: candidate.map(round2),
        delta,
        delta_pct,
    }
}

fn int_delta(baseline: Option<i64>, candidate: Option<i64>) -> IntDelta {
    let delta = match (baseline, candidate) {
        (Some(b), Some(c)) => Some(c.saturating_sub(b)),
        _ => None,
    };
    IntDelta {
        baseline,
        candidate,
        delta,
    }
}

fn device_match_key(row: &BenchTableRow) -> String {
    let trimmed = row.serial.trim();
    if !trimmed.is_empty() && trimmed != "-" {
        format!("serial:{}", trimmed.to_ascii_lowercase())
    } else {
        format!("port:{}", row.port.trim())
    }
}

fn load_verified_bench_table(bundle_dir: &Path) -> Result<BenchTableReport, EspError> {
    let path = bundle_dir.join(BENCH_TABLE_JSON_FILE);
    let raw = std::fs::read_to_string(&path)
        .map_err(|err| EspError::Io(format!("reading {}: {err}", path.display())))?;
    serde_json::from_str(&raw)
        .map_err(|err| EspError::Manifest(format!("invalid {BENCH_TABLE_JSON_FILE} JSON: {err}")))
}

fn validate_non_negative_pct(value: Option<f64>, label: &str) -> Result<(), EspError> {
    if let Some(v) = value
        && (!v.is_finite() || v < 0.0)
    {
        return Err(EspError::InvalidArg(format!(
            "{label} must be a finite non-negative number"
        )));
    }
    Ok(())
}

/// Fail-closed verifies BOTH proof bundles' SHA-256s first, matches devices/ports across
/// baseline vs candidate, computes per-device FPS / AVG / P50 / P90 / P99 / MAX / Tags / Heap
/// deltas (strictly omitting `min`), and flags regressions exceeding optional caps.
pub fn diff_proof_bundles(
    baseline_dir: &Path,
    candidate_dir: &Path,
    config: &ProofDiffConfig,
) -> Result<ProofDiffReport, EspError> {
    validate_non_negative_pct(config.max_fps_drop_pct, "max_fps_drop_pct")?;
    validate_non_negative_pct(config.max_p99_growth_pct, "max_p99_growth_pct")?;

    // Fail-closed SHA-256 + symlink + traversal verification on BOTH bundles BEFORE diffing.
    let baseline_summary = verify_proof_bundle(baseline_dir)?;
    let candidate_summary = verify_proof_bundle(candidate_dir)?;

    let baseline_bench = load_verified_bench_table(baseline_dir)?;
    let candidate_bench = load_verified_bench_table(candidate_dir)?;

    let mut keyed: BTreeMap<String, (Option<BenchTableRow>, Option<BenchTableRow>)> =
        BTreeMap::new();
    for row in baseline_bench.rows {
        let key = device_match_key(&row);
        keyed.entry(key).or_insert((None, None)).0 = Some(row);
    }
    for row in candidate_bench.rows {
        let key = device_match_key(&row);
        keyed.entry(key).or_insert((None, None)).1 = Some(row);
    }

    let mut top_regressions = Vec::new();
    if !candidate_summary.pass {
        top_regressions.push("candidate proof bundle verdict is FAIL".into());
    }

    let mut rows = Vec::with_capacity(keyed.len());
    let mut matched_count = 0usize;
    let mut baseline_only_count = 0usize;
    let mut candidate_only_count = 0usize;

    for (_key, (base_opt, cand_opt)) in keyed {
        let status = match (&base_opt, &cand_opt) {
            (Some(_), Some(_)) => {
                matched_count += 1;
                "matched"
            }
            (Some(_), None) => {
                baseline_only_count += 1;
                "baseline_only"
            }
            (None, Some(_)) => {
                candidate_only_count += 1;
                "candidate_only"
            }
            (None, None) => continue,
        }
        .to_owned();

        let serial = cand_opt
            .as_ref()
            .or(base_opt.as_ref())
            .map(|r| r.serial.clone())
            .unwrap_or_default();
        let bound_image = cand_opt
            .as_ref()
            .and_then(|r| r.bound_image.clone())
            .or_else(|| base_opt.as_ref().and_then(|r| r.bound_image.clone()));
        let baseline_port = base_opt.as_ref().map(|r| r.port.clone());
        let candidate_port = cand_opt.as_ref().map(|r| r.port.clone());

        let base_fps = base_opt.as_ref().and_then(|r| r.fps_avg);
        let cand_fps = cand_opt.as_ref().and_then(|r| r.fps_avg);
        let base_p99 = base_opt.as_ref().and_then(|r| r.p99_ms);
        let cand_p99 = cand_opt.as_ref().and_then(|r| r.p99_ms);

        let base_tags = base_opt
            .as_ref()
            .and_then(|r| r.tags_latest.or(r.tags_max))
            .map(i64::from);
        let cand_tags = cand_opt
            .as_ref()
            .and_then(|r| r.tags_latest.or(r.tags_max))
            .map(i64::from);
        let base_heap = base_opt
            .as_ref()
            .and_then(|r| r.heap_bytes)
            .and_then(|v| i64::try_from(v).ok());
        let cand_heap = cand_opt
            .as_ref()
            .and_then(|r| r.heap_bytes)
            .and_then(|v| i64::try_from(v).ok());

        let mut row_regressions = Vec::new();
        if status == "matched" {
            if let Some(cap) = config.max_fps_drop_pct {
                match (base_fps, cand_fps) {
                    (Some(b), Some(c)) if b > 0.0 && c < b => {
                        let drop_pct = ((b - c) / b) * 100.0;
                        if drop_pct > cap + 1e-9 {
                            row_regressions.push(format!(
                                "board {serial}: fps_avg dropped by {drop_pct:.2}% ({b:.2} -> {c:.2}, exceeds max_fps_drop_pct {cap:.2}%)"
                            ));
                        }
                    }
                    (Some(b), None) if b > 0.0 => {
                        row_regressions.push(format!(
                            "board {serial}: fps_avg telemetry absent in candidate (baseline {b:.2}, max_fps_drop_pct {cap:.2}%)"
                        ));
                    }
                    _ => {}
                }
            }

            if let Some(cap) = config.max_p99_growth_pct {
                match (base_p99, cand_p99) {
                    (Some(b), Some(c)) if b > 0.0 && c > b => {
                        let growth_pct = ((c - b) / b) * 100.0;
                        if growth_pct > cap + 1e-9 {
                            row_regressions.push(format!(
                                "board {serial}: p99_ms grew by {growth_pct:.2}% ({b:.2}ms -> {c:.2}ms, exceeds max_p99_growth_pct {cap:.2}%)"
                            ));
                        }
                    }
                    (Some(b), Some(c)) if b == 0.0 && c > 0.0 => {
                        row_regressions.push(format!(
                            "board {serial}: p99_ms grew from 0.00ms to {c:.2}ms (exceeds max_p99_growth_pct {cap:.2}%)"
                        ));
                    }
                    (Some(b), None) => {
                        row_regressions.push(format!(
                            "board {serial}: p99_ms telemetry absent in candidate (baseline {b:.2}ms, max_p99_growth_pct {cap:.2}%)"
                        ));
                    }
                    _ => {}
                }
            }
        }

        let row_pass = row_regressions.is_empty();
        rows.push(ProofDiffRow {
            serial,
            bound_image,
            baseline_port,
            candidate_port,
            status,
            pass: row_pass,
            fps: float_delta(base_fps, cand_fps),
            avg_ms: float_delta(
                base_opt.as_ref().and_then(|r| r.avg_ms),
                cand_opt.as_ref().and_then(|r| r.avg_ms),
            ),
            p50_ms: float_delta(
                base_opt.as_ref().and_then(|r| r.p50_ms),
                cand_opt.as_ref().and_then(|r| r.p50_ms),
            ),
            p90_ms: float_delta(
                base_opt.as_ref().and_then(|r| r.p90_ms),
                cand_opt.as_ref().and_then(|r| r.p90_ms),
            ),
            p99_ms: float_delta(base_p99, cand_p99),
            max_ms: float_delta(
                base_opt.as_ref().and_then(|r| r.max_ms),
                cand_opt.as_ref().and_then(|r| r.max_ms),
            ),
            tags: int_delta(base_tags, cand_tags),
            heap_bytes: int_delta(base_heap, cand_heap),
            regressions: row_regressions,
        });
    }

    let pass = top_regressions.is_empty() && rows.iter().all(|r| r.pass);

    Ok(ProofDiffReport {
        format: PROOF_DIFF_FORMAT.into(),
        version: PROOF_DIFF_VERSION,
        pass,
        baseline_dir: baseline_dir.to_path_buf(),
        candidate_dir: candidate_dir.to_path_buf(),
        baseline_verified: true,
        candidate_verified: true,
        baseline_pass: baseline_summary.pass,
        candidate_pass: candidate_summary.pass,
        baseline_resets: baseline_summary.total_resets,
        candidate_resets: candidate_summary.total_resets,
        baseline_manifest_sha256: baseline_summary.manifest_sha256,
        candidate_manifest_sha256: candidate_summary.manifest_sha256,
        max_fps_drop_pct: config.max_fps_drop_pct,
        max_p99_growth_pct: config.max_p99_growth_pct,
        matched_count,
        baseline_only_count,
        candidate_only_count,
        regressions: top_regressions,
        rows,
    })
}

fn fmt_signed_f64(v: f64) -> String {
    if v >= 0.0 {
        format!("+{v:.2}")
    } else {
        format!("{v:.2}")
    }
}

fn fmt_signed_pct(v: f64) -> String {
    if v >= 0.0 {
        format!("+{v:.1}%")
    } else {
        format!("{v:.1}%")
    }
}

fn fmt_float_delta(d: &FloatDelta) -> String {
    match (d.baseline, d.candidate, d.delta, d.delta_pct) {
        (Some(b), Some(c), Some(delta), Some(pct)) => {
            format!(
                "{b:.2} -> {c:.2} ({}, {})",
                fmt_signed_f64(delta),
                fmt_signed_pct(pct)
            )
        }
        (Some(b), Some(c), Some(delta), None) => {
            format!("{b:.2} -> {c:.2} ({})", fmt_signed_f64(delta))
        }
        (Some(b), None, _, _) => format!("{b:.2} -> -"),
        (None, Some(c), _, _) => format!("- -> {c:.2}"),
        _ => "-".into(),
    }
}

fn fmt_int_delta(d: &IntDelta) -> String {
    match (d.baseline, d.candidate, d.delta) {
        (Some(b), Some(c), Some(delta)) => {
            let sign = if delta >= 0 { "+" } else { "" };
            format!("{b} -> {c} ({sign}{delta})")
        }
        (Some(b), None, _) => format!("{b} -> -"),
        (None, Some(c), _) => format!("- -> {c}"),
        _ => "-".into(),
    }
}

fn fmt_bytes_abs(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1}MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.1}KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes}B")
    }
}

fn fmt_heap_delta(d: &IntDelta) -> String {
    match (d.baseline, d.candidate, d.delta) {
        (Some(b), Some(c), Some(delta)) => {
            let b_str = fmt_bytes_abs(b.unsigned_abs());
            let c_str = fmt_bytes_abs(c.unsigned_abs());
            let sign = if delta >= 0 { "+" } else { "-" };
            let d_str = fmt_bytes_abs(delta.unsigned_abs());
            format!("{b_str} -> {c_str} ({sign}{d_str})")
        }
        (Some(b), None, _) => format!("{} -> -", fmt_bytes_abs(b.unsigned_abs())),
        (None, Some(c), _) => format!("- -> {}", fmt_bytes_abs(c.unsigned_abs())),
        _ => "-".into(),
    }
}

fn fmt_port_cell(base: Option<&str>, cand: Option<&str>) -> String {
    match (base, cand) {
        (Some(b), Some(c)) if b == c => b.to_owned(),
        (Some(b), Some(c)) => format!("{b} -> {c}"),
        (Some(b), None) => format!("{b} -> -"),
        (None, Some(c)) => format!("- -> {c}"),
        (None, None) => "-".into(),
    }
}

const DIFF_HEADERS: [&str; 12] = [
    "Board / Serial",
    "Port",
    "Status",
    "FPS",
    "AVG (ms)",
    "P50 (ms)",
    "P90 (ms)",
    "P99 (ms)",
    "MAX (ms)",
    "Tags",
    "Heap",
    "Verdict",
];

/// Renders [`ProofDiffReport`] as Markdown or pretty JSON (strictly omitting `min`).
pub fn render_proof_diff(
    report: &ProofDiffReport,
    format: ProofDiffFormat,
) -> Result<String, EspError> {
    match format {
        ProofDiffFormat::Json => serde_json::to_string_pretty(report)
            .map_err(|err| EspError::Io(format!("serializing proof-diff JSON: {err}"))),
        ProofDiffFormat::Markdown => {
            let mut out = String::new();
            out.push_str("| ");
            out.push_str(&DIFF_HEADERS.join(" | "));
            out.push_str(" |\n| --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |\n");
            for row in &report.rows {
                let label = match &row.bound_image {
                    Some(img) => format!("{img} ({})", row.serial),
                    None => row.serial.clone(),
                };
                let cells = [
                    label,
                    fmt_port_cell(row.baseline_port.as_deref(), row.candidate_port.as_deref()),
                    row.status.clone(),
                    fmt_float_delta(&row.fps),
                    fmt_float_delta(&row.avg_ms),
                    fmt_float_delta(&row.p50_ms),
                    fmt_float_delta(&row.p90_ms),
                    fmt_float_delta(&row.p99_ms),
                    fmt_float_delta(&row.max_ms),
                    fmt_int_delta(&row.tags),
                    fmt_heap_delta(&row.heap_bytes),
                    if row.pass {
                        "PASS".into()
                    } else {
                        "REGRESSION".into()
                    },
                ];
                out.push_str("| ");
                out.push_str(&cells.join(" | "));
                out.push_str(" |\n");
            }
            let all_regressions: Vec<&str> = report
                .regressions
                .iter()
                .map(String::as_str)
                .chain(
                    report
                        .rows
                        .iter()
                        .flat_map(|r| r.regressions.iter().map(String::as_str)),
                )
                .collect();
            if !all_regressions.is_empty() {
                out.push_str("\nRegressions:\n");
                for msg in all_regressions {
                    out.push_str("- ");
                    out.push_str(msg);
                    out.push('\n');
                }
            }
            Ok(out)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capture::CaptureRecord;
    use crate::fleet_ops::{
        FLEET_CAPTURE_SUMMARY_FILE, FleetCaptureBoardSummary, FleetCaptureSummary,
        sanitize_serial_stem,
    };
    use crate::proof::{BENCH_TABLE_MD_FILE, ProofBundleConfig, build_proof_bundle};

    fn make_bundle(
        root: &Path,
        name: &str,
        boards: &[(&str, Option<&str>, &str, &[&str])],
        cfg: &ProofBundleConfig,
    ) -> PathBuf {
        let cap_dir = root.join(format!("cap-{name}"));
        std::fs::create_dir_all(&cap_dir).unwrap();
        let mut board_summaries = Vec::new();
        let mut total_lines = 0u64;
        for (serial, bound_image, port, lines) in boards {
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
            std::fs::write(cap_dir.join(&filename), raw).unwrap();
            total_lines += lines.len() as u64;
            board_summaries.push(FleetCaptureBoardSummary {
                serial: (*serial).into(),
                bound_image: bound_image.map(str::to_owned),
                port: (*port).into(),
                path: filename,
                lines: lines.len() as u64,
                reconnects: 0,
                duration_ms: 10_000,
                ok: true,
                error: None,
            });
        }
        let summary = FleetCaptureSummary {
            out_dir: cap_dir.clone(),
            boards: board_summaries,
            total_lines,
            total_reconnects: 0,
            ok: true,
        };
        std::fs::write(
            cap_dir.join(FLEET_CAPTURE_SUMMARY_FILE),
            serde_json::to_string_pretty(&summary).unwrap(),
        )
        .unwrap();
        let out_dir = root.join(format!("bundle-{name}"));
        build_proof_bundle(&cap_dir, &out_dir, cfg).unwrap();
        out_dir
    }

    #[test]
    fn diffs_verified_bundles_computes_deltas_omitting_min_and_flags_regressions() {
        let dir = tempfile::tempdir().unwrap();
        let baseline = make_bundle(
            dir.path(),
            "base",
            &[
                (
                    "AA:BB:CC:00:00:01",
                    Some("img-a"),
                    "/dev/ttyACM2",
                    &[
                        "dash: f=60 fps=50.0 min=2.0ms avg=20.0ms p50=15.0ms p90=28.0ms p99=30.0ms max=32.0ms tags=2 heap=32768B",
                    ],
                ),
                (
                    "AA:BB:CC:00:00:02",
                    Some("img-b"),
                    "/dev/ttyACM3",
                    &[
                        "dash: f=60 fps=25.0 avg=40.0ms p50=38.0ms p90=44.0ms p99=46.0ms max=48.0ms tags=1 heap=24576B",
                    ],
                ),
            ],
            &ProofBundleConfig::default(),
        );

        // Candidate: board 1 re-enumerated on ttyACM7 with slight improvement; board 2 improved;
        // plus a new board 3 (`candidate_only`).
        let candidate_ok = make_bundle(
            dir.path(),
            "cand-ok",
            &[
                (
                    "AA:BB:CC:00:00:01",
                    Some("img-a"),
                    "/dev/ttyACM7",
                    &[
                        "dash: f=60 fps=52.5 min=1.5ms avg=19.0ms p50=14.0ms p90=27.0ms p99=29.0ms max=31.0ms tags=3 heap=34816B",
                    ],
                ),
                (
                    "AA:BB:CC:00:00:02",
                    Some("img-b"),
                    "/dev/ttyACM3",
                    &[
                        "dash: f=60 fps=24.5 avg=41.0ms p50=39.0ms p90=45.0ms p99=47.0ms max=49.0ms tags=1 heap=24576B",
                    ],
                ),
                (
                    "AA:BB:CC:00:00:03",
                    None,
                    "/dev/ttyACM8",
                    &["dash: f=60 fps=30.0 avg=33.0ms p50=32.0ms p90=34.0ms p99=35.0ms max=36.0ms"],
                ),
            ],
            &ProofBundleConfig::default(),
        );

        let cfg = ProofDiffConfig {
            max_fps_drop_pct: Some(5.0),
            max_p99_growth_pct: Some(5.0),
        };
        let report = diff_proof_bundles(&baseline, &candidate_ok, &cfg).unwrap();
        assert!(report.pass, "{report:?}");
        assert_eq!(report.format, PROOF_DIFF_FORMAT);
        assert_eq!(report.version, PROOF_DIFF_VERSION);
        assert!(report.baseline_verified && report.candidate_verified);
        assert_eq!(report.matched_count, 2);
        assert_eq!(report.baseline_only_count, 0);
        assert_eq!(report.candidate_only_count, 1);

        let r0 = &report.rows[0];
        assert_eq!(r0.status, "matched");
        assert_eq!(r0.baseline_port.as_deref(), Some("/dev/ttyACM2"));
        assert_eq!(r0.candidate_port.as_deref(), Some("/dev/ttyACM7"));
        assert_eq!(r0.fps.delta, Some(2.5));
        assert_eq!(r0.fps.delta_pct, Some(5.0));
        assert_eq!(r0.avg_ms.delta, Some(-1.0));
        assert_eq!(r0.p99_ms.delta, Some(-1.0));
        assert_eq!(r0.tags.delta, Some(1));
        assert_eq!(r0.heap_bytes.delta, Some(2048));

        let md = render_proof_diff(&report, ProofDiffFormat::Markdown).unwrap();
        assert!(md.contains("| Board / Serial |"));
        assert!(md.contains("/dev/ttyACM2 -> /dev/ttyACM7"));
        assert!(md.contains("32.0KB -> 34.0KB (+2.0KB)"));
        assert!(!md.to_ascii_lowercase().contains("min"), "{md}");

        let json_str = render_proof_diff(&report, ProofDiffFormat::Json).unwrap();
        assert!(!json_str.contains("\"min"), "{json_str}");

        // Candidate with FPS drop (-20%) and P99 growth (+50%) triggers BOTH regression caps.
        let candidate_reg = make_bundle(
            dir.path(),
            "cand-reg",
            &[(
                "AA:BB:CC:00:00:01",
                Some("img-a"),
                "/dev/ttyACM2",
                &[
                    "dash: f=60 fps=40.0 avg=25.0ms p50=20.0ms p90=38.0ms p99=45.0ms max=48.0ms tags=2 heap=30720B",
                ],
            )],
            &ProofBundleConfig::default(),
        );
        let reg = diff_proof_bundles(&baseline, &candidate_reg, &cfg).unwrap();
        assert!(!reg.pass);
        assert_eq!(reg.matched_count, 1);
        assert_eq!(reg.baseline_only_count, 1);
        let r0_reg = &reg.rows[0];
        assert!(!r0_reg.pass);
        let joined = r0_reg.regressions.join(" | ");
        assert!(joined.contains("max_fps_drop_pct"), "{joined}");
        assert!(joined.contains("max_p99_growth_pct"), "{joined}");
        let reg_md = render_proof_diff(&reg, ProofDiffFormat::Markdown).unwrap();
        assert!(reg_md.contains("REGRESSION"), "{reg_md}");
        assert!(!reg_md.to_ascii_lowercase().contains("min"), "{reg_md}");
    }

    #[test]
    fn diff_proof_bundles_refuses_tampered_or_symlinked_bundles_fail_closed() {
        let dir = tempfile::tempdir().unwrap();
        let base = make_bundle(
            dir.path(),
            "base",
            &[(
                "AA:BB:CC:00:00:01",
                None,
                "/dev/ttyACM2",
                &["dash: f=60 fps=50.0 avg=20.0ms p50=15.0ms p90=28.0ms p99=30.0ms max=32.0ms"],
            )],
            &ProofBundleConfig::default(),
        );
        let cand = make_bundle(
            dir.path(),
            "cand",
            &[(
                "AA:BB:CC:00:00:01",
                None,
                "/dev/ttyACM2",
                &["dash: f=60 fps=50.0 avg=20.0ms p50=15.0ms p90=28.0ms p99=30.0ms max=32.0ms"],
            )],
            &ProofBundleConfig::default(),
        );

        assert!(diff_proof_bundles(&base, &cand, &ProofDiffConfig::default()).is_ok());

        // Tamper 1 byte in candidate -> diff refuses fail-closed!
        let md = cand.join(BENCH_TABLE_MD_FILE);
        let orig = std::fs::read_to_string(&md).unwrap();
        std::fs::write(&md, format!("{orig}x")).unwrap();
        let err = diff_proof_bundles(&base, &cand, &ProofDiffConfig::default()).unwrap_err();
        assert!(
            err.to_string().contains("mismatch"),
            "expected checksum/size mismatch, got: {err}"
        );
        std::fs::write(&md, orig).unwrap();

        // Parent traversal refused fail-closed.
        assert!(
            diff_proof_bundles(
                &dir.path().join("../escape"),
                &cand,
                &ProofDiffConfig::default()
            )
            .is_err()
        );
    }
}
