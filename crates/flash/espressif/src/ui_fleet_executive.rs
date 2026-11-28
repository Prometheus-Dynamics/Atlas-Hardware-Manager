//! Live MCU Multi-Node Fleet Executive Rollup probe & Gaia gate exporter
//! (`atlas.esp-ui-fleet-executive` v1).
//!
//! Aligned directly with Daedalus `McuFleetExecutiveRollup` /
//! `write_fleet_executive_rollup_json` (`/v1/fleet/executive`, 48-byte `"DEX1"` Castagnoli
//! CRC-32C executive beacons) and Gaia `gaia.report.mcu-fleet-executive-gate` (46/46):
//! - Probes `GET /v1/fleet/executive` verbatim (`source = "measured"`), fail-closed on
//!   forbidden `min` / `min_*` / `*_min` keys, non-monotonic latency quantiles, or broken
//!   fleet/node count/score/latency/fault/verdict/`worst_node_id` parity.
//! - When `/v1/fleet/executive` is absent (404 or non-200), derives an honest single-node
//!   fleet executive rollup (`source = "derived"`) from `GET /v1/metrics`, `GET /v1/health`,
//!   and `GET /v1/logs`, preserving all Gaia parity invariants and monotonic
//!   `AVG / P50 / P90 / P99 / MAX` + `lifetime_max` latency stats (strictly omitting `min`).

use std::collections::BTreeSet;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::EspError;
use crate::tunnel::validate_direct_device_http_url;

/// Schema identifier of [`UiFleetExecutiveReport`].
pub const UI_FLEET_EXECUTIVE_FORMAT: &str = "atlas.esp-ui-fleet-executive";
/// Schema version of [`UiFleetExecutiveReport`].
pub const UI_FLEET_EXECUTIVE_VERSION: u32 = 1;
/// Default per-request HTTP timeout in milliseconds for `esp ui-fleet-executive`.
pub const DEFAULT_UI_FLEET_EXECUTIVE_TIMEOUT_MS: u64 = 2_000;
/// Default stale timeout in milliseconds matching Daedalus `DEFAULT_FLEET_EXEC_STALE_MS`.
pub const DEFAULT_FLEET_EXECUTIVE_STALE_TIMEOUT_MS: u64 = 5_000;
/// Default Gaia policy floor for ready nodes.
pub const DEFAULT_FLEET_EXECUTIVE_REQUIRED_READY_NODES: u16 = 1;
/// Default Gaia policy floor for `fleet_score_permille` (`0..=1000`).
pub const DEFAULT_FLEET_EXECUTIVE_REQUIRED_SCORE_PERMILLE: u16 = 850;
/// Default Gaia policy ceiling for `worst_latency_us` (20 ms).
pub const DEFAULT_FLEET_EXECUTIVE_MAX_WORST_LATENCY_US: u64 = 20_000;

const VALID_DOMAINS: [&str; 5] = ["none", "vision", "media", "runtime", "platform"];
const MAX_HTTP_RESPONSE_BYTES: usize = 256 * 1024;

/// Provenance of a board's fleet executive rollup.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiFleetExecutiveSource {
    /// Verbatim from the board's `GET /v1/fleet/executive` endpoint.
    Measured,
    /// Single-node rollup derived honestly from `/v1/metrics`, `/v1/health`, and `/v1/logs`.
    Derived,
}

impl UiFleetExecutiveSource {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Measured => "measured",
            Self::Derived => "derived",
        }
    }
}

/// Non-latching fleet or node executive readiness verdict.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiFleetExecutiveVerdict {
    #[default]
    Ready,
    Degraded,
    Blocked,
}

impl UiFleetExecutiveVerdict {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::Degraded => "degraded",
            Self::Blocked => "blocked",
        }
    }

    #[must_use]
    pub fn parse_strict(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "ready" => Some(Self::Ready),
            "degraded" => Some(Self::Degraded),
            "blocked" => Some(Self::Blocked),
            _ => None,
        }
    }

    #[must_use]
    pub const fn rank(self) -> u8 {
        match self {
            Self::Ready => 0,
            Self::Degraded => 1,
            Self::Blocked => 2,
        }
    }

    #[must_use]
    pub const fn worse(self, other: Self) -> Self {
        match (self, other) {
            (Self::Blocked, _) | (_, Self::Blocked) => Self::Blocked,
            (Self::Degraded, _) | (_, Self::Degraded) => Self::Degraded,
            _ => Self::Ready,
        }
    }
}

/// Rolling `AVG / P50 / P90 / P99 / MAX` + `lifetime_max` latency stats (strictly omitting `min`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiFleetExecutiveLatencyDist {
    pub samples: u64,
    pub avg: u64,
    pub p50: u64,
    pub p90: u64,
    pub p99: u64,
    pub max: u64,
    pub lifetime_max: u64,
}

/// One validated fleet node entry inside `/v1/fleet/executive`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiFleetExecutiveNodeEntry {
    pub node_id: String,
    pub overall: UiFleetExecutiveVerdict,
    pub worst_domain: String,
    pub worst_sub: String,
    pub stale: bool,
    pub seq: u64,
    pub uptime_ms: u64,
    pub score_permille: u16,
    pub active_domain_mask: u8,
    pub worst_latency_us: u64,
    pub total_fault_events: u64,
    pub rx_count: u64,
}

/// Per-board evaluated fleet executive rollup summary.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiFleetExecutiveBoardSummary {
    pub url: String,
    pub target: String,
    pub source: UiFleetExecutiveSource,
    pub ok: bool,
    pub verdict: UiFleetExecutiveVerdict,
    pub worst_node_id: String,
    pub now_ms: u64,
    pub stale_timeout_ms: u64,
    pub active_nodes: u16,
    pub ready_nodes: u16,
    pub degraded_nodes: u16,
    pub blocked_nodes: u16,
    pub stale_nodes: u16,
    pub fleet_score_permille: u16,
    pub worst_latency_us: u64,
    pub total_fault_events: u64,
    pub ingested_beacons: u64,
    pub rejected_out_of_order: u64,
    pub rejected_bad_beacons: u64,
    pub rejected_table_full: u64,
    pub latency_us: UiFleetExecutiveLatencyDist,
    pub nodes: Vec<UiFleetExecutiveNodeEntry>,
    pub note: Option<String>,
    pub issues: Vec<String>,
}

/// Fleet-wide live executive rollup report (`atlas.esp-ui-fleet-executive` v1).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiFleetExecutiveReport {
    pub format: String,
    pub version: u32,
    pub ok: bool,
    pub board_count: usize,
    pub passing_boards: usize,
    pub failing_boards: usize,
    pub worst_verdict: UiFleetExecutiveVerdict,
    pub worst_node_id: String,
    pub floor_ready_nodes: u16,
    pub floor_fleet_score_permille: u16,
    pub total_active_nodes: u64,
    pub total_ready_nodes: u64,
    pub total_degraded_nodes: u64,
    pub total_blocked_nodes: u64,
    pub total_stale_nodes: u64,
    pub worst_degraded_nodes: u16,
    pub worst_blocked_nodes: u16,
    pub worst_stale_nodes: u16,
    pub worst_latency_us: u64,
    pub worst_window_max_us: u64,
    pub worst_lifetime_max_us: u64,
    pub worst_latency_dist: UiFleetExecutiveLatencyDist,
    pub total_fault_events: u64,
    pub total_ingested_beacons: u64,
    pub total_rejected_out_of_order: u64,
    pub total_rejected_bad_beacons: u64,
    pub total_rejected_table_full: u64,
    pub boards: Vec<UiFleetExecutiveBoardSummary>,
}

/// Fetches a fleet executive rollup for a single local/LAN Device UI URL with an explicit
/// fallback target label.
pub fn fetch_ui_fleet_executive(
    label: &str,
    url: &str,
    timeout: Duration,
) -> Result<UiFleetExecutiveBoardSummary, EspError> {
    let trimmed = url.trim().trim_end_matches('/').to_string();
    if trimmed.is_empty() {
        return Err(EspError::InvalidArg(
            "ui-fleet-executive requires a non-empty device URL".into(),
        ));
    }
    let valid = validate_direct_device_http_url(&trimmed)?;
    let fallback_target = if label.trim().is_empty() {
        target_label_from_url(&valid.normalized_url)
    } else {
        label.trim().to_string()
    };
    Ok(probe_board_fleet_executive(
        &valid.normalized_url,
        &fallback_target,
        timeout,
    ))
}

/// Fetches fleet executive rollups across a labeled list of local/LAN Device UI targets and rolls
/// them up into one [`UiFleetExecutiveReport`].
pub fn fetch_fleet_ui_fleet_executive(
    targets: &[(String, String)],
    timeout: Duration,
) -> Result<UiFleetExecutiveReport, EspError> {
    if targets.is_empty() {
        return Err(EspError::InvalidArg(
            "ui-fleet-executive requires at least one device URL".into(),
        ));
    }
    let mut validated: Vec<(String, String)> = Vec::with_capacity(targets.len());
    for (label, raw) in targets {
        let trimmed = raw.trim().trim_end_matches('/');
        if trimmed.is_empty() {
            return Err(EspError::InvalidArg(
                "ui-fleet-executive received an empty device URL".into(),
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
        boards.push(probe_board_fleet_executive(&url, &label, timeout));
    }
    Ok(summarize_fleet_executive_report(boards))
}

/// Summarizes a slice of per-board fleet executive summaries into a [`UiFleetExecutiveReport`].
#[must_use]
pub fn summarize_fleet_executive_report(
    boards: Vec<UiFleetExecutiveBoardSummary>,
) -> UiFleetExecutiveReport {
    let board_count = boards.len();
    let mut passing_boards = 0usize;
    let mut failing_boards = 0usize;
    let mut worst_verdict = UiFleetExecutiveVerdict::Ready;
    let mut worst_node_id = "none".to_string();
    let mut worst_rank: u8 = 0;
    let mut worst_score: u16 = u16::MAX;
    let mut floor_ready_nodes = u16::MAX;
    let mut floor_fleet_score_permille = 1_000u16;
    let mut total_active_nodes = 0u64;
    let mut total_ready_nodes = 0u64;
    let mut total_degraded_nodes = 0u64;
    let mut total_blocked_nodes = 0u64;
    let mut total_stale_nodes = 0u64;
    let mut worst_degraded_nodes = 0u16;
    let mut worst_blocked_nodes = 0u16;
    let mut worst_stale_nodes = 0u16;
    let mut worst_latency_us = 0u64;
    let mut worst_window_max_us = 0u64;
    let mut worst_lifetime_max_us = 0u64;
    let mut worst_latency_dist = UiFleetExecutiveLatencyDist::default();
    let mut total_fault_events = 0u64;
    let mut total_ingested_beacons = 0u64;
    let mut total_rejected_out_of_order = 0u64;
    let mut total_rejected_bad_beacons = 0u64;
    let mut total_rejected_table_full = 0u64;

    for b in &boards {
        if b.ok {
            passing_boards += 1;
        } else {
            failing_boards += 1;
        }
        worst_verdict = worst_verdict.worse(b.verdict);
        let b_rank = b.verdict.rank();
        if b_rank > 0
            && (b_rank > worst_rank
                || (b_rank == worst_rank && b.fleet_score_permille < worst_score))
        {
            worst_rank = b_rank;
            worst_score = b.fleet_score_permille;
            worst_node_id = if b.worst_node_id != "none" {
                b.worst_node_id.clone()
            } else {
                b.target.clone()
            };
        }
        floor_ready_nodes = floor_ready_nodes.min(b.ready_nodes);
        floor_fleet_score_permille = floor_fleet_score_permille.min(b.fleet_score_permille);
        total_active_nodes = total_active_nodes.saturating_add(u64::from(b.active_nodes));
        total_ready_nodes = total_ready_nodes.saturating_add(u64::from(b.ready_nodes));
        total_degraded_nodes = total_degraded_nodes.saturating_add(u64::from(b.degraded_nodes));
        total_blocked_nodes = total_blocked_nodes.saturating_add(u64::from(b.blocked_nodes));
        total_stale_nodes = total_stale_nodes.saturating_add(u64::from(b.stale_nodes));
        worst_degraded_nodes = worst_degraded_nodes.max(b.degraded_nodes);
        worst_blocked_nodes = worst_blocked_nodes.max(b.blocked_nodes);
        worst_stale_nodes = worst_stale_nodes.max(b.stale_nodes);
        worst_latency_us = worst_latency_us.max(b.worst_latency_us);
        worst_window_max_us = worst_window_max_us.max(b.latency_us.max);
        worst_lifetime_max_us = worst_lifetime_max_us.max(b.latency_us.lifetime_max);
        worst_latency_dist.samples = worst_latency_dist
            .samples
            .saturating_add(b.latency_us.samples);
        worst_latency_dist.avg = worst_latency_dist.avg.max(b.latency_us.avg);
        worst_latency_dist.p50 = worst_latency_dist.p50.max(b.latency_us.p50);
        worst_latency_dist.p90 = worst_latency_dist.p90.max(b.latency_us.p90);
        worst_latency_dist.p99 = worst_latency_dist.p99.max(b.latency_us.p99);
        worst_latency_dist.max = worst_latency_dist.max.max(b.latency_us.max);
        worst_latency_dist.lifetime_max = worst_latency_dist
            .lifetime_max
            .max(b.latency_us.lifetime_max);
        total_fault_events = total_fault_events.saturating_add(b.total_fault_events);
        total_ingested_beacons = total_ingested_beacons.saturating_add(b.ingested_beacons);
        total_rejected_out_of_order =
            total_rejected_out_of_order.saturating_add(b.rejected_out_of_order);
        total_rejected_bad_beacons =
            total_rejected_bad_beacons.saturating_add(b.rejected_bad_beacons);
        total_rejected_table_full = total_rejected_table_full.saturating_add(b.rejected_table_full);
    }

    if board_count == 0 {
        floor_ready_nodes = 0;
        floor_fleet_score_permille = 0;
    }

    let ok = board_count > 0 && failing_boards == 0;
    UiFleetExecutiveReport {
        format: UI_FLEET_EXECUTIVE_FORMAT.to_string(),
        version: UI_FLEET_EXECUTIVE_VERSION,
        ok,
        board_count,
        passing_boards,
        failing_boards,
        worst_verdict,
        worst_node_id,
        floor_ready_nodes,
        floor_fleet_score_permille,
        total_active_nodes,
        total_ready_nodes,
        total_degraded_nodes,
        total_blocked_nodes,
        total_stale_nodes,
        worst_degraded_nodes,
        worst_blocked_nodes,
        worst_stale_nodes,
        worst_latency_us,
        worst_window_max_us,
        worst_lifetime_max_us,
        worst_latency_dist,
        total_fault_events,
        total_ingested_beacons,
        total_rejected_out_of_order,
        total_rejected_bad_beacons,
        total_rejected_table_full,
        boards,
    }
}

/// Renders a human-readable Markdown report for [`UiFleetExecutiveReport`].
#[must_use]
pub fn render_ui_fleet_executive_markdown(report: &UiFleetExecutiveReport) -> String {
    let mut out = String::new();
    out.push_str("# MCU Fleet Executive Rollup (`atlas.esp-ui-fleet-executive`)\n\n");
    let status = if report.ok { "PASS" } else { "FAIL" };
    let score_pct = f64::from(report.floor_fleet_score_permille) / 10.0;
    let d = &report.worst_latency_dist;
    out.push_str(&format!(
        "- Overall: **{status}** (verdict `{}` · {}/{} boards passing)\n",
        report.worst_verdict.as_str(),
        report.passing_boards,
        report.board_count
    ));
    out.push_str(&format!(
        "- Fleet score floor: **{score_pct:.1}%** (`{}` permille) · Ready floor: **{}**\n",
        report.floor_fleet_score_permille, report.floor_ready_nodes
    ));
    out.push_str(&format!(
        "- Nodes: active **{}** (Ready {} / Degraded {} / Blocked {} / Stale {}) · Worst node: `{}`\n",
        report.total_active_nodes,
        report.total_ready_nodes,
        report.total_degraded_nodes,
        report.total_blocked_nodes,
        report.total_stale_nodes,
        report.worst_node_id
    ));
    out.push_str(&format!(
        "- Latency (µs): worst **{}** · AVG {} / P50 {} / P90 {} / P99 {} / MAX {} (lifetime MAX {})\n",
        report.worst_latency_us, d.avg, d.p50, d.p90, d.p99, d.max, d.lifetime_max
    ));
    out.push_str(&format!(
        "- Faults: **{}** · Beacons ingested: **{}** (rejected ooo {} / bad {} / full {})\n\n",
        report.total_fault_events,
        report.total_ingested_beacons,
        report.total_rejected_out_of_order,
        report.total_rejected_bad_beacons,
        report.total_rejected_table_full
    ));

    out.push_str(
        "| Target | Source | Verdict | Score | Nodes (R/D/B/S) | Worst Node | Latency AVG/P50/P90/P99/MAX (µs) | Faults | Status |\n",
    );
    out.push_str("| --- | --- | --- | ---: | --- | --- | --- | ---: | --- |\n");
    for b in &report.boards {
        let st = if b.ok { "PASS" } else { "FAIL" };
        let b_pct = f64::from(b.fleet_score_permille) / 10.0;
        let ld = &b.latency_us;
        out.push_str(&format!(
            "| `{}` | `{}` | `{}` | {b_pct:.1}% | {}/{}/{}/{} | `{}` | {}/{}/{}/{}/{} (LMAX {}) | {} | {} |\n",
            b.target,
            b.source.as_str(),
            b.verdict.as_str(),
            b.ready_nodes,
            b.degraded_nodes,
            b.blocked_nodes,
            b.stale_nodes,
            b.worst_node_id,
            ld.avg,
            ld.p50,
            ld.p90,
            ld.p99,
            ld.max,
            ld.lifetime_max,
            b.total_fault_events,
            st
        ));
    }
    out
}

fn looks_like_fleet_executive_payload(val: &Value) -> bool {
    let Some(map) = val.as_object() else {
        return false;
    };
    map.contains_key("verdict")
        || map.contains_key("fleet_score_permille")
        || map.contains_key("active_nodes")
        || map.contains_key("nodes")
}

fn probe_board_fleet_executive(
    url: &str,
    fallback_target: &str,
    timeout: Duration,
) -> UiFleetExecutiveBoardSummary {
    match http_get_json(url, "/v1/fleet/executive", timeout) {
        Ok((200, val)) if looks_like_fleet_executive_payload(&val) => {
            match parse_measured_fleet_executive(url, fallback_target, &val) {
                Ok(summary) => return summary,
                Err(reason) => {
                    return failing_board_summary(
                        url,
                        fallback_target,
                        UiFleetExecutiveSource::Measured,
                        format!("/v1/fleet/executive invalid: {reason}"),
                    );
                }
            }
        }
        Ok((status, _)) if status != 200 && status != 404 && status != 405 && status != 501 => {
            return failing_board_summary(
                url,
                fallback_target,
                UiFleetExecutiveSource::Measured,
                format!("/v1/fleet/executive returned HTTP {status}"),
            );
        }
        _ => {}
    }

    derive_fleet_executive_from_legacy_endpoints(url, fallback_target, timeout)
}

fn failing_board_summary(
    url: &str,
    target: &str,
    source: UiFleetExecutiveSource,
    issue: String,
) -> UiFleetExecutiveBoardSummary {
    UiFleetExecutiveBoardSummary {
        url: url.to_string(),
        target: target.to_string(),
        source,
        ok: false,
        verdict: UiFleetExecutiveVerdict::Blocked,
        worst_node_id: target.to_string(),
        now_ms: 0,
        stale_timeout_ms: DEFAULT_FLEET_EXECUTIVE_STALE_TIMEOUT_MS,
        active_nodes: 0,
        ready_nodes: 0,
        degraded_nodes: 0,
        blocked_nodes: 0,
        stale_nodes: 0,
        fleet_score_permille: 0,
        worst_latency_us: 0,
        total_fault_events: 0,
        ingested_beacons: 0,
        rejected_out_of_order: 0,
        rejected_bad_beacons: 0,
        rejected_table_full: 0,
        latency_us: UiFleetExecutiveLatencyDist::default(),
        nodes: Vec::new(),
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

const fn classify_fleet(
    active: u16,
    degraded: u16,
    blocked: u16,
    stale: u16,
) -> UiFleetExecutiveVerdict {
    if active == 0 || (blocked == 0 && degraded == 0 && stale == 0) {
        UiFleetExecutiveVerdict::Ready
    } else if blocked > 0 || stale >= active {
        UiFleetExecutiveVerdict::Blocked
    } else {
        UiFleetExecutiveVerdict::Degraded
    }
}

fn req_obj<'a>(
    map: &'a serde_json::Map<String, Value>,
    key: &str,
) -> Result<&'a serde_json::Map<String, Value>, String> {
    map.get(key)
        .and_then(Value::as_object)
        .ok_or_else(|| format!("missing or non-object `{key}`"))
}

fn req_arr<'a>(
    map: &'a serde_json::Map<String, Value>,
    key: &str,
) -> Result<&'a Vec<Value>, String> {
    map.get(key)
        .and_then(Value::as_array)
        .ok_or_else(|| format!("missing or non-array `{key}`"))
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
        .ok_or_else(|| format!("missing or non-boolean `{key}`"))
}

fn req_u64(map: &serde_json::Map<String, Value>, key: &str) -> Result<u64, String> {
    map.get(key)
        .and_then(Value::as_u64)
        .ok_or_else(|| format!("missing or non-integer `{key}`"))
}

fn req_u16(map: &serde_json::Map<String, Value>, key: &str) -> Result<u16, String> {
    let v = req_u64(map, key)?;
    u16::try_from(v).map_err(|_| format!("`{key}` value {v} exceeds u16::MAX"))
}

fn req_u8(map: &serde_json::Map<String, Value>, key: &str) -> Result<u8, String> {
    let v = req_u64(map, key)?;
    u8::try_from(v).map_err(|_| format!("`{key}` value {v} exceeds u8::MAX"))
}

fn validate_latency_dist(
    dist: &UiFleetExecutiveLatencyDist,
    worst_latency_us: u64,
) -> Result<(), String> {
    if dist.samples == 0
        && (dist.avg != 0 || dist.p50 != 0 || dist.p90 != 0 || dist.p99 != 0 || dist.max != 0)
    {
        return Err("`latency_us` has samples=0 with non-zero avg/percentiles/max".into());
    }
    if !(dist.p50 <= dist.p90 && dist.p90 <= dist.p99 && dist.p99 <= dist.max) {
        return Err(format!(
            "`latency_us` quantiles non-monotonic: p50={} p90={} p99={} max={}",
            dist.p50, dist.p90, dist.p99, dist.max
        ));
    }
    if dist.avg > dist.max {
        return Err(format!(
            "`latency_us` avg {} exceeds max {}",
            dist.avg, dist.max
        ));
    }
    if dist.max > dist.lifetime_max {
        return Err(format!(
            "`latency_us` max {} exceeds lifetime_max {}",
            dist.max, dist.lifetime_max
        ));
    }
    if worst_latency_us > dist.lifetime_max {
        return Err(format!(
            "fleet `worst_latency_us` {} exceeds `latency_us.lifetime_max` {}",
            worst_latency_us, dist.lifetime_max
        ));
    }
    Ok(())
}

fn parse_measured_fleet_executive(
    url: &str,
    fallback_target: &str,
    val: &Value,
) -> Result<UiFleetExecutiveBoardSummary, String> {
    reject_forbidden_min_keys(val, "")?;
    let map = val
        .as_object()
        .ok_or_else(|| "expected JSON object from /v1/fleet/executive".to_string())?;

    let target = map
        .get("label")
        .or_else(|| map.get("target"))
        .or_else(|| map.get("name"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(fallback_target)
        .to_string();

    let verdict_raw = req_str(map, "verdict")?;
    let verdict = UiFleetExecutiveVerdict::parse_strict(verdict_raw).ok_or_else(|| {
        format!(
            "invalid fleet verdict `{verdict_raw}` (expected `ready`, `degraded`, or `blocked`)"
        )
    })?;
    let worst_node_id = req_str(map, "worst_node_id")?.to_string();
    let now_ms = req_u64(map, "now_ms")?;
    let stale_timeout_ms = req_u64(map, "stale_timeout_ms")?;
    if stale_timeout_ms == 0 {
        return Err("`stale_timeout_ms` must be >= 1".into());
    }
    let active_nodes = req_u16(map, "active_nodes")?;
    let ready_nodes = req_u16(map, "ready_nodes")?;
    let degraded_nodes = req_u16(map, "degraded_nodes")?;
    let blocked_nodes = req_u16(map, "blocked_nodes")?;
    let stale_nodes = req_u16(map, "stale_nodes")?;
    let fleet_score_permille = req_u16(map, "fleet_score_permille")?;
    if fleet_score_permille > 1_000 {
        return Err(format!(
            "`fleet_score_permille` {fleet_score_permille} exceeds 1000"
        ));
    }
    let worst_latency_us = req_u64(map, "worst_latency_us")?;
    let total_fault_events = req_u64(map, "total_fault_events")?;
    let ingested_beacons = req_u64(map, "ingested_beacons")?;
    let rejected_out_of_order = req_u64(map, "rejected_out_of_order")?;
    let rejected_bad_beacons = req_u64(map, "rejected_bad_beacons")?;
    let rejected_table_full = req_u64(map, "rejected_table_full")?;

    let lat_obj = req_obj(map, "latency_us")?;
    let latency_us = UiFleetExecutiveLatencyDist {
        samples: req_u64(lat_obj, "samples")?,
        avg: req_u64(lat_obj, "avg")?,
        p50: req_u64(lat_obj, "p50")?,
        p90: req_u64(lat_obj, "p90")?,
        p99: req_u64(lat_obj, "p99")?,
        max: req_u64(lat_obj, "max")?,
        lifetime_max: req_u64(lat_obj, "lifetime_max")?,
    };
    validate_latency_dist(&latency_us, worst_latency_us)?;

    let raw_nodes = req_arr(map, "nodes")?;
    if usize::from(active_nodes) != raw_nodes.len() {
        return Err(format!(
            "`active_nodes` ({active_nodes}) does not match `nodes` length ({})",
            raw_nodes.len()
        ));
    }
    let count_sum = u32::from(ready_nodes)
        + u32::from(degraded_nodes)
        + u32::from(blocked_nodes)
        + u32::from(stale_nodes);
    if count_sum != u32::from(active_nodes) {
        return Err(format!(
            "ready({ready_nodes})+degraded({degraded_nodes})+blocked({blocked_nodes})+stale({stale_nodes})={count_sum} != active_nodes({active_nodes})"
        ));
    }

    let mut nodes = Vec::with_capacity(raw_nodes.len());
    let mut seen_ids = BTreeSet::new();
    let (mut c_ready, mut c_deg, mut c_blk, mut c_stale) = (0u16, 0u16, 0u16, 0u16);
    let mut score_sum = 0u64;
    let mut calc_worst_lat = 0u64;
    let mut calc_faults = 0u64;
    let mut best_rank = 0u8;
    let mut best_score = u16::MAX;
    let mut first_worst_node: Option<String> = None;

    for (idx, item) in raw_nodes.iter().enumerate() {
        let nmap = item
            .as_object()
            .ok_or_else(|| format!("nodes[{idx}] must be a JSON object"))?;
        let node_id = req_str(nmap, "node_id")?.to_string();
        if !seen_ids.insert(node_id.clone()) {
            return Err(format!("duplicate `node_id` `{node_id}`"));
        }
        let overall_raw = req_str(nmap, "overall")?;
        let overall = UiFleetExecutiveVerdict::parse_strict(overall_raw)
            .ok_or_else(|| format!("nodes[{idx}] invalid `overall` `{overall_raw}`"))?;
        let worst_domain = req_str(nmap, "worst_domain")?.to_string();
        if !VALID_DOMAINS.contains(&worst_domain.as_str()) {
            return Err(format!(
                "nodes[{idx}] invalid `worst_domain` `{worst_domain}`"
            ));
        }
        let worst_sub = req_str(nmap, "worst_sub")?.to_string();
        let stale = req_bool(nmap, "stale")?;
        let seq = req_u64(nmap, "seq")?;
        let uptime_ms = req_u64(nmap, "uptime_ms")?;
        let score_permille = req_u16(nmap, "score_permille")?;
        if score_permille > 1_000 {
            return Err(format!(
                "nodes[{idx}] `score_permille` {score_permille} exceeds 1000"
            ));
        }
        let active_domain_mask = req_u8(nmap, "active_domain_mask")?;
        if active_domain_mask > 0x0F {
            return Err(format!(
                "nodes[{idx}] `active_domain_mask` 0x{active_domain_mask:02x} exceeds 0x0f"
            ));
        }
        let node_worst_lat = req_u64(nmap, "worst_latency_us")?;
        let node_faults = req_u64(nmap, "total_fault_events")?;
        let rx_count = req_u64(nmap, "rx_count")?;

        let (rank, sc) = if stale {
            c_stale = c_stale.saturating_add(1);
            (3u8, 0u16)
        } else {
            score_sum = score_sum.saturating_add(u64::from(score_permille));
            calc_worst_lat = calc_worst_lat.max(node_worst_lat);
            calc_faults = calc_faults.saturating_add(node_faults);
            match overall {
                UiFleetExecutiveVerdict::Ready => c_ready = c_ready.saturating_add(1),
                UiFleetExecutiveVerdict::Degraded => c_deg = c_deg.saturating_add(1),
                UiFleetExecutiveVerdict::Blocked => c_blk = c_blk.saturating_add(1),
            }
            (overall.rank(), score_permille)
        };
        if rank > 0 && (rank > best_rank || (rank == best_rank && sc < best_score)) {
            best_rank = rank;
            best_score = sc;
            first_worst_node = Some(node_id.clone());
        }

        nodes.push(UiFleetExecutiveNodeEntry {
            node_id,
            overall,
            worst_domain,
            worst_sub,
            stale,
            seq,
            uptime_ms,
            score_permille,
            active_domain_mask,
            worst_latency_us: node_worst_lat,
            total_fault_events: node_faults,
            rx_count,
        });
    }

    if c_ready != ready_nodes
        || c_deg != degraded_nodes
        || c_blk != blocked_nodes
        || c_stale != stale_nodes
    {
        return Err(format!(
            "node verdict counts ({c_ready}R/{c_deg}D/{c_blk}B/{c_stale}S) disagree with fleet summary ({ready_nodes}R/{degraded_nodes}D/{blocked_nodes}B/{stale_nodes}S)"
        ));
    }

    let expected_score: u16 = if active_nodes == 0 {
        1_000
    } else {
        (score_sum / u64::from(active_nodes)).min(1_000) as u16
    };
    if fleet_score_permille != expected_score {
        return Err(format!(
            "`fleet_score_permille` ({fleet_score_permille}) disagrees with computed fleet score ({expected_score})"
        ));
    }
    if worst_latency_us != calc_worst_lat {
        return Err(format!(
            "`worst_latency_us` ({worst_latency_us}) disagrees with max live node latency ({calc_worst_lat})"
        ));
    }
    if total_fault_events != calc_faults {
        return Err(format!(
            "`total_fault_events` ({total_fault_events}) disagrees with sum of live node faults ({calc_faults})"
        ));
    }
    let expected_verdict = classify_fleet(active_nodes, degraded_nodes, blocked_nodes, stale_nodes);
    if verdict != expected_verdict {
        return Err(format!(
            "`verdict` (`{}`) disagrees with expected fleet verdict (`{}`)",
            verdict.as_str(),
            expected_verdict.as_str()
        ));
    }
    if best_rank == 0 {
        if worst_node_id != "none" {
            return Err(format!(
                "`worst_node_id` must be `none` when all active nodes are ready (got `{worst_node_id}`)"
            ));
        }
    } else if let Some(expected_worst) = first_worst_node.as_deref()
        && worst_node_id != expected_worst
    {
        return Err(format!(
            "`worst_node_id` (`{worst_node_id}`) disagrees with worst node (`{expected_worst}`)"
        ));
    }

    let issues = evaluate_default_policy(
        verdict,
        ready_nodes,
        degraded_nodes,
        blocked_nodes,
        stale_nodes,
        fleet_score_permille,
        worst_latency_us,
    );
    let ok = issues.is_empty();

    Ok(UiFleetExecutiveBoardSummary {
        url: url.to_string(),
        target,
        source: UiFleetExecutiveSource::Measured,
        ok,
        verdict,
        worst_node_id,
        now_ms,
        stale_timeout_ms,
        active_nodes,
        ready_nodes,
        degraded_nodes,
        blocked_nodes,
        stale_nodes,
        fleet_score_permille,
        worst_latency_us,
        total_fault_events,
        ingested_beacons,
        rejected_out_of_order,
        rejected_bad_beacons,
        rejected_table_full,
        latency_us,
        nodes,
        note: None,
        issues,
    })
}

fn evaluate_default_policy(
    verdict: UiFleetExecutiveVerdict,
    ready_nodes: u16,
    degraded_nodes: u16,
    blocked_nodes: u16,
    stale_nodes: u16,
    fleet_score_permille: u16,
    worst_latency_us: u64,
) -> Vec<String> {
    let mut issues = Vec::new();
    if ready_nodes < DEFAULT_FLEET_EXECUTIVE_REQUIRED_READY_NODES {
        issues.push(format!(
            "ready_nodes {ready_nodes} below required {DEFAULT_FLEET_EXECUTIVE_REQUIRED_READY_NODES}"
        ));
    }
    if fleet_score_permille < DEFAULT_FLEET_EXECUTIVE_REQUIRED_SCORE_PERMILLE {
        issues.push(format!(
            "fleet_score_permille {fleet_score_permille} below required {DEFAULT_FLEET_EXECUTIVE_REQUIRED_SCORE_PERMILLE}"
        ));
    }
    if degraded_nodes > 0 {
        issues.push(format!("degraded_nodes {degraded_nodes} exceeds 0"));
    }
    if blocked_nodes > 0 || verdict == UiFleetExecutiveVerdict::Blocked {
        issues.push(format!(
            "blocked_nodes {blocked_nodes} (verdict `{}`) violates require_zero_blocked_nodes",
            verdict.as_str()
        ));
    }
    if stale_nodes > 0 {
        issues.push(format!("stale_nodes {stale_nodes} exceeds 0"));
    }
    if worst_latency_us > DEFAULT_FLEET_EXECUTIVE_MAX_WORST_LATENCY_US {
        issues.push(format!(
            "worst_latency_us {worst_latency_us} exceeds ceiling {DEFAULT_FLEET_EXECUTIVE_MAX_WORST_LATENCY_US}"
        ));
    }
    issues
}

fn derive_fleet_executive_from_legacy_endpoints(
    url: &str,
    fallback_target: &str,
    timeout: Duration,
) -> UiFleetExecutiveBoardSummary {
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
            UiFleetExecutiveSource::Derived,
            "board did not answer /v1/fleet/executive, /v1/metrics, or /v1/health".into(),
        );
    }

    let raw_target = metrics_opt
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

    let node_id = sanitize_node_id(&raw_target);
    let uptime_ms = extract_uptime_ms(health_opt.as_ref(), metrics_opt.as_ref());
    let now_ms = uptime_ms.max(1_000);

    let (latency_us, mut worst_latency_us) = extract_latency_dist(metrics_opt.as_ref());

    let health_ok = health_opt
        .as_ref()
        .and_then(|h| h.get("ok").and_then(Value::as_bool))
        .unwrap_or(true);

    let (log_warns, log_errs) = count_log_faults(logs_opt.as_ref());
    let cam_faults = metrics_opt
        .as_ref()
        .and_then(|m| m.get("camera"))
        .and_then(Value::as_object)
        .map(|c| {
            c.get("crc_errors").and_then(Value::as_u64).unwrap_or(0)
                + c.get("underruns").and_then(Value::as_u64).unwrap_or(0)
                + c.get("drops").and_then(Value::as_u64).unwrap_or(0)
        })
        .unwrap_or(0);
    let total_fault_events = log_errs.saturating_add(cam_faults);

    // Derive 4-domain status identically to `ui_node_executive` to keep node/fleet scores aligned.
    let mut worst_domain = "none".to_string();
    let mut worst_sub = "none".to_string();
    let mut degraded_domains = 0u16;
    let mut blocked_domains = 0u16;

    // Vision domain: latency budget (>25ms blocked, >20ms degraded).
    if worst_latency_us > 25_000 {
        blocked_domains += 1;
        worst_domain = "vision".to_string();
        worst_sub = "loop_latency".to_string();
    } else if worst_latency_us > DEFAULT_FLEET_EXECUTIVE_MAX_WORST_LATENCY_US {
        degraded_domains += 1;
        worst_domain = "vision".to_string();
        worst_sub = "loop_latency".to_string();
    }

    // Media domain: camera faults.
    if cam_faults >= 3 {
        blocked_domains += 1;
        if worst_domain == "none" {
            worst_domain = "media".to_string();
            worst_sub = "camera".to_string();
        }
    } else if cam_faults > 0 {
        degraded_domains += 1;
        if worst_domain == "none" {
            worst_domain = "media".to_string();
            worst_sub = "camera".to_string();
        }
    }

    // Runtime domain: log faults.
    if log_errs > 0 {
        blocked_domains += 1;
        if worst_domain == "none" {
            worst_domain = "runtime".to_string();
            worst_sub = "logs".to_string();
        }
    } else if log_warns > 0 {
        degraded_domains += 1;
        if worst_domain == "none" {
            worst_domain = "runtime".to_string();
            worst_sub = "logs".to_string();
        }
    }

    // Platform domain: /v1/health ok flag.
    if !health_ok {
        blocked_domains += 1;
        worst_domain = "platform".to_string();
        worst_sub = "health".to_string();
    }

    let node_overall = if blocked_domains > 0 {
        UiFleetExecutiveVerdict::Blocked
    } else if degraded_domains > 0 {
        UiFleetExecutiveVerdict::Degraded
    } else {
        UiFleetExecutiveVerdict::Ready
    };

    let penalty = degraded_domains
        .saturating_mul(150)
        .saturating_add(blocked_domains.saturating_mul(400));
    let node_score_permille = 1_000u16.saturating_sub(penalty);

    // Ensure `worst_latency_us <= latency_us.lifetime_max` invariant holds strictly.
    let mut final_dist = latency_us;
    if worst_latency_us > final_dist.max {
        final_dist.max = worst_latency_us;
    }
    if final_dist.max > final_dist.lifetime_max {
        final_dist.lifetime_max = final_dist.max;
    }
    if worst_latency_us == 0 && final_dist.max > 0 {
        worst_latency_us = final_dist.max;
    }

    let (ready_nodes, degraded_nodes, blocked_nodes) = match node_overall {
        UiFleetExecutiveVerdict::Ready => (1u16, 0u16, 0u16),
        UiFleetExecutiveVerdict::Degraded => (0u16, 1u16, 0u16),
        UiFleetExecutiveVerdict::Blocked => (0u16, 0u16, 1u16),
    };
    let verdict = classify_fleet(1, degraded_nodes, blocked_nodes, 0);
    let worst_node_id = if verdict == UiFleetExecutiveVerdict::Ready {
        "none".to_string()
    } else {
        node_id.clone()
    };

    let node_entry = UiFleetExecutiveNodeEntry {
        node_id,
        overall: node_overall,
        worst_domain,
        worst_sub,
        stale: false,
        seq: 1,
        uptime_ms,
        score_permille: node_score_permille,
        active_domain_mask: 0x0F,
        worst_latency_us,
        total_fault_events,
        rx_count: 1,
    };

    let issues = evaluate_default_policy(
        verdict,
        ready_nodes,
        degraded_nodes,
        blocked_nodes,
        0,
        node_score_permille,
        worst_latency_us,
    );
    let ok = issues.is_empty();

    UiFleetExecutiveBoardSummary {
        url: url.to_string(),
        target: raw_target,
        source: UiFleetExecutiveSource::Derived,
        ok,
        verdict,
        worst_node_id,
        now_ms,
        stale_timeout_ms: DEFAULT_FLEET_EXECUTIVE_STALE_TIMEOUT_MS,
        active_nodes: 1,
        ready_nodes,
        degraded_nodes,
        blocked_nodes,
        stale_nodes: 0,
        fleet_score_permille: node_score_permille,
        worst_latency_us,
        total_fault_events,
        ingested_beacons: 1,
        rejected_out_of_order: 0,
        rejected_bad_beacons: 0,
        rejected_table_full: 0,
        latency_us: final_dist,
        nodes: vec![node_entry],
        note: Some(
            "derived single-node fleet executive rollup from /v1/metrics + /v1/health + /v1/logs"
                .into(),
        ),
        issues,
    }
}

fn sanitize_node_id(raw: &str) -> String {
    let mut out = String::with_capacity(8);
    for ch in raw.chars() {
        if out.len() >= 8 {
            break;
        }
        let c = ch.to_ascii_lowercase();
        if c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-' {
            out.push(c);
        }
    }
    if out.is_empty() || out == "none" {
        "node0".to_string()
    } else {
        out
    }
}

fn extract_uptime_ms(health: Option<&Value>, metrics: Option<&Value>) -> u64 {
    if let Some(h) = health {
        if let Some(ms) = h.get("uptime_ms").and_then(Value::as_u64) {
            return ms.max(1);
        }
        if let Some(s) = h.get("uptime_s").and_then(Value::as_u64) {
            return s.saturating_mul(1_000).max(1);
        }
    }
    if let Some(m) = metrics {
        if let Some(ms) = m.get("uptime_ms").and_then(Value::as_u64) {
            return ms.max(1);
        }
        if let Some(s) = m.get("uptime_s").and_then(Value::as_u64) {
            return s.saturating_mul(1_000).max(1);
        }
    }
    1_000
}

fn ms_to_us(v: f64) -> u64 {
    if !v.is_finite() || v <= 0.0 {
        0
    } else {
        (v * 1_000.0).round() as u64
    }
}

fn extract_latency_dist(metrics: Option<&Value>) -> (UiFleetExecutiveLatencyDist, u64) {
    let Some(vis) = metrics
        .and_then(|m| m.get("vision"))
        .and_then(Value::as_object)
    else {
        let fallback = 10_000u64;
        return (
            UiFleetExecutiveLatencyDist {
                samples: 1,
                avg: fallback,
                p50: fallback,
                p90: fallback,
                p99: fallback,
                max: fallback,
                lifetime_max: fallback,
            },
            fallback,
        );
    };

    let get_us = |us1: &str, us2: &str, ms1: &str, ms2: &str| -> Option<u64> {
        if let Some(u) = vis
            .get(us1)
            .or_else(|| vis.get(us2))
            .and_then(Value::as_u64)
        {
            return Some(u);
        }
        vis.get(ms1)
            .or_else(|| vis.get(ms2))
            .and_then(Value::as_f64)
            .map(ms_to_us)
    };

    let avg_raw = get_us("loop_avg_us", "det_avg_us", "loop_avg_ms", "det_avg_ms");
    let p50_raw = get_us("loop_p50_us", "det_p50_us", "loop_p50_ms", "det_p50_ms");
    let p90_raw = get_us("loop_p90_us", "det_p90_us", "loop_p90_ms", "det_p90_ms");
    let p99_raw = get_us("loop_p99_us", "det_p99_us", "loop_p99_ms", "det_p99_ms");
    let max_raw = get_us("loop_max_us", "det_max_us", "loop_max_ms", "det_max_ms");

    let base_avg = avg_raw.or(p50_raw).or(max_raw).unwrap_or(10_000);
    let p50 = p50_raw.unwrap_or(base_avg);
    let p90 = p90_raw.unwrap_or(p50).max(p50);
    let p99 = p99_raw.unwrap_or(p90).max(p90);
    let max = max_raw.unwrap_or(p99).max(p99).max(base_avg);
    let avg = base_avg.min(max);
    let samples = vis
        .get("frames_total")
        .or_else(|| vis.get("samples"))
        .and_then(Value::as_u64)
        .filter(|&n| n > 0)
        .unwrap_or(1);

    let dist = UiFleetExecutiveLatencyDist {
        samples,
        avg,
        p50,
        p90,
        p99,
        max,
        lifetime_max: max,
    };
    (dist, max)
}

fn count_log_faults(logs: Option<&Value>) -> (u64, u64) {
    let Some(lines) = logs.and_then(|v| {
        v.get("lines")
            .and_then(Value::as_array)
            .or_else(|| v.as_array())
    }) else {
        return (0, 0);
    };
    let mut warns = 0u64;
    let mut errs = 0u64;
    for entry in lines {
        let Some(s) = entry.as_str() else {
            continue;
        };
        let upper = s.to_ascii_uppercase();
        if upper.contains("PANIC")
            || upper.contains("FATAL")
            || upper.contains("ERROR")
            || upper.contains("ERR ")
            || upper.contains("FAULT")
            || upper.contains("BROWNOUT")
            || upper.contains("WDT")
        {
            errs = errs.saturating_add(1);
        } else if upper.contains("WARN") {
            warns = warns.saturating_add(1);
        }
    }
    (warns, errs)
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
                            ("measured_ready", "/v1/fleet/executive") => (
                                "200 OK",
                                r#"{"label":"fleet-a","verdict":"ready","worst_node_id":"none","now_ms":12000,"stale_timeout_ms":5000,"active_nodes":2,"ready_nodes":2,"degraded_nodes":0,"blocked_nodes":0,"stale_nodes":0,"fleet_score_permille":1000,"worst_latency_us":14800,"total_fault_events":0,"ingested_beacons":16,"rejected_out_of_order":0,"rejected_bad_beacons":0,"rejected_table_full":0,"latency_us":{"samples":16,"avg":11200,"p50":11000,"p90":13500,"p99":14600,"max":14800,"lifetime_max":15000},"nodes":[{"node_id":"node-a","overall":"ready","worst_domain":"none","worst_sub":"none","stale":false,"seq":8,"uptime_ms":12000,"score_permille":1000,"active_domain_mask":15,"worst_latency_us":12000,"total_fault_events":0,"rx_count":8},{"node_id":"node-b","overall":"ready","worst_domain":"none","worst_sub":"none","stale":false,"seq":8,"uptime_ms":12000,"score_permille":1000,"active_domain_mask":15,"worst_latency_us":14800,"total_fault_events":0,"rx_count":8}]}"#,
                            ),
                            ("derived_ready", "/v1/metrics") => (
                                "200 OK",
                                r#"{"device":"node-c","vision":{"frames_total":40,"loop_avg_ms":10.5,"loop_p50_ms":10.2,"loop_p90_ms":13.1,"loop_p99_ms":14.8,"loop_max_ms":15.2}}"#,
                            ),
                            ("derived_ready", "/v1/health") => {
                                ("200 OK", r#"{"ok":true,"uptime_s":120}"#)
                            }
                            ("derived_ready", "/v1/logs") => {
                                ("200 OK", r#"{"lines":["INFO executive fleet clean"]}"#)
                            }
                            ("measured_degraded", "/v1/fleet/executive") => (
                                "200 OK",
                                r#"{"label":"fleet-deg","verdict":"degraded","worst_node_id":"node-s","now_ms":20000,"stale_timeout_ms":5000,"active_nodes":2,"ready_nodes":1,"degraded_nodes":0,"blocked_nodes":0,"stale_nodes":1,"fleet_score_permille":500,"worst_latency_us":14000,"total_fault_events":0,"ingested_beacons":10,"rejected_out_of_order":1,"rejected_bad_beacons":0,"rejected_table_full":0,"latency_us":{"samples":10,"avg":11000,"p50":10800,"p90":13000,"p99":13900,"max":14000,"lifetime_max":14500},"nodes":[{"node_id":"node-a","overall":"ready","worst_domain":"none","worst_sub":"none","stale":false,"seq":8,"uptime_ms":20000,"score_permille":1000,"active_domain_mask":15,"worst_latency_us":14000,"total_fault_events":0,"rx_count":8},{"node_id":"node-s","overall":"ready","worst_domain":"none","worst_sub":"none","stale":true,"seq":2,"uptime_ms":8000,"score_permille":1000,"active_domain_mask":15,"worst_latency_us":12000,"total_fault_events":0,"rx_count":2}]}"#,
                            ),
                            ("measured_blocked", "/v1/fleet/executive") => (
                                "200 OK",
                                r#"{"label":"fleet-bad","verdict":"blocked","worst_node_id":"node-x","now_ms":25000,"stale_timeout_ms":5000,"active_nodes":2,"ready_nodes":1,"degraded_nodes":0,"blocked_nodes":1,"stale_nodes":0,"fleet_score_permille":725,"worst_latency_us":24600,"total_fault_events":5,"ingested_beacons":12,"rejected_out_of_order":0,"rejected_bad_beacons":2,"rejected_table_full":0,"latency_us":{"samples":12,"avg":15500,"p50":14000,"p90":21000,"p99":24000,"max":24600,"lifetime_max":25000},"nodes":[{"node_id":"node-a","overall":"ready","worst_domain":"none","worst_sub":"none","stale":false,"seq":6,"uptime_ms":25000,"score_permille":1000,"active_domain_mask":15,"worst_latency_us":13000,"total_fault_events":0,"rx_count":6},{"node_id":"node-x","overall":"blocked","worst_domain":"platform","worst_sub":"power","stale":false,"seq":6,"uptime_ms":25000,"score_permille":450,"active_domain_mask":15,"worst_latency_us":24600,"total_fault_events":5,"rx_count":6}]}"#,
                            ),
                            ("forbidden_min", "/v1/fleet/executive") => (
                                "200 OK",
                                r#"{"verdict":"ready","worst_node_id":"none","now_ms":1000,"stale_timeout_ms":5000,"active_nodes":1,"ready_nodes":1,"degraded_nodes":0,"blocked_nodes":0,"stale_nodes":0,"fleet_score_permille":1000,"worst_latency_us":10000,"total_fault_events":0,"ingested_beacons":1,"rejected_out_of_order":0,"rejected_bad_beacons":0,"rejected_table_full":0,"latency_us":{"samples":1,"min":9000,"avg":10000,"p50":10000,"p90":10000,"p99":10000,"max":10000,"lifetime_max":10000},"nodes":[{"node_id":"node-a","overall":"ready","worst_domain":"none","worst_sub":"none","stale":false,"seq":1,"uptime_ms":1000,"score_permille":1000,"active_domain_mask":15,"worst_latency_us":10000,"total_fault_events":0,"rx_count":1}]}"#,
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
    fn inspects_measured_derived_degraded_blocked_stale_and_omits_min() {
        // 1. Fail-closed on empty targets and public IP.
        assert!(fetch_fleet_ui_fleet_executive(&[], Duration::from_secs(1)).is_err());
        let err =
            fetch_ui_fleet_executive("pub", "http://8.8.8.8/", Duration::from_secs(1)).unwrap_err();
        assert!(err.to_string().contains("refused non-local"));

        // 2. Measured multi-node ready + derived single-node ready -> PASS, zero min.
        let (m_addr, m_stop, m_srv) = spawn_mock("measured_ready");
        let (d_addr, d_stop, d_srv) = spawn_mock("derived_ready");
        let rep = fetch_fleet_ui_fleet_executive(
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
        assert_eq!(rep.worst_verdict, UiFleetExecutiveVerdict::Ready);
        assert_eq!(rep.board_count, 2);
        assert_eq!(rep.passing_boards, 2);
        assert_eq!(rep.total_active_nodes, 3);
        assert_eq!(rep.total_ready_nodes, 3);
        assert_eq!(rep.total_degraded_nodes, 0);
        assert_eq!(rep.total_blocked_nodes, 0);
        assert_eq!(rep.total_stale_nodes, 0);
        assert_eq!(rep.floor_fleet_score_permille, 1_000);
        assert_eq!(rep.boards[0].source, UiFleetExecutiveSource::Measured);
        assert_eq!(rep.boards[1].source, UiFleetExecutiveSource::Derived);
        assert_eq!(rep.boards[1].nodes.len(), 1);
        assert_eq!(rep.boards[1].nodes[0].node_id, "node-c");
        assert!(rep.worst_latency_dist.p50 <= rep.worst_latency_dist.p90);
        assert!(rep.worst_latency_dist.p90 <= rep.worst_latency_dist.p99);
        assert!(rep.worst_latency_dist.p99 <= rep.worst_latency_dist.max);
        assert!(rep.worst_latency_dist.max <= rep.worst_latency_dist.lifetime_max);

        let md = render_ui_fleet_executive_markdown(&rep);
        assert!(md.contains("MCU Fleet Executive Rollup"));
        let rep_raw = serde_json::to_string(&rep).unwrap();
        assert!(!rep_raw.contains("\"min") && !rep_raw.contains("_min"));

        // 3. Measured degraded (with 1 stale node) -> FAIL, verdict=degraded, worst_node_id=node-s.
        let (deg_addr, deg_stop, deg_srv) = spawn_mock("measured_degraded");
        let deg = fetch_fleet_ui_fleet_executive(
            &[("deg".to_string(), format!("http://{deg_addr}/"))],
            Duration::from_secs(2),
        )
        .unwrap();
        deg_stop.store(true, Ordering::Relaxed);
        deg_srv.join().unwrap();

        assert!(!deg.ok);
        assert_eq!(deg.worst_verdict, UiFleetExecutiveVerdict::Degraded);
        assert_eq!(deg.worst_node_id, "node-s");
        assert_eq!(deg.total_stale_nodes, 1);
        assert_eq!(deg.floor_fleet_score_permille, 500);

        // 4. Measured blocked -> FAIL, verdict=blocked, worst_node_id=node-x.
        let (blk_addr, blk_stop, blk_srv) = spawn_mock("measured_blocked");
        let blk = fetch_fleet_ui_fleet_executive(
            &[("blk".to_string(), format!("http://{blk_addr}/"))],
            Duration::from_secs(2),
        )
        .unwrap();
        blk_stop.store(true, Ordering::Relaxed);
        blk_srv.join().unwrap();

        assert!(!blk.ok);
        assert_eq!(blk.worst_verdict, UiFleetExecutiveVerdict::Blocked);
        assert_eq!(blk.worst_node_id, "node-x");
        assert_eq!(blk.total_blocked_nodes, 1);
        assert_eq!(blk.worst_latency_us, 24_600);
        assert_eq!(blk.total_fault_events, 5);
        let blk_raw = serde_json::to_string(&blk).unwrap();
        assert!(!blk_raw.contains("\"min") && !blk_raw.contains("_min"));

        // 5. Forbidden `min` key in /v1/fleet/executive -> fail-closed.
        let (min_addr, min_stop, min_srv) = spawn_mock("forbidden_min");
        let min_res = fetch_ui_fleet_executive(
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
    }
}
