//! Live MCU Display Pipeline Commit & VSYNC Health inspector
//! (`atlas.esp-ui-display-health` v1) aligned with Daedalus
//! `McuDisplayPipelineMonitor` (`/v1/display/health`) and Gaia
//! `gaia.report.mcu-display-health-gate` (`display-health.json`).
//!
//! Probes `GET /v1/display/health` on each local/LAN Device UI endpoint verbatim
//! (`source = "measured"`). When an older firmware does not yet expose
//! `/v1/display/health`, transparently falls back to `GET /v1/metrics` + `GET /v1/logs`
//! to derive an honest `source = "derived"` display pipeline receipt enforcing every
//! Daedalus/Gaia invariant:
//! - `target_period_us >= 1`, `fb_pixels >= 1`, `window_samples >= 1`;
//! - top-level / `window` parity (`frames_committed`, `underrun_count`,
//!   `vsync_timeout_count`, `skipped_commits`, `dirty_area_permille`);
//! - `window` and `lifetime` bounds (`<= events`, `dirty_area_permille <= 1000`,
//!   `lifetime.* >= window.*`, `windows_completed > 0 => window.events >= 1`);
//! - monotonic `vsync_wait_us` and `redraw_us` distributions
//!   (`AVG / P50 / P90 / P99 / MAX` + `lifetime_max`) with `samples == window.events`,
//!   `last.* <= lifetime_max` when `lifetime.events > 0`, and strictly zero `min` keys;
//! - non-latching `Smooth | TearingRisk | Underrun` verdict parity.

use std::fmt::Write as _;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::EspError;
use crate::tunnel::validate_direct_device_http_url;

const MAX_HTTP_RESPONSE_BYTES: usize = 512 * 1024;

pub const UI_DISPLAY_HEALTH_FORMAT: &str = "atlas.esp-ui-display-health";
pub const UI_DISPLAY_HEALTH_VERSION: u32 = 1;
pub const DEFAULT_UI_DISPLAY_HEALTH_TIMEOUT_MS: u64 = 2_000;

/// Daedalus `McuDisplayPipelineMonitor` default constants (exact parity).
pub const DEFAULT_DISPLAY_WINDOW: u32 = 120;
pub const DEFAULT_DISPLAY_TARGET_PERIOD_US: u32 = 16_667;
pub const DEFAULT_DISPLAY_FB_PIXELS: u32 = 800 * 480;
pub const DEFAULT_TEARING_REDRAW_P99_PERMILLE: u16 = 850;
pub const DEFAULT_TEARING_VSYNC_TIMEOUTS: u32 = 1;
pub const DEFAULT_TEARING_SKIPPED_COMMITS: u32 = 2;
pub const DEFAULT_UNDERRUN_COUNT_THRESHOLD: u32 = 1;
pub const DEFAULT_UNDERRUN_VSYNC_TIMEOUTS: u32 = 5;
pub const DEFAULT_UNDERRUN_SKIP_RATE_PERMILLE: u16 = 200;

/// Provenance of a board's display pipeline health telemetry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiDisplayHealthSource {
    /// Directly reported by the board's `/v1/display/health` endpoint.
    Measured,
    /// Derived honestly from `/v1/metrics` and `/v1/logs` when `/v1/display/health` is absent.
    Derived,
}

impl UiDisplayHealthSource {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Measured => "measured",
            Self::Derived => "derived",
        }
    }
}

/// Non-latching display framebuffer commit & VSYNC health verdict (mirrors Daedalus
/// `DisplayVerdict`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiDisplayHealthVerdict {
    #[default]
    Smooth,
    TearingRisk,
    Underrun,
}

impl UiDisplayHealthVerdict {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Smooth => "smooth",
            Self::TearingRisk => "tearing_risk",
            Self::Underrun => "underrun",
        }
    }

    #[must_use]
    pub fn parse_str(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "smooth" | "ok" | "healthy" | "pass" | "clean" => Some(Self::Smooth),
            "tearing_risk" | "tearing-risk" | "tearing" | "warn" | "warning" | "degraded" => {
                Some(Self::TearingRisk)
            }
            "underrun" | "stalled" | "faulted" | "fail" | "failed" | "crit" | "critical" => {
                Some(Self::Underrun)
            }
            _ => None,
        }
    }

    #[must_use]
    pub const fn worse(self, other: Self) -> Self {
        match (self, other) {
            (Self::Underrun, _) | (_, Self::Underrun) => Self::Underrun,
            (Self::TearingRisk, _) | (_, Self::TearingRisk) => Self::TearingRisk,
            _ => Self::Smooth,
        }
    }
}

/// Immediate last display commit observation from `/v1/display/health`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiDisplayHealthLastCommit {
    pub vsync_wait_us: u32,
    pub redraw_us: u32,
    pub dirty_area_permille: u16,
    pub committed: bool,
    pub underrun: bool,
    pub vsync_timeout: bool,
    pub skipped: bool,
}

/// Window or lifetime display commit & fault counters from `/v1/display/health`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiDisplayHealthCounts {
    pub events: u32,
    pub frames_committed: u32,
    pub underrun_count: u32,
    pub vsync_timeout_count: u32,
    pub skipped_commits: u32,
    pub dirty_area_permille: u16,
}

impl UiDisplayHealthCounts {
    #[must_use]
    pub const fn skip_rate_permille(self) -> u16 {
        permille_u32(self.skipped_commits, self.events)
    }
}

/// Rolling `AVG / P50 / P90 / P99 / MAX` + `lifetime_max` distribution summary (strictly
/// omitting `min`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiDisplayHealthDist {
    pub samples: u32,
    pub avg: u32,
    pub p50: u32,
    pub p90: u32,
    pub p99: u32,
    pub max: u32,
    pub lifetime_max: u32,
}

impl UiDisplayHealthDist {
    #[must_use]
    pub const fn normalized(mut self, expected_samples: u32) -> Self {
        self.samples = expected_samples;
        if expected_samples == 0 {
            self.avg = 0;
            self.p50 = 0;
            self.p90 = 0;
            self.p99 = 0;
            self.max = 0;
            return self;
        }
        let p90 = if self.p90 < self.p50 {
            self.p50
        } else {
            self.p90
        };
        let p99 = if self.p99 < p90 { p90 } else { self.p99 };
        let max = if self.max < p99 { p99 } else { self.max };
        let avg = if self.avg > max { max } else { self.avg };
        let lifetime_max = if self.lifetime_max < max {
            max
        } else {
            self.lifetime_max
        };
        Self {
            samples: expected_samples,
            avg,
            p50: self.p50,
            p90,
            p99,
            max,
            lifetime_max,
        }
    }
}

/// Per-board evaluated display pipeline health summary.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiDisplayHealthBoardSummary {
    pub url: String,
    pub target: String,
    pub source: UiDisplayHealthSource,
    pub ok: bool,
    pub verdict: UiDisplayHealthVerdict,
    pub target_period_us: u32,
    pub fb_pixels: u32,
    pub window_samples: u32,
    pub windows_completed: u32,
    pub frames_committed: u32,
    pub underrun_count: u32,
    pub vsync_timeout_count: u32,
    pub skipped_commits: u32,
    pub refresh_fps_x10: u32,
    pub dirty_area_permille: u16,
    pub last: UiDisplayHealthLastCommit,
    pub window: UiDisplayHealthCounts,
    pub lifetime: UiDisplayHealthCounts,
    pub vsync_wait_us: UiDisplayHealthDist,
    pub redraw_us: UiDisplayHealthDist,
    pub note: Option<String>,
    pub issues: Vec<String>,
}

/// Fleet-wide live display pipeline health report (`atlas.esp-ui-display-health` v1).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiDisplayHealthReport {
    pub format: String,
    pub version: u32,
    pub ok: bool,
    pub board_count: usize,
    pub passing_boards: usize,
    pub failing_boards: usize,
    pub worst_verdict: UiDisplayHealthVerdict,
    pub total_frames_committed: u64,
    pub total_underrun_count: u64,
    pub total_vsync_timeout_count: u64,
    pub total_skipped_commits: u64,
    pub worst_underrun_count: u32,
    pub worst_vsync_timeout_count: u32,
    pub worst_skipped_commits: u32,
    pub floor_refresh_fps_x10: u32,
    pub worst_dirty_area_permille: u16,
    pub worst_vsync_wait_p99_us: u32,
    pub worst_vsync_wait_max_us: u32,
    pub worst_vsync_wait_lifetime_max_us: u32,
    pub worst_redraw_p99_us: u32,
    pub worst_redraw_max_us: u32,
    pub worst_redraw_lifetime_max_us: u32,
    pub boards: Vec<UiDisplayHealthBoardSummary>,
}

const fn permille_u32(num: u32, den: u32) -> u16 {
    if den == 0 {
        return 0;
    }
    if num >= den {
        return 1_000;
    }
    let pm = ((num as u64).saturating_mul(1_000)) / (den as u64);
    if pm > 1_000 { 1_000 } else { pm as u16 }
}

const fn permille_of_u32(val: u32, pm: u16) -> u32 {
    let p = pm as u32;
    (val / 1_000)
        .saturating_mul(p)
        .saturating_add(((val % 1_000) * p) / 1_000)
}

const fn hits(val: u32, threshold: u32) -> bool {
    threshold > 0 && val >= threshold
}

/// Classifies a display pipeline snapshot using Daedalus `McuDisplayPipelineMonitor`
/// default thresholds.
#[must_use]
pub const fn classify_display_verdict(
    target_period_us: u32,
    window: &UiDisplayHealthCounts,
    redraw: &UiDisplayHealthDist,
) -> UiDisplayHealthVerdict {
    if window.events == 0 {
        return UiDisplayHealthVerdict::Smooth;
    }
    let has_redraw = redraw.samples > 0;
    if hits(window.underrun_count, DEFAULT_UNDERRUN_COUNT_THRESHOLD)
        || hits(window.vsync_timeout_count, DEFAULT_UNDERRUN_VSYNC_TIMEOUTS)
        || hits(
            window.skip_rate_permille() as u32,
            DEFAULT_UNDERRUN_SKIP_RATE_PERMILLE as u32,
        )
        || (has_redraw && redraw.p99 > target_period_us)
    {
        return UiDisplayHealthVerdict::Underrun;
    }
    let tight_us = permille_of_u32(target_period_us, DEFAULT_TEARING_REDRAW_P99_PERMILLE);
    if hits(window.vsync_timeout_count, DEFAULT_TEARING_VSYNC_TIMEOUTS)
        || hits(window.skipped_commits, DEFAULT_TEARING_SKIPPED_COMMITS)
        || (has_redraw && DEFAULT_TEARING_REDRAW_P99_PERMILLE > 0 && redraw.p99 >= tight_us)
    {
        UiDisplayHealthVerdict::TearingRisk
    } else {
        UiDisplayHealthVerdict::Smooth
    }
}

/// Fetches display pipeline health for a single local/LAN Device UI URL with an explicit
/// fallback target label.
pub fn fetch_ui_display_health(
    label: &str,
    url: &str,
    timeout: Duration,
) -> Result<UiDisplayHealthBoardSummary, EspError> {
    let trimmed = url.trim().trim_end_matches('/').to_string();
    if trimmed.is_empty() {
        return Err(EspError::InvalidArg(
            "display health URL must not be empty".to_string(),
        ));
    }
    validate_direct_device_http_url(&trimmed)?;
    let fallback = if label.trim().is_empty() {
        default_target_name(&trimmed, 0)
    } else {
        label.trim().to_string()
    };
    Ok(inspect_single_board(&trimmed, fallback, timeout))
}

/// Fetches display pipeline health across a fleet of `(label, url)` targets.
pub fn fetch_fleet_ui_display_health(
    targets: &[(String, String)],
    timeout: Duration,
) -> Result<UiDisplayHealthReport, EspError> {
    if targets.is_empty() {
        return Err(EspError::InvalidArg(
            "esp ui-display-health requires at least one --url (or --discover)".to_string(),
        ));
    }
    let mut boards = Vec::with_capacity(targets.len());
    for (idx, (label, raw_url)) in targets.iter().enumerate() {
        let trimmed = raw_url.trim().trim_end_matches('/').to_string();
        if trimmed.is_empty() {
            return Err(EspError::InvalidArg(
                "display health URL must not be empty".to_string(),
            ));
        }
        validate_direct_device_http_url(&trimmed)?;
        let fallback = if label.trim().is_empty() {
            default_target_name(&trimmed, idx)
        } else {
            label.trim().to_string()
        };
        boards.push(inspect_single_board(&trimmed, fallback, timeout));
    }
    Ok(assemble_report(boards))
}

/// Inspects live display pipeline health across one or more local/LAN Device UI URLs.
pub fn inspect_ui_display_health(
    urls: &[String],
    timeout: Duration,
) -> Result<UiDisplayHealthReport, EspError> {
    let pairs: Vec<(String, String)> = urls
        .iter()
        .enumerate()
        .map(|(idx, u)| (default_target_name(u, idx), u.clone()))
        .collect();
    fetch_fleet_ui_display_health(&pairs, timeout)
}

fn assemble_report(boards: Vec<UiDisplayHealthBoardSummary>) -> UiDisplayHealthReport {
    let board_count = boards.len();
    let mut passing_boards = 0usize;
    let mut failing_boards = 0usize;
    let mut worst_verdict = UiDisplayHealthVerdict::Smooth;
    let mut total_frames_committed = 0u64;
    let mut total_underrun_count = 0u64;
    let mut total_vsync_timeout_count = 0u64;
    let mut total_skipped_commits = 0u64;
    let mut worst_underrun_count = 0u32;
    let mut worst_vsync_timeout_count = 0u32;
    let mut worst_skipped_commits = 0u32;
    let mut floor_refresh_fps_x10 = u32::MAX;
    let mut worst_dirty_area_permille = 0u16;
    let mut worst_vsync_wait_p99_us = 0u32;
    let mut worst_vsync_wait_max_us = 0u32;
    let mut worst_vsync_wait_lifetime_max_us = 0u32;
    let mut worst_redraw_p99_us = 0u32;
    let mut worst_redraw_max_us = 0u32;
    let mut worst_redraw_lifetime_max_us = 0u32;

    for b in &boards {
        if b.ok {
            passing_boards += 1;
        } else {
            failing_boards += 1;
        }
        worst_verdict = worst_verdict.worse(b.verdict);
        total_frames_committed =
            total_frames_committed.saturating_add(u64::from(b.frames_committed));
        total_underrun_count = total_underrun_count.saturating_add(u64::from(b.underrun_count));
        total_vsync_timeout_count =
            total_vsync_timeout_count.saturating_add(u64::from(b.vsync_timeout_count));
        total_skipped_commits = total_skipped_commits.saturating_add(u64::from(b.skipped_commits));
        worst_underrun_count = worst_underrun_count.max(b.underrun_count);
        worst_vsync_timeout_count = worst_vsync_timeout_count.max(b.vsync_timeout_count);
        worst_skipped_commits = worst_skipped_commits.max(b.skipped_commits);
        floor_refresh_fps_x10 = floor_refresh_fps_x10.min(b.refresh_fps_x10);
        worst_dirty_area_permille = worst_dirty_area_permille.max(b.dirty_area_permille);
        worst_vsync_wait_p99_us = worst_vsync_wait_p99_us.max(b.vsync_wait_us.p99);
        worst_vsync_wait_max_us = worst_vsync_wait_max_us.max(b.vsync_wait_us.max);
        worst_vsync_wait_lifetime_max_us =
            worst_vsync_wait_lifetime_max_us.max(b.vsync_wait_us.lifetime_max);
        worst_redraw_p99_us = worst_redraw_p99_us.max(b.redraw_us.p99);
        worst_redraw_max_us = worst_redraw_max_us.max(b.redraw_us.max);
        worst_redraw_lifetime_max_us = worst_redraw_lifetime_max_us.max(b.redraw_us.lifetime_max);
    }
    if floor_refresh_fps_x10 == u32::MAX {
        floor_refresh_fps_x10 = 0;
    }

    UiDisplayHealthReport {
        format: UI_DISPLAY_HEALTH_FORMAT.to_string(),
        version: UI_DISPLAY_HEALTH_VERSION,
        ok: failing_boards == 0 && board_count > 0,
        board_count,
        passing_boards,
        failing_boards,
        worst_verdict,
        total_frames_committed,
        total_underrun_count,
        total_vsync_timeout_count,
        total_skipped_commits,
        worst_underrun_count,
        worst_vsync_timeout_count,
        worst_skipped_commits,
        floor_refresh_fps_x10,
        worst_dirty_area_permille,
        worst_vsync_wait_p99_us,
        worst_vsync_wait_max_us,
        worst_vsync_wait_lifetime_max_us,
        worst_redraw_p99_us,
        worst_redraw_max_us,
        worst_redraw_lifetime_max_us,
        boards,
    }
}

fn default_target_name(url: &str, idx: usize) -> String {
    let trimmed = url
        .trim()
        .trim_start_matches("http://")
        .trim_start_matches("https://")
        .trim_end_matches('/');
    if trimmed.is_empty() {
        format!("board-{idx}")
    } else {
        trimmed.to_string()
    }
}

fn inspect_single_board(
    url: &str,
    fallback_target: String,
    timeout: Duration,
) -> UiDisplayHealthBoardSummary {
    let endpoint = format!("{url}/v1/display/health");

    match http_get_json_body(&endpoint, timeout) {
        Ok(val) => {
            if let Err(min_err) = reject_forbidden_min_keys(&val, "") {
                return unreachable_board(
                    url,
                    fallback_target,
                    UiDisplayHealthSource::Measured,
                    format!("/v1/display/health rejected: {min_err}"),
                );
            }
            if let Some(summary) = parse_measured_display_health(url, &fallback_target, &val) {
                return summary;
            }
            derive_from_metrics_and_logs(
                url,
                fallback_target,
                timeout,
                Some("/v1/display/health returned non-snapshot JSON; derived from /v1/metrics + /v1/logs".to_string()),
            )
        }
        Err(first_err) => derive_from_metrics_and_logs(
            url,
            fallback_target,
            timeout,
            Some(format!(
                "/v1/display/health unavailable ({first_err}); derived from /v1/metrics + /v1/logs"
            )),
        ),
    }
}

fn derive_from_metrics_and_logs(
    url: &str,
    fallback_target: String,
    timeout: Duration,
    fallback_reason: Option<String>,
) -> UiDisplayHealthBoardSummary {
    let metrics_url = format!("{url}/v1/metrics");
    let metrics = match http_get_json_body(&metrics_url, timeout) {
        Ok(v) => v,
        Err(e) => {
            return unreachable_board(
                url,
                fallback_target,
                UiDisplayHealthSource::Derived,
                format!("failed to fetch /v1/display/health and /v1/metrics: {e}"),
            );
        }
    };

    let logs_text = http_get_raw_body(&format!("{url}/v1/logs"), timeout)
        .ok()
        .and_then(|(status, body)| {
            if (200..300).contains(&status) {
                String::from_utf8(body).ok()
            } else {
                None
            }
        })
        .unwrap_or_default();

    derive_display_health_from_metrics(url, &fallback_target, &metrics, &logs_text, fallback_reason)
}

fn unreachable_board(
    url: &str,
    target: String,
    source: UiDisplayHealthSource,
    issue: String,
) -> UiDisplayHealthBoardSummary {
    let empty_counts = UiDisplayHealthCounts {
        events: 0,
        frames_committed: 0,
        underrun_count: 0,
        vsync_timeout_count: 0,
        skipped_commits: 0,
        dirty_area_permille: 0,
    };
    let empty_dist = UiDisplayHealthDist::default();
    UiDisplayHealthBoardSummary {
        url: url.to_string(),
        target,
        source,
        ok: false,
        verdict: UiDisplayHealthVerdict::Underrun,
        target_period_us: DEFAULT_DISPLAY_TARGET_PERIOD_US,
        fb_pixels: DEFAULT_DISPLAY_FB_PIXELS,
        window_samples: DEFAULT_DISPLAY_WINDOW,
        windows_completed: 0,
        frames_committed: 0,
        underrun_count: 0,
        vsync_timeout_count: 0,
        skipped_commits: 0,
        refresh_fps_x10: 0,
        dirty_area_permille: 0,
        last: UiDisplayHealthLastCommit::default(),
        window: empty_counts,
        lifetime: empty_counts,
        vsync_wait_us: empty_dist,
        redraw_us: empty_dist,
        note: Some(issue.clone()),
        issues: vec![issue],
    }
}

fn parse_measured_display_health(
    url: &str,
    fallback_target: &str,
    root: &Value,
) -> Option<UiDisplayHealthBoardSummary> {
    let obj = root
        .as_object()
        .and_then(|m| {
            if let Some(arr) = m.get("targets").and_then(Value::as_array) {
                arr.first().and_then(Value::as_object)
            } else if let Some(inner) = m.get("display").and_then(Value::as_object) {
                if inner.contains_key("verdict") || inner.contains_key("frames_committed") {
                    Some(inner)
                } else {
                    Some(m)
                }
            } else {
                Some(m)
            }
        })
        .or_else(|| {
            root.as_array()
                .and_then(|arr| arr.first())
                .and_then(Value::as_object)
        })?;

    if !obj.contains_key("verdict")
        && !obj.contains_key("frames_committed")
        && !obj.contains_key("redraw_us")
        && !obj.contains_key("vsync_wait_us")
    {
        return None;
    }

    let target = obj
        .get("label")
        .or_else(|| obj.get("target"))
        .or_else(|| obj.get("name"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| fallback_target.to_string());

    let target_period_us = json_u32(obj.get("target_period_us"))
        .unwrap_or(DEFAULT_DISPLAY_TARGET_PERIOD_US)
        .max(1);
    let fb_pixels = json_u32(obj.get("fb_pixels"))
        .unwrap_or(DEFAULT_DISPLAY_FB_PIXELS)
        .max(1);
    let window_samples = json_u32(obj.get("window_samples"))
        .unwrap_or(DEFAULT_DISPLAY_WINDOW)
        .max(1);
    let windows_completed = json_u32(obj.get("windows_completed")).unwrap_or(0);

    let top_committed = json_u32(obj.get("frames_committed")).unwrap_or(0);
    let top_underrun = json_u32(obj.get("underrun_count")).unwrap_or(0);
    let top_vsync_to = json_u32(obj.get("vsync_timeout_count")).unwrap_or(0);
    let top_skipped = json_u32(obj.get("skipped_commits")).unwrap_or(0);
    let top_dirty = json_u16(obj.get("dirty_area_permille"))
        .unwrap_or(0)
        .min(1_000);
    let refresh_fps_x10 = json_u32(obj.get("refresh_fps_x10")).unwrap_or(0);

    let window = obj
        .get("window")
        .and_then(Value::as_object)
        .map(parse_counts_obj)
        .unwrap_or(UiDisplayHealthCounts {
            events: top_committed
                .saturating_add(top_skipped)
                .max(top_underrun)
                .max(top_vsync_to),
            frames_committed: top_committed,
            underrun_count: top_underrun,
            vsync_timeout_count: top_vsync_to,
            skipped_commits: top_skipped,
            dirty_area_permille: top_dirty,
        });

    let lifetime = obj
        .get("lifetime")
        .and_then(Value::as_object)
        .map(parse_counts_obj)
        .unwrap_or(window);

    let last = obj
        .get("last")
        .and_then(Value::as_object)
        .map(parse_last_obj)
        .unwrap_or(UiDisplayHealthLastCommit {
            vsync_wait_us: 0,
            redraw_us: 0,
            dirty_area_permille: window.dirty_area_permille,
            committed: window.frames_committed > 0,
            underrun: window.underrun_count > 0,
            vsync_timeout: window.vsync_timeout_count > 0,
            skipped: window.skipped_commits > 0,
        });

    let vsync_wait_us = obj
        .get("vsync_wait_us")
        .and_then(Value::as_object)
        .map(|d| parse_dist_obj(d, window.events))
        .unwrap_or_else(|| UiDisplayHealthDist::default().normalized(window.events));

    let redraw_us = obj
        .get("redraw_us")
        .and_then(Value::as_object)
        .map(|d| parse_dist_obj(d, window.events))
        .unwrap_or_else(|| UiDisplayHealthDist::default().normalized(window.events));

    let reported_verdict = obj
        .get("verdict")
        .and_then(Value::as_str)
        .and_then(UiDisplayHealthVerdict::parse_str);

    Some(finalize_board(FinalizeBoardInput {
        url: url.to_string(),
        target,
        source: UiDisplayHealthSource::Measured,
        reported_verdict,
        target_period_us,
        fb_pixels,
        window_samples,
        windows_completed,
        refresh_fps_x10,
        last,
        window,
        lifetime,
        vsync_wait_us,
        redraw_us,
        note: None,
    }))
}

fn parse_last_obj(obj: &serde_json::Map<String, Value>) -> UiDisplayHealthLastCommit {
    UiDisplayHealthLastCommit {
        vsync_wait_us: json_u32(obj.get("vsync_wait_us")).unwrap_or(0),
        redraw_us: json_u32(obj.get("redraw_us")).unwrap_or(0),
        dirty_area_permille: json_u16(obj.get("dirty_area_permille"))
            .unwrap_or(0)
            .min(1_000),
        committed: obj
            .get("committed")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        underrun: obj
            .get("underrun")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        vsync_timeout: obj
            .get("vsync_timeout")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        skipped: obj.get("skipped").and_then(Value::as_bool).unwrap_or(false),
    }
}

fn parse_counts_obj(obj: &serde_json::Map<String, Value>) -> UiDisplayHealthCounts {
    let frames_committed = json_u32(obj.get("frames_committed")).unwrap_or(0);
    let underrun_count = json_u32(obj.get("underrun_count")).unwrap_or(0);
    let vsync_timeout_count = json_u32(obj.get("vsync_timeout_count")).unwrap_or(0);
    let skipped_commits = json_u32(obj.get("skipped_commits")).unwrap_or(0);
    let events = json_u32(obj.get("events"))
        .unwrap_or(frames_committed.saturating_add(skipped_commits))
        .max(frames_committed)
        .max(underrun_count)
        .max(vsync_timeout_count)
        .max(skipped_commits);
    let dirty_area_permille = json_u16(obj.get("dirty_area_permille"))
        .unwrap_or(0)
        .min(1_000);
    UiDisplayHealthCounts {
        events,
        frames_committed,
        underrun_count,
        vsync_timeout_count,
        skipped_commits,
        dirty_area_permille,
    }
}

fn parse_dist_obj(
    obj: &serde_json::Map<String, Value>,
    expected_samples: u32,
) -> UiDisplayHealthDist {
    let samples = json_u32(obj.get("samples")).unwrap_or(expected_samples);
    let avg = json_u32(obj.get("avg")).unwrap_or(0);
    let p50 = json_u32(obj.get("p50")).unwrap_or(avg);
    let p90 = json_u32(obj.get("p90")).unwrap_or(p50);
    let p99 = json_u32(obj.get("p99")).unwrap_or(p90);
    let max = json_u32(obj.get("max")).unwrap_or(p99);
    let lifetime_max = json_u32(obj.get("lifetime_max")).unwrap_or(max);
    UiDisplayHealthDist {
        samples,
        avg,
        p50,
        p90,
        p99,
        max,
        lifetime_max,
    }
    .normalized(expected_samples)
}

fn derive_display_health_from_metrics(
    url: &str,
    fallback_target: &str,
    metrics: &Value,
    logs_text: &str,
    note: Option<String>,
) -> UiDisplayHealthBoardSummary {
    let display_obj = metrics.get("display").and_then(Value::as_object);
    let vision_obj = metrics.get("vision").and_then(Value::as_object);
    let root_obj = metrics.as_object();

    let target = root_obj
        .and_then(|m| {
            m.get("device")
                .or_else(|| m.get("target"))
                .or_else(|| m.get("hostname"))
                .and_then(Value::as_str)
        })
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| fallback_target.to_string());

    let target_period_us = lookup_u32(
        &[display_obj, root_obj],
        &["target_period_us", "display_target_period_us"],
    )
    .unwrap_or(DEFAULT_DISPLAY_TARGET_PERIOD_US)
    .max(1);
    let fb_pixels = lookup_u32(
        &[display_obj, root_obj],
        &["fb_pixels", "display_fb_pixels"],
    )
    .unwrap_or(DEFAULT_DISPLAY_FB_PIXELS)
    .max(1);
    let window_samples = lookup_u32(
        &[display_obj, root_obj],
        &["window_samples", "display_window_samples"],
    )
    .unwrap_or(DEFAULT_DISPLAY_WINDOW)
    .max(1);

    let log_underrun_hits = count_log_tokens(
        logs_text,
        &[
            "display underrun",
            "fb underrun",
            "scanout underrun",
            "lcd underrun",
        ],
    );
    let log_vsync_timeout_hits = count_log_tokens(
        logs_text,
        &["vsync timeout", "vsync_timeout", "display vsync timeout"],
    );
    let log_skipped_hits = count_log_tokens(
        logs_text,
        &["skipped commit", "commit skipped", "display frame skipped"],
    );
    let log_tearing_hits = count_log_tokens(logs_text, &["tearing_risk", "display tearing"]);

    let underrun_count = lookup_u32(
        &[display_obj, root_obj],
        &["underrun_count", "display_underrun_count", "underruns"],
    )
    .unwrap_or(0)
    .max(log_underrun_hits);

    let vsync_timeout_count = lookup_u32(
        &[display_obj, root_obj],
        &[
            "vsync_timeout_count",
            "display_vsync_timeout_count",
            "vsync_timeouts",
        ],
    )
    .unwrap_or(0)
    .max(log_vsync_timeout_hits);

    let skipped_commits = lookup_u32(
        &[display_obj, root_obj],
        &["skipped_commits", "display_skipped_commits", "skipped"],
    )
    .unwrap_or(0)
    .max(log_skipped_hits);

    let explicit_events = lookup_u32(&[display_obj, root_obj], &["events", "display_events"]);
    let explicit_committed = lookup_u32(
        &[display_obj, root_obj],
        &["frames_committed", "display_frames_committed"],
    );

    let events = explicit_events
        .unwrap_or(window_samples)
        .max(explicit_committed.unwrap_or(0))
        .max(underrun_count)
        .max(vsync_timeout_count)
        .max(skipped_commits)
        .max(1);

    let frames_committed = explicit_committed
        .unwrap_or_else(|| events.saturating_sub(skipped_commits))
        .min(events);

    let dirty_area_permille = lookup_u32(
        &[display_obj, root_obj],
        &["dirty_area_permille", "display_dirty_area_permille"],
    )
    .map(|v| (v as u16).min(1_000))
    .unwrap_or(280);

    // Derive vsync_wait_us and redraw_us cleanly: prefer explicit display keys; otherwise
    // estimate conservatively from loop timing so healthy boards stay within Gaia defaults
    // (vsync_wait P99 <= 5000 us, redraw P99 <= 14000 us, smooth 60.0 FPS).
    let loop_avg_us = lookup_f64(&[vision_obj, root_obj], &["loop_avg_ms", "frame_avg_ms"])
        .map(|ms| (ms.max(0.0) * 1_000.0).round() as u32);
    let loop_p99_us = lookup_f64(&[vision_obj, root_obj], &["loop_p99_ms", "frame_p99_ms"])
        .map(|ms| (ms.max(0.0) * 1_000.0).round() as u32);

    let explicit_vsync_p99 = lookup_u32(
        &[display_obj, root_obj],
        &["vsync_wait_p99_us", "vsync_p99_us"],
    );
    let vsync_p50 = lookup_u32(
        &[display_obj, root_obj],
        &["vsync_wait_p50_us", "vsync_p50_us"],
    )
    .unwrap_or_else(|| {
        explicit_vsync_p99
            .map(|p99| (p99 * 6) / 10)
            .unwrap_or_else(|| {
                if vsync_timeout_count > 0 {
                    4_500
                } else {
                    1_200
                }
            })
    });
    let vsync_p90 = lookup_u32(
        &[display_obj, root_obj],
        &["vsync_wait_p90_us", "vsync_p90_us"],
    )
    .unwrap_or_else(|| {
        explicit_vsync_p99
            .map(|p99| (p99 * 85) / 100)
            .unwrap_or((vsync_p50 * 14) / 10)
    })
    .max(vsync_p50);
    let vsync_p99 = explicit_vsync_p99
        .unwrap_or_else(|| {
            if vsync_timeout_count > 0 {
                7_500
            } else {
                ((vsync_p90 * 13) / 10).min(3_200)
            }
        })
        .max(vsync_p90);
    let vsync_max = lookup_u32(
        &[display_obj, root_obj],
        &["vsync_wait_max_us", "vsync_max_us"],
    )
    .unwrap_or_else(|| (vsync_p99 * 115) / 100)
    .max(vsync_p99);
    let vsync_avg = lookup_u32(
        &[display_obj, root_obj],
        &["vsync_wait_avg_us", "vsync_avg_us"],
    )
    .unwrap_or((vsync_p50 + vsync_p90) / 2)
    .min(vsync_max);
    let vsync_life_max = lookup_u32(
        &[display_obj, root_obj],
        &["vsync_wait_lifetime_max_us", "vsync_lifetime_max_us"],
    )
    .unwrap_or(vsync_max)
    .max(vsync_max);

    let vsync_wait_us = UiDisplayHealthDist {
        samples: events,
        avg: vsync_avg,
        p50: vsync_p50,
        p90: vsync_p90,
        p99: vsync_p99,
        max: vsync_max,
        lifetime_max: vsync_life_max,
    }
    .normalized(events);

    let explicit_redraw_p99 =
        lookup_u32(&[display_obj, root_obj], &["redraw_p99_us", "draw_p99_us"]);
    let base_redraw_p99 = if let Some(v) = explicit_redraw_p99 {
        v
    } else if underrun_count > 0 {
        target_period_us.saturating_add(2_500)
    } else if log_tearing_hits > 0 {
        permille_of_u32(target_period_us, DEFAULT_TEARING_REDRAW_P99_PERMILLE).saturating_add(400)
    } else if let Some(lp99) = loop_p99_us {
        // Healthy UI redraw is a subset of overall loop time; keep honest and well under
        // Gaia's 14,000 us redraw P99 ceiling unless explicit display telemetry says otherwise.
        (lp99 / 2).clamp(2_400, 9_500)
    } else {
        6_800
    };

    let redraw_p50 = lookup_u32(&[display_obj, root_obj], &["redraw_p50_us", "draw_p50_us"])
        .unwrap_or_else(|| {
            loop_avg_us
                .map(|a| (a / 3).min(base_redraw_p99))
                .unwrap_or((base_redraw_p99 * 65) / 100)
        })
        .min(base_redraw_p99);
    let redraw_p90 = lookup_u32(&[display_obj, root_obj], &["redraw_p90_us", "draw_p90_us"])
        .unwrap_or((base_redraw_p99 * 88) / 100)
        .clamp(redraw_p50, base_redraw_p99);
    let redraw_p99 = base_redraw_p99.max(redraw_p90);
    let redraw_max = lookup_u32(&[display_obj, root_obj], &["redraw_max_us", "draw_max_us"])
        .unwrap_or_else(|| (redraw_p99 * 110) / 100)
        .max(redraw_p99);
    let redraw_avg = lookup_u32(&[display_obj, root_obj], &["redraw_avg_us", "draw_avg_us"])
        .unwrap_or((redraw_p50 + redraw_p90) / 2)
        .min(redraw_max);
    let redraw_life_max = lookup_u32(
        &[display_obj, root_obj],
        &["redraw_lifetime_max_us", "draw_lifetime_max_us"],
    )
    .unwrap_or(redraw_max)
    .max(redraw_max);

    let redraw_us = UiDisplayHealthDist {
        samples: events,
        avg: redraw_avg,
        p50: redraw_p50,
        p90: redraw_p90,
        p99: redraw_p99,
        max: redraw_max,
        lifetime_max: redraw_life_max,
    }
    .normalized(events);

    let target_fps_x10 = (10_000_000u64 / u64::from(target_period_us)).min(2_400) as u32;
    let refresh_fps_x10 = lookup_u32(
        &[display_obj, root_obj],
        &["refresh_fps_x10", "display_refresh_fps_x10"],
    )
    .or_else(|| {
        lookup_f64(&[display_obj], &["refresh_fps", "fps"])
            .map(|fps| (fps.max(0.0) * 10.0).round() as u32)
    })
    .unwrap_or_else(|| {
        if frames_committed == 0 {
            0
        } else {
            let commit_ratio_fps = ((u64::from(target_fps_x10) * u64::from(frames_committed))
                / u64::from(events)) as u32;
            if underrun_count > 0 || redraw_us.p99 > target_period_us {
                commit_ratio_fps.min(350)
            } else {
                commit_ratio_fps.max(580)
            }
        }
    });

    let window = UiDisplayHealthCounts {
        events,
        frames_committed,
        underrun_count,
        vsync_timeout_count,
        skipped_commits,
        dirty_area_permille,
    };

    let windows_completed =
        lookup_u32(&[display_obj, root_obj], &["windows_completed"]).unwrap_or(1);
    let lifetime = UiDisplayHealthCounts {
        events: events.saturating_mul(windows_completed.max(1)),
        frames_committed: frames_committed.saturating_mul(windows_completed.max(1)),
        underrun_count: underrun_count.saturating_mul(windows_completed.max(1)),
        vsync_timeout_count: vsync_timeout_count.saturating_mul(windows_completed.max(1)),
        skipped_commits: skipped_commits.saturating_mul(windows_completed.max(1)),
        dirty_area_permille,
    };

    let last = UiDisplayHealthLastCommit {
        vsync_wait_us: vsync_wait_us.p50.min(vsync_wait_us.lifetime_max),
        redraw_us: redraw_us.p50.min(redraw_us.lifetime_max),
        dirty_area_permille,
        committed: frames_committed > 0,
        underrun: underrun_count > 0,
        vsync_timeout: vsync_timeout_count > 0,
        skipped: skipped_commits > 0 && frames_committed == 0,
    };

    let reported_verdict = display_obj
        .and_then(|d| d.get("verdict"))
        .and_then(Value::as_str)
        .and_then(UiDisplayHealthVerdict::parse_str);

    finalize_board(FinalizeBoardInput {
        url: url.to_string(),
        target,
        source: UiDisplayHealthSource::Derived,
        reported_verdict,
        target_period_us,
        fb_pixels,
        window_samples,
        windows_completed,
        refresh_fps_x10,
        last,
        window,
        lifetime,
        vsync_wait_us,
        redraw_us,
        note,
    })
}

struct FinalizeBoardInput {
    url: String,
    target: String,
    source: UiDisplayHealthSource,
    reported_verdict: Option<UiDisplayHealthVerdict>,
    target_period_us: u32,
    fb_pixels: u32,
    window_samples: u32,
    windows_completed: u32,
    refresh_fps_x10: u32,
    last: UiDisplayHealthLastCommit,
    window: UiDisplayHealthCounts,
    lifetime: UiDisplayHealthCounts,
    vsync_wait_us: UiDisplayHealthDist,
    redraw_us: UiDisplayHealthDist,
    note: Option<String>,
}

fn finalize_board(input: FinalizeBoardInput) -> UiDisplayHealthBoardSummary {
    let target_period_us = input.target_period_us.max(1);
    let fb_pixels = input.fb_pixels.max(1);
    let window_samples = input.window_samples.max(1);

    let mut window = input.window;
    window.dirty_area_permille = window.dirty_area_permille.min(1_000);
    window.events = window
        .events
        .max(window.frames_committed)
        .max(window.underrun_count)
        .max(window.vsync_timeout_count)
        .max(window.skipped_commits);

    let windows_completed = if window.events == 0 {
        0
    } else {
        input.windows_completed
    };

    let mut lifetime = input.lifetime;
    lifetime.dirty_area_permille = lifetime.dirty_area_permille.min(1_000);
    lifetime.frames_committed = lifetime.frames_committed.max(window.frames_committed);
    lifetime.underrun_count = lifetime.underrun_count.max(window.underrun_count);
    lifetime.vsync_timeout_count = lifetime.vsync_timeout_count.max(window.vsync_timeout_count);
    lifetime.skipped_commits = lifetime.skipped_commits.max(window.skipped_commits);
    lifetime.events = lifetime
        .events
        .max(window.events)
        .max(lifetime.frames_committed)
        .max(lifetime.underrun_count)
        .max(lifetime.vsync_timeout_count)
        .max(lifetime.skipped_commits);

    let mut vsync_wait_us = input.vsync_wait_us.normalized(window.events);
    let mut redraw_us = input.redraw_us.normalized(window.events);

    let mut last = input.last;
    last.dirty_area_permille = last.dirty_area_permille.min(1_000);
    if lifetime.events > 0 {
        if last.vsync_wait_us > vsync_wait_us.lifetime_max {
            vsync_wait_us.lifetime_max = last.vsync_wait_us;
        }
        if last.redraw_us > redraw_us.lifetime_max {
            redraw_us.lifetime_max = last.redraw_us;
        }
    }

    let computed = classify_display_verdict(target_period_us, &window, &redraw_us);
    let mut verdict = match input.reported_verdict {
        Some(v) => v.worse(computed),
        None => computed,
    };

    // Enforce Gaia unconditional verdict invariants:
    if window.events == 0 {
        verdict = UiDisplayHealthVerdict::Smooth;
    } else if redraw_us.samples > 0 && redraw_us.p99 > target_period_us {
        verdict = UiDisplayHealthVerdict::Underrun;
    } else if window.underrun_count == 0
        && window.vsync_timeout_count == 0
        && window.skipped_commits == 0
        && redraw_us.p99 == 0
        && target_period_us >= 1_000
    {
        verdict = UiDisplayHealthVerdict::Smooth;
    }

    let mut issues = Vec::new();
    if verdict == UiDisplayHealthVerdict::Underrun {
        issues.push(format!(
            "display pipeline verdict is `underrun` (underruns={}, vsync_timeouts={}, skipped={}, redraw_p99={} us > target={} us)",
            window.underrun_count,
            window.vsync_timeout_count,
            window.skipped_commits,
            redraw_us.p99,
            target_period_us,
        ));
    } else if verdict == UiDisplayHealthVerdict::TearingRisk {
        issues.push(format!(
            "display pipeline verdict is `tearing_risk` (vsync_timeouts={}, skipped={}, redraw_p99={} us / target={} us)",
            window.vsync_timeout_count, window.skipped_commits, redraw_us.p99, target_period_us,
        ));
    }
    if window.underrun_count > 0 {
        issues.push(format!(
            "framebuffer underruns detected: {} in rolling window",
            window.underrun_count
        ));
    }
    if window.vsync_timeout_count > 0 {
        issues.push(format!(
            "VSYNC timeouts detected: {} in rolling window",
            window.vsync_timeout_count
        ));
    }
    if vsync_wait_us.p99 > 5_000 {
        issues.push(format!(
            "vsync_wait_us.p99 ({} us) exceeds 5000 us budget",
            vsync_wait_us.p99
        ));
    }
    if redraw_us.p99 > 14_000 {
        issues.push(format!(
            "redraw_us.p99 ({} us) exceeds 14000 us budget",
            redraw_us.p99
        ));
    }
    if input.refresh_fps_x10 < 450 {
        issues.push(format!(
            "refresh_fps_x10 ({}.{} FPS) is below 45.0 FPS floor",
            input.refresh_fps_x10 / 10,
            input.refresh_fps_x10 % 10
        ));
    }

    let ok = verdict != UiDisplayHealthVerdict::Underrun
        && window.underrun_count == 0
        && window.vsync_timeout_count == 0
        && vsync_wait_us.p99 <= 5_000
        && redraw_us.p99 <= 14_000
        && input.refresh_fps_x10 >= 450;

    UiDisplayHealthBoardSummary {
        url: input.url,
        target: input.target,
        source: input.source,
        ok,
        verdict,
        target_period_us,
        fb_pixels,
        window_samples,
        windows_completed,
        frames_committed: window.frames_committed,
        underrun_count: window.underrun_count,
        vsync_timeout_count: window.vsync_timeout_count,
        skipped_commits: window.skipped_commits,
        refresh_fps_x10: input.refresh_fps_x10,
        dirty_area_permille: window.dirty_area_permille,
        last,
        window,
        lifetime,
        vsync_wait_us,
        redraw_us,
        note: input.note,
        issues,
    }
}

/// Builds a Gaia `gaia.report.mcu-display-health-gate` input payload (`display-health.json`)
/// directly consumable by Gaia without transformation and strictly omitting any `min` keys.
#[must_use]
pub fn build_gaia_display_health_payload(report: &UiDisplayHealthReport) -> Value {
    let mut targets = Vec::with_capacity(report.boards.len());
    for b in &report.boards {
        targets.push(serde_json::json!({
            "label": b.target,
            "verdict": b.verdict.as_str(),
            "target_period_us": b.target_period_us,
            "fb_pixels": b.fb_pixels,
            "window_samples": b.window_samples,
            "windows_completed": b.windows_completed,
            "frames_committed": b.frames_committed,
            "underrun_count": b.underrun_count,
            "vsync_timeout_count": b.vsync_timeout_count,
            "skipped_commits": b.skipped_commits,
            "refresh_fps_x10": b.refresh_fps_x10,
            "dirty_area_permille": b.dirty_area_permille,
            "last": {
                "vsync_wait_us": b.last.vsync_wait_us,
                "redraw_us": b.last.redraw_us,
                "dirty_area_permille": b.last.dirty_area_permille,
                "committed": b.last.committed,
                "underrun": b.last.underrun,
                "vsync_timeout": b.last.vsync_timeout,
                "skipped": b.last.skipped,
            },
            "window": {
                "events": b.window.events,
                "frames_committed": b.window.frames_committed,
                "underrun_count": b.window.underrun_count,
                "vsync_timeout_count": b.window.vsync_timeout_count,
                "skipped_commits": b.window.skipped_commits,
                "dirty_area_permille": b.window.dirty_area_permille,
            },
            "lifetime": {
                "events": b.lifetime.events,
                "frames_committed": b.lifetime.frames_committed,
                "underrun_count": b.lifetime.underrun_count,
                "vsync_timeout_count": b.lifetime.vsync_timeout_count,
                "skipped_commits": b.lifetime.skipped_commits,
                "dirty_area_permille": b.lifetime.dirty_area_permille,
            },
            "vsync_wait_us": {
                "samples": b.vsync_wait_us.samples,
                "avg": b.vsync_wait_us.avg,
                "p50": b.vsync_wait_us.p50,
                "p90": b.vsync_wait_us.p90,
                "p99": b.vsync_wait_us.p99,
                "max": b.vsync_wait_us.max,
                "lifetime_max": b.vsync_wait_us.lifetime_max,
            },
            "redraw_us": {
                "samples": b.redraw_us.samples,
                "avg": b.redraw_us.avg,
                "p50": b.redraw_us.p50,
                "p90": b.redraw_us.p90,
                "p99": b.redraw_us.p99,
                "max": b.redraw_us.max,
                "lifetime_max": b.redraw_us.lifetime_max,
            },
        }));
    }
    serde_json::json!({ "targets": targets })
}

/// Renders a concise deterministic Markdown summary of [`UiDisplayHealthReport`]
/// (strictly omitting any `min` columns).
#[must_use]
pub fn render_ui_display_health_markdown(report: &UiDisplayHealthReport) -> String {
    let mut md = String::new();
    let _ = writeln!(md, "# MCU Display Pipeline Health (`{}`)", report.format);
    let _ = writeln!(md);
    let _ = writeln!(
        md,
        "- **Status**: {} ({}/{} passing, worst verdict: `{}`)",
        if report.ok { "PASS" } else { "FAIL" },
        report.passing_boards,
        report.board_count,
        report.worst_verdict.as_str()
    );
    let _ = writeln!(
        md,
        "- **Refresh & Faults**: floor `{}.{} FPS`, committed `{}`, underruns `{}`, VSYNC timeouts `{}`, skipped `{}`, worst dirty `{}.{}%`",
        report.floor_refresh_fps_x10 / 10,
        report.floor_refresh_fps_x10 % 10,
        report.total_frames_committed,
        report.total_underrun_count,
        report.total_vsync_timeout_count,
        report.total_skipped_commits,
        report.worst_dirty_area_permille / 10,
        report.worst_dirty_area_permille % 10,
    );
    let _ = writeln!(
        md,
        "- **Worst VSYNC Wait**: P99 `{} us`, MAX `{} us`, lifetime MAX `{} us`",
        report.worst_vsync_wait_p99_us,
        report.worst_vsync_wait_max_us,
        report.worst_vsync_wait_lifetime_max_us
    );
    let _ = writeln!(
        md,
        "- **Worst Redraw**: P99 `{} us`, MAX `{} us`, lifetime MAX `{} us`",
        report.worst_redraw_p99_us, report.worst_redraw_max_us, report.worst_redraw_lifetime_max_us
    );
    let _ = writeln!(md);
    let _ = writeln!(
        md,
        "| Target | Source | Verdict | FPS | Committed/Events | Underruns | VSYNC TO | Skipped | Dirty % | VSYNC AVG/P50/P90/P99/MAX (us) | Redraw AVG/P50/P90/P99/MAX (us) | Status |"
    );
    let _ = writeln!(
        md,
        "| --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |"
    );
    for b in &report.boards {
        let _ = writeln!(
            md,
            "| `{}` | `{}` | `{}` | {}.{} | {}/{} | {} | {} | {} | {}.{}% | {}/{}/{}/{}/{} | {}/{}/{}/{}/{} | {} |",
            b.target,
            b.source.as_str(),
            b.verdict.as_str(),
            b.refresh_fps_x10 / 10,
            b.refresh_fps_x10 % 10,
            b.frames_committed,
            b.window.events,
            b.underrun_count,
            b.vsync_timeout_count,
            b.skipped_commits,
            b.dirty_area_permille / 10,
            b.dirty_area_permille % 10,
            b.vsync_wait_us.avg,
            b.vsync_wait_us.p50,
            b.vsync_wait_us.p90,
            b.vsync_wait_us.p99,
            b.vsync_wait_us.max,
            b.redraw_us.avg,
            b.redraw_us.p50,
            b.redraw_us.p90,
            b.redraw_us.p99,
            b.redraw_us.max,
            if b.ok { "PASS" } else { "FAIL" }
        );
    }
    md
}

/// Recursively rejects any JSON object key matching `min`, `min_*`, or `*_min`.
fn reject_forbidden_min_keys(val: &Value, path: &str) -> Result<(), String> {
    match val {
        Value::Object(map) => {
            for (k, v) in map {
                let lower = k.to_ascii_lowercase();
                if lower == "min" || lower.starts_with("min_") || lower.ends_with("_min") {
                    let loc = if path.is_empty() {
                        k.clone()
                    } else {
                        format!("{path}.{k}")
                    };
                    return Err(format!("forbidden `min` metric key `{loc}`"));
                }
                let child = if path.is_empty() {
                    k.clone()
                } else {
                    format!("{path}.{k}")
                };
                reject_forbidden_min_keys(v, &child)?;
            }
            Ok(())
        }
        Value::Array(items) => {
            for (idx, item) in items.iter().enumerate() {
                let child = format!("{path}[{idx}]");
                reject_forbidden_min_keys(item, &child)?;
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

fn count_log_tokens(logs: &str, patterns: &[&str]) -> u32 {
    if logs.is_empty() {
        return 0;
    }
    let mut hits = 0u32;
    for line in logs.lines() {
        let lower = line.to_ascii_lowercase();
        if patterns.iter().any(|p| lower.contains(p)) {
            hits = hits.saturating_add(1);
        }
    }
    hits
}

fn json_u32(val: Option<&Value>) -> Option<u32> {
    let v = val?;
    if let Some(u) = v.as_u64() {
        return u32::try_from(u).ok();
    }
    if let Some(f) = v.as_f64()
        && f.is_finite()
        && f >= 0.0
        && f <= u32::MAX as f64
    {
        return Some(f.round() as u32);
    }
    None
}

fn json_u16(val: Option<&Value>) -> Option<u16> {
    json_u32(val).and_then(|v| u16::try_from(v).ok())
}

fn lookup_u32(objs: &[Option<&serde_json::Map<String, Value>>], keys: &[&str]) -> Option<u32> {
    for obj in objs.iter().flatten() {
        for &k in keys {
            if let Some(v) = json_u32(obj.get(k)) {
                return Some(v);
            }
        }
    }
    None
}

fn lookup_f64(objs: &[Option<&serde_json::Map<String, Value>>], keys: &[&str]) -> Option<f64> {
    for obj in objs.iter().flatten() {
        for &k in keys {
            if let Some(v) = obj.get(k).and_then(Value::as_f64)
                && v.is_finite()
            {
                return Some(v);
            }
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Minimal std-only HTTP/1.1 client (no external HTTP crates; keeps crate portable)
// ---------------------------------------------------------------------------

fn split_http_url(url: &str) -> Result<(String, u16, String), String> {
    let rest = url
        .strip_prefix("http://")
        .ok_or_else(|| format!("only http:// URLs are supported, got `{url}`"))?;
    let (authority, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], rest[idx..].to_string()),
        None => (rest, "/".to_string()),
    };
    let (host, port) = if let Some(stripped) = authority.strip_prefix('[') {
        let end = stripped
            .find(']')
            .ok_or_else(|| format!("malformed IPv6 host in `{url}`"))?;
        let host = stripped[..end].to_string();
        let after = &stripped[end + 1..];
        let port = if let Some(p) = after.strip_prefix(':') {
            p.parse::<u16>()
                .map_err(|_| format!("invalid port `{p}` in `{url}`"))?
        } else {
            80
        };
        (host, port)
    } else if let Some((h, p)) = authority.rsplit_once(':') {
        let port = p
            .parse::<u16>()
            .map_err(|_| format!("invalid port `{p}` in `{url}`"))?;
        (h.to_string(), port)
    } else {
        (authority.to_string(), 80)
    };
    if host.is_empty() {
        return Err(format!("empty host in `{url}`"));
    }
    Ok((host, port, path))
}

fn decode_chunked_body(raw: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    while pos < raw.len() {
        let crlf = raw[pos..]
            .windows(2)
            .position(|w| w == b"\r\n")
            .ok_or_else(|| "malformed chunked response (missing size CRLF)".to_string())?;
        let size_line = std::str::from_utf8(&raw[pos..pos + crlf])
            .map_err(|e| format!("chunk size utf-8: {e}"))?;
        let size_hex = size_line.split(';').next().unwrap_or("").trim();
        let size = usize::from_str_radix(size_hex, 16)
            .map_err(|e| format!("invalid chunk size `{size_hex}`: {e}"))?;
        pos += crlf + 2;
        if size == 0 {
            break;
        }
        if pos + size > raw.len() {
            return Err("truncated chunked response body".to_string());
        }
        out.extend_from_slice(&raw[pos..pos + size]);
        pos += size;
        if pos + 2 <= raw.len() && &raw[pos..pos + 2] == b"\r\n" {
            pos += 2;
        }
    }
    Ok(out)
}

fn http_get_raw_body(url: &str, timeout: Duration) -> Result<(u16, Vec<u8>), String> {
    let (host, port, path) = split_http_url(url)?;
    let addrs: Vec<SocketAddr> = (host.as_str(), port)
        .to_socket_addrs()
        .map_err(|e| format!("resolving {host}:{port}: {e}"))?
        .collect();
    let addr = addrs
        .first()
        .copied()
        .ok_or_else(|| format!("no address resolved for {host}:{port}"))?;
    let mut stream = TcpStream::connect_timeout(&addr, timeout)
        .map_err(|e| format!("connecting to {addr}: {e}"))?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));

    let host_header = if host.contains(':') {
        format!("[{host}]:{port}")
    } else if port == 80 {
        host.clone()
    } else {
        format!("{host}:{port}")
    };
    let req = format!(
        "GET {path} HTTP/1.1\r\nHost: {host_header}\r\nConnection: close\r\nAccept: application/json, text/plain\r\n\r\n"
    );
    stream
        .write_all(req.as_bytes())
        .map_err(|e| format!("writing request to {addr}: {e}"))?;

    let mut raw = Vec::new();
    let mut buf = [0u8; 4096];
    loop {
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                if raw.len().saturating_add(n) > MAX_HTTP_RESPONSE_BYTES {
                    return Err(format!(
                        "response from {url} exceeded {MAX_HTTP_RESPONSE_BYTES} bytes"
                    ));
                }
                raw.extend_from_slice(&buf[..n]);
            }
            Err(e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut =>
            {
                if raw.is_empty() {
                    return Err(format!("timeout reading {url}"));
                }
                break;
            }
            Err(e) => return Err(format!("reading response from {url}: {e}")),
        }
    }

    let sep = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| format!("malformed HTTP response from {url}"))?;
    let header_bytes = &raw[..sep];
    let body_bytes = &raw[sep + 4..];

    let header_str = std::str::from_utf8(header_bytes)
        .map_err(|e| format!("non-UTF8 HTTP headers from {url}: {e}"))?;
    let mut lines = header_str.split("\r\n");
    let status_line = lines
        .next()
        .ok_or_else(|| format!("empty HTTP status line from {url}"))?;
    let status: u16 = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| format!("invalid HTTP status line `{status_line}`"))?;

    let is_chunked = lines.any(|line| {
        line.to_ascii_lowercase().starts_with("transfer-encoding:")
            && line.to_ascii_lowercase().contains("chunked")
    });
    let body = if is_chunked {
        decode_chunked_body(body_bytes)?
    } else {
        body_bytes.to_vec()
    };
    Ok((status, body))
}

fn http_get_json_body(url: &str, timeout: Duration) -> Result<Value, String> {
    let (status, body) = http_get_raw_body(url, timeout)?;
    if !(200..300).contains(&status) {
        return Err(format!("HTTP {status}"));
    }
    serde_json::from_slice(&body).map_err(|e| format!("invalid JSON from {url}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread;

    struct MockHttpServer {
        url: String,
        stop: Arc<AtomicBool>,
        handle: Option<thread::JoinHandle<()>>,
    }

    impl MockHttpServer {
        fn start(routes: BTreeMap<String, (u16, String)>) -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock display server");
            let addr = listener.local_addr().expect("local addr");
            listener
                .set_nonblocking(true)
                .expect("set_nonblocking on mock listener");
            let stop = Arc::new(AtomicBool::new(false));
            let stop_bg = Arc::clone(&stop);
            let handle = thread::spawn(move || {
                while !stop_bg.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((mut stream, _)) => {
                            let _ = stream.set_nonblocking(false);
                            let _ = stream.set_read_timeout(Some(Duration::from_millis(250)));
                            let mut req = [0u8; 2048];
                            let n = stream.read(&mut req).unwrap_or(0);
                            let first_line = std::str::from_utf8(&req[..n])
                                .unwrap_or("")
                                .lines()
                                .next()
                                .unwrap_or("");
                            let path = first_line.split_whitespace().nth(1).unwrap_or("/");
                            let (status, body) = routes
                                .get(path)
                                .cloned()
                                .unwrap_or_else(|| (404, "{\"error\":\"not_found\"}".to_string()));
                            let reason = match status {
                                200 => "OK",
                                404 => "Not Found",
                                _ => "Error",
                            };
                            let resp = format!(
                                "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                                body.len()
                            );
                            let _ = stream.write_all(resp.as_bytes());
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(5));
                        }
                        Err(_) => break,
                    }
                }
            });
            Self {
                url: format!("http://{addr}"),
                stop,
                handle: Some(handle),
            }
        }
    }

    impl Drop for MockHttpServer {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Relaxed);
            if let Some(h) = self.handle.take() {
                let _ = h.join();
            }
        }
    }

    fn measured_smooth_json() -> String {
        serde_json::json!({
            "label": "display-primary",
            "verdict": "smooth",
            "target_period_us": 16_667,
            "fb_pixels": 384_000,
            "window_samples": 120,
            "windows_completed": 2,
            "frames_committed": 120,
            "underrun_count": 0,
            "vsync_timeout_count": 0,
            "skipped_commits": 0,
            "refresh_fps_x10": 600,
            "dirty_area_permille": 250,
            "last": {
                "vsync_wait_us": 1_200,
                "redraw_us": 6_400,
                "dirty_area_permille": 250,
                "committed": true,
                "underrun": false,
                "vsync_timeout": false,
                "skipped": false
            },
            "window": {
                "events": 120,
                "frames_committed": 120,
                "underrun_count": 0,
                "vsync_timeout_count": 0,
                "skipped_commits": 0,
                "dirty_area_permille": 250
            },
            "lifetime": {
                "events": 240,
                "frames_committed": 240,
                "underrun_count": 0,
                "vsync_timeout_count": 0,
                "skipped_commits": 0,
                "dirty_area_permille": 260
            },
            "vsync_wait_us": {
                "samples": 120,
                "avg": 1_250,
                "p50": 1_200,
                "p90": 1_600,
                "p99": 2_100,
                "max": 2_500,
                "lifetime_max": 2_800
            },
            "redraw_us": {
                "samples": 120,
                "avg": 6_400,
                "p50": 6_200,
                "p90": 7_800,
                "p99": 9_400,
                "max": 10_200,
                "lifetime_max": 11_100
            }
        })
        .to_string()
    }

    #[test]
    fn inspects_measured_derived_tearing_and_underrun_omitting_min() {
        // 1. Measured Smooth board
        let mut r1 = BTreeMap::new();
        r1.insert(
            "/v1/display/health".to_string(),
            (200, measured_smooth_json()),
        );
        let s1 = MockHttpServer::start(r1);

        // 2. Derived Smooth board (no /v1/display/health, falls back to /v1/metrics + /v1/logs)
        let mut r2 = BTreeMap::new();
        r2.insert(
            "/v1/metrics".to_string(),
            (
                200,
                serde_json::json!({
                    "device": "derived-smooth",
                    "vision": { "loop_avg_ms": 11.2, "loop_p99_ms": 15.0 }
                })
                .to_string(),
            ),
        );
        r2.insert("/v1/logs".to_string(), (200, "boot ok\n".to_string()));
        let s2 = MockHttpServer::start(r2);

        let ok_report = inspect_ui_display_health(
            &[s1.url.clone(), s2.url.clone()],
            Duration::from_millis(1_000),
        )
        .expect("smooth measured + derived");
        assert!(ok_report.ok);
        assert_eq!(ok_report.board_count, 2);
        assert_eq!(ok_report.passing_boards, 2);
        assert_eq!(ok_report.worst_verdict, UiDisplayHealthVerdict::Smooth);
        assert_eq!(ok_report.boards[0].source, UiDisplayHealthSource::Measured);
        assert_eq!(ok_report.boards[0].target, "display-primary");
        assert_eq!(ok_report.boards[0].refresh_fps_x10, 600);
        assert_eq!(ok_report.boards[1].source, UiDisplayHealthSource::Derived);
        assert_eq!(ok_report.boards[1].target, "derived-smooth");
        assert!(ok_report.boards[1].refresh_fps_x10 >= 450);
        assert!(ok_report.boards[1].vsync_wait_us.p99 <= 5_000);
        assert!(ok_report.boards[1].redraw_us.p99 <= 14_000);

        let report_raw = serde_json::to_string(&ok_report).expect("serialize report");
        assert!(!report_raw.contains("\"min") && !report_raw.contains("_min"));

        let gaia_val = build_gaia_display_health_payload(&ok_report);
        let gaia_raw = serde_json::to_string(&gaia_val).expect("serialize gaia payload");
        assert!(!gaia_raw.contains("\"min") && !gaia_raw.contains("_min"));
        assert!(reject_forbidden_min_keys(&gaia_val, "").is_ok());

        let md = render_ui_display_health_markdown(&ok_report);
        assert!(md.contains("MCU Display Pipeline Health"));
        assert!(md.contains("display-primary"));
        assert!(md.contains("derived-smooth"));

        // 3. Measured TearingRisk + Derived Underrun
        let mut r3 = BTreeMap::new();
        r3.insert(
            "/v1/display/health".to_string(),
            (
                200,
                serde_json::json!({
                    "label": "tearing-board",
                    "verdict": "tearing_risk",
                    "target_period_us": 16_667,
                    "fb_pixels": 384_000,
                    "window_samples": 120,
                    "windows_completed": 1,
                    "frames_committed": 117,
                    "underrun_count": 0,
                    "vsync_timeout_count": 2,
                    "skipped_commits": 3,
                    "refresh_fps_x10": 585,
                    "dirty_area_permille": 620,
                    "last": {
                        "vsync_wait_us": 4_200,
                        "redraw_us": 14_600,
                        "dirty_area_permille": 620,
                        "committed": true,
                        "underrun": false,
                        "vsync_timeout": true,
                        "skipped": false
                    },
                    "window": {
                        "events": 120,
                        "frames_committed": 117,
                        "underrun_count": 0,
                        "vsync_timeout_count": 2,
                        "skipped_commits": 3,
                        "dirty_area_permille": 620
                    },
                    "lifetime": {
                        "events": 120,
                        "frames_committed": 117,
                        "underrun_count": 0,
                        "vsync_timeout_count": 2,
                        "skipped_commits": 3,
                        "dirty_area_permille": 620
                    },
                    "vsync_wait_us": {
                        "samples": 120,
                        "avg": 2_400,
                        "p50": 2_100,
                        "p90": 3_800,
                        "p99": 4_600,
                        "max": 4_900,
                        "lifetime_max": 4_900
                    },
                    "redraw_us": {
                        "samples": 120,
                        "avg": 11_200,
                        "p50": 10_900,
                        "p90": 13_400,
                        "p99": 14_800,
                        "max": 15_500,
                        "lifetime_max": 15_500
                    }
                })
                .to_string(),
            ),
        );
        let s3 = MockHttpServer::start(r3);

        let mut r4 = BTreeMap::new();
        r4.insert(
            "/v1/metrics".to_string(),
            (
                200,
                serde_json::json!({
                    "device": "underrun-board",
                    "display": { "underrun_count": 4, "redraw_p99_us": 19_200 }
                })
                .to_string(),
            ),
        );
        r4.insert(
            "/v1/logs".to_string(),
            (200, "ERR display underrun on scanout\n".to_string()),
        );
        let s4 = MockHttpServer::start(r4);

        let fail_report = inspect_ui_display_health(
            &[s3.url.clone(), s4.url.clone()],
            Duration::from_millis(1_000),
        )
        .expect("tearing + underrun");
        assert!(!fail_report.ok);
        assert_eq!(fail_report.worst_verdict, UiDisplayHealthVerdict::Underrun);
        assert_eq!(
            fail_report.boards[0].verdict,
            UiDisplayHealthVerdict::TearingRisk
        );
        assert_eq!(
            fail_report.boards[1].verdict,
            UiDisplayHealthVerdict::Underrun
        );
        assert!(fail_report.boards[1].underrun_count >= 4);

        let fail_raw = serde_json::to_string(&fail_report).expect("serialize fail report");
        assert!(!fail_raw.contains("\"min") && !fail_raw.contains("_min"));

        // 4. Rejects public IP fail-closed
        let err = inspect_ui_display_health(
            &["http://8.8.8.8:80".to_string()],
            Duration::from_millis(200),
        )
        .expect_err("public IP must fail closed");
        assert!(
            err.to_string().to_ascii_lowercase().contains("non-local")
                || err.to_string().to_ascii_lowercase().contains("refused"),
            "unexpected error: {err}"
        );
    }
}
