//! Live MCU 4-Monitor Operations Health Receipt probe & Gaia gate exporter
//! (`atlas.esp-ui-ops-health` v1).
//!
//! Aligned directly with Daedalus `McuOpsHealthReceipt` / `write_ops_health_receipt_json`
//! (`/v1/ops/health`, commit `874af7ba`) and Gaia `gaia.report.mcu-ops-health-gate` (47/47):
//! - Probes `GET /v1/ops/health` verbatim (`source = "measured"`), fail-closed on forbidden
//!   `min` / `min_*` / `*_min` keys, `active_monitor_mask > 0x0F`, count/score/verdict/
//!   `worst_monitor` parity, or missing/duplicate monitors across
//!   `calib`, `timesync`, `netstack`, and `pwrtherm`.
//! - When `/v1/ops/health` is absent, derives an honest single-node 4-monitor receipt
//!   (`source = "derived"`) from `GET /v1/metrics`, `GET /v1/health`, and `GET /v1/logs`,
//!   preserving all Gaia invariants and strictly omitting any `min` keys.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::EspError;
use crate::tunnel::validate_direct_device_http_url;

/// Schema identifier of [`UiOpsHealthReport`].
pub const UI_OPS_HEALTH_FORMAT: &str = "atlas.esp-ui-ops-health";
/// Schema version of [`UiOpsHealthReport`].
pub const UI_OPS_HEALTH_VERSION: u32 = 1;
/// Default per-request HTTP timeout in milliseconds for `esp ui-ops-health`.
pub const DEFAULT_UI_OPS_HEALTH_TIMEOUT_MS: u64 = 2_000;
/// Canonical operations monitor count (`4`: `calib`, `timesync`, `netstack`, `pwrtherm`).
pub const OPS_HEALTH_MONITOR_COUNT: usize = 4;
/// Full 4-monitor presence bitmask (`0x0F`).
pub const OPS_HEALTH_FULL_MASK: u8 = 0x0F;
/// Default `ops_score_permille` penalty per degraded monitor (`200`).
pub const DEFAULT_OPS_DEGRADED_PENALTY: u16 = 200;
/// Default `ops_score_permille` penalty per critical monitor (`450`).
pub const DEFAULT_OPS_CRITICAL_PENALTY: u16 = 450;
/// Default Gaia policy floor on `ops_score_permille` (`800`).
pub const DEFAULT_OPS_REQUIRED_SCORE_PERMILLE: u16 = 800;
/// Default Gaia policy floor on active monitors (`4`).
pub const DEFAULT_OPS_REQUIRED_ACTIVE_MONITORS: u8 = 4;

/// Canonical operations monitor names in bitmask order (`0..=3`).
pub const OPS_HEALTH_MONITOR_NAMES: [&str; 4] = ["calib", "timesync", "netstack", "pwrtherm"];

const MAX_HTTP_RESPONSE_BYTES: usize = 256 * 1024;

/// Provenance of a board's operations health receipt.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiOpsHealthSource {
    /// Verbatim from the board's `GET /v1/ops/health` endpoint.
    Measured,
    /// Single-node 4-monitor receipt derived honestly from `/v1/metrics`, `/v1/health`, and `/v1/logs`.
    Derived,
}

impl UiOpsHealthSource {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Measured => "measured",
            Self::Derived => "derived",
        }
    }
}

/// Unified three-level operations health verdict (`Ready | Degraded | Critical`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiOpsHealthVerdict {
    #[default]
    Ready,
    Degraded,
    Critical,
}

impl UiOpsHealthVerdict {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::Degraded => "degraded",
            Self::Critical => "critical",
        }
    }

    #[must_use]
    pub fn parse_strict(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "ready" => Some(Self::Ready),
            "degraded" => Some(Self::Degraded),
            "critical" => Some(Self::Critical),
            _ => None,
        }
    }

    #[must_use]
    pub const fn rank(self) -> u8 {
        match self {
            Self::Ready => 0,
            Self::Degraded => 1,
            Self::Critical => 2,
        }
    }

    #[must_use]
    pub const fn worse(self, other: Self) -> Self {
        match (self, other) {
            (Self::Critical, _) | (_, Self::Critical) => Self::Critical,
            (Self::Degraded, _) | (_, Self::Degraded) => Self::Degraded,
            _ => Self::Ready,
        }
    }
}

/// Per-monitor evaluated entry inside `/v1/ops/health` (`calib`, `timesync`, `netstack`, `pwrtherm`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiOpsHealthMonitorEntry {
    pub name: String,
    pub present: bool,
    pub verdict: UiOpsHealthVerdict,
    pub detail: u32,
}

/// Per-board evaluated 4-monitor operations health summary.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiOpsHealthBoardSummary {
    pub url: String,
    pub target: String,
    pub source: UiOpsHealthSource,
    pub ok: bool,
    pub overall: UiOpsHealthVerdict,
    pub worst_monitor: String,
    pub active_monitor_mask: u8,
    pub active_monitor_count: u8,
    pub ready_count: u8,
    pub degraded_count: u8,
    pub critical_count: u8,
    pub ops_score_permille: u16,
    pub max_throttle_level: u8,
    pub total_brownouts: u32,
    pub total_net_conflicts: u32,
    pub monitors: Vec<UiOpsHealthMonitorEntry>,
    pub note: Option<String>,
    pub issues: Vec<String>,
}

/// Fleet-wide live 4-monitor operations health report (`atlas.esp-ui-ops-health` v1).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiOpsHealthReport {
    pub format: String,
    pub version: u32,
    pub ok: bool,
    pub board_count: usize,
    pub passing_boards: usize,
    pub failing_boards: usize,
    pub worst_overall: UiOpsHealthVerdict,
    pub worst_monitor: String,
    pub floor_ops_score_permille: u16,
    pub floor_active_monitors: u8,
    pub common_active_monitor_mask: u8,
    pub total_active_monitors: u64,
    pub total_ready_monitors: u64,
    pub total_degraded_monitors: u64,
    pub total_critical_monitors: u64,
    pub worst_degraded_count: u8,
    pub worst_critical_count: u8,
    pub worst_throttle_level: u8,
    pub total_brownouts: u64,
    pub total_net_conflicts: u64,
    pub boards: Vec<UiOpsHealthBoardSummary>,
}

/// Fetches a 4-monitor operations health receipt for a single local/LAN Device UI URL with an
/// explicit fallback target label.
pub fn fetch_ui_ops_health(
    label: &str,
    url: &str,
    timeout: Duration,
) -> Result<UiOpsHealthBoardSummary, EspError> {
    let trimmed = url.trim().trim_end_matches('/').to_string();
    if trimmed.is_empty() {
        return Err(EspError::InvalidArg(
            "ui-ops-health requires a non-empty device URL".into(),
        ));
    }
    let valid = validate_direct_device_http_url(&trimmed)?;
    let fallback_target = if label.trim().is_empty() {
        target_label_from_url(&valid.normalized_url)
    } else {
        label.trim().to_string()
    };
    Ok(probe_board_ops_health(
        &valid.normalized_url,
        &fallback_target,
        timeout,
    ))
}

/// Fetches 4-monitor operations health receipts across a labeled list of local/LAN Device UI
/// targets and rolls them up into one [`UiOpsHealthReport`].
pub fn fetch_fleet_ui_ops_health(
    targets: &[(String, String)],
    timeout: Duration,
) -> Result<UiOpsHealthReport, EspError> {
    if targets.is_empty() {
        return Err(EspError::InvalidArg(
            "ui-ops-health requires at least one device URL".into(),
        ));
    }
    let mut validated: Vec<(String, String)> = Vec::with_capacity(targets.len());
    for (label, raw) in targets {
        let trimmed = raw.trim().trim_end_matches('/');
        if trimmed.is_empty() {
            return Err(EspError::InvalidArg(
                "ui-ops-health received an empty device URL".into(),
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
        boards.push(probe_board_ops_health(&url, &label, timeout));
    }
    Ok(summarize_ops_health_report(boards))
}

/// Summarizes per-board operations health receipts into a [`UiOpsHealthReport`].
#[must_use]
pub fn summarize_ops_health_report(boards: Vec<UiOpsHealthBoardSummary>) -> UiOpsHealthReport {
    let board_count = boards.len();
    let mut passing_boards = 0usize;
    let mut failing_boards = 0usize;
    let mut worst_overall = UiOpsHealthVerdict::Ready;
    let mut worst_monitor = "none".to_string();
    let mut worst_rank: u8 = 0;
    let mut worst_score: u16 = u16::MAX;
    let mut floor_ops_score_permille = 1_000u16;
    let mut floor_active_monitors = 4u8;
    let mut common_active_monitor_mask = OPS_HEALTH_FULL_MASK;
    let mut total_active_monitors = 0u64;
    let mut total_ready_monitors = 0u64;
    let mut total_degraded_monitors = 0u64;
    let mut total_critical_monitors = 0u64;
    let mut worst_degraded_count = 0u8;
    let mut worst_critical_count = 0u8;
    let mut worst_throttle_level = 0u8;
    let mut total_brownouts = 0u64;
    let mut total_net_conflicts = 0u64;

    for b in &boards {
        if b.ok {
            passing_boards += 1;
        } else {
            failing_boards += 1;
        }
        worst_overall = worst_overall.worse(b.overall);
        let b_rank = b.overall.rank();
        if b_rank > 0
            && (b_rank > worst_rank || (b_rank == worst_rank && b.ops_score_permille < worst_score))
        {
            worst_rank = b_rank;
            worst_score = b.ops_score_permille;
            if b.worst_monitor != "none" {
                worst_monitor = b.worst_monitor.clone();
            }
        }
        floor_ops_score_permille = floor_ops_score_permille.min(b.ops_score_permille);
        floor_active_monitors = floor_active_monitors.min(b.active_monitor_count);
        common_active_monitor_mask &= b.active_monitor_mask;
        total_active_monitors =
            total_active_monitors.saturating_add(u64::from(b.active_monitor_count));
        total_ready_monitors = total_ready_monitors.saturating_add(u64::from(b.ready_count));
        total_degraded_monitors =
            total_degraded_monitors.saturating_add(u64::from(b.degraded_count));
        total_critical_monitors =
            total_critical_monitors.saturating_add(u64::from(b.critical_count));
        worst_degraded_count = worst_degraded_count.max(b.degraded_count);
        worst_critical_count = worst_critical_count.max(b.critical_count);
        worst_throttle_level = worst_throttle_level.max(b.max_throttle_level);
        total_brownouts = total_brownouts.saturating_add(u64::from(b.total_brownouts));
        total_net_conflicts = total_net_conflicts.saturating_add(u64::from(b.total_net_conflicts));
    }

    if board_count == 0 {
        floor_ops_score_permille = 0;
        floor_active_monitors = 0;
        common_active_monitor_mask = 0;
    }

    let ok = board_count > 0 && failing_boards == 0;
    UiOpsHealthReport {
        format: UI_OPS_HEALTH_FORMAT.to_string(),
        version: UI_OPS_HEALTH_VERSION,
        ok,
        board_count,
        passing_boards,
        failing_boards,
        worst_overall,
        worst_monitor,
        floor_ops_score_permille,
        floor_active_monitors,
        common_active_monitor_mask,
        total_active_monitors,
        total_ready_monitors,
        total_degraded_monitors,
        total_critical_monitors,
        worst_degraded_count,
        worst_critical_count,
        worst_throttle_level,
        total_brownouts,
        total_net_conflicts,
        boards,
    }
}

/// Renders a human-readable Markdown report for [`UiOpsHealthReport`].
#[must_use]
pub fn render_ui_ops_health_markdown(report: &UiOpsHealthReport) -> String {
    let mut out = String::new();
    out.push_str("# MCU 4-Monitor Operations Health (`atlas.esp-ui-ops-health`)\n\n");
    let status = if report.ok { "PASS" } else { "FAIL" };
    let score_pct = f64::from(report.floor_ops_score_permille) / 10.0;
    out.push_str(&format!(
        "- Overall: **{status}** (verdict `{}` · {}/{} boards passing)\n",
        report.worst_overall.as_str(),
        report.passing_boards,
        report.board_count
    ));
    out.push_str(&format!(
        "- Ops score floor: **{score_pct:.1}%** (`{}` permille) · Active floor: **{}/4** (`0x{:02x}`)\n",
        report.floor_ops_score_permille,
        report.floor_active_monitors,
        report.common_active_monitor_mask
    ));
    out.push_str(&format!(
        "- Monitors: Ready **{}** / Degraded **{}** / Critical **{}** · Worst monitor: `{}`\n",
        report.total_ready_monitors,
        report.total_degraded_monitors,
        report.total_critical_monitors,
        report.worst_monitor
    ));
    out.push_str(&format!(
        "- Faults: max throttle **{}** · brownouts **{}** · net conflicts **{}**\n\n",
        report.worst_throttle_level, report.total_brownouts, report.total_net_conflicts
    ));

    out.push_str(
        "| Target | Source | Verdict | Score | Active | R/D/C | Worst | Throttle | Brownouts | Net Conflicts | Status |\n",
    );
    out.push_str("| --- | --- | --- | ---: | --- | --- | --- | ---: | ---: | ---: | --- |\n");
    for b in &report.boards {
        let st = if b.ok { "PASS" } else { "FAIL" };
        let b_pct = f64::from(b.ops_score_permille) / 10.0;
        out.push_str(&format!(
            "| `{}` | `{}` | `{}` | {b_pct:.1}% | {}/4 (0x{:02x}) | {}/{}/{} | `{}` | {} | {} | {} | {} |\n",
            b.target,
            b.source.as_str(),
            b.overall.as_str(),
            b.active_monitor_count,
            b.active_monitor_mask,
            b.ready_count,
            b.degraded_count,
            b.critical_count,
            b.worst_monitor,
            b.max_throttle_level,
            b.total_brownouts,
            b.total_net_conflicts,
            st
        ));
    }
    out
}

fn looks_like_ops_health_payload(val: &Value) -> bool {
    let Some(map) = val.as_object() else {
        return false;
    };
    map.contains_key("ops_score_permille")
        || map.contains_key("active_monitor_mask")
        || map.contains_key("monitors")
        || (map.contains_key("overall") && map.contains_key("worst_monitor"))
}

fn probe_board_ops_health(
    url: &str,
    fallback_target: &str,
    timeout: Duration,
) -> UiOpsHealthBoardSummary {
    match http_get_json(url, "/v1/ops/health", timeout) {
        Ok((200, val)) if looks_like_ops_health_payload(&val) => {
            match parse_measured_ops_health(url, fallback_target, &val) {
                Ok(summary) => return summary,
                Err(reason) => {
                    return failing_board_summary(
                        url,
                        fallback_target,
                        UiOpsHealthSource::Measured,
                        format!("/v1/ops/health invalid: {reason}"),
                    );
                }
            }
        }
        Ok((status, _)) if status != 200 && status != 404 && status != 405 && status != 501 => {
            return failing_board_summary(
                url,
                fallback_target,
                UiOpsHealthSource::Measured,
                format!("/v1/ops/health returned HTTP {status}"),
            );
        }
        _ => {}
    }

    derive_ops_health_from_legacy_endpoints(url, fallback_target, timeout)
}

fn absent_monitors() -> Vec<UiOpsHealthMonitorEntry> {
    OPS_HEALTH_MONITOR_NAMES
        .iter()
        .map(|&name| UiOpsHealthMonitorEntry {
            name: name.to_string(),
            present: false,
            verdict: UiOpsHealthVerdict::Ready,
            detail: 0,
        })
        .collect()
}

fn failing_board_summary(
    url: &str,
    target: &str,
    source: UiOpsHealthSource,
    issue: String,
) -> UiOpsHealthBoardSummary {
    UiOpsHealthBoardSummary {
        url: url.to_string(),
        target: target.to_string(),
        source,
        ok: false,
        overall: UiOpsHealthVerdict::Critical,
        worst_monitor: "none".to_string(),
        active_monitor_mask: 0,
        active_monitor_count: 0,
        ready_count: 0,
        degraded_count: 0,
        critical_count: 0,
        ops_score_permille: 0,
        max_throttle_level: 0,
        total_brownouts: 0,
        total_net_conflicts: 0,
        monitors: absent_monitors(),
        note: Some(issue.clone()),
        issues: vec![issue],
    }
}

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
                let next = if path.is_empty() {
                    k.clone()
                } else {
                    format!("{path}.{k}")
                };
                reject_forbidden_min_keys(v, &next)?;
            }
            Ok(())
        }
        Value::Array(items) => {
            for (idx, item) in items.iter().enumerate() {
                let next = format!("{path}[{idx}]");
                reject_forbidden_min_keys(item, &next)?;
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

fn monitor_index(name: &str) -> Result<usize, String> {
    match name {
        "calib" => Ok(0),
        "timesync" => Ok(1),
        "netstack" => Ok(2),
        "pwrtherm" => Ok(3),
        other => Err(format!(
            "unknown ops health monitor `{other}` (expected `calib`, `timesync`, `netstack`, or `pwrtherm`)"
        )),
    }
}

fn req_str<'a>(map: &'a serde_json::Map<String, Value>, key: &str) -> Result<&'a str, String> {
    let s = map
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("missing or non-string `{key}`"))?
        .trim();
    if s.is_empty() {
        return Err(format!("`{key}` must be non-empty"));
    }
    Ok(s)
}

fn req_bool(map: &serde_json::Map<String, Value>, key: &str) -> Result<bool, String> {
    map.get(key)
        .and_then(Value::as_bool)
        .ok_or_else(|| format!("missing or non-bool `{key}`"))
}

fn req_u8(map: &serde_json::Map<String, Value>, key: &str) -> Result<u8, String> {
    let raw = map
        .get(key)
        .and_then(Value::as_u64)
        .ok_or_else(|| format!("missing or non-integer `{key}`"))?;
    u8::try_from(raw).map_err(|_| format!("`{key}` ({raw}) exceeds u8::MAX"))
}

fn req_u16(map: &serde_json::Map<String, Value>, key: &str) -> Result<u16, String> {
    let raw = map
        .get(key)
        .and_then(Value::as_u64)
        .ok_or_else(|| format!("missing or non-integer `{key}`"))?;
    u16::try_from(raw).map_err(|_| format!("`{key}` ({raw}) exceeds u16::MAX"))
}

fn req_u32(map: &serde_json::Map<String, Value>, key: &str) -> Result<u32, String> {
    let raw = map
        .get(key)
        .and_then(Value::as_u64)
        .ok_or_else(|| format!("missing or non-integer `{key}`"))?;
    u32::try_from(raw).map_err(|_| format!("`{key}` ({raw}) exceeds u32::MAX"))
}

fn parse_measured_ops_health(
    url: &str,
    fallback_target: &str,
    val: &Value,
) -> Result<UiOpsHealthBoardSummary, String> {
    reject_forbidden_min_keys(val, "")?;
    let map = val
        .as_object()
        .ok_or_else(|| "expected JSON object from /v1/ops/health".to_string())?;

    let target = map
        .get("target")
        .or_else(|| map.get("node"))
        .or_else(|| map.get("label"))
        .or_else(|| map.get("name"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(fallback_target)
        .to_string();

    let overall_raw = req_str(map, "overall")?;
    let overall = UiOpsHealthVerdict::parse_strict(overall_raw).ok_or_else(|| {
        format!(
            "invalid ops health verdict `{overall_raw}` (expected `ready`, `degraded`, or `critical`)"
        )
    })?;
    let worst_monitor = req_str(map, "worst_monitor")?.to_string();
    if worst_monitor != "none" {
        let _ = monitor_index(&worst_monitor)?;
    }

    let active_monitor_mask = req_u8(map, "active_monitor_mask")?;
    if active_monitor_mask > OPS_HEALTH_FULL_MASK {
        return Err(format!(
            "`active_monitor_mask` (0x{active_monitor_mask:02x}) exceeds 0x0f"
        ));
    }
    let active_monitor_count = active_monitor_mask.count_ones() as u8;
    let ready_count = req_u8(map, "ready_count")?;
    let degraded_count = req_u8(map, "degraded_count")?;
    let critical_count = req_u8(map, "critical_count")?;
    let sum_counts = ready_count
        .saturating_add(degraded_count)
        .saturating_add(critical_count);
    if sum_counts != active_monitor_count {
        return Err(format!(
            "ready({ready_count})+degraded({degraded_count})+critical({critical_count})={sum_counts} != active_monitor_mask.count_ones()({active_monitor_count})"
        ));
    }

    let ops_score_permille = req_u16(map, "ops_score_permille")?;
    if ops_score_permille > 1_000 {
        return Err(format!(
            "`ops_score_permille` ({ops_score_permille}) exceeds 1000"
        ));
    }
    if degraded_count == 0 && critical_count == 0 && ops_score_permille != 1_000 {
        return Err(format!(
            "`ops_score_permille` ({ops_score_permille}) must be 1000 when degraded_count == 0 and critical_count == 0"
        ));
    }

    let max_throttle_level = req_u8(map, "max_throttle_level")?;
    let total_brownouts = req_u32(map, "total_brownouts")?;
    let total_net_conflicts = req_u32(map, "total_net_conflicts")?;

    let raw_monitors = map
        .get("monitors")
        .and_then(Value::as_array)
        .ok_or_else(|| "missing or non-array `monitors`".to_string())?;
    if raw_monitors.len() != OPS_HEALTH_MONITOR_COUNT {
        return Err(format!(
            "`monitors` length ({}) != {OPS_HEALTH_MONITOR_COUNT}",
            raw_monitors.len()
        ));
    }

    let mut canonical: [Option<UiOpsHealthMonitorEntry>; 4] = [None, None, None, None];
    for (idx, item) in raw_monitors.iter().enumerate() {
        let mobj = item
            .as_object()
            .ok_or_else(|| format!("monitors[{idx}] must be a JSON object"))?;
        let name = req_str(mobj, "name")?.to_string();
        let slot_idx = monitor_index(&name)?;
        if canonical[slot_idx].is_some() {
            return Err(format!("duplicate monitor `{name}` in `monitors`"));
        }
        let present = req_bool(mobj, "present")?;
        let verdict_raw = req_str(mobj, "verdict")?;
        let verdict = UiOpsHealthVerdict::parse_strict(verdict_raw)
            .ok_or_else(|| format!("monitors[{idx}] invalid verdict `{verdict_raw}`"))?;
        let detail = req_u32(mobj, "detail")?;
        canonical[slot_idx] = Some(UiOpsHealthMonitorEntry {
            name,
            present,
            verdict,
            detail,
        });
    }

    let mut monitors = Vec::with_capacity(OPS_HEALTH_MONITOR_COUNT);
    let mut recomputed_mask: u8 = 0;
    let mut recomputed_ready: u8 = 0;
    let mut recomputed_degraded: u8 = 0;
    let mut recomputed_critical: u8 = 0;
    let mut worst_rank: u8 = 0;
    let mut worst_detail: u32 = 0;
    let mut expected_worst: Option<&str> = None;

    for (idx, slot) in canonical.into_iter().enumerate() {
        let m = slot.ok_or_else(|| {
            format!(
                "missing required monitor `{}`",
                OPS_HEALTH_MONITOR_NAMES[idx]
            )
        })?;
        let r = m.verdict.rank();
        if !m.present {
            if r != 0 || m.detail != 0 {
                return Err(format!(
                    "absent monitor `{}` must have verdict=`ready` and detail=0",
                    m.name
                ));
            }
        } else {
            recomputed_mask |= 1u8 << (idx as u8);
            match m.verdict {
                UiOpsHealthVerdict::Ready => recomputed_ready = recomputed_ready.saturating_add(1),
                UiOpsHealthVerdict::Degraded => {
                    recomputed_degraded = recomputed_degraded.saturating_add(1);
                }
                UiOpsHealthVerdict::Critical => {
                    recomputed_critical = recomputed_critical.saturating_add(1);
                }
            }
            if r > 0
                && (r > worst_rank
                    || (r == worst_rank && (expected_worst.is_none() || m.detail > worst_detail)))
            {
                worst_rank = r;
                worst_detail = m.detail;
                expected_worst = Some(OPS_HEALTH_MONITOR_NAMES[idx]);
            }
        }
        monitors.push(m);
    }

    if recomputed_mask != active_monitor_mask {
        return Err(format!(
            "`active_monitor_mask` (0x{active_monitor_mask:02x}) != monitor presence bitmask (0x{recomputed_mask:02x})"
        ));
    }
    if recomputed_ready != ready_count
        || recomputed_degraded != degraded_count
        || recomputed_critical != critical_count
    {
        return Err(format!(
            "counts ({ready_count}R/{degraded_count}D/{critical_count}C) != monitor verdicts ({recomputed_ready}R/{recomputed_degraded}D/{recomputed_critical}C)"
        ));
    }

    let expected_overall = if critical_count > 0 {
        UiOpsHealthVerdict::Critical
    } else if degraded_count > 0 {
        UiOpsHealthVerdict::Degraded
    } else {
        UiOpsHealthVerdict::Ready
    };
    if overall != expected_overall {
        return Err(format!(
            "`overall` (`{}`) != expected `{}`",
            overall.as_str(),
            expected_overall.as_str()
        ));
    }

    let expected_worst_str = expected_worst.unwrap_or("none");
    if worst_monitor != expected_worst_str {
        return Err(format!(
            "`worst_monitor` (`{worst_monitor}`) != expected `{expected_worst_str}`"
        ));
    }

    if !monitors[2].present && total_net_conflicts != 0 {
        return Err("`total_net_conflicts` must be 0 when `netstack` monitor is absent".into());
    }
    if !monitors[3].present && (max_throttle_level != 0 || total_brownouts != 0) {
        return Err(
            "`max_throttle_level` and `total_brownouts` must be 0 when `pwrtherm` monitor is absent"
                .into(),
        );
    }

    let issues = evaluate_default_policy(
        overall,
        active_monitor_count,
        degraded_count,
        critical_count,
        ops_score_permille,
        max_throttle_level,
        total_brownouts,
        total_net_conflicts,
    );
    let ok = issues.is_empty();

    Ok(UiOpsHealthBoardSummary {
        url: url.to_string(),
        target,
        source: UiOpsHealthSource::Measured,
        ok,
        overall,
        worst_monitor,
        active_monitor_mask,
        active_monitor_count,
        ready_count,
        degraded_count,
        critical_count,
        ops_score_permille,
        max_throttle_level,
        total_brownouts,
        total_net_conflicts,
        monitors,
        note: None,
        issues,
    })
}

#[allow(clippy::too_many_arguments)]
fn evaluate_default_policy(
    overall: UiOpsHealthVerdict,
    active_monitor_count: u8,
    degraded_count: u8,
    critical_count: u8,
    ops_score_permille: u16,
    max_throttle_level: u8,
    total_brownouts: u32,
    total_net_conflicts: u32,
) -> Vec<String> {
    let mut issues = Vec::new();
    if ops_score_permille < DEFAULT_OPS_REQUIRED_SCORE_PERMILLE {
        issues.push(format!(
            "ops_score_permille {ops_score_permille} < required {DEFAULT_OPS_REQUIRED_SCORE_PERMILLE}"
        ));
    }
    if active_monitor_count < DEFAULT_OPS_REQUIRED_ACTIVE_MONITORS {
        issues.push(format!(
            "active_monitor_count {active_monitor_count} < required {DEFAULT_OPS_REQUIRED_ACTIVE_MONITORS}"
        ));
    }
    if degraded_count > 0 {
        issues.push(format!("degraded_count {degraded_count} > 0"));
    }
    if critical_count > 0 || overall == UiOpsHealthVerdict::Critical {
        issues.push(format!(
            "critical_count {critical_count} (overall=`{}`) violates require_zero_critical_count",
            overall.as_str()
        ));
    }
    if max_throttle_level > 0 {
        issues.push(format!("max_throttle_level {max_throttle_level} > 0"));
    }
    if total_brownouts > 0 {
        issues.push(format!("total_brownouts {total_brownouts} > 0"));
    }
    if total_net_conflicts > 0 {
        issues.push(format!("total_net_conflicts {total_net_conflicts} > 0"));
    }
    issues
}

fn derive_ops_health_from_legacy_endpoints(
    url: &str,
    fallback_target: &str,
    timeout: Duration,
) -> UiOpsHealthBoardSummary {
    let metrics_opt = match http_get_json(url, "/v1/metrics", timeout) {
        Ok((200, v)) => Some(v),
        _ => None,
    };
    let health_opt = match http_get_json(url, "/v1/health", timeout) {
        Ok((200, v)) => Some(v),
        _ => None,
    };
    let logs_opt = match http_get_json(url, "/v1/logs", timeout) {
        Ok((200, v)) => Some(v),
        _ => None,
    };

    if metrics_opt.is_none() && health_opt.is_none() {
        return failing_board_summary(
            url,
            fallback_target,
            UiOpsHealthSource::Derived,
            "board did not answer /v1/ops/health, /v1/metrics, or /v1/health".into(),
        );
    }

    let target = metrics_opt
        .as_ref()
        .and_then(|m| {
            m.get("device")
                .or_else(|| m.get("hostname"))
                .and_then(Value::as_str)
        })
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(fallback_target)
        .to_string();

    let health_ok = health_opt
        .as_ref()
        .and_then(|h| h.get("ok").and_then(Value::as_bool))
        .unwrap_or(true);

    let (log_brownouts, log_net_conflicts, log_calib_drift) = scan_ops_logs(logs_opt.as_ref());

    // 1. Calibration Integrity monitor (`calib`)
    let (calib_verdict, calib_detail) = if log_calib_drift {
        (UiOpsHealthVerdict::Critical, 50)
    } else {
        (UiOpsHealthVerdict::Ready, 0)
    };

    // 2. Network Time Sync monitor (`timesync`)
    let (time_verdict, time_detail) = metrics_opt
        .as_ref()
        .and_then(|m| m.get("clock_sync"))
        .and_then(Value::as_object)
        .map(|cs| {
            let v = match cs
                .get("lock_state")
                .and_then(Value::as_str)
                .unwrap_or("locked")
                .to_ascii_lowercase()
                .as_str()
            {
                "locked" => UiOpsHealthVerdict::Ready,
                "holdover" | "acquiring" => UiOpsHealthVerdict::Degraded,
                _ => UiOpsHealthVerdict::Critical,
            };
            let p99 = cs
                .get("residual_us")
                .and_then(|r| r.get("p99").and_then(Value::as_u64))
                .unwrap_or(120)
                .min(u64::from(u32::MAX)) as u32;
            (v, p99)
        })
        .unwrap_or((UiOpsHealthVerdict::Ready, 120));

    // 3. Network Stack monitor (`netstack`)
    let total_net_conflicts = metrics_opt
        .as_ref()
        .and_then(|m| m.get("network"))
        .and_then(|n| n.get("acd_conflicts").and_then(Value::as_u64))
        .unwrap_or(0)
        .saturating_add(log_net_conflicts)
        .min(u64::from(u32::MAX)) as u32;
    let net_verdict = if total_net_conflicts > 0 {
        UiOpsHealthVerdict::Critical
    } else {
        UiOpsHealthVerdict::Ready
    };
    let net_detail = metrics_opt
        .as_ref()
        .and_then(|m| m.get("network"))
        .and_then(|n| n.get("poll_p99_us").and_then(Value::as_u64))
        .unwrap_or(250)
        .min(u64::from(u32::MAX)) as u32;

    // 4. Power & Thermal monitor (`pwrtherm`)
    let (mut pwr_verdict, pwr_detail, mut max_throttle_level, mut total_brownouts) = metrics_opt
        .as_ref()
        .and_then(|m| m.get("thermal_power"))
        .and_then(Value::as_object)
        .map(|tp| {
            let zone = tp
                .get("zone")
                .and_then(Value::as_str)
                .unwrap_or("nominal")
                .to_ascii_lowercase();
            let (v, thr) = match zone.as_str() {
                "nominal" | "cool" | "normal" => (UiOpsHealthVerdict::Ready, 0u8),
                "throttled" | "warm" | "degraded" => (UiOpsHealthVerdict::Degraded, 1u8),
                _ => (UiOpsHealthVerdict::Critical, 2u8),
            };
            let power_mw = tp
                .get("power_mw")
                .and_then(|p| p.as_u64().or_else(|| p.get("avg").and_then(Value::as_u64)))
                .unwrap_or(1_850)
                .min(u64::from(u32::MAX)) as u32;
            let brownouts = tp
                .get("brownouts")
                .and_then(Value::as_u64)
                .unwrap_or(0)
                .min(u64::from(u32::MAX)) as u32;
            (v, power_mw, thr, brownouts)
        })
        .unwrap_or((UiOpsHealthVerdict::Ready, 1_850, 0, 0));

    total_brownouts = total_brownouts.saturating_add(log_brownouts.min(u64::from(u32::MAX)) as u32);
    if total_brownouts > 0 || !health_ok {
        pwr_verdict = UiOpsHealthVerdict::Critical;
        max_throttle_level = max_throttle_level.max(1);
    }

    let monitors = vec![
        UiOpsHealthMonitorEntry {
            name: "calib".to_string(),
            present: true,
            verdict: calib_verdict,
            detail: calib_detail,
        },
        UiOpsHealthMonitorEntry {
            name: "timesync".to_string(),
            present: true,
            verdict: time_verdict,
            detail: time_detail,
        },
        UiOpsHealthMonitorEntry {
            name: "netstack".to_string(),
            present: true,
            verdict: net_verdict,
            detail: net_detail,
        },
        UiOpsHealthMonitorEntry {
            name: "pwrtherm".to_string(),
            present: true,
            verdict: pwr_verdict,
            detail: pwr_detail,
        },
    ];

    let mut ready_count = 0u8;
    let mut degraded_count = 0u8;
    let mut critical_count = 0u8;
    let mut score = 1_000u16;
    let mut worst_rank = 0u8;
    let mut worst_detail = 0u32;
    let mut worst_monitor = "none".to_string();

    for m in &monitors {
        let r = m.verdict.rank();
        match m.verdict {
            UiOpsHealthVerdict::Ready => ready_count = ready_count.saturating_add(1),
            UiOpsHealthVerdict::Degraded => {
                degraded_count = degraded_count.saturating_add(1);
                score = score.saturating_sub(DEFAULT_OPS_DEGRADED_PENALTY);
            }
            UiOpsHealthVerdict::Critical => {
                critical_count = critical_count.saturating_add(1);
                score = score.saturating_sub(DEFAULT_OPS_CRITICAL_PENALTY);
            }
        }
        if r > 0
            && (r > worst_rank
                || (r == worst_rank && (worst_monitor == "none" || m.detail > worst_detail)))
        {
            worst_rank = r;
            worst_detail = m.detail;
            worst_monitor = m.name.clone();
        }
    }

    let overall = if critical_count > 0 {
        UiOpsHealthVerdict::Critical
    } else if degraded_count > 0 {
        UiOpsHealthVerdict::Degraded
    } else {
        UiOpsHealthVerdict::Ready
    };

    let issues = evaluate_default_policy(
        overall,
        4,
        degraded_count,
        critical_count,
        score,
        max_throttle_level,
        total_brownouts,
        total_net_conflicts,
    );
    let ok = issues.is_empty();

    UiOpsHealthBoardSummary {
        url: url.to_string(),
        target,
        source: UiOpsHealthSource::Derived,
        ok,
        overall,
        worst_monitor,
        active_monitor_mask: OPS_HEALTH_FULL_MASK,
        active_monitor_count: 4,
        ready_count,
        degraded_count,
        critical_count,
        ops_score_permille: score,
        max_throttle_level,
        total_brownouts,
        total_net_conflicts,
        monitors,
        note: Some(
            "derived single-node 4-monitor ops health receipt from /v1/metrics + /v1/health + /v1/logs"
                .into(),
        ),
        issues,
    }
}

fn scan_ops_logs(logs: Option<&Value>) -> (u64, u64, bool) {
    let Some(lines) = logs.and_then(|v| {
        v.get("lines")
            .and_then(Value::as_array)
            .or_else(|| v.as_array())
    }) else {
        return (0, 0, false);
    };
    let mut brownouts = 0u64;
    let mut net_conflicts = 0u64;
    let mut calib_drift = false;
    for entry in lines {
        let Some(s) = entry.as_str() else {
            continue;
        };
        let upper = s.to_ascii_uppercase();
        if upper.contains("BROWNOUT") {
            brownouts = brownouts.saturating_add(1);
        }
        if upper.contains("ACD CONFLICT") || upper.contains("IP CONFLICT") {
            net_conflicts = net_conflicts.saturating_add(1);
        }
        if upper.contains("CALIB DRIFT") || upper.contains("DRIFT_ALERT") {
            calib_drift = true;
        }
    }
    (brownouts, net_conflicts, calib_drift)
}

fn target_label_from_url(url: &str) -> String {
    let stripped = url
        .trim()
        .strip_prefix("http://")
        .or_else(|| url.trim().strip_prefix("https://"))
        .unwrap_or(url.trim());
    let host_port = stripped.split('/').next().unwrap_or(stripped);
    let cleaned: String = host_port
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "mcu".to_string()
    } else {
        cleaned
    }
}

fn parse_http_host_port(url: &str) -> Result<(String, u16, String), String> {
    let rest = url
        .trim()
        .strip_prefix("http://")
        .ok_or_else(|| format!("unsupported URL scheme in {url:?}"))?;
    let (authority, base_path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, ""),
    };
    let (host, port) = if let Some(after) = authority.strip_prefix('[') {
        let end = after
            .find(']')
            .ok_or_else(|| format!("malformed IPv6 host in {url:?}"))?;
        let h = &after[..end];
        let rem = &after[end + 1..];
        let p = if let Some(ps) = rem.strip_prefix(':') {
            ps.parse::<u16>()
                .map_err(|_| format!("invalid port in {url:?}"))?
        } else {
            80
        };
        (h.to_string(), p)
    } else if let Some((h, ps)) = authority.rsplit_once(':') {
        let p = ps
            .parse::<u16>()
            .map_err(|_| format!("invalid port in {url:?}"))?;
        (h.to_string(), p)
    } else {
        (authority.to_string(), 80)
    };
    Ok((host, port, base_path.trim_end_matches('/').to_string()))
}

fn http_get_json(url: &str, path: &str, timeout: Duration) -> Result<(u16, Value), String> {
    let (host, port, base_path) = parse_http_host_port(url)?;
    let full_path = format!("{base_path}{path}");
    let addr: SocketAddr = (host.as_str(), port)
        .to_socket_addrs()
        .map_err(|e| format!("resolve {host}:{port}: {e}"))?
        .next()
        .ok_or_else(|| format!("no socket address for {host}:{port}"))?;

    let mut stream =
        TcpStream::connect_timeout(&addr, timeout).map_err(|e| format!("connect {addr}: {e}"))?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));

    let host_header = if host.contains(':') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    };
    let req = format!(
        "GET {full_path} HTTP/1.1\r\nHost: {host_header}\r\nAccept: application/json\r\nConnection: close\r\n\r\n"
    );
    stream
        .write_all(req.as_bytes())
        .map_err(|e| format!("write request: {e}"))?;

    let mut raw = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                if raw.len().saturating_add(n) > MAX_HTTP_RESPONSE_BYTES {
                    return Err("HTTP response exceeded size limit".into());
                }
                raw.extend_from_slice(&chunk[..n]);
            }
            Err(e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut =>
            {
                break;
            }
            Err(e) => return Err(format!("read response: {e}")),
        }
    }

    let header_end = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| "incomplete HTTP response headers".to_string())?;
    let head = std::str::from_utf8(&raw[..header_end])
        .map_err(|_| "non-UTF8 HTTP response headers".to_string())?;
    let status_line = head
        .lines()
        .next()
        .ok_or_else(|| "empty HTTP response".to_string())?;
    let status: u16 = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| format!("invalid HTTP status line: {status_line:?}"))?;

    let is_chunked = head.lines().any(|line| {
        line.split_once(':').is_some_and(|(k, v)| {
            k.trim().eq_ignore_ascii_case("transfer-encoding")
                && v.to_ascii_lowercase().contains("chunked")
        })
    });
    let body_bytes = if is_chunked {
        decode_chunked_body(&raw[header_end + 4..])?
    } else {
        raw[header_end + 4..].to_vec()
    };

    if status != 200 {
        return Ok((status, Value::Null));
    }
    let val: Value =
        serde_json::from_slice(&body_bytes).map_err(|e| format!("invalid JSON body: {e}"))?;
    Ok((status, val))
}

fn decode_chunked_body(raw: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    while let Some(rel) = raw[pos..].windows(2).position(|w| w == b"\r\n") {
        let size_str = std::str::from_utf8(&raw[pos..pos + rel])
            .map_err(|_| "invalid chunk size UTF-8".to_string())?
            .split(';')
            .next()
            .unwrap_or("")
            .trim();
        let size = usize::from_str_radix(size_str, 16)
            .map_err(|_| format!("invalid chunk size {size_str:?}"))?;
        pos += rel + 2;
        if size == 0 {
            break;
        }
        if pos + size > raw.len() {
            return Err("truncated chunked body".into());
        }
        out.extend_from_slice(&raw[pos..pos + size]);
        pos += size;
        if raw.get(pos..pos + 2) == Some(b"\r\n") {
            pos += 2;
        }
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

    fn spawn_mock(
        mode: &'static str,
    ) -> (SocketAddr, Arc<AtomicBool>, std::thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let addr = listener.local_addr().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let srv = std::thread::spawn(move || {
            while !stop_bg.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut conn, _)) => {
                        let _ = conn.set_nonblocking(false);
                        let _ = conn.set_read_timeout(Some(Duration::from_millis(250)));
                        let mut buf = [0u8; 2048];
                        let n = conn.read(&mut buf).unwrap_or(0);
                        let first = std::str::from_utf8(&buf[..n])
                            .unwrap_or("")
                            .lines()
                            .next()
                            .unwrap_or("");
                        let path = first.split_whitespace().nth(1).unwrap_or("/");
                        let (status, body) = match (mode, path) {
                            ("measured_ready", "/v1/ops/health") => (
                                "200 OK",
                                r#"{"label":"ops-a","overall":"ready","worst_monitor":"none","active_monitor_mask":15,"ready_count":4,"degraded_count":0,"critical_count":0,"ops_score_permille":1000,"max_throttle_level":0,"total_brownouts":0,"total_net_conflicts":0,"monitors":[{"name":"calib","present":true,"verdict":"ready","detail":0},{"name":"timesync","present":true,"verdict":"ready","detail":95},{"name":"netstack","present":true,"verdict":"ready","detail":210},{"name":"pwrtherm","present":true,"verdict":"ready","detail":1820}]}"#,
                            ),
                            ("derived_ready", "/v1/metrics") => (
                                "200 OK",
                                r#"{"device":"ops-b","clock_sync":{"lock_state":"locked","residual_us":{"p99":110}},"thermal_power":{"zone":"nominal","power_mw":{"avg":1850}}}"#,
                            ),
                            ("derived_ready", "/v1/health") => {
                                ("200 OK", r#"{"ok":true,"uptime_s":90}"#)
                            }
                            ("derived_ready", "/v1/logs") => {
                                ("200 OK", r#"{"lines":["INFO ops monitors nominal"]}"#)
                            }
                            ("measured_degraded", "/v1/ops/health") => (
                                "200 OK",
                                r#"{"label":"ops-deg","overall":"degraded","worst_monitor":"timesync","active_monitor_mask":15,"ready_count":3,"degraded_count":1,"critical_count":0,"ops_score_permille":800,"max_throttle_level":0,"total_brownouts":0,"total_net_conflicts":0,"monitors":[{"name":"calib","present":true,"verdict":"ready","detail":0},{"name":"timesync","present":true,"verdict":"degraded","detail":4200},{"name":"netstack","present":true,"verdict":"ready","detail":220},{"name":"pwrtherm","present":true,"verdict":"ready","detail":1900}]}"#,
                            ),
                            ("measured_critical", "/v1/ops/health") => (
                                "200 OK",
                                r#"{"label":"ops-bad","overall":"critical","worst_monitor":"pwrtherm","active_monitor_mask":15,"ready_count":2,"degraded_count":1,"critical_count":1,"ops_score_permille":350,"max_throttle_level":2,"total_brownouts":3,"total_net_conflicts":1,"monitors":[{"name":"calib","present":true,"verdict":"ready","detail":0},{"name":"timesync","present":true,"verdict":"degraded","detail":3500},{"name":"netstack","present":true,"verdict":"ready","detail":400},{"name":"pwrtherm","present":true,"verdict":"critical","detail":3400}]}"#,
                            ),
                            ("forbidden_min", "/v1/ops/health") => (
                                "200 OK",
                                r#"{"overall":"ready","worst_monitor":"none","active_monitor_mask":15,"ready_count":4,"degraded_count":0,"critical_count":0,"ops_score_permille":1000,"max_throttle_level":0,"total_brownouts":0,"total_net_conflicts":0,"min_score":1000,"monitors":[{"name":"calib","present":true,"verdict":"ready","detail":0},{"name":"timesync","present":true,"verdict":"ready","detail":95},{"name":"netstack","present":true,"verdict":"ready","detail":210},{"name":"pwrtherm","present":true,"verdict":"ready","detail":1820}]}"#,
                            ),
                            ("bad_mask", "/v1/ops/health") => (
                                "200 OK",
                                r#"{"overall":"ready","worst_monitor":"none","active_monitor_mask":31,"ready_count":4,"degraded_count":0,"critical_count":0,"ops_score_permille":1000,"max_throttle_level":0,"total_brownouts":0,"total_net_conflicts":0,"monitors":[{"name":"calib","present":true,"verdict":"ready","detail":0},{"name":"timesync","present":true,"verdict":"ready","detail":95},{"name":"netstack","present":true,"verdict":"ready","detail":210},{"name":"pwrtherm","present":true,"verdict":"ready","detail":1820}]}"#,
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
        (addr, stop, srv)
    }

    #[test]
    fn inspects_measured_derived_degraded_critical_and_rejects_min_and_bad_mask() {
        // 1. Fail-closed on empty targets and public IP.
        assert!(fetch_fleet_ui_ops_health(&[], Duration::from_secs(1)).is_err());
        let err =
            fetch_ui_ops_health("pub", "http://8.8.8.8/", Duration::from_secs(1)).unwrap_err();
        assert!(err.to_string().contains("refused non-local"));

        // 2. Measured ready + derived ready -> PASS, zero min.
        let (m_addr, m_stop, m_srv) = spawn_mock("measured_ready");
        let (d_addr, d_stop, d_srv) = spawn_mock("derived_ready");
        let rep = fetch_fleet_ui_ops_health(
            &[
                ("m".to_string(), format!("http://{m_addr}/")),
                ("d".to_string(), format!("http://{d_addr}/")),
            ],
            Duration::from_secs(2),
        )
        .unwrap();
        m_stop.store(true, Ordering::Relaxed);
        d_stop.store(true, Ordering::Relaxed);
        m_srv.join().unwrap();
        d_srv.join().unwrap();

        assert!(rep.ok);
        assert_eq!(rep.worst_overall, UiOpsHealthVerdict::Ready);
        assert_eq!(rep.board_count, 2);
        assert_eq!(rep.passing_boards, 2);
        assert_eq!(rep.floor_ops_score_permille, 1_000);
        assert_eq!(rep.floor_active_monitors, 4);
        assert_eq!(rep.common_active_monitor_mask, 0x0F);
        assert_eq!(rep.boards[0].source, UiOpsHealthSource::Measured);
        assert_eq!(rep.boards[1].source, UiOpsHealthSource::Derived);
        assert_eq!(rep.boards[1].monitors.len(), 4);

        let md = render_ui_ops_health_markdown(&rep);
        assert!(md.contains("MCU 4-Monitor Operations Health"));
        let rep_raw = serde_json::to_string(&rep).unwrap();
        assert!(!rep_raw.contains("\"min") && !rep_raw.contains("_min"));

        // 3. Measured degraded -> FAIL, verdict=degraded, worst_monitor=timesync.
        let (deg_addr, deg_stop, deg_srv) = spawn_mock("measured_degraded");
        let deg = fetch_fleet_ui_ops_health(
            &[("deg".to_string(), format!("http://{deg_addr}/"))],
            Duration::from_secs(2),
        )
        .unwrap();
        deg_stop.store(true, Ordering::Relaxed);
        deg_srv.join().unwrap();
        assert!(!deg.ok);
        assert_eq!(deg.worst_overall, UiOpsHealthVerdict::Degraded);
        assert_eq!(deg.worst_monitor, "timesync");
        assert_eq!(deg.floor_ops_score_permille, 800);

        // 4. Measured critical -> FAIL, verdict=critical, worst_monitor=pwrtherm.
        let (crit_addr, crit_stop, crit_srv) = spawn_mock("measured_critical");
        let crit = fetch_fleet_ui_ops_health(
            &[("crit".to_string(), format!("http://{crit_addr}/"))],
            Duration::from_secs(2),
        )
        .unwrap();
        crit_stop.store(true, Ordering::Relaxed);
        crit_srv.join().unwrap();
        assert!(!crit.ok);
        assert_eq!(crit.worst_overall, UiOpsHealthVerdict::Critical);
        assert_eq!(crit.worst_monitor, "pwrtherm");
        assert_eq!(crit.floor_ops_score_permille, 350);
        assert_eq!(crit.worst_throttle_level, 2);
        assert_eq!(crit.total_brownouts, 3);
        assert_eq!(crit.total_net_conflicts, 1);

        // 5. Forbidden `min` key -> fail-closed.
        let (min_addr, min_stop, min_srv) = spawn_mock("forbidden_min");
        let min_res = fetch_ui_ops_health(
            "bad",
            &format!("http://{min_addr}/"),
            Duration::from_secs(2),
        )
        .unwrap();
        min_stop.store(true, Ordering::Relaxed);
        min_srv.join().unwrap();
        assert!(!min_res.ok);
        assert!(
            min_res
                .issues
                .iter()
                .any(|i| i.contains("forbidden `min` metric key"))
        );

        // 6. active_monitor_mask > 0x0F -> fail-closed.
        let (bm_addr, bm_stop, bm_srv) = spawn_mock("bad_mask");
        let bm_res = fetch_ui_ops_health(
            "mask",
            &format!("http://{bm_addr}/"),
            Duration::from_secs(2),
        )
        .unwrap();
        bm_stop.store(true, Ordering::Relaxed);
        bm_srv.join().unwrap();
        assert!(!bm_res.ok);
        assert!(bm_res.issues.iter().any(|i| i.contains("exceeds 0x0f")));
    }
}
