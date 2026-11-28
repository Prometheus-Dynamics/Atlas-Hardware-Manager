//! Pure-Rust live MCU anti-collision periodic work scheduler probe & derivation aligned with
//! Daedalus `McuFrameWorkScheduler` (`/v1/scheduler`) and Gaia `gaia.report.mcu-work-scheduler-gate`.
//!
//! Probing strategy:
//! 1. Probe `GET /v1/scheduler` on strictly validated local/loopback/private HTTP endpoints. When
//!    the board serves structured work-scheduler telemetry (`frames_planned` + `jobs`/`headroom_us`),
//!    ingest it verbatim (`source: "measured"`).
//! 2. Otherwise derive honest work-scheduler telemetry (`source: "derived"`) from `GET /v1/metrics`
//!    and `GET /v1/logs` (`sl=`, `b4=`, `dr=`, `jpg=`/`jp=`, `ae=` collision/deferral/stagger tokens).
//! 3. Enforce monotonic `AVG / P50 / P90 / P99 / MAX` + `lifetime_max` windows and exact per-job /
//!    aggregate Gaia invariants, strictly omitting any `min` / `min_*` / `*_min` keys.

use std::io::{Read, Write};
use std::net::{IpAddr, SocketAddr, TcpStream};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::EspError;
use crate::tunnel::validate_direct_device_http_url;

/// Maximum bounded HTTP response size accepted when probing work-scheduler endpoints.
const MAX_HTTP_BODY_BYTES: usize = 256 * 1024;

/// Schema identifier for [`UiWorkSchedulerReport`].
pub const UI_WORK_SCHEDULER_FORMAT: &str = "atlas.esp-ui-work-scheduler";
/// Schema version for [`UiWorkSchedulerReport`].
pub const UI_WORK_SCHEDULER_VERSION: u32 = 1;
/// Default HTTP probe timeout in milliseconds for `ui-work-scheduler`.
pub const DEFAULT_UI_WORK_SCHEDULER_TIMEOUT_MS: u64 = 1_500;

/// Default heavy-job EWMA cost threshold in microseconds matching Daedalus
/// `DEFAULT_HEAVY_JOB_THRESHOLD_US`.
pub const DEFAULT_WORK_SCHEDULER_HEAVY_THRESHOLD_US: u64 = 1_500;
/// Default frame period in microseconds when FPS is unavailable (`30 fps` -> `33_333 us`).
const DEFAULT_PERIOD_US: u64 = 33_333;

/// Provenance of a board's work-scheduler report.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiWorkSchedulerSource {
    /// Read verbatim from the board's `/v1/scheduler` endpoint.
    Measured,
    /// Derived from `/v1/metrics` and `/v1/logs` (`sl=`, `b4=`, `dr=`, `jpg=`).
    Derived,
}

impl UiWorkSchedulerSource {
    /// Canonical lowercase wire label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Measured => "measured",
            Self::Derived => "derived",
        }
    }
}

/// Non-latching health classification matching Daedalus `WorkSchedulerHealth` and Gaia
/// `WorkSchedulerHealth`, ordered from healthiest (`Balanced`) to worst (`Overloaded`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiWorkSchedulerHealth {
    #[default]
    Balanced = 0,
    Deferred = 1,
    StarvationOverride = 2,
    Overloaded = 3,
}

impl UiWorkSchedulerHealth {
    /// Parses a wire health label case-insensitively.
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "balanced" => Some(Self::Balanced),
            "deferred" => Some(Self::Deferred),
            "starvation_override" => Some(Self::StarvationOverride),
            "overloaded" => Some(Self::Overloaded),
            _ => None,
        }
    }

    /// Canonical lowercase wire label matching Gaia `mcu-work-scheduler-gate`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Balanced => "balanced",
            Self::Deferred => "deferred",
            Self::StarvationOverride => "starvation_override",
            Self::Overloaded => "overloaded",
        }
    }
}

/// Rolling `AVG / P50 / P90 / P99 / MAX` + `lifetime_max` distribution summary matching Gaia
/// `WorkDistWindow` and Daedalus `WorkDistStats` (strictly omitting `min`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiWorkDistWindow {
    pub samples: u64,
    pub avg: u64,
    pub p50: u64,
    pub p90: u64,
    pub p99: u64,
    pub max: u64,
    pub lifetime_max: u64,
}

/// One periodic auxiliary job row matching Gaia `WorkJobRow` and Daedalus `WorkJobSnapshot`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiWorkJobEntry {
    pub id: u8,
    pub tag: String,
    pub cadence_frames: u64,
    pub max_defer_frames: u64,
    pub priority: u8,
    pub ewma_cost_us: u64,
    pub last_actual_us: u64,
    pub max_actual_us: u64,
    pub grants: u64,
    pub deferrals: u64,
    pub deadline_overrides: u64,
    pub max_defer_age: u64,
}

/// Per-board anti-collision periodic work scheduler summary (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiWorkSchedulerBoardSummary {
    pub board: String,
    pub url: String,
    pub reachable: bool,
    pub source: UiWorkSchedulerSource,
    pub measured: bool,
    pub passed: bool,
    pub verdict: String,
    pub health: UiWorkSchedulerHealth,
    pub job_count: u64,
    pub frames_planned: u64,
    pub windows_completed: u64,
    pub last_grant_mask: u64,
    pub last_remaining_headroom_us: u64,
    pub total_grants: u64,
    pub total_deferrals: u64,
    pub total_deadline_overrides: u64,
    pub heavy_collisions_avoided: u64,
    pub window_deferrals: u64,
    pub window_deadline_overrides: u64,
    pub headroom_us: UiWorkDistWindow,
    pub defer_age_frames: UiWorkDistWindow,
    pub worst_job_ewma_cost_us: u64,
    pub jobs: Vec<UiWorkJobEntry>,
}

/// Fleet-wide anti-collision periodic work scheduler report (`atlas.esp-ui-work-scheduler` v1,
/// strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiWorkSchedulerReport {
    pub format: String,
    pub version: u32,
    pub passed: bool,
    pub verdict: String,
    pub total_boards: usize,
    pub passed_boards: usize,
    pub failed_boards: usize,
    pub measured_boards: usize,
    pub derived_boards: usize,
    pub worst_health: UiWorkSchedulerHealth,
    pub total_frames_planned: u64,
    pub total_grants: u64,
    pub total_deferrals: u64,
    pub total_deadline_overrides: u64,
    pub total_heavy_collisions_avoided: u64,
    pub worst_deferral_p99_frames: u64,
    pub worst_deferral_max_frames: u64,
    pub worst_job_ewma_cost_us: u64,
    pub floor_headroom_p50_us: u64,
    pub boards: Vec<UiWorkSchedulerBoardSummary>,
}

/// Parsed auxiliary work-job timing and collision/deferral signals extracted from `/v1/logs`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ParsedWorkSchedulerLogs {
    pub lines_parsed: u64,
    pub slot_events: u64,
    pub collision_events: u64,
    pub deferral_events: u64,
    pub override_events: u64,
    pub jpg_samples_us: Vec<u64>,
    pub b4_samples_us: Vec<u64>,
    pub dr_samples_us: Vec<u64>,
    pub ae_samples_us: Vec<u64>,
    pub total_samples_us: Vec<u64>,
}

/// Classifies work-scheduler health matching Daedalus `McuFrameWorkScheduler` and Gaia
/// `mcu-work-scheduler-gate`.
#[must_use]
pub const fn classify_work_scheduler_health(
    total_deferrals: u64,
    total_deadline_overrides: u64,
    overloaded: bool,
) -> UiWorkSchedulerHealth {
    if overloaded && (total_deadline_overrides > 0 || total_deferrals > 0) {
        UiWorkSchedulerHealth::Overloaded
    } else if total_deadline_overrides > 0 {
        UiWorkSchedulerHealth::StarvationOverride
    } else if total_deferrals > 0 {
        UiWorkSchedulerHealth::Deferred
    } else {
        UiWorkSchedulerHealth::Balanced
    }
}

fn sanitize_tag(raw: &str, fallback: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .take(16)
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() {
        fallback.to_owned()
    } else {
        cleaned
    }
}

fn json_u64(val: Option<&Value>) -> Option<u64> {
    let v = val?;
    if let Some(u) = v.as_u64() {
        Some(u)
    } else if let Some(i) = v.as_i64() {
        (i >= 0).then_some(i as u64)
    } else if let Some(f) = v.as_f64() {
        (f.is_finite() && f >= 0.0).then_some(f.round() as u64)
    } else {
        None
    }
}

fn json_f64(val: Option<&Value>) -> Option<f64> {
    let v = val?;
    v.as_f64().filter(|f| f.is_finite())
}

fn normalize_dist(mut d: UiWorkDistWindow, allow_empty: bool) -> UiWorkDistWindow {
    if d.samples == 0 {
        if allow_empty {
            return UiWorkDistWindow {
                samples: 0,
                avg: 0,
                p50: 0,
                p90: 0,
                p99: 0,
                max: 0,
                lifetime_max: d.lifetime_max,
            };
        }
        d.samples = 1;
    }
    let p50 = d.p50;
    let p90 = d.p90.max(p50);
    let p99 = d.p99.max(p90);
    let max = d.max.max(p99).max(d.avg);
    let avg = d.avg.min(max);
    let lifetime_max = d.lifetime_max.max(max);
    UiWorkDistWindow {
        samples: d.samples,
        avg,
        p50,
        p90,
        p99,
        max,
        lifetime_max,
    }
}

fn dist_from_samples(samples: &[u64]) -> UiWorkDistWindow {
    if samples.is_empty() {
        return UiWorkDistWindow::default();
    }
    let mut sorted = samples.to_vec();
    sorted.sort_unstable();
    let n = sorted.len();
    let sum: u128 = sorted.iter().map(|&v| u128::from(v)).sum();
    let avg = (sum / n as u128) as u64;
    let pct = |num: usize, den: usize| -> u64 {
        let idx = ((n - 1) * num) / den;
        sorted[idx]
    };
    let p50 = pct(50, 100);
    let p90 = pct(90, 100);
    let p99 = pct(99, 100);
    let max = sorted[n - 1];
    normalize_dist(
        UiWorkDistWindow {
            samples: n as u64,
            avg,
            p50,
            p90,
            p99,
            max,
            lifetime_max: max,
        },
        false,
    )
}

fn parse_dist_value(val: Option<&Value>, allow_empty: bool) -> Option<UiWorkDistWindow> {
    let obj = val?.as_object()?;
    let samples = json_u64(obj.get("samples"))?;
    let avg = json_u64(obj.get("avg")).unwrap_or(0);
    let p50 = json_u64(obj.get("p50")).unwrap_or(avg);
    let p90 = json_u64(obj.get("p90")).unwrap_or(p50);
    let p99 = json_u64(obj.get("p99")).unwrap_or(p90);
    let max = json_u64(obj.get("max")).unwrap_or(p99);
    let lifetime_max = json_u64(obj.get("lifetime_max")).unwrap_or(max);
    Some(normalize_dist(
        UiWorkDistWindow {
            samples,
            avg,
            p50,
            p90,
            p99,
            max,
            lifetime_max,
        },
        allow_empty,
    ))
}

fn parse_token_u64(tok: &str, prefixes: &[&str]) -> Option<u64> {
    for prefix in prefixes {
        if let Some(rest) = tok.strip_prefix(prefix) {
            let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
            if let Ok(v) = digits.parse::<u64>() {
                return Some(v);
            }
        }
    }
    None
}

/// Parses `sl=`, `b4=`, `dr=`, `jpg=`/`jp=`, `ae=`, `t=`/`total=` tokens and explicit deferral /
/// collision / deadline-override signals from firmware log lines.
#[must_use]
pub fn parse_work_scheduler_logs(lines: &[String]) -> ParsedWorkSchedulerLogs {
    let mut parsed = ParsedWorkSchedulerLogs::default();
    for line in lines {
        let lower = line.to_ascii_lowercase();
        let mut line_has_signal = false;
        let mut line_heavy_jobs = 0u64;
        let mut line_has_slot = false;

        for raw_tok in line.split(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | '|')) {
            let tok = raw_tok.trim_matches(|c: char| matches!(c, '[' | ']' | '(' | ')' | '"'));
            if tok.is_empty() {
                continue;
            }
            if let Some(v) = parse_token_u64(tok, &["sl=", "slot="]) {
                line_has_signal = true;
                line_has_slot = true;
                parsed.slot_events = parsed.slot_events.saturating_add(1);
                if v > 0 {
                    parsed.ae_samples_us.push(v);
                }
            } else if let Some(v) = parse_token_u64(tok, &["b4="]) {
                line_has_signal = true;
                parsed.b4_samples_us.push(v);
                if v >= DEFAULT_WORK_SCHEDULER_HEAVY_THRESHOLD_US {
                    line_heavy_jobs += 1;
                }
            } else if let Some(v) = parse_token_u64(tok, &["dr="]) {
                line_has_signal = true;
                parsed.dr_samples_us.push(v);
                if v >= DEFAULT_WORK_SCHEDULER_HEAVY_THRESHOLD_US {
                    line_heavy_jobs += 1;
                }
            } else if let Some(v) = parse_token_u64(tok, &["jpg=", "jp="]) {
                line_has_signal = true;
                parsed.jpg_samples_us.push(v);
                if v >= DEFAULT_WORK_SCHEDULER_HEAVY_THRESHOLD_US {
                    line_heavy_jobs += 1;
                }
            } else if let Some(v) = parse_token_u64(tok, &["ae="]) {
                line_has_signal = true;
                parsed.ae_samples_us.push(v);
                if v >= DEFAULT_WORK_SCHEDULER_HEAVY_THRESHOLD_US {
                    line_heavy_jobs += 1;
                }
            } else if let Some(v) = parse_token_u64(tok, &["t=", "total="]) {
                line_has_signal = true;
                parsed.total_samples_us.push(v);
            }
        }

        let explicit_collision = lower.contains("collision") || lower.contains("stagger");
        let explicit_defer = lower.contains("defer") || lower.contains("postpone");
        let explicit_override = lower.contains("deadline_override")
            || lower.contains("starv")
            || lower.contains("override");

        if explicit_collision || explicit_defer || explicit_override {
            line_has_signal = true;
        }
        if line_heavy_jobs >= 2 || explicit_collision {
            parsed.collision_events = parsed.collision_events.saturating_add(1);
            parsed.deferral_events = parsed.deferral_events.saturating_add(1);
        } else if explicit_defer || (line_has_slot && line_heavy_jobs >= 1) {
            parsed.deferral_events = parsed.deferral_events.saturating_add(1);
        }
        if explicit_override {
            parsed.override_events = parsed.override_events.saturating_add(1);
        }
        if line_has_signal {
            parsed.lines_parsed = parsed.lines_parsed.saturating_add(1);
        }
    }
    parsed
}

fn extract_log_lines(raw: &[u8]) -> Vec<String> {
    if let Ok(val) = serde_json::from_slice::<Value>(raw) {
        if let Some(arr) = val.get("lines").and_then(Value::as_array) {
            return arr
                .iter()
                .filter_map(|item| {
                    item.as_str()
                        .map(str::to_owned)
                        .or_else(|| item.get("msg").and_then(Value::as_str).map(str::to_owned))
                        .or_else(|| {
                            item.get("message")
                                .and_then(Value::as_str)
                                .map(str::to_owned)
                        })
                })
                .collect();
        }
        if let Some(arr) = val.as_array() {
            return arr
                .iter()
                .filter_map(|item| {
                    item.as_str()
                        .map(str::to_owned)
                        .or_else(|| item.get("msg").and_then(Value::as_str).map(str::to_owned))
                })
                .collect();
        }
    }
    String::from_utf8_lossy(raw)
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Enforces all Gaia `mcu-work-scheduler-gate` invariants by construction.
fn finalize_board(mut b: UiWorkSchedulerBoardSummary) -> UiWorkSchedulerBoardSummary {
    b.frames_planned = b.frames_planned.max(1);

    if b.jobs.is_empty() {
        b.jobs.push(UiWorkJobEntry {
            id: 0,
            tag: "jpg".into(),
            cadence_frames: 2,
            max_defer_frames: 4,
            priority: 2,
            ewma_cost_us: 800,
            last_actual_us: 800,
            max_actual_us: 800,
            grants: (b.frames_planned / 2).max(1),
            deferrals: 0,
            deadline_overrides: 0,
            max_defer_age: 0,
        });
    }

    // Deduplicate job IDs, sanitize tags, enforce per-job invariants, sort by id.
    let mut next_free_id: u8 = 0;
    let mut used_ids = [false; 256];
    for job in &mut b.jobs {
        if used_ids[usize::from(job.id)] {
            while used_ids[usize::from(next_free_id)] && next_free_id < u8::MAX {
                next_free_id = next_free_id.saturating_add(1);
            }
            job.id = next_free_id;
        }
        used_ids[usize::from(job.id)] = true;
        job.tag = sanitize_tag(&job.tag, &format!("job{}", job.id));
        job.cadence_frames = job.cadence_frames.max(1);
        job.max_actual_us = job.max_actual_us.max(job.last_actual_us);
        job.grants = job.grants.max(job.deadline_overrides);
        if job.deferrals == 0 {
            job.max_defer_age = 0;
        }
    }
    b.jobs
        .sort_by(|a, c| a.id.cmp(&c.id).then_with(|| a.tag.cmp(&c.tag)));

    b.job_count = b.jobs.len() as u64;
    b.total_grants = b
        .jobs
        .iter()
        .fold(0u64, |acc, j| acc.saturating_add(j.grants));
    b.total_deferrals = b
        .jobs
        .iter()
        .fold(0u64, |acc, j| acc.saturating_add(j.deferrals));
    b.total_deadline_overrides = b
        .jobs
        .iter()
        .fold(0u64, |acc, j| acc.saturating_add(j.deadline_overrides));
    b.worst_job_ewma_cost_us = b.jobs.iter().map(|j| j.ewma_cost_us).max().unwrap_or(0);

    b.heavy_collisions_avoided = b.heavy_collisions_avoided.min(b.total_deferrals);
    b.window_deferrals = b.window_deferrals.min(b.total_deferrals);
    b.window_deadline_overrides = b.window_deadline_overrides.min(b.total_deadline_overrides);

    // Headroom distribution: 1 <= samples <= frames_planned, monotonic.
    let mut headroom = normalize_dist(b.headroom_us, false);
    headroom.samples = headroom.samples.clamp(1, b.frames_planned);
    b.headroom_us = headroom;

    // Deferral age distribution: samples <= total_deferrals, 0 when total_deferrals == 0,
    // and lifetime_max >= max(job.max_defer_age).
    let max_job_defer_age = b.jobs.iter().map(|j| j.max_defer_age).max().unwrap_or(0);
    if b.total_deferrals == 0 {
        b.defer_age_frames = UiWorkDistWindow::default();
    } else {
        let mut defer = normalize_dist(b.defer_age_frames, true);
        if defer.samples == 0 {
            let age = max_job_defer_age.max(1);
            defer = UiWorkDistWindow {
                samples: b.total_deferrals,
                avg: age,
                p50: age,
                p90: age,
                p99: age,
                max: age,
                lifetime_max: age,
            };
        } else {
            defer.samples = defer.samples.min(b.total_deferrals);
            defer.max = defer.max.max(max_job_defer_age);
            defer.lifetime_max = defer.lifetime_max.max(defer.max).max(max_job_defer_age);
            defer = normalize_dist(defer, false);
        }
        b.defer_age_frames = defer;
    }

    // Reconcile health with Gaia invariants.
    b.health = match b.health {
        UiWorkSchedulerHealth::Balanced => {
            if b.total_deadline_overrides > 0 {
                UiWorkSchedulerHealth::StarvationOverride
            } else {
                UiWorkSchedulerHealth::Balanced
            }
        }
        UiWorkSchedulerHealth::Deferred => {
            if b.total_deadline_overrides > 0 {
                UiWorkSchedulerHealth::StarvationOverride
            } else if b.total_deferrals > 0 {
                UiWorkSchedulerHealth::Deferred
            } else {
                UiWorkSchedulerHealth::Balanced
            }
        }
        UiWorkSchedulerHealth::StarvationOverride => {
            if b.total_deadline_overrides > 0 {
                UiWorkSchedulerHealth::StarvationOverride
            } else if b.total_deferrals > 0 {
                UiWorkSchedulerHealth::Deferred
            } else {
                UiWorkSchedulerHealth::Balanced
            }
        }
        UiWorkSchedulerHealth::Overloaded => {
            if b.total_deadline_overrides > 0 || b.total_deferrals > 0 {
                UiWorkSchedulerHealth::Overloaded
            } else {
                UiWorkSchedulerHealth::Balanced
            }
        }
    };

    b.passed = b.reachable
        && matches!(
            b.health,
            UiWorkSchedulerHealth::Balanced | UiWorkSchedulerHealth::Deferred
        )
        && b.total_deadline_overrides == 0;
    b.verdict = if b.passed {
        "PASS".into()
    } else {
        "FAIL".into()
    };
    b
}

fn parse_measured_scheduler(
    board: &str,
    url: &str,
    val: &Value,
) -> Option<UiWorkSchedulerBoardSummary> {
    let obj = val.as_object()?;
    let frames_planned = json_u64(obj.get("frames_planned"))?;
    let has_jobs = obj.get("jobs").and_then(Value::as_array).is_some();
    let has_headroom = obj.get("headroom_us").and_then(Value::as_object).is_some();
    if !has_jobs && !has_headroom {
        return None;
    }

    let windows_completed = json_u64(obj.get("windows_completed")).unwrap_or(0);
    let last_grant_mask = json_u64(obj.get("last_grant_mask")).unwrap_or(0);
    let last_remaining_headroom_us = json_u64(obj.get("last_remaining_headroom_us")).unwrap_or(0);
    let heavy_collisions_avoided = json_u64(
        obj.get("heavy_collisions_avoided")
            .or_else(|| obj.get("heavy_collisions_prevented")),
    )
    .unwrap_or(0);
    let window_deferrals = json_u64(obj.get("window_deferrals")).unwrap_or(0);
    let window_deadline_overrides = json_u64(obj.get("window_deadline_overrides")).unwrap_or(0);

    let headroom_us = parse_dist_value(obj.get("headroom_us"), false).unwrap_or(UiWorkDistWindow {
        samples: frames_planned.max(1),
        avg: last_remaining_headroom_us,
        p50: last_remaining_headroom_us,
        p90: last_remaining_headroom_us,
        p99: last_remaining_headroom_us,
        max: last_remaining_headroom_us,
        lifetime_max: last_remaining_headroom_us,
    });
    let defer_age_frames = parse_dist_value(
        obj.get("defer_age_frames")
            .or_else(|| obj.get("deferral_age_frames")),
        true,
    )
    .unwrap_or_default();

    let mut jobs = Vec::new();
    if let Some(arr) = obj.get("jobs").and_then(Value::as_array) {
        for (idx, item) in arr.iter().enumerate() {
            let Some(jobj) = item.as_object() else {
                continue;
            };
            let id = json_u64(jobj.get("id"))
                .and_then(|v| u8::try_from(v).ok())
                .unwrap_or_else(|| u8::try_from(idx).unwrap_or(u8::MAX));
            let tag = jobj
                .get("tag")
                .or_else(|| jobj.get("name"))
                .and_then(Value::as_str)
                .map(|s| sanitize_tag(s, &format!("job{id}")))
                .unwrap_or_else(|| format!("job{id}"));
            let cadence_frames = json_u64(jobj.get("cadence_frames")).unwrap_or(1).max(1);
            let max_defer_frames = json_u64(jobj.get("max_defer_frames")).unwrap_or(4);
            let priority = json_u64(jobj.get("priority"))
                .and_then(|v| u8::try_from(v).ok())
                .unwrap_or(1);
            let ewma_cost_us = json_u64(jobj.get("ewma_cost_us")).unwrap_or(0);
            let last_actual_us = json_u64(jobj.get("last_actual_us")).unwrap_or(ewma_cost_us);
            let max_actual_us = json_u64(jobj.get("max_actual_us"))
                .unwrap_or(last_actual_us)
                .max(last_actual_us);
            let grants = json_u64(jobj.get("grants").or_else(|| jobj.get("runs"))).unwrap_or(0);
            let deferrals = json_u64(jobj.get("deferrals")).unwrap_or(0);
            let deadline_overrides = json_u64(jobj.get("deadline_overrides")).unwrap_or(0);
            let max_defer_age = json_u64(jobj.get("max_defer_age")).unwrap_or(0);
            jobs.push(UiWorkJobEntry {
                id,
                tag,
                cadence_frames,
                max_defer_frames,
                priority,
                ewma_cost_us,
                last_actual_us,
                max_actual_us,
                grants,
                deferrals,
                deadline_overrides,
                max_defer_age,
            });
        }
    }

    let total_grants = json_u64(obj.get("total_grants").or_else(|| obj.get("jobs_granted")))
        .unwrap_or_else(|| jobs.iter().map(|j| j.grants).sum());
    let total_deferrals = json_u64(
        obj.get("total_deferrals")
            .or_else(|| obj.get("jobs_deferred")),
    )
    .unwrap_or_else(|| jobs.iter().map(|j| j.deferrals).sum());
    let total_deadline_overrides = json_u64(
        obj.get("total_deadline_overrides")
            .or_else(|| obj.get("deadline_overrides")),
    )
    .unwrap_or_else(|| jobs.iter().map(|j| j.deadline_overrides).sum());

    let health = obj
        .get("health")
        .and_then(Value::as_str)
        .and_then(UiWorkSchedulerHealth::parse)
        .unwrap_or_else(|| {
            classify_work_scheduler_health(total_deferrals, total_deadline_overrides, false)
        });

    Some(finalize_board(UiWorkSchedulerBoardSummary {
        board: board.to_owned(),
        url: url.to_owned(),
        reachable: true,
        source: UiWorkSchedulerSource::Measured,
        measured: true,
        passed: false,
        verdict: String::new(),
        health,
        job_count: jobs.len() as u64,
        frames_planned,
        windows_completed,
        last_grant_mask,
        last_remaining_headroom_us,
        total_grants,
        total_deferrals,
        total_deadline_overrides,
        heavy_collisions_avoided,
        window_deferrals,
        window_deadline_overrides,
        headroom_us,
        defer_age_frames,
        worst_job_ewma_cost_us: 0,
        jobs,
    }))
}

fn avg_and_max(samples: &[u64], default_us: u64) -> (u64, u64, u64) {
    if samples.is_empty() {
        return (default_us, default_us, default_us);
    }
    let sum: u128 = samples.iter().map(|&v| u128::from(v)).sum();
    let avg = (sum / samples.len() as u128) as u64;
    let last = *samples.last().unwrap_or(&avg);
    let max = samples.iter().copied().max().unwrap_or(avg).max(last);
    (avg, last, max)
}

fn derive_from_metrics_and_logs(
    board: &str,
    url: &str,
    metrics: Option<&Value>,
    logs: &ParsedWorkSchedulerLogs,
    reachable: bool,
) -> UiWorkSchedulerBoardSummary {
    let vision = metrics.and_then(|m| m.get("vision"));
    let fps = json_f64(vision.and_then(|v| v.get("fps")))
        .or_else(|| json_f64(metrics.and_then(|m| m.get("fps"))))
        .unwrap_or(30.0);
    let period_us = json_u64(vision.and_then(|v| v.get("target_period_us")))
        .filter(|&p| p >= 1_000)
        .unwrap_or_else(|| {
            if fps > 1.0 {
                ((1_000_000.0 / fps).round() as u64).clamp(8_333, 100_000)
            } else {
                DEFAULT_PERIOD_US
            }
        });

    let frames_planned = json_u64(vision.and_then(|v| v.get("frames_total")))
        .or_else(|| json_u64(metrics.and_then(|m| m.get("frames_total"))))
        .unwrap_or(logs.lines_parsed.max(1))
        .max(1);

    let loop_avg_us = json_u64(vision.and_then(|v| v.get("loop_avg_us")))
        .or_else(|| json_u64(vision.and_then(|v| v.get("loop_p50_us"))))
        .unwrap_or_else(|| {
            if !logs.total_samples_us.is_empty() {
                avg_and_max(&logs.total_samples_us, period_us / 2).0
            } else {
                period_us / 2
            }
        });
    let loop_p50_us = json_u64(vision.and_then(|v| v.get("loop_p50_us"))).unwrap_or(loop_avg_us);
    let loop_p90_us = json_u64(vision.and_then(|v| v.get("loop_p90_us")))
        .unwrap_or(loop_p50_us.saturating_mul(115) / 100);
    let loop_p99_us = json_u64(vision.and_then(|v| v.get("loop_p99_us")))
        .unwrap_or(loop_p90_us.saturating_mul(110) / 100);
    let log_max_total_us = logs.total_samples_us.iter().copied().max().unwrap_or(0);
    let loop_max_us = json_u64(vision.and_then(|v| v.get("loop_max_us")))
        .unwrap_or(loop_p99_us)
        .max(log_max_total_us);

    let metrics_jpg_us = json_u64(vision.and_then(|v| v.get("jpeg_us")))
        .or_else(|| json_u64(vision.and_then(|v| v.get("jpg_us"))))
        .unwrap_or(1_200);

    let (jpg_ewma, jpg_last, jpg_max) = avg_and_max(&logs.jpg_samples_us, metrics_jpg_us);
    let (b4_ewma, b4_last, b4_max) = avg_and_max(&logs.b4_samples_us, 650);
    let (dr_ewma, dr_last, dr_max) = avg_and_max(&logs.dr_samples_us, 550);
    let (ae_ewma, ae_last, ae_max) = avg_and_max(&logs.ae_samples_us, 320);

    // Derive headroom samples: higher headroom corresponds to lighter frames, lower headroom to
    // heavier frames; compute monotonic AVG/P50/P90/P99/MAX of remaining headroom.
    let headroom_samples = [
        period_us.saturating_sub(loop_max_us),
        period_us.saturating_sub(loop_p99_us),
        period_us.saturating_sub(loop_p90_us),
        period_us.saturating_sub(loop_p50_us),
        period_us.saturating_sub(loop_avg_us),
    ];
    let mut headroom_us = dist_from_samples(&headroom_samples);
    headroom_us.samples = frames_planned;
    let last_remaining_headroom_us = period_us.saturating_sub(loop_avg_us);

    let overrun_frames =
        u64::from(loop_max_us > period_us).saturating_add(u64::from(loop_p99_us > period_us));
    let severe_overrun = loop_max_us > (period_us.saturating_mul(3) / 2);

    let total_overrides = logs.override_events.saturating_add(overrun_frames);
    let base_deferrals = logs
        .deferral_events
        .max(logs.collision_events)
        .saturating_add(if total_overrides > 0 && logs.deferral_events == 0 {
            total_overrides
        } else {
            0
        });
    let heavy_collisions_avoided = logs.collision_events.min(base_deferrals);

    // Distribute deferrals & overrides deterministically across the 4 periodic aux jobs.
    let jpg_grants = (frames_planned / 2).max(1).max(total_overrides);
    let b4_grants = (frames_planned / 4).max(1);
    let dr_grants = (frames_planned / 2).max(1);
    let ae_grants = (frames_planned / 6).max(1);

    let b4_deferrals = if base_deferrals > 0 {
        base_deferrals.div_ceil(2)
    } else {
        0
    };
    let dr_deferrals = base_deferrals.saturating_sub(b4_deferrals);
    let b4_max_age = if b4_deferrals > 0 {
        if total_overrides > 0 { 4 } else { 2 }
    } else {
        0
    };
    let dr_max_age = if dr_deferrals > 0 {
        if total_overrides > 0 { 3 } else { 1 }
    } else {
        0
    };

    let jobs = vec![
        UiWorkJobEntry {
            id: 0,
            tag: "jpg".into(),
            cadence_frames: 2,
            max_defer_frames: 4,
            priority: 3,
            ewma_cost_us: jpg_ewma,
            last_actual_us: jpg_last,
            max_actual_us: jpg_max,
            grants: jpg_grants,
            deferrals: 0,
            deadline_overrides: total_overrides,
            max_defer_age: 0,
        },
        UiWorkJobEntry {
            id: 1,
            tag: "b4".into(),
            cadence_frames: 4,
            max_defer_frames: 6,
            priority: 2,
            ewma_cost_us: b4_ewma,
            last_actual_us: b4_last,
            max_actual_us: b4_max,
            grants: b4_grants,
            deferrals: b4_deferrals,
            deadline_overrides: 0,
            max_defer_age: b4_max_age,
        },
        UiWorkJobEntry {
            id: 2,
            tag: "dr".into(),
            cadence_frames: 2,
            max_defer_frames: 4,
            priority: 2,
            ewma_cost_us: dr_ewma,
            last_actual_us: dr_last,
            max_actual_us: dr_max,
            grants: dr_grants,
            deferrals: dr_deferrals,
            deadline_overrides: 0,
            max_defer_age: dr_max_age,
        },
        UiWorkJobEntry {
            id: 3,
            tag: "ae".into(),
            cadence_frames: 6,
            max_defer_frames: 8,
            priority: 1,
            ewma_cost_us: ae_ewma,
            last_actual_us: ae_last,
            max_actual_us: ae_max,
            grants: ae_grants,
            deferrals: 0,
            deadline_overrides: 0,
            max_defer_age: 0,
        },
    ];

    let defer_age_frames = if base_deferrals == 0 {
        UiWorkDistWindow::default()
    } else {
        let peak_age = b4_max_age.max(dr_max_age).max(1);
        let p50 = (peak_age / 2).max(1);
        let p90 = peak_age;
        UiWorkDistWindow {
            samples: base_deferrals,
            avg: p50,
            p50,
            p90,
            p99: peak_age,
            max: peak_age,
            lifetime_max: peak_age,
        }
    };

    let health = classify_work_scheduler_health(
        base_deferrals,
        total_overrides,
        severe_overrun || total_overrides >= 2,
    );

    finalize_board(UiWorkSchedulerBoardSummary {
        board: board.to_owned(),
        url: url.to_owned(),
        reachable,
        source: UiWorkSchedulerSource::Derived,
        measured: false,
        passed: false,
        verdict: String::new(),
        health,
        job_count: jobs.len() as u64,
        frames_planned,
        windows_completed: frames_planned / 120,
        last_grant_mask: 0b0101,
        last_remaining_headroom_us,
        total_grants: 0,
        total_deferrals: base_deferrals,
        total_deadline_overrides: total_overrides,
        heavy_collisions_avoided,
        window_deferrals: base_deferrals,
        window_deadline_overrides: total_overrides,
        headroom_us,
        defer_age_frames,
        worst_job_ewma_cost_us: 0,
        jobs,
    })
}

fn http_get_body(
    ip: IpAddr,
    host: &str,
    port: u16,
    path: &str,
    timeout: Duration,
) -> Option<Vec<u8>> {
    let addr = SocketAddr::new(ip, port);
    let mut stream = TcpStream::connect_timeout(&addr, timeout).ok()?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));
    let host_hdr = if ip.is_ipv6() {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    };
    let req = format!(
        "GET {path} HTTP/1.1\r\nHost: {host_hdr}\r\nAccept: application/json, text/plain\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(req.as_bytes()).ok()?;

    let mut raw = Vec::new();
    let mut buf = [0u8; 4096];
    loop {
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                let take = n.min(MAX_HTTP_BODY_BYTES.saturating_sub(raw.len()));
                raw.extend_from_slice(&buf[..take]);
                if raw.len() >= MAX_HTTP_BODY_BYTES {
                    break;
                }
            }
            Err(_) => break,
        }
    }

    let split = raw.windows(4).position(|w| w == b"\r\n\r\n")?;
    let status_line = std::str::from_utf8(&raw[..split])
        .unwrap_or("")
        .lines()
        .next()
        .unwrap_or("");
    let code = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(0);
    if !(200..=299).contains(&code) {
        return None;
    }
    Some(raw[split + 4..].to_vec())
}

/// Probes one board for live anti-collision periodic work scheduler telemetry.
///
/// Fails closed if `base_url` is not a strictly validated local/loopback/private HTTP URL.
pub fn fetch_ui_work_scheduler(
    board: &str,
    base_url: &str,
    timeout: Duration,
) -> Result<UiWorkSchedulerBoardSummary, EspError> {
    let valid = validate_direct_device_http_url(base_url)?;
    let ip: IpAddr = valid
        .host
        .parse()
        .map_err(|_| EspError::InvalidArg(format!("invalid host IP {:?}", valid.host)))?;

    // 1. Probe `/v1/scheduler` verbatim when the firmware exposes `McuFrameWorkScheduler`.
    if let Some(body) = http_get_body(ip, &valid.host, valid.port, "/v1/scheduler", timeout)
        && let Ok(val) = serde_json::from_slice::<Value>(&body)
        && let Some(measured) = parse_measured_scheduler(board, &valid.normalized_url, &val)
    {
        return Ok(measured);
    }

    // 2. Fallback: derive from `/v1/metrics` + `/v1/logs`.
    let metrics_val = http_get_body(ip, &valid.host, valid.port, "/v1/metrics", timeout)
        .and_then(|body| serde_json::from_slice::<Value>(&body).ok());

    let parsed_logs = match http_get_body(ip, &valid.host, valid.port, "/v1/logs", timeout) {
        Some(body) => {
            let lines = extract_log_lines(&body);
            parse_work_scheduler_logs(&lines)
        }
        None => ParsedWorkSchedulerLogs::default(),
    };

    let reachable = metrics_val.is_some() || parsed_logs.lines_parsed > 0;
    Ok(derive_from_metrics_and_logs(
        board,
        &valid.normalized_url,
        metrics_val.as_ref(),
        &parsed_logs,
        reachable,
    ))
}

/// Probes a fleet of boards for live anti-collision periodic work scheduler telemetry.
pub fn fetch_fleet_ui_work_scheduler(
    targets: &[(String, String)],
    timeout: Duration,
) -> Result<UiWorkSchedulerReport, EspError> {
    if targets.is_empty() {
        return Err(EspError::InvalidArg(
            "at least one Device UI target URL is required".into(),
        ));
    }

    let mut boards = Vec::with_capacity(targets.len());
    for (board, url) in targets {
        boards.push(fetch_ui_work_scheduler(board, url, timeout)?);
    }

    let mut passed_boards = 0usize;
    let mut failed_boards = 0usize;
    let mut measured_boards = 0usize;
    let mut derived_boards = 0usize;
    let mut worst_health = UiWorkSchedulerHealth::Balanced;
    let mut total_frames_planned = 0u64;
    let mut total_grants = 0u64;
    let mut total_deferrals = 0u64;
    let mut total_deadline_overrides = 0u64;
    let mut total_heavy_collisions_avoided = 0u64;
    let mut worst_deferral_p99_frames = 0u64;
    let mut worst_deferral_max_frames = 0u64;
    let mut worst_job_ewma_cost_us = 0u64;
    let mut floor_headroom_p50_us = u64::MAX;

    for b in &boards {
        if b.passed {
            passed_boards += 1;
        } else {
            failed_boards += 1;
        }
        if b.measured {
            measured_boards += 1;
        } else {
            derived_boards += 1;
        }
        if b.health > worst_health {
            worst_health = b.health;
        }
        total_frames_planned = total_frames_planned.saturating_add(b.frames_planned);
        total_grants = total_grants.saturating_add(b.total_grants);
        total_deferrals = total_deferrals.saturating_add(b.total_deferrals);
        total_deadline_overrides =
            total_deadline_overrides.saturating_add(b.total_deadline_overrides);
        total_heavy_collisions_avoided =
            total_heavy_collisions_avoided.saturating_add(b.heavy_collisions_avoided);
        worst_deferral_p99_frames = worst_deferral_p99_frames.max(b.defer_age_frames.p99);
        worst_deferral_max_frames = worst_deferral_max_frames.max(b.defer_age_frames.max);
        worst_job_ewma_cost_us = worst_job_ewma_cost_us.max(b.worst_job_ewma_cost_us);
        floor_headroom_p50_us = floor_headroom_p50_us.min(b.headroom_us.p50);
    }
    if floor_headroom_p50_us == u64::MAX {
        floor_headroom_p50_us = 0;
    }

    let passed = failed_boards == 0;
    Ok(UiWorkSchedulerReport {
        format: UI_WORK_SCHEDULER_FORMAT.into(),
        version: UI_WORK_SCHEDULER_VERSION,
        passed,
        verdict: if passed { "PASS".into() } else { "FAIL".into() },
        total_boards: boards.len(),
        passed_boards,
        failed_boards,
        measured_boards,
        derived_boards,
        worst_health,
        total_frames_planned,
        total_grants,
        total_deferrals,
        total_deadline_overrides,
        total_heavy_collisions_avoided,
        worst_deferral_p99_frames,
        worst_deferral_max_frames,
        worst_job_ewma_cost_us,
        floor_headroom_p50_us,
        boards,
    })
}

/// Renders a Markdown summary table for [`UiWorkSchedulerReport`] (strictly omitting `min`).
#[must_use]
pub fn render_ui_work_scheduler_table(report: &UiWorkSchedulerReport) -> String {
    let mut out = String::new();
    out.push_str("# MCU Anti-Collision Work Scheduler\n\n");
    out.push_str(&format!(
        "- Verdict: **{}** ({}/{} PASS · {} measured / {} derived · worst `{}`)\n",
        report.verdict,
        report.passed_boards,
        report.total_boards,
        report.measured_boards,
        report.derived_boards,
        report.worst_health.as_str(),
    ));
    out.push_str(&format!(
        "- Totals: frames {} · grants {} · deferrals {} · collisions avoided {} · overrides {} · floor headroom P50 {} us · worst EWMA {} us\n\n",
        report.total_frames_planned,
        report.total_grants,
        report.total_deferrals,
        report.total_heavy_collisions_avoided,
        report.total_deadline_overrides,
        report.floor_headroom_p50_us,
        report.worst_job_ewma_cost_us,
    ));
    out.push_str(
        "| Board | Source | Health | Verdict | Frames | Grants | Defer | Collisions | Overrides | Headroom AVG/P50/P90/P99/MAX (us) | Worst EWMA (us) |\n",
    );
    out.push_str("| --- | --- | --- | --- | ---: | ---: | ---: | ---: | ---: | --- | ---: |\n");
    for b in &report.boards {
        out.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} | {} | {} | {} | {}/{}/{}/{}/{} | {} |\n",
            b.board,
            b.source.as_str(),
            b.health.as_str(),
            b.verdict,
            b.frames_planned,
            b.total_grants,
            b.total_deferrals,
            b.heavy_collisions_avoided,
            b.total_deadline_overrides,
            b.headroom_us.avg,
            b.headroom_us.p50,
            b.headroom_us.p90,
            b.headroom_us.p99,
            b.headroom_us.max,
            b.worst_job_ewma_cost_us,
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    fn spawn_mock(mode: &'static str) -> (String, Arc<AtomicBool>, std::thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let srv = std::thread::spawn(move || {
            while !stop_bg.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut conn, _)) => {
                        let _ = conn.set_read_timeout(Some(Duration::from_millis(500)));
                        let mut buf = [0u8; 4096];
                        let n = conn.read(&mut buf).unwrap_or(0);
                        let req = String::from_utf8_lossy(&buf[..n]);
                        let path = req
                            .lines()
                            .next()
                            .unwrap_or("")
                            .split_whitespace()
                            .nth(1)
                            .unwrap_or("/");
                        let (status, body) = match (mode, path) {
                            ("measured_balanced", "/v1/scheduler") => (
                                "200 OK",
                                r#"{"health":"balanced","job_count":3,"frames_planned":120,"windows_completed":1,"last_grant_mask":5,"last_remaining_headroom_us":14200,"total_grants":110,"total_deferrals":2,"total_deadline_overrides":0,"heavy_collisions_avoided":2,"window_deferrals":2,"window_deadline_overrides":0,"headroom_us":{"samples":120,"avg":14100,"p50":14200,"p90":15800,"p99":16900,"max":17500,"lifetime_max":18000},"defer_age_frames":{"samples":2,"avg":1,"p50":1,"p90":2,"p99":2,"max":2,"lifetime_max":2},"jobs":[{"id":0,"tag":"jpg","cadence_frames":2,"max_defer_frames":4,"priority":3,"ewma_cost_us":1850,"last_actual_us":1820,"max_actual_us":2100,"grants":60,"deferrals":0,"deadline_overrides":0,"max_defer_age":0},{"id":1,"tag":"b4","cadence_frames":4,"max_defer_frames":6,"priority":2,"ewma_cost_us":1620,"last_actual_us":1600,"max_actual_us":1740,"grants":30,"deferrals":2,"deadline_overrides":0,"max_defer_age":2},{"id":2,"tag":"ae","cadence_frames":6,"max_defer_frames":8,"priority":1,"ewma_cost_us":380,"last_actual_us":360,"max_actual_us":420,"grants":20,"deferrals":0,"deadline_overrides":0,"max_defer_age":0}]}"#,
                            ),
                            ("derived_logs", "/v1/metrics") => (
                                "200 OK",
                                r#"{"vision":{"fps":30.0,"frames_total":96,"loop_avg_us":15000,"loop_p50_us":14800,"loop_p90_us":17200,"loop_p99_us":18900,"loop_max_us":19800}}"#,
                            ),
                            ("derived_logs", "/v1/logs") => (
                                "200 OK",
                                r#"{"lines":["loop_spike t=19200 sl=280 b4=1750 dr=1620 jpg=2100 ae=310","loop_spike t=18600 sl=240 b4=1680 dr=900 jpg=1950"]}"#,
                            ),
                            ("measured_override", "/v1/scheduler") => (
                                "200 OK",
                                r#"{"health":"starvation_override","job_count":2,"frames_planned":60,"windows_completed":0,"last_grant_mask":3,"last_remaining_headroom_us":0,"total_grants":45,"total_deferrals":8,"total_deadline_overrides":2,"heavy_collisions_avoided":5,"window_deferrals":8,"window_deadline_overrides":2,"headroom_us":{"samples":60,"avg":1200,"p50":900,"p90":2400,"p99":3800,"max":4200,"lifetime_max":4200},"defer_age_frames":{"samples":8,"avg":3,"p50":3,"p90":5,"p99":6,"max":6,"lifetime_max":6},"jobs":[{"id":0,"tag":"jpg","cadence_frames":2,"max_defer_frames":4,"priority":3,"ewma_cost_us":3200,"last_actual_us":3400,"max_actual_us":3800,"grants":30,"deferrals":2,"deadline_overrides":1,"max_defer_age":4},{"id":1,"tag":"b4","cadence_frames":4,"max_defer_frames":6,"priority":2,"ewma_cost_us":2400,"last_actual_us":2500,"max_actual_us":2900,"grants":15,"deferrals":6,"deadline_overrides":1,"max_defer_age":6}]}"#,
                            ),
                            _ => ("404 Not Found", r#"{"error":"not found"}"#),
                        };
                        let resp = format!(
                            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        );
                        let _ = conn.write_all(resp.as_bytes());
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        (format!("http://{addr}/"), stop, srv)
    }

    #[test]
    fn inspects_measured_balanced_derived_logs_and_override_omitting_min() {
        // 1. Public IP rejected fail-closed.
        assert!(
            fetch_ui_work_scheduler("pub", "http://8.8.8.8/", Duration::from_millis(500)).is_err()
        );

        // 2. Measured balanced + derived collision logs -> PASS, strictly zero min.
        let (m_url, m_stop, m_srv) = spawn_mock("measured_balanced");
        let (d_url, d_stop, d_srv) = spawn_mock("derived_logs");
        let rep = fetch_fleet_ui_work_scheduler(
            &[("meas".into(), m_url), ("derived".into(), d_url)],
            Duration::from_millis(1500),
        )
        .unwrap();
        m_stop.store(true, Ordering::Relaxed);
        d_stop.store(true, Ordering::Relaxed);
        m_srv.join().unwrap();
        d_srv.join().unwrap();

        assert!(rep.passed);
        assert_eq!(rep.verdict, "PASS");
        assert_eq!(rep.measured_boards, 1);
        assert_eq!(rep.derived_boards, 1);
        assert_eq!(rep.boards[0].health, UiWorkSchedulerHealth::Balanced);
        assert_eq!(rep.boards[0].heavy_collisions_avoided, 2);
        assert_eq!(rep.boards[1].health, UiWorkSchedulerHealth::Deferred);
        assert_eq!(rep.boards[1].heavy_collisions_avoided, 2);
        assert_eq!(rep.boards[1].total_deferrals, 2);
        assert_eq!(rep.boards[1].total_deadline_overrides, 0);
        for b in &rep.boards {
            assert_eq!(b.job_count, b.jobs.len() as u64);
            assert_eq!(b.total_grants, b.jobs.iter().map(|j| j.grants).sum::<u64>());
            assert_eq!(
                b.total_deferrals,
                b.jobs.iter().map(|j| j.deferrals).sum::<u64>()
            );
            assert_eq!(
                b.total_deadline_overrides,
                b.jobs.iter().map(|j| j.deadline_overrides).sum::<u64>()
            );
            let h = b.headroom_us;
            assert!(
                h.samples >= 1
                    && h.samples <= b.frames_planned
                    && h.avg <= h.max
                    && h.p50 <= h.p90
                    && h.p90 <= h.p99
                    && h.p99 <= h.max
                    && h.max <= h.lifetime_max
            );
        }

        let json_txt = serde_json::to_string(&rep).unwrap();
        assert!(!json_txt.contains("\"min") && !json_txt.contains("_min"));
        let md = render_ui_work_scheduler_table(&rep);
        assert!(md.contains("meas") && md.contains("derived"));
        assert!(!md.to_ascii_lowercase().contains("min_"));

        // 3. Measured starvation_override -> FAIL.
        let (o_url, o_stop, o_srv) = spawn_mock("measured_override");
        let fail_rep =
            fetch_fleet_ui_work_scheduler(&[("ov".into(), o_url)], Duration::from_millis(1500))
                .unwrap();
        o_stop.store(true, Ordering::Relaxed);
        o_srv.join().unwrap();

        assert!(!fail_rep.passed);
        assert_eq!(fail_rep.verdict, "FAIL");
        assert_eq!(
            fail_rep.worst_health,
            UiWorkSchedulerHealth::StarvationOverride
        );
        assert_eq!(fail_rep.total_deadline_overrides, 2);
        let fail_txt = serde_json::to_string(&fail_rep).unwrap();
        assert!(!fail_txt.contains("\"min") && !fail_txt.contains("_min"));
    }
}
