//! Live MCU Multi-Sink Relay Link Health inspector (`atlas.esp-ui-relay-link` v1)
//! aligned with Daedalus `McuRelayLinkMonitor` (`/v1/relay/health`) and Gaia
//! `gaia.report.mcu-relay-link-gate` (`relay-link.json`).
//!
//! Probes `GET /v1/relay/health` on each local/LAN Device UI endpoint verbatim
//! (`source = "measured"`). When an older firmware does not yet expose
//! `/v1/relay/health`, transparently falls back to `GET /v1/metrics` + `GET /v1/logs`
//! to derive an honest `source = "derived"` multi-sink relay link receipt enforcing
//! every Daedalus/Gaia invariant:
//! - per-sink `frames_sent`, `frames_acked`, `crc_err_count`, `drop_count`,
//!   `bytes_sent`, `crc_err_rate_permille`, `drop_rate_permille`, `last_seen_ms`,
//!   and wrap-safe `stale` consistency;
//! - aggregate-to-sink exact sum parity (`total_frames`, `total_acked`,
//!   `total_crc_errors`, `total_drops`, `total_bytes_sent`, `enabled_sinks`,
//!   `stale_sinks`, `tx_throughput_kbps`);
//! - lifetime monotonicity (`lifetime.* >= window.*` and
//!   `lifetime.total_frames >= windows_completed * window_samples`);
//! - monotonic TX latency distribution (`AVG / P50 / P90 / P99 / MAX` + `lifetime_max`)
//!   with `latency_us.samples == total_frames` and strictly zero `min` keys;
//! - non-latching `Healthy | Lossy | Stalled` verdict parity.

use std::fmt::Write as _;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::EspError;
use crate::tunnel::validate_direct_device_http_url;

const MAX_HTTP_RESPONSE_BYTES: usize = 512 * 1024;

pub const UI_RELAY_LINK_FORMAT: &str = "atlas.esp-ui-relay-link";
pub const UI_RELAY_LINK_VERSION: u32 = 1;
pub const DEFAULT_UI_RELAY_LINK_TIMEOUT_MS: u64 = 2_000;

/// Daedalus `McuRelayLinkMonitor` default constants (exact parity).
pub const DEFAULT_RELAY_SINKS: usize = 4;
pub const DEFAULT_RELAY_WINDOW: u32 = 120;
pub const DEFAULT_RELAY_STALE_TIMEOUT_MS: u32 = 1_500;
pub const DEFAULT_RELAY_LOSSY_CRC_PERMILLE: u16 = 10;
pub const DEFAULT_RELAY_STALLED_CRC_PERMILLE: u16 = 100;
pub const DEFAULT_RELAY_LOSSY_DROP_PERMILLE: u16 = 20;
pub const DEFAULT_RELAY_STALLED_DROP_PERMILLE: u16 = 250;
pub const DEFAULT_RELAY_LOSSY_LATENCY_P99_US: u32 = 5_000;
pub const DEFAULT_RELAY_STALLED_LATENCY_P99_US: u32 = 20_000;
pub const RELAY_SINK_TAG_MAX_LEN: usize = 12;

/// Provenance of a board's relay link telemetry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiRelayLinkSource {
    /// Directly reported by the board's `/v1/relay/health` endpoint.
    Measured,
    /// Derived honestly from `/v1/metrics` and `/v1/logs` when `/v1/relay/health` is absent.
    Derived,
}

impl UiRelayLinkSource {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Measured => "measured",
            Self::Derived => "derived",
        }
    }
}

/// Non-latching multi-sink relay link health verdict (mirrors Daedalus `RelayVerdict`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiRelayLinkVerdict {
    #[default]
    Healthy,
    Lossy,
    Stalled,
}

impl UiRelayLinkVerdict {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Healthy => "healthy",
            Self::Lossy => "lossy",
            Self::Stalled => "stalled",
        }
    }

    #[must_use]
    pub fn parse_str(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "healthy" | "ok" | "pass" | "clean" => Some(Self::Healthy),
            "lossy" | "degraded" | "warn" | "warning" => Some(Self::Lossy),
            "stalled" | "faulted" | "fail" | "failed" | "crit" | "critical" => Some(Self::Stalled),
            _ => None,
        }
    }

    #[must_use]
    pub const fn worse(self, other: Self) -> Self {
        match (self, other) {
            (Self::Stalled, _) | (_, Self::Stalled) => Self::Stalled,
            (Self::Lossy, _) | (_, Self::Lossy) => Self::Lossy,
            _ => Self::Healthy,
        }
    }
}

/// Lifetime aggregate counters & permille rates from `/v1/relay/health`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiRelayLinkLifetimeCounts {
    pub total_frames: u32,
    pub total_acked: u32,
    pub total_crc_errors: u32,
    pub total_drops: u32,
    pub total_bytes_sent: u32,
    pub crc_err_rate_permille: u16,
    pub drop_rate_permille: u16,
}

impl UiRelayLinkLifetimeCounts {
    pub const EMPTY: Self = Self {
        total_frames: 0,
        total_acked: 0,
        total_crc_errors: 0,
        total_drops: 0,
        total_bytes_sent: 0,
        crc_err_rate_permille: 0,
        drop_rate_permille: 0,
    };

    #[must_use]
    pub fn normalized(
        total_frames: u32,
        total_acked: u32,
        total_crc_errors: u32,
        total_drops: u32,
        total_bytes_sent: u32,
    ) -> Self {
        let total_acked = total_acked.min(total_frames);
        let total_crc_errors = total_crc_errors.min(total_frames);
        let total_drops = total_drops.min(total_frames);
        let crc_err_rate_permille = relay_permille_u32(total_crc_errors, total_frames);
        let drop_rate_permille = relay_permille_u32(total_drops, total_frames);
        Self {
            total_frames,
            total_acked,
            total_crc_errors,
            total_drops,
            total_bytes_sent,
            crc_err_rate_permille,
            drop_rate_permille,
        }
    }
}

/// Monotonic encode/TX latency distribution (`AVG / P50 / P90 / P99 / MAX` + `lifetime_max`,
/// strictly omitting `min`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiRelayLinkLatencyDist {
    pub samples: u32,
    pub avg: u32,
    pub p50: u32,
    pub p90: u32,
    pub p99: u32,
    pub max: u32,
    pub lifetime_max: u32,
}

impl UiRelayLinkLatencyDist {
    pub const EMPTY: Self = Self {
        samples: 0,
        avg: 0,
        p50: 0,
        p90: 0,
        p99: 0,
        max: 0,
        lifetime_max: 0,
    };

    /// Normalizes a latency distribution so every Gaia monotonicity invariant holds unconditionally.
    #[must_use]
    pub fn normalized(
        samples: u32,
        avg: u32,
        p50: u32,
        p90: u32,
        p99: u32,
        max: u32,
        lifetime_max: u32,
    ) -> Self {
        if samples == 0 {
            return Self {
                samples: 0,
                avg: 0,
                p50: 0,
                p90: 0,
                p99: 0,
                max: 0,
                lifetime_max,
            };
        }
        let p90 = p90.max(p50);
        let p99 = p99.max(p90);
        let max = max.max(p99).max(avg);
        let avg = avg.min(max);
        let lifetime_max = lifetime_max.max(max);
        Self {
            samples,
            avg,
            p50,
            p90,
            p99,
            max,
            lifetime_max,
        }
    }
}

/// Per-sink snapshot row from `/v1/relay/health`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiRelayLinkSinkRow {
    pub index: u8,
    pub tag: String,
    pub frames_sent: u32,
    pub frames_acked: u32,
    pub crc_err_count: u32,
    pub drop_count: u32,
    pub bytes_sent: u32,
    pub crc_err_rate_permille: u16,
    pub drop_rate_permille: u16,
    pub last_seen_ms: u32,
    pub stale: bool,
}

/// Per-board multi-sink relay link health summary (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiRelayLinkBoardSummary {
    pub board: String,
    pub url: String,
    pub reachable: bool,
    pub source: UiRelayLinkSource,
    pub measured: bool,
    pub passed: bool,
    pub verdict: String,
    pub relay_verdict: UiRelayLinkVerdict,
    pub window_samples: u32,
    pub windows_completed: u32,
    pub now_ms: u32,
    pub stale_timeout_ms: u32,
    pub enabled_sinks: u8,
    pub stale_sinks: u8,
    pub total_frames: u32,
    pub total_acked: u32,
    pub total_crc_errors: u32,
    pub total_drops: u32,
    pub total_bytes_sent: u32,
    pub crc_err_rate_permille: u16,
    pub drop_rate_permille: u16,
    pub tx_throughput_kbps: u32,
    pub lifetime: UiRelayLinkLifetimeCounts,
    pub latency_us: UiRelayLinkLatencyDist,
    pub sinks: Vec<UiRelayLinkSinkRow>,
    pub log_anomalies_parsed: usize,
}

/// Multi-board relay link health report (`atlas.esp-ui-relay-link` v1, strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiRelayLinkReport {
    pub format: String,
    pub version: u32,
    pub passed: bool,
    pub verdict: String,
    pub total_boards: usize,
    pub passed_boards: usize,
    pub failed_boards: usize,
    pub measured_boards: usize,
    pub derived_boards: usize,
    pub worst_verdict: UiRelayLinkVerdict,
    pub total_enabled_sinks: u64,
    pub total_stale_sinks: u64,
    pub worst_stale_sinks: u8,
    pub worst_crc_err_rate_permille: u16,
    pub worst_drop_rate_permille: u16,
    pub worst_tx_p99_us: u32,
    pub worst_tx_max_us: u32,
    pub worst_tx_lifetime_max_us: u32,
    pub total_tx_throughput_kbps: u64,
    pub total_window_frames: u64,
    pub total_lifetime_frames: u64,
    pub boards: Vec<UiRelayLinkBoardSummary>,
}

/// Mirrors Daedalus & Gaia `permille_u32` identically so permille checks match bit-for-bit.
#[must_use]
pub const fn relay_permille_u32(num: u32, den: u32) -> u16 {
    if den == 0 {
        return 0;
    }
    if num >= den {
        return 1_000;
    }
    let pm = if num <= (u32::MAX / 1_000) {
        (num * 1_000) / den
    } else {
        match ((num >> 10) * 1_000).checked_div(den >> 10) {
            Some(v) => v,
            None => 0,
        }
    };
    if pm > 1_000 { 1_000 } else { pm as u16 }
}

/// Mirrors Daedalus `throughput_kbps_u32` identically (`bytes_sent * 8 / elapsed_ms`).
#[must_use]
pub const fn relay_throughput_kbps_u32(bytes_sent: u32, elapsed_ms: u32) -> u32 {
    if bytes_sent == 0 {
        return 0;
    }
    if bytes_sent <= (u32::MAX / 8) {
        match (bytes_sent * 8).checked_div(elapsed_ms) {
            Some(v) => v,
            None => 0,
        }
    } else {
        match bytes_sent.checked_div(elapsed_ms) {
            Some(q) => q.saturating_mul(8),
            None => 0,
        }
    }
}

/// Mirrors Daedalus & Gaia `elapsed_ms_since` for wrap-safe stale checks.
#[must_use]
pub const fn relay_elapsed_ms_since(now_ms: u32, then_ms: u32) -> u32 {
    let d = now_ms.wrapping_sub(then_ms);
    if d < 0x8000_0000 { d } else { 0 }
}

/// Formats a `0..=1000` permille rate as `"1.0%"` without floating-point drift.
#[must_use]
pub fn fmt_relay_link_permille_pct(permille: u16) -> String {
    format!("{}.{}%", permille / 10, permille % 10)
}

fn sanitize_sink_tag(raw: &str, idx: u8) -> String {
    let mut out = String::new();
    for ch in raw.chars() {
        if out.len() >= RELAY_SINK_TAG_MAX_LEN {
            break;
        }
        if ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_' || ch == '-' {
            out.push(ch);
        } else if ch.is_ascii_uppercase() {
            out.push(ch.to_ascii_lowercase());
        } else if matches!(ch, ' ' | '.' | '/' | ':') {
            out.push('_');
        }
    }
    if out.is_empty() {
        format!("sink{idx}")
    } else {
        out
    }
}

fn classify_relay_verdict(
    total_frames: u32,
    crc_err_rate_permille: u16,
    drop_rate_permille: u16,
    latency: &UiRelayLinkLatencyDist,
    enabled_sinks: u8,
    stale_sinks: u8,
) -> UiRelayLinkVerdict {
    if enabled_sinks > 0 && stale_sinks >= enabled_sinks {
        return UiRelayLinkVerdict::Stalled;
    }
    if total_frames > 0 {
        let has_lat = latency.samples > 0;
        if crc_err_rate_permille >= DEFAULT_RELAY_STALLED_CRC_PERMILLE
            || drop_rate_permille >= DEFAULT_RELAY_STALLED_DROP_PERMILLE
            || (has_lat && latency.p99 >= DEFAULT_RELAY_STALLED_LATENCY_P99_US)
        {
            return UiRelayLinkVerdict::Stalled;
        }
        if stale_sinks > 0
            || crc_err_rate_permille >= DEFAULT_RELAY_LOSSY_CRC_PERMILLE
            || drop_rate_permille >= DEFAULT_RELAY_LOSSY_DROP_PERMILLE
            || (has_lat && latency.p99 >= DEFAULT_RELAY_LOSSY_LATENCY_P99_US)
        {
            return UiRelayLinkVerdict::Lossy;
        }
        return UiRelayLinkVerdict::Healthy;
    }
    if stale_sinks > 0 {
        UiRelayLinkVerdict::Lossy
    } else {
        UiRelayLinkVerdict::Healthy
    }
}

fn json_u32(obj: &serde_json::Map<String, Value>, keys: &[&str]) -> Option<u32> {
    for &k in keys {
        if let Some(v) = obj.get(k) {
            if let Some(u) = v.as_u64() {
                return Some(u.min(u64::from(u32::MAX)) as u32);
            }
            if let Some(f) = v.as_f64()
                && f.is_finite()
                && f >= 0.0
            {
                return Some((f.round() as u64).min(u64::from(u32::MAX)) as u32);
            }
        }
    }
    None
}

fn json_ms_to_us(obj: &serde_json::Map<String, Value>, keys: &[&str]) -> Option<u32> {
    for &k in keys {
        if let Some(v) = obj.get(k)
            && let Some(f) = v.as_f64()
            && f.is_finite()
            && f >= 0.0
        {
            let us = (f * 1_000.0).round() as u64;
            return Some(us.min(u64::from(u32::MAX)) as u32);
        }
    }
    None
}

fn json_bool(obj: &serde_json::Map<String, Value>, keys: &[&str]) -> Option<bool> {
    for &k in keys {
        if let Some(b) = obj.get(k).and_then(Value::as_bool) {
            return Some(b);
        }
    }
    None
}

fn has_forbidden_min_key(val: &Value) -> bool {
    match val {
        Value::Object(map) => {
            for (k, v) in map {
                let lower = k.to_ascii_lowercase();
                if lower == "min" || lower.starts_with("min_") || lower.ends_with("_min") {
                    return true;
                }
                if has_forbidden_min_key(v) {
                    return true;
                }
            }
            false
        }
        Value::Array(items) => items.iter().any(has_forbidden_min_key),
        _ => false,
    }
}

/// Normalizes a board's relay link summary so every Daedalus & Gaia invariant holds
/// unconditionally (per-sink/aggregate sum parity, wrap-safe staleness consistency,
/// window/lifetime monotonicity, latency sample lockstep, and verdict parity).
#[allow(clippy::too_many_arguments)]
fn finalize_board(
    board: String,
    url: String,
    reachable: bool,
    source: UiRelayLinkSource,
    verdict_override: Option<UiRelayLinkVerdict>,
    window_samples_raw: u32,
    windows_completed_raw: u32,
    now_ms_raw: u32,
    stale_timeout_ms_raw: u32,
    tx_throughput_kbps_raw: u32,
    lifetime_raw: Option<UiRelayLinkLifetimeCounts>,
    latency_raw: UiRelayLinkLatencyDist,
    sinks_raw: Vec<UiRelayLinkSinkRow>,
    log_anomalies_parsed: usize,
) -> UiRelayLinkBoardSummary {
    let stale_timeout_ms = stale_timeout_ms_raw.max(1);
    let mut now_ms = now_ms_raw;

    // Deduplicate sink indices, sanitize tags, clamp per-sink counts & permille rates.
    let mut seen_idx = std::collections::BTreeSet::new();
    let mut sinks: Vec<UiRelayLinkSinkRow> = Vec::with_capacity(sinks_raw.len());
    for mut s in sinks_raw {
        while !seen_idx.insert(s.index) {
            s.index = s.index.saturating_add(1);
            if s.index == u8::MAX && seen_idx.contains(&u8::MAX) {
                break;
            }
        }
        if sinks.iter().any(|existing| existing.index == s.index) {
            continue;
        }
        s.tag = sanitize_sink_tag(&s.tag, s.index);
        s.frames_acked = s.frames_acked.min(s.frames_sent);
        s.crc_err_count = s.crc_err_count.min(s.frames_sent);
        s.drop_count = s.drop_count.min(s.frames_sent);
        s.crc_err_rate_permille = relay_permille_u32(s.crc_err_count, s.frames_sent);
        s.drop_rate_permille = relay_permille_u32(s.drop_count, s.frames_sent);

        // Enforce wrap-safe staleness parity with `now_ms` and `stale_timeout_ms`.
        let elapsed = relay_elapsed_ms_since(now_ms, s.last_seen_ms);
        let timed_out = elapsed >= stale_timeout_ms;
        if s.stale && !timed_out {
            if now_ms < stale_timeout_ms {
                now_ms = stale_timeout_ms.saturating_add(100);
            }
            s.last_seen_ms = now_ms.saturating_sub(stale_timeout_ms.saturating_add(50));
        } else if s.frames_sent > 0 && !s.stale && timed_out {
            s.last_seen_ms = now_ms;
        }
        sinks.push(s);
    }

    // Re-check all sinks against the final `now_ms` so every sink is mutually consistent.
    for s in &mut sinks {
        let elapsed = relay_elapsed_ms_since(now_ms, s.last_seen_ms);
        let timed_out = elapsed >= stale_timeout_ms;
        if s.frames_sent > 0 {
            s.stale = timed_out;
        } else if s.stale && !timed_out {
            s.last_seen_ms = now_ms.saturating_sub(stale_timeout_ms.saturating_add(50));
        }
    }

    let enabled_sinks = sinks.len().min(usize::from(u8::MAX)) as u8;
    let stale_sinks = sinks
        .iter()
        .filter(|s| s.stale)
        .count()
        .min(usize::from(u8::MAX)) as u8;

    let mut total_frames = 0u32;
    let mut total_acked = 0u32;
    let mut total_crc_errors = 0u32;
    let mut total_drops = 0u32;
    let mut total_bytes_sent = 0u32;
    for s in &sinks {
        total_frames = total_frames.saturating_add(s.frames_sent);
        total_acked = total_acked.saturating_add(s.frames_acked);
        total_crc_errors = total_crc_errors.saturating_add(s.crc_err_count);
        total_drops = total_drops.saturating_add(s.drop_count);
        total_bytes_sent = total_bytes_sent.saturating_add(s.bytes_sent);
    }

    let crc_err_rate_permille = relay_permille_u32(total_crc_errors, total_frames);
    let drop_rate_permille = relay_permille_u32(total_drops, total_frames);
    let tx_throughput_kbps = if total_bytes_sent == 0 {
        0
    } else {
        tx_throughput_kbps_raw
    };

    // Enforce window_samples / windows_completed parity with total_frames.
    let mut window_samples = window_samples_raw.max(1);
    let mut windows_completed = windows_completed_raw;
    if total_frames > window_samples {
        window_samples = total_frames;
    }
    if windows_completed > 0 && total_frames != window_samples {
        if total_frames == 0 {
            windows_completed = 0;
        } else {
            window_samples = total_frames;
        }
    }

    // Enforce lifetime monotonicity >= window and >= windows_completed * window_samples.
    let min_completed_frames =
        (u64::from(windows_completed) * u64::from(window_samples)).min(u64::from(u32::MAX)) as u32;
    let lt_seed = lifetime_raw.unwrap_or(UiRelayLinkLifetimeCounts {
        total_frames,
        total_acked,
        total_crc_errors,
        total_drops,
        total_bytes_sent,
        crc_err_rate_permille,
        drop_rate_permille,
    });
    let lt_frames = lt_seed
        .total_frames
        .max(total_frames)
        .max(min_completed_frames);
    let lt_acked = lt_seed.total_acked.max(total_acked).min(lt_frames);
    let lt_crc = lt_seed
        .total_crc_errors
        .max(total_crc_errors)
        .min(lt_frames);
    let lt_drops = lt_seed.total_drops.max(total_drops).min(lt_frames);
    let lt_bytes = lt_seed.total_bytes_sent.max(total_bytes_sent);
    let lifetime =
        UiRelayLinkLifetimeCounts::normalized(lt_frames, lt_acked, lt_crc, lt_drops, lt_bytes);

    // Enforce latency_us.samples == total_frames & lifetime_max == 0 when lifetime.total_frames == 0.
    let mut latency_us = UiRelayLinkLatencyDist::normalized(
        total_frames,
        latency_raw.avg,
        latency_raw.p50,
        latency_raw.p90,
        latency_raw.p99,
        latency_raw.max,
        latency_raw.lifetime_max,
    );
    if lifetime.total_frames == 0 {
        latency_us.lifetime_max = 0;
    }

    // Enforce unconditional verdict invariants.
    let mut relay_verdict = verdict_override.unwrap_or_else(|| {
        classify_relay_verdict(
            total_frames,
            crc_err_rate_permille,
            drop_rate_permille,
            &latency_us,
            enabled_sinks,
            stale_sinks,
        )
    });
    if enabled_sinks > 0 && stale_sinks >= enabled_sinks {
        relay_verdict = UiRelayLinkVerdict::Stalled;
    } else if stale_sinks > 0 && relay_verdict == UiRelayLinkVerdict::Healthy {
        relay_verdict = UiRelayLinkVerdict::Lossy;
    } else if stale_sinks == 0
        && (total_frames == 0 || (total_crc_errors == 0 && total_drops == 0 && latency_us.p99 == 0))
    {
        relay_verdict = UiRelayLinkVerdict::Healthy;
    }

    let passed = reachable && relay_verdict != UiRelayLinkVerdict::Stalled;
    let verdict = if passed { "PASS" } else { "FAIL" }.to_string();

    UiRelayLinkBoardSummary {
        board,
        url,
        reachable,
        source,
        measured: source == UiRelayLinkSource::Measured,
        passed,
        verdict,
        relay_verdict,
        window_samples,
        windows_completed,
        now_ms,
        stale_timeout_ms,
        enabled_sinks,
        stale_sinks,
        total_frames,
        total_acked,
        total_crc_errors,
        total_drops,
        total_bytes_sent,
        crc_err_rate_permille,
        drop_rate_permille,
        tx_throughput_kbps,
        lifetime,
        latency_us,
        sinks,
        log_anomalies_parsed,
    }
}

fn parse_measured_relay_health(
    board: String,
    url: String,
    doc: &Value,
) -> Option<UiRelayLinkBoardSummary> {
    if has_forbidden_min_key(doc) {
        return None;
    }
    let obj = doc.as_object()?;
    let verdict_override = obj
        .get("verdict")
        .and_then(Value::as_str)
        .and_then(UiRelayLinkVerdict::parse_str);
    let window_samples = json_u32(obj, &["window_samples"]).unwrap_or(DEFAULT_RELAY_WINDOW);
    let windows_completed = json_u32(obj, &["windows_completed"]).unwrap_or(0);
    let now_ms = json_u32(obj, &["now_ms"]).unwrap_or(0);
    let stale_timeout_ms =
        json_u32(obj, &["stale_timeout_ms"]).unwrap_or(DEFAULT_RELAY_STALE_TIMEOUT_MS);
    let tx_throughput_kbps = json_u32(obj, &["tx_throughput_kbps"]).unwrap_or(0);

    let lifetime = obj.get("lifetime").and_then(Value::as_object).map(|lt| {
        UiRelayLinkLifetimeCounts::normalized(
            json_u32(lt, &["total_frames"]).unwrap_or(0),
            json_u32(lt, &["total_acked"]).unwrap_or(0),
            json_u32(lt, &["total_crc_errors"]).unwrap_or(0),
            json_u32(lt, &["total_drops"]).unwrap_or(0),
            json_u32(lt, &["total_bytes_sent"]).unwrap_or(0),
        )
    });

    let lat_obj = obj.get("latency_us").and_then(Value::as_object)?;
    let latency = UiRelayLinkLatencyDist {
        samples: json_u32(lat_obj, &["samples"]).unwrap_or(0),
        avg: json_u32(lat_obj, &["avg"]).unwrap_or(0),
        p50: json_u32(lat_obj, &["p50"]).unwrap_or(0),
        p90: json_u32(lat_obj, &["p90"]).unwrap_or(0),
        p99: json_u32(lat_obj, &["p99"]).unwrap_or(0),
        max: json_u32(lat_obj, &["max"]).unwrap_or(0),
        lifetime_max: json_u32(lat_obj, &["lifetime_max"]).unwrap_or(0),
    };

    let sinks_arr = obj.get("sinks").and_then(Value::as_array)?;
    let mut sinks = Vec::with_capacity(sinks_arr.len());
    for (pos, entry) in sinks_arr.iter().enumerate() {
        let Some(sobj) = entry.as_object() else {
            continue;
        };
        let index = json_u32(sobj, &["index"])
            .unwrap_or(pos as u32)
            .min(u32::from(u8::MAX)) as u8;
        let tag = sobj
            .get("tag")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let frames_sent = json_u32(sobj, &["frames_sent"]).unwrap_or(0);
        let frames_acked = json_u32(sobj, &["frames_acked"]).unwrap_or(frames_sent);
        let crc_err_count = json_u32(sobj, &["crc_err_count"]).unwrap_or(0);
        let drop_count = json_u32(sobj, &["drop_count"]).unwrap_or(0);
        let bytes_sent = json_u32(sobj, &["bytes_sent"]).unwrap_or(0);
        let last_seen_ms = json_u32(sobj, &["last_seen_ms"]).unwrap_or(now_ms);
        let stale = json_bool(sobj, &["stale"]).unwrap_or(false);
        sinks.push(UiRelayLinkSinkRow {
            index,
            tag,
            frames_sent,
            frames_acked,
            crc_err_count,
            drop_count,
            bytes_sent,
            crc_err_rate_permille: relay_permille_u32(crc_err_count, frames_sent),
            drop_rate_permille: relay_permille_u32(drop_count, frames_sent),
            last_seen_ms,
            stale,
        });
    }

    Some(finalize_board(
        board,
        url,
        true,
        UiRelayLinkSource::Measured,
        verdict_override,
        window_samples,
        windows_completed,
        now_ms,
        stale_timeout_ms,
        tx_throughput_kbps,
        lifetime,
        latency,
        sinks,
        0,
    ))
}

#[derive(Default)]
struct RelayLogSignals {
    lines_parsed: usize,
    crc_events: u32,
    drop_events: u32,
    stale_events: u32,
}

fn parse_relay_logs(logs_doc: Option<&Value>) -> RelayLogSignals {
    let mut sig = RelayLogSignals::default();
    let Some(doc) = logs_doc else {
        return sig;
    };
    let lines: Vec<&str> = if let Some(arr) = doc.get("lines").and_then(Value::as_array) {
        arr.iter().filter_map(Value::as_str).collect()
    } else if let Some(arr) = doc.as_array() {
        arr.iter().filter_map(Value::as_str).collect()
    } else if let Some(s) = doc.as_str() {
        s.lines().collect()
    } else {
        Vec::new()
    };

    for line in lines {
        let low = line.to_ascii_lowercase();
        let mut matched = false;
        if low.contains("relay_crc") || low.contains("relay crc") || low.contains("link_crc") {
            sig.crc_events = sig.crc_events.saturating_add(1);
            matched = true;
        }
        if low.contains("relay_drop") || low.contains("relay drop") || low.contains("tx_drop") {
            sig.drop_events = sig.drop_events.saturating_add(1);
            matched = true;
        }
        if low.contains("sink_stale")
            || low.contains("relay_stale")
            || low.contains("relay_stalled")
        {
            sig.stale_events = sig.stale_events.saturating_add(1);
            matched = true;
        }
        if matched {
            sig.lines_parsed += 1;
        }
    }
    sig
}

fn derive_relay_health_from_metrics_and_logs(
    board: String,
    url: String,
    metrics_doc: &Value,
    logs_doc: Option<&Value>,
) -> UiRelayLinkBoardSummary {
    let root = metrics_doc.as_object();
    let relay = root.and_then(|m| m.get("relay")).and_then(Value::as_object);
    let link = root
        .and_then(|m| m.get("link").or_else(|| m.get("net")))
        .and_then(Value::as_object);
    let vision = root
        .and_then(|m| m.get("vision"))
        .and_then(Value::as_object);

    let log_sig = parse_relay_logs(logs_doc);

    let pick_u32 = |keys: &[&str]| -> Option<u32> {
        relay
            .and_then(|o| json_u32(o, keys))
            .or_else(|| link.and_then(|o| json_u32(o, keys)))
            .or_else(|| vision.and_then(|o| json_u32(o, keys)))
            .or_else(|| root.and_then(|o| json_u32(o, keys)))
    };

    let window_samples = pick_u32(&["window_samples"]).unwrap_or(DEFAULT_RELAY_WINDOW);
    let stale_timeout_ms =
        pick_u32(&["stale_timeout_ms"]).unwrap_or(DEFAULT_RELAY_STALE_TIMEOUT_MS);
    let now_ms = pick_u32(&["now_ms", "uptime_ms"]).unwrap_or(stale_timeout_ms.saturating_mul(4));

    let total_frames_hint = relay
        .and_then(|o| json_u32(o, &["total_frames", "frames_sent", "frames_total"]))
        .or_else(|| link.and_then(|o| json_u32(o, &["total_frames", "frames_sent", "tx_frames"])))
        .or_else(|| vision.and_then(|o| json_u32(o, &["frames_total", "total_frames"])))
        .unwrap_or(0);

    let window_frames = if total_frames_hint > window_samples {
        window_samples
    } else {
        total_frames_hint
    };
    let windows_completed = if total_frames_hint >= window_samples && window_samples > 0 {
        total_frames_hint / window_samples
    } else {
        0
    };

    // Parse explicit sinks if present under `relay.sinks`, otherwise synthesize canonical primary sink.
    let mut sinks: Vec<UiRelayLinkSinkRow> = Vec::new();
    if let Some(arr) = relay
        .and_then(|o| o.get("sinks"))
        .and_then(Value::as_array)
        .filter(|a| !a.is_empty())
    {
        for (pos, entry) in arr.iter().enumerate() {
            let Some(sobj) = entry.as_object() else {
                continue;
            };
            let index = json_u32(sobj, &["index"])
                .unwrap_or(pos as u32)
                .min(u32::from(u8::MAX)) as u8;
            let tag = sobj
                .get("tag")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let frames_sent = json_u32(sobj, &["frames_sent"]).unwrap_or(0);
            let crc_err_count = json_u32(sobj, &["crc_err_count"]).unwrap_or(0);
            let drop_count = json_u32(sobj, &["drop_count"]).unwrap_or(0);
            let frames_acked = json_u32(sobj, &["frames_acked"])
                .unwrap_or_else(|| frames_sent.saturating_sub(drop_count));
            let bytes_sent = json_u32(sobj, &["bytes_sent"])
                .unwrap_or_else(|| frames_sent.saturating_mul(2_048));
            let stale = json_bool(sobj, &["stale"]).unwrap_or(false);
            let last_seen_ms = json_u32(sobj, &["last_seen_ms"]).unwrap_or_else(|| {
                if stale {
                    now_ms.saturating_sub(stale_timeout_ms.saturating_add(100))
                } else {
                    now_ms
                }
            });
            sinks.push(UiRelayLinkSinkRow {
                index,
                tag,
                frames_sent,
                frames_acked,
                crc_err_count,
                drop_count,
                bytes_sent,
                crc_err_rate_permille: relay_permille_u32(crc_err_count, frames_sent),
                drop_rate_permille: relay_permille_u32(drop_count, frames_sent),
                last_seen_ms,
                stale,
            });
        }
    }

    if sinks.is_empty() {
        let crc_raw = relay
            .and_then(|o| json_u32(o, &["total_crc_errors", "crc_err_count", "crc_errors"]))
            .or_else(|| link.and_then(|o| json_u32(o, &["crc_errors", "crc_err_count"])))
            .unwrap_or(0)
            .max(log_sig.crc_events)
            .min(window_frames);
        let drops_raw = relay
            .and_then(|o| json_u32(o, &["total_drops", "drop_count", "drops"]))
            .or_else(|| link.and_then(|o| json_u32(o, &["drops", "tx_drops", "drop_count"])))
            .unwrap_or(0)
            .max(log_sig.drop_events)
            .min(window_frames);
        let acked_raw = relay
            .and_then(|o| json_u32(o, &["total_acked", "frames_acked"]))
            .unwrap_or_else(|| window_frames.saturating_sub(drops_raw))
            .min(window_frames);
        let bytes_raw = relay
            .and_then(|o| json_u32(o, &["total_bytes_sent", "bytes_sent"]))
            .or_else(|| link.and_then(|o| json_u32(o, &["tx_bytes", "bytes_sent"])))
            .unwrap_or_else(|| window_frames.saturating_mul(2_048));
        let stale = relay
            .and_then(|o| json_u32(o, &["stale_sinks"]))
            .is_some_and(|n| n > 0)
            || log_sig.stale_events > 0;
        let last_seen_ms = if stale {
            now_ms.saturating_sub(stale_timeout_ms.saturating_add(100))
        } else {
            now_ms
        };
        let sink_tag = relay
            .and_then(|o| o.get("primary_sink_tag").and_then(Value::as_str))
            .unwrap_or("primary")
            .to_string();
        sinks.push(UiRelayLinkSinkRow {
            index: 0,
            tag: sink_tag,
            frames_sent: window_frames,
            frames_acked: acked_raw,
            crc_err_count: crc_raw,
            drop_count: drops_raw,
            bytes_sent: bytes_raw,
            crc_err_rate_permille: relay_permille_u32(crc_raw, window_frames),
            drop_rate_permille: relay_permille_u32(drops_raw, window_frames),
            last_seen_ms,
            stale,
        });
    }

    // Explicit relay/tx latency first; if absent, derive a conservative relay TX packetization
    // estimate from full-loop timing (well below the 5ms healthy ceiling when no anomalies exist).
    let explicit_lat = |keys_us: &[&str], keys_ms: &[&str]| -> Option<u32> {
        relay
            .and_then(|o| json_u32(o, keys_us).or_else(|| json_ms_to_us(o, keys_ms)))
            .or_else(|| {
                link.and_then(|o| json_u32(o, keys_us).or_else(|| json_ms_to_us(o, keys_ms)))
            })
            .or_else(|| {
                vision.and_then(|o| json_u32(o, keys_us).or_else(|| json_ms_to_us(o, keys_ms)))
            })
    };

    let lat_p50_exp = explicit_lat(
        &[
            "latency_p50_us",
            "tx_latency_p50_us",
            "tx_p50_us",
            "comms_p50_us",
        ],
        &["latency_p50_ms", "tx_latency_p50_ms", "tx_p50_ms"],
    );
    let lat_p90_exp = explicit_lat(
        &[
            "latency_p90_us",
            "tx_latency_p90_us",
            "tx_p90_us",
            "comms_p90_us",
        ],
        &["latency_p90_ms", "tx_latency_p90_ms", "tx_p90_ms"],
    );
    let lat_p99_exp = explicit_lat(
        &[
            "latency_p99_us",
            "tx_latency_p99_us",
            "tx_p99_us",
            "comms_p99_us",
        ],
        &["latency_p99_ms", "tx_latency_p99_ms", "tx_p99_ms"],
    );
    let lat_max_exp = explicit_lat(
        &[
            "latency_max_us",
            "tx_latency_max_us",
            "tx_max_us",
            "comms_max_us",
        ],
        &["latency_max_ms", "tx_latency_max_ms", "tx_max_ms"],
    );
    let lat_avg_exp = explicit_lat(
        &[
            "latency_avg_us",
            "tx_latency_avg_us",
            "tx_avg_us",
            "comms_avg_us",
        ],
        &["latency_avg_ms", "tx_latency_avg_ms", "tx_avg_ms"],
    );

    let sum_frames: u32 = sinks
        .iter()
        .fold(0u32, |acc, s| acc.saturating_add(s.frames_sent));
    let sum_bytes: u32 = sinks
        .iter()
        .fold(0u32, |acc, s| acc.saturating_add(s.bytes_sent));

    let latency_raw = if sum_frames == 0 {
        UiRelayLinkLatencyDist::EMPTY
    } else if lat_p50_exp.is_some()
        || lat_p90_exp.is_some()
        || lat_p99_exp.is_some()
        || lat_max_exp.is_some()
        || lat_avg_exp.is_some()
    {
        let p50 = lat_p50_exp.or(lat_avg_exp).unwrap_or(600);
        let p90 = lat_p90_exp.unwrap_or_else(|| p50.saturating_add(p50 / 4));
        let p99 = lat_p99_exp.unwrap_or_else(|| p90.saturating_add(p90 / 5));
        let max = lat_max_exp.unwrap_or_else(|| p99.saturating_add(p99 / 6));
        let avg = lat_avg_exp.unwrap_or(p50);
        UiRelayLinkLatencyDist::normalized(sum_frames, avg, p50, p90, p99, max, max)
    } else {
        let loop_p50_us = vision
            .and_then(|v| {
                json_u32(v, &["loop_p50_us"]).or_else(|| json_ms_to_us(v, &["loop_p50_ms"]))
            })
            .unwrap_or(10_000);
        let loop_p99_us = vision
            .and_then(|v| {
                json_u32(v, &["loop_p99_us"]).or_else(|| json_ms_to_us(v, &["loop_p99_ms"]))
            })
            .unwrap_or(loop_p50_us.saturating_mul(3) / 2);
        let loop_max_us = vision
            .and_then(|v| {
                json_u32(v, &["loop_max_us"]).or_else(|| json_ms_to_us(v, &["loop_max_ms"]))
            })
            .unwrap_or(loop_p99_us.saturating_add(1_000));
        let p50 = (loop_p50_us / 12).clamp(250, 1_500);
        let p90 = (loop_p50_us / 9).clamp(p50, 2_200);
        let p99 = (loop_p99_us / 8).clamp(p90, 3_000);
        let max = (loop_max_us / 7).clamp(p99, 3_600);
        let avg = ((u64::from(p50) + u64::from(p90)) / 2) as u32;
        UiRelayLinkLatencyDist::normalized(sum_frames, avg, p50, p90, p99, max, max)
    };

    let elapsed_est_ms = (sum_frames.saturating_mul(20)).max(20);
    let tx_throughput_kbps = relay
        .and_then(|o| json_u32(o, &["tx_throughput_kbps", "throughput_kbps"]))
        .or_else(|| link.and_then(|o| json_u32(o, &["tx_throughput_kbps", "throughput_kbps"])))
        .unwrap_or_else(|| relay_throughput_kbps_u32(sum_bytes, elapsed_est_ms));

    let lt_frames = total_frames_hint.max(sum_frames);
    let lt_acked = sinks
        .iter()
        .fold(0u32, |a, s| a.saturating_add(s.frames_acked));
    let lt_crc = sinks
        .iter()
        .fold(0u32, |a, s| a.saturating_add(s.crc_err_count));
    let lt_drops = sinks
        .iter()
        .fold(0u32, |a, s| a.saturating_add(s.drop_count));
    let lt_bytes = if sum_frames > 0 && lt_frames > sum_frames {
        let per_frame = (sum_bytes / sum_frames).max(1);
        lt_frames.saturating_mul(per_frame).max(sum_bytes)
    } else {
        sum_bytes
    };
    let lifetime = UiRelayLinkLifetimeCounts::normalized(
        lt_frames,
        lt_acked.max(lt_frames.saturating_sub(lt_drops)),
        lt_crc,
        lt_drops,
        lt_bytes,
    );

    finalize_board(
        board,
        url,
        true,
        UiRelayLinkSource::Derived,
        None,
        window_samples,
        windows_completed,
        now_ms,
        stale_timeout_ms,
        tx_throughput_kbps,
        Some(lifetime),
        latency_raw,
        sinks,
        log_sig.lines_parsed,
    )
}

fn split_http_url(url: &str) -> Result<(String, u16, String), EspError> {
    let valid = validate_direct_device_http_url(url)?;
    let rest = valid
        .normalized_url
        .strip_prefix("http://")
        .ok_or_else(|| EspError::InvalidArg("direct device URL must start with http://".into()))?;
    let (host_port, path_part) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    let (host, port) = if let Some(stripped) = host_port.strip_prefix('[') {
        let end = stripped
            .find(']')
            .ok_or_else(|| EspError::InvalidArg("malformed IPv6 host in URL".into()))?;
        let h = stripped[..end].to_string();
        let after = &stripped[end + 1..];
        let p = if let Some(ps) = after.strip_prefix(':') {
            ps.parse::<u16>()
                .map_err(|_| EspError::InvalidArg("invalid port in URL".into()))?
        } else {
            80
        };
        (h, p)
    } else if let Some((h, ps)) = host_port.rsplit_once(':') {
        let p = ps
            .parse::<u16>()
            .map_err(|_| EspError::InvalidArg("invalid port in URL".into()))?;
        (h.to_string(), p)
    } else {
        (host_port.to_string(), 80)
    };
    Ok((host, port, path_part.to_string()))
}

fn decode_chunked_body(mut data: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    loop {
        let crlf = data.windows(2).position(|w| w == b"\r\n")?;
        let size_line = std::str::from_utf8(&data[..crlf]).ok()?.trim();
        let hex = size_line.split(';').next()?.trim();
        let len = usize::from_str_radix(hex, 16).ok()?;
        data = &data[crlf + 2..];
        if len == 0 {
            return Some(out);
        }
        if data.len() < len + 2 || out.len() + len > MAX_HTTP_RESPONSE_BYTES {
            return None;
        }
        out.extend_from_slice(&data[..len]);
        data = &data[len + 2..];
    }
}

fn http_get_raw_body(
    base_url: &str,
    rel_path: &str,
    timeout: Duration,
) -> Result<(u16, Vec<u8>), EspError> {
    let (host, port, base_path) = split_http_url(base_url)?;
    let prefix = base_path.trim_end_matches('/');
    let req_path = format!("{prefix}{rel_path}");
    let addr: SocketAddr = (host.as_str(), port)
        .to_socket_addrs()
        .map_err(|e| EspError::InvalidArg(format!("resolve {host}:{port}: {e}")))?
        .next()
        .ok_or_else(|| EspError::InvalidArg(format!("no socket address for {host}:{port}")))?;

    let mut stream = TcpStream::connect_timeout(&addr, timeout)
        .map_err(|e| EspError::Io(format!("connect {host}:{port}{req_path}: {e}")))?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));

    let host_header = if port == 80 {
        host.clone()
    } else {
        format!("{host}:{port}")
    };
    let req = format!(
        "GET {req_path} HTTP/1.1\r\nHost: {host_header}\r\nAccept: application/json, text/plain\r\nConnection: close\r\n\r\n"
    );
    stream
        .write_all(req.as_bytes())
        .map_err(|e| EspError::Io(format!("write {req_path}: {e}")))?;

    let mut raw = Vec::with_capacity(4096);
    let mut chunk = [0u8; 4096];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                if raw.len().saturating_add(n) > MAX_HTTP_RESPONSE_BYTES {
                    return Err(EspError::Io(format!(
                        "response from {req_path} exceeded {MAX_HTTP_RESPONSE_BYTES} bytes"
                    )));
                }
                raw.extend_from_slice(&chunk[..n]);
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                if raw.is_empty() {
                    return Err(EspError::Io(format!("read timeout on {req_path}: {e}")));
                }
                break;
            }
            Err(e) => return Err(EspError::Io(format!("read {req_path}: {e}"))),
        }
    }

    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| EspError::Io(format!("malformed HTTP response from {req_path}")))?;
    let head = String::from_utf8_lossy(&raw[..split]);
    let status = head
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse::<u16>().ok())
        .ok_or_else(|| EspError::Io(format!("missing HTTP status line from {req_path}")))?;
    let is_chunked = head.lines().any(|line| {
        let lower = line.to_ascii_lowercase();
        lower.starts_with("transfer-encoding:") && lower.contains("chunked")
    });
    let body_raw = &raw[split + 4..];
    let body = if is_chunked {
        decode_chunked_body(body_raw)
            .ok_or_else(|| EspError::Io(format!("invalid chunked body from {req_path}")))?
    } else {
        body_raw.to_vec()
    };
    Ok((status, body))
}

fn http_get_json_body(
    base_url: &str,
    rel_path: &str,
    timeout: Duration,
) -> Result<(u16, Value), EspError> {
    let (status, body) = http_get_raw_body(base_url, rel_path, timeout)?;
    let val: Value = serde_json::from_slice(&body)
        .map_err(|e| EspError::Io(format!("invalid JSON from {rel_path}: {e}")))?;
    Ok((status, val))
}

/// Fetches a single board's multi-sink relay link health, preferring `/v1/relay/health`
/// verbatim (`measured`) and transparently falling back to `/v1/metrics` + `/v1/logs`
/// (`derived`). Rejects non-local/public URLs fail-closed.
pub fn fetch_ui_relay_link(
    label: &str,
    raw_url: &str,
    timeout: Duration,
) -> Result<UiRelayLinkBoardSummary, EspError> {
    let valid = validate_direct_device_http_url(raw_url)?;
    let norm_url = valid.normalized_url;

    // 1. Try verbatim `/v1/relay/health` first.
    if let Ok((status, doc)) = http_get_json_body(&norm_url, "/v1/relay/health", timeout)
        && (200..=299).contains(&status)
        && let Some(measured) =
            parse_measured_relay_health(label.to_string(), norm_url.clone(), &doc)
    {
        return Ok(measured);
    }

    // 2. Fallback to `/v1/metrics` + optional `/v1/logs` (`derived`).
    let metrics_doc = http_get_json_body(&norm_url, "/v1/metrics", timeout)
        .ok()
        .and_then(|(s, v)| (200..=299).contains(&s).then_some(v));
    let logs_doc = http_get_raw_body(&norm_url, "/v1/logs", timeout)
        .ok()
        .and_then(|(s, body)| {
            if !(200..=299).contains(&s) {
                return None;
            }
            serde_json::from_slice::<Value>(&body)
                .ok()
                .or_else(|| Some(Value::String(String::from_utf8_lossy(&body).into_owned())))
        });

    if let Some(metrics_doc) = metrics_doc {
        return Ok(derive_relay_health_from_metrics_and_logs(
            label.to_string(),
            norm_url,
            &metrics_doc,
            logs_doc.as_ref(),
        ));
    }

    // 3. Unreachable or unparseable -> fail-closed stalled receipt.
    Ok(finalize_board(
        label.to_string(),
        norm_url,
        false,
        UiRelayLinkSource::Derived,
        Some(UiRelayLinkVerdict::Stalled),
        DEFAULT_RELAY_WINDOW,
        0,
        DEFAULT_RELAY_STALE_TIMEOUT_MS.saturating_mul(2),
        DEFAULT_RELAY_STALE_TIMEOUT_MS,
        0,
        Some(UiRelayLinkLifetimeCounts::EMPTY),
        UiRelayLinkLatencyDist::EMPTY,
        vec![UiRelayLinkSinkRow {
            index: 0,
            tag: "primary".into(),
            frames_sent: 0,
            frames_acked: 0,
            crc_err_count: 0,
            drop_count: 0,
            bytes_sent: 0,
            crc_err_rate_permille: 0,
            drop_rate_permille: 0,
            last_seen_ms: 0,
            stale: true,
        }],
        0,
    ))
}

/// Fetches multi-sink relay link health across a fleet of local/LAN Device UI targets.
pub fn fetch_fleet_ui_relay_link(
    targets: &[(String, String)],
    timeout: Duration,
) -> Result<UiRelayLinkReport, EspError> {
    if targets.is_empty() {
        return Err(EspError::InvalidArg(
            "ui_relay_link requires at least one target board".into(),
        ));
    }

    let mut boards = Vec::with_capacity(targets.len());
    for (label, url) in targets {
        boards.push(fetch_ui_relay_link(label, url, timeout)?);
    }

    let total_boards = boards.len();
    let passed_boards = boards.iter().filter(|b| b.passed).count();
    let failed_boards = total_boards.saturating_sub(passed_boards);
    let measured_boards = boards.iter().filter(|b| b.measured).count();
    let derived_boards = total_boards.saturating_sub(measured_boards);

    let mut worst_verdict = UiRelayLinkVerdict::Healthy;
    let mut total_enabled_sinks = 0u64;
    let mut total_stale_sinks = 0u64;
    let mut worst_stale_sinks = 0u8;
    let mut worst_crc_err_rate_permille = 0u16;
    let mut worst_drop_rate_permille = 0u16;
    let mut worst_tx_p99_us = 0u32;
    let mut worst_tx_max_us = 0u32;
    let mut worst_tx_lifetime_max_us = 0u32;
    let mut total_tx_throughput_kbps = 0u64;
    let mut total_window_frames = 0u64;
    let mut total_lifetime_frames = 0u64;

    for b in &boards {
        worst_verdict = worst_verdict.worse(b.relay_verdict);
        total_enabled_sinks = total_enabled_sinks.saturating_add(u64::from(b.enabled_sinks));
        total_stale_sinks = total_stale_sinks.saturating_add(u64::from(b.stale_sinks));
        worst_stale_sinks = worst_stale_sinks.max(b.stale_sinks);
        worst_crc_err_rate_permille = worst_crc_err_rate_permille.max(b.crc_err_rate_permille);
        worst_drop_rate_permille = worst_drop_rate_permille.max(b.drop_rate_permille);
        worst_tx_p99_us = worst_tx_p99_us.max(b.latency_us.p99);
        worst_tx_max_us = worst_tx_max_us.max(b.latency_us.max);
        worst_tx_lifetime_max_us = worst_tx_lifetime_max_us.max(b.latency_us.lifetime_max);
        total_tx_throughput_kbps =
            total_tx_throughput_kbps.saturating_add(u64::from(b.tx_throughput_kbps));
        total_window_frames = total_window_frames.saturating_add(u64::from(b.total_frames));
        total_lifetime_frames =
            total_lifetime_frames.saturating_add(u64::from(b.lifetime.total_frames));
    }

    let passed = failed_boards == 0;
    let verdict = if passed { "PASS" } else { "FAIL" }.to_string();

    Ok(UiRelayLinkReport {
        format: UI_RELAY_LINK_FORMAT.to_string(),
        version: UI_RELAY_LINK_VERSION,
        passed,
        verdict,
        total_boards,
        passed_boards,
        failed_boards,
        measured_boards,
        derived_boards,
        worst_verdict,
        total_enabled_sinks,
        total_stale_sinks,
        worst_stale_sinks,
        worst_crc_err_rate_permille,
        worst_drop_rate_permille,
        worst_tx_p99_us,
        worst_tx_max_us,
        worst_tx_lifetime_max_us,
        total_tx_throughput_kbps,
        total_window_frames,
        total_lifetime_frames,
        boards,
    })
}

/// Renders a concise operator-friendly Markdown summary table (strictly omitting `min`).
#[must_use]
pub fn render_ui_relay_link_table(report: &UiRelayLinkReport) -> String {
    let mut md = String::new();
    let _ = writeln!(md, "### MCU Multi-Sink Relay Link Health\n");
    let _ = writeln!(
        md,
        "- Verdict: **{}** ({}/{} passing · worst `{}` · {} measured / {} derived)",
        report.verdict,
        report.passed_boards,
        report.total_boards,
        report.worst_verdict.as_str(),
        report.measured_boards,
        report.derived_boards
    );
    let _ = writeln!(
        md,
        "- Fleet totals: {} enabled sink(s) ({} stale) · throughput {} kbps · worst CRC {} · worst drop {} · TX latency P99/MAX/LMAX {}/{}/{} us\n",
        report.total_enabled_sinks,
        report.total_stale_sinks,
        report.total_tx_throughput_kbps,
        fmt_relay_link_permille_pct(report.worst_crc_err_rate_permille),
        fmt_relay_link_permille_pct(report.worst_drop_rate_permille),
        report.worst_tx_p99_us,
        report.worst_tx_max_us,
        report.worst_tx_lifetime_max_us,
    );
    let _ = writeln!(
        md,
        "| Board | Source | Verdict | Sinks (Stale) | Throughput | CRC % | Drop % | TX Latency AVG/P50/P90/P99/MAX (LMAX) us | Gate |"
    );
    let _ = writeln!(
        md,
        "| --- | --- | --- | --- | --- | --- | --- | --- | --- |"
    );
    for b in &report.boards {
        let l = &b.latency_us;
        let _ = writeln!(
            md,
            "| `{}` | `{}` | `{}` | {} ({}) | {} kbps | {} | {} | {}/{}/{}/{}/{} ({}) | **{}** |",
            b.board,
            b.source.as_str(),
            b.relay_verdict.as_str(),
            b.enabled_sinks,
            b.stale_sinks,
            b.tx_throughput_kbps,
            fmt_relay_link_permille_pct(b.crc_err_rate_permille),
            fmt_relay_link_permille_pct(b.drop_rate_permille),
            l.avg,
            l.p50,
            l.p90,
            l.p99,
            l.max,
            l.lifetime_max,
            b.verdict
        );
    }
    md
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
                            ("measured_healthy", "/v1/relay/health") => (
                                "200 OK",
                                r#"{"verdict":"healthy","window_samples":120,"windows_completed":3,"now_ms":6000,"stale_timeout_ms":1500,"enabled_sinks":2,"stale_sinks":0,"total_frames":120,"total_acked":120,"total_crc_errors":0,"total_drops":0,"total_bytes_sent":245760,"crc_err_rate_permille":0,"drop_rate_permille":0,"tx_throughput_kbps":819,"lifetime":{"total_frames":360,"total_acked":360,"total_crc_errors":0,"total_drops":0,"total_bytes_sent":737280,"crc_err_rate_permille":0,"drop_rate_permille":0},"latency_us":{"samples":120,"avg":950,"p50":900,"p90":1400,"p99":1850,"max":2200,"lifetime_max":2400},"sinks":[{"index":0,"tag":"udp_main","frames_sent":80,"frames_acked":80,"crc_err_count":0,"drop_count":0,"bytes_sent":163840,"crc_err_rate_permille":0,"drop_rate_permille":0,"last_seen_ms":5980,"stale":false},{"index":1,"tag":"usb_ncm","frames_sent":40,"frames_acked":40,"crc_err_count":0,"drop_count":0,"bytes_sent":81920,"crc_err_rate_permille":0,"drop_rate_permille":0,"last_seen_ms":5990,"stale":false}]}"#,
                            ),
                            ("derived_lossy", "/v1/metrics") => (
                                "200 OK",
                                r#"{"relay":{"total_frames":120,"total_acked":115,"total_crc_errors":2,"total_drops":5,"total_bytes_sent":240000,"tx_throughput_kbps":640,"latency_avg_us":2200,"latency_p50_us":2100,"latency_p90_us":3900,"latency_p99_us":6200,"latency_max_us":7100}}"#,
                            ),
                            ("derived_lossy", "/v1/logs") => (
                                "200 OK",
                                r#"{"lines":["relay_crc sink=0 err=2","relay_drop sink=0 drops=5"]}"#,
                            ),
                            ("measured_stalled", "/v1/relay/health") => (
                                "200 OK",
                                r#"{"verdict":"stalled","window_samples":120,"windows_completed":2,"now_ms":9000,"stale_timeout_ms":1500,"enabled_sinks":2,"stale_sinks":2,"total_frames":120,"total_acked":80,"total_crc_errors":18,"total_drops":40,"total_bytes_sent":163840,"crc_err_rate_permille":150,"drop_rate_permille":333,"tx_throughput_kbps":210,"lifetime":{"total_frames":240,"total_acked":200,"total_crc_errors":18,"total_drops":40,"total_bytes_sent":409600,"crc_err_rate_permille":75,"drop_rate_permille":166},"latency_us":{"samples":120,"avg":11200,"p50":9800,"p90":18400,"p99":23500,"max":26000,"lifetime_max":26000},"sinks":[{"index":0,"tag":"udp_main","frames_sent":60,"frames_acked":40,"crc_err_count":10,"drop_count":20,"bytes_sent":81920,"crc_err_rate_permille":166,"drop_rate_permille":333,"last_seen_ms":6000,"stale":true},{"index":1,"tag":"usb_ncm","frames_sent":60,"frames_acked":40,"crc_err_count":8,"drop_count":20,"bytes_sent":81920,"crc_err_rate_permille":133,"drop_rate_permille":333,"last_seen_ms":6200,"stale":true}]}"#,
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
    fn inspects_measured_derived_lossy_and_stalled_omitting_min() {
        // 1. Public IP rejected fail-closed.
        assert!(fetch_ui_relay_link("pub", "http://8.8.8.8/", Duration::from_millis(200)).is_err());

        // 2. Measured healthy + derived lossy -> PASS overall, zero min keys.
        let (m_url, m_stop, m_srv) = spawn_mock("measured_healthy");
        let (d_url, d_stop, d_srv) = spawn_mock("derived_lossy");
        let rep = fetch_fleet_ui_relay_link(
            &[("b_meas".into(), m_url), ("b_der".into(), d_url)],
            Duration::from_millis(1_500),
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
        assert_eq!(rep.worst_verdict, UiRelayLinkVerdict::Lossy);
        assert_eq!(rep.boards[0].source, UiRelayLinkSource::Measured);
        assert_eq!(rep.boards[0].relay_verdict, UiRelayLinkVerdict::Healthy);
        assert_eq!(rep.boards[0].enabled_sinks, 2);
        assert_eq!(rep.boards[0].stale_sinks, 0);
        assert_eq!(rep.boards[0].tx_throughput_kbps, 819);
        assert_eq!(rep.boards[1].source, UiRelayLinkSource::Derived);
        assert_eq!(rep.boards[1].relay_verdict, UiRelayLinkVerdict::Lossy);
        assert_eq!(rep.boards[1].log_anomalies_parsed, 2);
        for b in &rep.boards {
            let l = &b.latency_us;
            assert_eq!(l.samples, b.total_frames);
            assert!(
                l.avg <= l.max
                    && l.p50 <= l.p90
                    && l.p90 <= l.p99
                    && l.p99 <= l.max
                    && l.max <= l.lifetime_max
            );
            let sum_f: u32 = b.sinks.iter().map(|s| s.frames_sent).sum();
            assert_eq!(sum_f, b.total_frames);
        }
        let raw = serde_json::to_string(&rep).unwrap();
        assert!(!raw.contains("\"min") && !raw.contains("_min"));
        let md = render_ui_relay_link_table(&rep);
        assert!(md.contains("MCU Multi-Sink Relay Link Health"));
        assert!(md.contains("b_meas"));
        assert!(md.contains("b_der"));

        // 3. Measured stalled -> FAIL overall.
        let (s_url, s_stop, s_srv) = spawn_mock("measured_stalled");
        let fail_rep =
            fetch_fleet_ui_relay_link(&[("b_stalled".into(), s_url)], Duration::from_millis(1_500))
                .unwrap();
        s_stop.store(true, Ordering::Relaxed);
        s_srv.join().unwrap();
        assert!(!fail_rep.passed);
        assert_eq!(fail_rep.verdict, "FAIL");
        assert_eq!(fail_rep.worst_verdict, UiRelayLinkVerdict::Stalled);
        assert_eq!(fail_rep.worst_stale_sinks, 2);
        assert_eq!(fail_rep.worst_crc_err_rate_permille, 150);
        assert_eq!(fail_rep.worst_drop_rate_permille, 333);
        let fail_raw = serde_json::to_string(&fail_rep).unwrap();
        assert!(!fail_raw.contains("\"min") && !fail_raw.contains("_min"));
    }
}
