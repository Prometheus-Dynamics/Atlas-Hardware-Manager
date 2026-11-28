//! Before/after MCU firmware regression comparator for saved `ui-doctor --json` reports
//! and `ui-export-gates` directories (`atlas-next esp ui-bench-diff` / `esp.ui_bench_diff`).
//!
//! Computes exact absolute and percentage deltas across `FPS`, `det AVG / P50 / P90 / P99 / MAX`,
//! `loop AVG / P50 / P90 / P99 / MAX`, `Jitter P50 / MAX`, `Skew MAX%`, `Pose Flips`, and
//! `Browser Hdr RTT` while strictly omitting `min` everywhere and failing closed on path
//! traversal, symlinks, malformed JSON, forbidden `min` keys, or metric regressions past
//! configured ceilings.

use std::collections::BTreeMap;
use std::path::{Component, Path};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::EspError;
use crate::ui_net::{
    FRAME_BUDGET_GATE_FILE, LINK_HEALTH_GATE_FILE, QUAD_STABILITY_GATE_FILE, UiDoctorReport,
    slug_for_device_url,
};

/// Schema identifier for [`UiBenchDiffReport`].
pub const UI_BENCH_DIFF_FORMAT: &str = "atlas.esp-ui-bench-diff";

/// Schema version for [`UI_BENCH_DIFF_FORMAT`].
pub const UI_BENCH_DIFF_VERSION: u32 = 1;

/// Default maximum allowed `det MAX` latency regression percentage (`5.0%`).
pub const DEFAULT_MAX_LATENCY_REGRESSION_PCT: f64 = 5.0;

/// Default maximum allowed `FPS` drop percentage (`5.0%`).
pub const DEFAULT_MAX_FPS_DROP_PCT: f64 = 5.0;

/// Default maximum allowed `Jitter MAX` relative regression percentage (`10.0%`).
pub const DEFAULT_MAX_JITTER_REGRESSION_PCT: f64 = 10.0;

/// Default minimum absolute `Jitter MAX` increase (px) before flagging jitter regression (`0.5 px`).
pub const DEFAULT_MAX_JITTER_REGRESSION_PX: f64 = 0.5;

/// Regression thresholds for [`compare_ui_doctor_reports`] and [`compare_ui_doctor_paths`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UiBenchDiffConfig {
    pub max_latency_regression_pct: f64,
    pub max_fps_drop_pct: f64,
    pub max_jitter_regression_pct: f64,
    pub max_jitter_regression_px: f64,
}

impl Default for UiBenchDiffConfig {
    fn default() -> Self {
        Self {
            max_latency_regression_pct: DEFAULT_MAX_LATENCY_REGRESSION_PCT,
            max_fps_drop_pct: DEFAULT_MAX_FPS_DROP_PCT,
            max_jitter_regression_pct: DEFAULT_MAX_JITTER_REGRESSION_PCT,
            max_jitter_regression_px: DEFAULT_MAX_JITTER_REGRESSION_PX,
        }
    }
}

impl UiBenchDiffConfig {
    /// Validates threshold ceilings fail-closed.
    pub fn validate(&self) -> Result<(), EspError> {
        let check = |name: &str, v: f64| -> Result<(), EspError> {
            if !v.is_finite() || v < 0.0 {
                return Err(EspError::InvalidArg(format!(
                    "invalid {name} {v} (expected finite value >= 0.0)"
                )));
            }
            Ok(())
        };
        check(
            "max_latency_regression_pct",
            self.max_latency_regression_pct,
        )?;
        check("max_fps_drop_pct", self.max_fps_drop_pct)?;
        check("max_jitter_regression_pct", self.max_jitter_regression_pct)?;
        check("max_jitter_regression_px", self.max_jitter_regression_px)?;
        Ok(())
    }
}

/// Before/after floating-point metric comparison with exact absolute & percentage delta.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UiMetricDelta {
    pub before: f64,
    pub after: f64,
    pub delta: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delta_pct: Option<f64>,
}

/// Before/after integer counter comparison with signed delta.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiIntDelta {
    pub before: u64,
    pub after: u64,
    pub delta: i64,
}

/// Per-board before/after regression comparison row (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UiBenchDiffRow {
    pub board: String,
    pub verdict: String,
    pub passed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fps: Option<UiMetricDelta>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub det_avg_ms: Option<UiMetricDelta>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub det_p50_ms: Option<UiMetricDelta>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub det_p90_ms: Option<UiMetricDelta>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub det_p99_ms: Option<UiMetricDelta>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub det_max_ms: Option<UiMetricDelta>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loop_avg_ms: Option<UiMetricDelta>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loop_p50_ms: Option<UiMetricDelta>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loop_p90_ms: Option<UiMetricDelta>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loop_p99_ms: Option<UiMetricDelta>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loop_max_ms: Option<UiMetricDelta>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub jitter_p50_px: Option<UiMetricDelta>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub jitter_max_px: Option<UiMetricDelta>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skew_max_pct: Option<UiMetricDelta>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pose_flips: Option<UiIntDelta>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub browser_hdr_rtt_ms: Option<UiMetricDelta>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub regressions: Vec<String>,
}

/// Complete before/after MCU firmware regression comparison report (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UiBenchDiffReport {
    pub format: String,
    pub version: u32,
    pub verdict: String,
    pub passed: bool,
    pub config: UiBenchDiffConfig,
    pub total_boards: usize,
    pub passed_boards: usize,
    pub regressed_boards: usize,
    pub rows: Vec<UiBenchDiffRow>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub regressions: Vec<String>,
}

#[derive(Clone, Debug)]
struct BoardBenchSample {
    label: String,
    doctor_passed: Option<bool>,
    fps: Option<f64>,
    det_avg_ms: Option<f64>,
    det_p50_ms: Option<f64>,
    det_p90_ms: Option<f64>,
    det_p99_ms: Option<f64>,
    det_max_ms: Option<f64>,
    loop_avg_ms: Option<f64>,
    loop_p50_ms: Option<f64>,
    loop_p90_ms: Option<f64>,
    loop_p99_ms: Option<f64>,
    loop_max_ms: Option<f64>,
    jitter_p50_px: Option<f64>,
    jitter_max_px: Option<f64>,
    skew_max_pct: Option<f64>,
    pose_flips: Option<u64>,
    browser_hdr_rtt_ms: Option<f64>,
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn metric_delta(before: Option<f64>, after: Option<f64>) -> Option<UiMetricDelta> {
    let (b, a) = (before?, after?);
    if !b.is_finite() || !a.is_finite() {
        return None;
    }
    let delta = round2(a - b);
    let delta_pct = if b.abs() > 1e-9 {
        Some(round2(((a - b) / b) * 100.0))
    } else if (a - b).abs() <= 1e-9 {
        Some(0.0)
    } else {
        None
    };
    Some(UiMetricDelta {
        before: round2(b),
        after: round2(a),
        delta,
        delta_pct,
    })
}

fn int_delta(before: Option<u64>, after: Option<u64>) -> Option<UiIntDelta> {
    let (b, a) = (before?, after?);
    let delta = (a as i128 - b as i128).clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64;
    Some(UiIntDelta {
        before: b,
        after: a,
        delta,
    })
}

fn reject_forbidden_min_keys(val: &Value, path: &str) -> Result<(), EspError> {
    match val {
        Value::Object(map) => {
            for (k, v) in map {
                let low = k.to_ascii_lowercase();
                if low == "min"
                    || low == "min_us"
                    || low == "min_ms"
                    || low.starts_with("min_")
                    || low.ends_with("_min")
                    || low.ends_with("_min_us")
                    || low.ends_with("_min_ms")
                {
                    let loc = if path.is_empty() {
                        k.clone()
                    } else {
                        format!("{path}.{k}")
                    };
                    return Err(EspError::InvalidArg(format!(
                        "forbidden `min` metric key `{loc}` is prohibited"
                    )));
                }
                let next = if path.is_empty() {
                    k.clone()
                } else {
                    format!("{path}.{k}")
                };
                reject_forbidden_min_keys(v, &next)?;
            }
        }
        Value::Array(items) => {
            for (i, item) in items.iter().enumerate() {
                reject_forbidden_min_keys(item, &format!("{path}[{i}]"))?;
            }
        }
        _ => {}
    }
    Ok(())
}

fn sample_from_doctor_report(
    label_override: Option<&str>,
    rep: &UiDoctorReport,
) -> BoardBenchSample {
    let label = label_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| slug_for_device_url(&rep.url));
    BoardBenchSample {
        label,
        doctor_passed: Some(rep.passed),
        fps: rep.telemetry.as_ref().and_then(|t| t.fps),
        det_avg_ms: rep.telemetry.as_ref().and_then(|t| t.det_avg_ms),
        det_p50_ms: rep.telemetry.as_ref().and_then(|t| t.det_p50_ms),
        det_p90_ms: rep.telemetry.as_ref().and_then(|t| t.det_p90_ms),
        det_p99_ms: rep.telemetry.as_ref().and_then(|t| t.det_p99_ms),
        det_max_ms: rep.telemetry.as_ref().and_then(|t| t.det_max_ms),
        loop_avg_ms: rep.telemetry.as_ref().and_then(|t| t.loop_avg_ms),
        loop_p50_ms: rep.telemetry.as_ref().and_then(|t| t.loop_p50_ms),
        loop_p90_ms: rep.telemetry.as_ref().and_then(|t| t.loop_p90_ms),
        loop_p99_ms: rep.telemetry.as_ref().and_then(|t| t.loop_p99_ms),
        loop_max_ms: rep.telemetry.as_ref().and_then(|t| t.loop_max_ms),
        jitter_p50_px: rep.record.corner_jitter_px.as_ref().map(|j| j.p50_px),
        jitter_max_px: rep.record.corner_jitter_px.as_ref().map(|j| j.max_px),
        skew_max_pct: rep.record.opp_side_skew_pct.as_ref().map(|k| k.max_pct),
        pose_flips: Some(rep.record.pose_flip_count as u64),
        browser_hdr_rtt_ms: Some(rep.smoke.browser_hdr_rtt_ms),
    }
}

fn extract_samples_from_json(val: &Value, side: &str) -> Result<Vec<BoardBenchSample>, EspError> {
    reject_forbidden_min_keys(val, side)?;

    // 1. `ui-export-gates --json` wrapper `{ "export": { "boards": [...] } }`
    if let Some(export_boards) = val
        .get("export")
        .and_then(|e| e.get("boards"))
        .and_then(Value::as_array)
    {
        return parse_doctor_array(export_boards, side);
    }

    // 2. `ui-doctor --json` or `esp.ui_export_gates` `{ "boards": [...] }`
    if let Some(boards) = val.get("boards").and_then(Value::as_array) {
        return parse_doctor_array(boards, side);
    }

    // 3. `esp.ui_doctor` RPC `{ "results": { "<key>": UiDoctorReport } }`
    if let Some(results_map) = val.get("results").and_then(Value::as_object) {
        let mut out = Vec::with_capacity(results_map.len());
        for (key, item) in results_map {
            let rep: UiDoctorReport = serde_json::from_value(item.clone()).map_err(|err| {
                EspError::InvalidArg(format!(
                    "{side}.results[{key:?}] invalid doctor report: {err}"
                ))
            })?;
            out.push(sample_from_doctor_report(Some(key), &rep));
        }
        if out.is_empty() {
            return Err(EspError::InvalidArg(format!(
                "{side} contains 0 boards in `results`"
            )));
        }
        return Ok(out);
    }

    // 4. Bare array of `UiDoctorReport`
    if let Some(arr) = val.as_array() {
        return parse_doctor_array(arr, side);
    }

    // 5. Single `UiDoctorReport` object
    if val.is_object() && val.get("smoke").is_some() && val.get("record").is_some() {
        let rep: UiDoctorReport = serde_json::from_value(val.clone()).map_err(|err| {
            EspError::InvalidArg(format!("{side} invalid UiDoctorReport JSON: {err}"))
        })?;
        return Ok(vec![sample_from_doctor_report(None, &rep)]);
    }

    Err(EspError::InvalidArg(format!(
        "{side} JSON does not match ui-doctor, esp.ui_doctor, or ui-export-gates schema"
    )))
}

fn parse_doctor_array(arr: &[Value], side: &str) -> Result<Vec<BoardBenchSample>, EspError> {
    if arr.is_empty() {
        return Err(EspError::InvalidArg(format!(
            "{side} contains 0 doctor board reports"
        )));
    }
    let mut out = Vec::with_capacity(arr.len());
    for (idx, item) in arr.iter().enumerate() {
        let rep: UiDoctorReport = serde_json::from_value(item.clone()).map_err(|err| {
            EspError::InvalidArg(format!("{side}.boards[{idx}] invalid doctor report: {err}"))
        })?;
        out.push(sample_from_doctor_report(None, &rep));
    }
    Ok(out)
}

fn read_safe_json_file(path: &Path, label: &str) -> Result<Value, EspError> {
    check_safe_path(path, label)?;
    let bytes = std::fs::read(path)
        .map_err(|err| EspError::Io(format!("reading {label} `{}`: {err}", path.display())))?;
    let val: Value = serde_json::from_slice(&bytes).map_err(|err| {
        EspError::InvalidArg(format!("parsing {label} JSON `{}`: {err}", path.display()))
    })?;
    reject_forbidden_min_keys(&val, label)?;
    Ok(val)
}

fn check_safe_path(path: &Path, label: &str) -> Result<(), EspError> {
    if path.as_os_str().is_empty() || path.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err(EspError::InvalidArg(format!(
            "refusing unsafe {label} path `{}`",
            path.display()
        )));
    }
    let meta = std::fs::symlink_metadata(path)
        .map_err(|err| EspError::Io(format!("stat {label} `{}`: {err}", path.display())))?;
    if meta.file_type().is_symlink() {
        return Err(EspError::InvalidArg(format!(
            "refusing symlink {label} path `{}`",
            path.display()
        )));
    }
    Ok(())
}

fn ensure_board_sample<'a>(
    map: &'a mut BTreeMap<String, BoardBenchSample>,
    lbl: &str,
) -> &'a mut BoardBenchSample {
    map.entry(lbl.to_owned())
        .or_insert_with(|| BoardBenchSample {
            label: lbl.to_owned(),
            doctor_passed: None,
            fps: None,
            det_avg_ms: None,
            det_p50_ms: None,
            det_p90_ms: None,
            det_p99_ms: None,
            det_max_ms: None,
            loop_avg_ms: None,
            loop_p50_ms: None,
            loop_p90_ms: None,
            loop_p99_ms: None,
            loop_max_ms: None,
            jitter_p50_px: None,
            jitter_max_px: None,
            skew_max_pct: None,
            pose_flips: None,
            browser_hdr_rtt_ms: None,
        })
}

fn load_samples_from_gates_dir(dir: &Path, side: &str) -> Result<Vec<BoardBenchSample>, EspError> {
    let link_p = dir.join(LINK_HEALTH_GATE_FILE);
    let quad_p = dir.join(QUAD_STABILITY_GATE_FILE);
    let budget_p = dir.join(FRAME_BUDGET_GATE_FILE);

    let mut by_label: BTreeMap<String, BoardBenchSample> = BTreeMap::new();
    let mut loaded_any = false;

    if link_p.exists() {
        let val = read_safe_json_file(&link_p, &format!("{side}/link-health.json"))?;
        loaded_any = true;
        if let Some(arr) = val.get("targets").and_then(Value::as_array) {
            for item in arr {
                let Some(lbl) = item.get("label").and_then(Value::as_str) else {
                    continue;
                };
                let entry = ensure_board_sample(&mut by_label, lbl);
                if let Some(us) = item.get("browser_hdr_rtt_us").and_then(Value::as_u64) {
                    entry.browser_hdr_rtt_ms = Some((us as f64) / 1000.0);
                }
            }
        }
    }

    if quad_p.exists() {
        let val = read_safe_json_file(&quad_p, &format!("{side}/quad-stability.json"))?;
        loaded_any = true;
        if let Some(arr) = val.get("targets").and_then(Value::as_array) {
            for item in arr {
                let Some(lbl) = item.get("label").and_then(Value::as_str) else {
                    continue;
                };
                let entry = ensure_board_sample(&mut by_label, lbl);
                if let Some(j) = item.get("corner_jitter_px") {
                    entry.jitter_p50_px = j.get("p50").and_then(Value::as_f64);
                    entry.jitter_max_px = j.get("max").and_then(Value::as_f64);
                } else if let Some(jm) = item.get("corner_jitter_mpx") {
                    entry.jitter_p50_px = jm
                        .get("p50_mpx")
                        .and_then(Value::as_u64)
                        .map(|v| (v as f64) / 1000.0);
                    entry.jitter_max_px = jm
                        .get("max_mpx")
                        .and_then(Value::as_u64)
                        .map(|v| (v as f64) / 1000.0);
                }
                if let Some(s) = item.get("opp_side_skew_pct") {
                    entry.skew_max_pct = s.get("max").and_then(Value::as_f64);
                } else if let Some(sx) = item.get("opp_side_skew_pct_x100") {
                    entry.skew_max_pct = sx
                        .get("max_pct_x100")
                        .and_then(Value::as_u64)
                        .map(|v| (v as f64) / 100.0);
                }
                entry.pose_flips = item.get("pose_flip_count").and_then(Value::as_u64);
            }
        }
    }

    if budget_p.exists() {
        let val = read_safe_json_file(&budget_p, &format!("{side}/frame-budget.json"))?;
        loaded_any = true;
        if let Some(arr) = val.get("targets").and_then(Value::as_array) {
            for item in arr {
                let Some(lbl) = item.get("label").and_then(Value::as_str) else {
                    continue;
                };
                let entry = ensure_board_sample(&mut by_label, lbl);
                if let Some(det) = item.get("detect_us") {
                    let us_ms = |k: &str| {
                        det.get(k)
                            .and_then(Value::as_u64)
                            .map(|v| (v as f64) / 1000.0)
                    };
                    entry.det_avg_ms = us_ms("avg_us");
                    entry.det_p50_ms = us_ms("p50_us");
                    entry.det_p90_ms = us_ms("p90_us");
                    entry.det_p99_ms = us_ms("p99_us");
                    entry.det_max_ms = us_ms("max_us");
                }
                if let Some(tot) = item.get("total_us") {
                    let us_ms = |k: &str| {
                        tot.get(k)
                            .and_then(Value::as_u64)
                            .map(|v| (v as f64) / 1000.0)
                    };
                    entry.loop_avg_ms = us_ms("avg_us");
                    entry.loop_p50_ms = us_ms("p50_us");
                    entry.loop_p90_ms = us_ms("p90_us");
                    entry.loop_p99_ms = us_ms("p99_us");
                    entry.loop_max_ms = us_ms("max_us");
                }
                if let Some(period_us) = item.get("target_period_us").and_then(Value::as_u64)
                    && period_us > 0
                {
                    let total_avg_us = item
                        .get("total_us")
                        .and_then(|t| t.get("avg_us"))
                        .and_then(Value::as_u64)
                        .unwrap_or(period_us)
                        .max(period_us);
                    entry.fps = Some(1_000_000.0 / (total_avg_us as f64));
                }
            }
        }
    }

    if !loaded_any || by_label.is_empty() {
        return Err(EspError::InvalidArg(format!(
            "{side} directory `{}` contains no Gaia gate JSON files ({LINK_HEALTH_GATE_FILE}, {QUAD_STABILITY_GATE_FILE}, {FRAME_BUDGET_GATE_FILE})",
            dir.display()
        )));
    }
    Ok(by_label.into_values().collect())
}

fn load_samples_from_path(path: &Path, side: &str) -> Result<Vec<BoardBenchSample>, EspError> {
    check_safe_path(path, side)?;
    if path.is_dir() {
        load_samples_from_gates_dir(path, side)
    } else {
        let val = read_safe_json_file(path, side)?;
        extract_samples_from_json(&val, side)
    }
}

fn compare_samples(
    before_list: Vec<BoardBenchSample>,
    after_list: Vec<BoardBenchSample>,
    cfg: &UiBenchDiffConfig,
) -> Result<UiBenchDiffReport, EspError> {
    cfg.validate()?;
    if before_list.is_empty() || after_list.is_empty() {
        return Err(EspError::InvalidArg(
            "ui-bench-diff requires at least one board in both --before and --after".into(),
        ));
    }

    let pairs: Vec<(String, BoardBenchSample, Option<BoardBenchSample>)> =
        if before_list.len() == 1 && after_list.len() == 1 {
            let b = before_list.into_iter().next().expect("len 1");
            let a = after_list.into_iter().next().expect("len 1");
            let board_name = if b.label == a.label {
                b.label.clone()
            } else {
                format!("{} -> {}", b.label, a.label)
            };
            vec![(board_name, b, Some(a))]
        } else {
            let mut after_map: BTreeMap<String, BoardBenchSample> = after_list
                .into_iter()
                .map(|s| (s.label.clone(), s))
                .collect();
            let mut before_map: BTreeMap<String, BoardBenchSample> = before_list
                .into_iter()
                .map(|s| (s.label.clone(), s))
                .collect();
            let mut out = Vec::with_capacity(before_map.len());
            for (lbl, b) in std::mem::take(&mut before_map) {
                let a = after_map.remove(&lbl);
                out.push((lbl, b, a));
            }
            out
        };

    let mut rows = Vec::with_capacity(pairs.len());
    let mut all_regressions = Vec::new();

    for (board, b, maybe_a) in pairs {
        let Some(a) = maybe_a else {
            let reason = format!("board `{board}` present in baseline is missing in candidate");
            all_regressions.push(reason.clone());
            rows.push(UiBenchDiffRow {
                board,
                verdict: "REGRESSION".into(),
                passed: false,
                fps: None,
                det_avg_ms: None,
                det_p50_ms: None,
                det_p90_ms: None,
                det_p99_ms: None,
                det_max_ms: None,
                loop_avg_ms: None,
                loop_p50_ms: None,
                loop_p90_ms: None,
                loop_p99_ms: None,
                loop_max_ms: None,
                jitter_p50_px: None,
                jitter_max_px: None,
                skew_max_pct: None,
                pose_flips: None,
                browser_hdr_rtt_ms: None,
                regressions: vec![reason],
            });
            continue;
        };

        let fps = metric_delta(b.fps, a.fps);
        let det_avg_ms = metric_delta(b.det_avg_ms, a.det_avg_ms);
        let det_p50_ms = metric_delta(b.det_p50_ms, a.det_p50_ms);
        let det_p90_ms = metric_delta(b.det_p90_ms, a.det_p90_ms);
        let det_p99_ms = metric_delta(b.det_p99_ms, a.det_p99_ms);
        let det_max_ms = metric_delta(b.det_max_ms, a.det_max_ms);
        let loop_avg_ms = metric_delta(b.loop_avg_ms, a.loop_avg_ms);
        let loop_p50_ms = metric_delta(b.loop_p50_ms, a.loop_p50_ms);
        let loop_p90_ms = metric_delta(b.loop_p90_ms, a.loop_p90_ms);
        let loop_p99_ms = metric_delta(b.loop_p99_ms, a.loop_p99_ms);
        let loop_max_ms = metric_delta(b.loop_max_ms, a.loop_max_ms);
        let jitter_p50_px = metric_delta(b.jitter_p50_px, a.jitter_p50_px);
        let jitter_max_px = metric_delta(b.jitter_max_px, a.jitter_max_px);
        let skew_max_pct = metric_delta(b.skew_max_pct, a.skew_max_pct);
        let pose_flips = int_delta(b.pose_flips, a.pose_flips);
        let browser_hdr_rtt_ms = metric_delta(b.browser_hdr_rtt_ms, a.browser_hdr_rtt_ms);

        let mut row_regs = Vec::new();

        if b.doctor_passed == Some(true) && a.doctor_passed == Some(false) {
            row_regs.push("doctor readiness regressed from PASS to FAIL".into());
        }

        if let Some(d) = &det_max_ms {
            let pct_increase = if d.before > 0.0 {
                ((d.after - d.before) / d.before) * 100.0
            } else if d.after > 0.0 {
                f64::INFINITY
            } else {
                0.0
            };
            if pct_increase > cfg.max_latency_regression_pct {
                row_regs.push(format!(
                    "det MAX regressed from {:.2}ms to {:.2}ms (+{:.2}% > {:.2}% ceiling)",
                    d.before, d.after, pct_increase, cfg.max_latency_regression_pct
                ));
            }
        }

        if let Some(l) = &loop_max_ms {
            let pct_increase = if l.before > 0.0 {
                ((l.after - l.before) / l.before) * 100.0
            } else if l.after > 0.0 {
                f64::INFINITY
            } else {
                0.0
            };
            if pct_increase > cfg.max_latency_regression_pct {
                row_regs.push(format!(
                    "loop MAX regressed from {:.2}ms to {:.2}ms (+{:.2}% > {:.2}% ceiling)",
                    l.before, l.after, pct_increase, cfg.max_latency_regression_pct
                ));
            }
        }

        if let Some(f) = &fps
            && f.before > 0.0
        {
            let drop_pct = ((f.before - f.after) / f.before) * 100.0;
            if drop_pct > cfg.max_fps_drop_pct {
                row_regs.push(format!(
                    "FPS dropped from {:.2} to {:.2} (-{:.2}% > {:.2}% ceiling)",
                    f.before, f.after, drop_pct, cfg.max_fps_drop_pct
                ));
            }
        }

        if let Some(pf) = &pose_flips
            && pf.after > pf.before
        {
            row_regs.push(format!(
                "pose flips increased from {} to {} (+{})",
                pf.before, pf.after, pf.delta
            ));
        }

        if let Some(jm) = &jitter_max_px {
            let abs_inc = jm.after - jm.before;
            let pct_inc = if jm.before > 0.0 {
                (abs_inc / jm.before) * 100.0
            } else if abs_inc > 0.0 {
                f64::INFINITY
            } else {
                0.0
            };
            if abs_inc > cfg.max_jitter_regression_px && pct_inc > cfg.max_jitter_regression_pct {
                row_regs.push(format!(
                    "Jitter MAX regressed from {:.2}px to {:.2}px (+{:.2}px)",
                    jm.before, jm.after, abs_inc
                ));
            }
        }

        let passed = row_regs.is_empty();
        for r in &row_regs {
            all_regressions.push(format!("{board}: {r}"));
        }
        rows.push(UiBenchDiffRow {
            board,
            verdict: if passed { "PASS" } else { "REGRESSION" }.into(),
            passed,
            fps,
            det_avg_ms,
            det_p50_ms,
            det_p90_ms,
            det_p99_ms,
            det_max_ms,
            loop_avg_ms,
            loop_p50_ms,
            loop_p90_ms,
            loop_p99_ms,
            loop_max_ms,
            jitter_p50_px,
            jitter_max_px,
            skew_max_pct,
            pose_flips,
            browser_hdr_rtt_ms,
            regressions: row_regs,
        });
    }

    let total_boards = rows.len();
    let passed_boards = rows.iter().filter(|r| r.passed).count();
    let regressed_boards = total_boards - passed_boards;
    let passed = regressed_boards == 0 && total_boards > 0;

    Ok(UiBenchDiffReport {
        format: UI_BENCH_DIFF_FORMAT.into(),
        version: UI_BENCH_DIFF_VERSION,
        verdict: if passed { "PASS" } else { "REGRESSION" }.into(),
        passed,
        config: cfg.clone(),
        total_boards,
        passed_boards,
        regressed_boards,
        rows,
        regressions: all_regressions,
    })
}

/// Compares two parsed `ui-doctor` / `ui-export-gates` JSON documents per board, failing closed
/// on forbidden `min` keys, malformed schemas, or metric regressions.
pub fn compare_ui_doctor_reports(
    before_json: &Value,
    after_json: &Value,
    cfg: &UiBenchDiffConfig,
) -> Result<UiBenchDiffReport, EspError> {
    let before = extract_samples_from_json(before_json, "before")?;
    let after = extract_samples_from_json(after_json, "after")?;
    compare_samples(before, after, cfg)
}

/// Compares two saved `ui-doctor --json` files OR `ui-export-gates` directories on disk,
/// rejecting path traversal, symlinks, malformed JSON, and forbidden `min` keys fail-closed.
pub fn compare_ui_doctor_paths(
    before_path: &Path,
    after_path: &Path,
    cfg: &UiBenchDiffConfig,
) -> Result<UiBenchDiffReport, EspError> {
    let before = load_samples_from_path(before_path, "before")?;
    let after = load_samples_from_path(after_path, "after")?;
    compare_samples(before, after, cfg)
}

/// Renders a crisp before/after Markdown regression table (strictly omitting `min`).
#[must_use]
pub fn render_ui_bench_diff_table(report: &UiBenchDiffReport) -> String {
    use std::fmt::Write as _;

    let fmt_d = |d: &Option<UiMetricDelta>, unit: &str| -> String {
        match d {
            Some(m) => {
                let sign = if m.delta >= 0.0 { "+" } else { "" };
                match m.delta_pct {
                    Some(pct) => {
                        let ps = if pct >= 0.0 { "+" } else { "" };
                        format!(
                            "{:.1}->{:.1}{unit} ({sign}{:.1}, {ps}{:.1}%)",
                            m.before, m.after, m.delta, pct
                        )
                    }
                    None => format!(
                        "{:.1}->{:.1}{unit} ({sign}{:.1})",
                        m.before, m.after, m.delta
                    ),
                }
            }
            None => "-".into(),
        }
    };

    let mut out = String::new();
    let _ = writeln!(
        out,
        "ui-bench-diff: {} ({}/{} boards passed; max_lat_reg={:.1}% max_fps_drop={:.1}%)",
        report.verdict,
        report.passed_boards,
        report.total_boards,
        report.config.max_latency_regression_pct,
        report.config.max_fps_drop_pct
    );
    let _ = writeln!(
        out,
        "| Board | Verdict | FPS | det AVG | det P50 | det P90 | det P99 | det MAX | loop P50 | loop P99 | loop MAX | Jitter MAX | Skew MAX% | Flips | Hdr RTT |"
    );
    let _ = writeln!(
        out,
        "|---|---|---|---|---|---|---|---|---|---|---|---|---|---:|---|"
    );
    for row in &report.rows {
        let flips = match &row.pose_flips {
            Some(f) => {
                let sign = if f.delta >= 0 { "+" } else { "" };
                format!("{}->{} ({sign}{})", f.before, f.after, f.delta)
            }
            None => "-".into(),
        };
        let safe_board = row.board.replace('|', "/");
        let _ = writeln!(
            out,
            "| `{safe_board}` | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {flips} | {} |",
            row.verdict,
            fmt_d(&row.fps, ""),
            fmt_d(&row.det_avg_ms, "ms"),
            fmt_d(&row.det_p50_ms, "ms"),
            fmt_d(&row.det_p90_ms, "ms"),
            fmt_d(&row.det_p99_ms, "ms"),
            fmt_d(&row.det_max_ms, "ms"),
            fmt_d(&row.loop_p50_ms, "ms"),
            fmt_d(&row.loop_p99_ms, "ms"),
            fmt_d(&row.loop_max_ms, "ms"),
            fmt_d(&row.jitter_max_px, "px"),
            fmt_d(&row.skew_max_pct, "%"),
            fmt_d(&row.browser_hdr_rtt_ms, "ms"),
        );
    }
    for r in &report.regressions {
        let _ = writeln!(out, "- REGRESSION: {r}");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample_doctor_doc(
        url: &str,
        fps: f64,
        det_max_ms: f64,
        jitter_max: f64,
        skew_max: f64,
        pose_flips: usize,
        hdr_rtt_ms: f64,
    ) -> Value {
        json!({
            "ok": true,
            "format": "atlas.esp-ui-doctor",
            "version": 1,
            "boards": [{
                "format": "atlas.esp-ui-doctor",
                "version": 1,
                "url": url,
                "passed": true,
                "checks": [
                    { "name": "ui-smoke", "passed": true, "summary": "ok" },
                    { "name": "ui-calib", "passed": true, "summary": "ok" },
                    { "name": "ui-record", "passed": true, "summary": "ok" }
                ],
                "telemetry": {
                    "fps": fps,
                    "det_avg_ms": det_max_ms * 0.6,
                    "det_p50_ms": det_max_ms * 0.58,
                    "det_p90_ms": det_max_ms * 0.8,
                    "det_p99_ms": det_max_ms * 0.92,
                    "det_max_ms": det_max_ms,
                    "loop_avg_ms": det_max_ms * 0.85,
                    "loop_p50_ms": det_max_ms * 0.82,
                    "loop_p90_ms": det_max_ms * 1.05,
                    "loop_p99_ms": det_max_ms * 1.18,
                    "loop_max_ms": det_max_ms * 1.25
                },
                "smoke": {
                    "url": url,
                    "passed": true,
                    "index_ok": true,
                    "index_bytes": 1024,
                    "index_gzip": true,
                    "browser_hdr_bytes": 520,
                    "browser_hdr_rtt_ms": hdr_rtt_ms,
                    "api_ok_count": 5,
                    "api_total": 5,
                    "preview_ok": true,
                    "preview_jpeg_bytes": 4096,
                    "concurrent_4_ok": true
                },
                "calibration": {
                    "url": url,
                    "camera_id": "cam0",
                    "width": 1280,
                    "height": 960,
                    "fx": 1177.4,
                    "fy": 1177.4,
                    "cx": 640.0,
                    "cy": 480.0,
                    "hfov_deg": 57.0,
                    "ok": true
                },
                "record": {
                    "format": "atlas.esp-ui-record",
                    "version": 1,
                    "url": url,
                    "frames_requested": 10,
                    "frames_ok": 10,
                    "unique_tag_ids": [1, 2],
                    "total_detections": 20,
                    "corner_jitter_px": {
                        "samples": 10,
                        "avg_px": jitter_max * 0.5,
                        "p50_px": jitter_max * 0.45,
                        "p90_px": jitter_max * 0.8,
                        "p99_px": jitter_max * 0.95,
                        "max_px": jitter_max
                    },
                    "opp_side_skew_pct": {
                        "samples": 10,
                        "avg_pct": skew_max * 0.5,
                        "p90_pct": skew_max * 0.8,
                        "max_pct": skew_max
                    },
                    "pose_flip_count": pose_flips,
                    "pose_pairs_checked": 9,
                    "passed": true
                }
            }]
        })
    }

    #[test]
    fn compares_speedup_pass_and_detects_max_latency_fps_jitter_and_flip_regressions() {
        let cfg = UiBenchDiffConfig::default();

        // 1. Clean speedup passes with exact negative det_max delta and positive FPS delta (zero min).
        let before = sample_doctor_doc("http://127.0.0.1:5810/", 32.0, 20.0, 2.4, 6.0, 0, 12.0);
        let after_fast = sample_doctor_doc("http://127.0.0.1:5810/", 38.0, 15.0, 1.8, 4.5, 0, 9.0);
        let pass_rep = compare_ui_doctor_reports(&before, &after_fast, &cfg).unwrap();
        assert!(pass_rep.passed);
        assert_eq!(pass_rep.verdict, "PASS");
        let row = &pass_rep.rows[0];
        assert_eq!(row.det_max_ms.as_ref().unwrap().delta, -5.0);
        assert_eq!(row.det_max_ms.as_ref().unwrap().delta_pct, Some(-25.0));
        assert_eq!(row.loop_max_ms.as_ref().unwrap().delta, -6.25);
        assert_eq!(row.loop_max_ms.as_ref().unwrap().delta_pct, Some(-25.0));
        assert_eq!(row.fps.as_ref().unwrap().delta, 6.0);
        let raw_json = serde_json::to_string(&pass_rep).unwrap();
        assert!(!raw_json.contains("\"min") && !raw_json.contains("_min"));
        let md = render_ui_bench_diff_table(&pass_rep);
        assert!(md.contains("ui-bench-diff: PASS"));
        assert!(md.contains("loop P50") && md.contains("loop P99") && md.contains("loop MAX"));
        assert!(!md.contains("| MIN |"));

        // 2b. Full-loop latency regression alone fails even when det MAX is unchanged.
        let mut loop_only_reg = before.clone();
        loop_only_reg["boards"][0]["telemetry"]["loop_max_ms"] = json!(30.0);
        let loop_reg_rep = compare_ui_doctor_reports(&before, &loop_only_reg, &cfg).unwrap();
        assert!(!loop_reg_rep.passed);
        assert!(
            loop_reg_rep
                .regressions
                .iter()
                .any(|r| r.contains("loop MAX"))
        );

        // 2. Regressed candidate (det MAX +15%, FPS -12.5%, Jitter MAX +1.6px, Pose Flips 0->2).
        let after_reg = sample_doctor_doc("http://127.0.0.1:5810/", 28.0, 23.0, 4.0, 8.0, 2, 14.0);
        let reg_rep = compare_ui_doctor_reports(&before, &after_reg, &cfg).unwrap();
        assert!(!reg_rep.passed);
        assert_eq!(reg_rep.verdict, "REGRESSION");
        assert_eq!(reg_rep.regressed_boards, 1);
        assert!(reg_rep.regressions.iter().any(|r| r.contains("det MAX")));
        assert!(
            reg_rep
                .regressions
                .iter()
                .any(|r| r.contains("FPS dropped"))
        );
        assert!(reg_rep.regressions.iter().any(|r| r.contains("pose flips")));
        assert!(reg_rep.regressions.iter().any(|r| r.contains("Jitter MAX")));

        // 3. Reject forbidden `min` keys fail-closed (both det_min and loop_min).
        let mut bad_min = before.clone();
        bad_min["boards"][0]["telemetry"]["det_min_ms"] = json!(1.0);
        assert!(compare_ui_doctor_reports(&bad_min, &after_fast, &cfg).is_err());
        let mut bad_loop_min = before.clone();
        bad_loop_min["boards"][0]["telemetry"]["loop_min_ms"] = json!(1.0);
        assert!(compare_ui_doctor_reports(&bad_loop_min, &after_fast, &cfg).is_err());

        // 4. Comparing two ui-export-gates directories works & detects MAX regression.
        let dir = tempfile::tempdir().unwrap();
        let g_before = dir.path().join("gates-before");
        let g_after = dir.path().join("gates-after");
        std::fs::create_dir_all(&g_before).unwrap();
        std::fs::create_dir_all(&g_after).unwrap();

        let write_gates = |d: &Path, det_max_us: u64, flips: u64| {
            std::fs::write(
                d.join(LINK_HEALTH_GATE_FILE),
                serde_json::to_string_pretty(&json!({
                    "targets": [{
                        "label": "mcu0",
                        "transport": "ethernet",
                        "rtt_us": { "avg_us": 2000, "p50_us": 1800, "p90_us": 2500, "p99_us": 3000, "max_us": 3200 },
                        "crc_errors": 0,
                        "loss_permille": 0,
                        "browser_hdr_rtt_us": 9000,
                        "api_ok_count": 5,
                        "api_total": 5,
                        "concurrent_burst_ok": true,
                        "preview_jpeg_bytes": 4096
                    }]
                }))
                .unwrap(),
            )
            .unwrap();
            std::fs::write(
                d.join(QUAD_STABILITY_GATE_FILE),
                serde_json::to_string_pretty(&json!({
                    "targets": [{
                        "label": "mcu0",
                        "frames_ok": 10,
                        "tags_observed": 4,
                        "corner_jitter_px": { "avg": 0.9, "p50": 0.8, "p90": 1.4, "p99": 1.7, "max": 1.9 },
                        "opp_side_skew_pct": { "avg": 2.0, "p90": 3.5, "max": 4.2 },
                        "pose_flip_count": flips,
                        "drift_events": 0,
                        "skew_rejects": 0
                    }]
                }))
                .unwrap(),
            )
            .unwrap();
            std::fs::write(
                d.join(FRAME_BUDGET_GATE_FILE),
                serde_json::to_string_pretty(&json!({
                    "targets": [{
                        "label": "mcu0",
                        "target_period_us": 33_333,
                        "detect_us": { "avg_us": det_max_us * 6 / 10, "p50_us": det_max_us * 6 / 10, "p90_us": det_max_us * 8 / 10, "p99_us": det_max_us * 9 / 10, "max_us": det_max_us },
                        "total_us": { "avg_us": det_max_us, "p50_us": det_max_us, "p90_us": det_max_us, "p99_us": det_max_us, "max_us": det_max_us },
                        "frames_total": 100,
                        "deadline_overruns": 0,
                        "camera_fault_state": "healthy",
                        "active_fault_mask": 0
                    }]
                }))
                .unwrap(),
            )
            .unwrap();
        };

        write_gates(&g_before, 20_000, 0);
        write_gates(&g_after, 16_000, 0);
        let dir_pass = compare_ui_doctor_paths(&g_before, &g_after, &cfg).unwrap();
        assert!(dir_pass.passed);
        assert_eq!(dir_pass.rows[0].det_max_ms.as_ref().unwrap().delta, -4.0);
        assert_eq!(dir_pass.rows[0].loop_max_ms.as_ref().unwrap().delta, -4.0);

        write_gates(&g_after, 24_000, 1);
        let dir_reg = compare_ui_doctor_paths(&g_before, &g_after, &cfg).unwrap();
        assert!(!dir_reg.passed);
        assert_eq!(dir_reg.verdict, "REGRESSION");

        // 5. Reject path traversal fail-closed.
        assert!(compare_ui_doctor_paths(Path::new("../escape.json"), &g_after, &cfg).is_err());
    }
}
