//! Live MCU 3-Monitor Peripherals Health Receipt probe & Gaia gate exporter
//! (`atlas.esp-ui-peripherals-health` v1).
//!
//! Aligned directly with Daedalus `McuPeripheralsHealthReceipt` /
//! `write_peripherals_health_receipt_json` (`/v1/peripherals/health`, commit `0ca854ba`) and Gaia
//! `gaia.report.mcu-peripherals-health-gate` (49/49, commit `2bbebbf1`):
//! - Probes `GET /v1/peripherals/health` verbatim (`source = "measured"`), fail-closed on
//!   forbidden `min` / `min_*` / `*_min` keys, `active_monitor_mask > 0x07`,
//!   `nominal/degraded/faulted` count parity, 3-monitor parity across `imu`, `touch`, and `i2c`,
//!   absent-monitor invariants, `motion_blur_risk_permille` / `imu.detail` parity,
//!   `worst_touch_p99_us` / `touch.detail` parity, `total_i2c_errors` presence parity, and
//!   `overall`/`worst_monitor`/score parity.
//! - When `/v1/peripherals/health` is absent, derives an honest single-node 3-monitor receipt
//!   (`source = "derived"`) from `GET /v1/metrics`, `GET /v1/health`, and `GET /v1/logs`,
//!   preserving all Gaia invariants and strictly omitting any `min` keys.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::EspError;
use crate::tunnel::validate_direct_device_http_url;

/// Schema identifier of [`UiPeripheralsHealthReport`].
pub const UI_PERIPHERALS_HEALTH_FORMAT: &str = "atlas.esp-ui-peripherals-health";
/// Schema version of [`UiPeripheralsHealthReport`].
pub const UI_PERIPHERALS_HEALTH_VERSION: u32 = 1;
/// Default per-request HTTP timeout in milliseconds for `esp ui-peripherals-health`.
pub const DEFAULT_UI_PERIPHERALS_HEALTH_TIMEOUT_MS: u64 = 2_000;
/// Canonical peripheral monitor count (`3`: `imu`, `touch`, `i2c`).
pub const PERIPHERALS_HEALTH_MONITOR_COUNT: usize = 3;
/// Full 3-monitor presence bitmask (`0x07`).
pub const PERIPHERALS_HEALTH_FULL_MASK: u8 = 0x07;
/// Default `peripherals_score_permille` penalty per degraded monitor (`200`).
pub const DEFAULT_PERIPHERALS_DEGRADED_PENALTY: u16 = 200;
/// Default `peripherals_score_permille` penalty per faulted monitor (`450`).
pub const DEFAULT_PERIPHERALS_FAULTED_PENALTY: u16 = 450;
/// Default Gaia policy floor on `peripherals_score_permille` (`850`).
pub const DEFAULT_PERIPHERALS_REQUIRED_SCORE_PERMILLE: u16 = 850;
/// Default Gaia policy floor on active monitors (`3`).
pub const DEFAULT_PERIPHERALS_REQUIRED_ACTIVE_MONITORS: u8 = 3;
/// Default Gaia policy ceiling on `motion_blur_risk_permille` (`250`).
pub const DEFAULT_PERIPHERALS_MAX_MOTION_BLUR_RISK_PERMILLE: u16 = 250;
/// Default Gaia policy ceiling on `worst_touch_p99_us` (`15_000`).
pub const DEFAULT_PERIPHERALS_MAX_WORST_TOUCH_P99_US: u32 = 15_000;

/// Canonical peripheral monitor names in bitmask order (`0..=2`).
pub const PERIPHERALS_MONITOR_NAMES: [&str; 3] = ["imu", "touch", "i2c"];

const MAX_HTTP_RESPONSE_BYTES: usize = 256 * 1024;

/// Provenance of a board's peripherals health receipt.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiPeripheralsHealthSource {
    /// Verbatim from the board's `GET /v1/peripherals/health` endpoint.
    Measured,
    /// Single-node 3-monitor receipt derived honestly from `/v1/metrics`, `/v1/health`, and `/v1/logs`.
    Derived,
}

impl UiPeripheralsHealthSource {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Measured => "measured",
            Self::Derived => "derived",
        }
    }
}

/// Unified three-level peripherals health verdict (`Nominal | Degraded | Faulted`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiPeripheralsHealthVerdict {
    #[default]
    Nominal,
    Degraded,
    Faulted,
}

impl UiPeripheralsHealthVerdict {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Nominal => "nominal",
            Self::Degraded => "degraded",
            Self::Faulted => "faulted",
        }
    }

    #[must_use]
    pub fn parse_strict(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "nominal" => Some(Self::Nominal),
            "degraded" => Some(Self::Degraded),
            "faulted" => Some(Self::Faulted),
            _ => None,
        }
    }

    #[must_use]
    pub const fn rank(self) -> u8 {
        match self {
            Self::Nominal => 0,
            Self::Degraded => 1,
            Self::Faulted => 2,
        }
    }

    #[must_use]
    pub const fn worse(self, other: Self) -> Self {
        match (self, other) {
            (Self::Faulted, _) | (_, Self::Faulted) => Self::Faulted,
            (Self::Degraded, _) | (_, Self::Degraded) => Self::Degraded,
            _ => Self::Nominal,
        }
    }
}

/// Per-monitor evaluated entry inside `/v1/peripherals/health` (`imu`, `touch`, `i2c`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiPeripheralsMonitorEntry {
    pub name: String,
    pub present: bool,
    pub verdict: UiPeripheralsHealthVerdict,
    pub detail: u32,
}

/// Per-board evaluated 3-monitor peripherals health summary.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiPeripheralsHealthBoardSummary {
    pub url: String,
    pub target: String,
    pub source: UiPeripheralsHealthSource,
    pub ok: bool,
    pub overall: UiPeripheralsHealthVerdict,
    pub worst_monitor: String,
    pub active_monitor_mask: u8,
    pub active_monitor_count: u8,
    pub nominal_count: u8,
    pub degraded_count: u8,
    pub faulted_count: u8,
    pub peripherals_score_permille: u16,
    pub motion_blur_risk_permille: u16,
    pub total_i2c_errors: u32,
    pub worst_touch_p99_us: u32,
    pub monitors: Vec<UiPeripheralsMonitorEntry>,
    pub note: Option<String>,
    pub issues: Vec<String>,
}

/// Fleet-wide live 3-monitor peripherals health report (`atlas.esp-ui-peripherals-health` v1).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiPeripheralsHealthReport {
    pub format: String,
    pub version: u32,
    pub ok: bool,
    pub board_count: usize,
    pub passing_boards: usize,
    pub failing_boards: usize,
    pub worst_overall: UiPeripheralsHealthVerdict,
    pub worst_monitor: String,
    pub floor_peripherals_score_permille: u16,
    pub floor_active_monitors: u8,
    pub common_active_monitor_mask: u8,
    pub total_active_monitors: u64,
    pub total_nominal_monitors: u64,
    pub total_degraded_monitors: u64,
    pub total_faulted_monitors: u64,
    pub worst_degraded_count: u8,
    pub worst_faulted_count: u8,
    pub worst_motion_blur_risk_permille: u16,
    pub total_i2c_errors: u64,
    pub worst_touch_p99_us: u32,
    pub boards: Vec<UiPeripheralsHealthBoardSummary>,
}

/// Fetches a 3-monitor peripherals health receipt for a single local/LAN Device UI URL with an
/// explicit fallback target label.
pub fn fetch_ui_peripherals_health(
    label: &str,
    url: &str,
    timeout: Duration,
) -> Result<UiPeripheralsHealthBoardSummary, EspError> {
    let trimmed = url.trim().trim_end_matches('/').to_string();
    if trimmed.is_empty() {
        return Err(EspError::InvalidArg(
            "ui-peripherals-health requires a non-empty device URL".into(),
        ));
    }
    let valid = validate_direct_device_http_url(&trimmed)?;
    let fallback_target = if label.trim().is_empty() {
        target_label_from_url(&valid.normalized_url)
    } else {
        label.trim().to_string()
    };
    Ok(probe_board_peripherals_health(
        &valid.normalized_url,
        &fallback_target,
        timeout,
    ))
}

/// Fetches 3-monitor peripherals health receipts across a labeled list of local/LAN Device UI
/// targets and rolls them up into one [`UiPeripheralsHealthReport`].
pub fn fetch_fleet_ui_peripherals_health(
    targets: &[(String, String)],
    timeout: Duration,
) -> Result<UiPeripheralsHealthReport, EspError> {
    if targets.is_empty() {
        return Err(EspError::InvalidArg(
            "ui-peripherals-health requires at least one device URL".into(),
        ));
    }
    let mut validated: Vec<(String, String)> = Vec::with_capacity(targets.len());
    for (label, raw) in targets {
        let trimmed = raw.trim().trim_end_matches('/');
        if trimmed.is_empty() {
            return Err(EspError::InvalidArg(
                "ui-peripherals-health received an empty device URL".into(),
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

    let mut boards = Vec::with_capacity(validated.len());
    for (label, url) in validated {
        boards.push(probe_board_peripherals_health(&url, &label, timeout));
    }
    Ok(summarize_peripherals_health_report(boards))
}

/// Summarizes per-board peripherals health receipts into a [`UiPeripheralsHealthReport`].
#[must_use]
pub fn summarize_peripherals_health_report(
    boards: Vec<UiPeripheralsHealthBoardSummary>,
) -> UiPeripheralsHealthReport {
    let board_count = boards.len();
    let mut passing_boards = 0usize;
    let mut failing_boards = 0usize;
    let mut worst_overall = UiPeripheralsHealthVerdict::Nominal;
    let mut worst_monitor = "none".to_string();
    let mut worst_rank: u8 = 0;
    let mut worst_score: u16 = u16::MAX;
    let mut floor_peripherals_score_permille = 1_000u16;
    let mut floor_active_monitors = 3u8;
    let mut common_active_monitor_mask = PERIPHERALS_HEALTH_FULL_MASK;
    let mut total_active_monitors = 0u64;
    let mut total_nominal_monitors = 0u64;
    let mut total_degraded_monitors = 0u64;
    let mut total_faulted_monitors = 0u64;
    let mut worst_degraded_count = 0u8;
    let mut worst_faulted_count = 0u8;
    let mut worst_motion_blur_risk_permille = 0u16;
    let mut total_i2c_errors = 0u64;
    let mut worst_touch_p99_us = 0u32;

    for b in &boards {
        if b.ok {
            passing_boards += 1;
        } else {
            failing_boards += 1;
        }
        worst_overall = worst_overall.worse(b.overall);
        let b_rank = b.overall.rank();
        if b_rank > 0
            && (b_rank > worst_rank
                || (b_rank == worst_rank && b.peripherals_score_permille < worst_score))
        {
            worst_rank = b_rank;
            worst_score = b.peripherals_score_permille;
            if b.worst_monitor != "none" {
                worst_monitor = b.worst_monitor.clone();
            }
        }
        floor_peripherals_score_permille =
            floor_peripherals_score_permille.min(b.peripherals_score_permille);
        floor_active_monitors = floor_active_monitors.min(b.active_monitor_count);
        common_active_monitor_mask &= b.active_monitor_mask;
        total_active_monitors =
            total_active_monitors.saturating_add(u64::from(b.active_monitor_count));
        total_nominal_monitors = total_nominal_monitors.saturating_add(u64::from(b.nominal_count));
        total_degraded_monitors =
            total_degraded_monitors.saturating_add(u64::from(b.degraded_count));
        total_faulted_monitors = total_faulted_monitors.saturating_add(u64::from(b.faulted_count));
        worst_degraded_count = worst_degraded_count.max(b.degraded_count);
        worst_faulted_count = worst_faulted_count.max(b.faulted_count);
        worst_motion_blur_risk_permille =
            worst_motion_blur_risk_permille.max(b.motion_blur_risk_permille);
        total_i2c_errors = total_i2c_errors.saturating_add(u64::from(b.total_i2c_errors));
        worst_touch_p99_us = worst_touch_p99_us.max(b.worst_touch_p99_us);
    }

    if board_count == 0 {
        floor_peripherals_score_permille = 0;
        floor_active_monitors = 0;
        common_active_monitor_mask = 0;
    }

    let ok = board_count > 0 && failing_boards == 0;
    UiPeripheralsHealthReport {
        format: UI_PERIPHERALS_HEALTH_FORMAT.to_string(),
        version: UI_PERIPHERALS_HEALTH_VERSION,
        ok,
        board_count,
        passing_boards,
        failing_boards,
        worst_overall,
        worst_monitor,
        floor_peripherals_score_permille,
        floor_active_monitors,
        common_active_monitor_mask,
        total_active_monitors,
        total_nominal_monitors,
        total_degraded_monitors,
        total_faulted_monitors,
        worst_degraded_count,
        worst_faulted_count,
        worst_motion_blur_risk_permille,
        total_i2c_errors,
        worst_touch_p99_us,
        boards,
    }
}

/// Renders a human-readable Markdown report for [`UiPeripheralsHealthReport`].
#[must_use]
pub fn render_ui_peripherals_health_markdown(report: &UiPeripheralsHealthReport) -> String {
    let mut out = String::new();
    out.push_str("# MCU 3-Monitor Peripherals Health (`atlas.esp-ui-peripherals-health`)\n\n");
    let status = if report.ok { "PASS" } else { "FAIL" };
    let score_pct = f64::from(report.floor_peripherals_score_permille) / 10.0;
    let blur_pct = f64::from(report.worst_motion_blur_risk_permille) / 10.0;
    let touch_ms = f64::from(report.worst_touch_p99_us) / 1_000.0;
    out.push_str(&format!(
        "- Overall: **{status}** (verdict `{}` · {}/{} boards passing)\n",
        report.worst_overall.as_str(),
        report.passing_boards,
        report.board_count
    ));
    out.push_str(&format!(
        "- Peripherals score floor: **{score_pct:.1}%** (`{}` permille) · Active floor: **{}/3** (`0x{:02x}`)\n",
        report.floor_peripherals_score_permille,
        report.floor_active_monitors,
        report.common_active_monitor_mask
    ));
    out.push_str(&format!(
        "- Monitors: Nominal **{}** / Degraded **{}** / Faulted **{}** · Worst monitor: `{}`\n",
        report.total_nominal_monitors,
        report.total_degraded_monitors,
        report.total_faulted_monitors,
        report.worst_monitor
    ));
    out.push_str(&format!(
        "- Signals: blur risk **{blur_pct:.1}%** (`{}` permille) · touch p99 **{touch_ms:.2} ms** (`{}` us) · I2C errors **{}**\n\n",
        report.worst_motion_blur_risk_permille, report.worst_touch_p99_us, report.total_i2c_errors
    ));

    out.push_str(
        "| Target | Source | Verdict | Score | Active | N/D/F | Worst | Blur Risk | Touch p99 | I2C Errors | Status |\n",
    );
    out.push_str("| --- | --- | --- | ---: | --- | --- | --- | ---: | ---: | ---: | --- |\n");
    for b in &report.boards {
        let st = if b.ok { "PASS" } else { "FAIL" };
        let b_pct = f64::from(b.peripherals_score_permille) / 10.0;
        let b_blur = f64::from(b.motion_blur_risk_permille) / 10.0;
        let b_touch = f64::from(b.worst_touch_p99_us) / 1_000.0;
        out.push_str(&format!(
            "| `{}` | `{}` | `{}` | {b_pct:.1}% | {}/3 (0x{:02x}) | {}/{}/{} | `{}` | {b_blur:.1}% | {b_touch:.2} ms | {} | {} |\n",
            b.target,
            b.source.as_str(),
            b.overall.as_str(),
            b.active_monitor_count,
            b.active_monitor_mask,
            b.nominal_count,
            b.degraded_count,
            b.faulted_count,
            b.worst_monitor,
            b.total_i2c_errors,
            st
        ));
    }
    out
}

fn looks_like_peripherals_health_payload(val: &Value) -> bool {
    let Some(map) = val.as_object() else {
        return false;
    };
    map.contains_key("peripherals_score_permille")
        || map.contains_key("motion_blur_risk_permille")
        || map.contains_key("worst_touch_p99_us")
        || map.contains_key("total_i2c_errors")
        || (map.contains_key("active_monitor_mask") && map.contains_key("monitors"))
}

fn probe_board_peripherals_health(
    url: &str,
    fallback_target: &str,
    timeout: Duration,
) -> UiPeripheralsHealthBoardSummary {
    match http_get_json(url, "/v1/peripherals/health", timeout) {
        Ok((200, val)) if looks_like_peripherals_health_payload(&val) => {
            match parse_measured_peripherals_health(url, fallback_target, &val) {
                Ok(summary) => return summary,
                Err(reason) => {
                    return failing_board_summary(
                        url,
                        fallback_target,
                        UiPeripheralsHealthSource::Measured,
                        format!("/v1/peripherals/health invalid: {reason}"),
                    );
                }
            }
        }
        Ok((status, _)) if status != 200 && status != 404 && status != 405 && status != 501 => {
            return failing_board_summary(
                url,
                fallback_target,
                UiPeripheralsHealthSource::Measured,
                format!("/v1/peripherals/health returned HTTP {status}"),
            );
        }
        Ok(_) | Err(_) => {}
    }

    derive_board_peripherals_health(url, fallback_target, timeout)
}

fn parse_measured_peripherals_health(
    url: &str,
    fallback_target: &str,
    val: &Value,
) -> Result<UiPeripheralsHealthBoardSummary, String> {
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
        .ok_or_else(|| "peripherals health payload must be a JSON object".to_string())?;

    let target = obj
        .get("target")
        .or_else(|| obj.get("label"))
        .or_else(|| obj.get("name"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(fallback_target)
        .to_string();

    let overall_raw = req_str(obj, "overall")?;
    let overall = UiPeripheralsHealthVerdict::parse_strict(overall_raw).ok_or_else(|| {
        format!("invalid overall `{overall_raw}` (expected nominal|degraded|faulted)")
    })?;

    let worst_monitor = req_str(obj, "worst_monitor")?.trim().to_string();
    if worst_monitor != "none" && monitor_index(&worst_monitor).is_none() {
        return Err(format!(
            "invalid worst_monitor `{worst_monitor}` (expected none|imu|touch|i2c)"
        ));
    }

    let active_monitor_mask = req_mask_u8(obj, "active_monitor_mask")?;
    if active_monitor_mask > PERIPHERALS_HEALTH_FULL_MASK {
        return Err(format!(
            "active_monitor_mask 0x{active_monitor_mask:02x} exceeds 3-monitor range 0x07"
        ));
    }
    let active_monitor_count = active_monitor_mask.count_ones() as u8;

    let nominal_count = req_u8(obj, "nominal_count")?;
    let degraded_count = req_u8(obj, "degraded_count")?;
    let faulted_count = req_u8(obj, "faulted_count")?;
    let count_sum = u16::from(nominal_count)
        .saturating_add(u16::from(degraded_count))
        .saturating_add(u16::from(faulted_count));
    if count_sum != u16::from(active_monitor_count) {
        return Err(format!(
            "nominal_count ({nominal_count}) + degraded_count ({degraded_count}) + faulted_count ({faulted_count}) = {count_sum} != active_monitor_mask popcount ({active_monitor_count})"
        ));
    }

    let peripherals_score_permille = req_u16(obj, "peripherals_score_permille")?;
    if peripherals_score_permille > 1_000 {
        return Err(format!(
            "peripherals_score_permille {peripherals_score_permille} exceeds 1000"
        ));
    }
    if degraded_count == 0 && faulted_count == 0 && peripherals_score_permille != 1_000 {
        return Err(format!(
            "peripherals_score_permille must be 1000 when degraded_count=0 and faulted_count=0, got {peripherals_score_permille}"
        ));
    }

    let motion_blur_risk_permille = req_u16(obj, "motion_blur_risk_permille")?;
    if motion_blur_risk_permille > 1_000 {
        return Err(format!(
            "motion_blur_risk_permille {motion_blur_risk_permille} exceeds 1000"
        ));
    }
    let total_i2c_errors = req_u32(obj, "total_i2c_errors")?;
    let worst_touch_p99_us = req_u32(obj, "worst_touch_p99_us")?;

    let monitors_arr = obj
        .get("monitors")
        .and_then(Value::as_array)
        .ok_or_else(|| "missing or non-array field `monitors`".to_string())?;
    if monitors_arr.len() != PERIPHERALS_HEALTH_MONITOR_COUNT {
        return Err(format!(
            "expected {} monitors (imu, touch, i2c), found {}",
            PERIPHERALS_HEALTH_MONITOR_COUNT,
            monitors_arr.len()
        ));
    }

    let mut slots: [Option<UiPeripheralsMonitorEntry>; 3] = [None, None, None];
    for (idx, item) in monitors_arr.iter().enumerate() {
        let m_obj = item
            .as_object()
            .ok_or_else(|| format!("monitors[{idx}] must be a JSON object"))?;
        let m_name = req_str(m_obj, "name")?.trim();
        let slot = monitor_index(m_name).ok_or_else(|| {
            format!("monitors[{idx}] has unknown monitor `{m_name}` (expected imu|touch|i2c)")
        })?;
        if slots[slot].is_some() {
            return Err(format!("duplicate peripheral monitor `{m_name}`"));
        }
        let present = req_bool(m_obj, "present")?;
        let m_verdict_raw = req_str(m_obj, "verdict")?;
        let m_verdict = UiPeripheralsHealthVerdict::parse_strict(m_verdict_raw).ok_or_else(|| {
            format!("monitor `{m_name}` invalid verdict `{m_verdict_raw}` (expected nominal|degraded|faulted)")
        })?;
        let detail = req_u32(m_obj, "detail")?;

        let mask_bit = (active_monitor_mask & (1u8 << (slot as u8))) != 0;
        if present != mask_bit {
            return Err(format!(
                "monitor `{m_name}` present={present} does not match active_monitor_mask 0x{active_monitor_mask:02x}"
            ));
        }
        if !present && (m_verdict != UiPeripheralsHealthVerdict::Nominal || detail != 0) {
            return Err(format!(
                "absent monitor `{m_name}` must have verdict=`nominal` and detail=0 (got `{}` / {detail})",
                m_verdict.as_str()
            ));
        }

        slots[slot] = Some(UiPeripheralsMonitorEntry {
            name: m_name.to_string(),
            present,
            verdict: m_verdict,
            detail,
        });
    }

    let monitors: Vec<UiPeripheralsMonitorEntry> = slots
        .into_iter()
        .enumerate()
        .map(|(i, s)| {
            s.ok_or_else(|| {
                format!(
                    "missing required monitor `{}`",
                    PERIPHERALS_MONITOR_NAMES[i]
                )
            })
        })
        .collect::<Result<Vec<_>, _>>()?;

    // Presence & detail parity with Daedalus McuPeripheralsHealthReceipt::compose() and Gaia gate.
    if monitors[0].present {
        if u32::from(motion_blur_risk_permille) != monitors[0].detail {
            return Err(format!(
                "motion_blur_risk_permille ({motion_blur_risk_permille}) does not match present imu monitor detail ({})",
                monitors[0].detail
            ));
        }
    } else if motion_blur_risk_permille != 0 {
        return Err(format!(
            "motion_blur_risk_permille must be 0 when `imu` monitor is absent (got {motion_blur_risk_permille})"
        ));
    }

    if monitors[1].present {
        if worst_touch_p99_us != monitors[1].detail {
            return Err(format!(
                "worst_touch_p99_us ({worst_touch_p99_us}) does not match present touch monitor detail ({})",
                monitors[1].detail
            ));
        }
    } else if worst_touch_p99_us != 0 {
        return Err(format!(
            "worst_touch_p99_us must be 0 when `touch` monitor is absent (got {worst_touch_p99_us})"
        ));
    }

    if !monitors[2].present && total_i2c_errors != 0 {
        return Err(format!(
            "total_i2c_errors must be 0 when `i2c` monitor is absent (got {total_i2c_errors})"
        ));
    }

    // Recompute counts, overall, and worst_monitor from canonical monitor array.
    let mut calc_nominal = 0u8;
    let mut calc_degraded = 0u8;
    let mut calc_faulted = 0u8;
    let mut worst_rank = 0u8;
    let mut worst_detail = 0u32;
    let mut calc_worst_monitor = "none";

    for m in &monitors {
        if !m.present {
            continue;
        }
        let rank = m.verdict.rank();
        match m.verdict {
            UiPeripheralsHealthVerdict::Nominal => calc_nominal = calc_nominal.saturating_add(1),
            UiPeripheralsHealthVerdict::Degraded => calc_degraded = calc_degraded.saturating_add(1),
            UiPeripheralsHealthVerdict::Faulted => calc_faulted = calc_faulted.saturating_add(1),
        }
        if rank > 0
            && (rank > worst_rank
                || (rank == worst_rank
                    && (calc_worst_monitor == "none" || m.detail > worst_detail)))
        {
            worst_rank = rank;
            worst_detail = m.detail;
            calc_worst_monitor = m.name.as_str();
        }
    }

    if calc_nominal != nominal_count
        || calc_degraded != degraded_count
        || calc_faulted != faulted_count
    {
        return Err(format!(
            "monitor counts ({calc_nominal}N/{calc_degraded}D/{calc_faulted}F) do not match header counts ({nominal_count}N/{degraded_count}D/{faulted_count}F)"
        ));
    }

    let expected_overall = if calc_faulted > 0 {
        UiPeripheralsHealthVerdict::Faulted
    } else if calc_degraded > 0 {
        UiPeripheralsHealthVerdict::Degraded
    } else {
        UiPeripheralsHealthVerdict::Nominal
    };
    if overall != expected_overall {
        return Err(format!(
            "overall `{}` does not match computed `{}`",
            overall.as_str(),
            expected_overall.as_str()
        ));
    }
    if worst_monitor != calc_worst_monitor {
        return Err(format!(
            "worst_monitor `{worst_monitor}` does not match computed `{calc_worst_monitor}`"
        ));
    }

    let issues = evaluate_policy_issues(
        &target,
        overall,
        &worst_monitor,
        active_monitor_mask,
        active_monitor_count,
        degraded_count,
        faulted_count,
        peripherals_score_permille,
        motion_blur_risk_permille,
        total_i2c_errors,
        worst_touch_p99_us,
    );

    Ok(UiPeripheralsHealthBoardSummary {
        url: url.to_string(),
        target,
        source: UiPeripheralsHealthSource::Measured,
        ok: issues.is_empty(),
        overall,
        worst_monitor,
        active_monitor_mask,
        active_monitor_count,
        nominal_count,
        degraded_count,
        faulted_count,
        peripherals_score_permille,
        motion_blur_risk_permille,
        total_i2c_errors,
        worst_touch_p99_us,
        monitors,
        note: None,
        issues,
    })
}

fn derive_board_peripherals_health(
    url: &str,
    fallback_target: &str,
    timeout: Duration,
) -> UiPeripheralsHealthBoardSummary {
    let metrics = match http_get_json(url, "/v1/metrics", timeout) {
        Ok((200, v)) => Some(v),
        _ => None,
    };
    let health = match http_get_json(url, "/v1/health", timeout) {
        Ok((200, v)) => Some(v),
        _ => None,
    };
    let logs = match http_get_json(url, "/v1/logs", timeout) {
        Ok((200, v)) => Some(v),
        _ => None,
    };

    if metrics.is_none() && health.is_none() {
        return failing_board_summary(
            url,
            fallback_target,
            UiPeripheralsHealthSource::Derived,
            "unreachable: neither /v1/peripherals/health nor /v1/metrics|/v1/health answered HTTP 200".into(),
        );
    }

    if let Some(m) = metrics.as_ref()
        && let Err(e) = reject_forbidden_min_keys(m, "/v1/metrics")
    {
        return failing_board_summary(url, fallback_target, UiPeripheralsHealthSource::Derived, e);
    }
    if let Some(h) = health.as_ref()
        && let Err(e) = reject_forbidden_min_keys(h, "/v1/health")
    {
        return failing_board_summary(url, fallback_target, UiPeripheralsHealthSource::Derived, e);
    }

    let log_lines = extract_log_lines(logs.as_ref());
    let health_status = health
        .as_ref()
        .and_then(|v| v.get("status").and_then(Value::as_str))
        .unwrap_or("ok");
    let health_fault = matches!(
        health_status.trim().to_ascii_lowercase().as_str(),
        "err" | "error" | "fault" | "faulted" | "critical" | "fail"
    );

    let frames_err = metrics
        .as_ref()
        .and_then(|v| get_u64(v, &["frames_err", "frame_errors"]))
        .unwrap_or(0);

    // 1. IMU monitor (`imu`): motion_blur_risk_permille (0..=1000)
    let mut imu_fault_hits = 0u32;
    let mut imu_vib_hits = 0u32;
    let mut log_blur_permille: Option<u16> = None;

    // 2. Touch UI monitor (`touch`): worst_touch_p99_us
    let mut touch_fault_hits = 0u32;
    let mut touch_sluggish_hits = 0u32;
    let mut log_touch_p99_us: Option<u32> = None;

    // 3. I2C bus monitor (`i2c`): total_i2c_errors & err rate detail
    let mut i2c_fault_hits = 0u32;
    let mut i2c_err_hits = 0u32;
    let mut log_i2c_errors: Option<u32> = None;

    for line in &log_lines {
        let low = line.to_ascii_lowercase();
        if low.contains("imu fault")
            || low.contains("gyro fault")
            || low.contains("imu timeout")
            || low.contains("imu nack")
            || low.contains("accel fault")
        {
            imu_fault_hits = imu_fault_hits.saturating_add(1);
        } else if low.contains("motion blur")
            || low.contains("imu vibrat")
            || low.contains("high vibration")
        {
            imu_vib_hits = imu_vib_hits.saturating_add(1);
        }
        if let Some(blur) =
            extract_permille_from_line(&low, &["motion_blur_risk_permille=", "blur_risk="])
        {
            log_blur_permille = Some(log_blur_permille.map_or(blur, |cur| cur.max(blur)));
        }

        if low.contains("touch fault")
            || low.contains("touch timeout")
            || low.contains("touch nack")
            || low.contains("touch hang")
        {
            touch_fault_hits = touch_fault_hits.saturating_add(1);
        } else if low.contains("touch sluggish") || low.contains("touch lag") {
            touch_sluggish_hits = touch_sluggish_hits.saturating_add(1);
        }
        if let Some(us) = extract_u32_from_line(&low, &["touch_p99_us=", "worst_touch_p99_us="]) {
            log_touch_p99_us = Some(log_touch_p99_us.map_or(us, |cur| cur.max(us)));
        }

        if low.contains("i2c fault")
            || low.contains("i2c bus stuck")
            || low.contains("i2c hang")
            || low.contains("sda stuck")
        {
            i2c_fault_hits = i2c_fault_hits.saturating_add(1);
        } else if low.contains("i2c nack")
            || low.contains("i2c timeout")
            || low.contains("i2c err")
            || low.contains("i2c retry")
        {
            i2c_err_hits = i2c_err_hits.saturating_add(1);
        }
        if let Some(errs) = extract_u32_from_line(&low, &["total_i2c_errors=", "i2c_errors="]) {
            log_i2c_errors = Some(log_i2c_errors.map_or(errs, |cur| cur.max(errs)));
        }
    }

    let metric_blur = metrics
        .as_ref()
        .and_then(|v| get_u64(v, &["motion_blur_risk_permille", "imu_blur_risk_permille"]))
        .map(|n| n.min(1_000) as u16);
    let motion_blur_risk_permille =
        metric_blur
            .or(log_blur_permille)
            .unwrap_or(if imu_fault_hits > 0 {
                750
            } else if imu_vib_hits > 0 {
                350
            } else {
                0
            });
    let imu_verdict = if imu_fault_hits > 0 || health_fault {
        UiPeripheralsHealthVerdict::Faulted
    } else if motion_blur_risk_permille > DEFAULT_PERIPHERALS_MAX_MOTION_BLUR_RISK_PERMILLE
        || imu_vib_hits > 0
    {
        UiPeripheralsHealthVerdict::Degraded
    } else {
        UiPeripheralsHealthVerdict::Nominal
    };

    let metric_touch_p99_us = metrics
        .as_ref()
        .and_then(|v| {
            get_u64(
                v,
                &[
                    "worst_touch_p99_us",
                    "touch_p99_us",
                    "touch_response_p99_us",
                ],
            )
        })
        .and_then(|n| u32::try_from(n).ok());
    let worst_touch_p99_us =
        metric_touch_p99_us
            .or(log_touch_p99_us)
            .unwrap_or(if touch_fault_hits > 0 {
                35_000
            } else if touch_sluggish_hits > 0 {
                18_000
            } else if frames_err > 5 {
                12_000
            } else {
                2_500
            });
    let touch_verdict = if touch_fault_hits > 0 || worst_touch_p99_us > 30_000 {
        UiPeripheralsHealthVerdict::Faulted
    } else if touch_sluggish_hits > 0
        || worst_touch_p99_us > DEFAULT_PERIPHERALS_MAX_WORST_TOUCH_P99_US
    {
        UiPeripheralsHealthVerdict::Degraded
    } else {
        UiPeripheralsHealthVerdict::Nominal
    };

    let metric_i2c_errors = metrics
        .as_ref()
        .and_then(|v| get_u64(v, &["total_i2c_errors", "i2c_errors"]))
        .and_then(|n| u32::try_from(n).ok());
    let total_i2c_errors = metric_i2c_errors
        .or(log_i2c_errors)
        .unwrap_or(i2c_fault_hits.saturating_add(i2c_err_hits));
    let i2c_verdict = if i2c_fault_hits > 0 || total_i2c_errors >= 3 {
        UiPeripheralsHealthVerdict::Faulted
    } else if total_i2c_errors > 0 {
        UiPeripheralsHealthVerdict::Degraded
    } else {
        UiPeripheralsHealthVerdict::Nominal
    };
    let i2c_detail = if total_i2c_errors == 0 {
        0
    } else {
        total_i2c_errors.saturating_mul(100).min(1_000)
    };

    let monitors = vec![
        UiPeripheralsMonitorEntry {
            name: "imu".to_string(),
            present: true,
            verdict: imu_verdict,
            detail: u32::from(motion_blur_risk_permille),
        },
        UiPeripheralsMonitorEntry {
            name: "touch".to_string(),
            present: true,
            verdict: touch_verdict,
            detail: worst_touch_p99_us,
        },
        UiPeripheralsMonitorEntry {
            name: "i2c".to_string(),
            present: true,
            verdict: i2c_verdict,
            detail: i2c_detail,
        },
    ];

    let active_monitor_mask = PERIPHERALS_HEALTH_FULL_MASK;
    let active_monitor_count = 3u8;
    let mut nominal_count = 0u8;
    let mut degraded_count = 0u8;
    let mut faulted_count = 0u8;
    let mut score = 1_000u16;
    let mut worst_rank = 0u8;
    let mut worst_detail = 0u32;
    let mut worst_monitor = "none".to_string();

    for m in &monitors {
        match m.verdict {
            UiPeripheralsHealthVerdict::Nominal => nominal_count = nominal_count.saturating_add(1),
            UiPeripheralsHealthVerdict::Degraded => {
                degraded_count = degraded_count.saturating_add(1);
                score = score.saturating_sub(DEFAULT_PERIPHERALS_DEGRADED_PENALTY);
            }
            UiPeripheralsHealthVerdict::Faulted => {
                faulted_count = faulted_count.saturating_add(1);
                score = score.saturating_sub(DEFAULT_PERIPHERALS_FAULTED_PENALTY);
            }
        }
        let rank = m.verdict.rank();
        if rank > 0
            && (rank > worst_rank
                || (rank == worst_rank && (worst_monitor == "none" || m.detail > worst_detail)))
        {
            worst_rank = rank;
            worst_detail = m.detail;
            worst_monitor = m.name.clone();
        }
    }

    let overall = if faulted_count > 0 {
        UiPeripheralsHealthVerdict::Faulted
    } else if degraded_count > 0 {
        UiPeripheralsHealthVerdict::Degraded
    } else {
        UiPeripheralsHealthVerdict::Nominal
    };

    let target = fallback_target.to_string();
    let issues = evaluate_policy_issues(
        &target,
        overall,
        &worst_monitor,
        active_monitor_mask,
        active_monitor_count,
        degraded_count,
        faulted_count,
        score,
        motion_blur_risk_permille,
        total_i2c_errors,
        worst_touch_p99_us,
    );

    UiPeripheralsHealthBoardSummary {
        url: url.to_string(),
        target,
        source: UiPeripheralsHealthSource::Derived,
        ok: issues.is_empty(),
        overall,
        worst_monitor,
        active_monitor_mask,
        active_monitor_count,
        nominal_count,
        degraded_count,
        faulted_count,
        peripherals_score_permille: score,
        motion_blur_risk_permille,
        total_i2c_errors,
        worst_touch_p99_us,
        monitors,
        note: Some(
            "derived from /v1/metrics + /v1/health + /v1/logs (/v1/peripherals/health absent)"
                .into(),
        ),
        issues,
    }
}

#[allow(clippy::too_many_arguments)]
fn evaluate_policy_issues(
    label: &str,
    overall: UiPeripheralsHealthVerdict,
    worst_monitor: &str,
    active_monitor_mask: u8,
    active_monitor_count: u8,
    degraded_count: u8,
    faulted_count: u8,
    peripherals_score_permille: u16,
    motion_blur_risk_permille: u16,
    total_i2c_errors: u32,
    worst_touch_p99_us: u32,
) -> Vec<String> {
    let mut issues = Vec::new();
    if peripherals_score_permille < DEFAULT_PERIPHERALS_REQUIRED_SCORE_PERMILLE {
        issues.push(format!(
            "{label}: peripherals_score_permille {peripherals_score_permille} below required {DEFAULT_PERIPHERALS_REQUIRED_SCORE_PERMILLE}"
        ));
    }
    if active_monitor_count < DEFAULT_PERIPHERALS_REQUIRED_ACTIVE_MONITORS {
        issues.push(format!(
            "{label}: active_monitor_count {active_monitor_count} (0x{active_monitor_mask:02x}) below required {DEFAULT_PERIPHERALS_REQUIRED_ACTIVE_MONITORS}"
        ));
    }
    if degraded_count > 0 {
        issues.push(format!(
            "{label}: degraded_count {degraded_count} exceeds max_degraded_count 0"
        ));
    }
    if faulted_count > 0 || overall == UiPeripheralsHealthVerdict::Faulted {
        issues.push(format!(
            "{label}: faulted_count {faulted_count} (overall `{}`, worst_monitor `{worst_monitor}`) violates require_zero_faulted_count",
            overall.as_str()
        ));
    }
    if motion_blur_risk_permille > DEFAULT_PERIPHERALS_MAX_MOTION_BLUR_RISK_PERMILLE {
        issues.push(format!(
            "{label}: motion_blur_risk_permille {motion_blur_risk_permille} exceeds ceiling {DEFAULT_PERIPHERALS_MAX_MOTION_BLUR_RISK_PERMILLE}"
        ));
    }
    if total_i2c_errors > 0 {
        issues.push(format!(
            "{label}: total_i2c_errors {total_i2c_errors} exceeds ceiling 0"
        ));
    }
    if worst_touch_p99_us > DEFAULT_PERIPHERALS_MAX_WORST_TOUCH_P99_US {
        issues.push(format!(
            "{label}: worst_touch_p99_us {worst_touch_p99_us} exceeds ceiling {DEFAULT_PERIPHERALS_MAX_WORST_TOUCH_P99_US}"
        ));
    }
    issues
}

fn failing_board_summary(
    url: &str,
    target: &str,
    source: UiPeripheralsHealthSource,
    issue: String,
) -> UiPeripheralsHealthBoardSummary {
    UiPeripheralsHealthBoardSummary {
        url: url.to_string(),
        target: target.to_string(),
        source,
        ok: false,
        overall: UiPeripheralsHealthVerdict::Faulted,
        worst_monitor: "none".to_string(),
        active_monitor_mask: 0,
        active_monitor_count: 0,
        nominal_count: 0,
        degraded_count: 0,
        faulted_count: 0,
        peripherals_score_permille: 0,
        motion_blur_risk_permille: 0,
        total_i2c_errors: 0,
        worst_touch_p99_us: 0,
        monitors: PERIPHERALS_MONITOR_NAMES
            .iter()
            .map(|&name| UiPeripheralsMonitorEntry {
                name: name.to_string(),
                present: false,
                verdict: UiPeripheralsHealthVerdict::Nominal,
                detail: 0,
            })
            .collect(),
        note: None,
        issues: vec![issue],
    }
}

fn monitor_index(name: &str) -> Option<usize> {
    PERIPHERALS_MONITOR_NAMES.iter().position(|&n| n == name)
}

fn is_forbidden_min_key(key: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    lower == "min" || lower.starts_with("min_") || lower.ends_with("_min")
}

fn reject_forbidden_min_keys(val: &Value, path: &str) -> Result<(), String> {
    match val {
        Value::Object(map) => {
            for (k, v) in map {
                let child = if path.is_empty() {
                    k.clone()
                } else {
                    format!("{path}.{k}")
                };
                if is_forbidden_min_key(k) {
                    return Err(format!(
                        "forbidden `min` metric key `{child}` in MCU peripherals health payload"
                    ));
                }
                reject_forbidden_min_keys(v, &child)?;
            }
            Ok(())
        }
        Value::Array(items) => {
            for (i, item) in items.iter().enumerate() {
                let child = if path.is_empty() {
                    format!("[{i}]")
                } else {
                    format!("{path}[{i}]")
                };
                reject_forbidden_min_keys(item, &child)?;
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

fn req_bool(obj: &serde_json::Map<String, Value>, key: &str) -> Result<bool, String> {
    obj.get(key)
        .and_then(Value::as_bool)
        .ok_or_else(|| format!("missing or non-boolean field `{key}`"))
}

fn req_u32(obj: &serde_json::Map<String, Value>, key: &str) -> Result<u32, String> {
    let raw = obj
        .get(key)
        .and_then(Value::as_u64)
        .ok_or_else(|| format!("missing or non-unsigned-integer field `{key}`"))?;
    u32::try_from(raw).map_err(|_| format!("field `{key}` value {raw} exceeds u32::MAX"))
}

fn req_u16(obj: &serde_json::Map<String, Value>, key: &str) -> Result<u16, String> {
    let raw = obj
        .get(key)
        .and_then(Value::as_u64)
        .ok_or_else(|| format!("missing or non-unsigned-integer field `{key}`"))?;
    u16::try_from(raw).map_err(|_| format!("field `{key}` value {raw} exceeds u16::MAX"))
}

fn req_u8(obj: &serde_json::Map<String, Value>, key: &str) -> Result<u8, String> {
    let raw = obj
        .get(key)
        .and_then(Value::as_u64)
        .ok_or_else(|| format!("missing or non-unsigned-integer field `{key}`"))?;
    u8::try_from(raw).map_err(|_| format!("field `{key}` value {raw} exceeds u8::MAX"))
}

fn req_mask_u8(obj: &serde_json::Map<String, Value>, key: &str) -> Result<u8, String> {
    match obj.get(key) {
        Some(Value::Number(n)) => {
            let raw = n
                .as_u64()
                .ok_or_else(|| format!("field `{key}` must be an unsigned integer"))?;
            u8::try_from(raw).map_err(|_| format!("field `{key}` value {raw} exceeds u8::MAX"))
        }
        Some(Value::String(s)) => {
            let trimmed = s.trim();
            let hex = trimmed
                .strip_prefix("0x")
                .or_else(|| trimmed.strip_prefix("0X"))
                .ok_or_else(|| format!("field `{key}` hex string `{s}` must start with 0x"))?;
            u8::from_str_radix(hex, 16)
                .map_err(|_| format!("field `{key}` has invalid hex mask `{s}`"))
        }
        _ => Err(format!(
            "missing or invalid field `{key}` (expected u8 or 0x.. hex string)"
        )),
    }
}

fn get_u64(val: &Value, keys: &[&str]) -> Option<u64> {
    let map = val.as_object()?;
    for k in keys {
        if let Some(n) = map.get(*k).and_then(Value::as_u64) {
            return Some(n);
        }
    }
    None
}

fn extract_log_lines(val: Option<&Value>) -> Vec<String> {
    let Some(v) = val else {
        return Vec::new();
    };
    if let Some(arr) = v.get("lines").and_then(Value::as_array) {
        return arr
            .iter()
            .filter_map(Value::as_str)
            .map(ToString::to_string)
            .collect();
    }
    if let Some(arr) = v.as_array() {
        return arr
            .iter()
            .filter_map(Value::as_str)
            .map(ToString::to_string)
            .collect();
    }
    Vec::new()
}

fn extract_u32_from_line(line: &str, prefixes: &[&str]) -> Option<u32> {
    for prefix in prefixes {
        if let Some(pos) = line.find(prefix) {
            let rest = &line[pos + prefix.len()..];
            let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
            if let Ok(n) = digits.parse::<u32>() {
                return Some(n);
            }
        }
    }
    None
}

fn extract_permille_from_line(line: &str, prefixes: &[&str]) -> Option<u16> {
    extract_u32_from_line(line, prefixes).map(|n| n.min(1_000) as u16)
}

fn target_label_from_url(url: &str) -> String {
    let stripped = url
        .trim()
        .strip_prefix("http://")
        .or_else(|| url.trim().strip_prefix("https://"))
        .unwrap_or(url.trim())
        .trim_end_matches('/');
    let mut out = String::with_capacity(stripped.len());
    for ch in stripped.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.') {
            out.push(ch);
        } else {
            out.push('-');
        }
    }
    if out.is_empty() {
        "default".to_string()
    } else {
        out
    }
}

fn parse_http_host_port(url: &str) -> Result<(String, u16), String> {
    let stripped = url
        .trim()
        .strip_prefix("http://")
        .ok_or_else(|| format!("unsupported URL scheme in {url:?}"))?;
    let host_port = stripped.split('/').next().unwrap_or(stripped);
    if let Some(bracketed) = host_port.strip_prefix('[') {
        let end = bracketed
            .find(']')
            .ok_or_else(|| format!("invalid IPv6 host in {url:?}"))?;
        let host = &bracketed[..end];
        let rest = &bracketed[end + 1..];
        let port = if let Some(p) = rest.strip_prefix(':') {
            p.parse::<u16>()
                .map_err(|_| format!("invalid port in {url:?}"))?
        } else {
            80
        };
        Ok((host.to_string(), port))
    } else if let Some((h, p)) = host_port.rsplit_once(':') {
        let port = p
            .parse::<u16>()
            .map_err(|_| format!("invalid port in {url:?}"))?;
        Ok((h.to_string(), port))
    } else {
        Ok((host_port.to_string(), 80))
    }
}

fn http_get_json(url: &str, path: &str, timeout: Duration) -> Result<(u16, Value), String> {
    let (host, port) = parse_http_host_port(url)?;
    let addr: SocketAddr = (host.as_str(), port)
        .to_socket_addrs()
        .map_err(|e| format!("resolve {host}:{port}: {e}"))?
        .next()
        .ok_or_else(|| format!("no socket address for {host}:{port}"))?;

    let mut stream =
        TcpStream::connect_timeout(&addr, timeout).map_err(|e| format!("connect {addr}: {e}"))?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));

    let req = format!(
        "GET {path} HTTP/1.1\r\nHost: {host}:{port}\r\nAccept: application/json\r\nConnection: close\r\n\r\n"
    );
    stream
        .write_all(req.as_bytes())
        .map_err(|e| format!("write {path}: {e}"))?;

    let mut raw = Vec::new();
    let mut buf = [0u8; 4096];
    loop {
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                if raw.len().saturating_add(n) > MAX_HTTP_RESPONSE_BYTES {
                    return Err(format!(
                        "{path}: response exceeds {MAX_HTTP_RESPONSE_BYTES} bytes"
                    ));
                }
                raw.extend_from_slice(&buf[..n]);
            }
            Err(e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut =>
            {
                if !raw.is_empty() {
                    break;
                }
                return Err(format!("read {path} timed out: {e}"));
            }
            Err(e) => return Err(format!("read {path}: {e}")),
        }
    }

    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| format!("{path}: malformed HTTP response"))?;
    let header_bytes = &raw[..split];
    let body_bytes = &raw[split + 4..];

    let header_str = std::str::from_utf8(header_bytes)
        .map_err(|e| format!("{path}: non-UTF-8 HTTP headers: {e}"))?;
    let status_line = header_str
        .lines()
        .next()
        .ok_or_else(|| format!("{path}: empty HTTP status line"))?;
    let status = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|code| code.parse::<u16>().ok())
        .ok_or_else(|| format!("{path}: invalid HTTP status line {status_line:?}"))?;

    let is_chunked = header_str.lines().any(|l| {
        l.to_ascii_lowercase().starts_with("transfer-encoding:")
            && l.to_ascii_lowercase().contains("chunked")
    });
    let decoded_body = if is_chunked {
        decode_chunked_body(body_bytes)?
    } else {
        body_bytes.to_vec()
    };

    if status != 200 {
        return Ok((status, Value::Null));
    }

    let val: Value = serde_json::from_slice(&decoded_body)
        .map_err(|e| format!("{path}: invalid JSON body: {e}"))?;
    Ok((status, val))
}

fn decode_chunked_body(raw: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < raw.len() {
        let Some(rel_end) = raw[i..].windows(2).position(|w| w == b"\r\n") else {
            break;
        };
        let size_str = std::str::from_utf8(&raw[i..i + rel_end])
            .map_err(|_| "invalid UTF-8 chunk header".to_string())?
            .split(';')
            .next()
            .unwrap_or("")
            .trim();
        let size = usize::from_str_radix(size_str, 16)
            .map_err(|_| format!("invalid chunk size {size_str:?}"))?;
        i += rel_end + 2;
        if size == 0 {
            break;
        }
        if i + size > raw.len() {
            return Err("truncated chunked HTTP body".to_string());
        }
        out.extend_from_slice(&raw[i..i + size]);
        i += size;
        if raw.get(i..i + 2) == Some(b"\r\n") {
            i += 2;
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    fn spawn_mock(
        mode: &'static str,
    ) -> (SocketAddr, Arc<AtomicBool>, std::thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let handle = std::thread::spawn(move || {
            while !stop_bg.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut s, _)) => {
                        let _ = s.set_read_timeout(Some(Duration::from_millis(200)));
                        let mut buf = [0u8; 4096];
                        let n = s.read(&mut buf).unwrap_or(0);
                        let req = String::from_utf8_lossy(&buf[..n]);
                        let path = req
                            .lines()
                            .next()
                            .and_then(|l| l.split_whitespace().nth(1))
                            .unwrap_or("/");
                        let (status, body) = match (mode, path) {
                            ("measured_nominal", "/v1/peripherals/health") => (
                                200,
                                r#"{"overall":"nominal","worst_monitor":"none","active_monitor_mask":7,"nominal_count":3,"degraded_count":0,"faulted_count":0,"peripherals_score_permille":1000,"motion_blur_risk_permille":85,"total_i2c_errors":0,"worst_touch_p99_us":4200,"monitors":[{"name":"imu","present":true,"verdict":"nominal","detail":85},{"name":"touch","present":true,"verdict":"nominal","detail":4200},{"name":"i2c","present":true,"verdict":"nominal","detail":0}]}"#,
                            ),
                            ("derived_nominal", "/v1/peripherals/health") => {
                                (404, r#"{"error":"not_found"}"#)
                            }
                            ("derived_nominal", "/v1/metrics") => (
                                200,
                                r#"{"fps":45.0,"frames_ok":300,"frames_err":0,"loop_p99_ms":16.5,"loop_max_ms":18.0,"heap_free_bytes":220000,"uptime_s":120}"#,
                            ),
                            ("derived_nominal", "/v1/health") => {
                                (200, r#"{"status":"ok","uptime_s":120}"#)
                            }
                            ("derived_nominal", "/v1/logs") => (
                                200,
                                r#"{"lines":["I imu: steady","I touch: responsive","I i2c: clean"]}"#,
                            ),
                            ("measured_degraded", "/v1/peripherals/health") => (
                                200,
                                r#"{"overall":"degraded","worst_monitor":"imu","active_monitor_mask":7,"nominal_count":2,"degraded_count":1,"faulted_count":0,"peripherals_score_permille":800,"motion_blur_risk_permille":340,"total_i2c_errors":0,"worst_touch_p99_us":5100,"monitors":[{"name":"imu","present":true,"verdict":"degraded","detail":340},{"name":"touch","present":true,"verdict":"nominal","detail":5100},{"name":"i2c","present":true,"verdict":"nominal","detail":0}]}"#,
                            ),
                            ("measured_faulted", "/v1/peripherals/health") => (
                                200,
                                r#"{"overall":"faulted","worst_monitor":"i2c","active_monitor_mask":7,"nominal_count":2,"degraded_count":0,"faulted_count":1,"peripherals_score_permille":550,"motion_blur_risk_permille":90,"total_i2c_errors":4,"worst_touch_p99_us":6100,"monitors":[{"name":"imu","present":true,"verdict":"nominal","detail":90},{"name":"touch","present":true,"verdict":"nominal","detail":6100},{"name":"i2c","present":true,"verdict":"faulted","detail":400}]}"#,
                            ),
                            ("forbidden_min", "/v1/peripherals/health") => (
                                200,
                                r#"{"overall":"nominal","worst_monitor":"none","active_monitor_mask":7,"nominal_count":3,"degraded_count":0,"faulted_count":0,"peripherals_score_permille":1000,"motion_blur_risk_permille":85,"total_i2c_errors":0,"worst_touch_p99_us":4200,"min_touch_us":120,"monitors":[{"name":"imu","present":true,"verdict":"nominal","detail":85},{"name":"touch","present":true,"verdict":"nominal","detail":4200},{"name":"i2c","present":true,"verdict":"nominal","detail":0}]}"#,
                            ),
                            ("mask_out_of_range", "/v1/peripherals/health") => (
                                200,
                                r#"{"overall":"nominal","worst_monitor":"none","active_monitor_mask":15,"nominal_count":3,"degraded_count":0,"faulted_count":0,"peripherals_score_permille":1000,"motion_blur_risk_permille":85,"total_i2c_errors":0,"worst_touch_p99_us":4200,"monitors":[{"name":"imu","present":true,"verdict":"nominal","detail":85},{"name":"touch","present":true,"verdict":"nominal","detail":4200},{"name":"i2c","present":true,"verdict":"nominal","detail":0}]}"#,
                            ),
                            ("blur_mismatch", "/v1/peripherals/health") => (
                                200,
                                r#"{"overall":"nominal","worst_monitor":"none","active_monitor_mask":7,"nominal_count":3,"degraded_count":0,"faulted_count":0,"peripherals_score_permille":1000,"motion_blur_risk_permille":99,"total_i2c_errors":0,"worst_touch_p99_us":4200,"monitors":[{"name":"imu","present":true,"verdict":"nominal","detail":85},{"name":"touch","present":true,"verdict":"nominal","detail":4200},{"name":"i2c","present":true,"verdict":"nominal","detail":0}]}"#,
                            ),
                            ("touch_mismatch", "/v1/peripherals/health") => (
                                200,
                                r#"{"overall":"nominal","worst_monitor":"none","active_monitor_mask":7,"nominal_count":3,"degraded_count":0,"faulted_count":0,"peripherals_score_permille":1000,"motion_blur_risk_permille":85,"total_i2c_errors":0,"worst_touch_p99_us":4201,"monitors":[{"name":"imu","present":true,"verdict":"nominal","detail":85},{"name":"touch","present":true,"verdict":"nominal","detail":4200},{"name":"i2c","present":true,"verdict":"nominal","detail":0}]}"#,
                            ),
                            ("absent_i2c_nonzero_errors", "/v1/peripherals/health") => (
                                200,
                                r#"{"overall":"nominal","worst_monitor":"none","active_monitor_mask":3,"nominal_count":2,"degraded_count":0,"faulted_count":0,"peripherals_score_permille":1000,"motion_blur_risk_permille":85,"total_i2c_errors":2,"worst_touch_p99_us":4200,"monitors":[{"name":"imu","present":true,"verdict":"nominal","detail":85},{"name":"touch","present":true,"verdict":"nominal","detail":4200},{"name":"i2c","present":false,"verdict":"nominal","detail":0}]}"#,
                            ),
                            _ => (404, r#"{"error":"not_found"}"#),
                        };
                        let reason = if status == 200 { "OK" } else { "Not Found" };
                        let resp = format!(
                            "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        );
                        let _ = s.write_all(resp.as_bytes());
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        (addr, stop, handle)
    }

    #[test]
    fn inspects_measured_derived_degraded_faulted_and_rejects_min_mask_and_signal_mismatches() {
        // 1. Public IP rejected fail-closed.
        let pub_err =
            fetch_ui_peripherals_health("pub", "http://8.8.8.8/", Duration::from_millis(500))
                .unwrap_err();
        assert!(pub_err.to_string().contains("non-local") || pub_err.to_string().contains("local"));

        // 2. Measured nominal + derived nominal -> PASS, strictly zero min.
        let (m_addr, m_stop, m_srv) = spawn_mock("measured_nominal");
        let (d_addr, d_stop, d_srv) = spawn_mock("derived_nominal");
        let rep = fetch_fleet_ui_peripherals_health(
            &[
                ("cam-a".into(), format!("http://{m_addr}/")),
                ("cam-b".into(), format!("http://{d_addr}/")),
            ],
            Duration::from_millis(1_000),
        )
        .unwrap();
        m_stop.store(true, Ordering::Relaxed);
        d_stop.store(true, Ordering::Relaxed);
        m_srv.join().unwrap();
        d_srv.join().unwrap();

        assert!(rep.ok, "unexpected issues: {:?}", rep.boards);
        assert_eq!(rep.worst_overall, UiPeripheralsHealthVerdict::Nominal);
        assert_eq!(rep.worst_monitor, "none");
        assert_eq!(rep.floor_peripherals_score_permille, 1_000);
        assert_eq!(rep.floor_active_monitors, 3);
        assert_eq!(rep.common_active_monitor_mask, 0x07);
        assert_eq!(rep.total_active_monitors, 6);
        assert_eq!(rep.total_nominal_monitors, 6);
        assert_eq!(rep.boards[0].source, UiPeripheralsHealthSource::Measured);
        assert_eq!(rep.boards[1].source, UiPeripheralsHealthSource::Derived);
        assert_eq!(
            rep.boards[0].monitors[0].detail,
            u32::from(rep.boards[0].motion_blur_risk_permille)
        );
        assert_eq!(
            rep.boards[0].monitors[1].detail,
            rep.boards[0].worst_touch_p99_us
        );
        assert_eq!(
            rep.boards[1].monitors[0].detail,
            u32::from(rep.boards[1].motion_blur_risk_permille)
        );
        assert_eq!(
            rep.boards[1].monitors[1].detail,
            rep.boards[1].worst_touch_p99_us
        );

        let raw_json = serde_json::to_string(&rep).unwrap();
        assert!(!raw_json.contains("\"min") && !raw_json.contains("_min"));
        let md = render_ui_peripherals_health_markdown(&rep);
        assert!(md.contains("MCU 3-Monitor Peripherals Health"));

        // 3. Measured degraded -> FAIL.
        let (deg_addr, deg_stop, deg_srv) = spawn_mock("measured_degraded");
        let deg = fetch_ui_peripherals_health(
            "deg",
            &format!("http://{deg_addr}/"),
            Duration::from_millis(1_000),
        )
        .unwrap();
        deg_stop.store(true, Ordering::Relaxed);
        deg_srv.join().unwrap();
        assert!(!deg.ok);
        assert_eq!(deg.overall, UiPeripheralsHealthVerdict::Degraded);
        assert_eq!(deg.worst_monitor, "imu");
        assert_eq!(deg.peripherals_score_permille, 800);
        assert_eq!(deg.motion_blur_risk_permille, 340);

        // 4. Measured faulted -> FAIL.
        let (f_addr, f_stop, f_srv) = spawn_mock("measured_faulted");
        let flt = fetch_ui_peripherals_health(
            "flt",
            &format!("http://{f_addr}/"),
            Duration::from_millis(1_000),
        )
        .unwrap();
        f_stop.store(true, Ordering::Relaxed);
        f_srv.join().unwrap();
        assert!(!flt.ok);
        assert_eq!(flt.overall, UiPeripheralsHealthVerdict::Faulted);
        assert_eq!(flt.worst_monitor, "i2c");
        assert_eq!(flt.peripherals_score_permille, 550);
        assert_eq!(flt.total_i2c_errors, 4);

        // 5. Reject forbidden min, out-of-range mask, blur mismatch, touch mismatch, absent i2c errors.
        for (mode, expected_substr) in [
            ("forbidden_min", "forbidden `min`"),
            ("mask_out_of_range", "exceeds 3-monitor range 0x07"),
            ("blur_mismatch", "motion_blur_risk_permille"),
            ("touch_mismatch", "worst_touch_p99_us"),
            ("absent_i2c_nonzero_errors", "total_i2c_errors must be 0"),
        ] {
            let (addr, stop, srv) = spawn_mock(mode);
            let bad = fetch_ui_peripherals_health(
                mode,
                &format!("http://{addr}/"),
                Duration::from_millis(1_000),
            )
            .unwrap();
            stop.store(true, Ordering::Relaxed);
            srv.join().unwrap();
            assert!(!bad.ok, "{mode} should fail closed");
            assert!(
                bad.issues.iter().any(|s| s.contains(expected_substr)),
                "{mode} issues {:?} missing {expected_substr:?}",
                bad.issues
            );
        }
    }
}
