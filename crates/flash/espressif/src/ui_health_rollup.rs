//! Live MCU 16-subsystem health rollup inspector (`atlas.esp-ui-health-rollup` v1).
//!
//! Probes a local / private-LAN MCU Device UI endpoint for `GET /v1/health/rollup` (verbatim
//! Daedalus `McuSystemHealthRollup` / `write_health_rollup_json` payload across the full 16-bit
//! `0xFFFF` subsystem bitmask) when available, and falls back honestly to synthesizing a rollup
//! from actually observed live telemetry (`/v1/metrics`, `/v1/device`, and specialized `/v1/*`
//! monitor endpoints) with explicit `measured | derived` provenance and `active_subsystem_mask`
//! setting bits ONLY for subsystems that were genuinely observed.
//!
//! Enforces every Gaia `gaia.report.mcu-health-rollup-gate` invariant (`active_count ==
//! subsystems.len() == ok + warn + degraded + critical == active_subsystem_mask.count_ones()`,
//! canonical `0..16` subsystem IDs & names, `overall == max(verdict)`, `overall == ok =>
//! worst_subsystem == "" && health_score_permille == 1000`), strictly omits `min` / `min_*` /
//! `*_min` keys everywhere, and rejects non-local/public URLs fail-closed.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::{Read, Write};
use std::net::{IpAddr, SocketAddr, TcpStream};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::EspError;
use crate::tunnel::validate_direct_device_http_url;
use crate::ui_core_balance::{
    DEFAULT_CORE_SATURATED_PERMILLE, DEFAULT_CORE_SKEWED_IMBALANCE_PERMILLE,
    DEFAULT_CORE_STARVE_BUSY_PERMILLE, DEFAULT_CORE_STARVE_IDLE_PERMILLE,
    compute_imbalance_permille, compute_parallel_efficiency_permille,
};
use crate::ui_max_latency_sla::DEFAULT_LOOP_MAX_BUDGET_US;

/// Schema identifier for fleet health rollup reports (`atlas.esp-ui-health-rollup` v1).
pub const UI_HEALTH_ROLLUP_FORMAT: &str = "atlas.esp-ui-health-rollup";
/// Schema version for fleet health rollup reports.
pub const UI_HEALTH_ROLLUP_VERSION: u32 = 1;
/// Default per-request HTTP timeout for health rollup probes (milliseconds).
pub const DEFAULT_UI_HEALTH_ROLLUP_TIMEOUT_MS: u64 = 2_000;
/// Total canonical MCU subsystems in the 16-bit `0xFFFF` rollup bitmask.
pub const ROLLUP_SUBSYSTEM_COUNT: usize = 16;
/// Default score penalty permille deducted per `warn` subsystem (matches Daedalus).
pub const ROLLUP_WARN_PENALTY_PERMILLE: u64 = 75;
/// Default score penalty permille deducted per `degraded` subsystem (matches Daedalus).
pub const ROLLUP_DEGRADED_PENALTY_PERMILLE: u64 = 200;
/// Default score penalty permille deducted per `critical` subsystem (matches Daedalus).
pub const ROLLUP_CRITICAL_PENALTY_PERMILLE: u64 = 400;

/// Canonical 16 subsystem names ordered by bit position (`0..16`), matching Daedalus
/// `RollupSubsystem` and Gaia `CANONICAL_SUBSYSTEM_NAMES`.
pub const CANONICAL_ROLLUP_SUBSYSTEMS: [&str; ROLLUP_SUBSYSTEM_COUNT] = [
    "power",    // bit 0
    "peers",    // bit 1
    "stages",   // bit 2
    "net",      // bit 3
    "pacer",    // bit 4
    "memory",   // bit 5
    "exposure", // bit 6
    "calib",    // bit 7
    "serial",   // bit 8
    "vision",   // bit 9
    "latency",  // bit 10
    "cores",    // bit 11
    "dma",      // bit 12
    "boot",     // bit 13
    "optics",   // bit 14
    "mode",     // bit 15
];

const MAX_HTTP_BODY_BYTES: usize = 256 * 1024;
const DEFAULT_POWER_BUDGET_MW: u64 = 5_000;
const DEFAULT_STAGE_SPIKE_THRESHOLD_US: u64 = 33_333;

/// Provenance of a board's 16-subsystem health rollup telemetry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiHealthRollupSource {
    /// Direct firmware measurement from `GET /v1/health/rollup`.
    Measured,
    /// Honestly synthesized from observed live probes (`/v1/metrics`, `/v1/device`, `/v1/*`).
    Derived,
}

impl UiHealthRollupSource {
    /// Canonical lowercase wire label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Measured => "measured",
            Self::Derived => "derived",
        }
    }
}

/// Unified four-level health verdict matching Daedalus `SubsystemVerdict` and Gaia
/// `RollupVerdict`, ordered from healthiest (`Ok`) to worst (`Critical`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiRollupVerdict {
    #[default]
    Ok = 0,
    Warn = 1,
    Degraded = 2,
    Critical = 3,
}

impl UiRollupVerdict {
    /// Parses a wire verdict string case-insensitively.
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "ok" => Some(Self::Ok),
            "warn" => Some(Self::Warn),
            "degraded" => Some(Self::Degraded),
            "critical" => Some(Self::Critical),
            _ => None,
        }
    }

    /// Canonical lowercase wire label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Warn => "warn",
            Self::Degraded => "degraded",
            Self::Critical => "critical",
        }
    }
}

/// One active subsystem entry inside [`UiHealthRollupBoardSummary`], matching Gaia
/// `RollupSubsystemRow` and Daedalus `write_health_rollup_json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiRollupSubsystemRow {
    pub id: u8,
    pub name: String,
    pub verdict: UiRollupVerdict,
    pub detail: u64,
}

/// Per-board 16-subsystem health rollup summary (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiHealthRollupBoardSummary {
    pub board: String,
    pub url: String,
    pub reachable: bool,
    pub source: UiHealthRollupSource,
    pub measured: bool,
    pub passed: bool,
    pub verdict: String,
    pub overall: UiRollupVerdict,
    pub health_score_permille: u64,
    pub active_count: u64,
    pub ok_count: u64,
    pub warn_count: u64,
    pub degraded_count: u64,
    pub critical_count: u64,
    pub active_subsystem_mask: u16,
    pub active_subsystem_mask_hex: String,
    pub worst_subsystem: String,
    pub worst_subsystem_tag: String,
    pub subsystems: Vec<UiRollupSubsystemRow>,
}

/// Fleet-wide 16-subsystem health rollup report (`atlas.esp-ui-health-rollup` v1, strictly omitting
/// `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiHealthRollupReport {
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
    pub floor_health_score_permille: u64,
    pub floor_active_subsystems: u64,
    pub common_active_subsystem_mask: u16,
    pub common_active_subsystem_mask_hex: String,
    pub total_ok_count: u64,
    pub total_warn_count: u64,
    pub total_degraded_count: u64,
    pub total_critical_count: u64,
    pub worst_subsystem: String,
    pub worst_subsystem_tag: String,
    pub boards: Vec<UiHealthRollupBoardSummary>,
}

/// Returns the canonical subsystem name for bit position `id` (`0..16`).
#[must_use]
pub fn canonical_rollup_name(id: u8) -> Option<&'static str> {
    CANONICAL_ROLLUP_SUBSYSTEMS.get(usize::from(id)).copied()
}

/// Returns the canonical bit position (`0..16`) for a subsystem name.
#[must_use]
pub fn canonical_rollup_id(name: &str) -> Option<u8> {
    let lower = name.trim().to_ascii_lowercase();
    CANONICAL_ROLLUP_SUBSYSTEMS
        .iter()
        .position(|&c| c == lower)
        .and_then(|idx| u8::try_from(idx).ok())
}

/// Formats a 16-bit subsystem mask as lowercase `0x0000`..`0xffff` (matching Gaia).
#[must_use]
pub fn format_rollup_mask_hex(mask: u16) -> String {
    format!("0x{mask:04x}")
}

/// Computes the canonical Daedalus health score (`1000 - 75*warn - 200*degraded - 400*critical`,
/// saturating at `0`).
#[must_use]
pub const fn compute_health_score_permille(
    warn_count: u64,
    degraded_count: u64,
    critical_count: u64,
) -> u64 {
    let penalty = warn_count
        .saturating_mul(ROLLUP_WARN_PENALTY_PERMILLE)
        .saturating_add(degraded_count.saturating_mul(ROLLUP_DEGRADED_PENALTY_PERMILLE))
        .saturating_add(critical_count.saturating_mul(ROLLUP_CRITICAL_PENALTY_PERMILLE));
    1_000u64.saturating_sub(penalty)
}

#[derive(Debug)]
enum ProbeOutcome {
    Json(Value),
    NotFound,
    TransportError,
}

fn http_get_json_probe(
    ip: IpAddr,
    host: &str,
    port: u16,
    path: &str,
    timeout: Duration,
) -> ProbeOutcome {
    let addr = SocketAddr::new(ip, port);
    let mut stream = match TcpStream::connect_timeout(&addr, timeout) {
        Ok(s) => s,
        Err(_) => return ProbeOutcome::TransportError,
    };
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));
    let host_hdr = if ip.is_ipv6() {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    };
    let req = format!(
        "GET {path} HTTP/1.1\r\nHost: {host_hdr}\r\nAccept: application/json\r\nConnection: close\r\n\r\n"
    );
    if stream.write_all(req.as_bytes()).is_err() {
        return ProbeOutcome::TransportError;
    }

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

    let Some(split) = raw.windows(4).position(|w| w == b"\r\n\r\n") else {
        return ProbeOutcome::NotFound;
    };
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
    if code != 200 {
        return ProbeOutcome::NotFound;
    }
    let body = &raw[split + 4..];
    match serde_json::from_slice::<Value>(body) {
        Ok(v) => ProbeOutcome::Json(v),
        Err(_) => ProbeOutcome::NotFound,
    }
}

fn build_board_summary(
    board: String,
    url: String,
    reachable: bool,
    source: UiHealthRollupSource,
    entries: BTreeMap<u8, (UiRollupVerdict, u64)>,
    reported_score: Option<u64>,
    reported_worst: Option<&str>,
) -> UiHealthRollupBoardSummary {
    let mut subsystems = Vec::with_capacity(entries.len());
    let mut mask = 0u16;
    let mut ok_count = 0u64;
    let mut warn_count = 0u64;
    let mut degraded_count = 0u64;
    let mut critical_count = 0u64;
    let mut overall = UiRollupVerdict::Ok;
    let mut first_worst_name = String::new();

    for (id, (verdict, detail)) in entries {
        let Some(name) = canonical_rollup_name(id) else {
            continue;
        };
        mask |= 1u16 << id;
        match verdict {
            UiRollupVerdict::Ok => ok_count += 1,
            UiRollupVerdict::Warn => warn_count += 1,
            UiRollupVerdict::Degraded => degraded_count += 1,
            UiRollupVerdict::Critical => critical_count += 1,
        }
        if verdict > overall {
            overall = verdict;
            first_worst_name = name.to_string();
        }
        subsystems.push(UiRollupSubsystemRow {
            id,
            name: name.to_string(),
            verdict,
            detail,
        });
    }

    let active_count = subsystems.len() as u64;
    let worst_subsystem = if overall == UiRollupVerdict::Ok {
        String::new()
    } else if let Some(cand) = reported_worst {
        let lower = cand.trim().to_ascii_lowercase();
        if subsystems
            .iter()
            .any(|s| s.name == lower && s.verdict == overall)
        {
            lower
        } else {
            first_worst_name
        }
    } else {
        first_worst_name
    };

    let health_score_permille = if overall == UiRollupVerdict::Ok {
        1_000
    } else if let Some(score) = reported_score {
        score.min(1_000)
    } else {
        compute_health_score_permille(warn_count, degraded_count, critical_count)
    };

    let passed = reachable && overall <= UiRollupVerdict::Warn;
    let verdict = if passed { "PASS" } else { "FAIL" }.to_string();

    UiHealthRollupBoardSummary {
        board,
        url,
        reachable,
        source,
        measured: source == UiHealthRollupSource::Measured,
        passed,
        verdict,
        overall,
        health_score_permille,
        active_count,
        ok_count,
        warn_count,
        degraded_count,
        critical_count,
        active_subsystem_mask: mask,
        active_subsystem_mask_hex: format_rollup_mask_hex(mask),
        worst_subsystem_tag: worst_subsystem.clone(),
        worst_subsystem,
        subsystems,
    }
}

fn parse_measured_rollup(
    board: String,
    url: String,
    val: &Value,
) -> Option<UiHealthRollupBoardSummary> {
    let obj = val.as_object()?;
    // Guard against generic fallback 200 OK payloads that do not implement /v1/health/rollup.
    let _overall_str = obj.get("overall")?.as_str()?;
    let arr = obj.get("subsystems")?.as_array()?;
    let mut entries = BTreeMap::new();
    for item in arr {
        let sobj = item.as_object()?;
        let id_opt = sobj
            .get("id")
            .and_then(Value::as_u64)
            .and_then(|v| u8::try_from(v).ok())
            .filter(|&id| usize::from(id) < ROLLUP_SUBSYSTEM_COUNT);
        let name_id_opt = sobj
            .get("name")
            .and_then(Value::as_str)
            .and_then(canonical_rollup_id);
        let id = id_opt.or(name_id_opt)?;
        let verdict = UiRollupVerdict::parse(sobj.get("verdict")?.as_str()?)?;
        let detail = sobj.get("detail").and_then(Value::as_u64).unwrap_or(0);
        entries.insert(id, (verdict, detail));
    }
    let reported_score = obj.get("health_score_permille").and_then(Value::as_u64);
    let reported_worst = obj
        .get("worst_subsystem")
        .or_else(|| obj.get("worst_subsystem_tag"))
        .and_then(Value::as_str);
    Some(build_board_summary(
        board,
        url,
        true,
        UiHealthRollupSource::Measured,
        entries,
        reported_score,
        reported_worst,
    ))
}

fn eval_power_json(obj: &serde_json::Map<String, Value>) -> Option<(UiRollupVerdict, u64)> {
    let has_power_schema = obj.contains_key("rails")
        || obj.contains_key("poe_class_budget_mw")
        || obj.contains_key("budget_utilization_permille")
        || obj.contains_key("faulted_rail_mask")
        || obj.contains_key("brownout_events");
    if !has_power_schema {
        return None;
    }
    let brownout_imminent = obj
        .get("brownout_imminent")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let brownout_events = obj
        .get("brownout_events")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let faulted_mask = obj
        .get("faulted_rail_mask")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let util_pm = obj
        .get("budget_utilization_permille")
        .and_then(Value::as_u64)
        .unwrap_or_else(|| {
            let total_mw = obj
                .get("total_power_mw")
                .and_then(Value::as_u64)
                .unwrap_or(0);
            let budget_mw = obj
                .get("poe_class_budget_mw")
                .and_then(Value::as_u64)
                .filter(|&b| b > 0)
                .unwrap_or(DEFAULT_POWER_BUDGET_MW);
            (total_mw.saturating_mul(1_000)) / budget_mw
        });
    let verdict = if brownout_imminent || brownout_events > 0 || util_pm >= 1_000 {
        UiRollupVerdict::Critical
    } else if faulted_mask != 0 {
        UiRollupVerdict::Degraded
    } else if util_pm >= 850 {
        UiRollupVerdict::Warn
    } else {
        UiRollupVerdict::Ok
    };
    Some((verdict, util_pm))
}

fn eval_peers_json(obj: &serde_json::Map<String, Value>) -> Option<(UiRollupVerdict, u64)> {
    if !obj.contains_key("online_peers") && !obj.contains_key("peers") {
        return None;
    }
    let online = obj
        .get("online_peers")
        .and_then(Value::as_u64)
        .or_else(|| {
            obj.get("peers")
                .and_then(Value::as_array)
                .map(|a| a.len() as u64)
        })
        .unwrap_or(0);
    let degraded = obj
        .get("degraded_peers")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let dropped_full = obj.get("dropped_full").and_then(Value::as_u64).unwrap_or(0);
    let has_coord = obj
        .get("coordinator_id")
        .and_then(Value::as_u64)
        .is_some_and(|id| id > 0);
    let verdict = if online > 0 && degraded >= online {
        UiRollupVerdict::Critical
    } else if degraded > 0 || dropped_full > 0 {
        UiRollupVerdict::Degraded
    } else if online > 0 && !has_coord {
        UiRollupVerdict::Warn
    } else {
        UiRollupVerdict::Ok
    };
    Some((verdict, degraded))
}

fn eval_stages_json(obj: &serde_json::Map<String, Value>) -> Option<(UiRollupVerdict, u64)> {
    if !obj.contains_key("stages") || !obj.contains_key("total") {
        return None;
    }
    let spike_count = obj.get("spike_count").and_then(Value::as_u64).unwrap_or(0);
    let spike_threshold_us = obj
        .get("spike_threshold_us")
        .and_then(Value::as_u64)
        .unwrap_or(DEFAULT_STAGE_SPIKE_THRESHOLD_US);
    let total = obj.get("total").and_then(Value::as_object);
    let p99_us = total
        .and_then(|t| t.get("p99_us"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let max_us = total
        .and_then(|t| t.get("max_us"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let warn_floor = (spike_threshold_us / 5).saturating_mul(4);
    let verdict = if spike_count >= 3 || (spike_threshold_us > 0 && p99_us > spike_threshold_us) {
        UiRollupVerdict::Critical
    } else if spike_count > 0 {
        UiRollupVerdict::Degraded
    } else if spike_threshold_us > 0 && max_us >= warn_floor {
        UiRollupVerdict::Warn
    } else {
        UiRollupVerdict::Ok
    };
    Some((verdict, spike_count))
}

fn eval_net_json(obj: &serde_json::Map<String, Value>) -> Option<(UiRollupVerdict, u64)> {
    let health_str = obj
        .get("health")
        .or_else(|| obj.get("link_state"))
        .and_then(Value::as_str)?;
    let verdict = match health_str.trim().to_ascii_lowercase().as_str() {
        "nominal" | "up" | "ok" => UiRollupVerdict::Ok,
        "acquiring_ip" => UiRollupVerdict::Warn,
        "degraded" | "flapping" => UiRollupVerdict::Degraded,
        "down" | "faulted" => UiRollupVerdict::Critical,
        _ => return None,
    };
    let drop_pm = obj
        .get("traffic")
        .and_then(|t| t.get("window_drop_permille"))
        .and_then(Value::as_u64)
        .or_else(|| obj.get("window_drop_permille").and_then(Value::as_u64))
        .unwrap_or(0);
    Some((verdict, drop_pm))
}

fn eval_pacer_json(obj: &serde_json::Map<String, Value>) -> Option<(UiRollupVerdict, u64)> {
    let pv = obj.get("pacing_verdict").and_then(Value::as_str)?;
    let verdict = match pv.trim().to_ascii_lowercase().as_str() {
        "locked" => UiRollupVerdict::Ok,
        "jittery" => UiRollupVerdict::Warn,
        "slipping" => UiRollupVerdict::Degraded,
        "stalled" => UiRollupVerdict::Critical,
        _ => return None,
    };
    let on_time_pm = obj
        .get("on_time_permille")
        .and_then(Value::as_u64)
        .unwrap_or(1_000);
    Some((verdict, on_time_pm))
}

fn eval_memory_json(obj: &serde_json::Map<String, Value>) -> Option<(UiRollupVerdict, u64)> {
    if !obj.contains_key("sram") && !obj.contains_key("psram") {
        return None;
    }
    let health = obj.get("health").and_then(Value::as_str)?;
    let verdict = match health.trim().to_ascii_lowercase().as_str() {
        "nominal" => UiRollupVerdict::Ok,
        "tight" => UiRollupVerdict::Warn,
        "critical" => UiRollupVerdict::Degraded,
        "exhausted" => UiRollupVerdict::Critical,
        _ => return None,
    };
    let sram_u = obj
        .get("sram")
        .and_then(|s| s.get("window_max_util_permille"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let psram_u = obj
        .get("psram")
        .and_then(|p| p.get("window_max_util_permille"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    Some((verdict, sram_u.max(psram_u)))
}

fn eval_exposure_json(obj: &serde_json::Map<String, Value>) -> Option<(UiRollupVerdict, u64)> {
    if !obj.contains_key("exposure_us") && !obj.contains_key("gain_q8") && !obj.contains_key("last")
    {
        return None;
    }
    let health = obj.get("health").and_then(Value::as_str)?;
    let verdict = match health.trim().to_ascii_lowercase().as_str() {
        "nominal" => UiRollupVerdict::Ok,
        "dim_high_gain" => UiRollupVerdict::Warn,
        "clipped" | "budget_limited" => UiRollupVerdict::Degraded,
        "faulted" => UiRollupVerdict::Critical,
        _ => return None,
    };
    let frames = obj
        .get("window")
        .and_then(|w| w.get("frames"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let exceeded = obj
        .get("window")
        .and_then(|w| w.get("budget_exceeded_frames"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let detail = exceeded
        .saturating_mul(1_000)
        .checked_div(frames)
        .unwrap_or(0);
    Some((verdict, detail))
}

fn eval_calib_json(obj: &serde_json::Map<String, Value>) -> Option<(UiRollupVerdict, u64)> {
    if let Some(health) = obj.get("health").and_then(Value::as_str) {
        let verdict = match health.trim().to_ascii_lowercase().as_str() {
            "locked" => UiRollupVerdict::Ok,
            "drifting" | "uncalibrated" => UiRollupVerdict::Warn,
            "recalibrate_recommended" => UiRollupVerdict::Degraded,
            _ => return None,
        };
        let detail = obj
            .get("drift_permille")
            .and_then(|d| d.get("max"))
            .and_then(Value::as_u64)
            .unwrap_or(0);
        return Some((verdict, detail));
    }
    if let Some(rms) = obj.get("reprojection_rms_px").and_then(Value::as_f64) {
        let rms_mpx = (rms.max(0.0) * 1000.0).round() as u64;
        let verdict = if rms > 2.0 {
            UiRollupVerdict::Degraded
        } else if rms > 1.0 {
            UiRollupVerdict::Warn
        } else {
            UiRollupVerdict::Ok
        };
        return Some((verdict, rms_mpx));
    }
    if obj.contains_key("calibrations") || (obj.contains_key("fx") && obj.contains_key("fy")) {
        return Some((UiRollupVerdict::Ok, 0));
    }
    None
}

fn eval_serial_json(obj: &serde_json::Map<String, Value>) -> Option<(UiRollupVerdict, u64)> {
    if !obj.contains_key("error_permille") && !obj.contains_key("tx_bytes") {
        return None;
    }
    let health = obj.get("health").and_then(Value::as_str)?;
    let verdict = match health.trim().to_ascii_lowercase().as_str() {
        "idle" | "nominal" => UiRollupVerdict::Ok,
        "backpressured" | "noisy" => UiRollupVerdict::Degraded,
        "stalled" => UiRollupVerdict::Critical,
        _ => return None,
    };
    let detail = obj
        .get("error_permille")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    Some((verdict, detail))
}

fn eval_sla_json(obj: &serde_json::Map<String, Value>) -> Option<(UiRollupVerdict, u64)> {
    if !obj.contains_key("loop_max_budget_us") && !obj.contains_key("compliance_permille") {
        return None;
    }
    let v = obj.get("verdict").and_then(Value::as_str)?;
    let verdict = match v.trim().to_ascii_lowercase().as_str() {
        "compliant" => UiRollupVerdict::Ok,
        "margin_tight" => UiRollupVerdict::Warn,
        "breached" => UiRollupVerdict::Degraded,
        "chronic_breach" => UiRollupVerdict::Critical,
        _ => return None,
    };
    let comp = obj
        .get("compliance_permille")
        .and_then(Value::as_u64)
        .unwrap_or(1_000);
    Some((verdict, comp))
}

fn eval_cores_json(obj: &serde_json::Map<String, Value>) -> Option<(UiRollupVerdict, u64)> {
    if !obj.contains_key("parallel_efficiency_permille") && !obj.contains_key("core0_permille") {
        return None;
    }
    let health = obj.get("health").and_then(Value::as_str)?;
    let verdict = match health.trim().to_ascii_lowercase().as_str() {
        "balanced" => UiRollupVerdict::Ok,
        "skewed" => UiRollupVerdict::Warn,
        "starved" => UiRollupVerdict::Degraded,
        "saturated" => UiRollupVerdict::Critical,
        _ => return None,
    };
    let eff = obj
        .get("parallel_efficiency_permille")
        .and_then(Value::as_u64)
        .unwrap_or(1_000);
    Some((verdict, eff))
}

fn eval_dma_json(obj: &serde_json::Map<String, Value>) -> Option<(UiRollupVerdict, u64)> {
    if !obj.contains_key("peak_util_permille") && !obj.contains_key("underrun_count") {
        return None;
    }
    let health = obj.get("health").and_then(Value::as_str)?;
    let verdict = match health.trim().to_ascii_lowercase().as_str() {
        "clear" => UiRollupVerdict::Ok,
        "contended" => UiRollupVerdict::Warn,
        "saturated" => UiRollupVerdict::Degraded,
        "underrun" => UiRollupVerdict::Critical,
        _ => return None,
    };
    let peak = obj
        .get("peak_util_permille")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    Some((verdict, peak))
}

fn eval_boot_json(obj: &serde_json::Map<String, Value>) -> Option<(UiRollupVerdict, u64)> {
    if let Some(action) = obj.get("action").and_then(Value::as_str) {
        let streak = obj
            .get("state")
            .and_then(|s| s.get("unclean_reset_streak"))
            .and_then(Value::as_u64)
            .or_else(|| obj.get("unclean_reset_streak").and_then(Value::as_u64))
            .unwrap_or(0);
        let verdict = match action.trim().to_ascii_lowercase().as_str() {
            "normal" => {
                if streak == 0 {
                    UiRollupVerdict::Ok
                } else {
                    UiRollupVerdict::Warn
                }
            }
            "safe_mode" => UiRollupVerdict::Degraded,
            "rollback_ota" | "halt_diagnostic" => UiRollupVerdict::Critical,
            _ => return None,
        };
        return Some((verdict, streak));
    }
    let ota = obj
        .get("ota_rollout")
        .and_then(Value::as_object)
        .or_else(|| {
            if obj.contains_key("slot_state") && obj.contains_key("rollback_reason") {
                Some(obj)
            } else {
                None
            }
        })?;
    let rollback = ota
        .get("rollback_reason")
        .and_then(Value::as_str)
        .unwrap_or("none");
    let attempt = ota.get("boot_attempt").and_then(Value::as_u64).unwrap_or(1);
    let verdict = if !rollback.eq_ignore_ascii_case("none") && !rollback.is_empty() {
        UiRollupVerdict::Critical
    } else if attempt > 1 {
        UiRollupVerdict::Warn
    } else {
        UiRollupVerdict::Ok
    };
    Some((verdict, attempt.saturating_sub(1)))
}

fn eval_optics_json(obj: &serde_json::Map<String, Value>) -> Option<(UiRollupVerdict, u64)> {
    if let Some(health) = obj.get("health").and_then(Value::as_str)
        && (obj.contains_key("last") || obj.contains_key("focal_shift_permille"))
    {
        let verdict = match health.trim().to_ascii_lowercase().as_str() {
            "nominal" => UiRollupVerdict::Ok,
            "compensating" => UiRollupVerdict::Warn,
            "clamped" => UiRollupVerdict::Degraded,
            "out_of_range" => UiRollupVerdict::Critical,
            _ => return None,
        };
        let shift = obj
            .get("last")
            .and_then(|l| l.get("focal_shift_permille"))
            .and_then(Value::as_i64)
            .or_else(|| obj.get("focal_shift_permille").and_then(Value::as_i64))
            .map(i64::unsigned_abs)
            .unwrap_or(0);
        return Some((verdict, shift));
    }
    None
}

fn eval_mode_json(obj: &serde_json::Map<String, Value>) -> Option<(UiRollupVerdict, u64)> {
    if !obj.contains_key("active_mode_idx") && !obj.contains_key("sensor_mode") {
        return None;
    }
    let health = obj.get("health").and_then(Value::as_str)?;
    let verdict = match health.trim().to_ascii_lowercase().as_str() {
        "optimal" => UiRollupVerdict::Ok,
        "stepped_down" => UiRollupVerdict::Warn,
        "exposure_capped" => UiRollupVerdict::Degraded,
        "thermal_capped" => UiRollupVerdict::Critical,
        _ => return None,
    };
    let idx = obj
        .get("active_mode_idx")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    Some((verdict, idx))
}

fn extract_observed_from_metrics(
    metrics: &Value,
    entries: &mut BTreeMap<u8, (UiRollupVerdict, u64)>,
) {
    let Some(obj) = metrics.as_object() else {
        return;
    };

    // bit 3: net (metrics was fetched over HTTP; prefer explicit metrics.net if present)
    if let Some(net_obj) = obj.get("net").and_then(Value::as_object)
        && let Some(ev) = eval_net_json(net_obj)
    {
        entries.entry(3).or_insert(ev);
    } else {
        entries.entry(3).or_insert((UiRollupVerdict::Ok, 0));
    }

    // bit 0: power (only if power_mw / thermal_power.power_mw / rails actually present)
    if let Some(p_obj) = obj.get("power").and_then(Value::as_object)
        && let Some(ev) = eval_power_json(p_obj)
    {
        entries.entry(0).or_insert(ev);
    } else if let Some(mw) = obj
        .get("thermal_power")
        .and_then(|tp| tp.get("power_mw"))
        .and_then(|pm| pm.get("max").or(Some(pm)))
        .and_then(Value::as_u64)
        .or_else(|| obj.get("power_mw").and_then(Value::as_u64))
    {
        let util_pm = (mw.saturating_mul(1_000)) / DEFAULT_POWER_BUDGET_MW;
        let verdict = if util_pm >= 1_000 {
            UiRollupVerdict::Critical
        } else if util_pm >= 850 {
            UiRollupVerdict::Warn
        } else {
            UiRollupVerdict::Ok
        };
        entries.entry(0).or_insert((verdict, util_pm));
    }

    // bit 1: peers
    if let Some(peers_obj) = obj.get("peers").and_then(Value::as_object)
        && let Some(ev) = eval_peers_json(peers_obj)
    {
        entries.entry(1).or_insert(ev);
    }

    let vision = obj.get("vision").and_then(Value::as_object);

    // bit 2: stages (only if det_max_us / cap_max_us / pose_max_us present)
    let det_max_us = vision
        .and_then(|v| v.get("det_max_us"))
        .and_then(Value::as_u64)
        .or_else(|| obj.get("det_max_us").and_then(Value::as_u64));
    if let Some(det_us) = det_max_us {
        let warn_floor = (DEFAULT_STAGE_SPIKE_THRESHOLD_US / 5).saturating_mul(4);
        let (verdict, detail) = if det_us > DEFAULT_STAGE_SPIKE_THRESHOLD_US {
            (UiRollupVerdict::Degraded, 1)
        } else if det_us >= warn_floor {
            (UiRollupVerdict::Warn, 0)
        } else {
            (UiRollupVerdict::Ok, 0)
        };
        entries.entry(2).or_insert((verdict, detail));
    }

    // bit 4: pacer (only if fps or frames_total present)
    let fps_opt = vision
        .and_then(|v| v.get("fps"))
        .and_then(Value::as_f64)
        .or_else(|| obj.get("fps").and_then(Value::as_f64));
    let frames_opt = vision
        .and_then(|v| v.get("frames_total"))
        .and_then(Value::as_u64)
        .or_else(|| obj.get("frames_total").and_then(Value::as_u64));
    if fps_opt.is_some() || frames_opt.is_some() {
        let (verdict, on_time_pm) = match fps_opt {
            Some(f) if f <= 0.0 => (UiRollupVerdict::Critical, 0),
            Some(f) if f < 15.0 => (UiRollupVerdict::Degraded, 500),
            Some(f) if f < 24.0 => (UiRollupVerdict::Warn, 850),
            _ => (UiRollupVerdict::Ok, 1_000),
        };
        entries.entry(4).or_insert((verdict, on_time_pm));
    }

    // bit 5: memory (only if heap/sram fields actually present)
    if let Some(mem_obj) = obj.get("memory").and_then(Value::as_object)
        && let Some(ev) = eval_memory_json(mem_obj)
    {
        entries.entry(5).or_insert(ev);
    } else if let (Some(free), Some(total)) = (
        obj.get("heap_free_bytes")
            .or_else(|| obj.get("sram_free_bytes"))
            .and_then(Value::as_u64),
        obj.get("heap_total_bytes")
            .or_else(|| obj.get("sram_total_bytes"))
            .and_then(Value::as_u64),
    ) && total > 0
    {
        let used = total.saturating_sub(free);
        let util_pm = (used.saturating_mul(1_000)) / total;
        let verdict = if util_pm >= 980 {
            UiRollupVerdict::Critical
        } else if util_pm >= 900 {
            UiRollupVerdict::Degraded
        } else if util_pm >= 800 {
            UiRollupVerdict::Warn
        } else {
            UiRollupVerdict::Ok
        };
        entries.entry(5).or_insert((verdict, util_pm));
    }

    // bit 6: exposure (only if exposure_us / gain_q8 / exposure object present)
    if let Some(ex_obj) = obj.get("exposure").and_then(Value::as_object)
        && let Some(ev) = eval_exposure_json(ex_obj)
    {
        entries.entry(6).or_insert(ev);
    } else if obj.contains_key("exposure_us") || obj.contains_key("gain_q8") {
        let exp_us = obj.get("exposure_us").and_then(Value::as_u64).unwrap_or(0);
        let gain_q8 = obj.get("gain_q8").and_then(Value::as_u64).unwrap_or(256);
        let fault = obj
            .get("driver_fault")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let verdict = if fault {
            UiRollupVerdict::Critical
        } else if exp_us > 33_333 {
            UiRollupVerdict::Degraded
        } else if gain_q8 >= 1_024 {
            UiRollupVerdict::Warn
        } else {
            UiRollupVerdict::Ok
        };
        entries.entry(6).or_insert((verdict, exp_us));
    }

    // bit 9: vision (only if vision object or camera_fault present)
    if vision.is_some() || obj.contains_key("camera_fault") {
        let cam_fault_bad = obj
            .get("camera_fault")
            .and_then(|cf| cf.get("state"))
            .and_then(Value::as_str)
            .is_some_and(|s| !s.eq_ignore_ascii_case("healthy") && !s.eq_ignore_ascii_case("ok"));
        let active_faults = obj
            .get("camera_fault")
            .and_then(|cf| cf.get("active_faults"))
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let vision_fault = vision
            .and_then(|v| v.get("fault"))
            .and_then(Value::as_str)
            .is_some_and(|s| !s.trim().is_empty());
        let (verdict, detail) = if cam_fault_bad || active_faults > 0 || vision_fault {
            (UiRollupVerdict::Critical, 0)
        } else if let Some(f) = fps_opt {
            if f <= 0.0 {
                (UiRollupVerdict::Critical, 0)
            } else if f < 15.0 {
                (UiRollupVerdict::Degraded, 500)
            } else {
                (UiRollupVerdict::Ok, 1_000)
            }
        } else {
            (UiRollupVerdict::Ok, 1_000)
        };
        entries.entry(9).or_insert((verdict, detail));
    }

    // bit 10: latency (only if loop_max_us present)
    let loop_max_us = vision
        .and_then(|v| v.get("loop_max_us"))
        .and_then(Value::as_u64)
        .or_else(|| obj.get("loop_max_us").and_then(Value::as_u64));
    if let Some(loop_us) = loop_max_us {
        let tight_floor = (DEFAULT_LOOP_MAX_BUDGET_US.saturating_mul(85)) / 100;
        let (verdict, comp_pm) = if loop_us > DEFAULT_LOOP_MAX_BUDGET_US {
            (UiRollupVerdict::Degraded, 0)
        } else if loop_us >= tight_floor {
            (UiRollupVerdict::Warn, 1_000)
        } else {
            (UiRollupVerdict::Ok, 1_000)
        };
        entries.entry(10).or_insert((verdict, comp_pm));
    }

    // bit 11: cores (only if cpu_cores or cpu_percent present)
    if let Some(cores_arr) = obj.get("cpu_cores").and_then(Value::as_array)
        && !cores_arr.is_empty()
    {
        let c0 = cores_arr
            .first()
            .and_then(Value::as_f64)
            .map(|p| (p.clamp(0.0, 100.0) * 10.0).round() as u64)
            .unwrap_or(0);
        let dual = cores_arr.len() >= 2;
        let c1 = if dual {
            cores_arr
                .get(1)
                .and_then(Value::as_f64)
                .map(|p| (p.clamp(0.0, 100.0) * 10.0).round() as u64)
                .unwrap_or(0)
        } else {
            0
        };
        let eff = compute_parallel_efficiency_permille(c0, c1, dual);
        let imb = compute_imbalance_permille(c0, c1, dual);
        let verdict = if c0 >= DEFAULT_CORE_SATURATED_PERMILLE
            || (dual && c1 >= DEFAULT_CORE_SATURATED_PERMILLE)
        {
            UiRollupVerdict::Critical
        } else if dual
            && ((c0 >= DEFAULT_CORE_STARVE_BUSY_PERMILLE && c1 < DEFAULT_CORE_STARVE_IDLE_PERMILLE)
                || (c1 >= DEFAULT_CORE_STARVE_BUSY_PERMILLE
                    && c0 < DEFAULT_CORE_STARVE_IDLE_PERMILLE))
        {
            UiRollupVerdict::Degraded
        } else if dual && imb >= DEFAULT_CORE_SKEWED_IMBALANCE_PERMILLE {
            UiRollupVerdict::Warn
        } else {
            UiRollupVerdict::Ok
        };
        entries.entry(11).or_insert((verdict, eff));
    } else if let Some(cpu_pct) = obj.get("cpu_percent").and_then(Value::as_f64) {
        let c0 = (cpu_pct.clamp(0.0, 100.0) * 10.0).round() as u64;
        let verdict = if c0 >= DEFAULT_CORE_SATURATED_PERMILLE {
            UiRollupVerdict::Critical
        } else {
            UiRollupVerdict::Ok
        };
        entries.entry(11).or_insert((verdict, 1_000));
    }

    // bit 12: dma
    if let Some(dma_obj) = obj.get("dma").and_then(Value::as_object)
        && let Some(ev) = eval_dma_json(dma_obj)
    {
        entries.entry(12).or_insert(ev);
    }

    // bit 13: boot
    if let Some(ev) = eval_boot_json(obj) {
        entries.entry(13).or_insert(ev);
    }

    // bit 14: optics (only if optics object or thermal_power/temperature_c present)
    if let Some(opt_obj) = obj.get("optics").and_then(Value::as_object)
        && let Some(ev) = eval_optics_json(opt_obj)
    {
        entries.entry(14).or_insert(ev);
    } else if let Some(temp_c) = obj
        .get("temperature_c")
        .or_else(|| obj.get("temp_c"))
        .and_then(Value::as_f64)
        .or_else(|| {
            obj.get("thermal_power")
                .and_then(|tp| tp.get("temp_c_x10"))
                .and_then(|t| t.get("max"))
                .and_then(Value::as_i64)
                .map(|x| x as f64 / 10.0)
        })
    {
        let temp_x10 = (temp_c.max(0.0) * 10.0).round() as u64;
        let verdict = if temp_c >= 85.0 {
            UiRollupVerdict::Critical
        } else if temp_c >= 75.0 {
            UiRollupVerdict::Degraded
        } else if temp_c >= 65.0 {
            UiRollupVerdict::Warn
        } else {
            UiRollupVerdict::Ok
        };
        entries.entry(14).or_insert((verdict, temp_x10));
    }

    // bit 15: mode
    if let Some(mode_obj) = obj
        .get("mode")
        .or_else(|| obj.get("sensor_mode"))
        .and_then(Value::as_object)
        && let Some(ev) = eval_mode_json(mode_obj)
    {
        entries.entry(15).or_insert(ev);
    }
}

/// Probes one local/private-LAN MCU Device UI endpoint for its 16-subsystem health rollup.
///
/// Rejects public/non-local URLs fail-closed via [`validate_direct_device_http_url`].
/// Probes `GET /v1/health/rollup` first (`source = Measured`); when unavailable, honestly
/// synthesizes from actually observed live probes (`/v1/metrics`, `/v1/device`, and specialized
/// `/v1/*` endpoints) with `source = Derived` and `active_subsystem_mask` reflecting ONLY observed
/// subsystems.
pub fn fetch_ui_health_rollup(
    base_url: &str,
    board_label: Option<&str>,
    timeout: Duration,
) -> Result<UiHealthRollupBoardSummary, EspError> {
    let valid = validate_direct_device_http_url(base_url)?;
    let ip: IpAddr = valid
        .host
        .parse()
        .map_err(|_| EspError::InvalidArg(format!("invalid host IP {:?}", valid.host)))?;
    let effective_timeout = if timeout.is_zero() {
        Duration::from_millis(DEFAULT_UI_HEALTH_ROLLUP_TIMEOUT_MS)
    } else {
        timeout
    };
    let board = board_label
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| valid.normalized_url.clone());

    // 1. Primary: verbatim Daedalus `/v1/health/rollup` endpoint.
    match http_get_json_probe(
        ip,
        &valid.host,
        valid.port,
        "/v1/health/rollup",
        effective_timeout,
    ) {
        ProbeOutcome::Json(val) => {
            if let Some(measured) =
                parse_measured_rollup(board.clone(), valid.normalized_url.clone(), &val)
            {
                return Ok(measured);
            }
        }
        ProbeOutcome::TransportError => {
            return Ok(build_board_summary(
                board,
                valid.normalized_url,
                false,
                UiHealthRollupSource::Derived,
                BTreeMap::new(),
                None,
                None,
            ));
        }
        ProbeOutcome::NotFound => {}
    }

    // 2. Honest derived fallback: probe specialized endpoints and `/v1/metrics`, setting mask
    //    bits ONLY for subsystems whose telemetry was genuinely observed.
    let mut entries: BTreeMap<u8, (UiRollupVerdict, u64)> = BTreeMap::new();
    let mut any_reachable = false;

    type EvalFn = fn(&serde_json::Map<String, Value>) -> Option<(UiRollupVerdict, u64)>;
    let specialized: &[(u8, &str, EvalFn)] = &[
        (0, "/v1/power", eval_power_json),
        (1, "/v1/peers", eval_peers_json),
        (2, "/v1/stages", eval_stages_json),
        (3, "/v1/net", eval_net_json),
        (4, "/v1/pacer", eval_pacer_json),
        (5, "/v1/memory", eval_memory_json),
        (6, "/v1/exposure", eval_exposure_json),
        (7, "/v1/calibration", eval_calib_json),
        (8, "/v1/serial", eval_serial_json),
        (10, "/v1/sla", eval_sla_json),
        (11, "/v1/cores", eval_cores_json),
        (12, "/v1/dma", eval_dma_json),
        (13, "/v1/boot", eval_boot_json),
        (14, "/v1/optics", eval_optics_json),
        (15, "/v1/mode", eval_mode_json),
    ];

    match http_get_json_probe(
        ip,
        &valid.host,
        valid.port,
        "/v1/metrics",
        effective_timeout,
    ) {
        ProbeOutcome::Json(metrics_val) => {
            any_reachable = true;
            extract_observed_from_metrics(&metrics_val, &mut entries);
        }
        ProbeOutcome::NotFound => {}
        ProbeOutcome::TransportError => {
            return Ok(build_board_summary(
                board,
                valid.normalized_url,
                false,
                UiHealthRollupSource::Derived,
                BTreeMap::new(),
                None,
                None,
            ));
        }
    }

    // Also inspect `/v1/device` for OTA/boot metadata if bit 13 wasn't already observed.
    if let std::collections::btree_map::Entry::Vacant(slot) = entries.entry(13) {
        match http_get_json_probe(ip, &valid.host, valid.port, "/v1/device", effective_timeout) {
            ProbeOutcome::Json(dev_val) => {
                any_reachable = true;
                if let Some(obj) = dev_val.as_object()
                    && let Some(ev) = eval_boot_json(obj)
                {
                    slot.insert(ev);
                }
            }
            ProbeOutcome::NotFound => {}
            ProbeOutcome::TransportError => {}
        }
    }

    // Probe specialized `/v1/*` endpoints (upgrading or filling only genuinely served subsystems).
    for &(id, path, eval_fn) in specialized {
        match http_get_json_probe(ip, &valid.host, valid.port, path, effective_timeout) {
            ProbeOutcome::Json(val) => {
                any_reachable = true;
                if let Some(obj) = val.as_object()
                    && let Some(ev) = eval_fn(obj)
                {
                    entries.insert(id, ev);
                }
            }
            ProbeOutcome::NotFound => {}
            ProbeOutcome::TransportError => break,
        }
    }

    Ok(build_board_summary(
        board,
        valid.normalized_url,
        any_reachable,
        UiHealthRollupSource::Derived,
        entries,
        None,
        None,
    ))
}

/// Probes a fleet of local/private-LAN MCU Device UI endpoints and aggregates their 16-subsystem
/// health rollups into a deterministic [`UiHealthRollupReport`].
pub fn fetch_fleet_ui_health_rollup(
    targets: &[(String, String)],
    timeout: Duration,
) -> Result<UiHealthRollupReport, EspError> {
    if targets.is_empty() {
        return Err(EspError::InvalidArg(
            "at least one target URL is required".into(),
        ));
    }
    for (_, url) in targets {
        validate_direct_device_http_url(url)?;
    }

    let mut boards = Vec::with_capacity(targets.len());
    for (label, url) in targets {
        boards.push(fetch_ui_health_rollup(url, Some(label), timeout)?);
    }

    let total_boards = boards.len();
    let passed_boards = boards.iter().filter(|b| b.passed).count();
    let failed_boards = total_boards - passed_boards;
    let measured_boards = boards.iter().filter(|b| b.measured).count();
    let derived_boards = total_boards - measured_boards;

    let mut worst_overall = UiRollupVerdict::Ok;
    let mut floor_health_score_permille = u64::MAX;
    let mut floor_active_subsystems = u64::MAX;
    let mut common_mask = u16::MAX;
    let mut total_ok_count = 0u64;
    let mut total_warn_count = 0u64;
    let mut total_degraded_count = 0u64;
    let mut total_critical_count = 0u64;
    let mut worst_subsystem = String::new();

    for b in &boards {
        if b.overall > worst_overall {
            worst_overall = b.overall;
            worst_subsystem = b.worst_subsystem.clone();
        } else if b.overall == worst_overall
            && worst_overall != UiRollupVerdict::Ok
            && worst_subsystem.is_empty()
            && !b.worst_subsystem.is_empty()
        {
            worst_subsystem = b.worst_subsystem.clone();
        }
        floor_health_score_permille = floor_health_score_permille.min(b.health_score_permille);
        floor_active_subsystems = floor_active_subsystems.min(b.active_count);
        common_mask &= b.active_subsystem_mask;
        total_ok_count = total_ok_count.saturating_add(b.ok_count);
        total_warn_count = total_warn_count.saturating_add(b.warn_count);
        total_degraded_count = total_degraded_count.saturating_add(b.degraded_count);
        total_critical_count = total_critical_count.saturating_add(b.critical_count);
    }

    if boards.is_empty() {
        floor_health_score_permille = 0;
        floor_active_subsystems = 0;
        common_mask = 0;
    }

    let passed = total_boards > 0 && failed_boards == 0;
    let verdict = if passed { "PASS" } else { "FAIL" }.to_string();

    Ok(UiHealthRollupReport {
        format: UI_HEALTH_ROLLUP_FORMAT.into(),
        version: UI_HEALTH_ROLLUP_VERSION,
        passed,
        verdict,
        total_boards,
        passed_boards,
        failed_boards,
        measured_boards,
        derived_boards,
        worst_overall,
        floor_health_score_permille,
        floor_active_subsystems,
        common_active_subsystem_mask: common_mask,
        common_active_subsystem_mask_hex: format_rollup_mask_hex(common_mask),
        total_ok_count,
        total_warn_count,
        total_degraded_count,
        total_critical_count,
        worst_subsystem_tag: worst_subsystem.clone(),
        worst_subsystem,
        boards,
    })
}

/// Renders a Markdown summary table for [`UiHealthRollupReport`] (strictly omitting `min`).
#[must_use]
pub fn render_ui_health_rollup_table(report: &UiHealthRollupReport) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "### MCU 16-Subsystem Health Rollup — **{}** ({}/{} PASS · {} measured / {} derived · worst `{}` · score floor {}.{}% · common mask `{}`)",
        report.verdict,
        report.passed_boards,
        report.total_boards,
        report.measured_boards,
        report.derived_boards,
        report.worst_overall.as_str(),
        report.floor_health_score_permille / 10,
        report.floor_health_score_permille % 10,
        report.common_active_subsystem_mask_hex,
    );
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "| Board | Source | Overall | Score | Active | Mask | Ok/Warn/Deg/Crit | Worst | Verdict |"
    );
    let _ = writeln!(
        out,
        "| --- | --- | --- | ---: | ---: | --- | --- | --- | --- |"
    );
    for b in &report.boards {
        let worst = if b.worst_subsystem.is_empty() {
            "none"
        } else {
            b.worst_subsystem.as_str()
        };
        let _ = writeln!(
            out,
            "| `{}` | {} | `{}` | {}.{}% | {}/16 | `{}` | {}/{}/{}/{} | `{}` | **{}** |",
            b.board,
            b.source.as_str(),
            b.overall.as_str(),
            b.health_score_permille / 10,
            b.health_score_permille % 10,
            b.active_count,
            b.active_subsystem_mask_hex,
            b.ok_count,
            b.warn_count,
            b.degraded_count,
            b.critical_count,
            worst,
            b.verdict,
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    fn spawn_rollup_mock(
        mode: &'static str,
    ) -> (SocketAddr, Arc<AtomicBool>, std::thread::JoinHandle<()>) {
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
                            ("measured_full_16", "/v1/health/rollup") => (
                                "200 OK",
                                r#"{"overall":"ok","health_score_permille":1000,"active_count":16,"ok_count":16,"warn_count":0,"degraded_count":0,"critical_count":0,"active_subsystem_mask":65535,"worst_subsystem":"","subsystems":[{"id":0,"name":"power","verdict":"ok","detail":320},{"id":1,"name":"peers","verdict":"ok","detail":0},{"id":2,"name":"stages","verdict":"ok","detail":0},{"id":3,"name":"net","verdict":"ok","detail":0},{"id":4,"name":"pacer","verdict":"ok","detail":1000},{"id":5,"name":"memory","verdict":"ok","detail":420},{"id":6,"name":"exposure","verdict":"ok","detail":0},{"id":7,"name":"calib","verdict":"ok","detail":0},{"id":8,"name":"serial","verdict":"ok","detail":0},{"id":9,"name":"vision","verdict":"ok","detail":1000},{"id":10,"name":"latency","verdict":"ok","detail":1000},{"id":11,"name":"cores","verdict":"ok","detail":960},{"id":12,"name":"dma","verdict":"ok","detail":280},{"id":13,"name":"boot","verdict":"ok","detail":0},{"id":14,"name":"optics","verdict":"ok","detail":12},{"id":15,"name":"mode","verdict":"ok","detail":0}]}"#,
                            ),
                            ("derived_sparse_ok", "/v1/metrics") => (
                                "200 OK",
                                r#"{"vision":{"fps":30.0,"frames_total":120,"loop_max_us":18000},"cpu_cores":[50.0,48.0]}"#,
                            ),
                            ("derived_critical_mem_and_cores", "/v1/metrics") => (
                                "200 OK",
                                r#"{"vision":{"fps":30.0,"frames_total":100,"loop_max_us":45000},"heap_free_bytes":4000,"heap_total_bytes":320000,"cpu_cores":[94.0,15.0]}"#,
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
    fn inspects_measured_full_16_derived_sparse_and_critical_omitting_min() {
        // 1. Fail-closed on public IP.
        assert!(fetch_ui_health_rollup("http://8.8.8.8/", None, Duration::from_secs(1)).is_err());

        // 2. Measured full 16-subsystem (0xFFFF) + derived sparse board (honest mask!).
        let (m_addr, m_stop, m_srv) = spawn_rollup_mock("measured_full_16");
        let (d_addr, d_stop, d_srv) = spawn_rollup_mock("derived_sparse_ok");
        let rep = fetch_fleet_ui_health_rollup(
            &[
                ("full16".into(), format!("http://{m_addr}/")),
                ("sparse".into(), format!("http://{d_addr}/")),
            ],
            Duration::from_secs(2),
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
        assert_eq!(rep.worst_overall, UiRollupVerdict::Ok);
        assert_eq!(rep.floor_health_score_permille, 1_000);

        let full = &rep.boards[0];
        assert!(full.measured);
        assert_eq!(full.active_count, 16);
        assert_eq!(full.active_subsystem_mask, 0xFFFF);
        assert_eq!(full.active_subsystem_mask_hex, "0xffff");
        assert_eq!(full.worst_subsystem, "");
        assert_eq!(full.worst_subsystem_tag, "");

        let sparse = &rep.boards[1];
        assert!(!sparse.measured);
        assert_eq!(sparse.source, UiHealthRollupSource::Derived);
        // Only net(3), pacer(4), vision(9), latency(10), cores(11) were actually observed!
        let expected_mask = (1u16 << 3) | (1u16 << 4) | (1u16 << 9) | (1u16 << 10) | (1u16 << 11);
        assert_eq!(sparse.active_subsystem_mask, expected_mask);
        assert_eq!(sparse.active_count, 5);
        assert_eq!(sparse.ok_count, 5);
        assert_eq!(sparse.health_score_permille, 1_000);
        assert_eq!(rep.common_active_subsystem_mask, expected_mask);

        let raw = serde_json::to_string(&rep).unwrap();
        assert!(!raw.contains("\"min") && !raw.contains("_min"));
        let md = render_ui_health_rollup_table(&rep);
        assert!(md.contains("0xffff"));
        assert!(!md.contains("MIN"));

        // 3. Derived critical board (exhausted memory + saturated core0 + breached latency).
        let (c_addr, c_stop, c_srv) = spawn_rollup_mock("derived_critical_mem_and_cores");
        let c_rep = fetch_fleet_ui_health_rollup(
            &[("crit".into(), format!("http://{c_addr}/"))],
            Duration::from_secs(2),
        )
        .unwrap();
        c_stop.store(true, Ordering::Relaxed);
        c_srv.join().unwrap();

        assert!(!c_rep.passed);
        assert_eq!(c_rep.verdict, "FAIL");
        assert_eq!(c_rep.worst_overall, UiRollupVerdict::Critical);
        assert_eq!(c_rep.total_critical_count, 2); // memory + cores
        assert_eq!(c_rep.total_degraded_count, 1); // latency
        // Score: 1000 - 2*400 - 1*200 = 0
        assert_eq!(c_rep.floor_health_score_permille, 0);
        assert_eq!(c_rep.worst_subsystem, "memory");
        assert_eq!(c_rep.worst_subsystem_tag, "memory");
        let c_raw = serde_json::to_string(&c_rep).unwrap();
        assert!(!c_raw.contains("\"min") && !c_raw.contains("_min"));
    }
}
