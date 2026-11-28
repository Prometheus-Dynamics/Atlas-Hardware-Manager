//! Live MCU hard worst-case `MAX` latency SLA guard inspector (`atlas.esp-ui-max-latency-sla` v1).
//!
//! Probes a local / private-LAN MCU Device UI endpoint for `GET /v1/sla` (verbatim Daedalus
//! `McuMaxLatencyGuard` / `write_latency_guard_json` payload) when available, and falls back
//! honestly to deriving hard-MAX SLA compliance directly from live `/v1/metrics` (`loop_max_us` /
//! `det_max_us`) and `/v1/logs` (`loop_spike` entries) against a configurable `loop_max_budget_us`
//! (default `40_000 us`) with explicit `measured | derived` provenance.
//!
//! Enforces every Gaia `gaia.report.mcu-max-latency-sla-gate` invariant (`window_max_us <=
//! lifetime_max_us`, exact `worst_breach_excess_us`, verdict/breach consistency, `frames >= 1`,
//! `lifetime >= window`), strictly omits `min` / `min_*` / `*_min` keys everywhere, and rejects
//! non-local/public URLs fail-closed.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::io::{Read, Write};
use std::net::{IpAddr, SocketAddr, TcpStream};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::EspError;
use crate::tunnel::validate_direct_device_http_url;

/// Schema identifier for fleet hard-MAX latency SLA reports (`atlas.esp-ui-max-latency-sla` v1).
pub const UI_MAX_LATENCY_SLA_FORMAT: &str = "atlas.esp-ui-max-latency-sla";
/// Schema version for fleet hard-MAX latency SLA reports.
pub const UI_MAX_LATENCY_SLA_VERSION: u32 = 1;
/// Default per-request HTTP timeout for MAX latency SLA probes (milliseconds).
pub const DEFAULT_UI_MAX_LATENCY_SLA_TIMEOUT_MS: u64 = 2_000;
/// Default hard end-to-end loop `MAX` SLA ceiling (microseconds).
pub const DEFAULT_LOOP_MAX_BUDGET_US: u64 = 40_000;
/// Default utilization permille (`850` = `85%`) triggering `margin_tight` (matches Daedalus).
pub const DEFAULT_MARGIN_TIGHT_PERMILLE: u64 = 850;
/// Default consecutive breach streak (`3`) triggering `chronic_breach` (matches Daedalus).
pub const DEFAULT_CHRONIC_BREACH_STREAK: u64 = 3;
/// Default rolling window breach count (`5`) triggering `chronic_breach` (matches Daedalus).
pub const DEFAULT_CHRONIC_BREACH_COUNT: u64 = 5;

const MAX_HTTP_BODY_BYTES: usize = 256 * 1024;

/// Provenance of a board's hard-MAX latency SLA report.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiMaxLatencySlaSource {
    /// Direct firmware measurement from `GET /v1/sla`.
    Measured,
    /// Honestly derived from `/v1/metrics` and `/v1/logs` (`loop_spike` entries).
    Derived,
}

impl UiMaxLatencySlaSource {
    /// Canonical lowercase wire label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Measured => "measured",
            Self::Derived => "derived",
        }
    }
}

/// Rolling hard-MAX latency SLA compliance verdict matching Gaia `LatencySlaVerdictState` and
/// Daedalus `LatencySlaVerdict`, ordered from healthiest (`Compliant`) to worst (`ChronicBreach`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiLatencySlaVerdict {
    Compliant = 0,
    MarginTight = 1,
    Breached = 2,
    ChronicBreach = 3,
}

impl UiLatencySlaVerdict {
    /// Parses a wire SLA verdict case-insensitively.
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "compliant" => Some(Self::Compliant),
            "margin_tight" => Some(Self::MarginTight),
            "breached" => Some(Self::Breached),
            "chronic_breach" => Some(Self::ChronicBreach),
            _ => None,
        }
    }

    /// Canonical lowercase wire label matching Gaia `mcu-max-latency-sla-gate`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Compliant => "compliant",
            Self::MarginTight => "margin_tight",
            Self::Breached => "breached",
            Self::ChronicBreach => "chronic_breach",
        }
    }
}

/// Hysteresis-protected throttle action matching Gaia `LatencySlaActionState` and Daedalus
/// `SlaAction`, ordered from mildest (`None`) to strongest (`StepDownMode`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiLatencySlaAction {
    None = 0,
    DeferTelemetry = 1,
    SkipPreview = 2,
    ShedAuxiliary = 3,
    StepDownMode = 4,
}

impl UiLatencySlaAction {
    /// Parses a wire SLA action case-insensitively.
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "none" => Some(Self::None),
            "defer_telemetry" => Some(Self::DeferTelemetry),
            "skip_preview" => Some(Self::SkipPreview),
            "shed_auxiliary" => Some(Self::ShedAuxiliary),
            "step_down_mode" => Some(Self::StepDownMode),
            _ => None,
        }
    }

    /// Canonical lowercase wire label matching Gaia `mcu-max-latency-sla-gate`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::DeferTelemetry => "defer_telemetry",
            Self::SkipPreview => "skip_preview",
            Self::ShedAuxiliary => "shed_auxiliary",
            Self::StepDownMode => "step_down_mode",
        }
    }
}

/// Per-stage worst-case `MAX` budget & breach row matching Gaia `LatencySlaStageRow`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiLatencySlaStage {
    pub idx: u64,
    pub tag: String,
    pub max_budget_us: u64,
    pub window_max_us: u64,
    pub lifetime_max_us: u64,
    pub breach_count: u64,
    pub lifetime_breach_count: u64,
    pub consecutive_breach_streak: u64,
    pub worst_breach_excess_us: u64,
}

/// Per-board hard worst-case `MAX` latency SLA summary (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiMaxLatencySlaBoardSummary {
    pub board: String,
    pub url: String,
    pub reachable: bool,
    pub source: UiMaxLatencySlaSource,
    pub measured: bool,
    pub passed: bool,
    pub verdict: String,
    pub sla_verdict: UiLatencySlaVerdict,
    pub recommended_action: UiLatencySlaAction,
    pub loop_max_budget_us: u64,
    pub window_samples: u64,
    pub windows_completed: u64,
    pub compliance_permille: u64,
    pub lifetime_compliance_permille: u64,
    pub frames: u64,
    pub breach_frames: u64,
    pub lifetime_frames: u64,
    pub lifetime_breach_frames: u64,
    pub loop_window_max_us: u64,
    pub loop_lifetime_max_us: u64,
    pub loop_worst_excess_us: u64,
    pub max_breach_streak: u64,
    pub clean_streak: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub worst_offender_idx: Option<u64>,
    pub worst_offender_stage: String,
    pub stages: Vec<UiLatencySlaStage>,
}

/// Fleet-wide hard worst-case `MAX` latency SLA report (`atlas.esp-ui-max-latency-sla` v1,
/// strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiMaxLatencySlaReport {
    pub format: String,
    pub version: u32,
    pub passed: bool,
    pub verdict: String,
    pub loop_max_budget_us: u64,
    pub total_boards: usize,
    pub passed_boards: usize,
    pub failed_boards: usize,
    pub measured_boards: usize,
    pub derived_boards: usize,
    pub worst_sla_verdict: UiLatencySlaVerdict,
    pub worst_recommended_action: UiLatencySlaAction,
    pub floor_compliance_permille: u64,
    pub floor_lifetime_compliance_permille: u64,
    pub total_frames: u64,
    pub total_breach_frames: u64,
    pub total_stage_breach_count: u64,
    pub worst_consecutive_breach_streak: u64,
    pub worst_loop_window_max_us: u64,
    pub worst_loop_excess_us: u64,
    pub worst_stage_excess_us: u64,
    pub boards: Vec<UiMaxLatencySlaBoardSummary>,
}

fn exact_compliance_permille(frames: u64, breach_frames: u64) -> u64 {
    if frames == 0 {
        return 0;
    }
    if breach_frames >= frames {
        return 0;
    }
    let clean = frames - breach_frames;
    ((u128::from(clean) * 1_000) / u128::from(frames)).min(1_000) as u64
}

fn util_permille(used: u64, budget: u64) -> u64 {
    if budget == 0 {
        return 0;
    }
    ((u128::from(used) * 1_000) / u128::from(budget)).min(100_000) as u64
}

fn sanitize_stage_tag(raw: &str, fallback_idx: usize) -> String {
    let clean: String = raw
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
        .take(16)
        .collect();
    if clean.is_empty() {
        format!("stage{fallback_idx}")
    } else {
        clean
    }
}

fn normalize_stage(mut st: UiLatencySlaStage, idx: usize, frames: u64) -> UiLatencySlaStage {
    st.idx = idx as u64;
    st.tag = sanitize_stage_tag(&st.tag, idx);
    st.lifetime_max_us = st.lifetime_max_us.max(st.window_max_us);
    if st.max_budget_us == 0 {
        st.breach_count = 0;
        st.lifetime_breach_count = 0;
        st.consecutive_breach_streak = 0;
        st.worst_breach_excess_us = 0;
    } else if st.window_max_us > st.max_budget_us {
        st.worst_breach_excess_us = st.window_max_us - st.max_budget_us;
        st.breach_count = st.breach_count.max(1).min(frames);
        st.lifetime_breach_count = st.lifetime_breach_count.max(st.breach_count);
        st.consecutive_breach_streak = st
            .consecutive_breach_streak
            .max(1)
            .min(st.lifetime_breach_count);
    } else {
        st.worst_breach_excess_us = 0;
        st.breach_count = 0;
        st.lifetime_breach_count = st.lifetime_breach_count.max(st.breach_count);
        st.consecutive_breach_streak = st.consecutive_breach_streak.min(st.lifetime_breach_count);
    }
    st
}

fn pick_worst_offender(stages: &[UiLatencySlaStage]) -> (Option<u64>, String) {
    let mut best: Option<(usize, u64, u64, u64)> = None;
    for (idx, st) in stages.iter().enumerate() {
        if st.breach_count == 0 && st.worst_breach_excess_us == 0 {
            continue;
        }
        let cand = (
            idx,
            st.worst_breach_excess_us,
            st.breach_count,
            st.window_max_us,
        );
        let better = match best {
            None => true,
            Some((_, ex, bc, wm)) => (cand.1, cand.2, cand.3) > (ex, bc, wm),
        };
        if better {
            best = Some(cand);
        }
    }
    match best {
        Some((idx, _, _, _)) => (Some(idx as u64), stages[idx].tag.clone()),
        None => (None, String::new()),
    }
}

fn classify_sla(
    loop_max_budget_us: u64,
    loop_window_max_us: u64,
    breach_frames: u64,
    max_breach_streak: u64,
    any_stage_breach: bool,
    compliance_permille: u64,
) -> (UiLatencySlaVerdict, UiLatencySlaAction) {
    let has_breach = breach_frames > 0 || any_stage_breach || compliance_permille < 1_000;
    if has_breach {
        if max_breach_streak >= DEFAULT_CHRONIC_BREACH_STREAK
            || breach_frames >= DEFAULT_CHRONIC_BREACH_COUNT
        {
            let action = if max_breach_streak >= DEFAULT_CHRONIC_BREACH_STREAK.saturating_mul(2)
                || compliance_permille < 900
            {
                UiLatencySlaAction::StepDownMode
            } else {
                UiLatencySlaAction::ShedAuxiliary
            };
            (UiLatencySlaVerdict::ChronicBreach, action)
        } else {
            let action = if breach_frames >= 2 || max_breach_streak >= 2 {
                UiLatencySlaAction::SkipPreview
            } else {
                UiLatencySlaAction::DeferTelemetry
            };
            (UiLatencySlaVerdict::Breached, action)
        }
    } else if loop_max_budget_us > 0
        && util_permille(loop_window_max_us, loop_max_budget_us) >= DEFAULT_MARGIN_TIGHT_PERMILLE
    {
        (
            UiLatencySlaVerdict::MarginTight,
            UiLatencySlaAction::DeferTelemetry,
        )
    } else {
        (UiLatencySlaVerdict::Compliant, UiLatencySlaAction::None)
    }
}

#[allow(clippy::too_many_arguments)]
fn normalize_sla_board(
    board: String,
    url: String,
    reachable: bool,
    source: UiMaxLatencySlaSource,
    loop_max_budget_us: u64,
    window_samples: u64,
    windows_completed: u64,
    frames_raw: u64,
    breach_frames_raw: u64,
    lifetime_frames_raw: u64,
    lifetime_breach_frames_raw: u64,
    loop_window_max_us: u64,
    loop_lifetime_max_us_raw: u64,
    max_breach_streak_raw: u64,
    clean_streak: u64,
    stages_raw: Vec<UiLatencySlaStage>,
    explicit_verdict: Option<UiLatencySlaVerdict>,
    explicit_action: Option<UiLatencySlaAction>,
    explicit_offender_idx: Option<u64>,
    explicit_offender_stage: Option<String>,
) -> UiMaxLatencySlaBoardSummary {
    let frames = frames_raw.max(1);
    let mut seen_tags = BTreeSet::new();
    let mut stages = Vec::with_capacity(stages_raw.len());
    for raw_st in stages_raw {
        let idx = stages.len();
        let mut st = normalize_stage(raw_st, idx, frames);
        if !seen_tags.insert(st.tag.clone()) {
            st.tag = format!("{}_{idx}", st.tag);
            seen_tags.insert(st.tag.clone());
        }
        stages.push(st);
    }

    let max_stage_breaches = stages.iter().map(|s| s.breach_count).max().unwrap_or(0);
    let max_stage_streak = stages
        .iter()
        .map(|s| s.consecutive_breach_streak)
        .max()
        .unwrap_or(0);

    let loop_lifetime_max_us = loop_lifetime_max_us_raw.max(loop_window_max_us);
    let (loop_worst_excess_us, loop_breach_floor) =
        if loop_max_budget_us > 0 && loop_window_max_us > loop_max_budget_us {
            (loop_window_max_us - loop_max_budget_us, 1u64)
        } else {
            (0u64, 0u64)
        };

    let breach_frames = breach_frames_raw
        .max(loop_breach_floor)
        .max(max_stage_breaches)
        .min(frames);
    let lifetime_frames = lifetime_frames_raw.max(frames);
    let lifetime_breach_frames = lifetime_breach_frames_raw
        .max(breach_frames)
        .min(lifetime_frames);
    let max_breach_streak = max_breach_streak_raw
        .max(max_stage_streak)
        .max(u64::from(breach_frames > 0))
        .min(lifetime_breach_frames);

    let compliance_permille = exact_compliance_permille(frames, breach_frames);
    let lifetime_compliance_permille =
        exact_compliance_permille(lifetime_frames, lifetime_breach_frames);

    let any_stage_breach = stages.iter().any(|s| s.breach_count > 0);
    let has_breach = breach_frames > 0 || any_stage_breach || compliance_permille < 1_000;

    let (derived_verdict, derived_action) = classify_sla(
        loop_max_budget_us,
        loop_window_max_us,
        breach_frames,
        max_breach_streak,
        any_stage_breach,
        compliance_permille,
    );

    let sla_verdict = match explicit_verdict {
        Some(v) => match (v, has_breach) {
            (UiLatencySlaVerdict::Compliant | UiLatencySlaVerdict::MarginTight, false) => v,
            (UiLatencySlaVerdict::Breached | UiLatencySlaVerdict::ChronicBreach, true) => v,
            _ => derived_verdict,
        },
        None => derived_verdict,
    };
    let recommended_action = explicit_action.unwrap_or(derived_action);

    let (worst_offender_idx, worst_offender_stage) = match explicit_offender_idx {
        Some(idx) if (idx as usize) < stages.len() => {
            let tag = stages[idx as usize].tag.clone();
            (Some(idx), tag)
        }
        _ => {
            if let Some(ref name) = explicit_offender_stage
                && !name.trim().is_empty()
                && let Some(pos) = stages.iter().position(|s| s.tag == name.trim())
            {
                (Some(pos as u64), stages[pos].tag.clone())
            } else {
                pick_worst_offender(&stages)
            }
        }
    };

    let passed = reachable
        && matches!(
            sla_verdict,
            UiLatencySlaVerdict::Compliant | UiLatencySlaVerdict::MarginTight
        );
    let verdict = if passed {
        "PASS".to_owned()
    } else {
        "FAIL".to_owned()
    };

    UiMaxLatencySlaBoardSummary {
        board,
        url,
        reachable,
        source,
        measured: source == UiMaxLatencySlaSource::Measured,
        passed,
        verdict,
        sla_verdict,
        recommended_action,
        loop_max_budget_us,
        window_samples: window_samples.max(frames),
        windows_completed,
        compliance_permille,
        lifetime_compliance_permille,
        frames,
        breach_frames,
        lifetime_frames,
        lifetime_breach_frames,
        loop_window_max_us,
        loop_lifetime_max_us,
        loop_worst_excess_us,
        max_breach_streak,
        clean_streak,
        worst_offender_idx,
        worst_offender_stage,
        stages,
    }
}

fn json_u64(val: &Value, key: &str) -> Option<u64> {
    val.get(key).and_then(|v| {
        v.as_u64().or_else(|| {
            v.as_f64()
                .filter(|f| f.is_finite() && *f >= 0.0)
                .map(|f| f.round() as u64)
        })
    })
}

fn http_get_raw(
    ip: IpAddr,
    host: &str,
    port: u16,
    path: &str,
    timeout: Duration,
) -> Result<(u16, Vec<u8>), EspError> {
    let addr = SocketAddr::new(ip, port);
    let mut stream = TcpStream::connect_timeout(&addr, timeout)
        .map_err(|err| EspError::Io(format!("connecting to {addr}{path}: {err}")))?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));

    let host_hdr = if port == 80 {
        host.to_owned()
    } else {
        format!("{host}:{port}")
    };
    let req = format!(
        "GET {path} HTTP/1.1\r\nHost: {host_hdr}\r\nAccept: application/json, text/plain\r\nConnection: close\r\n\r\n"
    );
    stream
        .write_all(req.as_bytes())
        .map_err(|err| EspError::Io(format!("sending GET {path}: {err}")))?;

    let mut raw = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                if raw.len().saturating_add(n) > MAX_HTTP_BODY_BYTES {
                    return Err(EspError::Io(format!(
                        "{path} response exceeded {MAX_HTTP_BODY_BYTES} bytes"
                    )));
                }
                raw.extend_from_slice(&chunk[..n]);
            }
            Err(err)
                if matches!(
                    err.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                if raw.is_empty() {
                    return Err(EspError::Io(format!("reading {path}: {err}")));
                }
                break;
            }
            Err(err) => return Err(EspError::Io(format!("reading {path}: {err}"))),
        }
    }

    let hdr_end = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| EspError::Io(format!("malformed HTTP response from {path}")))?;
    let header_text = String::from_utf8_lossy(&raw[..hdr_end]);
    let status = header_text
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse::<u16>().ok())
        .ok_or_else(|| EspError::Io(format!("missing HTTP status line from {path}")))?;
    let body = raw[hdr_end + 4..].to_vec();
    Ok((status, body))
}

fn http_get_json(
    ip: IpAddr,
    host: &str,
    port: u16,
    path: &str,
    timeout: Duration,
) -> Option<Value> {
    let (status, body) = http_get_raw(ip, host, port, path, timeout).ok()?;
    if !(200..=299).contains(&status) {
        return None;
    }
    serde_json::from_slice::<Value>(&body).ok()
}

fn parse_measured_sla_payload(
    board: &str,
    url: &str,
    val: &Value,
    budget_override_us: Option<u64>,
) -> Option<UiMaxLatencySlaBoardSummary> {
    let obj = val.as_object()?;
    if !obj.contains_key("verdict") && !obj.contains_key("stages") {
        return None;
    }

    let explicit_verdict = obj
        .get("verdict")
        .and_then(Value::as_str)
        .and_then(UiLatencySlaVerdict::parse);
    let explicit_action = obj
        .get("recommended_action")
        .or_else(|| obj.get("action"))
        .and_then(Value::as_str)
        .and_then(UiLatencySlaAction::parse);

    let loop_max_budget_us = json_u64(val, "loop_max_budget_us")
        .filter(|&b| b > 0)
        .or(budget_override_us)
        .unwrap_or(DEFAULT_LOOP_MAX_BUDGET_US);

    let window_samples = json_u64(val, "window_samples").unwrap_or(120);
    let windows_completed = json_u64(val, "windows_completed").unwrap_or(0);
    let frames = json_u64(val, "frames").unwrap_or(window_samples).max(1);
    let breach_frames = json_u64(val, "breach_frames").unwrap_or(0);
    let lifetime_frames = json_u64(val, "lifetime_frames").unwrap_or(frames);
    let lifetime_breach_frames = json_u64(val, "lifetime_breach_frames").unwrap_or(breach_frames);
    let loop_window_max_us = json_u64(val, "loop_window_max_us").unwrap_or(0);
    let loop_lifetime_max_us = json_u64(val, "loop_lifetime_max_us").unwrap_or(loop_window_max_us);
    let max_breach_streak = json_u64(val, "max_breach_streak").unwrap_or(0);
    let clean_streak = json_u64(val, "clean_streak").unwrap_or(0);
    let explicit_offender_idx = obj.get("worst_offender_idx").and_then(Value::as_u64);
    let explicit_offender_stage = obj
        .get("worst_offender_stage")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);

    let mut stages = Vec::new();
    if let Some(arr) = obj.get("stages").and_then(Value::as_array) {
        for (idx, item) in arr.iter().enumerate() {
            let tag = item
                .get("tag")
                .or_else(|| item.get("name"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let max_budget_us = json_u64(item, "max_budget_us").unwrap_or(0);
            let window_max_us = json_u64(item, "window_max_us").unwrap_or(0);
            let lifetime_max_us = json_u64(item, "lifetime_max_us").unwrap_or(window_max_us);
            let breach_count = json_u64(item, "breach_count").unwrap_or(0);
            let lifetime_breach_count =
                json_u64(item, "lifetime_breach_count").unwrap_or(breach_count);
            let consecutive_breach_streak =
                json_u64(item, "consecutive_breach_streak").unwrap_or(0);
            let worst_breach_excess_us = json_u64(item, "worst_breach_excess_us").unwrap_or(0);
            stages.push(UiLatencySlaStage {
                idx: json_u64(item, "idx").unwrap_or(idx as u64),
                tag,
                max_budget_us,
                window_max_us,
                lifetime_max_us,
                breach_count,
                lifetime_breach_count,
                consecutive_breach_streak,
                worst_breach_excess_us,
            });
        }
    }

    Some(normalize_sla_board(
        board.to_owned(),
        url.to_owned(),
        true,
        UiMaxLatencySlaSource::Measured,
        loop_max_budget_us,
        window_samples,
        windows_completed,
        frames,
        breach_frames,
        lifetime_frames,
        lifetime_breach_frames,
        loop_window_max_us,
        loop_lifetime_max_us,
        max_breach_streak,
        clean_streak,
        stages,
        explicit_verdict,
        explicit_action,
        explicit_offender_idx,
        explicit_offender_stage,
    ))
}

#[derive(Default)]
struct SpikeLogSummary {
    total_spikes: u64,
    breach_spikes: u64,
    max_breach_streak: u64,
    loop_max_us: u64,
    capture_max_us: u64,
    det_max_us: u64,
    pose_max_us: u64,
    tx_max_us: u64,
    capture_breaches: u64,
    det_breaches: u64,
    pose_breaches: u64,
    tx_breaches: u64,
}

fn parse_kv_u64(line: &str, keys: &[&str]) -> Option<u64> {
    for token in line.split(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | '{' | '}')) {
        let Some((k, v)) = token.split_once('=') else {
            continue;
        };
        let key_clean = k.trim().trim_matches('"');
        if keys.contains(&key_clean) {
            let digits: String = v
                .trim()
                .trim_matches('"')
                .chars()
                .take_while(char::is_ascii_digit)
                .collect();
            if let Ok(parsed) = digits.parse::<u64>() {
                return Some(parsed);
            }
        }
    }
    None
}

#[derive(Clone, Copy)]
struct DerivedStageBudgets {
    loop_us: u64,
    cap_us: u64,
    det_us: u64,
    pose_us: u64,
    tx_us: u64,
}

#[derive(Clone, Copy)]
struct SpikeSampleUs {
    loop_us: u64,
    cap_us: u64,
    det_us: u64,
    pose_us: u64,
    tx_us: u64,
}

fn record_spike_sample(
    out: &mut SpikeLogSummary,
    cur_streak: &mut u64,
    budgets: DerivedStageBudgets,
    sample: SpikeSampleUs,
) {
    out.total_spikes = out.total_spikes.saturating_add(1);
    out.loop_max_us = out.loop_max_us.max(sample.loop_us);
    out.capture_max_us = out.capture_max_us.max(sample.cap_us);
    out.det_max_us = out.det_max_us.max(sample.det_us);
    out.pose_max_us = out.pose_max_us.max(sample.pose_us);
    out.tx_max_us = out.tx_max_us.max(sample.tx_us);

    if budgets.cap_us > 0 && sample.cap_us > budgets.cap_us {
        out.capture_breaches = out.capture_breaches.saturating_add(1);
    }
    if budgets.det_us > 0 && sample.det_us > budgets.det_us {
        out.det_breaches = out.det_breaches.saturating_add(1);
    }
    if budgets.pose_us > 0 && sample.pose_us > budgets.pose_us {
        out.pose_breaches = out.pose_breaches.saturating_add(1);
    }
    if budgets.tx_us > 0 && sample.tx_us > budgets.tx_us {
        out.tx_breaches = out.tx_breaches.saturating_add(1);
    }

    if budgets.loop_us > 0 && sample.loop_us > budgets.loop_us {
        out.breach_spikes = out.breach_spikes.saturating_add(1);
        *cur_streak = cur_streak.saturating_add(1);
        out.max_breach_streak = out.max_breach_streak.max(*cur_streak);
    } else {
        *cur_streak = 0;
    }
}

fn parse_loop_spike_logs(body: &[u8], budgets: DerivedStageBudgets) -> SpikeLogSummary {
    let mut out = SpikeLogSummary::default();
    let mut cur_streak = 0u64;

    if let Ok(val) = serde_json::from_slice::<Value>(body) {
        let items: Vec<&Value> = match &val {
            Value::Array(arr) => arr.iter().collect(),
            Value::Object(map) => map
                .get("entries")
                .or_else(|| map.get("logs"))
                .or_else(|| map.get("lines"))
                .and_then(Value::as_array)
                .map(|arr| arr.iter().collect())
                .unwrap_or_default(),
            _ => Vec::new(),
        };
        for item in items {
            if let Some(s) = item.as_str() {
                if s.contains("loop_spike") {
                    let cap_us = parse_kv_u64(s, &["cap_us", "capture_us"]).unwrap_or(0);
                    let det_us = parse_kv_u64(s, &["det_us", "detect_us"]).unwrap_or(0);
                    let pose_us = parse_kv_u64(s, &["pose_us"]).unwrap_or(0);
                    let tx_us = parse_kv_u64(s, &["tx_us", "net_us"]).unwrap_or(0);
                    let loop_us = parse_kv_u64(s, &["total_us", "loop_us", "frame_us"])
                        .unwrap_or(cap_us + det_us + pose_us + tx_us);
                    record_spike_sample(
                        &mut out,
                        &mut cur_streak,
                        budgets,
                        SpikeSampleUs {
                            loop_us,
                            cap_us,
                            det_us,
                            pose_us,
                            tx_us,
                        },
                    );
                } else {
                    cur_streak = 0;
                }
            } else if let Some(obj) = item.as_object() {
                let is_spike = obj
                    .get("event")
                    .or_else(|| obj.get("kind"))
                    .or_else(|| obj.get("tag"))
                    .and_then(Value::as_str)
                    .is_some_and(|s| s.eq_ignore_ascii_case("loop_spike"))
                    || obj
                        .get("msg")
                        .or_else(|| obj.get("message"))
                        .and_then(Value::as_str)
                        .is_some_and(|s| s.contains("loop_spike"));
                if is_spike {
                    let cap_us = json_u64(item, "cap_us")
                        .or_else(|| json_u64(item, "capture_us"))
                        .unwrap_or(0);
                    let det_us = json_u64(item, "det_us")
                        .or_else(|| json_u64(item, "detect_us"))
                        .unwrap_or(0);
                    let pose_us = json_u64(item, "pose_us").unwrap_or(0);
                    let tx_us = json_u64(item, "tx_us")
                        .or_else(|| json_u64(item, "net_us"))
                        .unwrap_or(0);
                    let loop_us = json_u64(item, "total_us")
                        .or_else(|| json_u64(item, "loop_us"))
                        .or_else(|| json_u64(item, "frame_us"))
                        .unwrap_or(cap_us + det_us + pose_us + tx_us);
                    record_spike_sample(
                        &mut out,
                        &mut cur_streak,
                        budgets,
                        SpikeSampleUs {
                            loop_us,
                            cap_us,
                            det_us,
                            pose_us,
                            tx_us,
                        },
                    );
                } else {
                    cur_streak = 0;
                }
            }
        }
        return out;
    }

    let text = String::from_utf8_lossy(body);
    for line in text.lines() {
        if line.contains("loop_spike") {
            let cap_us = parse_kv_u64(line, &["cap_us", "capture_us"]).unwrap_or(0);
            let det_us = parse_kv_u64(line, &["det_us", "detect_us"]).unwrap_or(0);
            let pose_us = parse_kv_u64(line, &["pose_us"]).unwrap_or(0);
            let tx_us = parse_kv_u64(line, &["tx_us", "net_us"]).unwrap_or(0);
            let loop_us = parse_kv_u64(line, &["total_us", "loop_us", "frame_us"])
                .unwrap_or(cap_us + det_us + pose_us + tx_us);
            record_spike_sample(
                &mut out,
                &mut cur_streak,
                budgets,
                SpikeSampleUs {
                    loop_us,
                    cap_us,
                    det_us,
                    pose_us,
                    tx_us,
                },
            );
        } else if !line.trim().is_empty() {
            cur_streak = 0;
        }
    }
    out
}

/// Fetches hard worst-case `MAX` latency SLA compliance from one private/loopback MCU Device UI
/// endpoint (`GET /v1/sla` with honest derivation fallback from `/v1/metrics` + `/v1/logs`).
pub fn fetch_ui_max_latency_sla(
    label: &str,
    url: &str,
    loop_max_budget_us: Option<u64>,
    timeout_ms: u64,
) -> Result<UiMaxLatencySlaBoardSummary, EspError> {
    if !(50..=30_000).contains(&timeout_ms) {
        return Err(EspError::InvalidArg(format!(
            "invalid timeout_ms {timeout_ms} (expected 50..=30000)"
        )));
    }
    let effective_budget = loop_max_budget_us.unwrap_or(DEFAULT_LOOP_MAX_BUDGET_US);
    if effective_budget == 0 {
        return Err(EspError::InvalidArg(
            "loop_max_budget_us must be > 0".into(),
        ));
    }

    let valid = validate_direct_device_http_url(url)?;
    let ip: IpAddr = valid
        .host
        .parse()
        .map_err(|_| EspError::InvalidArg(format!("invalid host IP {:?}", valid.host)))?;
    let timeout = Duration::from_millis(timeout_ms);
    let board_label = if label.trim().is_empty() {
        valid.normalized_url.clone()
    } else {
        label.trim().to_owned()
    };

    // 1. Direct firmware SLA guard (`GET /v1/sla`).
    if let Some(sla_val) = http_get_json(ip, &valid.host, valid.port, "/v1/sla", timeout)
        && let Some(measured) = parse_measured_sla_payload(
            &board_label,
            &valid.normalized_url,
            &sla_val,
            loop_max_budget_us,
        )
    {
        return Ok(measured);
    }

    // 2. Honest fallback derivation from `/v1/metrics` + `/v1/logs` (`loop_spike`).
    let metrics_val = http_get_json(ip, &valid.host, valid.port, "/v1/metrics", timeout);
    let logs_raw = http_get_raw(ip, &valid.host, valid.port, "/v1/logs", timeout)
        .ok()
        .filter(|(code, _)| (200..=299).contains(code))
        .map(|(_, body)| body);

    let reachable = metrics_val.is_some() || logs_raw.is_some();
    if !reachable {
        return Ok(normalize_sla_board(
            board_label,
            valid.normalized_url,
            false,
            UiMaxLatencySlaSource::Derived,
            effective_budget,
            1,
            0,
            1,
            1,
            1,
            1,
            effective_budget.saturating_add(1),
            effective_budget.saturating_add(1),
            1,
            0,
            vec![UiLatencySlaStage {
                idx: 0,
                tag: "loop".to_owned(),
                max_budget_us: effective_budget,
                window_max_us: effective_budget.saturating_add(1),
                lifetime_max_us: effective_budget.saturating_add(1),
                breach_count: 1,
                lifetime_breach_count: 1,
                consecutive_breach_streak: 1,
                worst_breach_excess_us: 1,
            }],
            Some(UiLatencySlaVerdict::Breached),
            Some(UiLatencySlaAction::StepDownMode),
            Some(0),
            Some("loop".to_owned()),
        ));
    }

    let vision = metrics_val
        .as_ref()
        .and_then(|m| m.get("vision"))
        .or(metrics_val.as_ref());

    let metrics_frames = vision
        .and_then(|v| json_u64(v, "frames_total").or_else(|| json_u64(v, "frames")))
        .or_else(|| {
            metrics_val
                .as_ref()
                .and_then(|m| json_u64(m, "frames_total"))
        })
        .unwrap_or(0);
    let metrics_det_max = vision
        .and_then(|v| json_u64(v, "det_max_us").or_else(|| json_u64(v, "detect_max_us")))
        .unwrap_or(0);
    let metrics_loop_max = vision
        .and_then(|v| {
            json_u64(v, "loop_max_us")
                .or_else(|| json_u64(v, "total_max_us"))
                .or_else(|| json_u64(v, "det_max_us"))
                .or_else(|| json_u64(v, "det_avg_us"))
        })
        .unwrap_or(metrics_det_max);
    let metrics_cap_max = vision
        .and_then(|v| json_u64(v, "capture_max_us").or_else(|| json_u64(v, "cap_max_us")))
        .unwrap_or(0);
    let metrics_pose_max = vision.and_then(|v| json_u64(v, "pose_max_us")).unwrap_or(0);
    let metrics_tx_max = vision
        .and_then(|v| json_u64(v, "tx_max_us").or_else(|| json_u64(v, "net_max_us")))
        .unwrap_or(0);
    let metrics_overruns = vision
        .and_then(|v| json_u64(v, "deadline_overruns"))
        .unwrap_or(0);

    // Proportional stage budgets derived from `effective_budget`.
    let det_budget_us = ((effective_budget * 85) / 100).max(1);
    let cap_budget_us = ((effective_budget * 30) / 100).max(1);
    let pose_budget_us = ((effective_budget * 25) / 100).max(1);
    let tx_budget_us = ((effective_budget * 20) / 100).max(1);

    let budgets = DerivedStageBudgets {
        loop_us: effective_budget,
        cap_us: cap_budget_us,
        det_us: det_budget_us,
        pose_us: pose_budget_us,
        tx_us: tx_budget_us,
    };
    let spikes = logs_raw
        .as_deref()
        .map(|body| parse_loop_spike_logs(body, budgets))
        .unwrap_or_default();

    let loop_window_max_us = metrics_loop_max.max(spikes.loop_max_us);
    let det_window_max_us = metrics_det_max.max(spikes.det_max_us);
    let cap_window_max_us = metrics_cap_max.max(spikes.capture_max_us);
    let pose_window_max_us = metrics_pose_max.max(spikes.pose_max_us);
    let tx_window_max_us = metrics_tx_max.max(spikes.tx_max_us);

    let frames = metrics_frames.max(spikes.total_spikes).max(1);
    let breach_frames = spikes
        .breach_spikes
        .max(metrics_overruns)
        .max(u64::from(loop_window_max_us > effective_budget))
        .min(frames);
    let max_breach_streak = spikes
        .max_breach_streak
        .max(u64::from(breach_frames > 0))
        .min(breach_frames);
    let clean_streak = if breach_frames == 0 { frames } else { 0 };

    let mut stages = Vec::new();
    if cap_window_max_us > 0 {
        let bc = if cap_window_max_us > cap_budget_us {
            spikes.capture_breaches.max(1).min(frames)
        } else {
            0
        };
        stages.push(UiLatencySlaStage {
            idx: stages.len() as u64,
            tag: "capture".to_owned(),
            max_budget_us: cap_budget_us,
            window_max_us: cap_window_max_us,
            lifetime_max_us: cap_window_max_us,
            breach_count: bc,
            lifetime_breach_count: bc,
            consecutive_breach_streak: bc.min(max_breach_streak.max(u64::from(bc > 0))),
            worst_breach_excess_us: cap_window_max_us.saturating_sub(cap_budget_us),
        });
    }
    if det_window_max_us > 0 {
        let bc = if det_window_max_us > det_budget_us {
            spikes.det_breaches.max(1).min(frames)
        } else {
            0
        };
        stages.push(UiLatencySlaStage {
            idx: stages.len() as u64,
            tag: "det".to_owned(),
            max_budget_us: det_budget_us,
            window_max_us: det_window_max_us,
            lifetime_max_us: det_window_max_us,
            breach_count: bc,
            lifetime_breach_count: bc,
            consecutive_breach_streak: bc.min(max_breach_streak.max(u64::from(bc > 0))),
            worst_breach_excess_us: det_window_max_us.saturating_sub(det_budget_us),
        });
    }
    if pose_window_max_us > 0 {
        let bc = if pose_window_max_us > pose_budget_us {
            spikes.pose_breaches.max(1).min(frames)
        } else {
            0
        };
        stages.push(UiLatencySlaStage {
            idx: stages.len() as u64,
            tag: "pose".to_owned(),
            max_budget_us: pose_budget_us,
            window_max_us: pose_window_max_us,
            lifetime_max_us: pose_window_max_us,
            breach_count: bc,
            lifetime_breach_count: bc,
            consecutive_breach_streak: bc.min(max_breach_streak.max(u64::from(bc > 0))),
            worst_breach_excess_us: pose_window_max_us.saturating_sub(pose_budget_us),
        });
    }
    if tx_window_max_us > 0 {
        let bc = if tx_window_max_us > tx_budget_us {
            spikes.tx_breaches.max(1).min(frames)
        } else {
            0
        };
        stages.push(UiLatencySlaStage {
            idx: stages.len() as u64,
            tag: "tx".to_owned(),
            max_budget_us: tx_budget_us,
            window_max_us: tx_window_max_us,
            lifetime_max_us: tx_window_max_us,
            breach_count: bc,
            lifetime_breach_count: bc,
            consecutive_breach_streak: bc.min(max_breach_streak.max(u64::from(bc > 0))),
            worst_breach_excess_us: tx_window_max_us.saturating_sub(tx_budget_us),
        });
    }

    // Always include overall `loop` stage when no sub-stages exist or when loop exceeded budget
    // without an individual sub-stage exceeding its proportional budget.
    let sub_stage_breached = stages.iter().any(|s| s.breach_count > 0);
    if stages.is_empty() || (loop_window_max_us > effective_budget && !sub_stage_breached) {
        let bc = if loop_window_max_us > effective_budget {
            breach_frames.max(1).min(frames)
        } else {
            0
        };
        stages.push(UiLatencySlaStage {
            idx: stages.len() as u64,
            tag: "loop".to_owned(),
            max_budget_us: effective_budget,
            window_max_us: loop_window_max_us,
            lifetime_max_us: loop_window_max_us,
            breach_count: bc,
            lifetime_breach_count: bc,
            consecutive_breach_streak: bc.min(max_breach_streak.max(u64::from(bc > 0))),
            worst_breach_excess_us: loop_window_max_us.saturating_sub(effective_budget),
        });
    }

    Ok(normalize_sla_board(
        board_label,
        valid.normalized_url,
        true,
        UiMaxLatencySlaSource::Derived,
        effective_budget,
        frames,
        u64::from(frames >= 120),
        frames,
        breach_frames,
        frames,
        breach_frames,
        loop_window_max_us,
        loop_window_max_us,
        max_breach_streak,
        clean_streak,
        stages,
        None,
        None,
        None,
        None,
    ))
}

/// Fetches hard worst-case `MAX` latency SLA compliance across a fleet of private/loopback MCU
/// Device UI targets in parallel.
pub fn fetch_fleet_ui_max_latency_sla(
    targets: &[(String, String)],
    loop_max_budget_us: Option<u64>,
    timeout_ms: u64,
) -> Result<UiMaxLatencySlaReport, EspError> {
    if targets.is_empty() {
        return Err(EspError::InvalidArg(
            "at least one Device UI target URL is required".into(),
        ));
    }
    let effective_budget = loop_max_budget_us.unwrap_or(DEFAULT_LOOP_MAX_BUDGET_US);
    if effective_budget == 0 {
        return Err(EspError::InvalidArg(
            "loop_max_budget_us must be > 0".into(),
        ));
    }

    // Validate all URLs fail-closed before spawning any probe threads.
    let mut validated = Vec::with_capacity(targets.len());
    for (label, url) in targets {
        let valid = validate_direct_device_http_url(url)?;
        validated.push((label.clone(), valid.normalized_url));
    }

    let boards: Result<Vec<UiMaxLatencySlaBoardSummary>, EspError> = std::thread::scope(|scope| {
        let handles: Vec<_> = validated
            .into_iter()
            .map(|(label, url)| {
                scope.spawn(move || {
                    fetch_ui_max_latency_sla(&label, &url, loop_max_budget_us, timeout_ms)
                })
            })
            .collect();
        let mut out = Vec::with_capacity(handles.len());
        for h in handles {
            let item = h
                .join()
                .map_err(|_| EspError::Io("ui-max-latency-sla worker thread panicked".into()))??;
            out.push(item);
        }
        Ok(out)
    });
    let mut boards = boards?;
    boards.sort_by(|a, b| a.board.cmp(&b.board));

    let total_boards = boards.len();
    let passed_boards = boards.iter().filter(|b| b.passed).count();
    let failed_boards = total_boards.saturating_sub(passed_boards);
    let measured_boards = boards
        .iter()
        .filter(|b| b.source == UiMaxLatencySlaSource::Measured)
        .count();
    let derived_boards = total_boards.saturating_sub(measured_boards);

    let worst_sla_verdict = boards
        .iter()
        .map(|b| b.sla_verdict)
        .max()
        .unwrap_or(UiLatencySlaVerdict::Compliant);
    let worst_recommended_action = boards
        .iter()
        .map(|b| b.recommended_action)
        .max()
        .unwrap_or(UiLatencySlaAction::None);
    let floor_compliance_permille = boards
        .iter()
        .map(|b| b.compliance_permille)
        .fold(1_000u64, u64::min);
    let floor_lifetime_compliance_permille = boards
        .iter()
        .map(|b| b.lifetime_compliance_permille)
        .fold(1_000u64, u64::min);
    let total_frames = boards
        .iter()
        .fold(0u64, |acc, b| acc.saturating_add(b.frames));
    let total_breach_frames = boards
        .iter()
        .fold(0u64, |acc, b| acc.saturating_add(b.breach_frames));
    let total_stage_breach_count = boards.iter().fold(0u64, |acc, b| {
        let sum = b
            .stages
            .iter()
            .fold(0u64, |sacc, s| sacc.saturating_add(s.breach_count));
        acc.saturating_add(sum)
    });
    let worst_consecutive_breach_streak = boards
        .iter()
        .map(|b| {
            let st_max = b
                .stages
                .iter()
                .map(|s| s.consecutive_breach_streak)
                .max()
                .unwrap_or(0);
            b.max_breach_streak.max(st_max)
        })
        .max()
        .unwrap_or(0);
    let worst_loop_window_max_us = boards
        .iter()
        .map(|b| b.loop_window_max_us)
        .max()
        .unwrap_or(0);
    let worst_loop_excess_us = boards
        .iter()
        .map(|b| b.loop_worst_excess_us)
        .max()
        .unwrap_or(0);
    let worst_stage_excess_us = boards
        .iter()
        .flat_map(|b| b.stages.iter().map(|s| s.worst_breach_excess_us))
        .max()
        .unwrap_or(0);

    let passed = failed_boards == 0;
    let verdict = if passed {
        "PASS".to_owned()
    } else {
        "FAIL".to_owned()
    };

    Ok(UiMaxLatencySlaReport {
        format: UI_MAX_LATENCY_SLA_FORMAT.to_owned(),
        version: UI_MAX_LATENCY_SLA_VERSION,
        passed,
        verdict,
        loop_max_budget_us: effective_budget,
        total_boards,
        passed_boards,
        failed_boards,
        measured_boards,
        derived_boards,
        worst_sla_verdict,
        worst_recommended_action,
        floor_compliance_permille,
        floor_lifetime_compliance_permille,
        total_frames,
        total_breach_frames,
        total_stage_breach_count,
        worst_consecutive_breach_streak,
        worst_loop_window_max_us,
        worst_loop_excess_us,
        worst_stage_excess_us,
        boards,
    })
}

/// Renders a concise Markdown report for [`UiMaxLatencySlaReport`] (strictly omitting `min`).
#[must_use]
pub fn render_ui_max_latency_sla_table(report: &UiMaxLatencySlaReport) -> String {
    let mut md = String::new();
    let _ = writeln!(
        md,
        "### MCU Hard-MAX Latency SLA ({} · {}/{} PASS · floor {}.{}% · budget {} us · {} measured / {} derived)",
        report.verdict,
        report.passed_boards,
        report.total_boards,
        report.floor_compliance_permille / 10,
        report.floor_compliance_permille % 10,
        report.loop_max_budget_us,
        report.measured_boards,
        report.derived_boards
    );
    let _ = writeln!(md);
    let _ = writeln!(
        md,
        "| Board | Source | SLA Verdict | Action | Compliance | Loop MAX / Budget | Excess | Breaches (Streak) | Worst Offender |"
    );
    let _ = writeln!(
        md,
        "| --- | --- | --- | --- | ---: | ---: | ---: | ---: | --- |"
    );
    for b in &report.boards {
        let offender = if b.worst_offender_stage.is_empty() {
            "none".to_owned()
        } else {
            b.worst_offender_stage.clone()
        };
        let _ = writeln!(
            md,
            "| {} | {} | {} | {} | {}.{}% | {} / {} us | +{} us | {}/{} ({}) | {} |",
            b.board,
            b.source.as_str(),
            b.sla_verdict.as_str(),
            b.recommended_action.as_str(),
            b.compliance_permille / 10,
            b.compliance_permille % 10,
            b.loop_window_max_us,
            b.loop_max_budget_us,
            b.loop_worst_excess_us,
            b.breach_frames,
            b.frames,
            b.max_breach_streak,
            offender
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

    fn spawn_sla_mock(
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
                            ("measured_compliant", "/v1/sla") => (
                                "200 OK",
                                r#"{"verdict":"compliant","action":"none","loop_max_budget_us":40000,"window_samples":120,"windows_completed":3,"compliance_permille":1000,"lifetime_compliance_permille":1000,"frames":120,"breach_frames":0,"lifetime_frames":480,"lifetime_breach_frames":0,"loop_window_max_us":18400,"loop_lifetime_max_us":19200,"loop_worst_excess_us":0,"max_breach_streak":0,"clean_streak":120,"worst_offender_idx":null,"worst_offender_stage":"","stages":[{"idx":0,"name":"capture","max_budget_us":12000,"window_max_us":4200,"lifetime_max_us":4500,"breach_count":0,"lifetime_breach_count":0,"consecutive_breach_streak":0,"worst_breach_excess_us":0},{"idx":1,"name":"det","max_budget_us":30000,"window_max_us":14200,"lifetime_max_us":14900,"breach_count":0,"lifetime_breach_count":0,"consecutive_breach_streak":0,"worst_breach_excess_us":0}]}"#,
                            ),
                            ("derived_margin_tight", "/v1/metrics") => (
                                "200 OK",
                                r#"{"vision":{"frames_total":120,"loop_max_us":36000,"det_max_us":29000}}"#,
                            ),
                            ("derived_chronic_breach", "/v1/metrics") => (
                                "200 OK",
                                r#"{"vision":{"frames_total":100,"loop_max_us":51000,"det_max_us":39000}}"#,
                            ),
                            ("derived_chronic_breach", "/v1/logs") => (
                                "200 OK",
                                concat!(
                                    "loop_spike cap_us=8000 det_us=36000 pose_us=2000 total_us=46000\n",
                                    "loop_spike cap_us=8500 det_us=38000 pose_us=2500 total_us=49000\n",
                                    "loop_spike cap_us=9000 det_us=39000 pose_us=3000 total_us=51000\n"
                                ),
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
        (addr, stop, handle)
    }

    #[test]
    fn inspects_measured_margin_tight_and_chronic_breach_omitting_min() {
        // 1. Public IP rejected fail-closed.
        assert!(fetch_ui_max_latency_sla("pub", "http://8.8.8.8/", None, 500).is_err());

        let (m_addr, m_stop, m_srv) = spawn_sla_mock("measured_compliant");
        let (t_addr, t_stop, t_srv) = spawn_sla_mock("derived_margin_tight");
        let (c_addr, c_stop, c_srv) = spawn_sla_mock("derived_chronic_breach");

        let ok_rep = fetch_fleet_ui_max_latency_sla(
            &[
                ("b_meas".into(), format!("http://{m_addr}/")),
                ("b_tight".into(), format!("http://{t_addr}/")),
            ],
            Some(DEFAULT_LOOP_MAX_BUDGET_US),
            1500,
        )
        .unwrap();
        assert!(ok_rep.passed);
        assert_eq!(ok_rep.verdict, "PASS");
        assert_eq!(ok_rep.measured_boards, 1);
        assert_eq!(ok_rep.derived_boards, 1);
        assert_eq!(ok_rep.worst_sla_verdict, UiLatencySlaVerdict::MarginTight);
        assert_eq!(ok_rep.floor_compliance_permille, 1000);
        assert_eq!(ok_rep.total_breach_frames, 0);

        let meas = ok_rep.boards.iter().find(|b| b.board == "b_meas").unwrap();
        assert_eq!(meas.source, UiMaxLatencySlaSource::Measured);
        assert_eq!(meas.sla_verdict, UiLatencySlaVerdict::Compliant);
        assert_eq!(meas.recommended_action, UiLatencySlaAction::None);

        let tight = ok_rep.boards.iter().find(|b| b.board == "b_tight").unwrap();
        assert_eq!(tight.source, UiMaxLatencySlaSource::Derived);
        assert_eq!(tight.sla_verdict, UiLatencySlaVerdict::MarginTight);
        assert_eq!(tight.recommended_action, UiLatencySlaAction::DeferTelemetry);
        assert_eq!(tight.breach_frames, 0);
        assert_eq!(tight.compliance_permille, 1000);

        let fail_rep = fetch_fleet_ui_max_latency_sla(
            &[("b_chronic".into(), format!("http://{c_addr}/"))],
            Some(DEFAULT_LOOP_MAX_BUDGET_US),
            1500,
        )
        .unwrap();

        m_stop.store(true, Ordering::Relaxed);
        t_stop.store(true, Ordering::Relaxed);
        c_stop.store(true, Ordering::Relaxed);
        m_srv.join().unwrap();
        t_srv.join().unwrap();
        c_srv.join().unwrap();

        assert!(!fail_rep.passed);
        assert_eq!(fail_rep.verdict, "FAIL");
        assert_eq!(
            fail_rep.worst_sla_verdict,
            UiLatencySlaVerdict::ChronicBreach
        );
        let cb = &fail_rep.boards[0];
        assert_eq!(cb.source, UiMaxLatencySlaSource::Derived);
        assert_eq!(cb.loop_window_max_us, 51_000);
        assert_eq!(cb.loop_worst_excess_us, 11_000);
        assert_eq!(cb.breach_frames, 3);
        assert_eq!(cb.max_breach_streak, 3);
        assert_eq!(cb.compliance_permille, 970);
        assert_eq!(cb.worst_offender_stage, "det");
        assert!(cb.worst_offender_idx.is_some());

        // Zero `min` keys in JSON and Markdown.
        for rep in [&ok_rep, &fail_rep] {
            let raw = serde_json::to_string(rep).unwrap();
            assert!(!raw.contains("\"min") && !raw.contains("_min"));
            let md = render_ui_max_latency_sla_table(rep);
            assert!(!md.contains("| MIN") && !md.contains("min_") && !md.contains("_min"));
        }
    }
}
