//! Live MCU 3-Monitor Persistence & Reliability Health Receipt probe & Gaia gate exporter
//! (`atlas.esp-ui-reliability` v1).
//!
//! Aligned directly with Daedalus `McuReliabilityReceipt` / `write_reliability_receipt_json`
//! (`/v1/reliability/health`) and Gaia `gaia.report.mcu-reliability-gate` (48/48, commit `6352b7ab`):
//! - Probes `GET /v1/reliability/health` verbatim (`source = "measured"`), fail-closed on forbidden
//!   `min` / `min_*` / `*_min` keys, `active_monitor_mask > 0x07`, `healthy/degraded/faulted`
//!   count parity, 3-monitor parity across `storage`, `ota`, and `watchdog`, absent-monitor
//!   invariants, `max_wear_permille` / `storage.detail` parity, `total_rollbacks` and
//!   `total_unexpected_resets` presence parity, and `overall`/`worst_monitor`/score parity.
//! - When `/v1/reliability/health` is absent, derives an honest single-node 3-monitor receipt
//!   (`source = "derived"`) from `GET /v1/metrics`, `GET /v1/health`, and `GET /v1/logs`,
//!   preserving all Gaia invariants and strictly omitting any `min` keys.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::EspError;
use crate::tunnel::validate_direct_device_http_url;

/// Schema identifier of [`UiReliabilityReport`].
pub const UI_RELIABILITY_FORMAT: &str = "atlas.esp-ui-reliability";
/// Schema version of [`UiReliabilityReport`].
pub const UI_RELIABILITY_VERSION: u32 = 1;
/// Default per-request HTTP timeout in milliseconds for `esp ui-reliability`.
pub const DEFAULT_UI_RELIABILITY_TIMEOUT_MS: u64 = 2_000;
/// Canonical reliability monitor count (`3`: `storage`, `ota`, `watchdog`).
pub const RELIABILITY_MONITOR_COUNT: usize = 3;
/// Full 3-monitor presence bitmask (`0x07`).
pub const RELIABILITY_FULL_MASK: u8 = 0x07;
/// Default `reliability_score_permille` penalty per degraded monitor (`200`).
pub const DEFAULT_RELIABILITY_DEGRADED_PENALTY: u16 = 200;
/// Default `reliability_score_permille` penalty per faulted monitor (`450`).
pub const DEFAULT_RELIABILITY_FAULTED_PENALTY: u16 = 450;
/// Default Gaia policy floor on `reliability_score_permille` (`850`).
pub const DEFAULT_RELIABILITY_REQUIRED_SCORE_PERMILLE: u16 = 850;
/// Default Gaia policy floor on active monitors (`3`).
pub const DEFAULT_RELIABILITY_REQUIRED_ACTIVE_MONITORS: u8 = 3;
/// Default Gaia policy ceiling on `max_wear_permille` (`800`).
pub const DEFAULT_RELIABILITY_MAX_WEAR_PERMILLE: u16 = 800;

/// Canonical reliability monitor names in bitmask order (`0..=2`).
pub const RELIABILITY_MONITOR_NAMES: [&str; 3] = ["storage", "ota", "watchdog"];

const MAX_HTTP_RESPONSE_BYTES: usize = 256 * 1024;

/// Provenance of a board's persistence & reliability health receipt.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiReliabilitySource {
    /// Verbatim from the board's `GET /v1/reliability/health` endpoint.
    Measured,
    /// Single-node 3-monitor receipt derived honestly from `/v1/metrics`, `/v1/health`, and `/v1/logs`.
    Derived,
}

impl UiReliabilitySource {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Measured => "measured",
            Self::Derived => "derived",
        }
    }
}

/// Unified three-level reliability health verdict (`Healthy | Degraded | Faulted`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiReliabilityVerdict {
    #[default]
    Healthy,
    Degraded,
    Faulted,
}

impl UiReliabilityVerdict {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Healthy => "healthy",
            Self::Degraded => "degraded",
            Self::Faulted => "faulted",
        }
    }

    #[must_use]
    pub fn parse_strict(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "healthy" => Some(Self::Healthy),
            "degraded" => Some(Self::Degraded),
            "faulted" => Some(Self::Faulted),
            _ => None,
        }
    }

    #[must_use]
    pub const fn rank(self) -> u8 {
        match self {
            Self::Healthy => 0,
            Self::Degraded => 1,
            Self::Faulted => 2,
        }
    }

    #[must_use]
    pub const fn worse(self, other: Self) -> Self {
        match (self, other) {
            (Self::Faulted, _) | (_, Self::Faulted) => Self::Faulted,
            (Self::Degraded, _) | (_, Self::Degraded) => Self::Degraded,
            _ => Self::Healthy,
        }
    }
}

/// Per-monitor evaluated entry inside `/v1/reliability/health` (`storage`, `ota`, `watchdog`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiReliabilityMonitorEntry {
    pub name: String,
    pub present: bool,
    pub verdict: UiReliabilityVerdict,
    pub detail: u32,
}

/// Per-board evaluated 3-monitor reliability health summary.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiReliabilityBoardSummary {
    pub url: String,
    pub target: String,
    pub source: UiReliabilitySource,
    pub ok: bool,
    pub overall: UiReliabilityVerdict,
    pub worst_monitor: String,
    pub active_monitor_mask: u8,
    pub active_monitor_count: u8,
    pub healthy_count: u8,
    pub degraded_count: u8,
    pub faulted_count: u8,
    pub reliability_score_permille: u16,
    pub max_wear_permille: u16,
    pub total_rollbacks: u32,
    pub total_unexpected_resets: u32,
    pub monitors: Vec<UiReliabilityMonitorEntry>,
    pub note: Option<String>,
    pub issues: Vec<String>,
}

/// Fleet-wide live 3-monitor persistence & reliability report (`atlas.esp-ui-reliability` v1).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiReliabilityReport {
    pub format: String,
    pub version: u32,
    pub ok: bool,
    pub board_count: usize,
    pub passing_boards: usize,
    pub failing_boards: usize,
    pub worst_overall: UiReliabilityVerdict,
    pub worst_monitor: String,
    pub floor_reliability_score_permille: u16,
    pub floor_active_monitors: u8,
    pub common_active_monitor_mask: u8,
    pub total_active_monitors: u64,
    pub total_healthy_monitors: u64,
    pub total_degraded_monitors: u64,
    pub total_faulted_monitors: u64,
    pub worst_degraded_count: u8,
    pub worst_faulted_count: u8,
    pub worst_wear_permille: u16,
    pub total_rollbacks: u64,
    pub total_unexpected_resets: u64,
    pub boards: Vec<UiReliabilityBoardSummary>,
}

/// Fetches a 3-monitor persistence & reliability health receipt for a single local/LAN Device UI
/// URL with an explicit fallback target label.
pub fn fetch_ui_reliability(
    label: &str,
    url: &str,
    timeout: Duration,
) -> Result<UiReliabilityBoardSummary, EspError> {
    let trimmed = url.trim().trim_end_matches('/').to_string();
    if trimmed.is_empty() {
        return Err(EspError::InvalidArg(
            "ui-reliability requires a non-empty device URL".into(),
        ));
    }
    let valid = validate_direct_device_http_url(&trimmed)?;
    let fallback_target = if label.trim().is_empty() {
        target_label_from_url(&valid.normalized_url)
    } else {
        label.trim().to_string()
    };
    Ok(probe_board_reliability(
        &valid.normalized_url,
        &fallback_target,
        timeout,
    ))
}

/// Fetches 3-monitor persistence & reliability health receipts across a labeled list of local/LAN
/// Device UI targets and rolls them up into one [`UiReliabilityReport`].
pub fn fetch_fleet_ui_reliability(
    targets: &[(String, String)],
    timeout: Duration,
) -> Result<UiReliabilityReport, EspError> {
    if targets.is_empty() {
        return Err(EspError::InvalidArg(
            "ui-reliability requires at least one device URL".into(),
        ));
    }
    let mut validated: Vec<(String, String)> = Vec::with_capacity(targets.len());
    for (label, raw) in targets {
        let trimmed = raw.trim().trim_end_matches('/');
        if trimmed.is_empty() {
            return Err(EspError::InvalidArg(
                "ui-reliability received an empty device URL".into(),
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
        boards.push(probe_board_reliability(&url, &label, timeout));
    }
    Ok(summarize_reliability_report(boards))
}

/// Summarizes per-board reliability receipts into a [`UiReliabilityReport`].
#[must_use]
pub fn summarize_reliability_report(boards: Vec<UiReliabilityBoardSummary>) -> UiReliabilityReport {
    let board_count = boards.len();
    let mut passing_boards = 0usize;
    let mut failing_boards = 0usize;
    let mut worst_overall = UiReliabilityVerdict::Healthy;
    let mut worst_monitor = "none".to_string();
    let mut worst_rank: u8 = 0;
    let mut worst_score: u16 = u16::MAX;
    let mut floor_reliability_score_permille = 1_000u16;
    let mut floor_active_monitors = 3u8;
    let mut common_active_monitor_mask = RELIABILITY_FULL_MASK;
    let mut total_active_monitors = 0u64;
    let mut total_healthy_monitors = 0u64;
    let mut total_degraded_monitors = 0u64;
    let mut total_faulted_monitors = 0u64;
    let mut worst_degraded_count = 0u8;
    let mut worst_faulted_count = 0u8;
    let mut worst_wear_permille = 0u16;
    let mut total_rollbacks = 0u64;
    let mut total_unexpected_resets = 0u64;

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
                || (b_rank == worst_rank && b.reliability_score_permille < worst_score))
        {
            worst_rank = b_rank;
            worst_score = b.reliability_score_permille;
            if b.worst_monitor != "none" {
                worst_monitor = b.worst_monitor.clone();
            }
        }
        floor_reliability_score_permille =
            floor_reliability_score_permille.min(b.reliability_score_permille);
        floor_active_monitors = floor_active_monitors.min(b.active_monitor_count);
        common_active_monitor_mask &= b.active_monitor_mask;
        total_active_monitors =
            total_active_monitors.saturating_add(u64::from(b.active_monitor_count));
        total_healthy_monitors = total_healthy_monitors.saturating_add(u64::from(b.healthy_count));
        total_degraded_monitors =
            total_degraded_monitors.saturating_add(u64::from(b.degraded_count));
        total_faulted_monitors = total_faulted_monitors.saturating_add(u64::from(b.faulted_count));
        worst_degraded_count = worst_degraded_count.max(b.degraded_count);
        worst_faulted_count = worst_faulted_count.max(b.faulted_count);
        worst_wear_permille = worst_wear_permille.max(b.max_wear_permille);
        total_rollbacks = total_rollbacks.saturating_add(u64::from(b.total_rollbacks));
        total_unexpected_resets =
            total_unexpected_resets.saturating_add(u64::from(b.total_unexpected_resets));
    }

    if board_count == 0 {
        floor_reliability_score_permille = 0;
        floor_active_monitors = 0;
        common_active_monitor_mask = 0;
    }

    let ok = board_count > 0 && failing_boards == 0;
    UiReliabilityReport {
        format: UI_RELIABILITY_FORMAT.to_string(),
        version: UI_RELIABILITY_VERSION,
        ok,
        board_count,
        passing_boards,
        failing_boards,
        worst_overall,
        worst_monitor,
        floor_reliability_score_permille,
        floor_active_monitors,
        common_active_monitor_mask,
        total_active_monitors,
        total_healthy_monitors,
        total_degraded_monitors,
        total_faulted_monitors,
        worst_degraded_count,
        worst_faulted_count,
        worst_wear_permille,
        total_rollbacks,
        total_unexpected_resets,
        boards,
    }
}

/// Renders a human-readable Markdown report for [`UiReliabilityReport`].
#[must_use]
pub fn render_ui_reliability_markdown(report: &UiReliabilityReport) -> String {
    let mut out = String::new();
    out.push_str(
        "# MCU 3-Monitor Persistence & Reliability Health (`atlas.esp-ui-reliability`)\n\n",
    );
    let status = if report.ok { "PASS" } else { "FAIL" };
    let score_pct = f64::from(report.floor_reliability_score_permille) / 10.0;
    let wear_pct = f64::from(report.worst_wear_permille) / 10.0;
    out.push_str(&format!(
        "- Overall: **{status}** (verdict `{}` · {}/{} boards passing)\n",
        report.worst_overall.as_str(),
        report.passing_boards,
        report.board_count
    ));
    out.push_str(&format!(
        "- Reliability score floor: **{score_pct:.1}%** (`{}` permille) · Active floor: **{}/3** (`0x{:02x}`)\n",
        report.floor_reliability_score_permille,
        report.floor_active_monitors,
        report.common_active_monitor_mask
    ));
    out.push_str(&format!(
        "- Monitors: Healthy **{}** / Degraded **{}** / Faulted **{}** · Worst monitor: `{}`\n",
        report.total_healthy_monitors,
        report.total_degraded_monitors,
        report.total_faulted_monitors,
        report.worst_monitor
    ));
    out.push_str(&format!(
        "- Wear & faults: max wear **{wear_pct:.1}%** (`{}` permille) · rollbacks **{}** · unexpected resets **{}**\n\n",
        report.worst_wear_permille, report.total_rollbacks, report.total_unexpected_resets
    ));

    out.push_str(
        "| Target | Source | Verdict | Score | Active | H/D/F | Worst | Max Wear | Rollbacks | Unexpected Resets | Status |\n",
    );
    out.push_str("| --- | --- | --- | ---: | --- | --- | --- | ---: | ---: | ---: | --- |\n");
    for b in &report.boards {
        let st = if b.ok { "PASS" } else { "FAIL" };
        let b_pct = f64::from(b.reliability_score_permille) / 10.0;
        let b_wear = f64::from(b.max_wear_permille) / 10.0;
        out.push_str(&format!(
            "| `{}` | `{}` | `{}` | {b_pct:.1}% | {}/3 (0x{:02x}) | {}/{}/{} | `{}` | {b_wear:.1}% | {} | {} | {} |\n",
            b.target,
            b.source.as_str(),
            b.overall.as_str(),
            b.active_monitor_count,
            b.active_monitor_mask,
            b.healthy_count,
            b.degraded_count,
            b.faulted_count,
            b.worst_monitor,
            b.total_rollbacks,
            b.total_unexpected_resets,
            st
        ));
    }
    out
}

fn looks_like_reliability_payload(val: &Value) -> bool {
    let Some(map) = val.as_object() else {
        return false;
    };
    map.contains_key("reliability_score_permille")
        || map.contains_key("max_wear_permille")
        || map.contains_key("total_unexpected_resets")
        || (map.contains_key("active_monitor_mask") && map.contains_key("monitors"))
}

fn probe_board_reliability(
    url: &str,
    fallback_target: &str,
    timeout: Duration,
) -> UiReliabilityBoardSummary {
    match http_get_json(url, "/v1/reliability/health", timeout) {
        Ok((200, val)) if looks_like_reliability_payload(&val) => {
            match parse_measured_reliability(url, fallback_target, &val) {
                Ok(summary) => return summary,
                Err(reason) => {
                    return failing_board_summary(
                        url,
                        fallback_target,
                        UiReliabilitySource::Measured,
                        format!("/v1/reliability/health invalid: {reason}"),
                    );
                }
            }
        }
        Ok((status, _)) if status != 200 && status != 404 && status != 405 && status != 501 => {
            return failing_board_summary(
                url,
                fallback_target,
                UiReliabilitySource::Measured,
                format!("/v1/reliability/health returned HTTP {status}"),
            );
        }
        _ => {}
    }

    let metrics_val = http_get_json(url, "/v1/metrics", timeout)
        .ok()
        .and_then(|(st, v)| (st == 200).then_some(v));
    let health_val = http_get_json(url, "/v1/health", timeout)
        .ok()
        .and_then(|(st, v)| (st == 200).then_some(v));
    let logs_val = http_get_json(url, "/v1/logs", timeout)
        .ok()
        .and_then(|(st, v)| (st == 200).then_some(v));

    if metrics_val.is_none() && health_val.is_none() {
        return failing_board_summary(
            url,
            fallback_target,
            UiReliabilitySource::Derived,
            "unreachable: /v1/reliability/health, /v1/metrics, and /v1/health failed".into(),
        );
    }

    derive_reliability_summary(
        url,
        fallback_target,
        metrics_val.as_ref(),
        health_val.as_ref(),
        logs_val.as_ref(),
    )
}

fn parse_measured_reliability(
    url: &str,
    fallback_target: &str,
    raw: &Value,
) -> Result<UiReliabilityBoardSummary, String> {
    reject_forbidden_min_keys(raw, "")?;

    let entry = if let Some(arr) = raw.get("targets").and_then(Value::as_array) {
        arr.first()
            .ok_or_else(|| "`targets` array is empty".to_string())?
    } else if let Some(arr) = raw.as_array() {
        arr.first()
            .ok_or_else(|| "reliability array is empty".to_string())?
    } else {
        raw
    };

    let obj = entry
        .as_object()
        .ok_or_else(|| "reliability payload must be a JSON object".to_string())?;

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
    let overall = UiReliabilityVerdict::parse_strict(overall_raw).ok_or_else(|| {
        format!("invalid overall `{overall_raw}` (expected healthy|degraded|faulted)")
    })?;

    let worst_monitor = req_str(obj, "worst_monitor")?.trim().to_string();
    if worst_monitor != "none" && monitor_index(&worst_monitor).is_none() {
        return Err(format!(
            "invalid worst_monitor `{worst_monitor}` (expected none|storage|ota|watchdog)"
        ));
    }

    let active_monitor_mask = req_mask_u8(obj, "active_monitor_mask")?;
    if active_monitor_mask > RELIABILITY_FULL_MASK {
        return Err(format!(
            "active_monitor_mask 0x{active_monitor_mask:02x} exceeds 3-monitor range 0x07"
        ));
    }
    let active_monitor_count = active_monitor_mask.count_ones() as u8;

    let healthy_count = req_u8(obj, "healthy_count")?;
    let degraded_count = req_u8(obj, "degraded_count")?;
    let faulted_count = req_u8(obj, "faulted_count")?;

    let count_sum = u16::from(healthy_count)
        .saturating_add(u16::from(degraded_count))
        .saturating_add(u16::from(faulted_count));
    if count_sum != u16::from(active_monitor_count) {
        return Err(format!(
            "healthy_count ({healthy_count}) + degraded_count ({degraded_count}) + faulted_count ({faulted_count}) = {count_sum} != active_monitor_mask popcount ({active_monitor_count})"
        ));
    }

    let reliability_score_permille = req_u16(obj, "reliability_score_permille")?;
    if reliability_score_permille > 1_000 {
        return Err(format!(
            "reliability_score_permille {reliability_score_permille} exceeds 1000"
        ));
    }
    if degraded_count == 0 && faulted_count == 0 && reliability_score_permille != 1_000 {
        return Err(format!(
            "reliability_score_permille must be 1000 when degraded_count=0 and faulted_count=0, got {reliability_score_permille}"
        ));
    }

    let max_wear_permille = req_u16(obj, "max_wear_permille")?;
    if max_wear_permille > 1_000 {
        return Err(format!(
            "max_wear_permille {max_wear_permille} exceeds 1000"
        ));
    }
    let total_rollbacks = req_u32(obj, "total_rollbacks")?;
    let total_unexpected_resets = req_u32(obj, "total_unexpected_resets")?;

    let monitors_arr = obj
        .get("monitors")
        .and_then(Value::as_array)
        .ok_or_else(|| "missing or non-array field `monitors`".to_string())?;
    if monitors_arr.len() != RELIABILITY_MONITOR_COUNT {
        return Err(format!(
            "expected {RELIABILITY_MONITOR_COUNT} monitors (storage, ota, watchdog), found {}",
            monitors_arr.len()
        ));
    }

    let mut parsed_slots: [Option<UiReliabilityMonitorEntry>; RELIABILITY_MONITOR_COUNT] =
        [None, None, None];
    for (idx, item) in monitors_arr.iter().enumerate() {
        let m_obj = item
            .as_object()
            .ok_or_else(|| format!("monitors[{idx}] must be a JSON object"))?;
        let m_name = req_str(m_obj, "name")?;
        let slot = monitor_index(m_name).ok_or_else(|| {
            format!(
                "monitors[{idx}] has unknown monitor name `{m_name}` (expected storage|ota|watchdog)"
            )
        })?;
        if parsed_slots[slot].is_some() {
            return Err(format!("duplicate reliability monitor `{m_name}`"));
        }
        let present = req_bool(m_obj, "present")?;
        let verdict_raw = req_str(m_obj, "verdict")?;
        let verdict = UiReliabilityVerdict::parse_strict(verdict_raw)
            .ok_or_else(|| format!("monitor `{m_name}` has invalid verdict `{verdict_raw}`"))?;
        let detail = req_u32(m_obj, "detail")?;

        let mask_bit = (active_monitor_mask & (1u8 << (slot as u8))) != 0;
        if present != mask_bit {
            return Err(format!(
                "monitor `{m_name}` present={present} does not match active_monitor_mask 0x{active_monitor_mask:02x}"
            ));
        }
        if !present && (verdict != UiReliabilityVerdict::Healthy || detail != 0) {
            return Err(format!(
                "absent monitor `{m_name}` must have verdict=`healthy` and detail=0 (got verdict=`{}`, detail={detail})",
                verdict.as_str()
            ));
        }

        parsed_slots[slot] = Some(UiReliabilityMonitorEntry {
            name: m_name.to_string(),
            present,
            verdict,
            detail,
        });
    }

    let monitors: Vec<UiReliabilityMonitorEntry> = parsed_slots
        .into_iter()
        .enumerate()
        .map(|(i, slot)| {
            slot.ok_or_else(|| {
                format!(
                    "missing required monitor `{}`",
                    RELIABILITY_MONITOR_NAMES[i]
                )
            })
        })
        .collect::<Result<Vec<_>, _>>()?;

    // Storage wear / rollback / unexpected-reset presence parity with Gaia mcu_reliability_gate.
    if monitors[0].present {
        if u32::from(max_wear_permille) != monitors[0].detail {
            return Err(format!(
                "max_wear_permille ({max_wear_permille}) does not match present storage monitor detail ({})",
                monitors[0].detail
            ));
        }
    } else if max_wear_permille != 0 {
        return Err(format!(
            "max_wear_permille must be 0 when `storage` monitor is absent (got {max_wear_permille})"
        ));
    }

    if !monitors[0].present && !monitors[1].present && total_rollbacks != 0 {
        return Err(format!(
            "total_rollbacks must be 0 when both `storage` and `ota` monitors are absent (got {total_rollbacks})"
        ));
    }
    if !monitors[2].present && total_unexpected_resets != 0 {
        return Err(format!(
            "total_unexpected_resets must be 0 when `watchdog` monitor is absent (got {total_unexpected_resets})"
        ));
    }

    let mut calc_healthy = 0u8;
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
            UiReliabilityVerdict::Healthy => calc_healthy = calc_healthy.saturating_add(1),
            UiReliabilityVerdict::Degraded => calc_degraded = calc_degraded.saturating_add(1),
            UiReliabilityVerdict::Faulted => calc_faulted = calc_faulted.saturating_add(1),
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

    if calc_healthy != healthy_count
        || calc_degraded != degraded_count
        || calc_faulted != faulted_count
    {
        return Err(format!(
            "monitor verdict counts ({calc_healthy}H/{calc_degraded}D/{calc_faulted}F) do not match header counts ({healthy_count}H/{degraded_count}D/{faulted_count}F)"
        ));
    }

    let expected_overall = if calc_faulted > 0 {
        UiReliabilityVerdict::Faulted
    } else if calc_degraded > 0 {
        UiReliabilityVerdict::Degraded
    } else {
        UiReliabilityVerdict::Healthy
    };
    if overall != expected_overall {
        return Err(format!(
            "overall `{}` does not match computed verdict `{}`",
            overall.as_str(),
            expected_overall.as_str()
        ));
    }
    if worst_monitor != calc_worst_monitor {
        return Err(format!(
            "worst_monitor `{worst_monitor}` does not match computed `{calc_worst_monitor}`"
        ));
    }

    let issues = evaluate_default_policy_issues(
        &target,
        overall,
        &worst_monitor,
        active_monitor_mask,
        active_monitor_count,
        degraded_count,
        faulted_count,
        reliability_score_permille,
        max_wear_permille,
        total_rollbacks,
        total_unexpected_resets,
    );

    Ok(UiReliabilityBoardSummary {
        url: url.to_string(),
        target,
        source: UiReliabilitySource::Measured,
        ok: issues.is_empty(),
        overall,
        worst_monitor,
        active_monitor_mask,
        active_monitor_count,
        healthy_count,
        degraded_count,
        faulted_count,
        reliability_score_permille,
        max_wear_permille,
        total_rollbacks,
        total_unexpected_resets,
        monitors,
        note: None,
        issues,
    })
}

fn derive_reliability_summary(
    url: &str,
    fallback_target: &str,
    metrics: Option<&Value>,
    health: Option<&Value>,
    logs: Option<&Value>,
) -> UiReliabilityBoardSummary {
    let target = health
        .and_then(|h| {
            h.get("target")
                .or_else(|| h.get("label"))
                .or_else(|| h.get("hostname"))
                .and_then(Value::as_str)
        })
        .or_else(|| {
            metrics.and_then(|m| {
                m.get("target")
                    .or_else(|| m.get("label"))
                    .and_then(Value::as_str)
            })
        })
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(fallback_target)
        .to_string();

    let log_lines = extract_log_lines(logs);

    // 1. Storage / flash monitor (bit 0)
    let storage_blk = metrics
        .and_then(|m| {
            m.get("storage")
                .or_else(|| m.get("storage_flash"))
                .or_else(|| m.get("nvram_health"))
                .or_else(|| m.get("nvram"))
        })
        .or_else(|| {
            health.and_then(|h| {
                h.get("storage")
                    .or_else(|| h.get("nvram_health"))
                    .or_else(|| h.get("nvram"))
            })
        });
    let wear_permille = storage_blk
        .and_then(|b| json_u64(b, "wear_permille").or_else(|| json_u64(b, "max_wear_permille")))
        .map(|v| v.min(1_000) as u16)
        .unwrap_or(0);
    let corrupt_discarded = storage_blk
        .and_then(|b| json_u64(b, "corrupt_discarded"))
        .unwrap_or(0);
    let storage_rollbacks = storage_blk
        .and_then(|b| {
            json_u64(b, "lifetime_rollbacks")
                .or_else(|| json_u64(b, "rollbacks"))
                .or_else(|| json_u64(b, "ota_rollback_events"))
        })
        .unwrap_or(0)
        .min(u64::from(u32::MAX)) as u32;
    let storage_log_fault = log_lines.iter().any(|l| {
        let lo = l.to_ascii_lowercase();
        lo.contains("storage fault")
            || lo.contains("flash fault")
            || lo.contains("nvram corrupt")
            || lo.contains("nvs corrupt")
    });
    let storage_verdict = if corrupt_discarded > 0 || storage_log_fault {
        UiReliabilityVerdict::Faulted
    } else if wear_permille > DEFAULT_RELIABILITY_MAX_WEAR_PERMILLE || storage_rollbacks > 0 {
        UiReliabilityVerdict::Degraded
    } else {
        UiReliabilityVerdict::Healthy
    };
    let max_wear_permille = wear_permille;

    // 2. OTA update monitor (bit 1)
    let ota_blk = health
        .and_then(|h| {
            h.get("ota_update")
                .or_else(|| h.get("ota_rollout"))
                .or_else(|| h.get("ota"))
        })
        .or_else(|| {
            metrics.and_then(|m| {
                m.get("ota_update")
                    .or_else(|| m.get("ota_rollout"))
                    .or_else(|| m.get("ota"))
            })
        });
    let ota_slot_state = ota_blk
        .and_then(|b| b.get("slot_state").and_then(Value::as_str))
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_else(|| "confirmed".to_string());
    let ota_rollback_reason = ota_blk
        .and_then(|b| b.get("rollback_reason").and_then(Value::as_str))
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_else(|| "none".to_string());
    let ota_rollbacks = ota_blk
        .and_then(|b| json_u64(b, "rollback_count").or_else(|| json_u64(b, "rollbacks")))
        .unwrap_or_else(|| {
            u64::from(
                ota_rollback_reason != "none"
                    || matches!(ota_slot_state.as_str(), "rollback_required" | "rolled_back"),
            )
        })
        .min(u64::from(u32::MAX)) as u32;
    let ota_log_fault = log_lines.iter().any(|l| {
        let lo = l.to_ascii_lowercase();
        lo.contains("ota rollback") || lo.contains("ota fault") || lo.contains("ota failed")
    });
    let ota_progress_permille = ota_blk
        .and_then(|b| json_u64(b, "progress_permille"))
        .map(|v| v.min(1_000) as u32)
        .unwrap_or(0);
    let ota_verdict = if ota_rollbacks > 0
        || ota_log_fault
        || ota_rollback_reason != "none"
        || matches!(ota_slot_state.as_str(), "rollback_required" | "rolled_back")
    {
        UiReliabilityVerdict::Faulted
    } else if ota_slot_state == "trial_pending" {
        UiReliabilityVerdict::Degraded
    } else {
        UiReliabilityVerdict::Healthy
    };
    let total_rollbacks = storage_rollbacks.saturating_add(ota_rollbacks);

    // 3. Watchdog / reset monitor (bit 2)
    let wdt_blk = metrics
        .and_then(|m| m.get("watchdog_reset").or_else(|| m.get("watchdog")))
        .or_else(|| health.and_then(|h| h.get("watchdog_reset").or_else(|| h.get("watchdog"))));
    let hung_mask = wdt_blk
        .and_then(|b| json_u64(b, "hung_critical_mask"))
        .unwrap_or(0);
    let wdt_starve = wdt_blk
        .and_then(|b| json_u64(b, "wdt_starvation_events"))
        .unwrap_or(0);
    let unexpected_resets_raw = wdt_blk
        .and_then(|b| {
            json_u64(b, "unexpected_reset_count").or_else(|| json_u64(b, "total_unexpected_resets"))
        })
        .unwrap_or(0);
    let wdt_overdue = wdt_blk
        .and_then(|b| b.get("tasks").and_then(Value::as_array))
        .map(|arr| {
            arr.iter()
                .filter_map(|t| t.get("overdue_count").and_then(Value::as_u64))
                .sum::<u64>()
        })
        .unwrap_or(0);
    let health_fault = health
        .and_then(|h| h.get("fault").and_then(Value::as_str))
        .map(str::trim)
        .is_some_and(|s| !s.is_empty());
    let wdt_log_fault = log_lines.iter().any(|l| {
        let lo = l.to_ascii_lowercase();
        lo.contains("task_wdt")
            || lo.contains("wdt_reset")
            || lo.contains("watchdog reset")
            || lo.contains("guru meditation")
            || lo.contains("panic")
    });
    let total_unexpected_resets = unexpected_resets_raw
        .max(u64::from(wdt_starve > 0 || wdt_log_fault))
        .min(u64::from(u32::MAX)) as u32;
    let wdt_feed_p99_ms = wdt_blk
        .and_then(|b| {
            b.get("feed_interval_ms")
                .and_then(|f| json_u64(f, "p99").or_else(|| json_u64(f, "p99_ms")))
                .or_else(|| {
                    b.get("tasks").and_then(Value::as_array).and_then(|arr| {
                        arr.iter()
                            .filter_map(|t| {
                                t.get("heartbeat_gap_ms").and_then(|g| {
                                    json_u64(g, "p99_ms").or_else(|| json_u64(g, "p99"))
                                })
                            })
                            .max()
                    })
                })
        })
        .unwrap_or(0)
        .min(u64::from(u32::MAX)) as u32;
    let wdt_verdict =
        if hung_mask > 0 || wdt_starve > 0 || total_unexpected_resets > 0 || health_fault {
            UiReliabilityVerdict::Faulted
        } else if wdt_overdue > 0 {
            UiReliabilityVerdict::Degraded
        } else {
            UiReliabilityVerdict::Healthy
        };

    let monitors = vec![
        UiReliabilityMonitorEntry {
            name: "storage".to_string(),
            present: true,
            verdict: storage_verdict,
            detail: u32::from(max_wear_permille),
        },
        UiReliabilityMonitorEntry {
            name: "ota".to_string(),
            present: true,
            verdict: ota_verdict,
            detail: ota_progress_permille,
        },
        UiReliabilityMonitorEntry {
            name: "watchdog".to_string(),
            present: true,
            verdict: wdt_verdict,
            detail: wdt_feed_p99_ms,
        },
    ];

    let active_monitor_mask = RELIABILITY_FULL_MASK;
    let active_monitor_count = 3u8;
    let mut healthy_count = 0u8;
    let mut degraded_count = 0u8;
    let mut faulted_count = 0u8;
    let mut score = 1_000u16;
    let mut worst_rank = 0u8;
    let mut worst_detail = 0u32;
    let mut worst_monitor = "none".to_string();

    for m in &monitors {
        let rank = m.verdict.rank();
        match m.verdict {
            UiReliabilityVerdict::Healthy => healthy_count = healthy_count.saturating_add(1),
            UiReliabilityVerdict::Degraded => {
                degraded_count = degraded_count.saturating_add(1);
                score = score.saturating_sub(DEFAULT_RELIABILITY_DEGRADED_PENALTY);
            }
            UiReliabilityVerdict::Faulted => {
                faulted_count = faulted_count.saturating_add(1);
                score = score.saturating_sub(DEFAULT_RELIABILITY_FAULTED_PENALTY);
            }
        }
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
        UiReliabilityVerdict::Faulted
    } else if degraded_count > 0 {
        UiReliabilityVerdict::Degraded
    } else {
        UiReliabilityVerdict::Healthy
    };

    let issues = evaluate_default_policy_issues(
        &target,
        overall,
        &worst_monitor,
        active_monitor_mask,
        active_monitor_count,
        degraded_count,
        faulted_count,
        score,
        max_wear_permille,
        total_rollbacks,
        total_unexpected_resets,
    );

    UiReliabilityBoardSummary {
        url: url.to_string(),
        target,
        source: UiReliabilitySource::Derived,
        ok: issues.is_empty(),
        overall,
        worst_monitor,
        active_monitor_mask,
        active_monitor_count,
        healthy_count,
        degraded_count,
        faulted_count,
        reliability_score_permille: score,
        max_wear_permille,
        total_rollbacks,
        total_unexpected_resets,
        monitors,
        note: Some(
            "derived single-node 3-monitor reliability receipt from /v1/metrics + /v1/health + /v1/logs"
                .into(),
        ),
        issues,
    }
}

#[allow(clippy::too_many_arguments)]
fn evaluate_default_policy_issues(
    label: &str,
    overall: UiReliabilityVerdict,
    worst_monitor: &str,
    active_monitor_mask: u8,
    active_monitor_count: u8,
    degraded_count: u8,
    faulted_count: u8,
    reliability_score_permille: u16,
    max_wear_permille: u16,
    total_rollbacks: u32,
    total_unexpected_resets: u32,
) -> Vec<String> {
    let mut issues = Vec::new();
    if reliability_score_permille < DEFAULT_RELIABILITY_REQUIRED_SCORE_PERMILLE {
        issues.push(format!(
            "{label}: reliability_score_permille {reliability_score_permille} below required_reliability_score_permille {DEFAULT_RELIABILITY_REQUIRED_SCORE_PERMILLE}"
        ));
    }
    if active_monitor_count < DEFAULT_RELIABILITY_REQUIRED_ACTIVE_MONITORS {
        issues.push(format!(
            "{label}: active_monitor_count {active_monitor_count} (mask 0x{active_monitor_mask:02x}) below required_active_monitors {DEFAULT_RELIABILITY_REQUIRED_ACTIVE_MONITORS}"
        ));
    }
    if degraded_count > 0 {
        issues.push(format!(
            "{label}: degraded_count {degraded_count} exceeds max_degraded_count 0"
        ));
    }
    if faulted_count > 0 || overall == UiReliabilityVerdict::Faulted {
        issues.push(format!(
            "{label}: faulted_count {faulted_count} (overall `{}`, worst_monitor `{worst_monitor}`) violates require_zero_faulted_count",
            overall.as_str()
        ));
    }
    if max_wear_permille > DEFAULT_RELIABILITY_MAX_WEAR_PERMILLE {
        issues.push(format!(
            "{label}: max_wear_permille {max_wear_permille} exceeds max_wear_permille {DEFAULT_RELIABILITY_MAX_WEAR_PERMILLE}"
        ));
    }
    if total_rollbacks > 0 {
        issues.push(format!(
            "{label}: total_rollbacks {total_rollbacks} exceeds max_total_rollbacks 0"
        ));
    }
    if total_unexpected_resets > 0 {
        issues.push(format!(
            "{label}: total_unexpected_resets {total_unexpected_resets} exceeds max_total_unexpected_resets 0"
        ));
    }
    issues
}

fn failing_board_summary(
    url: &str,
    target: &str,
    source: UiReliabilitySource,
    reason: String,
) -> UiReliabilityBoardSummary {
    let monitors = RELIABILITY_MONITOR_NAMES
        .iter()
        .map(|name| UiReliabilityMonitorEntry {
            name: (*name).to_string(),
            present: false,
            verdict: UiReliabilityVerdict::Healthy,
            detail: 0,
        })
        .collect();
    UiReliabilityBoardSummary {
        url: url.to_string(),
        target: target.to_string(),
        source,
        ok: false,
        overall: UiReliabilityVerdict::Faulted,
        worst_monitor: "none".to_string(),
        active_monitor_mask: 0,
        active_monitor_count: 0,
        healthy_count: 0,
        degraded_count: 0,
        faulted_count: 0,
        reliability_score_permille: 0,
        max_wear_permille: 0,
        total_rollbacks: 0,
        total_unexpected_resets: 0,
        monitors,
        note: Some(reason.clone()),
        issues: vec![format!("{target}: {reason}")],
    }
}

fn monitor_index(name: &str) -> Option<usize> {
    RELIABILITY_MONITOR_NAMES.iter().position(|&n| n == name)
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
                        "forbidden `min` metric key `{child}` in reliability payload"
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

fn json_u64(val: &Value, key: &str) -> Option<u64> {
    let v = val.get(key)?;
    if let Some(u) = v.as_u64() {
        return Some(u);
    }
    v.as_f64()
        .filter(|f| f.is_finite() && *f >= 0.0)
        .map(|f| f.round() as u64)
}

fn extract_log_lines(logs: Option<&Value>) -> Vec<String> {
    let Some(val) = logs else {
        return Vec::new();
    };
    if let Some(arr) = val.as_array() {
        return arr
            .iter()
            .filter_map(|v| {
                v.as_str()
                    .map(ToOwned::to_owned)
                    .or_else(|| v.get("line").and_then(Value::as_str).map(ToOwned::to_owned))
                    .or_else(|| v.get("msg").and_then(Value::as_str).map(ToOwned::to_owned))
            })
            .collect();
    }
    if let Some(arr) = val
        .get("lines")
        .or_else(|| val.get("entries"))
        .and_then(Value::as_array)
    {
        return arr
            .iter()
            .filter_map(|v| {
                v.as_str()
                    .map(ToOwned::to_owned)
                    .or_else(|| v.get("line").and_then(Value::as_str).map(ToOwned::to_owned))
                    .or_else(|| v.get("msg").and_then(Value::as_str).map(ToOwned::to_owned))
            })
            .collect();
    }
    Vec::new()
}

fn target_label_from_url(url: &str) -> String {
    let stripped = url
        .trim()
        .strip_prefix("http://")
        .or_else(|| url.trim().strip_prefix("https://"))
        .unwrap_or(url.trim());
    let host_port = stripped.split('/').next().unwrap_or("mcu");
    let clean: String = host_port
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '-'
            }
        })
        .collect();
    let trimmed = clean.trim_matches('-');
    if trimmed.is_empty() {
        "mcu".to_string()
    } else {
        trimmed.to_string()
    }
}

fn parse_host_port(base_url: &str) -> Result<(String, u16), String> {
    let rest = base_url
        .trim()
        .strip_prefix("http://")
        .ok_or_else(|| format!("unsupported URL scheme `{base_url}`"))?;
    let authority = rest.split('/').next().unwrap_or("");
    if authority.is_empty() {
        return Err(format!("missing host in `{base_url}`"));
    }
    if let Some(bracketed) = authority.strip_prefix('[') {
        let (host, after) = bracketed
            .split_once(']')
            .ok_or_else(|| format!("unterminated IPv6 host in `{base_url}`"))?;
        let port = if let Some(p) = after.strip_prefix(':') {
            p.parse::<u16>()
                .map_err(|_| format!("invalid port `{p}` in `{base_url}`"))?
        } else {
            80
        };
        return Ok((host.to_string(), port));
    }
    if let Some((host, p)) = authority.rsplit_once(':') {
        let port = p
            .parse::<u16>()
            .map_err(|_| format!("invalid port `{p}` in `{base_url}`"))?;
        Ok((host.to_string(), port))
    } else {
        Ok((authority.to_string(), 80))
    }
}

fn http_get_json(base_url: &str, path: &str, timeout: Duration) -> Result<(u16, Value), String> {
    let (host, port) = parse_host_port(base_url)?;
    let addr_str = if host.contains(':') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    };
    let sock_addr: SocketAddr = addr_str
        .to_socket_addrs()
        .map_err(|e| format!("resolving {addr_str}: {e}"))?
        .next()
        .ok_or_else(|| format!("no socket address for {addr_str}"))?;

    let mut stream = TcpStream::connect_timeout(&sock_addr, timeout)
        .map_err(|e| format!("connecting {sock_addr}: {e}"))?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));

    let req = format!(
        "GET {path} HTTP/1.1\r\nHost: {host}:{port}\r\nAccept: application/json\r\nConnection: close\r\n\r\n"
    );
    stream
        .write_all(req.as_bytes())
        .map_err(|e| format!("sending GET {path}: {e}"))?;

    let mut raw = Vec::new();
    let mut limited = stream.take(MAX_HTTP_RESPONSE_BYTES as u64);
    limited
        .read_to_end(&mut raw)
        .map_err(|e| format!("reading GET {path}: {e}"))?;

    let header_end = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| format!("malformed HTTP response for {path}"))?;
    let header_str = std::str::from_utf8(&raw[..header_end])
        .map_err(|_| format!("non-UTF8 HTTP headers for {path}"))?;
    let status_line = header_str.lines().next().unwrap_or("");
    let status: u16 = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| format!("invalid HTTP status line `{status_line}`"))?;

    let is_chunked = header_str.lines().any(|l| {
        let lower = l.to_ascii_lowercase();
        lower.starts_with("transfer-encoding:") && lower.contains("chunked")
    });
    let body_raw = &raw[header_end + 4..];
    let body_bytes = if is_chunked {
        decode_chunked(body_raw)?
    } else {
        body_raw.to_vec()
    };

    if status != 200 {
        return Ok((status, Value::Null));
    }
    let val: Value = serde_json::from_slice(&body_bytes)
        .map_err(|e| format!("invalid JSON from {path}: {e}"))?;
    Ok((status, val))
}

fn decode_chunked(input: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    while pos < input.len() {
        let Some(rel_end) = input[pos..].windows(2).position(|w| w == b"\r\n") else {
            break;
        };
        let size_line = std::str::from_utf8(&input[pos..pos + rel_end])
            .map_err(|_| "invalid chunked size line".to_string())?;
        let hex = size_line.split(';').next().unwrap_or("").trim();
        let len = usize::from_str_radix(hex, 16)
            .map_err(|_| format!("invalid chunked hex size `{hex}`"))?;
        pos += rel_end + 2;
        if len == 0 {
            break;
        }
        if pos + len > input.len() {
            return Err("truncated chunked body".into());
        }
        out.extend_from_slice(&input[pos..pos + len]);
        pos += len;
        if input.get(pos..pos + 2) == Some(b"\r\n") {
            pos += 2;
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
        listener.set_nonblocking(true).unwrap();
        let addr = listener.local_addr().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let handle = std::thread::spawn(move || {
            while !stop_bg.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut s, _)) => {
                        let _ = s.set_read_timeout(Some(Duration::from_millis(500)));
                        let mut buf = [0u8; 4096];
                        let n = s.read(&mut buf).unwrap_or(0);
                        let req = String::from_utf8_lossy(&buf[..n]);
                        let path = req
                            .lines()
                            .next()
                            .and_then(|l| l.split_whitespace().nth(1))
                            .unwrap_or("/");
                        let (status, body) = match (mode, path) {
                            ("measured_healthy", "/v1/reliability/health") => (
                                200,
                                r#"{"overall":"healthy","worst_monitor":"none","active_monitor_mask":7,"healthy_count":3,"degraded_count":0,"faulted_count":0,"reliability_score_permille":1000,"max_wear_permille":120,"total_rollbacks":0,"total_unexpected_resets":0,"monitors":[{"name":"storage","present":true,"verdict":"healthy","detail":120},{"name":"ota","present":true,"verdict":"healthy","detail":0},{"name":"watchdog","present":true,"verdict":"healthy","detail":25}]}"#,
                            ),
                            ("derived_healthy", "/v1/reliability/health") => {
                                (404, r#"{"error":"not_found"}"#)
                            }
                            ("derived_healthy", "/v1/metrics") => (
                                200,
                                r#"{"nvram_health":{"wear_permille":95,"corrupt_discarded":0,"ota_rollback_events":0},"watchdog":{"hung_critical_mask":0,"wdt_starvation_events":0,"unexpected_reset_count":0,"feed_interval_ms":{"p99":18}}}"#,
                            ),
                            ("derived_healthy", "/v1/health") => (
                                200,
                                r#"{"status":"ok","ota_rollout":{"slot_state":"confirmed","rollback_reason":"none","rollback_count":0}}"#,
                            ),
                            ("derived_healthy", "/v1/logs") => (200, r#"{"lines":[]}"#),
                            ("measured_degraded", "/v1/reliability/health") => (
                                200,
                                r#"{"overall":"degraded","worst_monitor":"storage","active_monitor_mask":7,"healthy_count":2,"degraded_count":1,"faulted_count":0,"reliability_score_permille":800,"max_wear_permille":850,"total_rollbacks":0,"total_unexpected_resets":0,"monitors":[{"name":"storage","present":true,"verdict":"degraded","detail":850},{"name":"ota","present":true,"verdict":"healthy","detail":0},{"name":"watchdog","present":true,"verdict":"healthy","detail":25}]}"#,
                            ),
                            ("measured_faulted", "/v1/reliability/health") => (
                                200,
                                r#"{"overall":"faulted","worst_monitor":"watchdog","active_monitor_mask":7,"healthy_count":2,"degraded_count":0,"faulted_count":1,"reliability_score_permille":550,"max_wear_permille":120,"total_rollbacks":1,"total_unexpected_resets":2,"monitors":[{"name":"storage","present":true,"verdict":"healthy","detail":120},{"name":"ota","present":true,"verdict":"healthy","detail":0},{"name":"watchdog","present":true,"verdict":"faulted","detail":420}]}"#,
                            ),
                            ("measured_min_key", "/v1/reliability/health") => (
                                200,
                                r#"{"overall":"healthy","worst_monitor":"none","active_monitor_mask":7,"healthy_count":3,"degraded_count":0,"faulted_count":0,"reliability_score_permille":1000,"max_wear_permille":120,"min_wear_permille":0,"total_rollbacks":0,"total_unexpected_resets":0,"monitors":[{"name":"storage","present":true,"verdict":"healthy","detail":120},{"name":"ota","present":true,"verdict":"healthy","detail":0},{"name":"watchdog","present":true,"verdict":"healthy","detail":25}]}"#,
                            ),
                            ("measured_bad_mask", "/v1/reliability/health") => (
                                200,
                                r#"{"overall":"healthy","worst_monitor":"none","active_monitor_mask":15,"healthy_count":3,"degraded_count":0,"faulted_count":0,"reliability_score_permille":1000,"max_wear_permille":120,"total_rollbacks":0,"total_unexpected_resets":0,"monitors":[{"name":"storage","present":true,"verdict":"healthy","detail":120},{"name":"ota","present":true,"verdict":"healthy","detail":0},{"name":"watchdog","present":true,"verdict":"healthy","detail":25}]}"#,
                            ),
                            ("measured_wear_mismatch", "/v1/reliability/health") => (
                                200,
                                r#"{"overall":"healthy","worst_monitor":"none","active_monitor_mask":7,"healthy_count":3,"degraded_count":0,"faulted_count":0,"reliability_score_permille":1000,"max_wear_permille":200,"total_rollbacks":0,"total_unexpected_resets":0,"monitors":[{"name":"storage","present":true,"verdict":"healthy","detail":120},{"name":"ota","present":true,"verdict":"healthy","detail":0},{"name":"watchdog","present":true,"verdict":"healthy","detail":25}]}"#,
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
    fn inspects_measured_derived_degraded_faulted_and_rejects_min_mask_and_wear_mismatch() {
        // 1. Public IP rejected fail-closed.
        assert!(fetch_ui_reliability("pub", "http://8.8.8.8/", Duration::from_secs(1)).is_err());

        // 2. Measured healthy + derived healthy fleet report -> PASS, zero min.
        let (m_addr, m_stop, m_srv) = spawn_mock("measured_healthy");
        let (d_addr, d_stop, d_srv) = spawn_mock("derived_healthy");
        let rep = fetch_fleet_ui_reliability(
            &[
                ("meas".into(), format!("http://{m_addr}/")),
                ("der".into(), format!("http://{d_addr}/")),
            ],
            Duration::from_secs(2),
        )
        .unwrap();
        m_stop.store(true, Ordering::Relaxed);
        d_stop.store(true, Ordering::Relaxed);
        m_srv.join().unwrap();
        d_srv.join().unwrap();

        assert!(rep.ok);
        assert_eq!(rep.board_count, 2);
        assert_eq!(rep.passing_boards, 2);
        assert_eq!(rep.worst_overall, UiReliabilityVerdict::Healthy);
        assert_eq!(rep.worst_monitor, "none");
        assert_eq!(rep.floor_reliability_score_permille, 1_000);
        assert_eq!(rep.floor_active_monitors, 3);
        assert_eq!(rep.common_active_monitor_mask, 0x07);
        assert_eq!(rep.total_active_monitors, 6);
        assert_eq!(rep.total_healthy_monitors, 6);
        assert_eq!(rep.worst_wear_permille, 120);
        assert_eq!(rep.boards[0].source, UiReliabilitySource::Measured);
        assert_eq!(rep.boards[1].source, UiReliabilitySource::Derived);
        assert_eq!(rep.boards[1].max_wear_permille, 95);
        assert_eq!(rep.boards[1].monitors[0].detail, 95);
        let serialized = serde_json::to_string(&rep).unwrap();
        assert!(!serialized.contains("\"min") && !serialized.contains("_min"));
        let md = render_ui_reliability_markdown(&rep);
        assert!(md.contains("MCU 3-Monitor Persistence & Reliability Health"));

        // 3. Measured degraded -> FAIL.
        let (deg_addr, deg_stop, deg_srv) = spawn_mock("measured_degraded");
        let deg = fetch_ui_reliability(
            "deg",
            &format!("http://{deg_addr}/"),
            Duration::from_secs(2),
        )
        .unwrap();
        deg_stop.store(true, Ordering::Relaxed);
        deg_srv.join().unwrap();
        assert!(!deg.ok);
        assert_eq!(deg.overall, UiReliabilityVerdict::Degraded);
        assert_eq!(deg.worst_monitor, "storage");
        assert_eq!(deg.max_wear_permille, 850);
        assert_eq!(deg.reliability_score_permille, 800);

        // 4. Measured faulted -> FAIL.
        let (f_addr, f_stop, f_srv) = spawn_mock("measured_faulted");
        let flt = fetch_ui_reliability("flt", &format!("http://{f_addr}/"), Duration::from_secs(2))
            .unwrap();
        f_stop.store(true, Ordering::Relaxed);
        f_srv.join().unwrap();
        assert!(!flt.ok);
        assert_eq!(flt.overall, UiReliabilityVerdict::Faulted);
        assert_eq!(flt.worst_monitor, "watchdog");
        assert_eq!(flt.total_rollbacks, 1);
        assert_eq!(flt.total_unexpected_resets, 2);
        assert_eq!(flt.reliability_score_permille, 550);

        // 5. Forbidden `min` key -> fail-closed.
        let (min_addr, min_stop, min_srv) = spawn_mock("measured_min_key");
        let min_b = fetch_ui_reliability(
            "minb",
            &format!("http://{min_addr}/"),
            Duration::from_secs(2),
        )
        .unwrap();
        min_stop.store(true, Ordering::Relaxed);
        min_srv.join().unwrap();
        assert!(!min_b.ok);
        assert!(min_b.issues.iter().any(|i| i.contains("forbidden `min`")));

        // 6. Invalid mask > 0x07 -> fail-closed.
        let (bm_addr, bm_stop, bm_srv) = spawn_mock("measured_bad_mask");
        let bm = fetch_ui_reliability("bm", &format!("http://{bm_addr}/"), Duration::from_secs(2))
            .unwrap();
        bm_stop.store(true, Ordering::Relaxed);
        bm_srv.join().unwrap();
        assert!(!bm.ok);
        assert!(bm.issues.iter().any(|i| i.contains("0x07")));

        // 7. Storage detail != max_wear_permille -> fail-closed.
        let (wm_addr, wm_stop, wm_srv) = spawn_mock("measured_wear_mismatch");
        let wm = fetch_ui_reliability("wm", &format!("http://{wm_addr}/"), Duration::from_secs(2))
            .unwrap();
        wm_stop.store(true, Ordering::Relaxed);
        wm_srv.join().unwrap();
        assert!(!wm.ok);
        assert!(wm.issues.iter().any(|i| i.contains("max_wear_permille")));
    }
}
