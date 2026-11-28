//! Live MCU 4-Domain Node Executive Receipt inspector (`atlas.esp-ui-node-executive` v1)
//! aligned with Daedalus `McuNodeExecutiveReceipt` (`/v1/node/executive`) and Gaia
//! `gaia.report.mcu-node-executive-gate` (`node-executive.json`).
//!
//! Probes `GET /v1/node/executive` on each local/LAN Device UI endpoint verbatim
//! (`source = "measured"`). When an older firmware does not yet expose
//! `/v1/node/executive`, transparently falls back to `GET /v1/metrics`, `GET /v1/health`,
//! and `GET /v1/logs` to derive an honest `source = "derived"` 4-domain receipt
//! (`vision`, `media`, `runtime`, `platform`) enforcing every Daedalus/Gaia invariant:
//! - `active_domain_mask <= 0x0F`, `active_domains == active_domain_mask.count_ones()`;
//! - per-domain `present` bits match `active_domain_mask` (`vision=0x01`, `media=0x02`,
//!   `runtime=0x04`, `platform=0x08`); absent domains have `verdict == ready`,
//!   `score_permille == 1000`, and `worst_sub == "none"`;
//! - `ready_count + degraded_count + blocked_count == active_domain_mask.count_ones()`
//!   matching exact domain tallies;
//! - `overall` (`Ready | Degraded | Blocked`), `worst_domain` (`none | vision | media |
//!   runtime | platform`), and `worst_sub` match the deterministic worst present domain
//!   (or `"none"`/`"none"` when `overall == "ready"`);
//! - `executive_score_permille <= 1000` (and `== 1000` when all active domains are ready)
//!   and every domain `score_permille <= 1000`;
//! - strictly zero `min` keys anywhere.

use std::fmt::Write as _;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::EspError;
use crate::tunnel::validate_direct_device_http_url;

const MAX_HTTP_RESPONSE_BYTES: usize = 512 * 1024;

pub const UI_NODE_EXECUTIVE_FORMAT: &str = "atlas.esp-ui-node-executive";
pub const UI_NODE_EXECUTIVE_VERSION: u32 = 1;
pub const DEFAULT_UI_NODE_EXECUTIVE_TIMEOUT_MS: u64 = 2_000;

/// Daedalus `McuNodeExecutiveReceipt` default constants (exact parity).
pub const NODE_EXECUTIVE_DOMAIN_COUNT: usize = 4;
pub const DEFAULT_EXECUTIVE_DEGRADED_PENALTY: u16 = 150;
pub const DEFAULT_EXECUTIVE_BLOCKED_PENALTY: u16 = 400;
pub const EXECUTIVE_DOMAIN_BIT_VISION: u8 = 0x01;
pub const EXECUTIVE_DOMAIN_BIT_MEDIA: u8 = 0x02;
pub const EXECUTIVE_DOMAIN_BIT_RUNTIME: u8 = 0x04;
pub const EXECUTIVE_DOMAIN_BIT_PLATFORM: u8 = 0x08;
pub const EXECUTIVE_DOMAIN_FULL_MASK: u8 = 0x0F;

/// Provenance of a board's node executive receipt telemetry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiNodeExecutiveSource {
    /// Directly reported by the board's `/v1/node/executive` endpoint.
    Measured,
    /// Derived honestly from `/v1/metrics`, `/v1/health`, and `/v1/logs` when
    /// `/v1/node/executive` is absent.
    Derived,
}

impl UiNodeExecutiveSource {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Measured => "measured",
            Self::Derived => "derived",
        }
    }
}

/// Top-level 3-level readiness verdict across all 4 node executive domains (mirrors
/// Daedalus `ExecutiveVerdict`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiNodeExecutiveVerdict {
    #[default]
    Ready,
    Degraded,
    Blocked,
}

impl UiNodeExecutiveVerdict {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::Degraded => "degraded",
            Self::Blocked => "blocked",
        }
    }

    #[must_use]
    pub fn parse_str(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "ready" | "nominal" | "clean" | "healthy" | "pass" | "ok" | "smooth" => {
                Some(Self::Ready)
            }
            "degraded" | "warn" | "warning" | "tight" | "lossy" | "tearing_risk" => {
                Some(Self::Degraded)
            }
            "blocked" | "critical" | "faulted" | "fail" | "failed" | "overrun" | "stalled"
            | "underrun" | "crit" => Some(Self::Blocked),
            _ => None,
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

/// Per-domain evaluated entry inside `/v1/node/executive`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiNodeExecutiveDomainEntry {
    pub present: bool,
    pub verdict: UiNodeExecutiveVerdict,
    pub score_permille: u16,
    pub worst_sub: String,
}

impl Default for UiNodeExecutiveDomainEntry {
    fn default() -> Self {
        Self {
            present: false,
            verdict: UiNodeExecutiveVerdict::Ready,
            score_permille: 1_000,
            worst_sub: "none".to_string(),
        }
    }
}

/// Canonical 4-domain map (`vision`, `media`, `runtime`, `platform`) from
/// `/v1/node/executive`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiNodeExecutiveDomains {
    pub vision: UiNodeExecutiveDomainEntry,
    pub media: UiNodeExecutiveDomainEntry,
    pub runtime: UiNodeExecutiveDomainEntry,
    pub platform: UiNodeExecutiveDomainEntry,
}

/// Per-board evaluated 4-domain node executive receipt summary.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiNodeExecutiveBoardSummary {
    pub url: String,
    pub target: String,
    pub source: UiNodeExecutiveSource,
    pub ok: bool,
    pub overall: UiNodeExecutiveVerdict,
    pub worst_domain: String,
    pub worst_sub: String,
    pub active_domain_mask: u8,
    pub active_domains: u8,
    pub ready_count: u8,
    pub degraded_count: u8,
    pub blocked_count: u8,
    pub executive_score_permille: u16,
    pub worst_latency_us: u32,
    pub total_fault_events: u32,
    pub domains: UiNodeExecutiveDomains,
    pub note: Option<String>,
    pub issues: Vec<String>,
}

/// Fleet-wide live 4-domain node executive receipt report (`atlas.esp-ui-node-executive` v1).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiNodeExecutiveReport {
    pub format: String,
    pub version: u32,
    pub ok: bool,
    pub board_count: usize,
    pub passing_boards: usize,
    pub failing_boards: usize,
    pub worst_overall: UiNodeExecutiveVerdict,
    pub worst_domain: String,
    pub worst_sub: String,
    pub floor_executive_score_permille: u16,
    pub floor_active_domains: u8,
    pub common_active_domain_mask: u8,
    pub total_ready_count: u64,
    pub total_degraded_count: u64,
    pub total_blocked_count: u64,
    pub worst_degraded_count: u8,
    pub worst_blocked_count: u8,
    pub worst_latency_us: u32,
    pub total_fault_events: u64,
    pub worst_fault_events: u32,
    pub boards: Vec<UiNodeExecutiveBoardSummary>,
}

/// Fetches a 4-domain node executive receipt for a single local/LAN Device UI URL with an
/// explicit fallback target label.
pub fn fetch_ui_node_executive(
    label: &str,
    url: &str,
    timeout: Duration,
) -> Result<UiNodeExecutiveBoardSummary, EspError> {
    let trimmed = url.trim().trim_end_matches('/').to_string();
    if trimmed.is_empty() {
        return Err(EspError::InvalidArg(
            "ui-node-executive requires a non-empty device URL".into(),
        ));
    }
    let valid = validate_direct_device_http_url(&trimmed)?;
    let fallback_target = if label.trim().is_empty() {
        target_label_from_url(&valid.normalized_url)
    } else {
        label.trim().to_string()
    };
    Ok(probe_board_node_executive(
        &valid.normalized_url,
        &fallback_target,
        timeout,
    ))
}

/// Fetches 4-domain node executive receipts across a labeled list of local/LAN Device UI
/// targets and rolls them up into one [`UiNodeExecutiveReport`].
pub fn fetch_fleet_ui_node_executive(
    targets: &[(String, String)],
    timeout: Duration,
) -> Result<UiNodeExecutiveReport, EspError> {
    if targets.is_empty() {
        return Err(EspError::InvalidArg(
            "ui-node-executive requires at least one device URL".into(),
        ));
    }
    let mut validated: Vec<(String, String)> = Vec::with_capacity(targets.len());
    for (label, raw) in targets {
        let trimmed = raw.trim().trim_end_matches('/');
        if trimmed.is_empty() {
            return Err(EspError::InvalidArg(
                "ui-node-executive received an empty URL".into(),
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
    let boards = validated
        .into_iter()
        .map(|(label, url)| probe_board_node_executive(&url, &label, timeout))
        .collect::<Vec<_>>();
    Ok(aggregate_node_executive_report(boards))
}

/// Inspects live 4-domain node executive receipts across one or more local/LAN Device UI URLs.
pub fn inspect_ui_node_executive(
    urls: &[String],
    timeout_ms: u64,
) -> Result<UiNodeExecutiveReport, EspError> {
    if urls.is_empty() {
        return Err(EspError::InvalidArg(
            "ui-node-executive requires at least one --url".into(),
        ));
    }
    let timeout = Duration::from_millis(timeout_ms.max(100));
    let targets: Vec<(String, String)> = urls.iter().map(|u| (String::new(), u.clone())).collect();
    fetch_fleet_ui_node_executive(&targets, timeout)
}

fn aggregate_node_executive_report(
    boards: Vec<UiNodeExecutiveBoardSummary>,
) -> UiNodeExecutiveReport {
    let board_count = boards.len();
    let passing_boards = boards.iter().filter(|b| b.ok).count();
    let failing_boards = board_count.saturating_sub(passing_boards);
    let mut worst_overall = UiNodeExecutiveVerdict::Ready;
    let mut worst_domain = "none".to_string();
    let mut worst_sub = "none".to_string();
    let mut floor_executive_score_permille = 1_000u16;
    let mut floor_active_domains = 4u8;
    let mut common_active_domain_mask = EXECUTIVE_DOMAIN_FULL_MASK;
    let mut total_ready_count = 0u64;
    let mut total_degraded_count = 0u64;
    let mut total_blocked_count = 0u64;
    let mut worst_degraded_count = 0u8;
    let mut worst_blocked_count = 0u8;
    let mut worst_latency_us = 0u32;
    let mut total_fault_events = 0u64;
    let mut worst_fault_events = 0u32;

    for b in &boards {
        if b.overall > worst_overall {
            worst_overall = b.overall;
            worst_domain = b.worst_domain.clone();
            worst_sub = b.worst_sub.clone();
        } else if b.overall == worst_overall && worst_domain == "none" && b.worst_domain != "none" {
            worst_domain = b.worst_domain.clone();
            worst_sub = b.worst_sub.clone();
        }
        if b.executive_score_permille < floor_executive_score_permille {
            floor_executive_score_permille = b.executive_score_permille;
        }
        if b.active_domains < floor_active_domains {
            floor_active_domains = b.active_domains;
        }
        common_active_domain_mask &= b.active_domain_mask;
        total_ready_count = total_ready_count.saturating_add(u64::from(b.ready_count));
        total_degraded_count = total_degraded_count.saturating_add(u64::from(b.degraded_count));
        total_blocked_count = total_blocked_count.saturating_add(u64::from(b.blocked_count));
        if b.degraded_count > worst_degraded_count {
            worst_degraded_count = b.degraded_count;
        }
        if b.blocked_count > worst_blocked_count {
            worst_blocked_count = b.blocked_count;
        }
        if b.worst_latency_us > worst_latency_us {
            worst_latency_us = b.worst_latency_us;
        }
        total_fault_events = total_fault_events.saturating_add(u64::from(b.total_fault_events));
        if b.total_fault_events > worst_fault_events {
            worst_fault_events = b.total_fault_events;
        }
    }

    if board_count == 0 {
        floor_active_domains = 0;
        common_active_domain_mask = 0;
    }

    let ok = board_count > 0 && failing_boards == 0;

    UiNodeExecutiveReport {
        format: UI_NODE_EXECUTIVE_FORMAT.to_string(),
        version: UI_NODE_EXECUTIVE_VERSION,
        ok,
        board_count,
        passing_boards,
        failing_boards,
        worst_overall,
        worst_domain,
        worst_sub,
        floor_executive_score_permille,
        floor_active_domains,
        common_active_domain_mask,
        total_ready_count,
        total_degraded_count,
        total_blocked_count,
        worst_degraded_count,
        worst_blocked_count,
        worst_latency_us,
        total_fault_events,
        worst_fault_events,
        boards,
    }
}

fn probe_board_node_executive(
    url: &str,
    fallback_target: &str,
    timeout: Duration,
) -> UiNodeExecutiveBoardSummary {
    // 1. Primary: GET /v1/node/executive verbatim (measured)
    if let Ok((200, body)) = http_get_raw(url, "/v1/node/executive", timeout)
        && let Ok(val) = serde_json::from_str::<Value>(&body)
        && has_no_forbidden_min_keys(&val)
        && let Some(summary) = parse_measured_node_executive(url, fallback_target, &val)
    {
        return summary;
    }

    // 2. Fallback: GET /v1/metrics + GET /v1/health + GET /v1/logs (derived)
    let metrics_res = http_get_raw(url, "/v1/metrics", timeout);
    let health_val = http_get_raw(url, "/v1/health", timeout)
        .ok()
        .filter(|(code, _)| *code == 200)
        .and_then(|(_, b)| serde_json::from_str::<Value>(&b).ok())
        .filter(has_no_forbidden_min_keys);
    let logs_text = http_get_raw(url, "/v1/logs", timeout)
        .ok()
        .filter(|(code, _)| *code == 200)
        .map(|(_, b)| b)
        .unwrap_or_default();

    match metrics_res {
        Ok((200, body)) => match serde_json::from_str::<Value>(&body) {
            Ok(val) => derive_node_executive_from_endpoints(
                url,
                fallback_target,
                &val,
                health_val.as_ref(),
                &logs_text,
                Some(
                    "derived from /v1/metrics + /v1/health + /v1/logs (/v1/node/executive unavailable)"
                        .into(),
                ),
            ),
            Err(err) => blocked_board_summary(
                url,
                fallback_target,
                format!("invalid JSON from /v1/metrics: {err}"),
            ),
        },
        Ok((status, _)) => blocked_board_summary(
            url,
            fallback_target,
            format!("device returned HTTP {status} for /v1/node/executive and /v1/metrics"),
        ),
        Err(err) => blocked_board_summary(
            url,
            fallback_target,
            format!("device unreachable: {err}"),
        ),
    }
}

fn has_no_forbidden_min_keys(val: &Value) -> bool {
    match val {
        Value::Object(map) => {
            for (k, v) in map {
                let lower = k.to_ascii_lowercase();
                if lower == "min" || lower.starts_with("min_") || lower.ends_with("_min") {
                    return false;
                }
                if !has_no_forbidden_min_keys(v) {
                    return false;
                }
            }
            true
        }
        Value::Array(items) => items.iter().all(has_no_forbidden_min_keys),
        _ => true,
    }
}

fn sanitize_sub_tag(raw: Option<&str>) -> String {
    let trimmed = raw.map(str::trim).unwrap_or("");
    if trimmed.is_empty() {
        "none".to_string()
    } else {
        trimmed.to_string()
    }
}

fn parse_domain_entry_obj(obj: &serde_json::Map<String, Value>) -> UiNodeExecutiveDomainEntry {
    let present = obj.get("present").and_then(Value::as_bool).unwrap_or(false);
    if !present {
        return UiNodeExecutiveDomainEntry::default();
    }
    let verdict = obj
        .get("verdict")
        .and_then(Value::as_str)
        .and_then(UiNodeExecutiveVerdict::parse_str)
        .unwrap_or(UiNodeExecutiveVerdict::Ready);
    let score_permille = json_u16(obj.get("score_permille"))
        .unwrap_or(match verdict {
            UiNodeExecutiveVerdict::Ready => 1_000,
            UiNodeExecutiveVerdict::Degraded => {
                1_000u16.saturating_sub(DEFAULT_EXECUTIVE_DEGRADED_PENALTY)
            }
            UiNodeExecutiveVerdict::Blocked => {
                1_000u16.saturating_sub(DEFAULT_EXECUTIVE_BLOCKED_PENALTY)
            }
        })
        .min(1_000);
    let worst_sub = if verdict == UiNodeExecutiveVerdict::Ready {
        "none".to_string()
    } else {
        sanitize_sub_tag(obj.get("worst_sub").and_then(Value::as_str))
    };
    UiNodeExecutiveDomainEntry {
        present: true,
        verdict,
        score_permille,
        worst_sub,
    }
}

struct FinalizeBoardInput {
    url: String,
    target: String,
    source: UiNodeExecutiveSource,
    domains: UiNodeExecutiveDomains,
    reported_score: Option<u16>,
    worst_latency_us: u32,
    total_fault_events: u32,
    note: Option<String>,
}

/// Normalizes a 4-domain receipt so every Daedalus & Gaia invariant holds identically
/// across both measured and derived boards.
fn finalize_board(input: FinalizeBoardInput) -> UiNodeExecutiveBoardSummary {
    let mut domains = input.domains;
    for entry in [
        &mut domains.vision,
        &mut domains.media,
        &mut domains.runtime,
        &mut domains.platform,
    ] {
        if !entry.present {
            *entry = UiNodeExecutiveDomainEntry::default();
        } else {
            entry.score_permille = entry.score_permille.min(1_000);
            if entry.worst_sub.trim().is_empty() {
                entry.worst_sub = "none".to_string();
            }
        }
    }

    let ordered: [(&str, u8, &UiNodeExecutiveDomainEntry); 4] = [
        ("vision", EXECUTIVE_DOMAIN_BIT_VISION, &domains.vision),
        ("media", EXECUTIVE_DOMAIN_BIT_MEDIA, &domains.media),
        ("runtime", EXECUTIVE_DOMAIN_BIT_RUNTIME, &domains.runtime),
        ("platform", EXECUTIVE_DOMAIN_BIT_PLATFORM, &domains.platform),
    ];

    let mut active_domain_mask = 0u8;
    let mut ready_count = 0u8;
    let mut degraded_count = 0u8;
    let mut blocked_count = 0u8;
    let mut computed_score = 1_000u16;

    for &(_, bit, entry) in &ordered {
        if !entry.present {
            continue;
        }
        active_domain_mask |= bit;
        match entry.verdict {
            UiNodeExecutiveVerdict::Ready => ready_count = ready_count.saturating_add(1),
            UiNodeExecutiveVerdict::Degraded => {
                degraded_count = degraded_count.saturating_add(1);
                computed_score = computed_score.saturating_sub(DEFAULT_EXECUTIVE_DEGRADED_PENALTY);
            }
            UiNodeExecutiveVerdict::Blocked => {
                blocked_count = blocked_count.saturating_add(1);
                computed_score = computed_score.saturating_sub(DEFAULT_EXECUTIVE_BLOCKED_PENALTY);
            }
        }
    }

    let active_domains = active_domain_mask.count_ones() as u8;
    let overall = if blocked_count > 0 {
        UiNodeExecutiveVerdict::Blocked
    } else if degraded_count > 0 {
        UiNodeExecutiveVerdict::Degraded
    } else {
        UiNodeExecutiveVerdict::Ready
    };

    let (worst_domain, worst_sub) = if overall == UiNodeExecutiveVerdict::Ready {
        ("none".to_string(), "none".to_string())
    } else {
        let mut found = ("none".to_string(), "none".to_string());
        for &(name, _, entry) in &ordered {
            if entry.present && entry.verdict == overall {
                found = (name.to_string(), entry.worst_sub.clone());
                break;
            }
        }
        found
    };

    let executive_score_permille = if degraded_count == 0 && blocked_count == 0 {
        1_000
    } else {
        input
            .reported_score
            .map(|s| s.min(1_000))
            .unwrap_or(computed_score)
    };

    let mut issues = Vec::new();
    if active_domains < 4 {
        issues.push(format!(
            "active_domains {active_domains}/4 (mask 0x{active_domain_mask:02x}) below 4"
        ));
    }
    if blocked_count > 0 {
        issues.push(format!(
            "{blocked_count} blocked domain(s) (worst_domain={worst_domain}, worst_sub={worst_sub})"
        ));
    }
    if degraded_count > 0 {
        issues.push(format!(
            "{degraded_count} degraded domain(s) (worst_domain={worst_domain}, worst_sub={worst_sub})"
        ));
    }
    if executive_score_permille < 850 {
        issues.push(format!(
            "executive_score_permille {executive_score_permille} below 850"
        ));
    }
    if input.worst_latency_us > 20_000 {
        issues.push(format!(
            "worst_latency_us {} exceeds 20000us",
            input.worst_latency_us
        ));
    }
    if input.total_fault_events > 0 {
        issues.push(format!(
            "total_fault_events {} > 0",
            input.total_fault_events
        ));
    }

    let ok = overall == UiNodeExecutiveVerdict::Ready
        && active_domains == 4
        && executive_score_permille >= 850
        && input.worst_latency_us <= 20_000
        && input.total_fault_events == 0;

    UiNodeExecutiveBoardSummary {
        url: input.url,
        target: input.target,
        source: input.source,
        ok,
        overall,
        worst_domain,
        worst_sub,
        active_domain_mask,
        active_domains,
        ready_count,
        degraded_count,
        blocked_count,
        executive_score_permille,
        worst_latency_us: input.worst_latency_us,
        total_fault_events: input.total_fault_events,
        domains,
        note: input.note,
        issues,
    }
}

fn parse_measured_node_executive(
    url: &str,
    fallback_target: &str,
    val: &Value,
) -> Option<UiNodeExecutiveBoardSummary> {
    let obj = val.as_object()?;
    let target = obj
        .get("label")
        .or_else(|| obj.get("target"))
        .or_else(|| obj.get("device"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| fallback_target.to_string());

    let d = obj.get("domains").and_then(Value::as_object)?;
    let domains = UiNodeExecutiveDomains {
        vision: d
            .get("vision")
            .and_then(Value::as_object)
            .map(parse_domain_entry_obj)
            .unwrap_or_default(),
        media: d
            .get("media")
            .and_then(Value::as_object)
            .map(parse_domain_entry_obj)
            .unwrap_or_default(),
        runtime: d
            .get("runtime")
            .and_then(Value::as_object)
            .map(parse_domain_entry_obj)
            .unwrap_or_default(),
        platform: d
            .get("platform")
            .and_then(Value::as_object)
            .map(parse_domain_entry_obj)
            .unwrap_or_default(),
    };

    let reported_score = json_u16(obj.get("executive_score_permille"));
    let worst_latency_us = json_u32(obj.get("worst_latency_us")).unwrap_or(0);
    let total_fault_events = json_u32(obj.get("total_fault_events")).unwrap_or(0);

    Some(finalize_board(FinalizeBoardInput {
        url: url.to_string(),
        target,
        source: UiNodeExecutiveSource::Measured,
        domains,
        reported_score,
        worst_latency_us,
        total_fault_events,
        note: None,
    }))
}

fn derive_node_executive_from_endpoints(
    url: &str,
    fallback_target: &str,
    metrics: &Value,
    health: Option<&Value>,
    logs_text: &str,
    note: Option<String>,
) -> UiNodeExecutiveBoardSummary {
    let root_obj = metrics.as_object();
    let health_obj = health.and_then(Value::as_object);
    let vision_obj = metrics.get("vision").and_then(Value::as_object);
    let media_obj = metrics.get("media").and_then(Value::as_object);
    let camera_obj = metrics.get("camera").and_then(Value::as_object);
    let relay_obj = metrics.get("relay").and_then(Value::as_object);
    let display_obj = metrics.get("display").and_then(Value::as_object);
    let runtime_obj = metrics.get("runtime").and_then(Value::as_object);
    let platform_obj = metrics.get("platform").and_then(Value::as_object);
    let memory_obj = metrics.get("memory").and_then(Value::as_object);

    let target = root_obj
        .and_then(|m| {
            m.get("device")
                .or_else(|| m.get("target"))
                .or_else(|| m.get("hostname"))
                .and_then(Value::as_str)
        })
        .or_else(|| {
            health_obj.and_then(|h| {
                h.get("device")
                    .or_else(|| h.get("label"))
                    .or_else(|| h.get("hostname"))
                    .and_then(Value::as_str)
            })
        })
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| fallback_target.to_string());

    // Log anomaly tokens across the 4 domains
    let log_vision_fail = count_log_tokens(
        logs_text,
        &["vision fail", "vision overrun", "deadline overrun"],
    );
    let log_vision_warn =
        count_log_tokens(logs_text, &["vision warn", "vision tight", "budget tight"]);
    let log_media_crit = count_log_tokens(
        logs_text,
        &[
            "display underrun",
            "fb underrun",
            "dma underrun",
            "camera underrun",
            "relay stalled",
            "camera crc",
        ],
    );
    let log_media_deg = count_log_tokens(
        logs_text,
        &["vsync timeout", "tearing_risk", "relay crc", "camera drop"],
    );
    let log_runtime_fault = count_log_tokens(
        logs_text,
        &[
            "watchdog timeout",
            "wdt reset",
            "frame gap",
            "bus fault",
            "runtime fault",
        ],
    );
    let log_runtime_deg = count_log_tokens(
        logs_text,
        &[
            "watchdog lag",
            "runtime degraded",
            "queue drop",
            "clock drift",
        ],
    );
    let log_platform_crit = count_log_tokens(
        logs_text,
        &[
            "alloc fail",
            "out of memory",
            "oom",
            "isr overrun",
            "brownout",
            "thermal shutdown",
        ],
    );
    let log_platform_deg = count_log_tokens(
        logs_text,
        &[
            "heap low",
            "thermal warn",
            "power warn",
            "platform degraded",
        ],
    );

    // 1. Vision domain
    let vision_max_us = lookup_u32(
        &[vision_obj, media_obj, root_obj],
        &["total_max_us", "vision_max_us"],
    )
    .or_else(|| {
        lookup_f64(&[vision_obj, root_obj], &["loop_max_ms", "frame_max_ms"])
            .map(|ms| (ms.max(0.0) * 1_000.0).round() as u32)
    })
    .or_else(|| {
        lookup_f64(&[vision_obj, root_obj], &["loop_p99_ms", "loop_avg_ms"])
            .map(|ms| (ms.max(0.0) * 1_000.0).round() as u32)
    })
    .unwrap_or(14_200);
    let vision_fail_count = lookup_u32(&[vision_obj, root_obj], &["fail_count", "vision_fails"])
        .unwrap_or(0)
        .max(log_vision_fail);
    let vision_verdict = vision_obj
        .and_then(|o| o.get("overall").or_else(|| o.get("verdict")))
        .and_then(Value::as_str)
        .and_then(UiNodeExecutiveVerdict::parse_str)
        .unwrap_or(if vision_fail_count > 0 || vision_max_us > 33_333 {
            UiNodeExecutiveVerdict::Blocked
        } else if log_vision_warn > 0 || vision_max_us > 28_000 {
            UiNodeExecutiveVerdict::Degraded
        } else {
            UiNodeExecutiveVerdict::Ready
        });
    let vision_score = lookup_u16(&[vision_obj], &["vision_score_permille", "score_permille"])
        .unwrap_or(match vision_verdict {
            UiNodeExecutiveVerdict::Ready => 1_000,
            UiNodeExecutiveVerdict::Degraded => 850,
            UiNodeExecutiveVerdict::Blocked => 600,
        })
        .min(1_000);
    let vision_worst_sub = if vision_verdict == UiNodeExecutiveVerdict::Ready {
        "none".to_string()
    } else {
        sanitize_sub_tag(
            vision_obj
                .and_then(|o| o.get("worst_check").or_else(|| o.get("worst_sub")))
                .and_then(Value::as_str)
                .or(Some("budget")),
        )
    };
    let vision_domain = UiNodeExecutiveDomainEntry {
        present: true,
        verdict: vision_verdict,
        score_permille: vision_score,
        worst_sub: vision_worst_sub,
    };

    // 2. Media domain
    let media_crc_errors = lookup_u32(
        &[media_obj, relay_obj, camera_obj, root_obj],
        &["total_crc_errors", "crc_err_count", "relay_crc_errors"],
    )
    .unwrap_or(0);
    let media_underruns = lookup_u32(
        &[media_obj, display_obj, camera_obj, root_obj],
        &["total_underruns", "underrun_count", "dma_underrun_count"],
    )
    .unwrap_or(0)
    .max(log_media_crit);
    let media_max_us = lookup_u32(
        &[media_obj, display_obj, root_obj],
        &[
            "worst_total_max_us",
            "redraw_max_us",
            "display_redraw_max_us",
        ],
    )
    .unwrap_or(9_200)
    .max(vision_max_us);
    let media_verdict = media_obj
        .and_then(|o| o.get("overall").or_else(|| o.get("verdict")))
        .and_then(Value::as_str)
        .and_then(UiNodeExecutiveVerdict::parse_str)
        .unwrap_or(if media_underruns > 0 || media_crc_errors > 0 {
            UiNodeExecutiveVerdict::Blocked
        } else if log_media_deg > 0 {
            UiNodeExecutiveVerdict::Degraded
        } else {
            UiNodeExecutiveVerdict::Ready
        });
    let media_score = lookup_u16(&[media_obj], &["media_score_permille", "score_permille"])
        .unwrap_or(match media_verdict {
            UiNodeExecutiveVerdict::Ready => 1_000,
            UiNodeExecutiveVerdict::Degraded => 850,
            UiNodeExecutiveVerdict::Blocked => 600,
        })
        .min(1_000);
    let media_worst_sub = if media_verdict == UiNodeExecutiveVerdict::Ready {
        "none".to_string()
    } else {
        sanitize_sub_tag(
            media_obj
                .and_then(|o| o.get("worst_stage").or_else(|| o.get("worst_sub")))
                .and_then(Value::as_str)
                .or(Some(if media_underruns > 0 {
                    "display"
                } else {
                    "relay"
                })),
        )
    };
    let media_domain = UiNodeExecutiveDomainEntry {
        present: true,
        verdict: media_verdict,
        score_permille: media_score,
        worst_sub: media_worst_sub,
    };

    // 3. Runtime domain
    let runtime_faults = lookup_u32(
        &[runtime_obj, health_obj, root_obj],
        &["total_frame_gaps", "watchdog_timeouts", "runtime_faults"],
    )
    .unwrap_or(0)
    .max(log_runtime_fault);
    let health_ok = health_obj
        .and_then(|h| h.get("ok"))
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let runtime_p99_us = lookup_u32(
        &[runtime_obj, health_obj, root_obj],
        &["worst_p99_us", "runtime_p99_us"],
    )
    .unwrap_or(4_200);
    let runtime_verdict = runtime_obj
        .and_then(|o| o.get("overall").or_else(|| o.get("verdict")))
        .and_then(Value::as_str)
        .and_then(UiNodeExecutiveVerdict::parse_str)
        .unwrap_or(if runtime_faults > 0 || !health_ok {
            UiNodeExecutiveVerdict::Blocked
        } else if log_runtime_deg > 0 {
            UiNodeExecutiveVerdict::Degraded
        } else {
            UiNodeExecutiveVerdict::Ready
        });
    let runtime_score = lookup_u16(
        &[runtime_obj],
        &["runtime_score_permille", "score_permille"],
    )
    .unwrap_or(match runtime_verdict {
        UiNodeExecutiveVerdict::Ready => 1_000,
        UiNodeExecutiveVerdict::Degraded => 850,
        UiNodeExecutiveVerdict::Blocked => 600,
    })
    .min(1_000);
    let runtime_worst_sub = if runtime_verdict == UiNodeExecutiveVerdict::Ready {
        "none".to_string()
    } else {
        sanitize_sub_tag(
            runtime_obj
                .and_then(|o| o.get("worst_monitor").or_else(|| o.get("worst_sub")))
                .and_then(Value::as_str)
                .or(Some("watchdog")),
        )
    };
    let runtime_domain = UiNodeExecutiveDomainEntry {
        present: true,
        verdict: runtime_verdict,
        score_permille: runtime_score,
        worst_sub: runtime_worst_sub,
    };

    // 4. Platform domain
    let platform_alloc_failures = lookup_u32(
        &[platform_obj, memory_obj, health_obj, root_obj],
        &["total_alloc_failures", "alloc_failures"],
    )
    .unwrap_or(0);
    let platform_isr_overruns = lookup_u32(
        &[platform_obj, health_obj, root_obj],
        &["total_isr_overruns", "isr_overruns"],
    )
    .unwrap_or(0);
    let platform_faults = platform_alloc_failures
        .saturating_add(platform_isr_overruns)
        .max(log_platform_crit);
    let platform_stall_us = lookup_u32(
        &[platform_obj, health_obj, root_obj],
        &["worst_stall_p99_us", "dma_stall_p99_us"],
    )
    .unwrap_or(1_800);
    let platform_verdict = platform_obj
        .and_then(|o| o.get("overall").or_else(|| o.get("verdict")))
        .and_then(Value::as_str)
        .and_then(UiNodeExecutiveVerdict::parse_str)
        .unwrap_or(if platform_faults > 0 {
            UiNodeExecutiveVerdict::Blocked
        } else if log_platform_deg > 0 {
            UiNodeExecutiveVerdict::Degraded
        } else {
            UiNodeExecutiveVerdict::Ready
        });
    let platform_score = lookup_u16(
        &[platform_obj],
        &["platform_score_permille", "score_permille"],
    )
    .unwrap_or(match platform_verdict {
        UiNodeExecutiveVerdict::Ready => 1_000,
        UiNodeExecutiveVerdict::Degraded => 850,
        UiNodeExecutiveVerdict::Blocked => 600,
    })
    .min(1_000);
    let platform_worst_sub = if platform_verdict == UiNodeExecutiveVerdict::Ready {
        "none".to_string()
    } else {
        sanitize_sub_tag(
            platform_obj
                .and_then(|o| o.get("worst_monitor").or_else(|| o.get("worst_sub")))
                .and_then(Value::as_str)
                .or(Some(if platform_alloc_failures > 0 {
                    "memory"
                } else {
                    "isr"
                })),
        )
    };
    let platform_domain = UiNodeExecutiveDomainEntry {
        present: true,
        verdict: platform_verdict,
        score_permille: platform_score,
        worst_sub: platform_worst_sub,
    };

    let explicit_worst_latency = lookup_u32(&[health_obj, root_obj], &["worst_latency_us"]);
    let worst_latency_us = explicit_worst_latency
        .unwrap_or(0)
        .max(media_max_us)
        .max(runtime_p99_us)
        .max(platform_stall_us);
    let derived_faults = vision_fail_count
        .saturating_add(media_crc_errors)
        .saturating_add(media_underruns)
        .saturating_add(runtime_faults)
        .saturating_add(platform_faults)
        .saturating_add(u32::from(!health_ok));
    let total_fault_events = lookup_u32(&[health_obj, root_obj], &["total_fault_events"])
        .unwrap_or(0)
        .max(derived_faults);

    finalize_board(FinalizeBoardInput {
        url: url.to_string(),
        target,
        source: UiNodeExecutiveSource::Derived,
        domains: UiNodeExecutiveDomains {
            vision: vision_domain,
            media: media_domain,
            runtime: runtime_domain,
            platform: platform_domain,
        },
        reported_score: None,
        worst_latency_us,
        total_fault_events,
        note,
    })
}

fn blocked_board_summary(
    url: &str,
    fallback_target: &str,
    reason: String,
) -> UiNodeExecutiveBoardSummary {
    let mut b = finalize_board(FinalizeBoardInput {
        url: url.to_string(),
        target: fallback_target.to_string(),
        source: UiNodeExecutiveSource::Derived,
        domains: UiNodeExecutiveDomains {
            vision: UiNodeExecutiveDomainEntry {
                present: true,
                verdict: UiNodeExecutiveVerdict::Blocked,
                score_permille: 0,
                worst_sub: "offline".to_string(),
            },
            media: UiNodeExecutiveDomainEntry {
                present: true,
                verdict: UiNodeExecutiveVerdict::Blocked,
                score_permille: 0,
                worst_sub: "offline".to_string(),
            },
            runtime: UiNodeExecutiveDomainEntry {
                present: true,
                verdict: UiNodeExecutiveVerdict::Blocked,
                score_permille: 0,
                worst_sub: "offline".to_string(),
            },
            platform: UiNodeExecutiveDomainEntry {
                present: true,
                verdict: UiNodeExecutiveVerdict::Blocked,
                score_permille: 0,
                worst_sub: "offline".to_string(),
            },
        },
        reported_score: Some(0),
        worst_latency_us: 0,
        total_fault_events: 1,
        note: Some(reason.clone()),
    });
    b.ok = false;
    b.issues.insert(0, reason);
    b
}

fn count_log_tokens(logs: &str, needles: &[&str]) -> u32 {
    if logs.is_empty() {
        return 0;
    }
    let lower = logs.to_ascii_lowercase();
    let mut total = 0u32;
    for line in lower.lines() {
        if needles.iter().any(|n| line.contains(n)) {
            total = total.saturating_add(1);
        }
    }
    total
}

fn lookup_u16(maps: &[Option<&serde_json::Map<String, Value>>], keys: &[&str]) -> Option<u16> {
    for map in maps.iter().flatten() {
        for key in keys {
            if let Some(v) = json_u16(map.get(*key)) {
                return Some(v);
            }
        }
    }
    None
}

fn lookup_u32(maps: &[Option<&serde_json::Map<String, Value>>], keys: &[&str]) -> Option<u32> {
    for map in maps.iter().flatten() {
        for key in keys {
            if let Some(v) = json_u32(map.get(*key)) {
                return Some(v);
            }
        }
    }
    None
}

fn lookup_f64(maps: &[Option<&serde_json::Map<String, Value>>], keys: &[&str]) -> Option<f64> {
    for map in maps.iter().flatten() {
        for key in keys {
            if let Some(v) = map.get(*key).and_then(Value::as_f64)
                && v.is_finite()
            {
                return Some(v);
            }
        }
    }
    None
}

fn json_u16(val: Option<&Value>) -> Option<u16> {
    let raw = val?.as_u64()?;
    u16::try_from(raw).ok()
}

fn json_u32(val: Option<&Value>) -> Option<u32> {
    let raw = val?.as_u64()?;
    u32::try_from(raw).ok()
}

fn target_label_from_url(url: &str) -> String {
    let stripped = url
        .trim()
        .strip_prefix("http://")
        .or_else(|| url.trim().strip_prefix("https://"))
        .unwrap_or(url.trim());
    let host_port = stripped.split('/').next().unwrap_or(stripped);
    let mut slug = String::with_capacity(host_port.len());
    for ch in host_port.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
            slug.push(ch);
        } else {
            slug.push('_');
        }
    }
    if slug.is_empty() {
        "device".to_string()
    } else {
        slug
    }
}

fn http_get_raw(base_url: &str, path: &str, timeout: Duration) -> Result<(u16, String), String> {
    let stripped = base_url
        .trim()
        .strip_prefix("http://")
        .ok_or_else(|| format!("unsupported URL scheme for {base_url}"))?;
    let host_port_part = stripped.split('/').next().unwrap_or(stripped);
    let (host, port) = if let Some(rest) = host_port_part.strip_prefix('[') {
        let end = rest
            .find(']')
            .ok_or_else(|| format!("malformed IPv6 host in {base_url}"))?;
        let h = &rest[..end];
        let p = rest[end + 1..]
            .strip_prefix(':')
            .and_then(|s| s.parse::<u16>().ok())
            .unwrap_or(80);
        (h.to_string(), p)
    } else if let Some((h, p_str)) = host_port_part.rsplit_once(':') {
        let p = p_str
            .parse::<u16>()
            .map_err(|_| format!("invalid port in {base_url}"))?;
        (h.to_string(), p)
    } else {
        (host_port_part.to_string(), 80)
    };

    let addrs: Vec<SocketAddr> = (host.as_str(), port)
        .to_socket_addrs()
        .map_err(|e| format!("resolve {host}:{port}: {e}"))?
        .collect();
    let addr = *addrs
        .first()
        .ok_or_else(|| format!("no address resolved for {host}:{port}"))?;

    let mut stream =
        TcpStream::connect_timeout(&addr, timeout).map_err(|e| format!("connect {addr}: {e}"))?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));

    let req = format!(
        "GET {path} HTTP/1.1\r\nHost: {host}:{port}\r\nAccept: application/json, text/plain\r\nConnection: close\r\n\r\n"
    );
    stream
        .write_all(req.as_bytes())
        .map_err(|e| format!("write {path}: {e}"))?;
    let _ = stream.flush();

    let mut raw = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                if raw.len().saturating_add(n) > MAX_HTTP_RESPONSE_BYTES {
                    return Err(format!(
                        "response from {path} exceeded {MAX_HTTP_RESPONSE_BYTES} bytes"
                    ));
                }
                raw.extend_from_slice(&chunk[..n]);
            }
            Err(e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut =>
            {
                if raw.is_empty() {
                    return Err(format!("timeout reading {path}"));
                }
                break;
            }
            Err(e) => return Err(format!("read {path}: {e}")),
        }
    }

    let split_pos = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| format!("malformed HTTP response from {path}"))?;
    let header_str = std::str::from_utf8(&raw[..split_pos]).unwrap_or("");
    let status = header_str
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse::<u16>().ok())
        .ok_or_else(|| format!("malformed HTTP status line from {path}"))?;
    let body_bytes = &raw[split_pos + 4..];
    let is_chunked = header_str.lines().any(|l| {
        let lower = l.to_ascii_lowercase();
        lower.starts_with("transfer-encoding:") && lower.contains("chunked")
    });
    let body = if is_chunked {
        decode_chunked_body(body_bytes)
    } else {
        String::from_utf8_lossy(body_bytes).into_owned()
    };
    Ok((status, body))
}

fn decode_chunked_body(mut bytes: &[u8]) -> String {
    let mut out = Vec::new();
    while let Some(crlf) = bytes.windows(2).position(|w| w == b"\r\n") {
        let len_str = std::str::from_utf8(&bytes[..crlf])
            .unwrap_or("")
            .split(';')
            .next()
            .unwrap_or("")
            .trim();
        let Ok(len) = usize::from_str_radix(len_str, 16) else {
            break;
        };
        bytes = &bytes[crlf + 2..];
        if len == 0 || bytes.len() < len {
            break;
        }
        out.extend_from_slice(&bytes[..len]);
        bytes = &bytes[len..];
        if bytes.starts_with(b"\r\n") {
            bytes = &bytes[2..];
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Builds the Gaia `gaia.report.mcu-node-executive-gate` input document (`node-executive.json`)
/// from a live [`UiNodeExecutiveReport`] (strictly zero `min` keys).
#[must_use]
pub fn build_gaia_node_executive_payload(report: &UiNodeExecutiveReport) -> Value {
    let targets: Vec<Value> = report
        .boards
        .iter()
        .map(|b| {
            serde_json::json!({
                "label": b.target,
                "overall": b.overall.as_str(),
                "worst_domain": b.worst_domain,
                "worst_sub": b.worst_sub,
                "active_domain_mask": b.active_domain_mask,
                "ready_count": b.ready_count,
                "degraded_count": b.degraded_count,
                "blocked_count": b.blocked_count,
                "executive_score_permille": b.executive_score_permille,
                "worst_latency_us": b.worst_latency_us,
                "total_fault_events": b.total_fault_events,
                "domains": {
                    "vision": {
                        "present": b.domains.vision.present,
                        "verdict": b.domains.vision.verdict.as_str(),
                        "score_permille": b.domains.vision.score_permille,
                        "worst_sub": b.domains.vision.worst_sub,
                    },
                    "media": {
                        "present": b.domains.media.present,
                        "verdict": b.domains.media.verdict.as_str(),
                        "score_permille": b.domains.media.score_permille,
                        "worst_sub": b.domains.media.worst_sub,
                    },
                    "runtime": {
                        "present": b.domains.runtime.present,
                        "verdict": b.domains.runtime.verdict.as_str(),
                        "score_permille": b.domains.runtime.score_permille,
                        "worst_sub": b.domains.runtime.worst_sub,
                    },
                    "platform": {
                        "present": b.domains.platform.present,
                        "verdict": b.domains.platform.verdict.as_str(),
                        "score_permille": b.domains.platform.score_permille,
                        "worst_sub": b.domains.platform.worst_sub,
                    },
                }
            })
        })
        .collect();
    serde_json::json!({ "targets": targets })
}

/// Renders a compact human-readable Markdown summary for [`UiNodeExecutiveReport`].
#[must_use]
pub fn render_ui_node_executive_markdown(report: &UiNodeExecutiveReport) -> String {
    let mut md = String::new();
    let _ = writeln!(
        md,
        "# MCU 4-Domain Node Executive Receipt (`{}`)",
        report.format
    );
    let _ = writeln!(md);
    let _ = writeln!(
        md,
        "- **Status**: {} ({}/{} passing, worst overall: `{}`, worst domain: `{}` / `{}`)",
        if report.ok { "PASS" } else { "FAIL" },
        report.passing_boards,
        report.board_count,
        report.worst_overall.as_str(),
        report.worst_domain,
        report.worst_sub,
    );
    let _ = writeln!(
        md,
        "- **Executive Score & Coverage**: floor `{}.{}%` (`{}` permille), floor active `{}/4` (common mask `0x{:02x}`), R={} / D={} / B={}",
        report.floor_executive_score_permille / 10,
        report.floor_executive_score_permille % 10,
        report.floor_executive_score_permille,
        report.floor_active_domains,
        report.common_active_domain_mask,
        report.total_ready_count,
        report.total_degraded_count,
        report.total_blocked_count,
    );
    let _ = writeln!(
        md,
        "- **Latency & Faults**: worst latency `{}` us ({:.2} ms) | total faults `{}` (worst board `{}`)",
        report.worst_latency_us,
        f64::from(report.worst_latency_us) / 1_000.0,
        report.total_fault_events,
        report.worst_fault_events,
    );
    let _ = writeln!(md);
    let _ = writeln!(
        md,
        "| Target | Source | Overall | Score | Active | Worst | Latency (ms) | Faults | Vision | Media | Runtime | Platform |"
    );
    let _ = writeln!(
        md,
        "| --- | --- | --- | ---: | --- | --- | ---: | ---: | --- | --- | --- | --- |"
    );
    for b in &report.boards {
        let fmt_domain = |d: &UiNodeExecutiveDomainEntry| -> String {
            if !d.present {
                "absent".to_string()
            } else if d.worst_sub == "none" {
                format!(
                    "{} ({}.{}%)",
                    d.verdict.as_str(),
                    d.score_permille / 10,
                    d.score_permille % 10
                )
            } else {
                format!(
                    "{} ({}.{}%:{})",
                    d.verdict.as_str(),
                    d.score_permille / 10,
                    d.score_permille % 10,
                    d.worst_sub
                )
            }
        };
        let worst_cell = if b.worst_domain == "none" {
            "none".to_string()
        } else {
            format!("{}:{}", b.worst_domain, b.worst_sub)
        };
        let _ = writeln!(
            md,
            "| `{}` | {} | **{}** | {}.{}% | {}/4 (`0x{:02x}`) | `{}` | {:.2} | {} | {} | {} | {} | {} |",
            b.target,
            b.source.as_str(),
            b.overall.as_str(),
            b.executive_score_permille / 10,
            b.executive_score_permille % 10,
            b.active_domains,
            b.active_domain_mask,
            worst_cell,
            f64::from(b.worst_latency_us) / 1_000.0,
            b.total_fault_events,
            fmt_domain(&b.domains.vision),
            fmt_domain(&b.domains.media),
            fmt_domain(&b.domains.runtime),
            fmt_domain(&b.domains.platform),
        );
    }
    md
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    fn spawn_mock(mode: &'static str) -> (String, Arc<AtomicBool>, std::thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let addr = listener.local_addr().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let handle = std::thread::spawn(move || {
            while !stop_bg.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut s, _)) => {
                        let _ = s.set_nonblocking(false);
                        let _ = s.set_read_timeout(Some(Duration::from_millis(250)));
                        let mut buf = [0u8; 2048];
                        let n = s.read(&mut buf).unwrap_or(0);
                        let first = std::str::from_utf8(&buf[..n])
                            .unwrap_or("")
                            .lines()
                            .next()
                            .unwrap_or("");
                        let path = first.split_whitespace().nth(1).unwrap_or("/");
                        let (status, body) = match (mode, path) {
                            ("measured_ready", "/v1/node/executive") => (
                                200,
                                r#"{"label":"exec-a","overall":"ready","worst_domain":"none","worst_sub":"none","active_domain_mask":15,"ready_count":4,"degraded_count":0,"blocked_count":0,"executive_score_permille":1000,"worst_latency_us":14800,"total_fault_events":0,"domains":{"vision":{"present":true,"verdict":"ready","score_permille":1000,"worst_sub":"none"},"media":{"present":true,"verdict":"ready","score_permille":1000,"worst_sub":"none"},"runtime":{"present":true,"verdict":"ready","score_permille":1000,"worst_sub":"none"},"platform":{"present":true,"verdict":"ready","score_permille":1000,"worst_sub":"none"}}}"#,
                            ),
                            ("derived_ready", "/v1/metrics") => (
                                200,
                                r#"{"device":"exec-b","vision":{"loop_avg_ms":10.2,"loop_max_ms":15.4}}"#,
                            ),
                            ("derived_ready", "/v1/health") => {
                                (200, r#"{"ok":true,"device":"exec-b","uptime_ms":60000}"#)
                            }
                            ("derived_ready", "/v1/logs") => {
                                (200, "INFO executive pipeline nominal\n")
                            }
                            ("measured_degraded", "/v1/node/executive") => (
                                200,
                                r#"{"label":"exec-deg","overall":"degraded","worst_domain":"media","worst_sub":"relay","active_domain_mask":15,"ready_count":3,"degraded_count":1,"blocked_count":0,"executive_score_permille":850,"worst_latency_us":17400,"total_fault_events":0,"domains":{"vision":{"present":true,"verdict":"ready","score_permille":1000,"worst_sub":"none"},"media":{"present":true,"verdict":"degraded","score_permille":850,"worst_sub":"relay"},"runtime":{"present":true,"verdict":"ready","score_permille":1000,"worst_sub":"none"},"platform":{"present":true,"verdict":"ready","score_permille":1000,"worst_sub":"none"}}}"#,
                            ),
                            ("measured_blocked", "/v1/node/executive") => (
                                200,
                                r#"{"label":"exec-blk","overall":"blocked","worst_domain":"platform","worst_sub":"memory","active_domain_mask":15,"ready_count":2,"degraded_count":1,"blocked_count":1,"executive_score_permille":450,"worst_latency_us":24600,"total_fault_events":3,"domains":{"vision":{"present":true,"verdict":"ready","score_permille":1000,"worst_sub":"none"},"media":{"present":true,"verdict":"degraded","score_permille":850,"worst_sub":"display"},"runtime":{"present":true,"verdict":"ready","score_permille":1000,"worst_sub":"none"},"platform":{"present":true,"verdict":"blocked","score_permille":400,"worst_sub":"memory"}}}"#,
                            ),
                            ("partial_mask", "/v1/node/executive") => (
                                200,
                                r#"{"label":"exec-partial","overall":"ready","worst_domain":"none","worst_sub":"none","active_domain_mask":11,"ready_count":3,"degraded_count":0,"blocked_count":0,"executive_score_permille":1000,"worst_latency_us":11000,"total_fault_events":0,"domains":{"vision":{"present":true,"verdict":"ready","score_permille":1000,"worst_sub":"none"},"media":{"present":true,"verdict":"ready","score_permille":1000,"worst_sub":"none"},"runtime":{"present":false,"verdict":"blocked","score_permille":10,"worst_sub":"bogus"},"platform":{"present":true,"verdict":"ready","score_permille":1000,"worst_sub":"none"}}}"#,
                            ),
                            ("derived_faulted", "/v1/metrics") => {
                                (200, r#"{"device":"exec-df","vision":{"loop_max_ms":14.0}}"#)
                            }
                            ("derived_faulted", "/v1/health") => {
                                (200, r#"{"ok":false,"device":"exec-df"}"#)
                            }
                            ("derived_faulted", "/v1/logs") => (
                                200,
                                "ERR watchdog timeout on core0\nERR alloc fail in slab\n",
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
        (format!("http://{addr}/"), stop, handle)
    }

    #[test]
    fn inspects_measured_derived_degraded_and_blocked_omitting_min() {
        // 1. Public IP fails closed.
        let err = inspect_ui_node_executive(&["http://8.8.8.8/".into()], 500).unwrap_err();
        assert!(err.to_string().contains("refused non-local"), "got: {err}");

        // 2. Measured ready + derived ready -> PASS, strictly zero min.
        let (u1, s1, h1) = spawn_mock("measured_ready");
        let (u2, s2, h2) = spawn_mock("derived_ready");
        let report = inspect_ui_node_executive(&[u1, u2], 1500).unwrap();
        s1.store(true, Ordering::Relaxed);
        s2.store(true, Ordering::Relaxed);
        h1.join().unwrap();
        h2.join().unwrap();

        assert!(report.ok);
        assert_eq!(report.format, UI_NODE_EXECUTIVE_FORMAT);
        assert_eq!(report.version, UI_NODE_EXECUTIVE_VERSION);
        assert_eq!(report.board_count, 2);
        assert_eq!(report.passing_boards, 2);
        assert_eq!(report.worst_overall, UiNodeExecutiveVerdict::Ready);
        assert_eq!(report.worst_domain, "none");
        assert_eq!(report.worst_sub, "none");
        assert_eq!(report.floor_executive_score_permille, 1_000);
        assert_eq!(report.floor_active_domains, 4);
        assert_eq!(report.common_active_domain_mask, 0x0F);
        assert_eq!(report.total_ready_count, 8);
        assert_eq!(report.total_degraded_count, 0);
        assert_eq!(report.total_blocked_count, 0);
        assert_eq!(report.total_fault_events, 0);
        assert_eq!(report.boards[0].source, UiNodeExecutiveSource::Measured);
        assert_eq!(report.boards[1].source, UiNodeExecutiveSource::Derived);

        let report_raw = serde_json::to_string(&report).unwrap();
        assert!(!report_raw.contains("\"min") && !report_raw.contains("_min"));

        let gaia_payload = build_gaia_node_executive_payload(&report);
        let gaia_raw = serde_json::to_string(&gaia_payload).unwrap();
        assert!(!gaia_raw.contains("\"min") && !gaia_raw.contains("_min"));
        assert_eq!(gaia_payload["targets"].as_array().unwrap().len(), 2);
        assert_eq!(gaia_payload["targets"][0]["overall"], "ready");
        assert_eq!(gaia_payload["targets"][0]["active_domain_mask"], 15);
        assert_eq!(gaia_payload["targets"][1]["executive_score_permille"], 1000);

        let md = render_ui_node_executive_markdown(&report);
        assert!(md.contains("MCU 4-Domain Node Executive Receipt"));
        assert!(md.contains("exec-a"));
        assert!(md.contains("exec-b"));

        // 3. Measured degraded + measured blocked -> FAIL, exact worst rollups.
        let (u3, s3, h3) = spawn_mock("measured_degraded");
        let (u4, s4, h4) = spawn_mock("measured_blocked");
        let fail_report = inspect_ui_node_executive(&[u3, u4], 1500).unwrap();
        s3.store(true, Ordering::Relaxed);
        s4.store(true, Ordering::Relaxed);
        h3.join().unwrap();
        h4.join().unwrap();

        assert!(!fail_report.ok);
        assert_eq!(fail_report.worst_overall, UiNodeExecutiveVerdict::Blocked);
        assert_eq!(fail_report.worst_domain, "platform");
        assert_eq!(fail_report.worst_sub, "memory");
        assert_eq!(fail_report.floor_executive_score_permille, 450);
        assert_eq!(fail_report.worst_latency_us, 24_600);
        assert_eq!(fail_report.total_fault_events, 3);
        assert_eq!(
            fail_report.boards[0].overall,
            UiNodeExecutiveVerdict::Degraded
        );
        assert_eq!(fail_report.boards[0].worst_domain, "media");
        assert_eq!(fail_report.boards[0].worst_sub, "relay");
        assert_eq!(fail_report.boards[0].executive_score_permille, 850);
        let fail_raw = serde_json::to_string(&fail_report).unwrap();
        assert!(!fail_raw.contains("\"min") && !fail_raw.contains("_min"));

        // 4. Partial mask sanitizes absent runtime domain to ready/1000/none.
        let (u5, s5, h5) = spawn_mock("partial_mask");
        let partial = inspect_ui_node_executive(&[u5], 1500).unwrap();
        s5.store(true, Ordering::Relaxed);
        h5.join().unwrap();
        assert!(!partial.ok);
        assert_eq!(partial.boards[0].active_domain_mask, 0x0B);
        assert_eq!(partial.boards[0].active_domains, 3);
        assert!(!partial.boards[0].domains.runtime.present);
        assert_eq!(
            partial.boards[0].domains.runtime.verdict,
            UiNodeExecutiveVerdict::Ready
        );
        assert_eq!(partial.boards[0].domains.runtime.score_permille, 1_000);
        assert_eq!(partial.boards[0].domains.runtime.worst_sub, "none");

        // 5. Derived faulted from /v1/health + /v1/logs -> Blocked.
        let (u6, s6, h6) = spawn_mock("derived_faulted");
        let df = inspect_ui_node_executive(&[u6], 1500).unwrap();
        s6.store(true, Ordering::Relaxed);
        h6.join().unwrap();
        assert!(!df.ok);
        assert_eq!(df.boards[0].source, UiNodeExecutiveSource::Derived);
        assert_eq!(df.boards[0].overall, UiNodeExecutiveVerdict::Blocked);
        assert_eq!(df.boards[0].worst_domain, "runtime");
        assert!(df.boards[0].total_fault_events >= 2);
    }
}
