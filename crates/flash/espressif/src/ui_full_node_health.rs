//! Live MCU 7-Domain Full-Node Health Crown Receipt probe & Gaia gate exporter
//! (`atlas.esp-ui-full-node-health` v1).
//!
//! Aligned directly with Daedalus `McuFullNodeHealthReceipt` /
//! `write_full_node_health_receipt_json` (`/v1/node/full-health`, commit `4b38e197`) and Gaia
//! `gaia.report.mcu-full-node-health-gate` (50/50, commit `7c9e0215`):
//! - Probes `GET /v1/node/full-health` verbatim (`source = "measured"`), fail-closed on
//!   forbidden `min` / `min_*` / `*_min` keys, `active_domain_mask > 0x7F`,
//!   `nominal/degraded/faulted` count parity, 7-domain canonical parity across `vision`, `media`,
//!   `runtime`, `platform`, `ops`, `reliability`, and `peripherals`, absent-domain zero-score /
//!   nominal invariants, `active_domain_mask == 0 => total_faults == 0`, and
//!   `overall`/`worst_domain`/`full_score_permille` parity.
//! - When `/v1/node/full-health` is absent, derives an honest single-node 7-domain receipt
//!   (`source = "derived"`) from `GET /v1/metrics`, `GET /v1/health`, and `GET /v1/logs`,
//!   preserving all Gaia invariants and strictly omitting any `min` keys.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::EspError;
use crate::tunnel::validate_direct_device_http_url;

/// Schema identifier of [`UiFullNodeHealthReport`].
pub const UI_FULL_NODE_HEALTH_FORMAT: &str = "atlas.esp-ui-full-node-health";
/// Schema version of [`UiFullNodeHealthReport`].
pub const UI_FULL_NODE_HEALTH_VERSION: u32 = 1;
/// Default per-request HTTP timeout in milliseconds for `esp ui-full-node-health`.
pub const DEFAULT_UI_FULL_NODE_HEALTH_TIMEOUT_MS: u64 = 2_000;
/// Canonical full-node health domain count (`7`).
pub const FULL_NODE_HEALTH_DOMAIN_COUNT: usize = 7;
/// Full 7-domain presence bitmask (`0x7F`).
pub const FULL_NODE_HEALTH_FULL_MASK: u8 = 0x7F;
/// Default `full_score_permille` penalty per degraded domain (`120`).
pub const DEFAULT_FULL_NODE_DEGRADED_PENALTY: u16 = 120;
/// Default `full_score_permille` penalty per faulted domain (`350`).
pub const DEFAULT_FULL_NODE_FAULTED_PENALTY: u16 = 350;
/// Default Gaia policy floor on `full_score_permille` (`850`).
pub const DEFAULT_FULL_NODE_REQUIRED_SCORE_PERMILLE: u16 = 850;
/// Default Gaia policy floor on active domains (`7`).
pub const DEFAULT_FULL_NODE_REQUIRED_ACTIVE_DOMAINS: u8 = 7;
/// Default Gaia policy floor on each present domain's `score_permille` (`800`).
pub const DEFAULT_FULL_NODE_REQUIRED_DOMAIN_SCORE_PERMILLE: u16 = 800;

/// Canonical 7 full-node health domain names in bitmask order (`0..=6`).
pub const FULL_NODE_DOMAIN_NAMES: [&str; 7] = [
    "vision",
    "media",
    "runtime",
    "platform",
    "ops",
    "reliability",
    "peripherals",
];

const MAX_HTTP_RESPONSE_BYTES: usize = 256 * 1024;

/// Provenance of a board's full-node health receipt.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiFullNodeHealthSource {
    /// Verbatim from the board's `GET /v1/node/full-health` endpoint.
    Measured,
    /// Single-node 7-domain receipt derived honestly from `/v1/metrics`, `/v1/health`, and `/v1/logs`.
    Derived,
}

impl UiFullNodeHealthSource {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Measured => "measured",
            Self::Derived => "derived",
        }
    }
}

/// Unified three-level full-node health verdict (`Nominal | Degraded | Faulted`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiFullNodeHealthVerdict {
    #[default]
    Nominal,
    Degraded,
    Faulted,
}

impl UiFullNodeHealthVerdict {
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

/// Per-domain evaluated entry inside `/v1/node/full-health`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiFullNodeDomainEntry {
    pub name: String,
    pub present: bool,
    pub verdict: UiFullNodeHealthVerdict,
    pub score_permille: u16,
}

/// Per-board evaluated 7-domain full-node health summary.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiFullNodeHealthBoardSummary {
    pub url: String,
    pub target: String,
    pub source: UiFullNodeHealthSource,
    pub ok: bool,
    pub overall: UiFullNodeHealthVerdict,
    pub worst_domain: String,
    pub active_domain_mask: u8,
    pub active_domain_count: u8,
    pub nominal_count: u8,
    pub degraded_count: u8,
    pub faulted_count: u8,
    pub full_score_permille: u16,
    pub floor_domain_score_permille: u16,
    pub total_faults: u32,
    pub domains: Vec<UiFullNodeDomainEntry>,
    pub note: Option<String>,
    pub issues: Vec<String>,
}

/// Fleet-wide live 7-domain full-node health report (`atlas.esp-ui-full-node-health` v1).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiFullNodeHealthReport {
    pub format: String,
    pub version: u32,
    pub ok: bool,
    pub board_count: usize,
    pub passing_boards: usize,
    pub failing_boards: usize,
    pub worst_overall: UiFullNodeHealthVerdict,
    pub worst_domain: String,
    pub floor_full_score_permille: u16,
    pub floor_domain_score_permille: u16,
    pub floor_active_domains: u8,
    pub common_active_domain_mask: u8,
    pub total_active_domains: u64,
    pub total_nominal_domains: u64,
    pub total_degraded_domains: u64,
    pub total_faulted_domains: u64,
    pub worst_degraded_count: u8,
    pub worst_faulted_count: u8,
    pub total_faults: u64,
    pub worst_board_faults: u32,
    pub boards: Vec<UiFullNodeHealthBoardSummary>,
}

/// Fetches a single board's 7-domain full-node health crown receipt (probing
/// `/v1/node/full-health` verbatim first, then deriving honestly from `/v1/metrics` + `/v1/health`
/// + `/v1/logs`).
///
/// Rejects empty or public / non-local HTTP URLs fail-closed.
pub fn fetch_ui_full_node_health(
    label: &str,
    url: &str,
    timeout: Duration,
) -> Result<UiFullNodeHealthBoardSummary, EspError> {
    let trimmed = url.trim().trim_end_matches('/').to_string();
    if trimmed.is_empty() {
        return Err(EspError::InvalidArg(
            "ui-full-node-health requires a non-empty device URL".into(),
        ));
    }
    let valid = validate_direct_device_http_url(&trimmed)?;
    let fallback_target = if label.trim().is_empty() {
        target_label_from_url(&valid.normalized_url)
    } else {
        label.trim().to_string()
    };
    Ok(probe_board_full_node_health(
        &valid.normalized_url,
        &fallback_target,
        timeout,
    ))
}

/// Fetches 7-domain full-node health receipts across a labeled list of local/LAN Device UI targets
/// and aggregates them into a deterministic [`UiFullNodeHealthReport`].
///
/// Rejects empty URL lists and public / non-local HTTP URLs fail-closed.
pub fn fetch_fleet_ui_full_node_health(
    targets: &[(String, String)],
    timeout: Duration,
) -> Result<UiFullNodeHealthReport, EspError> {
    if targets.is_empty() {
        return Err(EspError::InvalidArg(
            "ui-full-node-health requires at least one device URL".into(),
        ));
    }

    let mut validated: Vec<(String, String)> = Vec::with_capacity(targets.len());
    for (label, raw) in targets {
        let trimmed = raw.trim().trim_end_matches('/');
        if trimmed.is_empty() {
            return Err(EspError::InvalidArg(
                "ui-full-node-health received an empty device URL".into(),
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

    let boards: Vec<UiFullNodeHealthBoardSummary> = std::thread::scope(|s| {
        let handles: Vec<_> = validated
            .iter()
            .map(|(target, u)| s.spawn(move || probe_board_full_node_health(u, target, timeout)))
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().expect("full-node health worker thread"))
            .collect()
    });

    Ok(summarize_full_node_health_report(boards))
}

/// Aggregates per-board 7-domain full-node health summaries into a deterministic
/// [`UiFullNodeHealthReport`].
#[must_use]
pub fn summarize_full_node_health_report(
    boards: Vec<UiFullNodeHealthBoardSummary>,
) -> UiFullNodeHealthReport {
    let board_count = boards.len();
    let passing_boards = boards.iter().filter(|b| b.ok).count();
    let failing_boards = board_count.saturating_sub(passing_boards);

    let mut worst_overall = UiFullNodeHealthVerdict::Nominal;
    let mut worst_domain = "none".to_string();
    let mut worst_domain_rank = 0u8;
    let mut worst_domain_score = u16::MAX;
    let mut floor_full_score_permille = u16::MAX;
    let mut floor_domain_score_permille = u16::MAX;
    let mut floor_active_domains = u8::MAX;
    let mut common_active_domain_mask = FULL_NODE_HEALTH_FULL_MASK;
    let mut total_active_domains = 0u64;
    let mut total_nominal_domains = 0u64;
    let mut total_degraded_domains = 0u64;
    let mut total_faulted_domains = 0u64;
    let mut worst_degraded_count = 0u8;
    let mut worst_faulted_count = 0u8;
    let mut total_faults = 0u64;
    let mut worst_board_faults = 0u32;

    for b in &boards {
        worst_overall = worst_overall.worse(b.overall);
        if b.worst_domain != "none" {
            let b_rank = b.overall.rank();
            let wd_score = b
                .domains
                .iter()
                .find(|d| d.name == b.worst_domain)
                .map(|d| d.score_permille)
                .unwrap_or(u16::MAX);
            if b_rank > worst_domain_rank
                || (b_rank == worst_domain_rank
                    && (worst_domain == "none" || wd_score < worst_domain_score))
            {
                worst_domain_rank = b_rank;
                worst_domain_score = wd_score;
                worst_domain = b.worst_domain.clone();
            }
        }
        floor_full_score_permille = floor_full_score_permille.min(b.full_score_permille);
        floor_domain_score_permille =
            floor_domain_score_permille.min(b.floor_domain_score_permille);
        floor_active_domains = floor_active_domains.min(b.active_domain_count);
        common_active_domain_mask &= b.active_domain_mask;
        total_active_domains =
            total_active_domains.saturating_add(u64::from(b.active_domain_count));
        total_nominal_domains = total_nominal_domains.saturating_add(u64::from(b.nominal_count));
        total_degraded_domains = total_degraded_domains.saturating_add(u64::from(b.degraded_count));
        total_faulted_domains = total_faulted_domains.saturating_add(u64::from(b.faulted_count));
        worst_degraded_count = worst_degraded_count.max(b.degraded_count);
        worst_faulted_count = worst_faulted_count.max(b.faulted_count);
        total_faults = total_faults.saturating_add(u64::from(b.total_faults));
        worst_board_faults = worst_board_faults.max(b.total_faults);
    }

    if board_count == 0 {
        floor_full_score_permille = 0;
        floor_domain_score_permille = 0;
        floor_active_domains = 0;
        common_active_domain_mask = 0;
    }

    let ok = board_count > 0 && failing_boards == 0;

    UiFullNodeHealthReport {
        format: UI_FULL_NODE_HEALTH_FORMAT.into(),
        version: UI_FULL_NODE_HEALTH_VERSION,
        ok,
        board_count,
        passing_boards,
        failing_boards,
        worst_overall,
        worst_domain,
        floor_full_score_permille,
        floor_domain_score_permille,
        floor_active_domains,
        common_active_domain_mask,
        total_active_domains,
        total_nominal_domains,
        total_degraded_domains,
        total_faulted_domains,
        worst_degraded_count,
        worst_faulted_count,
        total_faults,
        worst_board_faults,
        boards,
    }
}

/// Renders [`UiFullNodeHealthReport`] as a deterministic Markdown table.
#[must_use]
pub fn render_ui_full_node_health_markdown(report: &UiFullNodeHealthReport) -> String {
    use std::fmt::Write as _;

    let mut out = String::new();
    let _ = writeln!(out, "# MCU 7-Domain Full-Node Health (`{}`)", report.format);
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "- Verdict: **{}** ({}/{} boards passing, overall `{}`)",
        if report.ok { "PASS" } else { "FAIL" },
        report.passing_boards,
        report.board_count,
        report.worst_overall.as_str()
    );
    let _ = writeln!(
        out,
        "- Fleet full score floor: **{}.{}%** | domain floor: **{}.{}%** | active domains floor: **{}/7** (`0x{:02x}`) | total faults: **{}** | worst domain: `{}`",
        report.floor_full_score_permille / 10,
        report.floor_full_score_permille % 10,
        report.floor_domain_score_permille / 10,
        report.floor_domain_score_permille % 10,
        report.floor_active_domains,
        report.common_active_domain_mask,
        report.total_faults,
        report.worst_domain
    );
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "| Target | Source | Overall | Full Score | Domain Floor | Active | N/D/F | Faults | Worst Domain | Domains | Status |"
    );
    let _ = writeln!(
        out,
        "| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |"
    );
    for b in &report.boards {
        let domains = b
            .domains
            .iter()
            .map(|d| {
                if d.present {
                    format!(
                        "{}:{}({}.{}%)",
                        d.name,
                        d.verdict.as_str(),
                        d.score_permille / 10,
                        d.score_permille % 10
                    )
                } else {
                    format!("{}:absent", d.name)
                }
            })
            .collect::<Vec<_>>()
            .join(", ");
        let _ = writeln!(
            out,
            "| `{}` | `{}` | `{}` | {}.{}% | {}.{}% | `0x{:02x}` ({}/7) | {}/{}/{} | {} | `{}` | {} | {} |",
            b.target,
            b.source.as_str(),
            b.overall.as_str(),
            b.full_score_permille / 10,
            b.full_score_permille % 10,
            b.floor_domain_score_permille / 10,
            b.floor_domain_score_permille % 10,
            b.active_domain_mask,
            b.active_domain_count,
            b.nominal_count,
            b.degraded_count,
            b.faulted_count,
            b.total_faults,
            b.worst_domain,
            domains,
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

fn looks_like_full_node_health_payload(val: &Value) -> bool {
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
    map.contains_key("full_score_permille")
        || map.contains_key("active_domain_mask")
        || map.contains_key("worst_domain")
        || map.contains_key("domains")
}

fn probe_board_full_node_health(
    url: &str,
    fallback_target: &str,
    timeout: Duration,
) -> UiFullNodeHealthBoardSummary {
    match http_get_json_status(url, "/v1/node/full-health", timeout) {
        Ok((200, val)) if looks_like_full_node_health_payload(&val) => {
            match parse_measured_full_node_health(url, fallback_target, &val) {
                Ok(summary) => return summary,
                Err(reason) => {
                    return failing_board_summary(
                        url,
                        fallback_target,
                        UiFullNodeHealthSource::Measured,
                        format!("/v1/node/full-health invalid: {reason}"),
                    );
                }
            }
        }
        Ok((status, _)) if status != 200 && status != 404 && status != 405 && status != 501 => {
            return failing_board_summary(
                url,
                fallback_target,
                UiFullNodeHealthSource::Measured,
                format!("/v1/node/full-health returned HTTP {status}"),
            );
        }
        Ok(_) | Err(_) => {}
    }

    derive_board_full_node_health(url, fallback_target, timeout)
}

fn parse_measured_full_node_health(
    url: &str,
    fallback_target: &str,
    val: &Value,
) -> Result<UiFullNodeHealthBoardSummary, String> {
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
        .ok_or_else(|| "full-node health payload must be a JSON object".to_string())?;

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
    let overall = UiFullNodeHealthVerdict::parse_strict(overall_raw).ok_or_else(|| {
        format!("invalid overall `{overall_raw}` (expected nominal|degraded|faulted)")
    })?;

    let worst_domain = req_str(obj, "worst_domain")?.trim().to_string();
    if worst_domain != "none" && domain_index(&worst_domain).is_none() {
        return Err(format!(
            "invalid worst_domain `{worst_domain}` (expected none|vision|media|runtime|platform|ops|reliability|peripherals)"
        ));
    }

    let active_domain_mask = req_mask_u8(obj, "active_domain_mask")?;
    if active_domain_mask > FULL_NODE_HEALTH_FULL_MASK {
        return Err(format!(
            "active_domain_mask 0x{active_domain_mask:02x} exceeds 7-domain range 0x7F"
        ));
    }
    let active_domain_count = active_domain_mask.count_ones() as u8;

    let nominal_count = req_u8(obj, "nominal_count")?;
    let degraded_count = req_u8(obj, "degraded_count")?;
    let faulted_count = req_u8(obj, "faulted_count")?;
    let count_sum = u16::from(nominal_count)
        .saturating_add(u16::from(degraded_count))
        .saturating_add(u16::from(faulted_count));
    if count_sum != u16::from(active_domain_count) {
        return Err(format!(
            "nominal_count ({nominal_count}) + degraded_count ({degraded_count}) + faulted_count ({faulted_count}) = {count_sum} != active_domain_mask popcount ({active_domain_count})"
        ));
    }

    let full_score_permille = req_u16(obj, "full_score_permille")?;
    if full_score_permille > 1_000 {
        return Err(format!(
            "full_score_permille {full_score_permille} exceeds 1000"
        ));
    }
    if degraded_count == 0 && faulted_count == 0 && full_score_permille != 1_000 {
        return Err(format!(
            "full_score_permille must be 1000 when degraded_count=0 and faulted_count=0, got {full_score_permille}"
        ));
    }

    let total_faults = req_u32(obj, "total_faults")?;
    if active_domain_mask == 0 && total_faults != 0 {
        return Err(format!(
            "total_faults is {total_faults} with active_domain_mask=0x00 (expected 0)"
        ));
    }

    let domains_arr = obj
        .get("domains")
        .and_then(Value::as_array)
        .ok_or_else(|| "missing or non-array field `domains`".to_string())?;
    if domains_arr.len() != FULL_NODE_HEALTH_DOMAIN_COUNT {
        return Err(format!(
            "expected {} domains (vision, media, runtime, platform, ops, reliability, peripherals), found {}",
            FULL_NODE_HEALTH_DOMAIN_COUNT,
            domains_arr.len()
        ));
    }

    let mut slots: [Option<UiFullNodeDomainEntry>; 7] = Default::default();
    for (idx, item) in domains_arr.iter().enumerate() {
        let d_obj = item
            .as_object()
            .ok_or_else(|| format!("domains[{idx}] must be a JSON object"))?;
        let d_name = req_str(d_obj, "name")?.trim();
        let slot = domain_index(d_name).ok_or_else(|| {
            format!(
                "domains[{idx}] has unknown domain `{d_name}` (expected vision|media|runtime|platform|ops|reliability|peripherals)"
            )
        })?;
        if slot != idx {
            return Err(format!(
                "domains[{idx}] is `{d_name}`, expected canonical `{}`",
                FULL_NODE_DOMAIN_NAMES[idx]
            ));
        }
        if slots[slot].is_some() {
            return Err(format!("duplicate full-node domain `{d_name}`"));
        }
        let present = req_bool(d_obj, "present")?;
        let d_verdict_raw = req_str(d_obj, "verdict")?;
        let d_verdict = UiFullNodeHealthVerdict::parse_strict(d_verdict_raw).ok_or_else(|| {
            format!("domain `{d_name}` invalid verdict `{d_verdict_raw}` (expected nominal|degraded|faulted)")
        })?;
        let score_permille = req_u16(d_obj, "score_permille")?;
        if score_permille > 1_000 {
            return Err(format!(
                "domain `{d_name}` score_permille {score_permille} exceeds 1000"
            ));
        }

        let mask_bit = (active_domain_mask & (1u8 << (slot as u8))) != 0;
        if present != mask_bit {
            return Err(format!(
                "domain `{d_name}` present={present} does not match active_domain_mask 0x{active_domain_mask:02x}"
            ));
        }
        if !present && (d_verdict != UiFullNodeHealthVerdict::Nominal || score_permille != 0) {
            return Err(format!(
                "absent domain `{d_name}` must have verdict=nominal and score_permille=0 (got {} / {score_permille})",
                d_verdict.as_str()
            ));
        }

        slots[slot] = Some(UiFullNodeDomainEntry {
            name: d_name.to_string(),
            present,
            verdict: d_verdict,
            score_permille,
        });
    }

    let domains: Vec<UiFullNodeDomainEntry> = slots
        .into_iter()
        .enumerate()
        .map(|(idx, entry)| {
            entry.ok_or_else(|| {
                format!("missing canonical domain `{}`", FULL_NODE_DOMAIN_NAMES[idx])
            })
        })
        .collect::<Result<Vec<_>, _>>()?;

    // Recompute counts, overall, worst_domain (matching Daedalus 4b38e197 / Gaia 50/50 tie-break),
    // and floor present domain score.
    let mut calc_nom = 0u8;
    let mut calc_deg = 0u8;
    let mut calc_flt = 0u8;
    let mut worst_rank = 0u8;
    let mut worst_score = u16::MAX;
    let mut calc_worst_domain = "none";
    let mut floor_domain_score: Option<u16> = None;

    for d in &domains {
        if !d.present {
            continue;
        }
        floor_domain_score = Some(match floor_domain_score {
            Some(cur) => cur.min(d.score_permille),
            None => d.score_permille,
        });
        match d.verdict {
            UiFullNodeHealthVerdict::Nominal => calc_nom = calc_nom.saturating_add(1),
            UiFullNodeHealthVerdict::Degraded => calc_deg = calc_deg.saturating_add(1),
            UiFullNodeHealthVerdict::Faulted => calc_flt = calc_flt.saturating_add(1),
        }
        let rank = d.verdict.rank();
        if rank > 0
            && (rank > worst_rank
                || (rank == worst_rank
                    && (calc_worst_domain == "none" || d.score_permille < worst_score)))
        {
            worst_rank = rank;
            worst_score = d.score_permille;
            calc_worst_domain = d.name.as_str();
        }
    }

    if calc_nom != nominal_count || calc_deg != degraded_count || calc_flt != faulted_count {
        return Err(format!(
            "domain verdict counts ({calc_nom}N/{calc_deg}D/{calc_flt}F) != header counts ({nominal_count}N/{degraded_count}D/{faulted_count}F)"
        ));
    }

    let expected_overall = if calc_flt > 0 {
        UiFullNodeHealthVerdict::Faulted
    } else if calc_deg > 0 {
        UiFullNodeHealthVerdict::Degraded
    } else {
        UiFullNodeHealthVerdict::Nominal
    };
    if overall != expected_overall {
        return Err(format!(
            "overall `{}` contradicts domain counts ({calc_nom}N/{calc_deg}D/{calc_flt}F -> `{}`)",
            overall.as_str(),
            expected_overall.as_str()
        ));
    }

    if worst_domain != calc_worst_domain {
        return Err(format!(
            "worst_domain `{worst_domain}` does not match canonical evaluation `{calc_worst_domain}`"
        ));
    }

    let floor_domain_score_permille = floor_domain_score.unwrap_or(0);
    let issues = evaluate_policy_issues(
        overall,
        active_domain_count,
        degraded_count,
        faulted_count,
        full_score_permille,
        total_faults,
        &domains,
    );
    let ok = issues.is_empty();

    Ok(UiFullNodeHealthBoardSummary {
        url: url.to_string(),
        target,
        source: UiFullNodeHealthSource::Measured,
        ok,
        overall,
        worst_domain,
        active_domain_mask,
        active_domain_count,
        nominal_count,
        degraded_count,
        faulted_count,
        full_score_permille,
        floor_domain_score_permille,
        total_faults,
        domains,
        note: None,
        issues,
    })
}

fn derive_board_full_node_health(
    url: &str,
    fallback_target: &str,
    timeout: Duration,
) -> UiFullNodeHealthBoardSummary {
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
            UiFullNodeHealthSource::Derived,
            "board did not answer /v1/node/full-health, /v1/metrics, /v1/health, or /v1/logs"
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

    // Log-derived domain error signals (honest fallback when /v1/node/full-health is absent).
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

    let eval_domain = |name: &str, faults: u32, degraded_cond: bool, faulted_cond: bool| {
        let (verdict, score_permille) = if faulted_cond || faults > 0 {
            (UiFullNodeHealthVerdict::Faulted, 550)
        } else if degraded_cond {
            (UiFullNodeHealthVerdict::Degraded, 820)
        } else {
            (UiFullNodeHealthVerdict::Nominal, 1_000)
        };
        UiFullNodeDomainEntry {
            name: name.to_string(),
            present: true,
            verdict,
            score_permille,
        }
    };

    let d_vision = eval_domain(
        "vision",
        vision_faults,
        loop_p99_ms > 33.3,
        health_faulted && frames_err > 0,
    );
    let d_media = eval_domain("media", media_faults, false, false);
    let d_runtime = eval_domain(
        "runtime",
        runtime_faults,
        loop_max_ms > 45.0,
        loop_max_ms > 100.0,
    );
    let d_platform = eval_domain(
        "platform",
        platform_faults,
        heap_free_bytes < 64_000 || cpu_temp_c > 78.0 || health_degraded,
        heap_free_bytes < 16_000 || cpu_temp_c > 90.0 || health_faulted,
    );
    let d_ops = eval_domain("ops", ops_faults, cpu_temp_c > 80.0, false);
    let d_reliability = eval_domain("reliability", reliability_faults, false, false);
    let d_peripherals = eval_domain("peripherals", peripherals_faults, false, false);

    let domains = vec![
        d_vision,
        d_media,
        d_runtime,
        d_platform,
        d_ops,
        d_reliability,
        d_peripherals,
    ];
    let total_faults = vision_faults
        .saturating_add(media_faults)
        .saturating_add(runtime_faults)
        .saturating_add(platform_faults)
        .saturating_add(ops_faults)
        .saturating_add(reliability_faults)
        .saturating_add(peripherals_faults);

    let mut nominal_count = 0u8;
    let mut degraded_count = 0u8;
    let mut faulted_count = 0u8;
    let mut full_score_permille = 1_000u16;
    let mut worst_rank = 0u8;
    let mut worst_score = u16::MAX;
    let mut worst_domain = "none".to_string();
    let mut floor_domain_score_permille = u16::MAX;

    for d in &domains {
        floor_domain_score_permille = floor_domain_score_permille.min(d.score_permille);
        match d.verdict {
            UiFullNodeHealthVerdict::Nominal => nominal_count = nominal_count.saturating_add(1),
            UiFullNodeHealthVerdict::Degraded => {
                degraded_count = degraded_count.saturating_add(1);
                full_score_permille =
                    full_score_permille.saturating_sub(DEFAULT_FULL_NODE_DEGRADED_PENALTY);
            }
            UiFullNodeHealthVerdict::Faulted => {
                faulted_count = faulted_count.saturating_add(1);
                full_score_permille =
                    full_score_permille.saturating_sub(DEFAULT_FULL_NODE_FAULTED_PENALTY);
            }
        }
        let rank = d.verdict.rank();
        if rank > 0
            && (rank > worst_rank
                || (rank == worst_rank
                    && (worst_domain == "none" || d.score_permille < worst_score)))
        {
            worst_rank = rank;
            worst_score = d.score_permille;
            worst_domain = d.name.clone();
        }
    }

    let overall = if faulted_count > 0 {
        UiFullNodeHealthVerdict::Faulted
    } else if degraded_count > 0 {
        UiFullNodeHealthVerdict::Degraded
    } else {
        UiFullNodeHealthVerdict::Nominal
    };

    let active_domain_mask = FULL_NODE_HEALTH_FULL_MASK;
    let active_domain_count = active_domain_mask.count_ones() as u8;
    let issues = evaluate_policy_issues(
        overall,
        active_domain_count,
        degraded_count,
        faulted_count,
        full_score_permille,
        total_faults,
        &domains,
    );
    let ok = issues.is_empty();

    UiFullNodeHealthBoardSummary {
        url: url.to_string(),
        target,
        source: UiFullNodeHealthSource::Derived,
        ok,
        overall,
        worst_domain,
        active_domain_mask,
        active_domain_count,
        nominal_count,
        degraded_count,
        faulted_count,
        full_score_permille,
        floor_domain_score_permille,
        total_faults,
        domains,
        note: Some(
            "derived from /v1/metrics + /v1/health + /v1/logs (/v1/node/full-health absent)".into(),
        ),
        issues,
    }
}

fn evaluate_policy_issues(
    overall: UiFullNodeHealthVerdict,
    active_domain_count: u8,
    degraded_count: u8,
    faulted_count: u8,
    full_score_permille: u16,
    total_faults: u32,
    domains: &[UiFullNodeDomainEntry],
) -> Vec<String> {
    let mut issues = Vec::new();
    if full_score_permille < DEFAULT_FULL_NODE_REQUIRED_SCORE_PERMILLE {
        issues.push(format!(
            "full_score_permille {full_score_permille} < required {DEFAULT_FULL_NODE_REQUIRED_SCORE_PERMILLE}"
        ));
    }
    if active_domain_count < DEFAULT_FULL_NODE_REQUIRED_ACTIVE_DOMAINS {
        issues.push(format!(
            "active_domain_count {active_domain_count} < required {DEFAULT_FULL_NODE_REQUIRED_ACTIVE_DOMAINS}"
        ));
    }
    for d in domains {
        if d.present && d.score_permille < DEFAULT_FULL_NODE_REQUIRED_DOMAIN_SCORE_PERMILLE {
            issues.push(format!(
                "domain `{}` score_permille {} < required {DEFAULT_FULL_NODE_REQUIRED_DOMAIN_SCORE_PERMILLE}",
                d.name, d.score_permille
            ));
        }
    }
    if degraded_count > 0 {
        issues.push(format!("degraded_count {degraded_count} > 0"));
    }
    if faulted_count > 0 || overall == UiFullNodeHealthVerdict::Faulted {
        issues.push(format!(
            "faulted_count={faulted_count} overall={}",
            overall.as_str()
        ));
    }
    if total_faults > 0 {
        issues.push(format!("total_faults {total_faults} > 0"));
    }
    issues
}

fn failing_board_summary(
    url: &str,
    target: &str,
    source: UiFullNodeHealthSource,
    issue: String,
) -> UiFullNodeHealthBoardSummary {
    let domains = FULL_NODE_DOMAIN_NAMES
        .iter()
        .map(|&name| UiFullNodeDomainEntry {
            name: name.to_string(),
            present: false,
            verdict: UiFullNodeHealthVerdict::Nominal,
            score_permille: 0,
        })
        .collect();
    UiFullNodeHealthBoardSummary {
        url: url.to_string(),
        target: target.to_string(),
        source,
        ok: false,
        overall: UiFullNodeHealthVerdict::Faulted,
        worst_domain: "none".into(),
        active_domain_mask: 0,
        active_domain_count: 0,
        nominal_count: 0,
        degraded_count: 0,
        faulted_count: 0,
        full_score_permille: 0,
        floor_domain_score_permille: 0,
        total_faults: 0,
        domains,
        note: Some(issue.clone()),
        issues: vec![issue],
    }
}

fn domain_index(name: &str) -> Option<usize> {
    FULL_NODE_DOMAIN_NAMES.iter().position(|&d| d == name)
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
            for (idx, item) in items.iter().enumerate() {
                let child = format!("{path}[{idx}]");
                reject_forbidden_min_keys(item, &child)?;
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

fn req_str<'a>(obj: &'a serde_json::Map<String, Value>, field: &str) -> Result<&'a str, String> {
    obj.get(field)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("missing string `{field}`"))
}

fn req_bool(obj: &serde_json::Map<String, Value>, field: &str) -> Result<bool, String> {
    obj.get(field)
        .and_then(Value::as_bool)
        .ok_or_else(|| format!("missing boolean `{field}`"))
}

fn req_u64(obj: &serde_json::Map<String, Value>, field: &str) -> Result<u64, String> {
    obj.get(field)
        .and_then(Value::as_u64)
        .ok_or_else(|| format!("missing non-negative integer `{field}`"))
}

fn req_u8(obj: &serde_json::Map<String, Value>, field: &str) -> Result<u8, String> {
    let raw = req_u64(obj, field)?;
    u8::try_from(raw).map_err(|_| format!("`{field}` value {raw} exceeds u8"))
}

fn req_u16(obj: &serde_json::Map<String, Value>, field: &str) -> Result<u16, String> {
    let raw = req_u64(obj, field)?;
    u16::try_from(raw).map_err(|_| format!("`{field}` value {raw} exceeds u16"))
}

fn req_u32(obj: &serde_json::Map<String, Value>, field: &str) -> Result<u32, String> {
    let raw = req_u64(obj, field)?;
    u32::try_from(raw).map_err(|_| format!("`{field}` value {raw} exceeds u32"))
}

fn req_mask_u8(obj: &serde_json::Map<String, Value>, field: &str) -> Result<u8, String> {
    let Some(val) = obj.get(field) else {
        return Err(format!("missing `{field}`"));
    };
    let raw = if let Some(n) = val.as_u64() {
        n
    } else if let Some(s) = val.as_str() {
        let trimmed = s.trim();
        let hex = trimmed
            .strip_prefix("0x")
            .or_else(|| trimmed.strip_prefix("0X"))
            .ok_or_else(|| format!("`{field}` string `{s}` must be 0x-prefixed hex"))?;
        u64::from_str_radix(hex, 16).map_err(|err| format!("invalid hex `{field}` `{s}`: {err}"))?
    } else {
        return Err(format!(
            "`{field}` must be a non-negative integer or 0x-prefixed hex string"
        ));
    };
    u8::try_from(raw).map_err(|_| format!("`{field}` 0x{raw:x} exceeds u8"))
}

fn json_f64(val: &Value, keys: &[&str]) -> Option<f64> {
    for &k in keys {
        if let Some(v) = val.get(k) {
            if let Some(f) = v.as_f64() {
                if f.is_finite() {
                    return Some(f);
                }
            } else if let Some(s) = v.as_str()
                && let Ok(f) = s.trim().parse::<f64>()
                && f.is_finite()
            {
                return Some(f);
            }
        }
    }
    None
}

fn json_u64(val: &Value, keys: &[&str]) -> Option<u64> {
    for &k in keys {
        if let Some(v) = val.get(k) {
            if let Some(n) = v.as_u64() {
                return Some(n);
            } else if let Some(f) = v.as_f64()
                && f.is_finite()
                && f >= 0.0
            {
                return Some(f.round() as u64);
            }
        }
    }
    None
}

fn json_u32(val: &Value, keys: &[&str]) -> Option<u32> {
    json_u64(val, keys).map(|n| u32::try_from(n).unwrap_or(u32::MAX))
}

fn extract_log_lines(logs: Option<&Value>) -> Vec<String> {
    let Some(val) = logs else {
        return Vec::new();
    };
    if let Some(arr) = val.get("lines").and_then(Value::as_array) {
        return arr
            .iter()
            .filter_map(Value::as_str)
            .map(ToString::to_string)
            .collect();
    }
    if let Some(arr) = val.as_array() {
        return arr
            .iter()
            .filter_map(Value::as_str)
            .map(ToString::to_string)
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
    let authority = stripped.split('/').next().unwrap_or(stripped);
    let host_port = authority.split('@').next_back().unwrap_or(authority);
    let clean = host_port
        .trim_start_matches('[')
        .split(']')
        .next()
        .unwrap_or(host_port);
    if clean.is_empty() {
        "board".into()
    } else {
        clean.to_string()
    }
}

fn parse_http_host_port(url: &str) -> Result<(String, u16, String), String> {
    let rest = url
        .trim()
        .strip_prefix("http://")
        .ok_or_else(|| format!("unsupported URL scheme `{url}` (only http:// is supported)"))?;
    let (authority, base_path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, ""),
    };
    let host_port = authority.split('@').next_back().unwrap_or(authority);
    let (host, port) = if let Some(bracketed) = host_port.strip_prefix('[') {
        let end = bracketed
            .find(']')
            .ok_or_else(|| format!("malformed IPv6 host in `{url}`"))?;
        let host = bracketed[..end].to_string();
        let after = &bracketed[end + 1..];
        let port = if let Some(p) = after.strip_prefix(':') {
            p.parse::<u16>()
                .map_err(|err| format!("invalid port in `{url}`: {err}"))?
        } else {
            80
        };
        (host, port)
    } else if let Some(colon) = host_port.rfind(':') {
        let host = host_port[..colon].to_string();
        let port = host_port[colon + 1..]
            .parse::<u16>()
            .map_err(|err| format!("invalid port in `{url}`: {err}"))?;
        (host, port)
    } else {
        (host_port.to_string(), 80)
    };
    let prefix = base_path.trim_end_matches('/').to_string();
    Ok((host, port, prefix))
}

fn http_get_json_status(
    base_url: &str,
    path: &str,
    timeout: Duration,
) -> Result<(u16, Value), String> {
    let (host, port, prefix) = parse_http_host_port(base_url)?;
    let full_path = if prefix.is_empty() {
        path.to_string()
    } else {
        format!("{prefix}{path}")
    };
    let addr: SocketAddr = (host.as_str(), port)
        .to_socket_addrs()
        .map_err(|err| format!("resolving {host}:{port}: {err}"))?
        .next()
        .ok_or_else(|| format!("no socket address for {host}:{port}"))?;

    let mut stream = TcpStream::connect_timeout(&addr, timeout)
        .map_err(|err| format!("connecting to {addr}: {err}"))?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));

    let req = format!(
        "GET {full_path} HTTP/1.1\r\nHost: {host}:{port}\r\nAccept: application/json\r\nConnection: close\r\n\r\n"
    );
    stream
        .write_all(req.as_bytes())
        .map_err(|err| format!("writing HTTP request to {addr}: {err}"))?;

    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                if buf.len().saturating_add(n) > MAX_HTTP_RESPONSE_BYTES {
                    return Err(format!(
                        "HTTP response from {base_url}{path} exceeded {MAX_HTTP_RESPONSE_BYTES} bytes"
                    ));
                }
                buf.extend_from_slice(&chunk[..n]);
            }
            Err(err)
                if matches!(
                    err.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                if !buf.is_empty() {
                    break;
                }
                return Err(format!("timed out reading {base_url}{path}: {err}"));
            }
            Err(err) => return Err(format!("reading {base_url}{path}: {err}")),
        }
    }

    let split = buf
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| format!("malformed HTTP response from {base_url}{path}"))?;
    let header_bytes = &buf[..split];
    let body_bytes = &buf[split + 4..];

    let header_str = String::from_utf8_lossy(header_bytes);
    let status = header_str
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse::<u16>().ok())
        .ok_or_else(|| format!("missing HTTP status code from {base_url}{path}"))?;

    let is_chunked = header_str.lines().any(|line| {
        let lower = line.to_ascii_lowercase();
        lower.starts_with("transfer-encoding:") && lower.contains("chunked")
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
        .map_err(|err| format!("parsing JSON from {base_url}{path}: {err}"))?;
    Ok((status, val))
}

fn decode_chunked_body(raw: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    while pos < raw.len() {
        let rel_end = raw[pos..]
            .windows(2)
            .position(|w| w == b"\r\n")
            .ok_or_else(|| "malformed chunked encoding header".to_string())?;
        let size_line = std::str::from_utf8(&raw[pos..pos + rel_end])
            .map_err(|err| format!("invalid UTF-8 chunk size: {err}"))?;
        let size_hex = size_line.split(';').next().unwrap_or("").trim();
        let size = usize::from_str_radix(size_hex, 16)
            .map_err(|err| format!("invalid chunk size `{size_hex}`: {err}"))?;
        pos += rel_end + 2;
        if size == 0 {
            break;
        }
        if pos.saturating_add(size) > raw.len() {
            return Err("truncated chunked HTTP body".into());
        }
        out.extend_from_slice(&raw[pos..pos + size]);
        pos += size;
        if pos + 2 <= raw.len() && &raw[pos..pos + 2] == b"\r\n" {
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
                            ("measured_nominal", "/v1/node/full-health") => (
                                200,
                                r#"{"overall":"nominal","worst_domain":"none","active_domain_mask":127,"nominal_count":7,"degraded_count":0,"faulted_count":0,"full_score_permille":1000,"total_faults":0,"domains":[{"name":"vision","present":true,"verdict":"nominal","score_permille":1000},{"name":"media","present":true,"verdict":"nominal","score_permille":1000},{"name":"runtime","present":true,"verdict":"nominal","score_permille":1000},{"name":"platform","present":true,"verdict":"nominal","score_permille":1000},{"name":"ops","present":true,"verdict":"nominal","score_permille":1000},{"name":"reliability","present":true,"verdict":"nominal","score_permille":1000},{"name":"peripherals","present":true,"verdict":"nominal","score_permille":1000}]}"#,
                            ),
                            ("derived_nominal", "/v1/node/full-health") => {
                                (404, r#"{"error":"not_found"}"#)
                            }
                            ("derived_nominal", "/v1/metrics") => (
                                200,
                                r#"{"fps":45.0,"frames_ok":300,"frames_err":0,"loop_p99_ms":16.5,"loop_max_ms":18.0,"heap_free_bytes":220000,"uptime_s":120,"cpu_temp_c":46.0}"#,
                            ),
                            ("derived_nominal", "/v1/health") => {
                                (200, r#"{"status":"ok","uptime_s":120}"#)
                            }
                            ("derived_nominal", "/v1/logs") => {
                                (200, r#"{"lines":["I node: all 7 domains nominal"]}"#)
                            }
                            ("measured_degraded", "/v1/node/full-health") => (
                                200,
                                r#"{"overall":"degraded","worst_domain":"ops","active_domain_mask":127,"nominal_count":5,"degraded_count":2,"faulted_count":0,"full_score_permille":760,"total_faults":0,"domains":[{"name":"vision","present":true,"verdict":"degraded","score_permille":860},{"name":"media","present":true,"verdict":"nominal","score_permille":1000},{"name":"runtime","present":true,"verdict":"nominal","score_permille":1000},{"name":"platform","present":true,"verdict":"nominal","score_permille":1000},{"name":"ops","present":true,"verdict":"degraded","score_permille":810},{"name":"reliability","present":true,"verdict":"nominal","score_permille":1000},{"name":"peripherals","present":true,"verdict":"nominal","score_permille":1000}]}"#,
                            ),
                            ("measured_faulted", "/v1/node/full-health") => (
                                200,
                                r#"{"overall":"faulted","worst_domain":"platform","active_domain_mask":127,"nominal_count":6,"degraded_count":0,"faulted_count":1,"full_score_permille":650,"total_faults":3,"domains":[{"name":"vision","present":true,"verdict":"nominal","score_permille":1000},{"name":"media","present":true,"verdict":"nominal","score_permille":1000},{"name":"runtime","present":true,"verdict":"nominal","score_permille":1000},{"name":"platform","present":true,"verdict":"faulted","score_permille":520},{"name":"ops","present":true,"verdict":"nominal","score_permille":1000},{"name":"reliability","present":true,"verdict":"nominal","score_permille":1000},{"name":"peripherals","present":true,"verdict":"nominal","score_permille":1000}]}"#,
                            ),
                            ("bad_min_key", "/v1/node/full-health") => (
                                200,
                                r#"{"overall":"nominal","worst_domain":"none","active_domain_mask":127,"nominal_count":7,"degraded_count":0,"faulted_count":0,"full_score_permille":1000,"total_faults":0,"min_score":1000,"domains":[{"name":"vision","present":true,"verdict":"nominal","score_permille":1000},{"name":"media","present":true,"verdict":"nominal","score_permille":1000},{"name":"runtime","present":true,"verdict":"nominal","score_permille":1000},{"name":"platform","present":true,"verdict":"nominal","score_permille":1000},{"name":"ops","present":true,"verdict":"nominal","score_permille":1000},{"name":"reliability","present":true,"verdict":"nominal","score_permille":1000},{"name":"peripherals","present":true,"verdict":"nominal","score_permille":1000}]}"#,
                            ),
                            ("bad_mask", "/v1/node/full-health") => (
                                200,
                                r#"{"overall":"nominal","worst_domain":"none","active_domain_mask":128,"nominal_count":1,"degraded_count":0,"faulted_count":0,"full_score_permille":1000,"total_faults":0,"domains":[{"name":"vision","present":false,"verdict":"nominal","score_permille":0},{"name":"media","present":false,"verdict":"nominal","score_permille":0},{"name":"runtime","present":false,"verdict":"nominal","score_permille":0},{"name":"platform","present":false,"verdict":"nominal","score_permille":0},{"name":"ops","present":false,"verdict":"nominal","score_permille":0},{"name":"reliability","present":false,"verdict":"nominal","score_permille":0},{"name":"peripherals","present":false,"verdict":"nominal","score_permille":0}]}"#,
                            ),
                            ("bad_absent_score", "/v1/node/full-health") => (
                                200,
                                r#"{"overall":"nominal","worst_domain":"none","active_domain_mask":63,"nominal_count":6,"degraded_count":0,"faulted_count":0,"full_score_permille":1000,"total_faults":0,"domains":[{"name":"vision","present":true,"verdict":"nominal","score_permille":1000},{"name":"media","present":true,"verdict":"nominal","score_permille":1000},{"name":"runtime","present":true,"verdict":"nominal","score_permille":1000},{"name":"platform","present":true,"verdict":"nominal","score_permille":1000},{"name":"ops","present":true,"verdict":"nominal","score_permille":1000},{"name":"reliability","present":true,"verdict":"nominal","score_permille":1000},{"name":"peripherals","present":false,"verdict":"nominal","score_permille":100}]}"#,
                            ),
                            ("bad_worst_domain", "/v1/node/full-health") => (
                                200,
                                r#"{"overall":"degraded","worst_domain":"vision","active_domain_mask":127,"nominal_count":5,"degraded_count":2,"faulted_count":0,"full_score_permille":760,"total_faults":0,"domains":[{"name":"vision","present":true,"verdict":"degraded","score_permille":900},{"name":"media","present":true,"verdict":"nominal","score_permille":1000},{"name":"runtime","present":true,"verdict":"nominal","score_permille":1000},{"name":"platform","present":true,"verdict":"nominal","score_permille":1000},{"name":"ops","present":true,"verdict":"degraded","score_permille":810},{"name":"reliability","present":true,"verdict":"nominal","score_permille":1000},{"name":"peripherals","present":true,"verdict":"nominal","score_permille":1000}]}"#,
                            ),
                            ("bad_zero_mask_faults", "/v1/node/full-health") => (
                                200,
                                r#"{"overall":"nominal","worst_domain":"none","active_domain_mask":0,"nominal_count":0,"degraded_count":0,"faulted_count":0,"full_score_permille":1000,"total_faults":1,"domains":[{"name":"vision","present":false,"verdict":"nominal","score_permille":0},{"name":"media","present":false,"verdict":"nominal","score_permille":0},{"name":"runtime","present":false,"verdict":"nominal","score_permille":0},{"name":"platform","present":false,"verdict":"nominal","score_permille":0},{"name":"ops","present":false,"verdict":"nominal","score_permille":0},{"name":"reliability","present":false,"verdict":"nominal","score_permille":0},{"name":"peripherals","present":false,"verdict":"nominal","score_permille":0}]}"#,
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
    fn inspects_measured_derived_degraded_faulted_and_rejects_min_mask_and_domain_mismatches() {
        // 1. Public IP must be rejected fail-closed.
        let err = fetch_ui_full_node_health("pub", "http://8.8.8.8/", Duration::from_secs(1))
            .unwrap_err();
        assert!(err.to_string().contains("local") || err.to_string().contains("public"));

        // 2. Measured nominal + derived nominal -> PASS, zero min.
        let (m_addr, m_stop, m_srv) = spawn_mock("measured_nominal");
        let (d_addr, d_stop, d_srv) = spawn_mock("derived_nominal");
        let rep = fetch_fleet_ui_full_node_health(
            &[
                ("mcu0".into(), format!("http://{m_addr}/")),
                ("mcu1".into(), format!("http://{d_addr}/")),
            ],
            Duration::from_secs(2),
        )
        .unwrap();
        m_stop.store(true, Ordering::Relaxed);
        d_stop.store(true, Ordering::Relaxed);
        m_srv.join().unwrap();
        d_srv.join().unwrap();

        assert!(rep.ok);
        assert_eq!(rep.worst_overall, UiFullNodeHealthVerdict::Nominal);
        assert_eq!(rep.worst_domain, "none");
        assert_eq!(rep.board_count, 2);
        assert_eq!(rep.passing_boards, 2);
        assert_eq!(rep.floor_full_score_permille, 1_000);
        assert_eq!(rep.floor_domain_score_permille, 1_000);
        assert_eq!(rep.floor_active_domains, 7);
        assert_eq!(rep.common_active_domain_mask, 0x7F);
        assert_eq!(rep.total_active_domains, 14);
        assert_eq!(rep.total_nominal_domains, 14);
        assert_eq!(rep.total_faults, 0);
        assert_eq!(rep.boards[0].source, UiFullNodeHealthSource::Measured);
        assert_eq!(rep.boards[1].source, UiFullNodeHealthSource::Derived);
        let raw_json = serde_json::to_string(&rep).unwrap();
        assert!(!raw_json.contains("\"min") && !raw_json.contains("_min"));
        let md = render_ui_full_node_health_markdown(&rep);
        assert!(md.contains("MCU 7-Domain Full-Node Health"));
        assert!(md.contains("PASS"));

        // 3. Measured degraded -> FAIL with tie-break worst_domain == "ops".
        let (deg_addr, deg_stop, deg_srv) = spawn_mock("measured_degraded");
        let deg_rep = fetch_fleet_ui_full_node_health(
            &[("deg".into(), format!("http://{deg_addr}/"))],
            Duration::from_secs(2),
        )
        .unwrap();
        deg_stop.store(true, Ordering::Relaxed);
        deg_srv.join().unwrap();
        assert!(!deg_rep.ok);
        assert_eq!(deg_rep.worst_overall, UiFullNodeHealthVerdict::Degraded);
        assert_eq!(deg_rep.worst_domain, "ops");
        assert_eq!(deg_rep.floor_full_score_permille, 760);
        assert_eq!(deg_rep.floor_domain_score_permille, 810);

        // 4. Measured faulted -> FAIL.
        let (flt_addr, flt_stop, flt_srv) = spawn_mock("measured_faulted");
        let flt_rep = fetch_fleet_ui_full_node_health(
            &[("flt".into(), format!("http://{flt_addr}/"))],
            Duration::from_secs(2),
        )
        .unwrap();
        flt_stop.store(true, Ordering::Relaxed);
        flt_srv.join().unwrap();
        assert!(!flt_rep.ok);
        assert_eq!(flt_rep.worst_overall, UiFullNodeHealthVerdict::Faulted);
        assert_eq!(flt_rep.worst_domain, "platform");
        assert_eq!(flt_rep.floor_full_score_permille, 650);
        assert_eq!(flt_rep.floor_domain_score_permille, 520);
        assert_eq!(flt_rep.total_faults, 3);
        assert_eq!(flt_rep.worst_board_faults, 3);

        // 5. Fail-closed on forbidden min key, bad mask, absent non-zero score, worst_domain mismatch, zero-mask faults.
        for (mode, expected_substr) in [
            ("bad_min_key", "min"),
            ("bad_mask", "active_domain_mask"),
            ("bad_absent_score", "absent domain"),
            ("bad_worst_domain", "worst_domain"),
            ("bad_zero_mask_faults", "total_faults"),
        ] {
            let (addr, stop, srv) = spawn_mock(mode);
            let s =
                fetch_ui_full_node_health(mode, &format!("http://{addr}/"), Duration::from_secs(2))
                    .unwrap();
            stop.store(true, Ordering::Relaxed);
            srv.join().unwrap();
            assert!(!s.ok, "mode {mode} should fail closed");
            assert!(
                s.issues.iter().any(|i| i.contains(expected_substr)),
                "mode {mode} expected `{expected_substr}` in {:?}",
                s.issues
            );
        }
    }
}
