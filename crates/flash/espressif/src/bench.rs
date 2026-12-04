//! Cross-board benchmark & telemetry table builder over a `fleet-capture` directory.
//!
//! Reads `fleet-capture-summary.json` and every referenced `<serial>.jsonl` fail-closed (rejecting
//! symlinks and path traversal), parses both `BENCH` rows and live heartbeat/dashboard telemetry
//! lines (`fps=`, `<N>FPS`, `avg=`, `p50=`, `p90=`, `p99=`, `max=`, `tags=`, `heap=` /
//! `free_heap=` / `heap_bytes=`), and renders Markdown, ASCII, or Gaia fleet-bench-compatible
//! JSON tables.
//!
//! Strictly omits `min` latency everywhere (struct, JSON, Markdown, and ASCII).

use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::EspError;
use crate::capture::CaptureRecord;
use crate::fleet_ops::{FLEET_CAPTURE_SUMMARY_FILE, FleetCaptureSummary};

/// Schema identifier for serialized [`BenchTableReport`] JSON output.
pub const BENCH_TABLE_FORMAT: &str = "atlas.esp-bench-table";
/// Schema version for [`BenchTableReport`].
pub const BENCH_TABLE_VERSION: u32 = 1;

/// Output rendering format for [`render_bench_table`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BenchTableFormat {
    Markdown,
    Json,
    Ascii,
}

impl BenchTableFormat {
    /// Parses `md` / `markdown`, `json`, or `ascii` (case-insensitive).
    pub fn parse(raw: &str) -> Result<Self, EspError> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "md" | "markdown" => Ok(Self::Markdown),
            "json" => Ok(Self::Json),
            "ascii" | "text" => Ok(Self::Ascii),
            other => Err(EspError::InvalidArg(format!(
                "unknown bench-table format {other:?}; expected md, json, or ascii"
            ))),
        }
    }
}

/// One board's aggregated benchmark & live telemetry row inside [`BenchTableReport`].
///
/// Strictly omits `min` latency: only FPS, AVG/P50/P90/P99/MAX latency (normalized to ms),
/// detected tags, and heap bytes are reported.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BenchTableRow {
    pub serial: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bound_image: Option<String>,
    pub port: String,
    /// `"bench"`, `"heartbeat"`, `"mixed"`, or `"none"`.
    pub source: String,
    pub bench_samples: u64,
    pub heartbeat_samples: u64,
    pub lines: u64,
    pub duration_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fps_avg: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fps_latest: Option<f64>,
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
    pub tags_max: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heap_bytes: Option<u64>,
}

/// Cross-board benchmark & telemetry scorecard over a `fleet-capture` directory.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BenchTableReport {
    pub format: String,
    pub version: u32,
    pub capture_dir: PathBuf,
    pub board_count: usize,
    pub total_lines: u64,
    pub rows: Vec<BenchTableRow>,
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

#[derive(Default)]
struct ParsedLine {
    is_bench: bool,
    fps: Option<f64>,
    avg_ms: Option<f64>,
    p50_ms: Option<f64>,
    p90_ms: Option<f64>,
    p99_ms: Option<f64>,
    max_ms: Option<f64>,
    tags: Option<u32>,
    heap_bytes: Option<u64>,
}

impl ParsedLine {
    fn has_metrics(&self) -> bool {
        self.fps.is_some()
            || self.avg_ms.is_some()
            || self.p50_ms.is_some()
            || self.p90_ms.is_some()
            || self.p99_ms.is_some()
            || self.max_ms.is_some()
            || self.tags.is_some()
            || self.heap_bytes.is_some()
    }
}

fn is_bench_line(line: &str) -> bool {
    let trimmed = line.trim_start();
    let upper = trimmed.to_ascii_uppercase();
    upper.starts_with("BENCH ")
        || upper.starts_with("BENCH:")
        || upper.starts_with("BENCH|")
        || upper.starts_with("BENCH\t")
        || upper.starts_with("[BENCH]")
        || upper.contains(" BENCH:")
        || upper.contains(" BENCH ")
}

fn parse_line(line: &str) -> ParsedLine {
    let mut out = ParsedLine {
        is_bench: is_bench_line(line),
        ..ParsedLine::default()
    };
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
            match k.to_ascii_lowercase().as_str() {
                "fps" => {
                    if let Ok(fps) = v.parse::<f64>()
                        && fps.is_finite()
                        && fps >= 0.0
                    {
                        out.fps = Some(fps);
                    }
                }
                "avg" => {
                    if let Some(ms) = parse_duration_ms(v) {
                        out.avg_ms = Some(ms);
                    }
                }
                "p50" => {
                    if let Some(ms) = parse_duration_ms(v) {
                        out.p50_ms = Some(ms);
                    }
                }
                "p90" => {
                    if let Some(ms) = parse_duration_ms(v) {
                        out.p90_ms = Some(ms);
                    }
                }
                "p99" => {
                    if let Some(ms) = parse_duration_ms(v) {
                        out.p99_ms = Some(ms);
                    }
                }
                "max" => {
                    if let Some(ms) = parse_duration_ms(v) {
                        out.max_ms = Some(ms);
                    }
                }
                "tags" => {
                    if let Ok(n) = v.parse::<u32>() {
                        out.tags = Some(n);
                    }
                }
                "heap" | "free_heap" | "heap_free" | "heap_bytes" => {
                    if let Some(bytes) = parse_bytes(v) {
                        out.heap_bytes = Some(bytes);
                    }
                }
                // Strictly ignore `min` and unrelated key=value telemetry tokens.
                _ => {}
            }
        } else {
            let lower = tok.to_ascii_lowercase();
            if lower == "fps" {
                if let Some(fps) = prev_num {
                    out.fps = Some(fps);
                }
                prev_num = None;
            } else if let Some(num) = lower.strip_suffix("fps")
                && let Ok(fps) = num.parse::<f64>()
                && fps.is_finite()
                && fps >= 0.0
            {
                out.fps = Some(fps);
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
    out
}

#[derive(Default)]
struct MetricBucket {
    samples: u64,
    fps: Vec<f64>,
    avg: Vec<f64>,
    p50: Vec<f64>,
    p90: Vec<f64>,
    p99: Vec<f64>,
    max: Vec<f64>,
    tags_latest: Option<u32>,
    tags_max: Option<u32>,
    heap_latest: Option<u64>,
}

impl MetricBucket {
    fn push(&mut self, p: &ParsedLine) {
        self.samples += 1;
        if let Some(v) = p.fps {
            self.fps.push(v);
        }
        if let Some(v) = p.avg_ms {
            self.avg.push(v);
        }
        if let Some(v) = p.p50_ms {
            self.p50.push(v);
        }
        if let Some(v) = p.p90_ms {
            self.p90.push(v);
        }
        if let Some(v) = p.p99_ms {
            self.p99.push(v);
        }
        if let Some(v) = p.max_ms {
            self.max.push(v);
        }
        if let Some(t) = p.tags {
            self.tags_latest = Some(t);
            self.tags_max = Some(self.tags_max.map_or(t, |cur| cur.max(t)));
        }
        if let Some(h) = p.heap_bytes {
            self.heap_latest = Some(h);
        }
    }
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

fn enforce_monotonic_percentiles(
    p50: Option<f64>,
    p90: Option<f64>,
    p99: Option<f64>,
    max: Option<f64>,
) -> (Option<f64>, Option<f64>, Option<f64>, Option<f64>) {
    let p90 = match (p90, p50) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (a, _) => a,
    };
    let p99 = match (p99, p90.or(p50)) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (a, _) => a,
    };
    let max = match (max, p99.or(p90).or(p50)) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (a, _) => a,
    };
    (p50, p90, p99, max)
}

/// Builds a cross-board [`BenchTableReport`] from a `fleet-capture` directory.
///
/// Prefers `BENCH` rows for latency/FPS when present on a board, falling back to live heartbeat
/// telemetry lines (and supplementing missing tags/heap from heartbeats if needed).
pub fn build_bench_table(capture_dir: &Path) -> Result<BenchTableReport, EspError> {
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

    let mut rows = Vec::with_capacity(summary.boards.len());
    let mut total_lines = 0u64;

    for board in &summary.boards {
        let rel = validate_single_jsonl_filename(&board.path)?;
        let file_path = capture_dir.join(&rel);
        check_regular_non_symlink(&file_path, &board.path)?;
        let raw_jsonl = std::fs::read_to_string(&file_path)
            .map_err(|err| EspError::Io(format!("reading {}: {err}", file_path.display())))?;

        let mut bench_bucket = MetricBucket::default();
        let mut hb_bucket = MetricBucket::default();
        let mut line_count = 0u64;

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
            let parsed = parse_line(&rec.line);
            if !parsed.has_metrics() {
                continue;
            }
            if parsed.is_bench {
                bench_bucket.push(&parsed);
            } else {
                hb_bucket.push(&parsed);
            }
        }
        total_lines += line_count;

        let source = match (bench_bucket.samples > 0, hb_bucket.samples > 0) {
            (true, true) => "mixed",
            (true, false) => "bench",
            (false, true) => "heartbeat",
            (false, false) => "none",
        }
        .to_owned();

        let (primary, fallback) = if bench_bucket.samples > 0 {
            (&mut bench_bucket, &mut hb_bucket)
        } else {
            (&mut hb_bucket, &mut bench_bucket)
        };

        let fps_avg = mean(&primary.fps).or_else(|| mean(&fallback.fps));
        let fps_latest = primary
            .fps
            .last()
            .or_else(|| fallback.fps.last())
            .copied()
            .map(round2);
        let avg_ms = mean(&primary.avg).or_else(|| mean(&fallback.avg));
        let (p50_ms, p90_ms, p99_ms, max_ms) = enforce_monotonic_percentiles(
            percentile(&mut primary.p50, 0.50).or_else(|| percentile(&mut fallback.p50, 0.50)),
            percentile(&mut primary.p90, 0.90).or_else(|| percentile(&mut fallback.p90, 0.90)),
            max_val(&primary.p99).or_else(|| max_val(&fallback.p99)),
            max_val(&primary.max).or_else(|| max_val(&fallback.max)),
        );
        let tags_latest = primary.tags_latest.or(fallback.tags_latest);
        let tags_max = match (primary.tags_max, fallback.tags_max) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (a, b) => a.or(b),
        };
        let heap_bytes = primary.heap_latest.or(fallback.heap_latest);

        rows.push(BenchTableRow {
            serial: board.serial.clone(),
            bound_image: board.bound_image.clone(),
            port: board.port.clone(),
            source,
            bench_samples: bench_bucket.samples,
            heartbeat_samples: hb_bucket.samples,
            lines: line_count,
            duration_ms: board.duration_ms,
            fps_avg,
            fps_latest,
            avg_ms,
            p50_ms,
            p90_ms,
            p99_ms,
            max_ms,
            tags_latest,
            tags_max,
            heap_bytes,
        });
    }

    Ok(BenchTableReport {
        format: BENCH_TABLE_FORMAT.into(),
        version: BENCH_TABLE_VERSION,
        capture_dir: capture_dir.to_path_buf(),
        board_count: rows.len(),
        total_lines,
        rows,
    })
}

fn fmt_opt_f64(v: Option<f64>) -> String {
    v.map_or_else(|| "-".into(), |n| format!("{n:.2}"))
}

fn fmt_opt_tags(latest: Option<u32>, max: Option<u32>) -> String {
    match (latest, max) {
        (Some(l), Some(m)) if l != m => format!("{l} (max {m})"),
        (Some(l), _) => l.to_string(),
        (None, Some(m)) => m.to_string(),
        (None, None) => "-".into(),
    }
}

fn fmt_opt_heap(bytes: Option<u64>) -> String {
    match bytes {
        None => "-".into(),
        Some(b) if b >= 1024 * 1024 => format!("{:.1}MB", b as f64 / (1024.0 * 1024.0)),
        Some(b) if b >= 1024 => format!("{:.1}KB", b as f64 / 1024.0),
        Some(b) => format!("{b}B"),
    }
}

const HEADERS: [&str; 12] = [
    "Board / Serial",
    "Port",
    "Source",
    "Samples",
    "FPS",
    "AVG (ms)",
    "P50 (ms)",
    "P90 (ms)",
    "P99 (ms)",
    "MAX (ms)",
    "Tags",
    "Heap",
];

fn row_cells(row: &BenchTableRow) -> [String; 12] {
    let label = match &row.bound_image {
        Some(img) => format!("{img} ({})", row.serial),
        None => row.serial.clone(),
    };
    let samples = match (row.bench_samples, row.heartbeat_samples) {
        (b, 0) if b > 0 => format!("{b}b"),
        (0, h) if h > 0 => format!("{h}h"),
        (b, h) if b > 0 && h > 0 => format!("{b}b+{h}h"),
        _ => "0".into(),
    };
    [
        label,
        row.port.clone(),
        row.source.clone(),
        samples,
        fmt_opt_f64(row.fps_avg),
        fmt_opt_f64(row.avg_ms),
        fmt_opt_f64(row.p50_ms),
        fmt_opt_f64(row.p90_ms),
        fmt_opt_f64(row.p99_ms),
        fmt_opt_f64(row.max_ms),
        fmt_opt_tags(row.tags_latest, row.tags_max),
        fmt_opt_heap(row.heap_bytes),
    ]
}

/// Renders [`BenchTableReport`] in Markdown, ASCII, or pretty JSON.
pub fn render_bench_table(
    report: &BenchTableReport,
    format: BenchTableFormat,
) -> Result<String, EspError> {
    match format {
        BenchTableFormat::Json => serde_json::to_string_pretty(report)
            .map_err(|err| EspError::Io(format!("serializing bench table JSON: {err}"))),
        BenchTableFormat::Markdown => {
            let mut out = String::new();
            out.push_str("| ");
            out.push_str(&HEADERS.join(" | "));
            out.push_str(" |\n| --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |\n");
            for row in &report.rows {
                let cells = row_cells(row);
                out.push_str("| ");
                out.push_str(&cells.join(" | "));
                out.push_str(" |\n");
            }
            Ok(out)
        }
        BenchTableFormat::Ascii => {
            let rendered_rows: Vec<[String; 12]> = report.rows.iter().map(row_cells).collect();
            let mut widths: [usize; 12] = HEADERS.map(str::len);
            for cells in &rendered_rows {
                for (i, cell) in cells.iter().enumerate() {
                    if cell.len() > widths[i] {
                        widths[i] = cell.len();
                    }
                }
            }
            let sep = {
                let mut s = String::from("+");
                for w in widths {
                    s.push_str(&"-".repeat(w + 2));
                    s.push('+');
                }
                s.push('\n');
                s
            };
            let format_line = |cells: &[String; 12]| -> String {
                let mut s = String::from("|");
                for (i, cell) in cells.iter().enumerate() {
                    if i >= 3 {
                        s.push_str(&format!(" {:>width$} |", cell, width = widths[i]));
                    } else {
                        s.push_str(&format!(" {:<width$} |", cell, width = widths[i]));
                    }
                }
                s.push('\n');
                s
            };
            let header_cells: [String; 12] = HEADERS.map(str::to_owned);
            let mut out = String::new();
            out.push_str(&sep);
            out.push_str(&format_line(&header_cells));
            out.push_str(&sep);
            for cells in &rendered_rows {
                out.push_str(&format_line(cells));
            }
            out.push_str(&sep);
            Ok(out)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fleet_ops::FleetCaptureBoardSummary;

    fn write_fixture(boards: &[(&str, Option<&str>, &str, &[&str])]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let mut board_summaries = Vec::new();
        let mut total_lines = 0u64;
        for (serial, bound_image, port, lines) in boards {
            let stem = crate::fleet_ops::sanitize_serial_stem(serial);
            let filename = format!("{stem}.jsonl");
            let mut raw = String::new();
            for (idx, line) in lines.iter().enumerate() {
                let rec = CaptureRecord {
                    ts_ms: 1_000 + (idx as u64) * 500,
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
            board_summaries.push(FleetCaptureBoardSummary {
                serial: (*serial).into(),
                bound_image: bound_image.map(str::to_owned),
                port: (*port).into(),
                path: filename,
                lines: lines.len() as u64,
                reconnects: 0,
                duration_ms: 5_000,
                ok: true,
                error: None,
            });
        }
        let summary = FleetCaptureSummary {
            out_dir: dir.path().to_path_buf(),
            boards: board_summaries,
            total_lines,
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
    fn parses_bench_rows_and_live_heartbeats_strictly_omitting_min() {
        let dir = write_fixture(&[
            (
                "AA:BB:CC:00:00:01",
                Some("mcu-img-a"),
                "/dev/ttyACM2",
                &[
                    "BENCH: mode=steady fps=60.0 min=4.0ms avg=16500us p50=16000us p90=17200us p99=18100us max=19000us tags=3 heap=32768B",
                    "dash: f=60 fps=55.0 avg=18000us p50=15000us p90=20000us p99=21000us max=22000us tags=2 heap=32768B",
                ],
            ),
            (
                "AA:BB:CC:00:00:02",
                None,
                "/dev/ttyACM5",
                &[
                    "heartbeat: f=100 fps=24.9 min=8.0ms avg=37.4ms p50=30ms p90=58ms p99=58ms max=58.1ms tags=2 heap=24188B",
                    "LIVE f=160 25.1FPS MIN=7.0ms AVG=36.6ms P50=29.0ms P90=56.0ms P99=57.0ms MAX=57.5ms tags=4 heap=24K",
                ],
            ),
        ]);

        let report = build_bench_table(dir.path()).unwrap();
        assert_eq!(report.format, BENCH_TABLE_FORMAT);
        assert_eq!(report.version, BENCH_TABLE_VERSION);
        assert_eq!(report.board_count, 2);
        assert_eq!(report.total_lines, 4);

        // Board 1 has BENCH + heartbeat -> source="mixed", primary metrics from BENCH.
        let r0 = &report.rows[0];
        assert_eq!(r0.source, "mixed");
        assert_eq!(r0.bench_samples, 1);
        assert_eq!(r0.heartbeat_samples, 1);
        assert_eq!(r0.fps_avg, Some(60.0));
        assert_eq!(r0.avg_ms, Some(16.5));
        assert_eq!(r0.p50_ms, Some(16.0));
        assert_eq!(r0.p90_ms, Some(17.2));
        assert_eq!(r0.p99_ms, Some(18.1));
        assert_eq!(r0.max_ms, Some(19.0));
        assert_eq!(r0.tags_latest, Some(3));
        assert_eq!(r0.heap_bytes, Some(32_768));

        // Board 2 has only heartbeats -> source="heartbeat", normalized across formats.
        let r1 = &report.rows[1];
        assert_eq!(r1.source, "heartbeat");
        assert_eq!(r1.fps_avg, Some(25.0));
        assert_eq!(r1.avg_ms, Some(37.0));
        assert_eq!(r1.p99_ms, Some(58.0));
        assert_eq!(r1.max_ms, Some(58.1));
        assert_eq!(r1.tags_latest, Some(4));
        assert_eq!(r1.tags_max, Some(4));
        assert_eq!(r1.heap_bytes, Some(24 * 1024));

        // Render Markdown, ASCII, and JSON; verify strict omission of `min`.
        let md = render_bench_table(&report, BenchTableFormat::Markdown).unwrap();
        assert!(md.contains("| Board / Serial |"));
        assert!(md.contains("mcu-img-a (AA:BB:CC:00:00:01)"));
        assert!(md.contains("32.0KB"));
        assert!(!md.to_ascii_lowercase().contains("min"));

        let ascii = render_bench_table(&report, BenchTableFormat::Ascii).unwrap();
        assert!(ascii.contains("+---"));
        assert!(ascii.contains("AVG (ms)"));
        assert!(!ascii.to_ascii_lowercase().contains("min"));

        let json_str = render_bench_table(&report, BenchTableFormat::Json).unwrap();
        assert!(!json_str.contains("\"min"));
    }

    #[test]
    fn parses_space_separated_fps_and_enforces_monotonic_percentiles() {
        let dir = write_fixture(&[
            (
                "CC:68:C7:15:57:30",
                None,
                "/dev/ttyACM4",
                &[
                    "LIVE f=13980 44.4 FPS AVG=22.3ms P50=17.4ms P90=41.6ms P99=41.6ms MAX=41.6ms heap=56924B tags=2",
                    "LIVE f=14040 45.2 FPS AVG=22.1ms P50=17.4ms P90=34.8ms P99=41.6ms MAX=41.6ms heap=56924B tags=2",
                ],
            ),
            (
                "9C:CC:01:D7:D8:B4",
                None,
                "/dev/ttyACM5",
                &[
                    "heartbeat: f=8400 fps=24.8 avg=37.7ms p50=30ms p90=59ms p99=59ms max=58.5ms tags=2 heap=56940B",
                ],
            ),
        ]);
        let report = build_bench_table(dir.path()).unwrap();
        assert_eq!(report.rows[0].fps_avg, Some(44.8));
        assert_eq!(report.rows[0].fps_latest, Some(45.2));
        // Bucketed p99=59ms vs exact max=58.5ms -> monotonic MAX >= P99 >= P90 >= P50!
        assert_eq!(report.rows[1].p50_ms, Some(30.0));
        assert_eq!(report.rows[1].p90_ms, Some(59.0));
        assert_eq!(report.rows[1].p99_ms, Some(59.0));
        assert_eq!(report.rows[1].max_ms, Some(59.0));
    }

    #[test]
    fn refuses_traversal_in_summary_fail_closed() {
        let dir = write_fixture(&[("AA:BB:CC:00:00:01", None, "/dev/ttyACM2", &["ok"])]);
        let summary_path = dir.path().join(FLEET_CAPTURE_SUMMARY_FILE);
        let bad = std::fs::read_to_string(&summary_path)
            .unwrap()
            .replace("aa-bb-cc-00-00-01.jsonl", "../escape.jsonl");
        std::fs::write(&summary_path, bad).unwrap();
        assert!(build_bench_table(dir.path()).is_err());
    }
}
