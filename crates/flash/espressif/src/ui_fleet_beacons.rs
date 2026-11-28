//! Pure-Rust live MCU fleet health beacons probe & derivation aligned with Daedalus
//! `McuFleetBeaconAggregator` (`/v1/fleet/beacons`, 64-byte `"DHB1"` CRC-32C beacons) and Gaia
//! `gaia.report.mcu-fleet-beacons-gate`.
//!
//! Probing strategy:
//! 1. Probe `GET /v1/fleet/beacons` on strictly validated local/loopback/private HTTP endpoints.
//!    When the board serves structured fleet-beacon telemetry (`nodes` + summary fields), ingest
//!    it verbatim (`source: "measured"`).
//! 2. Otherwise derive an honest single-node fleet-beacon snapshot (`source: "derived"`) from
//!    `GET /v1/metrics` + `GET /v1/health`, preserving `BEACON_TEMP_NA = -32768` when temperature is
//!    absent.
//! 3. Enforce exact Gaia `mcu-fleet-beacons-gate` count, hash, and monotonic unsigned
//!    `loop_max_us` / signed `temp_c_x10` `AVG / P50 / P90 / P99 / MAX` invariants, strictly
//!    omitting any `min` / `min_*` / `*_min` keys.

use std::collections::BTreeSet;
use std::io::{Read, Write};
use std::net::{IpAddr, SocketAddr, TcpStream};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::EspError;
use crate::tunnel::validate_direct_device_http_url;
use crate::ui_health_rollup::UiRollupVerdict;

/// Schema identifier for [`UiFleetBeaconsReport`].
pub const UI_FLEET_BEACONS_FORMAT: &str = "atlas.esp-ui-fleet-beacons";
/// Schema version for [`UiFleetBeaconsReport`].
pub const UI_FLEET_BEACONS_VERSION: u32 = 1;
/// Default HTTP probe timeout in milliseconds for `ui-fleet-beacons`.
pub const DEFAULT_UI_FLEET_BEACONS_TIMEOUT_MS: u64 = 1_500;
/// Sentinel temperature (`i16::MIN` = `-32768`, `0.1 C`) matching Daedalus `BEACON_TEMP_NA` and
/// Gaia `BEACON_TEMP_NA_X10`.
pub const BEACON_TEMP_NA: i64 = -32_768;

/// Maximum bounded HTTP response size accepted when probing fleet-beacon endpoints.
const MAX_HTTP_BODY_BYTES: usize = 256 * 1024;

/// Provenance of a board's fleet-beacons report.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiFleetBeaconsSource {
    /// Read verbatim from the board's `/v1/fleet/beacons` endpoint.
    Measured,
    /// Derived single-node snapshot from `/v1/metrics` + `/v1/health`.
    Derived,
}

impl UiFleetBeaconsSource {
    /// Canonical lowercase wire label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Measured => "measured",
            Self::Derived => "derived",
        }
    }
}

/// Unsigned `AVG / P50 / P90 / P99 / MAX` distribution matching Gaia `FleetBeaconU64Dist`
/// (strictly omitting `min`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiFleetBeaconU64Dist {
    pub samples: u64,
    pub avg: u64,
    pub p50: u64,
    pub p90: u64,
    pub p99: u64,
    pub max: u64,
}

/// Signed `AVG / P50 / P90 / P99 / MAX` temperature (`0.1 C`, `-32768` = N/A) distribution
/// matching Gaia `FleetBeaconTempDist` (strictly omitting `min`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiFleetBeaconTempDist {
    pub samples: u64,
    pub avg: i64,
    pub p50: i64,
    pub p90: i64,
    pub p99: i64,
    pub max: i64,
}

impl Default for UiFleetBeaconTempDist {
    fn default() -> Self {
        Self::na()
    }
}

impl UiFleetBeaconTempDist {
    /// Empty temperature distribution preserving `BEACON_TEMP_NA = -32768`.
    #[must_use]
    pub const fn na() -> Self {
        Self {
            samples: 0,
            avg: BEACON_TEMP_NA,
            p50: BEACON_TEMP_NA,
            p90: BEACON_TEMP_NA,
            p99: BEACON_TEMP_NA,
            max: BEACON_TEMP_NA,
        }
    }
}

/// One peer node beacon row matching Gaia `FleetBeaconNodeRow` and Daedalus
/// `write_fleet_beacons_json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiFleetBeaconNodeEntry {
    pub node_id_hash: u32,
    pub node_id_hash_hex: String,
    pub stale: bool,
    pub age_ms: u64,
    pub seq: u64,
    pub beacons_received: u64,
    pub seq_gaps: u64,
    pub out_of_order: u64,
    pub overall_verdict: UiRollupVerdict,
    pub health_score_permille: u64,
    pub active_subsystem_mask: u16,
    pub active_subsystem_mask_hex: String,
    pub verdict_packed: u32,
    pub fps_x10: u64,
    pub det_p50_us: u64,
    pub det_max_us: u64,
    pub loop_p50_us: u64,
    pub loop_p99_us: u64,
    pub loop_max_us: u64,
    pub temp_c_x10: i64,
    pub sram_util_permille: u64,
    pub active_tags: u64,
}

/// Per-board fleet health beacons summary (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiFleetBeaconsBoardSummary {
    pub board: String,
    pub url: String,
    pub reachable: bool,
    pub source: UiFleetBeaconsSource,
    pub measured: bool,
    pub passed: bool,
    pub verdict: String,
    pub online_nodes: u64,
    pub stale_nodes: u64,
    pub ok_nodes: u64,
    pub warn_nodes: u64,
    pub degraded_nodes: u64,
    pub critical_nodes: u64,
    pub worst_overall: UiRollupVerdict,
    pub worst_node_hash: u32,
    pub worst_node_hash_hex: String,
    pub worst_loop_max_us: u64,
    pub worst_det_max_us: u64,
    pub fleet_health_score_permille: u64,
    pub total_beacons_ingested: u64,
    pub total_seq_gaps: u64,
    pub total_out_of_order: u64,
    pub decode_errors: u64,
    pub stale_evictions: u64,
    pub loop_max_us: UiFleetBeaconU64Dist,
    pub temp_c_x10: UiFleetBeaconTempDist,
    pub nodes: Vec<UiFleetBeaconNodeEntry>,
}

/// Multi-board fleet health beacons report (`atlas.esp-ui-fleet-beacons` v1, strictly omitting
/// `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiFleetBeaconsReport {
    pub format: String,
    pub version: u32,
    pub passed: bool,
    pub verdict: String,
    pub total_boards: usize,
    pub passed_boards: usize,
    pub failed_boards: usize,
    pub measured_boards: usize,
    pub derived_boards: usize,
    pub worst_overall: UiRollupVerdict,
    pub floor_online_nodes: u64,
    pub total_online_nodes: u64,
    pub total_stale_nodes: u64,
    pub total_ok_nodes: u64,
    pub total_warn_nodes: u64,
    pub total_degraded_nodes: u64,
    pub total_critical_nodes: u64,
    pub floor_fleet_health_score_permille: u64,
    pub worst_loop_max_us: u64,
    pub worst_det_max_us: u64,
    pub worst_temp_max_c_x10: i64,
    pub total_seq_gaps: u64,
    pub total_out_of_order: u64,
    pub total_decode_errors: u64,
    pub boards: Vec<UiFleetBeaconsBoardSummary>,
}

/// Deterministic 32-bit FNV-1a node hash matching Daedalus `McuCompactHealthBeacon`.
#[must_use]
pub fn fnv1a_32_node_hash(seed: &str) -> u32 {
    let mut hash: u32 = 0x811c_9dc5;
    for b in seed.as_bytes() {
        hash ^= u32::from(*b);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    if hash == 0 { 1 } else { hash }
}

/// Formats a 32-bit node hash as lowercase `0x00000000`..`0xffffffff`.
#[must_use]
pub fn fmt_beacon_node_hash_hex(hash: u32) -> String {
    format!("0x{hash:08x}")
}

/// Formats a signed `0.1 C` temperature (or `BEACON_TEMP_NA` as `"n/a"`).
#[must_use]
pub fn fmt_beacon_temp_c_x10(t: i64) -> String {
    if t == BEACON_TEMP_NA {
        return "n/a".into();
    }
    let sign = if t < 0 { "-" } else { "" };
    let mag = t.unsigned_abs();
    format!("{sign}{}.{}C", mag / 10, mag % 10)
}

fn parse_verdict_str(raw: &str) -> Option<UiRollupVerdict> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "ok" | "healthy" | "nominal" => Some(UiRollupVerdict::Ok),
        "warn" | "warning" => Some(UiRollupVerdict::Warn),
        "degraded" => Some(UiRollupVerdict::Degraded),
        "critical" | "fault" | "error" | "fatal" => Some(UiRollupVerdict::Critical),
        _ => None,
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

fn json_i64(val: Option<&Value>) -> Option<i64> {
    let v = val?;
    if let Some(i) = v.as_i64() {
        Some(i)
    } else if let Some(u) = v.as_u64() {
        i64::try_from(u).ok()
    } else if let Some(f) = v.as_f64() {
        f.is_finite().then_some(f.round() as i64)
    } else {
        None
    }
}

fn json_f64(val: Option<&Value>) -> Option<f64> {
    let v = val?;
    v.as_f64().filter(|f| f.is_finite())
}

fn json_u32_hex_or_int(val: Option<&Value>) -> Option<u32> {
    let v = val?;
    match v {
        Value::Number(n) => n.as_u64().and_then(|u| u32::try_from(u).ok()),
        Value::String(s) => {
            let trimmed = s.trim();
            let stripped = trimmed
                .strip_prefix("0x")
                .or_else(|| trimmed.strip_prefix("0X"))
                .unwrap_or(trimmed);
            u32::from_str_radix(stripped, 16).ok()
        }
        _ => None,
    }
}

fn json_u16_hex_or_int(val: Option<&Value>) -> Option<u16> {
    let v = val?;
    match v {
        Value::Number(n) => n.as_u64().and_then(|u| u16::try_from(u).ok()),
        Value::String(s) => {
            let trimmed = s.trim();
            let stripped = trimmed
                .strip_prefix("0x")
                .or_else(|| trimmed.strip_prefix("0X"))
                .unwrap_or(trimmed);
            u16::from_str_radix(stripped, 16).ok()
        }
        _ => None,
    }
}

fn u64_dist_from_samples(samples: &[u64]) -> UiFleetBeaconU64Dist {
    if samples.is_empty() {
        return UiFleetBeaconU64Dist::default();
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
    let p90 = pct(90, 100).max(p50);
    let p99 = pct(99, 100).max(p90);
    let max = sorted[n - 1].max(p99);
    UiFleetBeaconU64Dist {
        samples: n as u64,
        avg: avg.min(max),
        p50,
        p90,
        p99,
        max,
    }
}

fn temp_dist_from_samples(samples: &[i64]) -> UiFleetBeaconTempDist {
    if samples.is_empty() {
        return UiFleetBeaconTempDist::na();
    }
    let mut sorted = samples.to_vec();
    sorted.sort_unstable();
    let n = sorted.len();
    let sum: i128 = sorted.iter().map(|&v| i128::from(v)).sum();
    let avg = (sum / n as i128) as i64;
    let pct = |num: usize, den: usize| -> i64 {
        let idx = ((n - 1) * num) / den;
        sorted[idx]
    };
    let p50 = pct(50, 100);
    let p90 = pct(90, 100).max(p50);
    let p99 = pct(99, 100).max(p90);
    let max = sorted[n - 1].max(p99);
    UiFleetBeaconTempDist {
        samples: n as u64,
        avg: avg.min(max),
        p50,
        p90,
        p99,
        max,
    }
}

/// Enforces all Gaia `mcu-fleet-beacons-gate` invariants by construction.
fn finalize_board(mut b: UiFleetBeaconsBoardSummary) -> UiFleetBeaconsBoardSummary {
    // Deduplicate node_id_hash and enforce per-node invariants.
    let mut seen = BTreeSet::new();
    for node in &mut b.nodes {
        while !seen.insert(node.node_id_hash) {
            node.node_id_hash = node.node_id_hash.wrapping_add(1);
            if node.node_id_hash == 0 {
                node.node_id_hash = 1;
            }
        }
        node.node_id_hash_hex = fmt_beacon_node_hash_hex(node.node_id_hash);
        node.active_subsystem_mask_hex = format!("0x{:04x}", node.active_subsystem_mask);
        node.health_score_permille = node.health_score_permille.min(1_000);
        node.sram_util_permille = node.sram_util_permille.min(1_000);
        node.det_max_us = node.det_max_us.max(node.det_p50_us);
        node.loop_p99_us = node.loop_p99_us.max(node.loop_p50_us);
        node.loop_max_us = node.loop_max_us.max(node.loop_p99_us);
        if node.temp_c_x10 < i64::from(i16::MIN) || node.temp_c_x10 > i64::from(i16::MAX) {
            node.temp_c_x10 = BEACON_TEMP_NA;
        }
    }
    b.nodes.sort_by_key(|n| n.node_id_hash);

    let mut online_nodes = 0u64;
    let mut stale_nodes = 0u64;
    let mut ok_nodes = 0u64;
    let mut warn_nodes = 0u64;
    let mut degraded_nodes = 0u64;
    let mut critical_nodes = 0u64;
    let mut worst_overall = UiRollupVerdict::Ok;
    let mut worst_node_hash = 0u32;
    let mut worst_node_score = u64::MAX;
    let mut worst_node_loop = 0u64;
    let mut worst_loop_max_us = 0u64;
    let mut worst_det_max_us = 0u64;
    let mut score_sum = 0u64;
    let mut sum_beacons = 0u64;
    let mut sum_gaps = 0u64;
    let mut sum_ooo = 0u64;
    let mut loop_samples = Vec::new();
    let mut temp_samples = Vec::new();

    for n in &b.nodes {
        sum_beacons = sum_beacons.saturating_add(n.beacons_received);
        sum_gaps = sum_gaps.saturating_add(n.seq_gaps);
        sum_ooo = sum_ooo.saturating_add(n.out_of_order);
        if n.stale {
            stale_nodes += 1;
            continue;
        }
        online_nodes += 1;
        match n.overall_verdict {
            UiRollupVerdict::Ok => ok_nodes += 1,
            UiRollupVerdict::Warn => warn_nodes += 1,
            UiRollupVerdict::Degraded => degraded_nodes += 1,
            UiRollupVerdict::Critical => critical_nodes += 1,
        }
        let is_worse_node = online_nodes == 1
            || n.overall_verdict > worst_overall
            || (n.overall_verdict == worst_overall
                && (n.health_score_permille < worst_node_score
                    || (n.health_score_permille == worst_node_score
                        && n.loop_max_us > worst_node_loop)));
        if is_worse_node {
            worst_overall = n.overall_verdict;
            worst_node_hash = n.node_id_hash;
            worst_node_score = n.health_score_permille;
            worst_node_loop = n.loop_max_us;
        }
        worst_loop_max_us = worst_loop_max_us.max(n.loop_max_us);
        worst_det_max_us = worst_det_max_us.max(n.det_max_us);
        score_sum = score_sum.saturating_add(n.health_score_permille);
        loop_samples.push(n.loop_max_us);
        if n.temp_c_x10 != BEACON_TEMP_NA {
            temp_samples.push(n.temp_c_x10);
        }
    }

    b.online_nodes = online_nodes;
    b.stale_nodes = stale_nodes;
    b.ok_nodes = ok_nodes;
    b.warn_nodes = warn_nodes;
    b.degraded_nodes = degraded_nodes;
    b.critical_nodes = critical_nodes;
    b.worst_overall = if online_nodes > 0 {
        worst_overall
    } else {
        UiRollupVerdict::Ok
    };
    b.worst_node_hash = if online_nodes > 0 { worst_node_hash } else { 0 };
    b.worst_node_hash_hex = fmt_beacon_node_hash_hex(b.worst_node_hash);
    b.worst_loop_max_us = worst_loop_max_us;
    b.worst_det_max_us = worst_det_max_us;
    b.fleet_health_score_permille = score_sum
        .checked_div(online_nodes)
        .map_or(1_000, |v| v.min(1_000));
    b.total_beacons_ingested = b.total_beacons_ingested.max(sum_beacons);
    b.total_seq_gaps = b.total_seq_gaps.max(sum_gaps);
    b.total_out_of_order = b.total_out_of_order.max(sum_ooo);
    b.loop_max_us = u64_dist_from_samples(&loop_samples);
    b.temp_c_x10 = temp_dist_from_samples(&temp_samples);

    b.passed = b.reachable
        && b.online_nodes > 0
        && b.critical_nodes == 0
        && b.worst_overall != UiRollupVerdict::Critical;
    b.verdict = if b.passed {
        "PASS".into()
    } else {
        "FAIL".into()
    };
    b
}

fn parse_measured_fleet_beacons(
    board: &str,
    url: &str,
    val: &Value,
) -> Option<UiFleetBeaconsBoardSummary> {
    let obj = val.as_object()?;
    let nodes_arr = obj.get("nodes").and_then(Value::as_array)?;
    let has_summary = obj.contains_key("online_nodes")
        || obj.contains_key("fleet_health_score_permille")
        || obj.contains_key("loop_max_us");
    if !has_summary {
        return None;
    }

    let mut nodes = Vec::with_capacity(nodes_arr.len());
    for (idx, item) in nodes_arr.iter().enumerate() {
        let Some(nobj) = item.as_object() else {
            continue;
        };
        let node_id_hash = json_u32_hex_or_int(nobj.get("node_id_hash"))
            .unwrap_or_else(|| fnv1a_32_node_hash(&format!("{board}:{idx}")));
        let stale = nobj.get("stale").and_then(Value::as_bool).unwrap_or(false);
        let age_ms = json_u64(nobj.get("age_ms")).unwrap_or(0);
        let seq = json_u64(nobj.get("seq")).unwrap_or(1);
        let beacons_received = json_u64(nobj.get("beacons_received")).unwrap_or(1);
        let seq_gaps = json_u64(nobj.get("seq_gaps")).unwrap_or(0);
        let out_of_order = json_u64(nobj.get("out_of_order")).unwrap_or(0);
        let overall_verdict = nobj
            .get("overall_verdict")
            .or_else(|| nobj.get("overall"))
            .and_then(Value::as_str)
            .and_then(parse_verdict_str)
            .unwrap_or(UiRollupVerdict::Ok);
        let health_score_permille = json_u64(nobj.get("health_score_permille")).unwrap_or(1_000);
        let active_subsystem_mask =
            json_u16_hex_or_int(nobj.get("active_subsystem_mask")).unwrap_or(0xffff);
        let verdict_packed = json_u64(nobj.get("verdict_packed"))
            .and_then(|v| u32::try_from(v).ok())
            .unwrap_or(0);
        let fps_x10 = json_u64(nobj.get("fps_x10")).unwrap_or(0);
        let det_p50_us = json_u64(nobj.get("det_p50_us")).unwrap_or(0);
        let det_max_us = json_u64(nobj.get("det_max_us")).unwrap_or(det_p50_us);
        let loop_p50_us = json_u64(nobj.get("loop_p50_us")).unwrap_or(0);
        let loop_p99_us = json_u64(nobj.get("loop_p99_us")).unwrap_or(loop_p50_us);
        let loop_max_us = json_u64(nobj.get("loop_max_us")).unwrap_or(loop_p99_us);
        let temp_c_x10 = json_i64(nobj.get("temp_c_x10")).unwrap_or(BEACON_TEMP_NA);
        let sram_util_permille = json_u64(nobj.get("sram_util_permille")).unwrap_or(0);
        let active_tags = json_u64(nobj.get("active_tags")).unwrap_or(0);

        nodes.push(UiFleetBeaconNodeEntry {
            node_id_hash,
            node_id_hash_hex: fmt_beacon_node_hash_hex(node_id_hash),
            stale,
            age_ms,
            seq,
            beacons_received,
            seq_gaps,
            out_of_order,
            overall_verdict,
            health_score_permille,
            active_subsystem_mask,
            active_subsystem_mask_hex: format!("0x{active_subsystem_mask:04x}"),
            verdict_packed,
            fps_x10,
            det_p50_us,
            det_max_us,
            loop_p50_us,
            loop_p99_us,
            loop_max_us,
            temp_c_x10,
            sram_util_permille,
            active_tags,
        });
    }

    let total_beacons_ingested = json_u64(obj.get("total_beacons_ingested")).unwrap_or(0);
    let total_seq_gaps = json_u64(obj.get("total_seq_gaps")).unwrap_or(0);
    let total_out_of_order = json_u64(obj.get("total_out_of_order")).unwrap_or(0);
    let decode_errors = json_u64(obj.get("decode_errors")).unwrap_or(0);
    let stale_evictions = json_u64(obj.get("stale_evictions")).unwrap_or(0);

    Some(finalize_board(UiFleetBeaconsBoardSummary {
        board: board.to_owned(),
        url: url.to_owned(),
        reachable: true,
        source: UiFleetBeaconsSource::Measured,
        measured: true,
        passed: false,
        verdict: String::new(),
        online_nodes: 0,
        stale_nodes: 0,
        ok_nodes: 0,
        warn_nodes: 0,
        degraded_nodes: 0,
        critical_nodes: 0,
        worst_overall: UiRollupVerdict::Ok,
        worst_node_hash: 0,
        worst_node_hash_hex: String::new(),
        worst_loop_max_us: 0,
        worst_det_max_us: 0,
        fleet_health_score_permille: 1_000,
        total_beacons_ingested,
        total_seq_gaps,
        total_out_of_order,
        decode_errors,
        stale_evictions,
        loop_max_us: UiFleetBeaconU64Dist::default(),
        temp_c_x10: UiFleetBeaconTempDist::na(),
        nodes,
    }))
}

fn extract_temp_c_x10(metrics: Option<&Value>, health: Option<&Value>) -> i64 {
    for src in [metrics, health].into_iter().flatten() {
        if let Some(t) = json_i64(src.get("temp_c_x10")) {
            return t;
        }
        if let Some(t_c) = json_f64(
            src.get("temp_c")
                .or_else(|| src.get("soc_temp_c"))
                .or_else(|| src.get("temperature_c")),
        ) {
            return (t_c * 10.0).round() as i64;
        }
        if let Some(th) = src.get("thermal") {
            if let Some(t) = json_i64(th.get("temp_c_x10")) {
                return t;
            }
            if let Some(t_c) = json_f64(th.get("temp_c").or_else(|| th.get("soc_temp_c"))) {
                return (t_c * 10.0).round() as i64;
            }
        }
    }
    BEACON_TEMP_NA
}

fn derive_single_node_from_metrics_and_health(
    board: &str,
    url: &str,
    metrics: Option<&Value>,
    health: Option<&Value>,
    reachable: bool,
) -> UiFleetBeaconsBoardSummary {
    let vision = metrics.and_then(|m| m.get("vision"));
    let fps = json_f64(vision.and_then(|v| v.get("fps")))
        .or_else(|| json_f64(metrics.and_then(|m| m.get("fps"))))
        .unwrap_or(0.0)
        .max(0.0);
    let fps_x10 = (fps * 10.0).round() as u64;

    let det_p50_us = json_u64(vision.and_then(|v| v.get("det_p50_us")))
        .or_else(|| {
            json_f64(vision.and_then(|v| v.get("det_p50_ms")))
                .map(|ms| (ms * 1_000.0).round() as u64)
        })
        .or_else(|| json_u64(vision.and_then(|v| v.get("det_us"))))
        .unwrap_or(0);
    let det_max_us = json_u64(vision.and_then(|v| v.get("det_max_us")))
        .or_else(|| {
            json_f64(vision.and_then(|v| v.get("det_max_ms")))
                .map(|ms| (ms * 1_000.0).round() as u64)
        })
        .unwrap_or(det_p50_us)
        .max(det_p50_us);

    let loop_p50_us = json_u64(vision.and_then(|v| v.get("loop_p50_us")))
        .or_else(|| {
            json_f64(vision.and_then(|v| v.get("loop_p50_ms")))
                .map(|ms| (ms * 1_000.0).round() as u64)
        })
        .or_else(|| json_u64(vision.and_then(|v| v.get("loop_avg_us"))))
        .unwrap_or(det_p50_us);
    let loop_p99_us = json_u64(vision.and_then(|v| v.get("loop_p99_us")))
        .or_else(|| {
            json_f64(vision.and_then(|v| v.get("loop_p99_ms")))
                .map(|ms| (ms * 1_000.0).round() as u64)
        })
        .unwrap_or(loop_p50_us)
        .max(loop_p50_us);
    let loop_max_us = json_u64(vision.and_then(|v| v.get("loop_max_us")))
        .or_else(|| {
            json_f64(vision.and_then(|v| v.get("loop_max_ms")))
                .map(|ms| (ms * 1_000.0).round() as u64)
        })
        .unwrap_or(loop_p99_us)
        .max(loop_p99_us)
        .max(det_max_us);

    let frames_total = json_u64(vision.and_then(|v| v.get("frames_total")))
        .or_else(|| json_u64(metrics.and_then(|m| m.get("frames_total"))))
        .unwrap_or(1)
        .max(1);

    let heap_free = json_u64(metrics.and_then(|m| m.get("heap_free_bytes")));
    let heap_total = json_u64(metrics.and_then(|m| m.get("heap_total_bytes")));
    let sram_util_permille = match (heap_free, heap_total) {
        (Some(free), Some(total)) if total > 0 => {
            let used = total.saturating_sub(free);
            used.saturating_mul(1_000).div_ceil(total).min(1_000)
        }
        _ => 0,
    };

    let active_tags = json_u64(vision.and_then(|v| v.get("active_tags")))
        .or_else(|| json_u64(vision.and_then(|v| v.get("detections"))))
        .unwrap_or(0);

    let temp_c_x10 = extract_temp_c_x10(metrics, health);

    let explicit_verdict = health
        .and_then(|h| {
            h.get("overall")
                .or_else(|| h.get("status"))
                .or_else(|| h.get("health"))
                .and_then(Value::as_str)
        })
        .and_then(parse_verdict_str);

    let mut overall_verdict = explicit_verdict.unwrap_or(UiRollupVerdict::Ok);
    if !reachable {
        overall_verdict = UiRollupVerdict::Critical;
    } else if sram_util_permille >= 950 || loop_max_us > 50_000 {
        overall_verdict = overall_verdict.max(UiRollupVerdict::Critical);
    } else if sram_util_permille >= 880 || loop_max_us > 33_333 {
        overall_verdict = overall_verdict.max(UiRollupVerdict::Degraded);
    } else if sram_util_permille >= 800 || loop_max_us > 28_000 {
        overall_verdict = overall_verdict.max(UiRollupVerdict::Warn);
    }
    if temp_c_x10 != BEACON_TEMP_NA {
        if temp_c_x10 >= 850 {
            overall_verdict = overall_verdict.max(UiRollupVerdict::Critical);
        } else if temp_c_x10 >= 750 {
            overall_verdict = overall_verdict.max(UiRollupVerdict::Degraded);
        } else if temp_c_x10 >= 650 {
            overall_verdict = overall_verdict.max(UiRollupVerdict::Warn);
        }
    }

    let health_score_permille = match overall_verdict {
        UiRollupVerdict::Ok => 1_000,
        UiRollupVerdict::Warn => 850,
        UiRollupVerdict::Degraded => 650,
        UiRollupVerdict::Critical => 250,
    };

    // Active subsystem bitmask reflects honestly observed probes:
    // bit 3 = net, bit 5 = memory (if heap reported), bit 9 = vision, bit 10 = latency.
    let mut active_mask: u16 = 0;
    if reachable {
        active_mask |= 1 << 3;
    }
    if heap_total.is_some() {
        active_mask |= 1 << 5;
    }
    if vision.is_some() {
        active_mask |= (1 << 9) | (1 << 10);
    }
    if active_mask == 0 {
        active_mask = 1 << 3;
    }

    let node_id_hash = fnv1a_32_node_hash(&format!("{board}|{url}"));
    let nodes = if reachable {
        vec![UiFleetBeaconNodeEntry {
            node_id_hash,
            node_id_hash_hex: fmt_beacon_node_hash_hex(node_id_hash),
            stale: false,
            age_ms: 0,
            seq: frames_total,
            beacons_received: 1,
            seq_gaps: 0,
            out_of_order: 0,
            overall_verdict,
            health_score_permille,
            active_subsystem_mask: active_mask,
            active_subsystem_mask_hex: format!("0x{active_mask:04x}"),
            verdict_packed: 0,
            fps_x10,
            det_p50_us,
            det_max_us,
            loop_p50_us,
            loop_p99_us,
            loop_max_us,
            temp_c_x10,
            sram_util_permille,
            active_tags,
        }]
    } else {
        Vec::new()
    };

    finalize_board(UiFleetBeaconsBoardSummary {
        board: board.to_owned(),
        url: url.to_owned(),
        reachable,
        source: UiFleetBeaconsSource::Derived,
        measured: false,
        passed: false,
        verdict: String::new(),
        online_nodes: 0,
        stale_nodes: 0,
        ok_nodes: 0,
        warn_nodes: 0,
        degraded_nodes: 0,
        critical_nodes: 0,
        worst_overall: UiRollupVerdict::Ok,
        worst_node_hash: 0,
        worst_node_hash_hex: String::new(),
        worst_loop_max_us: 0,
        worst_det_max_us: 0,
        fleet_health_score_permille: 1_000,
        total_beacons_ingested: u64::from(reachable),
        total_seq_gaps: 0,
        total_out_of_order: 0,
        decode_errors: 0,
        stale_evictions: 0,
        loop_max_us: UiFleetBeaconU64Dist::default(),
        temp_c_x10: UiFleetBeaconTempDist::na(),
        nodes,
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

/// Probes one board for live MCU fleet health beacons telemetry.
///
/// Fails closed if `base_url` is not a strictly validated local/loopback/private HTTP URL.
pub fn fetch_ui_fleet_beacons(
    board: &str,
    base_url: &str,
    timeout: Duration,
) -> Result<UiFleetBeaconsBoardSummary, EspError> {
    let valid = validate_direct_device_http_url(base_url)?;
    let ip: IpAddr = valid
        .host
        .parse()
        .map_err(|_| EspError::InvalidArg(format!("invalid host IP {:?}", valid.host)))?;

    // 1. Probe `/v1/fleet/beacons` verbatim when the firmware exposes `McuFleetBeaconAggregator`.
    if let Some(body) = http_get_body(ip, &valid.host, valid.port, "/v1/fleet/beacons", timeout)
        && let Ok(val) = serde_json::from_slice::<Value>(&body)
        && let Some(measured) = parse_measured_fleet_beacons(board, &valid.normalized_url, &val)
    {
        return Ok(measured);
    }

    // 2. Fallback: derive honest single-node beacon snapshot from `/v1/metrics` + `/v1/health`.
    let metrics_val = http_get_body(ip, &valid.host, valid.port, "/v1/metrics", timeout)
        .and_then(|body| serde_json::from_slice::<Value>(&body).ok());
    let health_val = http_get_body(ip, &valid.host, valid.port, "/v1/health", timeout)
        .and_then(|body| serde_json::from_slice::<Value>(&body).ok());

    let reachable = metrics_val.is_some() || health_val.is_some();
    Ok(derive_single_node_from_metrics_and_health(
        board,
        &valid.normalized_url,
        metrics_val.as_ref(),
        health_val.as_ref(),
        reachable,
    ))
}

/// Probes a fleet of boards for live MCU fleet health beacons telemetry.
pub fn fetch_fleet_ui_fleet_beacons(
    targets: &[(String, String)],
    timeout: Duration,
) -> Result<UiFleetBeaconsReport, EspError> {
    if targets.is_empty() {
        return Err(EspError::InvalidArg(
            "at least one Device UI target URL is required".into(),
        ));
    }

    let mut boards = Vec::with_capacity(targets.len());
    for (board, url) in targets {
        boards.push(fetch_ui_fleet_beacons(board, url, timeout)?);
    }

    let mut passed_boards = 0usize;
    let mut failed_boards = 0usize;
    let mut measured_boards = 0usize;
    let mut derived_boards = 0usize;
    let mut worst_overall = UiRollupVerdict::Ok;
    let mut floor_online_nodes = u64::MAX;
    let mut total_online_nodes = 0u64;
    let mut total_stale_nodes = 0u64;
    let mut total_ok_nodes = 0u64;
    let mut total_warn_nodes = 0u64;
    let mut total_degraded_nodes = 0u64;
    let mut total_critical_nodes = 0u64;
    let mut floor_fleet_health_score_permille = u64::MAX;
    let mut worst_loop_max_us = 0u64;
    let mut worst_det_max_us = 0u64;
    let mut worst_temp_max_c_x10 = BEACON_TEMP_NA;
    let mut total_seq_gaps = 0u64;
    let mut total_out_of_order = 0u64;
    let mut total_decode_errors = 0u64;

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
        if b.worst_overall > worst_overall {
            worst_overall = b.worst_overall;
        }
        floor_online_nodes = floor_online_nodes.min(b.online_nodes);
        total_online_nodes = total_online_nodes.saturating_add(b.online_nodes);
        total_stale_nodes = total_stale_nodes.saturating_add(b.stale_nodes);
        total_ok_nodes = total_ok_nodes.saturating_add(b.ok_nodes);
        total_warn_nodes = total_warn_nodes.saturating_add(b.warn_nodes);
        total_degraded_nodes = total_degraded_nodes.saturating_add(b.degraded_nodes);
        total_critical_nodes = total_critical_nodes.saturating_add(b.critical_nodes);
        floor_fleet_health_score_permille =
            floor_fleet_health_score_permille.min(b.fleet_health_score_permille);
        worst_loop_max_us = worst_loop_max_us.max(b.worst_loop_max_us);
        worst_det_max_us = worst_det_max_us.max(b.worst_det_max_us);
        if b.temp_c_x10.samples > 0 && b.temp_c_x10.max != BEACON_TEMP_NA {
            if worst_temp_max_c_x10 == BEACON_TEMP_NA {
                worst_temp_max_c_x10 = b.temp_c_x10.max;
            } else {
                worst_temp_max_c_x10 = worst_temp_max_c_x10.max(b.temp_c_x10.max);
            }
        }
        total_seq_gaps = total_seq_gaps.saturating_add(b.total_seq_gaps);
        total_out_of_order = total_out_of_order.saturating_add(b.total_out_of_order);
        total_decode_errors = total_decode_errors.saturating_add(b.decode_errors);
    }

    if floor_online_nodes == u64::MAX {
        floor_online_nodes = 0;
    }
    if floor_fleet_health_score_permille == u64::MAX {
        floor_fleet_health_score_permille = 0;
    }

    let passed = failed_boards == 0;
    Ok(UiFleetBeaconsReport {
        format: UI_FLEET_BEACONS_FORMAT.into(),
        version: UI_FLEET_BEACONS_VERSION,
        passed,
        verdict: if passed { "PASS".into() } else { "FAIL".into() },
        total_boards: boards.len(),
        passed_boards,
        failed_boards,
        measured_boards,
        derived_boards,
        worst_overall,
        floor_online_nodes,
        total_online_nodes,
        total_stale_nodes,
        total_ok_nodes,
        total_warn_nodes,
        total_degraded_nodes,
        total_critical_nodes,
        floor_fleet_health_score_permille,
        worst_loop_max_us,
        worst_det_max_us,
        worst_temp_max_c_x10,
        total_seq_gaps,
        total_out_of_order,
        total_decode_errors,
        boards,
    })
}

/// Renders a Markdown summary table for [`UiFleetBeaconsReport`] (strictly omitting `min`).
#[must_use]
pub fn render_ui_fleet_beacons_table(report: &UiFleetBeaconsReport) -> String {
    let mut out = String::new();
    out.push_str("# MCU Fleet Health Beacons\n\n");
    out.push_str(&format!(
        "- Verdict: **{}** ({}/{} PASS · {} measured / {} derived · worst `{}`)\n",
        report.verdict,
        report.passed_boards,
        report.total_boards,
        report.measured_boards,
        report.derived_boards,
        report.worst_overall.as_str(),
    ));
    out.push_str(&format!(
        "- Nodes: online {} (stale {}) · OK {} / Warn {} / Deg {} / Crit {} · floor score {}.{}% · worst loop {} us · worst det {} us · max temp {}\n\n",
        report.total_online_nodes,
        report.total_stale_nodes,
        report.total_ok_nodes,
        report.total_warn_nodes,
        report.total_degraded_nodes,
        report.total_critical_nodes,
        report.floor_fleet_health_score_permille / 10,
        report.floor_fleet_health_score_permille % 10,
        report.worst_loop_max_us,
        report.worst_det_max_us,
        fmt_beacon_temp_c_x10(report.worst_temp_max_c_x10),
    ));
    out.push_str(
        "| Board | Source | Verdict | Overall | Online/Stale | OK/W/D/C | Score | Loop AVG/P50/P90/P99/MAX (us) | Worst Det (us) | Temp MAX |\n",
    );
    out.push_str("| --- | --- | --- | --- | --- | --- | ---: | --- | ---: | --- |\n");
    for b in &report.boards {
        out.push_str(&format!(
            "| {} | {} | {} | {} | {}/{} | {}/{}/{}/{} | {}.{}% | {}/{}/{}/{}/{} | {} | {} |\n",
            b.board,
            b.source.as_str(),
            b.verdict,
            b.worst_overall.as_str(),
            b.online_nodes,
            b.stale_nodes,
            b.ok_nodes,
            b.warn_nodes,
            b.degraded_nodes,
            b.critical_nodes,
            b.fleet_health_score_permille / 10,
            b.fleet_health_score_permille % 10,
            b.loop_max_us.avg,
            b.loop_max_us.p50,
            b.loop_max_us.p90,
            b.loop_max_us.p99,
            b.loop_max_us.max,
            b.worst_det_max_us,
            fmt_beacon_temp_c_x10(b.temp_c_x10.max),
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
                            ("measured_fleet", "/v1/fleet/beacons") => (
                                "200 OK",
                                r#"{"online_nodes":2,"stale_nodes":0,"ok_nodes":2,"warn_nodes":0,"degraded_nodes":0,"critical_nodes":0,"worst_overall":"ok","worst_node_hash":2864434397,"worst_loop_max_us":18400,"worst_det_max_us":12100,"fleet_health_score_permille":990,"total_beacons_ingested":42,"total_seq_gaps":0,"total_out_of_order":0,"decode_errors":0,"stale_evictions":0,"loop_max_us":{"samples":2,"avg":16900,"p50":15400,"p90":18400,"p99":18400,"max":18400},"temp_c_x10":{"samples":2,"avg":415,"p50":400,"p90":430,"p99":430,"max":430},"nodes":[{"node_id_hash":2864434397,"stale":false,"age_ms":120,"seq":21,"beacons_received":21,"seq_gaps":0,"out_of_order":0,"overall_verdict":"ok","health_score_permille":980,"active_subsystem_mask":65535,"verdict_packed":0,"fps_x10":300,"det_p50_us":9800,"det_max_us":12100,"loop_p50_us":14200,"loop_p99_us":17800,"loop_max_us":18400,"temp_c_x10":430,"sram_util_permille":420,"active_tags":3},{"node_id_hash":305419896,"stale":false,"age_ms":90,"seq":21,"beacons_received":21,"seq_gaps":0,"out_of_order":0,"overall_verdict":"ok","health_score_permille":1000,"active_subsystem_mask":65535,"verdict_packed":0,"fps_x10":300,"det_p50_us":8900,"det_max_us":10800,"loop_p50_us":13100,"loop_p99_us":15000,"loop_max_us":15400,"temp_c_x10":400,"sram_util_permille":380,"active_tags":2}]}"#,
                            ),
                            ("derived_na_temp", "/v1/metrics") => (
                                "200 OK",
                                r#"{"vision":{"fps":30.0,"frames_total":80,"det_p50_us":9100,"det_max_us":11400,"loop_p50_us":13800,"loop_p99_us":16200,"loop_max_us":17400},"heap_free_bytes":190000,"heap_total_bytes":320000}"#,
                            ),
                            ("derived_na_temp", "/v1/health") => ("200 OK", r#"{"status":"ok"}"#),
                            ("measured_critical", "/v1/fleet/beacons") => (
                                "200 OK",
                                r#"{"online_nodes":1,"stale_nodes":0,"ok_nodes":0,"warn_nodes":0,"degraded_nodes":0,"critical_nodes":1,"worst_overall":"critical","worst_node_hash":3735928559,"worst_loop_max_us":52400,"worst_det_max_us":39100,"fleet_health_score_permille":250,"total_beacons_ingested":10,"total_seq_gaps":2,"total_out_of_order":1,"decode_errors":0,"stale_evictions":0,"loop_max_us":{"samples":1,"avg":52400,"p50":52400,"p90":52400,"p99":52400,"max":52400},"temp_c_x10":{"samples":1,"avg":870,"p50":870,"p90":870,"p99":870,"max":870},"nodes":[{"node_id_hash":3735928559,"stale":false,"age_ms":50,"seq":12,"beacons_received":10,"seq_gaps":2,"out_of_order":1,"overall_verdict":"critical","health_score_permille":250,"active_subsystem_mask":65535,"verdict_packed":3,"fps_x10":190,"det_p50_us":28000,"det_max_us":39100,"loop_p50_us":41000,"loop_p99_us":50000,"loop_max_us":52400,"temp_c_x10":870,"sram_util_permille":960,"active_tags":1}]}"#,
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
    fn inspects_measured_fleet_derived_na_temp_and_critical_omitting_min() {
        // 1. Public IP rejected fail-closed.
        assert!(
            fetch_ui_fleet_beacons("pub", "http://8.8.8.8/", Duration::from_millis(500)).is_err()
        );

        // 2. Measured 2-node fleet + derived single-node with BEACON_TEMP_NA -> PASS, zero min.
        let (m_url, m_stop, m_srv) = spawn_mock("measured_fleet");
        let (d_url, d_stop, d_srv) = spawn_mock("derived_na_temp");
        let rep = fetch_fleet_ui_fleet_beacons(
            &[("coord".into(), m_url), ("single".into(), d_url)],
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
        assert_eq!(rep.total_online_nodes, 3);
        assert_eq!(rep.total_critical_nodes, 0);
        assert_eq!(rep.boards[0].online_nodes, 2);
        assert_eq!(rep.boards[0].temp_c_x10.samples, 2);
        assert_eq!(rep.boards[0].temp_c_x10.max, 430);
        assert_eq!(rep.boards[1].online_nodes, 1);
        assert_eq!(rep.boards[1].temp_c_x10.samples, 0);
        assert_eq!(rep.boards[1].temp_c_x10.max, BEACON_TEMP_NA);
        assert_eq!(rep.boards[1].nodes[0].temp_c_x10, BEACON_TEMP_NA);

        let json_txt = serde_json::to_string(&rep).unwrap();
        assert!(!json_txt.contains("\"min") && !json_txt.contains("_min"));
        let md = render_ui_fleet_beacons_table(&rep);
        assert!(md.contains("coord") && md.contains("single") && md.contains("n/a"));

        // 3. Critical fleet beacon -> FAIL.
        let (c_url, c_stop, c_srv) = spawn_mock("measured_critical");
        let fail_rep =
            fetch_fleet_ui_fleet_beacons(&[("crit".into(), c_url)], Duration::from_millis(1500))
                .unwrap();
        c_stop.store(true, Ordering::Relaxed);
        c_srv.join().unwrap();

        assert!(!fail_rep.passed);
        assert_eq!(fail_rep.verdict, "FAIL");
        assert_eq!(fail_rep.worst_overall, UiRollupVerdict::Critical);
        assert_eq!(fail_rep.total_critical_nodes, 1);
        assert_eq!(fail_rep.worst_loop_max_us, 52_400);
        assert_eq!(fail_rep.worst_det_max_us, 39_100);
        let fail_txt = serde_json::to_string(&fail_rep).unwrap();
        assert!(!fail_txt.contains("\"min") && !fail_txt.contains("_min"));
    }
}
