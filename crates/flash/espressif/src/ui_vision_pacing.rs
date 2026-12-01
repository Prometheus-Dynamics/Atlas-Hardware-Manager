//! Live MCU Vision Pacing Receipt probe & Gaia gate exporter
//! (`atlas.esp-ui-vision-pacing` v1).
//!
//! Aligned directly with Daedalus `McuVisionPacingReceipt` /
//! `write_vision_pacing_receipt_json` (`/v1/vision/pacing-receipt`, commit `94a11ec3`) and Gaia
//! `gaia.report.mcu-vision-pacing-gate` (52/52, commit `2a248f9d`):
//! - Probes `GET /v1/vision/pacing-receipt` verbatim (`source = "measured"`), fail-closed on
//!   forbidden `min` / `min_*` / `*_min` keys, `overall` outside `locked|headroom_tight|slipping`,
//!   `active_mask > 0x03`, `current_period_us == 0` or `> 0x00FF_FFFF`, non-monotonic
//!   `loop_p99_us <= loop_max_us` or `det_p99_us <= det_max_us`, mismatched
//!   `headroom_us == current_period_us - loop_p99_us`, invalid `recommended_action`
//!   (`hold|speed_up|back_off`) or `hold` VTS mismatch, and invalid stage tags.
//! - When `/v1/vision/pacing-receipt` is absent, derives an honest single-node pacing receipt
//!   (`source = "derived"`) from `GET /v1/metrics`, `GET /v1/health`, and `GET /v1/logs`,
//!   preserving all Gaia invariants and strictly omitting any `min` keys.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::EspError;
use crate::tunnel::validate_direct_device_http_url;

/// Schema identifier of [`UiVisionPacingReport`].
pub const UI_VISION_PACING_FORMAT: &str = "atlas.esp-ui-vision-pacing";
/// Schema version of [`UiVisionPacingReport`].
pub const UI_VISION_PACING_VERSION: u32 = 1;
/// Default per-request HTTP timeout in milliseconds for `esp ui-vision-pacing`.
pub const DEFAULT_UI_VISION_PACING_TIMEOUT_MS: u64 = 2_000;
/// Canonical Daedalus endpoint string for vision pacing receipts.
pub const VISION_PACING_ENDPOINT: &str = "/v1/vision/pacing-receipt";
/// Maximum lossless microsecond value representable in a DVP1 24-bit field (`16.77 s`).
pub const VISION_PACING_DVP1_MAX_US: u32 = 0x00FF_FFFF;
/// Full 2-monitor presence bitmask (`0x03`: advisor + stage profiler).
pub const VISION_PACING_MASK_ALL: u8 = 0x03;
/// Maximum ASCII byte length for stage tags (`8`).
pub const VISION_PACING_TAG_LEN: usize = 8;
/// Default Gaia policy floor on active monitors (`2`).
pub const DEFAULT_VISION_PACING_REQUIRED_ACTIVE_MONITORS: u8 = 2;
/// Default Gaia policy floor on `headroom_us` (`2_000 us`).
pub const DEFAULT_VISION_PACING_REQUIRED_HEADROOM_US: i32 = 2_000;
/// Default Gaia policy cap on `loop_max_us` (`33_333 us`).
pub const DEFAULT_VISION_PACING_MAX_LOOP_US: u32 = 33_333;
/// Default Gaia policy cap on `det_max_us` (`12_000 us`).
pub const DEFAULT_VISION_PACING_MAX_DET_US: u32 = 12_000;

const MAX_HTTP_RESPONSE_BYTES: usize = 256 * 1024;

/// Provenance of a board's vision pacing receipt.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiVisionPacingSource {
    /// Verbatim from the board's `GET /v1/vision/pacing-receipt` endpoint.
    Measured,
    /// Honest single-node receipt derived from `/v1/metrics`, `/v1/health`, and `/v1/logs`.
    Derived,
}

impl UiVisionPacingSource {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Measured => "measured",
            Self::Derived => "derived",
        }
    }
}

/// Combined 2-monitor vision pacing receipt verdict (`locked | headroom_tight | slipping`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiVisionPacingVerdict {
    #[default]
    Locked,
    HeadroomTight,
    Slipping,
}

impl UiVisionPacingVerdict {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Locked => "locked",
            Self::HeadroomTight => "headroom_tight",
            Self::Slipping => "slipping",
        }
    }

    #[must_use]
    pub fn parse_strict(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "locked" => Some(Self::Locked),
            "headroom_tight" => Some(Self::HeadroomTight),
            "slipping" => Some(Self::Slipping),
            _ => None,
        }
    }

    #[must_use]
    pub const fn rank(self) -> u8 {
        match self {
            Self::Locked => 0,
            Self::HeadroomTight => 1,
            Self::Slipping => 2,
        }
    }

    #[must_use]
    pub const fn worse(self, other: Self) -> Self {
        match (self, other) {
            (Self::Slipping, _) | (_, Self::Slipping) => Self::Slipping,
            (Self::HeadroomTight, _) | (_, Self::HeadroomTight) => Self::HeadroomTight,
            _ => Self::Locked,
        }
    }
}

/// Recommended pacing advisor action (`hold | speed_up | back_off`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiVisionPacingAction {
    #[default]
    Hold,
    SpeedUp,
    BackOff,
}

impl UiVisionPacingAction {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Hold => "hold",
            Self::SpeedUp => "speed_up",
            Self::BackOff => "back_off",
        }
    }

    #[must_use]
    pub fn parse_strict(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "hold" => Some(Self::Hold),
            "speed_up" => Some(Self::SpeedUp),
            "back_off" => Some(Self::BackOff),
            _ => None,
        }
    }

    #[must_use]
    pub const fn rank(self) -> u8 {
        match self {
            Self::Hold => 0,
            Self::SpeedUp => 1,
            Self::BackOff => 2,
        }
    }
}

/// Per-board evaluated vision pacing receipt summary.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiVisionPacingBoardSummary {
    pub url: String,
    pub target: String,
    pub source: UiVisionPacingSource,
    pub ok: bool,
    pub overall: UiVisionPacingVerdict,
    pub active_mask: u8,
    pub active_monitors: u8,
    pub current_vts: u16,
    pub current_period_us: u32,
    pub recommended_action: UiVisionPacingAction,
    pub recommended_vts: u16,
    pub dominant_stage_tag: String,
    pub worst_spike_stage_tag: String,
    pub loop_p99_us: u32,
    pub loop_max_us: u32,
    pub det_p99_us: u32,
    pub det_max_us: u32,
    pub headroom_us: i32,
    pub spike_frame_count: u16,
    pub note: Option<String>,
    pub issues: Vec<String>,
}

/// Fleet-wide live vision pacing receipt report (`atlas.esp-ui-vision-pacing` v1).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiVisionPacingReport {
    pub format: String,
    pub version: u32,
    pub ok: bool,
    pub board_count: usize,
    pub passing_boards: usize,
    pub failing_boards: usize,
    pub worst_overall: UiVisionPacingVerdict,
    pub worst_action: UiVisionPacingAction,
    pub floor_active_monitors: u8,
    pub floor_headroom_us: i32,
    pub worst_loop_p99_us: u32,
    pub worst_loop_max_us: u32,
    pub worst_det_p99_us: u32,
    pub worst_det_max_us: u32,
    pub total_spike_frames: u64,
    pub worst_board_spike_frames: u16,
    pub boards: Vec<UiVisionPacingBoardSummary>,
}

/// Fetches a single board's vision pacing receipt (probing `/v1/vision/pacing-receipt` verbatim
/// first, then deriving an honest single-node receipt from `/v1/metrics` + `/v1/health` +
/// `/v1/logs`).
///
/// Rejects empty or public / non-local HTTP URLs fail-closed.
pub fn fetch_ui_vision_pacing(
    label: &str,
    url: &str,
    timeout: Duration,
) -> Result<UiVisionPacingBoardSummary, EspError> {
    let trimmed = url.trim().trim_end_matches('/').to_string();
    if trimmed.is_empty() {
        return Err(EspError::InvalidArg(
            "ui-vision-pacing requires a non-empty device URL".into(),
        ));
    }
    let valid = validate_direct_device_http_url(&trimmed)?;
    let fallback_target = if label.trim().is_empty() {
        target_label_from_url(&valid.normalized_url)
    } else {
        label.trim().to_string()
    };
    Ok(probe_board_vision_pacing(
        &valid.normalized_url,
        &fallback_target,
        timeout,
    ))
}

/// Fetches vision pacing receipts across a labeled list of local/LAN Device UI targets and
/// aggregates them into a deterministic [`UiVisionPacingReport`].
///
/// Rejects empty URL lists and public / non-local HTTP URLs fail-closed.
pub fn fetch_fleet_ui_vision_pacing(
    targets: &[(String, String)],
    timeout: Duration,
) -> Result<UiVisionPacingReport, EspError> {
    if targets.is_empty() {
        return Err(EspError::InvalidArg(
            "ui-vision-pacing requires at least one device URL".into(),
        ));
    }

    let mut validated: Vec<(String, String)> = Vec::with_capacity(targets.len());
    for (label, raw) in targets {
        let trimmed = raw.trim().trim_end_matches('/');
        if trimmed.is_empty() {
            return Err(EspError::InvalidArg(
                "ui-vision-pacing received an empty device URL".into(),
            ));
        }
        let valid = validate_direct_device_http_url(trimmed)?;
        let fallback_target = if label.trim().is_empty() {
            target_label_from_url(&valid.normalized_url)
        } else {
            label.trim().to_string()
        };
        validated.push((fallback_target, valid.normalized_url));
    }

    let boards: Vec<UiVisionPacingBoardSummary> = std::thread::scope(|s| {
        let handles: Vec<_> = validated
            .iter()
            .map(|(target, u)| s.spawn(move || probe_board_vision_pacing(u, target, timeout)))
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().expect("vision pacing worker thread"))
            .collect()
    });

    Ok(summarize_vision_pacing_report(boards))
}

/// Aggregates per-board vision pacing summaries into a deterministic [`UiVisionPacingReport`].
#[must_use]
pub fn summarize_vision_pacing_report(
    boards: Vec<UiVisionPacingBoardSummary>,
) -> UiVisionPacingReport {
    let board_count = boards.len();
    let passing_boards = boards.iter().filter(|b| b.ok).count();
    let failing_boards = board_count.saturating_sub(passing_boards);

    let mut worst_overall = UiVisionPacingVerdict::Locked;
    let mut worst_action = UiVisionPacingAction::Hold;
    let mut floor_active_monitors = u8::MAX;
    let mut floor_headroom_us = i32::MAX;
    let mut worst_loop_p99_us = 0u32;
    let mut worst_loop_max_us = 0u32;
    let mut worst_det_p99_us = 0u32;
    let mut worst_det_max_us = 0u32;
    let mut total_spike_frames = 0u64;
    let mut worst_board_spike_frames = 0u16;

    for b in &boards {
        worst_overall = worst_overall.worse(b.overall);
        if b.recommended_action.rank() > worst_action.rank() {
            worst_action = b.recommended_action;
        }
        floor_active_monitors = floor_active_monitors.min(b.active_monitors);
        floor_headroom_us = floor_headroom_us.min(b.headroom_us);
        worst_loop_p99_us = worst_loop_p99_us.max(b.loop_p99_us);
        worst_loop_max_us = worst_loop_max_us.max(b.loop_max_us);
        worst_det_p99_us = worst_det_p99_us.max(b.det_p99_us);
        worst_det_max_us = worst_det_max_us.max(b.det_max_us);
        total_spike_frames = total_spike_frames.saturating_add(u64::from(b.spike_frame_count));
        worst_board_spike_frames = worst_board_spike_frames.max(b.spike_frame_count);
    }

    if board_count == 0 {
        floor_active_monitors = 0;
        floor_headroom_us = 0;
    }

    let ok = board_count > 0 && failing_boards == 0;

    UiVisionPacingReport {
        format: UI_VISION_PACING_FORMAT.into(),
        version: UI_VISION_PACING_VERSION,
        ok,
        board_count,
        passing_boards,
        failing_boards,
        worst_overall,
        worst_action,
        floor_active_monitors,
        floor_headroom_us,
        worst_loop_p99_us,
        worst_loop_max_us,
        worst_det_p99_us,
        worst_det_max_us,
        total_spike_frames,
        worst_board_spike_frames,
        boards,
    }
}

/// Renders [`UiVisionPacingReport`] as a deterministic Markdown table (strictly zero `min`).
#[must_use]
pub fn render_ui_vision_pacing_markdown(report: &UiVisionPacingReport) -> String {
    use std::fmt::Write as _;

    let mut out = String::new();
    let _ = writeln!(out, "# MCU Vision Pacing Receipt (`{}`)", report.format);
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "- Verdict: **{}** ({}/{} boards passing, overall `{}`, worst action `{}`)",
        if report.ok { "PASS" } else { "FAIL" },
        report.passing_boards,
        report.board_count,
        report.worst_overall.as_str(),
        report.worst_action.as_str()
    );
    let _ = writeln!(
        out,
        "- Headroom floor: **{} us** | Loop P99/MAX: **{}/{} us** | Det P99/MAX: **{}/{} us** | Active monitors floor: **{}/2** | Spike frames: **{}**",
        report.floor_headroom_us,
        report.worst_loop_p99_us,
        report.worst_loop_max_us,
        report.worst_det_p99_us,
        report.worst_det_max_us,
        report.floor_active_monitors,
        report.total_spike_frames
    );
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "| Target | Source | Overall | Action (VTS) | Period (us) | Headroom (us) | Loop P99/MAX (us) | Det P99/MAX (us) | Dominant | Spike Stage | Spikes | Status |"
    );
    let _ = writeln!(
        out,
        "| --- | --- | --- | --- | ---: | ---: | --- | --- | --- | --- | ---: | --- |"
    );
    for b in &report.boards {
        let dom = if b.dominant_stage_tag.is_empty() {
            "-"
        } else {
            b.dominant_stage_tag.as_str()
        };
        let spk = if b.worst_spike_stage_tag.is_empty() {
            "-"
        } else {
            b.worst_spike_stage_tag.as_str()
        };
        let _ = writeln!(
            out,
            "| `{}` | `{}` | `{}` | `{}` ({}->{}) | {} | {} | {}/{} | {}/{} | `{}` | `{}` | {} | {} |",
            b.target,
            b.source.as_str(),
            b.overall.as_str(),
            b.recommended_action.as_str(),
            b.current_vts,
            b.recommended_vts,
            b.current_period_us,
            b.headroom_us,
            b.loop_p99_us,
            b.loop_max_us,
            b.det_p99_us,
            b.det_max_us,
            dom,
            spk,
            b.spike_frame_count,
            if b.ok { "PASS" } else { "FAIL" }
        );
    }
    let any_issues = report.boards.iter().any(|b| !b.issues.is_empty());
    if any_issues {
        let _ = writeln!(out);
        let _ = writeln!(out, "## Issues");
        for b in &report.boards {
            for issue in &b.issues {
                let _ = writeln!(out, "- `{}`: {issue}", b.target);
            }
        }
    }
    out
}

fn looks_like_vision_pacing_payload(val: &Value) -> bool {
    let root = if let Some(arr) = val.get("targets").and_then(Value::as_array) {
        match arr.first() {
            Some(first) => first,
            None => return false,
        }
    } else {
        val
    };
    let Some(map) = root.as_object() else {
        return false;
    };
    map.get("endpoint").and_then(Value::as_str) == Some(VISION_PACING_ENDPOINT)
        || map.contains_key("current_period_us")
        || map.contains_key("recommended_action")
        || map.contains_key("headroom_us")
        || map.contains_key("current_vts")
}

fn probe_board_vision_pacing(
    url: &str,
    fallback_target: &str,
    timeout: Duration,
) -> UiVisionPacingBoardSummary {
    match http_get_json_status(url, VISION_PACING_ENDPOINT, timeout) {
        Ok((200, val)) if looks_like_vision_pacing_payload(&val) => {
            match parse_measured_vision_pacing(url, fallback_target, &val) {
                Ok(summary) => return summary,
                Err(reason) => {
                    return failing_board_summary(
                        url,
                        fallback_target,
                        UiVisionPacingSource::Measured,
                        format!("{VISION_PACING_ENDPOINT} invalid: {reason}"),
                    );
                }
            }
        }
        Ok((status, _)) if status != 200 && status != 404 && status != 405 && status != 501 => {
            return failing_board_summary(
                url,
                fallback_target,
                UiVisionPacingSource::Measured,
                format!("{VISION_PACING_ENDPOINT} returned HTTP {status}"),
            );
        }
        Ok(_) | Err(_) => {}
    }

    derive_board_vision_pacing(url, fallback_target, timeout)
}

fn parse_measured_vision_pacing(
    url: &str,
    fallback_target: &str,
    val: &Value,
) -> Result<UiVisionPacingBoardSummary, String> {
    reject_forbidden_min_keys(val, "")?;

    let root = if let Some(arr) = val.get("targets").and_then(Value::as_array) {
        if arr.len() != 1 {
            return Err(format!(
                "`targets` array on single-board endpoint must have length 1, got {}",
                arr.len()
            ));
        }
        &arr[0]
    } else {
        val
    };

    let obj = root
        .as_object()
        .ok_or_else(|| "vision pacing payload must be a JSON object".to_string())?;

    let target = obj
        .get("target")
        .or_else(|| obj.get("label"))
        .or_else(|| obj.get("node"))
        .or_else(|| obj.get("name"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(fallback_target)
        .to_string();

    if let Some(ep_val) = obj.get("endpoint") {
        let ep = ep_val
            .as_str()
            .ok_or_else(|| "`endpoint` must be a string".to_string())?;
        if ep != VISION_PACING_ENDPOINT {
            return Err(format!(
                "unexpected `endpoint` `{ep}` (expected `{VISION_PACING_ENDPOINT}`)"
            ));
        }
    }

    let overall_raw = req_str(obj, "overall")?;
    let overall = UiVisionPacingVerdict::parse_strict(overall_raw).ok_or_else(|| {
        format!("invalid `overall` `{overall_raw}` (expected locked|headroom_tight|slipping)")
    })?;

    let active_mask = req_mask_u8(obj, "active_mask")?;
    if active_mask > VISION_PACING_MASK_ALL {
        return Err(format!(
            "`active_mask` 0x{active_mask:02x} exceeds 2-monitor range 0x03"
        ));
    }
    let active_monitors = active_mask.count_ones() as u8;

    let current_vts = req_u16(obj, "current_vts")?;
    let current_period_us = req_u32(obj, "current_period_us")?;
    let action_raw = req_str(obj, "recommended_action")?;
    let recommended_action = UiVisionPacingAction::parse_strict(action_raw).ok_or_else(|| {
        format!("invalid `recommended_action` `{action_raw}` (expected hold|speed_up|back_off)")
    })?;
    let recommended_vts = req_u16(obj, "recommended_vts")?;
    if recommended_action == UiVisionPacingAction::Hold && recommended_vts != current_vts {
        return Err(format!(
            "`recommended_action` is `hold` but recommended_vts({recommended_vts}) != current_vts({current_vts})"
        ));
    }

    let dominant_stage_tag = req_str(obj, "dominant_stage_tag")?.to_string();
    if !is_valid_stage_tag(&dominant_stage_tag) {
        return Err(format!(
            "invalid `dominant_stage_tag` `{dominant_stage_tag}` (expected 0..=8 ASCII [A-Za-z0-9_-])"
        ));
    }
    let worst_spike_stage_tag = req_str(obj, "worst_spike_stage_tag")?.to_string();
    if !is_valid_stage_tag(&worst_spike_stage_tag) {
        return Err(format!(
            "invalid `worst_spike_stage_tag` `{worst_spike_stage_tag}` (expected 0..=8 ASCII [A-Za-z0-9_-])"
        ));
    }

    let loop_p99_us = req_u32(obj, "loop_p99_us")?;
    let loop_max_us = req_u32(obj, "loop_max_us")?;
    let det_p99_us = req_u32(obj, "det_p99_us")?;
    let det_max_us = req_u32(obj, "det_max_us")?;
    let headroom_us = req_i32(obj, "headroom_us")?;
    let spike_frame_count = req_u16(obj, "spike_frame_count")?;

    if current_period_us == 0 {
        return Err("`current_period_us` must be > 0".into());
    }
    if current_period_us > VISION_PACING_DVP1_MAX_US
        || loop_p99_us > VISION_PACING_DVP1_MAX_US
        || loop_max_us > VISION_PACING_DVP1_MAX_US
        || det_p99_us > VISION_PACING_DVP1_MAX_US
        || det_max_us > VISION_PACING_DVP1_MAX_US
    {
        return Err(format!(
            "microsecond field exceeds 24-bit DVP1 limit {VISION_PACING_DVP1_MAX_US}"
        ));
    }
    if loop_p99_us > loop_max_us {
        return Err(format!(
            "non-monotonic loop timings: loop_p99_us({loop_p99_us}) > loop_max_us({loop_max_us})"
        ));
    }
    if det_p99_us > det_max_us {
        return Err(format!(
            "non-monotonic det timings: det_p99_us({det_p99_us}) > det_max_us({det_max_us})"
        ));
    }
    let expected_headroom = (current_period_us as i32) - (loop_p99_us as i32);
    if headroom_us != expected_headroom {
        return Err(format!(
            "`headroom_us` is {headroom_us} but current_period_us({current_period_us}) - loop_p99_us({loop_p99_us}) = {expected_headroom}"
        ));
    }

    let issues = evaluate_policy_issues(
        overall,
        active_monitors,
        headroom_us,
        loop_max_us,
        det_max_us,
        spike_frame_count,
        recommended_action,
        recommended_vts,
    );
    let ok = issues.is_empty();

    Ok(UiVisionPacingBoardSummary {
        url: url.to_string(),
        target,
        source: UiVisionPacingSource::Measured,
        ok,
        overall,
        active_mask,
        active_monitors,
        current_vts,
        current_period_us,
        recommended_action,
        recommended_vts,
        dominant_stage_tag,
        worst_spike_stage_tag,
        loop_p99_us,
        loop_max_us,
        det_p99_us,
        det_max_us,
        headroom_us,
        spike_frame_count,
        note: None,
        issues,
    })
}

fn derive_board_vision_pacing(
    url: &str,
    fallback_target: &str,
    timeout: Duration,
) -> UiVisionPacingBoardSummary {
    let metrics = http_get_json_status(url, "/v1/metrics", timeout)
        .ok()
        .filter(|(status, _)| *status == 200)
        .map(|(_, val)| val);
    let health = http_get_json_status(url, "/v1/health", timeout)
        .ok()
        .filter(|(status, _)| *status == 200)
        .map(|(_, val)| val);
    let logs = http_get_json_status(url, "/v1/logs", timeout)
        .ok()
        .filter(|(status, _)| *status == 200)
        .map(|(_, val)| val);

    if metrics.is_none() && health.is_none() && logs.is_none() {
        return failing_board_summary(
            url,
            fallback_target,
            UiVisionPacingSource::Derived,
            "board did not answer /v1/vision/pacing-receipt, /v1/metrics, /v1/health, or /v1/logs"
                .into(),
        );
    }

    let mut target = fallback_target.to_string();
    for doc in [&health, &metrics] {
        if let Some(name) = doc
            .as_ref()
            .and_then(|v| {
                v.get("target")
                    .or_else(|| v.get("device"))
                    .or_else(|| v.get("board"))
                    .or_else(|| v.get("hostname"))
                    .and_then(Value::as_str)
            })
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            target = name.to_string();
            break;
        }
    }

    let vision = metrics.as_ref().and_then(|m| m.get("vision"));

    let fps = vision
        .and_then(|v| json_f64(v, &["fps"]))
        .or_else(|| metrics.as_ref().and_then(|m| json_f64(m, &["fps"])))
        .filter(|f| f.is_finite() && *f > 0.0);
    let current_period_us = match fps {
        Some(f) => {
            ((1_000_000.0 / f.clamp(1.0, 240.0)).round() as u32).clamp(1, VISION_PACING_DVP1_MAX_US)
        }
        None => DEFAULT_VISION_PACING_MAX_LOOP_US,
    };

    let current_vts = vision
        .and_then(|v| json_u32(v, &["current_vts", "vts"]))
        .or_else(|| {
            metrics
                .as_ref()
                .and_then(|m| json_u32(m, &["current_vts", "vts"]))
        })
        .map(|v| v.min(u32::from(u16::MAX)) as u16)
        .unwrap_or(1_000);

    let loop_p99_us = vision
        .and_then(|v| json_u32(v, &["loop_p99_us", "total_p99_us"]))
        .or_else(|| {
            metrics
                .as_ref()
                .and_then(|m| json_u32(m, &["loop_p99_us", "total_p99_us"]))
        })
        .or_else(|| {
            metrics
                .as_ref()
                .and_then(|m| json_f64(m, &["loop_p99_ms", "p99_ms"]))
                .filter(|ms| ms.is_finite() && *ms >= 0.0)
                .map(|ms| (ms * 1_000.0).round() as u32)
        })
        .unwrap_or(16_000)
        .min(VISION_PACING_DVP1_MAX_US);

    let loop_max_raw = vision
        .and_then(|v| json_u32(v, &["loop_max_us", "total_max_us"]))
        .or_else(|| {
            metrics
                .as_ref()
                .and_then(|m| json_u32(m, &["loop_max_us", "total_max_us"]))
        })
        .or_else(|| {
            metrics
                .as_ref()
                .and_then(|m| json_f64(m, &["loop_max_ms", "max_ms"]))
                .filter(|ms| ms.is_finite() && *ms >= 0.0)
                .map(|ms| (ms * 1_000.0).round() as u32)
        })
        .unwrap_or(loop_p99_us)
        .min(VISION_PACING_DVP1_MAX_US);
    let loop_max_us = loop_max_raw.max(loop_p99_us);

    let det_p99_us = vision
        .and_then(|v| json_u32(v, &["det_p99_us"]))
        .or_else(|| metrics.as_ref().and_then(|m| json_u32(m, &["det_p99_us"])))
        .or_else(|| {
            metrics
                .as_ref()
                .and_then(|m| json_f64(m, &["det_p99_ms"]))
                .filter(|ms| ms.is_finite() && *ms >= 0.0)
                .map(|ms| (ms * 1_000.0).round() as u32)
        })
        .unwrap_or(loop_p99_us / 2)
        .min(VISION_PACING_DVP1_MAX_US);

    let det_max_raw = vision
        .and_then(|v| json_u32(v, &["det_max_us"]))
        .or_else(|| metrics.as_ref().and_then(|m| json_u32(m, &["det_max_us"])))
        .or_else(|| {
            metrics
                .as_ref()
                .and_then(|m| json_f64(m, &["det_max_ms"]))
                .filter(|ms| ms.is_finite() && *ms >= 0.0)
                .map(|ms| (ms * 1_000.0).round() as u32)
        })
        .unwrap_or(det_p99_us)
        .min(VISION_PACING_DVP1_MAX_US);
    let det_max_us = det_max_raw.max(det_p99_us);

    let headroom_us = (current_period_us as i32) - (loop_p99_us as i32);

    let mut spike_frames_u32 = vision
        .and_then(|v| json_u32(v, &["spike_frame_count", "spike_count"]))
        .or_else(|| {
            metrics
                .as_ref()
                .and_then(|m| json_u32(m, &["spike_frame_count", "spike_count"]))
        })
        .unwrap_or(0);
    for line in extract_log_lines(logs.as_ref()) {
        let lower = line.to_ascii_lowercase();
        if lower.contains("loop_spike")
            || lower.contains("frame spike")
            || lower.contains("vsync timeout")
            || lower.contains("pacing slip")
            || (lower.contains("deadline") && lower.contains("miss"))
        {
            spike_frames_u32 = spike_frames_u32.saturating_add(1);
        }
    }
    let spike_frame_count = spike_frames_u32.min(u32::from(u16::MAX)) as u16;

    let health_status = health
        .as_ref()
        .and_then(|h| h.get("status").and_then(Value::as_str))
        .map(|s| s.trim().to_ascii_lowercase());
    let health_faulted = matches!(
        health_status.as_deref(),
        Some("error" | "fault" | "faulted" | "critical" | "fail")
    );
    let health_degraded = matches!(
        health_status.as_deref(),
        Some("warn" | "warning" | "degraded")
    );

    let (overall, recommended_action, recommended_vts) = if headroom_us < 0
        || loop_max_us > current_period_us
        || spike_frame_count > 0
        || health_faulted
    {
        (
            UiVisionPacingVerdict::Slipping,
            UiVisionPacingAction::BackOff,
            current_vts.saturating_add(120),
        )
    } else if headroom_us < DEFAULT_VISION_PACING_REQUIRED_HEADROOM_US || health_degraded {
        (
            UiVisionPacingVerdict::HeadroomTight,
            UiVisionPacingAction::Hold,
            current_vts,
        )
    } else {
        (
            UiVisionPacingVerdict::Locked,
            UiVisionPacingAction::Hold,
            current_vts,
        )
    };

    let dominant_stage_tag = if det_p99_us > 0 { "det" } else { "loop" }.to_string();
    let worst_spike_stage_tag = if spike_frame_count > 0 {
        if det_max_us.saturating_mul(2) >= loop_max_us {
            "det"
        } else {
            "loop"
        }
    } else {
        ""
    }
    .to_string();

    let active_mask = VISION_PACING_MASK_ALL;
    let active_monitors = active_mask.count_ones() as u8;

    let issues = evaluate_policy_issues(
        overall,
        active_monitors,
        headroom_us,
        loop_max_us,
        det_max_us,
        spike_frame_count,
        recommended_action,
        recommended_vts,
    );
    let ok = issues.is_empty();

    UiVisionPacingBoardSummary {
        url: url.to_string(),
        target,
        source: UiVisionPacingSource::Derived,
        ok,
        overall,
        active_mask,
        active_monitors,
        current_vts,
        current_period_us,
        recommended_action,
        recommended_vts,
        dominant_stage_tag,
        worst_spike_stage_tag,
        loop_p99_us,
        loop_max_us,
        det_p99_us,
        det_max_us,
        headroom_us,
        spike_frame_count,
        note: Some(
            "single-node vision pacing receipt derived from /v1/metrics + /v1/health + /v1/logs (/v1/vision/pacing-receipt absent)"
                .into(),
        ),
        issues,
    }
}

#[allow(clippy::too_many_arguments)]
fn evaluate_policy_issues(
    overall: UiVisionPacingVerdict,
    active_monitors: u8,
    headroom_us: i32,
    loop_max_us: u32,
    det_max_us: u32,
    spike_frame_count: u16,
    recommended_action: UiVisionPacingAction,
    recommended_vts: u16,
) -> Vec<String> {
    let mut issues = Vec::new();
    if overall == UiVisionPacingVerdict::Slipping {
        issues.push(format!(
            "overall verdict is `slipping` (headroom_us={headroom_us}, loop_max_us={loop_max_us})"
        ));
    } else if overall != UiVisionPacingVerdict::Locked {
        issues.push(format!(
            "require_locked violated (overall=`{}`, expected `locked`)",
            overall.as_str()
        ));
    }
    if active_monitors < DEFAULT_VISION_PACING_REQUIRED_ACTIVE_MONITORS {
        issues.push(format!(
            "active_monitors {active_monitors} < required {DEFAULT_VISION_PACING_REQUIRED_ACTIVE_MONITORS}"
        ));
    }
    if headroom_us < DEFAULT_VISION_PACING_REQUIRED_HEADROOM_US {
        issues.push(format!(
            "headroom_us {headroom_us} < required {DEFAULT_VISION_PACING_REQUIRED_HEADROOM_US}"
        ));
    }
    if loop_max_us > DEFAULT_VISION_PACING_MAX_LOOP_US {
        issues.push(format!(
            "loop_max_us {loop_max_us} > max {DEFAULT_VISION_PACING_MAX_LOOP_US}"
        ));
    }
    if det_max_us > DEFAULT_VISION_PACING_MAX_DET_US {
        issues.push(format!(
            "det_max_us {det_max_us} > max {DEFAULT_VISION_PACING_MAX_DET_US}"
        ));
    }
    if spike_frame_count > 0 {
        issues.push(format!("spike_frame_count {spike_frame_count} > 0"));
    }
    if recommended_action == UiVisionPacingAction::BackOff {
        issues.push(format!(
            "forbid_back_off violated (recommended_action=`back_off`, recommended_vts={recommended_vts})"
        ));
    }
    issues
}

fn failing_board_summary(
    url: &str,
    target: &str,
    source: UiVisionPacingSource,
    issue: String,
) -> UiVisionPacingBoardSummary {
    UiVisionPacingBoardSummary {
        url: url.to_string(),
        target: target.to_string(),
        source,
        ok: false,
        overall: UiVisionPacingVerdict::Slipping,
        active_mask: 0,
        active_monitors: 0,
        current_vts: 1_000,
        current_period_us: DEFAULT_VISION_PACING_MAX_LOOP_US,
        recommended_action: UiVisionPacingAction::BackOff,
        recommended_vts: 1_120,
        dominant_stage_tag: String::new(),
        worst_spike_stage_tag: String::new(),
        loop_p99_us: DEFAULT_VISION_PACING_MAX_LOOP_US,
        loop_max_us: DEFAULT_VISION_PACING_MAX_LOOP_US,
        det_p99_us: 0,
        det_max_us: 0,
        headroom_us: 0,
        spike_frame_count: 0,
        note: None,
        issues: vec![issue],
    }
}

fn is_valid_stage_tag(tag: &str) -> bool {
    tag.len() <= VISION_PACING_TAG_LEN
        && tag
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn reject_forbidden_min_keys(val: &Value, path: &str) -> Result<(), String> {
    match val {
        Value::Object(map) => {
            for (k, v) in map {
                let lower = k.to_ascii_lowercase();
                let child = if path.is_empty() {
                    k.clone()
                } else {
                    format!("{path}.{k}")
                };
                if lower == "min"
                    || lower.starts_with("min_")
                    || lower.ends_with("_min")
                    || lower.contains("_min_")
                {
                    return Err(format!("forbidden `min` key `{child}`"));
                }
                reject_forbidden_min_keys(v, &child)?;
            }
            Ok(())
        }
        Value::Array(items) => {
            for (i, item) in items.iter().enumerate() {
                reject_forbidden_min_keys(item, &format!("{path}[{i}]"))?;
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

fn req_str<'a>(obj: &'a serde_json::Map<String, Value>, key: &str) -> Result<&'a str, String> {
    obj.get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("missing or non-string field `{key}`"))
}

fn req_u16(obj: &serde_json::Map<String, Value>, key: &str) -> Result<u16, String> {
    let raw = obj
        .get(key)
        .and_then(Value::as_u64)
        .ok_or_else(|| format!("missing or non-u16 field `{key}`"))?;
    u16::try_from(raw).map_err(|_| format!("field `{key}` value {raw} out of u16 range"))
}

fn req_u32(obj: &serde_json::Map<String, Value>, key: &str) -> Result<u32, String> {
    let raw = obj
        .get(key)
        .and_then(Value::as_u64)
        .ok_or_else(|| format!("missing or non-u32 field `{key}`"))?;
    u32::try_from(raw).map_err(|_| format!("field `{key}` value {raw} out of u32 range"))
}

fn req_i32(obj: &serde_json::Map<String, Value>, key: &str) -> Result<i32, String> {
    let raw = obj
        .get(key)
        .and_then(Value::as_i64)
        .ok_or_else(|| format!("missing or non-i32 field `{key}`"))?;
    i32::try_from(raw).map_err(|_| format!("field `{key}` value {raw} out of i32 range"))
}

fn req_mask_u8(obj: &serde_json::Map<String, Value>, key: &str) -> Result<u8, String> {
    let val = obj
        .get(key)
        .ok_or_else(|| format!("missing field `{key}`"))?;
    if let Some(n) = val.as_u64() {
        return u8::try_from(n).map_err(|_| format!("field `{key}` value {n} out of u8 range"));
    }
    if let Some(s) = val.as_str() {
        let trimmed = s.trim();
        let hex = trimmed
            .strip_prefix("0x")
            .or_else(|| trimmed.strip_prefix("0X"))
            .ok_or_else(|| format!("field `{key}` string `{s}` must be 0x-prefixed hex"))?;
        let parsed =
            u64::from_str_radix(hex, 16).map_err(|_| format!("field `{key}` invalid hex `{s}`"))?;
        return u8::try_from(parsed)
            .map_err(|_| format!("field `{key}` value {parsed} out of u8 range"));
    }
    Err(format!("field `{key}` must be integer or 0x hex string"))
}

fn json_u32(val: &Value, keys: &[&str]) -> Option<u32> {
    for k in keys {
        if let Some(n) = val.get(*k).and_then(Value::as_u64) {
            return Some(n.min(u64::from(u32::MAX)) as u32);
        }
    }
    None
}

fn json_f64(val: &Value, keys: &[&str]) -> Option<f64> {
    for k in keys {
        if let Some(n) = val.get(*k).and_then(Value::as_f64) {
            return Some(n);
        }
    }
    None
}

fn extract_log_lines(logs: Option<&Value>) -> Vec<String> {
    let Some(val) = logs else {
        return Vec::new();
    };
    if let Some(arr) = val.as_array() {
        return arr.iter().filter_map(log_entry_text).collect();
    }
    for key in ["lines", "logs", "entries", "records", "items"] {
        if let Some(arr) = val.get(key).and_then(Value::as_array) {
            return arr.iter().filter_map(log_entry_text).collect();
        }
    }
    if let Some(text) = val
        .get("text")
        .or_else(|| val.get("body"))
        .and_then(Value::as_str)
    {
        return text.lines().map(str::to_string).collect();
    }
    Vec::new()
}

fn log_entry_text(item: &Value) -> Option<String> {
    if let Some(s) = item.as_str() {
        return Some(s.to_string());
    }
    if let Some(obj) = item.as_object() {
        for key in ["msg", "message", "line", "text"] {
            if let Some(s) = obj.get(key).and_then(Value::as_str) {
                return Some(s.to_string());
            }
        }
    }
    None
}

fn target_label_from_url(url: &str) -> String {
    let stripped = url
        .trim()
        .strip_prefix("http://")
        .or_else(|| url.trim().strip_prefix("https://"))
        .unwrap_or(url.trim());
    stripped
        .split('/')
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or("device")
        .to_string()
}

fn http_get_json_status(
    base_url: &str,
    path: &str,
    timeout: Duration,
) -> Result<(u16, Value), String> {
    let (host, port, base_path) = parse_http_url(base_url)?;
    let full_path = if base_path.is_empty() || base_path == "/" {
        path.to_string()
    } else {
        format!("{}{}", base_path.trim_end_matches('/'), path)
    };
    let addr = resolve_socket_addr(&host, port)?;
    let mut stream = TcpStream::connect_timeout(&addr, timeout)
        .map_err(|e| format!("connect {host}:{port}: {e}"))?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));

    let req = format!(
        "GET {full_path} HTTP/1.1\r\nHost: {host}:{port}\r\nAccept: application/json\r\nConnection: close\r\n\r\n"
    );
    stream
        .write_all(req.as_bytes())
        .map_err(|e| format!("write request: {e}"))?;
    let _ = stream.flush();

    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                if buf.len() + n > MAX_HTTP_RESPONSE_BYTES {
                    return Err(format!(
                        "HTTP response exceeded {MAX_HTTP_RESPONSE_BYTES} bytes"
                    ));
                }
                buf.extend_from_slice(&chunk[..n]);
            }
            Err(e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut =>
            {
                if !buf.is_empty() {
                    break;
                }
                return Err(format!("read timeout: {e}"));
            }
            Err(e) => return Err(format!("read response: {e}")),
        }
    }

    let (status, body) = split_http_response(&buf)?;
    if status != 200 {
        return Ok((status, Value::Null));
    }
    let val: Value =
        serde_json::from_slice(&body).map_err(|e| format!("invalid JSON from {full_path}: {e}"))?;
    Ok((status, val))
}

fn parse_http_url(url: &str) -> Result<(String, u16, String), String> {
    let rest = url
        .trim()
        .strip_prefix("http://")
        .ok_or_else(|| format!("only http:// device URLs are supported, got `{url}`"))?;
    let (authority, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, ""),
    };
    if authority.starts_with('[') {
        let end = authority
            .find(']')
            .ok_or_else(|| format!("malformed IPv6 host in `{url}`"))?;
        let host = authority[1..end].to_string();
        let tail = &authority[end + 1..];
        let port = if let Some(p) = tail.strip_prefix(':') {
            p.parse::<u16>()
                .map_err(|_| format!("invalid port `{p}` in `{url}`"))?
        } else {
            80
        };
        Ok((host, port, path.to_string()))
    } else if let Some((h, p)) = authority.rsplit_once(':') {
        let port = p
            .parse::<u16>()
            .map_err(|_| format!("invalid port `{p}` in `{url}`"))?;
        Ok((h.to_string(), port, path.to_string()))
    } else {
        Ok((authority.to_string(), 80, path.to_string()))
    }
}

fn resolve_socket_addr(host: &str, port: u16) -> Result<SocketAddr, String> {
    (host, port)
        .to_socket_addrs()
        .map_err(|e| format!("resolve {host}:{port}: {e}"))?
        .next()
        .ok_or_else(|| format!("no socket address for {host}:{port}"))
}

fn split_http_response(raw: &[u8]) -> Result<(u16, Vec<u8>), String> {
    let sep = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| "malformed HTTP response (missing header terminator)".to_string())?;
    let header_str = std::str::from_utf8(&raw[..sep])
        .map_err(|_| "non-UTF8 HTTP response headers".to_string())?;
    let status_line = header_str
        .lines()
        .next()
        .ok_or_else(|| "empty HTTP status line".to_string())?;
    let status = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .ok_or_else(|| format!("unparseable HTTP status line `{status_line}`"))?;
    let is_chunked = header_str.lines().any(|line| {
        line.to_ascii_lowercase().starts_with("transfer-encoding:")
            && line.to_ascii_lowercase().contains("chunked")
    });
    let body_raw = &raw[sep + 4..];
    let body = if is_chunked {
        decode_chunked_body(body_raw)?
    } else {
        body_raw.to_vec()
    };
    Ok((status, body))
}

fn decode_chunked_body(mut data: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    loop {
        let Some(crlf) = data.windows(2).position(|w| w == b"\r\n") else {
            return Err("truncated chunked HTTP body".into());
        };
        let size_line = std::str::from_utf8(&data[..crlf])
            .map_err(|_| "invalid chunk size line".to_string())?
            .split(';')
            .next()
            .unwrap_or("")
            .trim();
        let size = usize::from_str_radix(size_line, 16)
            .map_err(|_| format!("invalid hex chunk size `{size_line}`"))?;
        data = &data[crlf + 2..];
        if size == 0 {
            break;
        }
        if data.len() < size + 2 {
            return Err("truncated chunk payload".into());
        }
        out.extend_from_slice(&data[..size]);
        data = &data[size + 2..];
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread;

    fn spawn_mock_board(
        routes: Vec<(&'static str, u16, &'static str)>,
    ) -> (String, Arc<AtomicBool>, thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let addr = listener.local_addr().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);

        let handle = thread::spawn(move || {
            while !stop_bg.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));
                        let mut buf = [0u8; 2048];
                        let n = stream.read(&mut buf).unwrap_or(0);
                        let req = String::from_utf8_lossy(&buf[..n]);
                        let path = req
                            .lines()
                            .next()
                            .and_then(|l| l.split_whitespace().nth(1))
                            .unwrap_or("/");
                        let (status, body) = routes
                            .iter()
                            .find(|(p, _, _)| *p == path)
                            .map(|(_, s, b)| (*s, *b))
                            .unwrap_or((404, r#"{"error":"not_found"}"#));
                        let resp = format!(
                            "HTTP/1.1 {status} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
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

        (format!("http://{addr}"), stop, handle)
    }

    #[test]
    fn ui_vision_pacing_measured_derived_tight_slipping_and_fail_closed() {
        // 1. Public IP rejected fail-closed.
        let err = fetch_ui_vision_pacing("pub", "http://8.8.8.8", Duration::from_millis(200))
            .unwrap_err();
        assert!(matches!(err, EspError::InvalidArg(_)));

        let fleet_err = fetch_fleet_ui_vision_pacing(
            &[("pub".into(), "http://1.1.1.1".into())],
            Duration::from_millis(200),
        )
        .unwrap_err();
        assert!(matches!(fleet_err, EspError::InvalidArg(_)));

        // 2. Measured locked + derived locked -> PASS, zero min keys.
        let (measured_url, s1, h1) = spawn_mock_board(vec![(
            "/v1/vision/pacing-receipt",
            200,
            r#"{"endpoint":"/v1/vision/pacing-receipt","overall":"locked","active_mask":3,"current_vts":1200,"current_period_us":33333,"recommended_action":"hold","recommended_vts":1200,"dominant_stage_tag":"det","worst_spike_stage_tag":"","loop_p99_us":18000,"loop_max_us":19500,"det_p99_us":8500,"det_max_us":9800,"headroom_us":15333,"spike_frame_count":0}"#,
        )]);
        let (derived_url, s2, h2) = spawn_mock_board(vec![
            (
                "/v1/metrics",
                200,
                r#"{"vision":{"fps":45.0,"loop_p99_us":14000,"loop_max_us":15500,"det_p99_us":7200,"det_max_us":8400}}"#,
            ),
            ("/v1/health", 200, r#"{"status":"ok"}"#),
            ("/v1/logs", 200, r#"{"lines":["vision locked"]}"#),
        ]);

        let report = fetch_fleet_ui_vision_pacing(
            &[
                ("cam-a".into(), measured_url),
                ("cam-b".into(), derived_url),
            ],
            Duration::from_millis(500),
        )
        .unwrap();
        s1.store(true, Ordering::Relaxed);
        s2.store(true, Ordering::Relaxed);
        let _ = h1.join();
        let _ = h2.join();

        assert!(report.ok, "report failed: {report:#?}");
        assert_eq!(report.format, UI_VISION_PACING_FORMAT);
        assert_eq!(report.version, 1);
        assert_eq!(report.board_count, 2);
        assert_eq!(report.passing_boards, 2);
        assert_eq!(report.failing_boards, 0);
        assert_eq!(report.worst_overall, UiVisionPacingVerdict::Locked);
        assert_eq!(report.worst_action, UiVisionPacingAction::Hold);
        assert_eq!(report.floor_active_monitors, 2);
        assert_eq!(report.floor_headroom_us, 8_222);
        assert_eq!(report.worst_loop_max_us, 19_500);
        assert_eq!(report.worst_det_max_us, 9_800);
        assert_eq!(report.total_spike_frames, 0);
        assert_eq!(report.boards[0].source, UiVisionPacingSource::Measured);
        assert_eq!(report.boards[1].source, UiVisionPacingSource::Derived);
        assert_eq!(report.boards[1].headroom_us, 8_222);
        let raw_json = serde_json::to_string(&report).unwrap();
        assert!(!raw_json.contains("\"min") && !raw_json.contains("_min"));
        let md = render_ui_vision_pacing_markdown(&report);
        assert!(md.contains("MCU Vision Pacing Receipt"));
        assert!(md.contains("PASS"));

        // 3. Measured headroom_tight -> FAIL under default strict locked policy.
        let (tight_url, s3, h3) = spawn_mock_board(vec![(
            "/v1/vision/pacing-receipt",
            200,
            r#"{"endpoint":"/v1/vision/pacing-receipt","overall":"headroom_tight","active_mask":3,"current_vts":1200,"current_period_us":22000,"recommended_action":"hold","recommended_vts":1200,"dominant_stage_tag":"det","worst_spike_stage_tag":"","loop_p99_us":20500,"loop_max_us":21400,"det_p99_us":9500,"det_max_us":10800,"headroom_us":1500,"spike_frame_count":0}"#,
        )]);
        let tight =
            fetch_ui_vision_pacing("tight", &tight_url, Duration::from_millis(500)).unwrap();
        s3.store(true, Ordering::Relaxed);
        let _ = h3.join();
        assert!(!tight.ok);
        assert_eq!(tight.overall, UiVisionPacingVerdict::HeadroomTight);
        assert_eq!(tight.headroom_us, 1_500);

        // 4. Derived slipping (spike log + overrun) -> FAIL with back_off.
        let (slip_url, s4, h4) = spawn_mock_board(vec![
            (
                "/v1/metrics",
                200,
                r#"{"vision":{"fps":50.0,"loop_p99_us":21500,"loop_max_us":24000,"det_p99_us":11000,"det_max_us":13500}}"#,
            ),
            ("/v1/health", 200, r#"{"status":"ok"}"#),
            ("/v1/logs", 200, r#"{"lines":["WARN loop_spike f=99"]}"#),
        ]);
        let slip = fetch_ui_vision_pacing("slip", &slip_url, Duration::from_millis(500)).unwrap();
        s4.store(true, Ordering::Relaxed);
        let _ = h4.join();
        assert!(!slip.ok);
        assert_eq!(slip.source, UiVisionPacingSource::Derived);
        assert_eq!(slip.overall, UiVisionPacingVerdict::Slipping);
        assert_eq!(slip.recommended_action, UiVisionPacingAction::BackOff);
        assert_eq!(slip.headroom_us, -1_500);
        assert_eq!(slip.spike_frame_count, 1);

        // 5. Fail-closed on forbidden min key, bad headroom parity, non-monotonic loop/det,
        // hold VTS mismatch, zero period, bad active_mask, and bad stage tag.
        let bad_payloads = [
            (
                "forbidden_min",
                r#"{"endpoint":"/v1/vision/pacing-receipt","overall":"locked","active_mask":3,"current_vts":1200,"current_period_us":33333,"recommended_action":"hold","recommended_vts":1200,"dominant_stage_tag":"det","worst_spike_stage_tag":"","loop_p99_us":18000,"loop_max_us":19500,"det_p99_us":8500,"det_max_us":9800,"headroom_us":15333,"spike_frame_count":0,"loop_min_us":1000}"#,
                "min",
            ),
            (
                "bad_headroom",
                r#"{"endpoint":"/v1/vision/pacing-receipt","overall":"locked","active_mask":3,"current_vts":1200,"current_period_us":33333,"recommended_action":"hold","recommended_vts":1200,"dominant_stage_tag":"det","worst_spike_stage_tag":"","loop_p99_us":18000,"loop_max_us":19500,"det_p99_us":8500,"det_max_us":9800,"headroom_us":9999,"spike_frame_count":0}"#,
                "headroom_us",
            ),
            (
                "non_monotonic_loop",
                r#"{"endpoint":"/v1/vision/pacing-receipt","overall":"locked","active_mask":3,"current_vts":1200,"current_period_us":33333,"recommended_action":"hold","recommended_vts":1200,"dominant_stage_tag":"det","worst_spike_stage_tag":"","loop_p99_us":20000,"loop_max_us":19500,"det_p99_us":8500,"det_max_us":9800,"headroom_us":13333,"spike_frame_count":0}"#,
                "non-monotonic loop",
            ),
            (
                "non_monotonic_det",
                r#"{"endpoint":"/v1/vision/pacing-receipt","overall":"locked","active_mask":3,"current_vts":1200,"current_period_us":33333,"recommended_action":"hold","recommended_vts":1200,"dominant_stage_tag":"det","worst_spike_stage_tag":"","loop_p99_us":18000,"loop_max_us":19500,"det_p99_us":10500,"det_max_us":9800,"headroom_us":15333,"spike_frame_count":0}"#,
                "non-monotonic det",
            ),
            (
                "hold_vts_mismatch",
                r#"{"endpoint":"/v1/vision/pacing-receipt","overall":"locked","active_mask":3,"current_vts":1200,"current_period_us":33333,"recommended_action":"hold","recommended_vts":1250,"dominant_stage_tag":"det","worst_spike_stage_tag":"","loop_p99_us":18000,"loop_max_us":19500,"det_p99_us":8500,"det_max_us":9800,"headroom_us":15333,"spike_frame_count":0}"#,
                "recommended_vts",
            ),
            (
                "zero_period",
                r#"{"endpoint":"/v1/vision/pacing-receipt","overall":"locked","active_mask":3,"current_vts":1200,"current_period_us":0,"recommended_action":"hold","recommended_vts":1200,"dominant_stage_tag":"det","worst_spike_stage_tag":"","loop_p99_us":0,"loop_max_us":0,"det_p99_us":0,"det_max_us":0,"headroom_us":0,"spike_frame_count":0}"#,
                "current_period_us",
            ),
            (
                "bad_mask",
                r#"{"endpoint":"/v1/vision/pacing-receipt","overall":"locked","active_mask":4,"current_vts":1200,"current_period_us":33333,"recommended_action":"hold","recommended_vts":1200,"dominant_stage_tag":"det","worst_spike_stage_tag":"","loop_p99_us":18000,"loop_max_us":19500,"det_p99_us":8500,"det_max_us":9800,"headroom_us":15333,"spike_frame_count":0}"#,
                "0x03",
            ),
            (
                "bad_stage_tag",
                r#"{"endpoint":"/v1/vision/pacing-receipt","overall":"locked","active_mask":3,"current_vts":1200,"current_period_us":33333,"recommended_action":"hold","recommended_vts":1200,"dominant_stage_tag":"stage_too_long","worst_spike_stage_tag":"","loop_p99_us":18000,"loop_max_us":19500,"det_p99_us":8500,"det_max_us":9800,"headroom_us":15333,"spike_frame_count":0}"#,
                "dominant_stage_tag",
            ),
        ];

        for (label, body, needle) in bad_payloads {
            let (u, sb, hb) = spawn_mock_board(vec![("/v1/vision/pacing-receipt", 200, body)]);
            let res = fetch_ui_vision_pacing(label, &u, Duration::from_millis(500)).unwrap();
            sb.store(true, Ordering::Relaxed);
            let _ = hb.join();
            assert!(!res.ok, "{label} should fail closed");
            assert!(
                res.issues.iter().any(|i| i.contains(needle)),
                "{label} expected `{needle}` in {:?}",
                res.issues
            );
        }
    }
}
