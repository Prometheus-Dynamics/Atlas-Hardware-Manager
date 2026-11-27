//! Self-contained, fail-closed dark-mode HTML+SVG proof bundle report generator.
//!
//! [`render_proof_bundle_html`] and [`write_proof_bundle_report`] verify EVERY SHA-256 in the
//! bundle via [`verify_proof_bundle`] first (refusing symlinks, path traversal, or tampered
//! bytes), run [`analyze_capture_diagnostics`] over the bundle's `captures/` directory, and emit
//! a single self-contained dark-mode HTML document with:
//! - Zero `<script>` tags and zero external URLs (`http://`, `https://`, protocol-relative)
//! - Full HTML escaping on every dynamic string
//! - Soak Gate & Diagnostics severity pills
//! - Per-board FPS / AVG / P50 / P90 / P99 / MAX / Tags / Heap scorecard (strictly omitting `min`)
//! - Inline `<svg>` horizontal FPS bar chart
//! - Per-board diagnostics findings
//! - Verified SHA-256 provenance table

use std::fmt::Write as _;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::EspError;
use crate::bench::BenchTableReport;
use crate::diagnostics::{
    DiagnosticsConfig, DiagnosticsReport, DiagnosticsSeverity, analyze_capture_diagnostics,
};
use crate::manifest::sha256_hex;
use crate::proof::{
    BENCH_TABLE_JSON_FILE, PROOF_SUMMARY_FILE, ProofBundleSummary, SOAK_GATE_FILE,
    verify_proof_bundle,
};
use crate::soak::SoakGateReport;

/// Default filename when writing an HTML report inside a proof bundle directory.
pub const PROOF_REPORT_HTML_FILE: &str = "proof-report.html";

/// Summary metadata returned by [`write_proof_bundle_report`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProofHtmlReportMeta {
    pub bundle_dir: PathBuf,
    pub out_file: PathBuf,
    pub pass: bool,
    pub verified: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diagnostics_severity: Option<DiagnosticsSeverity>,
    pub board_count: usize,
    pub file_count: usize,
    pub size_bytes: u64,
    pub sha256: String,
}

/// Rendered HTML document plus verified metadata from [`render_proof_bundle_html`].
#[derive(Clone, Debug, PartialEq)]
pub struct RenderedProofHtml {
    pub html: String,
    pub summary: ProofBundleSummary,
    pub diagnostics: Option<DiagnosticsReport>,
}

fn escape_html(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

fn validate_safe_out_file(path: &Path) -> Result<(), EspError> {
    if path.as_os_str().is_empty() || path.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err(EspError::InvalidArg(format!(
            "refusing unsafe proof-report output path {}",
            path.display()
        )));
    }
    if let Ok(meta) = std::fs::symlink_metadata(path) {
        if meta.file_type().is_symlink() {
            return Err(EspError::InvalidArg(format!(
                "refusing to write through symlink {}",
                path.display()
            )));
        }
        if meta.file_type().is_dir() {
            return Err(EspError::InvalidArg(format!(
                "proof-report output path {} is a directory",
                path.display()
            )));
        }
    }
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
        && let Ok(meta) = std::fs::symlink_metadata(parent)
        && meta.file_type().is_symlink()
    {
        return Err(EspError::InvalidArg(format!(
            "refusing proof-report output {} under symlink parent {}",
            path.display(),
            parent.display()
        )));
    }
    Ok(())
}

fn fmt_opt_f64(v: Option<f64>) -> String {
    v.map_or_else(|| "—".into(), |n| format!("{n:.2}"))
}

fn fmt_bytes(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

fn fmt_opt_heap(bytes: Option<u64>) -> String {
    bytes.map_or_else(|| "—".into(), fmt_bytes)
}

fn render_fps_svg(bench: &BenchTableReport) -> String {
    let rows: Vec<(String, f64)> = bench
        .rows
        .iter()
        .map(|r| {
            let label = match &r.bound_image {
                Some(img) => format!("{img} ({})", r.serial),
                None => r.serial.clone(),
            };
            (label, r.fps_avg.unwrap_or(0.0).max(0.0))
        })
        .collect();

    if rows.is_empty() {
        return String::from("<p class=\"muted\">No board rows available for FPS chart.</p>");
    }

    let max_fps = rows
        .iter()
        .map(|(_, fps)| *fps)
        .fold(1.0_f64, f64::max)
        .max(1.0);
    let row_h = 30usize;
    let pad_top = 14usize;
    let pad_bot = 14usize;
    let svg_h = pad_top + rows.len() * row_h + pad_bot;
    let svg_w = 760usize;
    let label_w = 240usize;
    let bar_max_w = 420usize;

    let mut svg = String::new();
    let _ = writeln!(
        svg,
        "<svg viewBox=\"0 0 {svg_w} {svg_h}\" width=\"100%\" role=\"img\" aria-label=\"Per-board FPS bar chart\" style=\"display:block;max-width:{svg_w}px\">"
    );
    for (idx, (label, fps)) in rows.iter().enumerate() {
        let y = pad_top + idx * row_h;
        let bar_w = if *fps > 0.0 {
            ((*fps / max_fps) * (bar_max_w as f64))
                .round()
                .clamp(4.0, bar_max_w as f64) as usize
        } else {
            0
        };
        let short_label = if label.len() > 30 {
            format!("{}…", &label[..29])
        } else {
            label.clone()
        };
        let _ = writeln!(
            svg,
            "  <text x=\"0\" y=\"{}\" fill=\"#c9d1d9\" font-family=\"monospace\" font-size=\"12\">{}</text>",
            y + 15,
            escape_html(&short_label)
        );
        let _ = writeln!(
            svg,
            "  <rect x=\"{label_w}\" y=\"{}\" width=\"{bar_max_w}\" height=\"16\" rx=\"3\" fill=\"#21262d\"/>",
            y + 3
        );
        if bar_w > 0 {
            let _ = writeln!(
                svg,
                "  <rect x=\"{label_w}\" y=\"{}\" width=\"{bar_w}\" height=\"16\" rx=\"3\" fill=\"#3fb950\"/>",
                y + 3
            );
        }
        let _ = writeln!(
            svg,
            "  <text x=\"{}\" y=\"{}\" fill=\"#e6edf3\" font-family=\"monospace\" font-size=\"12\">{fps:.2} fps</text>",
            label_w + bar_max_w + 10,
            y + 15
        );
    }
    svg.push_str("</svg>");
    svg
}

/// Fail-closed verifies `bundle_dir` via [`verify_proof_bundle`], analyzes `captures/` via
/// [`analyze_capture_diagnostics`], and renders a self-contained dark-mode HTML+SVG report.
///
/// Contains zero `<script>` tags, zero external URLs, and strictly omits `min` latency.
pub fn render_proof_bundle_html(bundle_dir: &Path) -> Result<RenderedProofHtml, EspError> {
    let summary = verify_proof_bundle(bundle_dir)?;

    let summary_bytes = std::fs::read(bundle_dir.join(PROOF_SUMMARY_FILE)).map_err(|err| {
        EspError::Io(format!(
            "reading {}: {err}",
            bundle_dir.join(PROOF_SUMMARY_FILE).display()
        ))
    })?;
    let summary_sha = sha256_hex(&summary_bytes);
    let summary_size = summary_bytes.len() as u64;

    let soak_raw = std::fs::read_to_string(bundle_dir.join(SOAK_GATE_FILE)).map_err(|err| {
        EspError::Io(format!(
            "reading {}: {err}",
            bundle_dir.join(SOAK_GATE_FILE).display()
        ))
    })?;
    let soak: SoakGateReport = serde_json::from_str(&soak_raw)
        .map_err(|err| EspError::Manifest(format!("invalid {SOAK_GATE_FILE} JSON: {err}")))?;

    let bench_raw =
        std::fs::read_to_string(bundle_dir.join(BENCH_TABLE_JSON_FILE)).map_err(|err| {
            EspError::Io(format!(
                "reading {}: {err}",
                bundle_dir.join(BENCH_TABLE_JSON_FILE).display()
            ))
        })?;
    let bench: BenchTableReport = serde_json::from_str(&bench_raw).map_err(|err| {
        EspError::Manifest(format!("invalid {BENCH_TABLE_JSON_FILE} JSON: {err}"))
    })?;

    let captures_dir = bundle_dir.join("captures");
    let diagnostics = match std::fs::symlink_metadata(&captures_dir) {
        Ok(meta) if meta.file_type().is_symlink() => {
            return Err(EspError::Manifest(format!(
                "refusing symlink captures dir {}",
                captures_dir.display()
            )));
        }
        Ok(meta) if meta.file_type().is_dir() => Some(analyze_capture_diagnostics(
            &captures_dir,
            &DiagnosticsConfig::default(),
        )?),
        _ => None,
    };

    let bundle_title = bundle_dir
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("proof-bundle");
    let passed_soak = soak.boards.iter().filter(|b| b.pass).count();
    let diag_pill = match &diagnostics {
        Some(d) => {
            let cls = match d.severity {
                DiagnosticsSeverity::Ok => "ok",
                DiagnosticsSeverity::Warn => "warn",
                DiagnosticsSeverity::Fail => "err",
            };
            format!(
                "<span class=\"pill {cls}\">Diagnostics {} ({} warn, {} fail)</span>",
                d.severity.as_str().to_ascii_uppercase(),
                d.warn_count,
                d.fail_count
            )
        }
        None => String::from("<span class=\"pill neu\">Diagnostics N/A</span>"),
    };

    let mut html = String::with_capacity(8192);
    html.push_str("<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n");
    let _ = writeln!(
        html,
        "<title>Atlas Hardware Proof Report — {}</title>",
        escape_html(bundle_title)
    );
    html.push_str(
        "<style>\n\
:root { color-scheme: dark; }\n\
* { box-sizing: border-box; }\n\
body { margin: 0; padding: 24px; background: #0d1117; color: #e6edf3; font-family: system-ui, -apple-system, sans-serif; font-size: 13px; line-height: 1.5; }\n\
main { max-width: 1080px; margin: 0 auto; display: flex; flex-direction: column; gap: 16px; }\n\
header { display: flex; flex-wrap: wrap; align-items: center; gap: 10px; border-bottom: 1px solid #30363d; padding-bottom: 12px; }\n\
h1 { margin: 0; font-size: 18px; font-weight: 600; }\n\
h2 { margin: 0 0 10px 0; font-size: 14px; font-weight: 600; color: #c9d1d9; }\n\
.card { background: #161b22; border: 1px solid #30363d; border-radius: 8px; padding: 14px 16px; }\n\
.pills { display: flex; flex-wrap: wrap; gap: 8px; }\n\
.pill { display: inline-block; padding: 2px 9px; border-radius: 999px; font-size: 12px; font-weight: 600; border: 1px solid #30363d; }\n\
.pill.ok { background: #12281c; color: #56d364; border-color: #2ea043; }\n\
.pill.warn { background: #2b2111; color: #e3b341; border-color: #9e6a03; }\n\
.pill.err { background: #2d1416; color: #ff7b72; border-color: #da3633; }\n\
.pill.neu { background: #21262d; color: #c9d1d9; }\n\
.muted { color: #8b949e; }\n\
.mono { font-family: ui-monospace, SFMono-Regular, Menlo, monospace; font-size: 12px; }\n\
table { width: 100%; border-collapse: collapse; font-size: 12px; }\n\
th, td { text-align: left; padding: 6px 8px; border-bottom: 1px solid #21262d; }\n\
th { color: #8b949e; font-weight: 600; }\n\
td.num, th.num { text-align: right; font-variant-numeric: tabular-nums; }\n\
ul.list { margin: 6px 0 0 0; padding-left: 18px; }\n\
li { margin: 3px 0; }\n\
</style>\n</head>\n<body>\n<main>\n",
    );

    // Header
    html.push_str("<header>\n");
    let _ = writeln!(
        html,
        "  <h1>Atlas Hardware Proof Report · <span class=\"mono\">{}</span></h1>",
        escape_html(bundle_title)
    );
    html.push_str("  <div class=\"pills\">\n");
    let _ = writeln!(
        html,
        "    <span class=\"pill {}\">Proof {}</span>",
        if summary.pass { "ok" } else { "err" },
        if summary.pass { "PASS" } else { "FAIL" }
    );
    let _ = writeln!(
        html,
        "    <span class=\"pill {}\">Soak {} ({passed_soak}/{})</span>",
        if soak.pass { "ok" } else { "err" },
        if soak.pass { "PASS" } else { "FAIL" },
        soak.board_count
    );
    let _ = writeln!(html, "    {diag_pill}");
    let _ = writeln!(
        html,
        "    <span class=\"pill neu\">{} board(s) · {} line(s) · {} reset(s)</span>",
        summary.board_count, summary.total_lines, summary.total_resets
    );
    let _ = writeln!(
        html,
        "    <span class=\"pill ok\">SHA-256 Verified ({} files)</span>",
        summary.files.len()
    );
    html.push_str("  </div>\n</header>\n");

    if !summary.failures.is_empty() {
        html.push_str(
            "<section class=\"card\">\n  <h2>Proof Gate Failures</h2>\n  <ul class=\"list\">\n",
        );
        for msg in &summary.failures {
            let _ = writeln!(html, "    <li>{}</li>", escape_html(msg));
        }
        html.push_str("  </ul>\n</section>\n");
    }

    // Per-board FPS / AVG / P50 / P90 / P99 / MAX Scorecard (strictly omitting min)
    html.push_str(
        "<section class=\"card\">\n\
  <h2>Per-Board Performance Scorecard (FPS · AVG / P50 / P90 / P99 / MAX)</h2>\n\
  <table>\n\
    <thead><tr>\
<th>Board / Serial</th><th>Port</th><th>Source</th>\
<th class=\"num\">FPS</th><th class=\"num\">AVG (ms)</th><th class=\"num\">P50 (ms)</th>\
<th class=\"num\">P90 (ms)</th><th class=\"num\">P99 (ms)</th><th class=\"num\">MAX (ms)</th>\
<th class=\"num\">Tags</th><th class=\"num\">Heap</th>\
</tr></thead>\n    <tbody>\n",
    );
    for row in &bench.rows {
        let label = match &row.bound_image {
            Some(img) => format!("{img} ({})", row.serial),
            None => row.serial.clone(),
        };
        let tags = row
            .tags_latest
            .or(row.tags_max)
            .map_or_else(|| "—".into(), |t| t.to_string());
        let _ = writeln!(
            html,
            "      <tr><td class=\"mono\">{}</td><td class=\"mono\">{}</td><td>{}</td>\
<td class=\"num mono\">{}</td><td class=\"num mono\">{}</td><td class=\"num mono\">{}</td>\
<td class=\"num mono\">{}</td><td class=\"num mono\">{}</td><td class=\"num mono\">{}</td>\
<td class=\"num mono\">{}</td><td class=\"num mono\">{}</td></tr>",
            escape_html(&label),
            escape_html(&row.port),
            escape_html(&row.source),
            fmt_opt_f64(row.fps_avg),
            fmt_opt_f64(row.avg_ms),
            fmt_opt_f64(row.p50_ms),
            fmt_opt_f64(row.p90_ms),
            fmt_opt_f64(row.p99_ms),
            fmt_opt_f64(row.max_ms),
            escape_html(&tags),
            escape_html(&fmt_opt_heap(row.heap_bytes)),
        );
    }
    html.push_str("    </tbody>\n  </table>\n</section>\n");

    // Inline SVG Horizontal FPS Chart
    html.push_str("<section class=\"card\">\n  <h2>FPS Comparison</h2>\n  ");
    html.push_str(&render_fps_svg(&bench));
    html.push_str("\n</section>\n");

    // Diagnostics section
    if let Some(diag) = &diagnostics {
        html.push_str(
            "<section class=\"card\">\n\
  <h2>Capture Diagnostics &amp; Anomaly Findings</h2>\n\
  <table>\n\
    <thead><tr>\
<th>Board / Serial</th><th>Port</th><th>Status</th>\
<th class=\"num\">Resets</th><th class=\"num\">Underruns</th><th class=\"num\">Drops</th>\
<th class=\"num\">Peak Die</th><th class=\"num\">Heap Drop</th><th class=\"num\">P99 (ms)</th>\
<th class=\"num\">MAX (ms)</th><th>Findings</th>\
</tr></thead>\n    <tbody>\n",
        );
        for b in &diag.boards {
            let cls = match b.severity {
                DiagnosticsSeverity::Ok => "ok",
                DiagnosticsSeverity::Warn => "warn",
                DiagnosticsSeverity::Fail => "err",
            };
            let die = b
                .peak_die_c
                .map_or_else(|| "—".into(), |v| format!("{v:.1}C"));
            let heap_drop = b.heap_drop_bytes.map_or_else(|| "—".into(), fmt_bytes);
            let finding_text = if b.findings.is_empty() {
                String::from("<span class=\"muted\">none</span>")
            } else {
                b.findings
                    .iter()
                    .map(|f| {
                        format!(
                            "[{}] {}: {}",
                            f.severity.as_str().to_ascii_uppercase(),
                            escape_html(&f.category),
                            escape_html(&f.message)
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("<br>")
            };
            let _ = writeln!(
                html,
                "      <tr><td class=\"mono\">{}</td><td class=\"mono\">{}</td>\
<td><span class=\"pill {cls}\">{}</span></td>\
<td class=\"num mono\">{}</td><td class=\"num mono\">{}</td><td class=\"num mono\">{}</td>\
<td class=\"num mono\">{}</td><td class=\"num mono\">{}</td><td class=\"num mono\">{}</td>\
<td class=\"num mono\">{}</td><td>{finding_text}</td></tr>",
                escape_html(&b.serial),
                escape_html(&b.port),
                b.severity.as_str().to_ascii_uppercase(),
                b.reset_count,
                b.underrun_events,
                b.drop_events,
                escape_html(&die),
                escape_html(&heap_drop),
                fmt_opt_f64(b.p99_ms),
                fmt_opt_f64(b.max_ms),
            );
        }
        html.push_str("    </tbody>\n  </table>\n</section>\n");
    }

    // Verified SHA-256 Provenance Table
    html.push_str(
        "<section class=\"card\">\n\
  <h2>Verified SHA-256 Provenance</h2>\n",
    );
    if let Some(m_sha) = &summary.manifest_sha256 {
        let _ = writeln!(
            html,
            "  <p class=\"muted\">Flash Manifest SHA-256: <span class=\"mono\">{}</span></p>",
            escape_html(m_sha)
        );
    }
    html.push_str(
        "  <table>\n\
    <thead><tr><th>Artifact Path</th><th>Role</th><th class=\"num\">Size</th><th>SHA-256</th></tr></thead>\n\
    <tbody>\n",
    );
    let _ = writeln!(
        html,
        "      <tr><td class=\"mono\">{}</td><td>proof-summary</td><td class=\"num mono\">{}</td><td class=\"mono\">{}</td></tr>",
        escape_html(PROOF_SUMMARY_FILE),
        escape_html(&fmt_bytes(summary_size)),
        escape_html(&summary_sha),
    );
    for entry in &summary.files {
        let _ = writeln!(
            html,
            "      <tr><td class=\"mono\">{}</td><td>{}</td><td class=\"num mono\">{}</td><td class=\"mono\">{}</td></tr>",
            escape_html(&entry.path),
            escape_html(&entry.role),
            escape_html(&fmt_bytes(entry.size_bytes)),
            escape_html(&entry.sha256),
        );
    }
    html.push_str("    </tbody>\n  </table>\n</section>\n");

    html.push_str("</main>\n</body>\n</html>\n");

    Ok(RenderedProofHtml {
        html,
        summary,
        diagnostics,
    })
}

/// Fail-closed verifies `bundle_dir`, renders the dark-mode HTML+SVG report, and writes it safely
/// to `out_file` (refusing symlinks and path traversal).
pub fn write_proof_bundle_report(
    bundle_dir: &Path,
    out_file: &Path,
) -> Result<ProofHtmlReportMeta, EspError> {
    validate_safe_out_file(out_file)?;
    let rendered = render_proof_bundle_html(bundle_dir)?;
    if let Some(parent) = out_file.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .map_err(|err| EspError::Io(format!("creating {}: {err}", parent.display())))?;
    }
    let bytes = rendered.html.as_bytes();
    std::fs::write(out_file, bytes)
        .map_err(|err| EspError::Io(format!("writing {}: {err}", out_file.display())))?;

    Ok(ProofHtmlReportMeta {
        bundle_dir: bundle_dir.to_path_buf(),
        out_file: out_file.to_path_buf(),
        pass: rendered.summary.pass,
        verified: true,
        diagnostics_severity: rendered.diagnostics.map(|d| d.severity),
        board_count: rendered.summary.board_count,
        file_count: rendered.summary.files.len(),
        size_bytes: bytes.len() as u64,
        sha256: sha256_hex(bytes),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capture::CaptureRecord;
    use crate::fleet_ops::{
        FLEET_CAPTURE_SUMMARY_FILE, FleetCaptureBoardSummary, FleetCaptureSummary,
    };
    use crate::proof::{BENCH_TABLE_MD_FILE, ProofBundleConfig, build_proof_bundle};

    fn make_bundle_with_lines(root: &Path, serial: &str, lines: &[&str]) -> PathBuf {
        let cap_dir = root.join("cap");
        std::fs::create_dir_all(&cap_dir).unwrap();
        let mut raw = String::new();
        for (idx, line) in lines.iter().enumerate() {
            let rec = CaptureRecord {
                ts_ms: 1_000 + (idx as u64) * 1_000,
                seq: (idx as u64) + 1,
                port: "/dev/ttyACM2".into(),
                serial: Some(serial.into()),
                line: (*line).into(),
            };
            raw.push_str(&serde_json::to_string(&rec).unwrap());
            raw.push('\n');
        }
        std::fs::write(cap_dir.join("board-01.jsonl"), raw).unwrap();
        let summary = FleetCaptureSummary {
            out_dir: cap_dir.clone(),
            boards: vec![FleetCaptureBoardSummary {
                serial: serial.into(),
                bound_image: Some("mcu-fw".into()),
                port: "/dev/ttyACM2".into(),
                path: "board-01.jsonl".into(),
                lines: lines.len() as u64,
                reconnects: 0,
                duration_ms: 10_000,
                ok: true,
                error: None,
            }],
            total_lines: lines.len() as u64,
            total_reconnects: 0,
            ok: true,
        };
        std::fs::write(
            cap_dir.join(FLEET_CAPTURE_SUMMARY_FILE),
            serde_json::to_string_pretty(&summary).unwrap(),
        )
        .unwrap();
        let out_dir = root.join("bundle");
        build_proof_bundle(&cap_dir, &out_dir, &ProofBundleConfig::default()).unwrap();
        out_dir
    }

    #[test]
    fn renders_escaped_zero_script_zero_url_dark_html_svg_omitting_min() {
        let dir = tempfile::tempdir().unwrap();
        // Inject `<script>` into the board serial to prove strict HTML escaping.
        let bundle = make_bundle_with_lines(
            dir.path(),
            "AA:BB:<script>alert(1)</script>",
            &[
                "dash: f=60 fps=52.0 min=2.5ms avg=19.2ms p50=15.0ms p90=25.0ms p99=27.0ms max=29.0ms die=48.0C tags=2 heap=32768B ur=0 drp=0",
            ],
        );

        let report_path = bundle.join(PROOF_REPORT_HTML_FILE);
        let meta = write_proof_bundle_report(&bundle, &report_path).unwrap();
        assert!(meta.pass && meta.verified);
        assert_eq!(meta.diagnostics_severity, Some(DiagnosticsSeverity::Ok));
        assert_eq!(meta.board_count, 1);
        assert!(report_path.is_file());

        // Writing proof-report.html beside the bundle must not invalidate verify_proof_bundle!
        assert!(verify_proof_bundle(&bundle).unwrap().pass);

        let html = std::fs::read_to_string(&report_path).unwrap();
        let lower = html.to_ascii_lowercase();
        assert!(!lower.contains("<script"), "found raw <script in HTML");
        assert!(!lower.contains("http://"), "found external http:// URL");
        assert!(!lower.contains("https://"), "found external https:// URL");
        assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
        assert!(html.contains("<svg "));
        assert!(html.contains("52.00 fps"));
        assert!(html.contains("AVG (ms)"));
        assert!(html.contains("P50 (ms)"));
        assert!(html.contains("P90 (ms)"));
        assert!(html.contains("P99 (ms)"));
        assert!(html.contains("MAX (ms)"));
        assert!(!lower.contains("min (ms)"));
        assert!(!lower.contains(">min<"));
        assert!(html.contains("Verified SHA-256 Provenance"));
        assert!(html.contains(PROOF_SUMMARY_FILE));
    }

    #[test]
    fn refuses_tampered_bundle_and_traversal_out_path_fail_closed() {
        let dir = tempfile::tempdir().unwrap();
        let bundle = make_bundle_with_lines(
            dir.path(),
            "AA:BB:CC:00:00:01",
            &["dash: f=60 fps=50.0 avg=20.0ms p50=15.0ms p90=25.0ms p99=28.0ms max=30.0ms"],
        );

        // Traversal out_file refused.
        assert!(write_proof_bundle_report(&bundle, &dir.path().join("../escape.html")).is_err());

        // Tamper bundle -> render & write fail closed!
        let md = bundle.join(BENCH_TABLE_MD_FILE);
        let orig = std::fs::read_to_string(&md).unwrap();
        std::fs::write(&md, format!("{orig}x")).unwrap();
        assert!(render_proof_bundle_html(&bundle).is_err());
        assert!(write_proof_bundle_report(&bundle, &dir.path().join("out.html")).is_err());
    }
}
