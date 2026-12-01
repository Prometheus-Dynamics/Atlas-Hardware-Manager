//! Live MCU 7-Domain Full-Fleet Health Rollup probe & Gaia gate exporter
//! (`atlas.esp-ui-full-fleet-health` v1).
//!
//! Aligned directly with Daedalus `McuFullFleetHealthRollup` /
//! `write_full_fleet_health_json` (`/v1/fleet/full-health`, commit `dd9d2adb`) and Gaia
//! `gaia.report.mcu-full-fleet-health-gate` (51/51, commit `6ef801b1`):
//! - Probes `GET /v1/fleet/full-health` verbatim (`source = "measured"`), fail-closed on
//!   forbidden `min` / `min_*` / `*_min` keys, `nominal + degraded + faulted + stale != total_nodes`,
//!   `union_active_domain_mask > 0x7F`, `domain_capacity != 7`, empty-fleet & score-bound
//!   invariants, and `overall`/`worst_node_id`/`worst_domain`/`fleet_full_score_permille`/
//!   `total_fleet_faults` parity.
//! - When `/v1/fleet/full-health` is absent, derives an honest single-node full-fleet rollup
//!   (`source = "derived"`) from `GET /v1/metrics`, `GET /v1/health`, and `GET /v1/logs`,
//!   preserving all Gaia invariants and strictly omitting any `min` keys.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::EspError;
use crate::tunnel::validate_direct_device_http_url;

/// Schema identifier of [`UiFullFleetHealthReport`].
pub const UI_FULL_FLEET_HEALTH_FORMAT: &str = "atlas.esp-ui-full-fleet-health";
/// Schema version of [`UiFullFleetHealthReport`].
pub const UI_FULL_FLEET_HEALTH_VERSION: u32 = 1;
/// Default per-request HTTP timeout in milliseconds for `esp ui-full-fleet-health`.
pub const DEFAULT_UI_FULL_FLEET_HEALTH_TIMEOUT_MS: u64 = 2_000;
/// Canonical full-node domain capacity (`7`).
pub const FULL_FLEET_DOMAIN_COUNT: u8 = 7;
/// Full 7-domain union bitmask (`0x7F`).
pub const FULL_FLEET_DOMAIN_MASK_ALL: u8 = 0x7F;
/// Maximum ASCII byte length of a Daedalus/Gaia `worst_node_id` (`8`).
pub const FULL_FLEET_NODE_ID_LEN: usize = 8;
/// Default Gaia policy floor on `fleet_full_score_permille` (`850`).
pub const DEFAULT_FULL_FLEET_REQUIRED_SCORE_PERMILLE: u16 = 850;
/// Default Gaia policy floor on `total_nodes` (`1`).
pub const DEFAULT_FULL_FLEET_REQUIRED_TOTAL_NODES: u8 = 1;
/// Default Gaia policy floor on `union_active_domains` (`7`).
pub const DEFAULT_FULL_FLEET_REQUIRED_UNION_ACTIVE_DOMAINS: u8 = 7;

/// Canonical 7 full-node health domain names in bitmask order (`0..=6`).
pub const FULL_FLEET_DOMAIN_NAMES: [&str; 7] = [
    "vision",
    "media",
    "runtime",
    "platform",
    "ops",
    "reliability",
    "peripherals",
];

const MAX_HTTP_RESPONSE_BYTES: usize = 256 * 1024;
const DERIVED_DEGRADED_PENALTY: u16 = 120;
const DERIVED_FAULTED_PENALTY: u16 = 350;

/// Provenance of a board's full-fleet health summary.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiFullFleetHealthSource {
    /// Verbatim from the board's `GET /v1/fleet/full-health` endpoint.
    Measured,
    /// Honest single-node rollup derived from `/v1/metrics`, `/v1/health`, and `/v1/logs`.
    Derived,
}

impl UiFullFleetHealthSource {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Measured => "measured",
            Self::Derived => "derived",
        }
    }
}

/// Unified three-level full-fleet health verdict (`Nominal | Degraded | Faulted`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiFullFleetHealthVerdict {
    #[default]
    Nominal,
    Degraded,
    Faulted,
}

impl UiFullFleetHealthVerdict {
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

/// Per-board evaluated 7-domain full-fleet health summary.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiFullFleetHealthBoardSummary {
    pub url: String,
    pub target: String,
    pub source: UiFullFleetHealthSource,
    pub ok: bool,
    pub overall: UiFullFleetHealthVerdict,
    pub worst_node_id: String,
    pub worst_domain: String,
    pub now_ms: u32,
    pub total_nodes: u8,
    pub active_nodes: u8,
    pub nominal_nodes: u8,
    pub degraded_nodes: u8,
    pub faulted_nodes: u8,
    pub stale_nodes: u8,
    pub fleet_full_score_permille: u16,
    pub total_fleet_faults: u32,
    pub union_active_domain_mask: u8,
    pub union_active_domains: u8,
    pub domain_capacity: u8,
    pub note: Option<String>,
    pub issues: Vec<String>,
}

/// Fleet-wide live 7-domain full-fleet health report (`atlas.esp-ui-full-fleet-health` v1).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiFullFleetHealthReport {
    pub format: String,
    pub version: u32,
    pub ok: bool,
    pub board_count: usize,
    pub passing_boards: usize,
    pub failing_boards: usize,
    pub worst_overall: UiFullFleetHealthVerdict,
    pub worst_node_id: String,
    pub worst_domain: String,
    pub floor_fleet_full_score_permille: u16,
    pub floor_total_nodes: u8,
    pub floor_union_active_domains: u8,
    pub total_nodes: u32,
    pub total_active_nodes: u32,
    pub total_nominal_nodes: u32,
    pub total_degraded_nodes: u32,
    pub total_faulted_nodes: u32,
    pub total_stale_nodes: u32,
    pub worst_degraded_nodes: u8,
    pub worst_faulted_nodes: u8,
    pub worst_stale_nodes: u8,
    pub total_fleet_faults: u64,
    pub worst_board_fleet_faults: u32,
    pub boards: Vec<UiFullFleetHealthBoardSummary>,
}

/// Fetches a single board's 7-domain full-fleet health rollup (probing
/// `/v1/fleet/full-health` verbatim first, then deriving an honest single-node rollup from
/// `/v1/metrics` + `/v1/health` + `/v1/logs`).
///
/// Rejects empty or public / non-local HTTP URLs fail-closed.
pub fn fetch_ui_full_fleet_health(
    label: &str,
    url: &str,
    timeout: Duration,
) -> Result<UiFullFleetHealthBoardSummary, EspError> {
    let trimmed = url.trim().trim_end_matches('/').to_string();
    if trimmed.is_empty() {
        return Err(EspError::InvalidArg(
            "ui-full-fleet-health requires a non-empty device URL".into(),
        ));
    }
    let valid = validate_direct_device_http_url(&trimmed)?;
    let fallback_target = if label.trim().is_empty() {
        target_label_from_url(&valid.normalized_url)
    } else {
        label.trim().to_string()
    };
    Ok(probe_board_full_fleet_health(
        &valid.normalized_url,
        &fallback_target,
        timeout,
    ))
}

/// Fetches 7-domain full-fleet health summaries across a labeled list of local/LAN Device UI
/// targets and aggregates them into a deterministic [`UiFullFleetHealthReport`].
///
/// Rejects empty URL lists and public / non-local HTTP URLs fail-closed.
pub fn fetch_fleet_ui_full_fleet_health(
    targets: &[(String, String)],
    timeout: Duration,
) -> Result<UiFullFleetHealthReport, EspError> {
    if targets.is_empty() {
        return Err(EspError::InvalidArg(
            "ui-full-fleet-health requires at least one device URL".into(),
        ));
    }

    let mut validated: Vec<(String, String)> = Vec::with_capacity(targets.len());
    for (label, raw) in targets {
        let trimmed = raw.trim().trim_end_matches('/');
        if trimmed.is_empty() {
            return Err(EspError::InvalidArg(
                "ui-full-fleet-health received an empty device URL".into(),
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

    let boards: Vec<UiFullFleetHealthBoardSummary> = std::thread::scope(|s| {
        let handles: Vec<_> = validated
            .iter()
            .map(|(target, u)| s.spawn(move || probe_board_full_fleet_health(u, target, timeout)))
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().expect("full-fleet health worker thread"))
            .collect()
    });

    Ok(summarize_full_fleet_health_report(boards))
}

/// Aggregates per-board 7-domain full-fleet health summaries into a deterministic
/// [`UiFullFleetHealthReport`].
#[must_use]
pub fn summarize_full_fleet_health_report(
    boards: Vec<UiFullFleetHealthBoardSummary>,
) -> UiFullFleetHealthReport {
    let board_count = boards.len();
    let passing_boards = boards.iter().filter(|b| b.ok).count();
    let failing_boards = board_count.saturating_sub(passing_boards);

    let mut worst_overall = UiFullFleetHealthVerdict::Nominal;
    let mut worst_overall_rank = 0u8;
    let mut worst_node_id = "none".to_string();
    let mut worst_domain = "none".to_string();
    let mut worst_score_tie = u16::MAX;
    let mut floor_fleet_full_score_permille = u16::MAX;
    let mut floor_total_nodes = u8::MAX;
    let mut floor_union_active_domains = u8::MAX;
    let mut total_nodes = 0u32;
    let mut total_active_nodes = 0u32;
    let mut total_nominal_nodes = 0u32;
    let mut total_degraded_nodes = 0u32;
    let mut total_faulted_nodes = 0u32;
    let mut total_stale_nodes = 0u32;
    let mut worst_degraded_nodes = 0u8;
    let mut worst_faulted_nodes = 0u8;
    let mut worst_stale_nodes = 0u8;
    let mut total_fleet_faults = 0u64;
    let mut worst_board_fleet_faults = 0u32;

    for b in &boards {
        let rank = b.overall.rank();
        if rank > worst_overall_rank
            || (rank == worst_overall_rank
                && rank > 0
                && (worst_node_id == "none" || b.fleet_full_score_permille < worst_score_tie))
        {
            worst_overall_rank = rank;
            worst_overall = b.overall;
            worst_node_id = b.worst_node_id.clone();
            worst_domain = b.worst_domain.clone();
            worst_score_tie = b.fleet_full_score_permille;
        }
        floor_fleet_full_score_permille =
            floor_fleet_full_score_permille.min(b.fleet_full_score_permille);
        floor_total_nodes = floor_total_nodes.min(b.total_nodes);
        floor_union_active_domains = floor_union_active_domains.min(b.union_active_domains);
        total_nodes = total_nodes.saturating_add(u32::from(b.total_nodes));
        total_active_nodes = total_active_nodes.saturating_add(u32::from(b.active_nodes));
        total_nominal_nodes = total_nominal_nodes.saturating_add(u32::from(b.nominal_nodes));
        total_degraded_nodes = total_degraded_nodes.saturating_add(u32::from(b.degraded_nodes));
        total_faulted_nodes = total_faulted_nodes.saturating_add(u32::from(b.faulted_nodes));
        total_stale_nodes = total_stale_nodes.saturating_add(u32::from(b.stale_nodes));
        worst_degraded_nodes = worst_degraded_nodes.max(b.degraded_nodes);
        worst_faulted_nodes = worst_faulted_nodes.max(b.faulted_nodes);
        worst_stale_nodes = worst_stale_nodes.max(b.stale_nodes);
        total_fleet_faults = total_fleet_faults.saturating_add(u64::from(b.total_fleet_faults));
        worst_board_fleet_faults = worst_board_fleet_faults.max(b.total_fleet_faults);
    }

    if board_count == 0 {
        floor_fleet_full_score_permille = 0;
        floor_total_nodes = 0;
        floor_union_active_domains = 0;
    }

    let ok = board_count > 0 && failing_boards == 0;

    UiFullFleetHealthReport {
        format: UI_FULL_FLEET_HEALTH_FORMAT.into(),
        version: UI_FULL_FLEET_HEALTH_VERSION,
        ok,
        board_count,
        passing_boards,
        failing_boards,
        worst_overall,
        worst_node_id,
        worst_domain,
        floor_fleet_full_score_permille,
        floor_total_nodes,
        floor_union_active_domains,
        total_nodes,
        total_active_nodes,
        total_nominal_nodes,
        total_degraded_nodes,
        total_faulted_nodes,
        total_stale_nodes,
        worst_degraded_nodes,
        worst_faulted_nodes,
        worst_stale_nodes,
        total_fleet_faults,
        worst_board_fleet_faults,
        boards,
    }
}

/// Renders [`UiFullFleetHealthReport`] as a deterministic Markdown table.
#[must_use]
pub fn render_ui_full_fleet_health_markdown(report: &UiFullFleetHealthReport) -> String {
    use std::fmt::Write as _;

    let mut out = String::new();
    let _ = writeln!(
        out,
        "# MCU 7-Domain Full-Fleet Health (`{}`)",
        report.format
    );
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "- Verdict: **{}** ({}/{} targets passing, overall `{}`)",
        if report.ok { "PASS" } else { "FAIL" },
        report.passing_boards,
        report.board_count,
        report.worst_overall.as_str()
    );
    let _ = writeln!(
        out,
        "- Fleet full score floor: **{}.{}%** | nodes floor: **{}** (totals: {}N/{}D/{}F/{}S of {}) | union domains floor: **{}/7** | total faults: **{}** | worst node: `{}` | worst domain: `{}`",
        report.floor_fleet_full_score_permille / 10,
        report.floor_fleet_full_score_permille % 10,
        report.floor_total_nodes,
        report.total_nominal_nodes,
        report.total_degraded_nodes,
        report.total_faulted_nodes,
        report.total_stale_nodes,
        report.total_nodes,
        report.floor_union_active_domains,
        report.total_fleet_faults,
        report.worst_node_id,
        report.worst_domain
    );
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "| Target | Source | Overall | Fleet Score | Nodes (N/D/F/S) | Active | Union Mask | Faults | Worst Node | Worst Domain | Status |"
    );
    let _ = writeln!(
        out,
        "| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |"
    );
    for b in &report.boards {
        let _ = writeln!(
            out,
            "| `{}` | `{}` | `{}` | {}.{}% | {}/{}/{}/{} ({}) | {}/{} | `0x{:02x}` ({}/{}) | {} | `{}` | `{}` | {} |",
            b.target,
            b.source.as_str(),
            b.overall.as_str(),
            b.fleet_full_score_permille / 10,
            b.fleet_full_score_permille % 10,
            b.nominal_nodes,
            b.degraded_nodes,
            b.faulted_nodes,
            b.stale_nodes,
            b.total_nodes,
            b.active_nodes,
            b.total_nodes,
            b.union_active_domain_mask,
            b.union_active_domains,
            b.domain_capacity,
            b.total_fleet_faults,
            b.worst_node_id,
            b.worst_domain,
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

fn looks_like_full_fleet_health_payload(val: &Value) -> bool {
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
    map.contains_key("fleet_full_score_permille")
        || map.contains_key("total_nodes")
        || map.contains_key("union_active_domain_mask")
        || map.contains_key("worst_node_id")
}

fn probe_board_full_fleet_health(
    url: &str,
    fallback_target: &str,
    timeout: Duration,
) -> UiFullFleetHealthBoardSummary {
    match http_get_json_status(url, "/v1/fleet/full-health", timeout) {
        Ok((200, val)) if looks_like_full_fleet_health_payload(&val) => {
            match parse_measured_full_fleet_health(url, fallback_target, &val) {
                Ok(summary) => return summary,
                Err(reason) => {
                    return failing_board_summary(
                        url,
                        fallback_target,
                        UiFullFleetHealthSource::Measured,
                        format!("/v1/fleet/full-health invalid: {reason}"),
                    );
                }
            }
        }
        Ok((status, _)) if status != 200 && status != 404 && status != 405 && status != 501 => {
            return failing_board_summary(
                url,
                fallback_target,
                UiFullFleetHealthSource::Measured,
                format!("/v1/fleet/full-health returned HTTP {status}"),
            );
        }
        Ok(_) | Err(_) => {}
    }

    derive_board_full_fleet_health(url, fallback_target, timeout)
}

fn parse_measured_full_fleet_health(
    url: &str,
    fallback_target: &str,
    val: &Value,
) -> Result<UiFullFleetHealthBoardSummary, String> {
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
        .ok_or_else(|| "full-fleet health payload must be a JSON object".to_string())?;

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

    let overall_raw = req_str(obj, "overall")?;
    let overall = UiFullFleetHealthVerdict::parse_strict(overall_raw).ok_or_else(|| {
        format!("invalid overall `{overall_raw}` (expected nominal|degraded|faulted)")
    })?;

    let worst_node_id = req_str(obj, "worst_node_id")?.to_string();
    if !is_valid_node_id(&worst_node_id) {
        return Err(format!(
            "invalid worst_node_id `{worst_node_id}` (expected none or 1..=8 lowercase [a-z0-9_-])"
        ));
    }

    let worst_domain = req_str(obj, "worst_domain")?.to_string();
    if worst_domain != "none" && !FULL_FLEET_DOMAIN_NAMES.contains(&worst_domain.as_str()) {
        return Err(format!(
            "invalid worst_domain `{worst_domain}` (expected none|vision|media|runtime|platform|ops|reliability|peripherals)"
        ));
    }

    let now_ms = req_u32(obj, "now_ms")?;
    let total_nodes = req_u8(obj, "total_nodes")?;
    let nominal_nodes = req_u8(obj, "nominal_nodes")?;
    let degraded_nodes = req_u8(obj, "degraded_nodes")?;
    let faulted_nodes = req_u8(obj, "faulted_nodes")?;
    let stale_nodes = req_u8(obj, "stale_nodes")?;
    let fleet_full_score_permille = req_u16(obj, "fleet_full_score_permille")?;
    let total_fleet_faults = req_u32(obj, "total_fleet_faults")?;
    let union_active_domain_mask = req_mask_u8(obj, "union_active_domain_mask")?;
    if union_active_domain_mask > FULL_FLEET_DOMAIN_MASK_ALL {
        return Err(format!(
            "union_active_domain_mask 0x{union_active_domain_mask:02x} exceeds 7-domain range 0x7F"
        ));
    }
    let union_active_domains = union_active_domain_mask.count_ones() as u8;

    let domain_capacity = match obj.get("domain_capacity") {
        Some(v) => {
            let raw = v
                .as_u64()
                .ok_or_else(|| "`domain_capacity` must be an integer".to_string())?;
            let cap = u8::try_from(raw)
                .map_err(|_| format!("`domain_capacity` {raw} out of u8 range"))?;
            if cap != FULL_FLEET_DOMAIN_COUNT {
                return Err(format!(
                    "`domain_capacity` is {cap} (expected {FULL_FLEET_DOMAIN_COUNT})"
                ));
            }
            cap
        }
        None => FULL_FLEET_DOMAIN_COUNT,
    };

    if fleet_full_score_permille > 1_000 {
        return Err(format!(
            "fleet_full_score_permille {fleet_full_score_permille} exceeds 1000"
        ));
    }

    // Strict node count parity: nominal + degraded + faulted + stale == total_nodes.
    let sum_nodes = u16::from(nominal_nodes)
        + u16::from(degraded_nodes)
        + u16::from(faulted_nodes)
        + u16::from(stale_nodes);
    if sum_nodes != u16::from(total_nodes) {
        return Err(format!(
            "nominal_nodes({nominal_nodes}) + degraded_nodes({degraded_nodes}) + faulted_nodes({faulted_nodes}) + stale_nodes({stale_nodes}) = {sum_nodes} != total_nodes({total_nodes})"
        ));
    }
    let active_nodes = total_nodes - stale_nodes;

    // Empty-fleet & score-bound invariants matching Daedalus `summary_at` & Gaia 51/51.
    if total_nodes == 0 {
        if union_active_domain_mask != 0 {
            return Err(format!(
                "union_active_domain_mask is 0x{union_active_domain_mask:02x} with total_nodes=0 (expected 0x00)"
            ));
        }
        if fleet_full_score_permille != 1_000 {
            return Err(format!(
                "fleet_full_score_permille is {fleet_full_score_permille} with total_nodes=0 (expected 1000)"
            ));
        }
        if total_fleet_faults != 0 {
            return Err(format!(
                "total_fleet_faults is {total_fleet_faults} with total_nodes=0 (expected 0)"
            ));
        }
    } else {
        let upper_possible_score =
            ((u32::from(active_nodes) * 1_000) / u32::from(total_nodes)) as u16;
        if fleet_full_score_permille > upper_possible_score {
            return Err(format!(
                "fleet_full_score_permille {fleet_full_score_permille} exceeds upper bound {upper_possible_score} for {active_nodes}/{total_nodes} active nodes"
            ));
        }
        let lower_possible_score =
            ((u32::from(nominal_nodes) * 1_000) / u32::from(total_nodes)) as u16;
        if fleet_full_score_permille < lower_possible_score {
            return Err(format!(
                "fleet_full_score_permille {fleet_full_score_permille} is below lower bound {lower_possible_score} for {nominal_nodes}/{total_nodes} nominal nodes"
            ));
        }
        if stale_nodes == total_nodes && total_fleet_faults != 0 {
            return Err(format!(
                "total_fleet_faults is {total_fleet_faults} when all {total_nodes} nodes are stale (expected 0)"
            ));
        }
    }

    // Strict `overall` verdict parity matching Daedalus `classify_fleet`.
    let expected_overall = classify_fleet(total_nodes, degraded_nodes, faulted_nodes, stale_nodes);
    if overall != expected_overall {
        return Err(format!(
            "overall `{}` contradicts node counts ({nominal_nodes}N/{degraded_nodes}D/{faulted_nodes}F/{stale_nodes}S of {total_nodes} -> `{}`)",
            overall.as_str(),
            expected_overall.as_str()
        ));
    }

    // Strict `worst_node_id` & `worst_domain` parity matching Daedalus `summary_at`.
    let has_non_nominal = degraded_nodes > 0 || faulted_nodes > 0 || stale_nodes > 0;
    if !has_non_nominal {
        if worst_node_id != "none" {
            return Err(format!(
                "worst_node_id is `{worst_node_id}` with zero degraded/faulted/stale nodes (expected `none`)"
            ));
        }
        if worst_domain != "none" {
            return Err(format!(
                "worst_domain is `{worst_domain}` with zero degraded/faulted/stale nodes (expected `none`)"
            ));
        }
    } else {
        if worst_node_id == "none" {
            return Err(format!(
                "worst_node_id is `none` despite non-nominal nodes ({degraded_nodes}D/{faulted_nodes}F/{stale_nodes}S)"
            ));
        }
        if stale_nodes == 0 && worst_domain == "none" {
            return Err(format!(
                "worst_domain is `none` despite non-stale degraded/faulted nodes ({degraded_nodes}D/{faulted_nodes}F)"
            ));
        }
    }

    let issues = evaluate_policy_issues(
        overall,
        &worst_node_id,
        &worst_domain,
        total_nodes,
        degraded_nodes,
        faulted_nodes,
        stale_nodes,
        fleet_full_score_permille,
        total_fleet_faults,
        union_active_domains,
    );
    let ok = issues.is_empty();

    Ok(UiFullFleetHealthBoardSummary {
        url: url.to_string(),
        target,
        source: UiFullFleetHealthSource::Measured,
        ok,
        overall,
        worst_node_id,
        worst_domain,
        now_ms,
        total_nodes,
        active_nodes,
        nominal_nodes,
        degraded_nodes,
        faulted_nodes,
        stale_nodes,
        fleet_full_score_permille,
        total_fleet_faults,
        union_active_domain_mask,
        union_active_domains,
        domain_capacity,
        note: None,
        issues,
    })
}

fn derive_board_full_fleet_health(
    url: &str,
    fallback_target: &str,
    timeout: Duration,
) -> UiFullFleetHealthBoardSummary {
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
            UiFullFleetHealthSource::Derived,
            "board did not answer /v1/fleet/full-health, /v1/metrics, /v1/health, or /v1/logs"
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

    let now_ms = extract_uptime_ms(health.as_ref())
        .or_else(|| extract_uptime_ms(metrics.as_ref()))
        .unwrap_or(0);

    let log_lines = extract_log_lines(logs.as_ref());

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

    let frames_err = metrics
        .as_ref()
        .and_then(|m| json_u32(m, &["frames_err", "frame_errors"]))
        .unwrap_or(0);
    let loop_p99_ms = metrics
        .as_ref()
        .and_then(|m| json_f64(m, &["loop_p99_ms", "p99_ms"]))
        .unwrap_or(0.0);
    let loop_max_ms = metrics
        .as_ref()
        .and_then(|m| json_f64(m, &["loop_max_ms", "max_ms"]))
        .unwrap_or(0.0);
    let heap_free_bytes = metrics
        .as_ref()
        .and_then(|m| json_u64(m, &["heap_free_bytes", "free_heap_bytes"]))
        .unwrap_or(200_000);
    let cpu_temp_c = metrics
        .as_ref()
        .and_then(|m| json_f64(m, &["cpu_temp_c", "temp_c"]))
        .unwrap_or(45.0);

    let mut vision_faults = frames_err;
    let mut media_faults = 0u32;
    let mut runtime_faults = 0u32;
    let mut platform_faults = 0u32;
    let mut ops_faults = 0u32;
    let mut reliability_faults = 0u32;
    let mut peripherals_faults = 0u32;

    for line in &log_lines {
        let lower = line.to_ascii_lowercase();
        if (lower.contains("camera") || lower.contains("vision"))
            && (lower.contains("fault") || lower.contains("error") || lower.contains("fail"))
        {
            vision_faults = vision_faults.saturating_add(1);
        }
        if (lower.contains("media")
            || lower.contains("jpeg")
            || lower.contains("display")
            || lower.contains("underrun"))
            && (lower.contains("fault") || lower.contains("error") || lower.contains("underrun"))
        {
            media_faults = media_faults.saturating_add(1);
        }
        if (lower.contains("runtime") || lower.contains("frame gap") || lower.contains("deadline"))
            && (lower.contains("fault") || lower.contains("error") || lower.contains("miss"))
        {
            runtime_faults = runtime_faults.saturating_add(1);
        }
        if (lower.contains("alloc") || lower.contains("isr") || lower.contains("oom"))
            && (lower.contains("fail") || lower.contains("overrun") || lower.contains("fault"))
        {
            platform_faults = platform_faults.saturating_add(1);
        }
        if lower.contains("brownout")
            || (lower.contains("net") && lower.contains("conflict"))
            || (lower.contains("timesync") && lower.contains("fault"))
        {
            ops_faults = ops_faults.saturating_add(1);
        }
        if lower.contains("rollback")
            || lower.contains("watchdog reset")
            || lower.contains("wdt reset")
            || lower.contains("unexpected reset")
        {
            reliability_faults = reliability_faults.saturating_add(1);
        }
        if (lower.contains("i2c") && (lower.contains("err") || lower.contains("nack")))
            || (lower.contains("imu") && lower.contains("fault"))
            || (lower.contains("touch") && lower.contains("fault"))
        {
            peripherals_faults = peripherals_faults.saturating_add(1);
        }
    }

    let eval_domain = |name: &'static str, faults: u32, degraded_cond: bool, faulted_cond: bool| {
        let (verdict, score_permille) = if faulted_cond || faults > 0 {
            (UiFullFleetHealthVerdict::Faulted, 550u16)
        } else if degraded_cond {
            (UiFullFleetHealthVerdict::Degraded, 820u16)
        } else {
            (UiFullFleetHealthVerdict::Nominal, 1_000u16)
        };
        (name, verdict, score_permille)
    };

    let domains = [
        eval_domain("vision", vision_faults, false, false),
        eval_domain("media", media_faults, false, false),
        eval_domain(
            "runtime",
            runtime_faults,
            loop_p99_ms > 20.0 || loop_max_ms > 40.0,
            loop_p99_ms > 50.0 || loop_max_ms > 100.0,
        ),
        eval_domain(
            "platform",
            platform_faults,
            heap_free_bytes < 64_000 || health_degraded,
            heap_free_bytes < 16_000 || health_faulted,
        ),
        eval_domain("ops", ops_faults, cpu_temp_c > 75.0, cpu_temp_c > 85.0),
        eval_domain("reliability", reliability_faults, false, false),
        eval_domain("peripherals", peripherals_faults, false, false),
    ];

    let mut degraded_domains = 0u8;
    let mut faulted_domains = 0u8;
    let mut worst_rank = 0u8;
    let mut worst_score = u16::MAX;
    let mut worst_domain = "none".to_string();

    for (name, verdict, score) in domains {
        match verdict {
            UiFullFleetHealthVerdict::Nominal => {}
            UiFullFleetHealthVerdict::Degraded => {
                degraded_domains = degraded_domains.saturating_add(1);
            }
            UiFullFleetHealthVerdict::Faulted => {
                faulted_domains = faulted_domains.saturating_add(1);
            }
        }
        let rank = verdict.rank();
        if rank > 0
            && (rank > worst_rank
                || (rank == worst_rank && (worst_domain == "none" || score < worst_score)))
        {
            worst_rank = rank;
            worst_score = score;
            worst_domain = name.to_string();
        }
    }

    let node_overall = if faulted_domains > 0 {
        UiFullFleetHealthVerdict::Faulted
    } else if degraded_domains > 0 {
        UiFullFleetHealthVerdict::Degraded
    } else {
        UiFullFleetHealthVerdict::Nominal
    };

    let penalty = u16::from(degraded_domains)
        .saturating_mul(DERIVED_DEGRADED_PENALTY)
        .saturating_add(u16::from(faulted_domains).saturating_mul(DERIVED_FAULTED_PENALTY));
    let fleet_full_score_permille = 1_000u16.saturating_sub(penalty);

    let total_fleet_faults = vision_faults
        .saturating_add(media_faults)
        .saturating_add(runtime_faults)
        .saturating_add(platform_faults)
        .saturating_add(ops_faults)
        .saturating_add(reliability_faults)
        .saturating_add(peripherals_faults);

    let total_nodes = 1u8;
    let active_nodes = 1u8;
    let stale_nodes = 0u8;
    let (nominal_nodes, degraded_nodes, faulted_nodes) = match node_overall {
        UiFullFleetHealthVerdict::Nominal => (1u8, 0u8, 0u8),
        UiFullFleetHealthVerdict::Degraded => (0u8, 1u8, 0u8),
        UiFullFleetHealthVerdict::Faulted => (0u8, 0u8, 1u8),
    };
    let overall = classify_fleet(total_nodes, degraded_nodes, faulted_nodes, stale_nodes);
    let worst_node_id = if overall == UiFullFleetHealthVerdict::Nominal {
        "none".to_string()
    } else {
        sanitize_node_id(&target)
    };
    let union_active_domain_mask = FULL_FLEET_DOMAIN_MASK_ALL;
    let union_active_domains = FULL_FLEET_DOMAIN_COUNT;
    let domain_capacity = FULL_FLEET_DOMAIN_COUNT;

    let issues = evaluate_policy_issues(
        overall,
        &worst_node_id,
        &worst_domain,
        total_nodes,
        degraded_nodes,
        faulted_nodes,
        stale_nodes,
        fleet_full_score_permille,
        total_fleet_faults,
        union_active_domains,
    );
    let ok = issues.is_empty();

    UiFullFleetHealthBoardSummary {
        url: url.to_string(),
        target,
        source: UiFullFleetHealthSource::Derived,
        ok,
        overall,
        worst_node_id,
        worst_domain,
        now_ms,
        total_nodes,
        active_nodes,
        nominal_nodes,
        degraded_nodes,
        faulted_nodes,
        stale_nodes,
        fleet_full_score_permille,
        total_fleet_faults,
        union_active_domain_mask,
        union_active_domains,
        domain_capacity,
        note: Some(
            "single-node full-fleet rollup derived from /v1/metrics + /v1/health + /v1/logs (/v1/fleet/full-health absent)"
                .into(),
        ),
        issues,
    }
}

#[allow(clippy::too_many_arguments)]
fn evaluate_policy_issues(
    overall: UiFullFleetHealthVerdict,
    worst_node_id: &str,
    worst_domain: &str,
    total_nodes: u8,
    degraded_nodes: u8,
    faulted_nodes: u8,
    stale_nodes: u8,
    fleet_full_score_permille: u16,
    total_fleet_faults: u32,
    union_active_domains: u8,
) -> Vec<String> {
    let mut issues = Vec::new();
    if fleet_full_score_permille < DEFAULT_FULL_FLEET_REQUIRED_SCORE_PERMILLE {
        issues.push(format!(
            "fleet_full_score_permille {fleet_full_score_permille} < required {DEFAULT_FULL_FLEET_REQUIRED_SCORE_PERMILLE}"
        ));
    }
    if total_nodes < DEFAULT_FULL_FLEET_REQUIRED_TOTAL_NODES {
        issues.push(format!(
            "total_nodes {total_nodes} < required {DEFAULT_FULL_FLEET_REQUIRED_TOTAL_NODES}"
        ));
    }
    if union_active_domains < DEFAULT_FULL_FLEET_REQUIRED_UNION_ACTIVE_DOMAINS {
        issues.push(format!(
            "union_active_domains {union_active_domains} < required {DEFAULT_FULL_FLEET_REQUIRED_UNION_ACTIVE_DOMAINS}"
        ));
    }
    if degraded_nodes > 0 {
        issues.push(format!("degraded_nodes {degraded_nodes} > 0"));
    }
    if faulted_nodes > 0 || overall == UiFullFleetHealthVerdict::Faulted {
        issues.push(format!(
            "require_zero_faulted_nodes violated (overall=`{}`, faulted_nodes={faulted_nodes}, stale_nodes={stale_nodes}/{total_nodes}, worst_node=`{worst_node_id}`, worst_domain=`{worst_domain}`)",
            overall.as_str()
        ));
    }
    if stale_nodes > 0 {
        issues.push(format!("stale_nodes {stale_nodes} > 0"));
    }
    if total_fleet_faults > 0 {
        issues.push(format!("total_fleet_faults {total_fleet_faults} > 0"));
    }
    issues
}

fn failing_board_summary(
    url: &str,
    target: &str,
    source: UiFullFleetHealthSource,
    issue: String,
) -> UiFullFleetHealthBoardSummary {
    UiFullFleetHealthBoardSummary {
        url: url.to_string(),
        target: target.to_string(),
        source,
        ok: false,
        overall: UiFullFleetHealthVerdict::Faulted,
        worst_node_id: sanitize_node_id(target),
        worst_domain: "platform".to_string(),
        now_ms: 0,
        total_nodes: 1,
        active_nodes: 1,
        nominal_nodes: 0,
        degraded_nodes: 0,
        faulted_nodes: 1,
        stale_nodes: 0,
        fleet_full_score_permille: 0,
        total_fleet_faults: 0,
        union_active_domain_mask: 0,
        union_active_domains: 0,
        domain_capacity: FULL_FLEET_DOMAIN_COUNT,
        note: None,
        issues: vec![issue],
    }
}

const fn classify_fleet(total: u8, deg: u8, flt: u8, stale: u8) -> UiFullFleetHealthVerdict {
    if total == 0 || (flt == 0 && deg == 0 && stale == 0) {
        UiFullFleetHealthVerdict::Nominal
    } else if flt > 0 || stale >= total {
        UiFullFleetHealthVerdict::Faulted
    } else {
        UiFullFleetHealthVerdict::Degraded
    }
}

fn is_valid_node_id(id: &str) -> bool {
    if id == "none" {
        return true;
    }
    !id.is_empty()
        && id.len() <= FULL_FLEET_NODE_ID_LEN
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
}

fn sanitize_node_id(raw: &str) -> String {
    let mut out = String::with_capacity(FULL_FLEET_NODE_ID_LEN);
    for b in raw.bytes() {
        if out.len() >= FULL_FLEET_NODE_ID_LEN {
            break;
        }
        if b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-' {
            out.push(b as char);
        } else if b.is_ascii_uppercase() {
            out.push((b + 32) as char);
        }
    }
    if out.is_empty() || out == "none" {
        "node0".to_string()
    } else {
        out
    }
}

fn extract_uptime_ms(doc: Option<&Value>) -> Option<u32> {
    let val = doc?;
    if let Some(ms) = json_u64(val, &["now_ms", "uptime_ms"]) {
        return Some(ms.min(u64::from(u32::MAX)) as u32);
    }
    if let Some(secs) = json_u64(val, &["uptime_s", "uptime_secs", "uptime"]) {
        return Some(secs.saturating_mul(1_000).min(u64::from(u32::MAX)) as u32);
    }
    None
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
                if lower == "min" || lower.starts_with("min_") || lower.ends_with("_min") {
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

fn req_u8(obj: &serde_json::Map<String, Value>, key: &str) -> Result<u8, String> {
    let raw = obj
        .get(key)
        .and_then(Value::as_u64)
        .ok_or_else(|| format!("missing or non-u8 field `{key}`"))?;
    u8::try_from(raw).map_err(|_| format!("field `{key}` value {raw} out of u8 range"))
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

fn json_u64(val: &Value, keys: &[&str]) -> Option<u64> {
    for k in keys {
        if let Some(n) = val.get(*k).and_then(Value::as_u64) {
            return Some(n);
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
    fn ui_full_fleet_health_measured_derived_degraded_faulted_and_fail_closed() {
        // 1. Public IP rejected fail-closed.
        let err = fetch_ui_full_fleet_health("pub", "http://8.8.8.8", Duration::from_millis(200))
            .unwrap_err();
        assert!(matches!(err, EspError::InvalidArg(_)));

        let fleet_err = fetch_fleet_ui_full_fleet_health(
            &[("pub".into(), "http://1.1.1.1".into())],
            Duration::from_millis(200),
        )
        .unwrap_err();
        assert!(matches!(fleet_err, EspError::InvalidArg(_)));

        // 2. Measured nominal + derived nominal -> PASS, zero min keys.
        let (measured_url, s1, h1) = spawn_mock_board(vec![(
            "/v1/fleet/full-health",
            200,
            r#"{"overall":"nominal","worst_node_id":"none","worst_domain":"none","now_ms":42000,"total_nodes":3,"nominal_nodes":3,"degraded_nodes":0,"faulted_nodes":0,"stale_nodes":0,"fleet_full_score_permille":1000,"total_fleet_faults":0,"union_active_domain_mask":127,"domain_capacity":7}"#,
        )]);
        let (derived_url, s2, h2) = spawn_mock_board(vec![
            (
                "/v1/metrics",
                200,
                r#"{"frames_err":0,"loop_p99_ms":8.5,"loop_max_ms":14.0,"heap_free_bytes":180000,"cpu_temp_c":46.0,"uptime_ms":15000}"#,
            ),
            ("/v1/health", 200, r#"{"status":"ok","uptime_ms":15000}"#),
            ("/v1/logs", 200, r#"{"lines":["boot ok","camera ok"]}"#),
        ]);

        let report = fetch_fleet_ui_full_fleet_health(
            &[
                ("fleet-a".into(), measured_url),
                ("fleet-b".into(), derived_url),
            ],
            Duration::from_millis(500),
        )
        .unwrap();
        s1.store(true, Ordering::Relaxed);
        s2.store(true, Ordering::Relaxed);
        let _ = h1.join();
        let _ = h2.join();

        assert!(report.ok, "report failed: {report:#?}");
        assert_eq!(report.format, UI_FULL_FLEET_HEALTH_FORMAT);
        assert_eq!(report.version, 1);
        assert_eq!(report.board_count, 2);
        assert_eq!(report.passing_boards, 2);
        assert_eq!(report.failing_boards, 0);
        assert_eq!(report.worst_overall, UiFullFleetHealthVerdict::Nominal);
        assert_eq!(report.worst_node_id, "none");
        assert_eq!(report.worst_domain, "none");
        assert_eq!(report.floor_fleet_full_score_permille, 1_000);
        assert_eq!(report.floor_total_nodes, 1);
        assert_eq!(report.floor_union_active_domains, 7);
        assert_eq!(report.total_nodes, 4);
        assert_eq!(report.total_active_nodes, 4);
        assert_eq!(report.total_nominal_nodes, 4);
        assert_eq!(report.total_fleet_faults, 0);
        assert_eq!(report.boards[0].source, UiFullFleetHealthSource::Measured);
        assert_eq!(report.boards[0].total_nodes, 3);
        assert_eq!(report.boards[0].now_ms, 42_000);
        assert_eq!(report.boards[1].source, UiFullFleetHealthSource::Derived);
        assert_eq!(report.boards[1].total_nodes, 1);
        assert_eq!(report.boards[1].now_ms, 15_000);
        assert_eq!(report.boards[1].union_active_domain_mask, 0x7F);
        let raw_json = serde_json::to_string(&report).unwrap();
        assert!(!raw_json.contains("\"min") && !raw_json.contains("_min"));
        let md = render_ui_full_fleet_health_markdown(&report);
        assert!(md.contains("MCU 7-Domain Full-Fleet Health"));
        assert!(md.contains("PASS"));

        // 3. Measured degraded -> FAIL with worst_node_id & worst_domain.
        let (deg_url, s3, h3) = spawn_mock_board(vec![(
            "/v1/fleet/full-health",
            200,
            r#"{"overall":"degraded","worst_node_id":"cam_02","worst_domain":"runtime","now_ms":51000,"total_nodes":2,"nominal_nodes":1,"degraded_nodes":1,"faulted_nodes":0,"stale_nodes":0,"fleet_full_score_permille":940,"total_fleet_faults":0,"union_active_domain_mask":127,"domain_capacity":7}"#,
        )]);
        let deg = fetch_ui_full_fleet_health("deg", &deg_url, Duration::from_millis(500)).unwrap();
        s3.store(true, Ordering::Relaxed);
        let _ = h3.join();
        assert!(!deg.ok);
        assert_eq!(deg.overall, UiFullFleetHealthVerdict::Degraded);
        assert_eq!(deg.worst_node_id, "cam_02");
        assert_eq!(deg.worst_domain, "runtime");
        assert_eq!(deg.degraded_nodes, 1);

        // 4. Derived faulted (stale/fault log) -> FAIL with valid sanitized worst_node_id & worst_domain.
        let (flt_url, s4, h4) = spawn_mock_board(vec![
            (
                "/v1/metrics",
                200,
                r#"{"frames_err":0,"loop_p99_ms":9.0,"loop_max_ms":15.0,"heap_free_bytes":180000,"cpu_temp_c":48.0}"#,
            ),
            ("/v1/health", 200, r#"{"status":"ok"}"#),
            ("/v1/logs", 200, r#"{"lines":["i2c err on sensor bus"]}"#),
        ]);
        let flt = fetch_ui_full_fleet_health("Board-Alpha!", &flt_url, Duration::from_millis(500))
            .unwrap();
        s4.store(true, Ordering::Relaxed);
        let _ = h4.join();
        assert!(!flt.ok);
        assert_eq!(flt.source, UiFullFleetHealthSource::Derived);
        assert_eq!(flt.overall, UiFullFleetHealthVerdict::Faulted);
        assert_eq!(flt.worst_node_id, "board-al");
        assert_eq!(flt.worst_domain, "peripherals");
        assert_eq!(flt.faulted_nodes, 1);
        assert_eq!(flt.total_fleet_faults, 1);

        // 5. Fail-closed on forbidden min key, bad node sum, bad mask, bad capacity, bad overall,
        // bad score bound, and bad worst_node_id parity.
        let bad_payloads = [
            (
                "forbidden_min",
                r#"{"overall":"nominal","worst_node_id":"none","worst_domain":"none","now_ms":10,"total_nodes":1,"nominal_nodes":1,"degraded_nodes":0,"faulted_nodes":0,"stale_nodes":0,"fleet_full_score_permille":1000,"total_fleet_faults":0,"union_active_domain_mask":127,"domain_capacity":7,"min_score":1000}"#,
                "min",
            ),
            (
                "bad_count_sum",
                r#"{"overall":"nominal","worst_node_id":"none","worst_domain":"none","now_ms":10,"total_nodes":3,"nominal_nodes":2,"degraded_nodes":0,"faulted_nodes":0,"stale_nodes":0,"fleet_full_score_permille":1000,"total_fleet_faults":0,"union_active_domain_mask":127,"domain_capacity":7}"#,
                "total_nodes",
            ),
            (
                "bad_mask",
                r#"{"overall":"nominal","worst_node_id":"none","worst_domain":"none","now_ms":10,"total_nodes":1,"nominal_nodes":1,"degraded_nodes":0,"faulted_nodes":0,"stale_nodes":0,"fleet_full_score_permille":1000,"total_fleet_faults":0,"union_active_domain_mask":128,"domain_capacity":7}"#,
                "0x7F",
            ),
            (
                "bad_capacity",
                r#"{"overall":"nominal","worst_node_id":"none","worst_domain":"none","now_ms":10,"total_nodes":1,"nominal_nodes":1,"degraded_nodes":0,"faulted_nodes":0,"stale_nodes":0,"fleet_full_score_permille":1000,"total_fleet_faults":0,"union_active_domain_mask":127,"domain_capacity":6}"#,
                "domain_capacity",
            ),
            (
                "bad_overall_parity",
                r#"{"overall":"nominal","worst_node_id":"n1","worst_domain":"vision","now_ms":10,"total_nodes":1,"nominal_nodes":0,"degraded_nodes":0,"faulted_nodes":1,"stale_nodes":0,"fleet_full_score_permille":500,"total_fleet_faults":1,"union_active_domain_mask":127,"domain_capacity":7}"#,
                "contradicts",
            ),
            (
                "bad_score_upper",
                r#"{"overall":"degraded","worst_node_id":"n2","worst_domain":"none","now_ms":10,"total_nodes":2,"nominal_nodes":1,"degraded_nodes":0,"faulted_nodes":0,"stale_nodes":1,"fleet_full_score_permille":900,"total_fleet_faults":0,"union_active_domain_mask":127,"domain_capacity":7}"#,
                "upper bound",
            ),
            (
                "bad_worst_node_none",
                r#"{"overall":"degraded","worst_node_id":"none","worst_domain":"ops","now_ms":10,"total_nodes":2,"nominal_nodes":1,"degraded_nodes":1,"faulted_nodes":0,"stale_nodes":0,"fleet_full_score_permille":900,"total_fleet_faults":0,"union_active_domain_mask":127,"domain_capacity":7}"#,
                "worst_node_id",
            ),
        ];

        for (label, body, needle) in bad_payloads {
            let (u, sb, hb) = spawn_mock_board(vec![("/v1/fleet/full-health", 200, body)]);
            let res = fetch_ui_full_fleet_health(label, &u, Duration::from_millis(500)).unwrap();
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
