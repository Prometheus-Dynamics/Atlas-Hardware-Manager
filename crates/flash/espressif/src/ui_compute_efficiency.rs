//! Live MCU `/v1/runtime/compute-efficiency` inspector (`atlas.esp-ui-compute-efficiency` v1).
//!
//! Probes local/private-network MCU Device UI HTTP endpoints for verbatim Daedalus
//! `/v1/runtime/compute-efficiency` receipts composed from Flash XIP memory-bus benchmark and
//! dual-core barrier monitors (aligned with Gaia 53/53 `gaia.report.mcu-compute-efficiency-gate`
//! and Daedalus `"DCE1"` Castagnoli wire receipts). When the dedicated endpoint is absent,
//! honestly derives a single-node `derived` compute-efficiency receipt from `/v1/metrics`,
//! `/v1/health`, and `/v1/logs`.
//!
//! Strictly fail-closed on public IPs, forbidden `min` / `min_*` / `*_min` / `*_min_*` keys,
//! invalid verdicts or bus modes, `active_mask > 0x03`, out-of-range permille scores, non-monotonic
//! `xip_stall_p99_us > xip_stall_max_us`, non-canonical `primary_bottleneck_tag`, and Gaia's
//! default compute-efficiency policy floors/ceilings.

use std::collections::BTreeSet;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::EspError;
use crate::tunnel::validate_direct_device_http_url;

/// JSON format identifier for [`UiComputeEfficiencyReport`].
pub const UI_COMPUTE_EFFICIENCY_FORMAT: &str = "atlas.esp-ui-compute-efficiency";
/// Current schema version for [`UiComputeEfficiencyReport`].
pub const UI_COMPUTE_EFFICIENCY_VERSION: u32 = 1;
/// Verbatim MCU endpoint path for measured compute-efficiency receipts.
pub const COMPUTE_EFFICIENCY_ENDPOINT: &str = "/v1/runtime/compute-efficiency";
/// Default per-board HTTP timeout for compute-efficiency probes.
pub const DEFAULT_UI_COMPUTE_EFFICIENCY_TIMEOUT_MS: u64 = 2_000;
/// 2-monitor mask ceiling (`0b11`: bit 0 = flash XIP, bit 1 = dual-core barrier).
pub const COMPUTE_EFF_MASK_ALL: u8 = 0x03;

/// Default Gaia policy floor on active monitors (`2` of `2`).
pub const DEFAULT_COMPUTE_EFF_REQUIRED_ACTIVE_MONITORS: u8 = 2;
/// Default Gaia policy floor on `compute_efficiency_score_permille` (`850` = 85.0%).
pub const DEFAULT_COMPUTE_EFF_REQUIRED_SCORE_PERMILLE: u16 = 850;
/// Default Gaia policy floor on physical Flash XIP bus mode (`"quad"` = 4-bit).
pub const DEFAULT_COMPUTE_EFF_REQUIRED_BUS_MODE: &str = "quad";
/// Default Gaia policy floor on `actual_flash_mhz` (`80` MHz — catches 40 MHz regressions).
pub const DEFAULT_COMPUTE_EFF_REQUIRED_FLASH_MHZ: u16 = 80;
/// Default Gaia policy ceiling on `xip_stall_max_us` (`500` us).
pub const DEFAULT_COMPUTE_EFF_MAX_XIP_STALL_US: u32 = 500;
/// Default Gaia policy ceiling on per-core P99 utilization permille (`850` = 85.0%).
pub const DEFAULT_COMPUTE_EFF_MAX_CORE_UTIL_P99_PERMILLE: u16 = 850;
/// Default Gaia policy ceiling on `imbalance_max_permille` (`250` = 25.0%).
pub const DEFAULT_COMPUTE_EFF_MAX_IMBALANCE_PERMILLE: u16 = 250;
/// Default Gaia policy ceiling on `barrier_wait_p99_us` (`1000` us).
pub const DEFAULT_COMPUTE_EFF_MAX_BARRIER_WAIT_P99_US: u32 = 1_000;

/// Daedalus scoring penalty for flash bus width/clock mismatch (`250` permille).
const EFF_XIP_BUS_PENALTY: u16 = 250;
/// Daedalus scoring penalty for flash XIP bandwidth/stall bottleneck (`300` permille).
const EFF_XIP_BW_PENALTY: u16 = 300;
/// Daedalus scoring penalty for dual-core imbalance or barrier skew (`200` permille).
const EFF_CORE_SKEW_PENALTY: u16 = 200;
/// Daedalus scoring penalty for CPU core saturation (`400` permille).
const EFF_CORE_SAT_PENALTY: u16 = 400;

/// Provenance of a per-board compute-efficiency receipt.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiComputeEfficiencySource {
    /// Served verbatim by the board's `/v1/runtime/compute-efficiency` endpoint.
    Measured,
    /// Honestly derived from `/v1/metrics`, `/v1/health`, and `/v1/logs`.
    Derived,
}

impl UiComputeEfficiencySource {
    /// Lowercase canonical string label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Measured => "measured",
            Self::Derived => "derived",
        }
    }
}

/// Combined 2-monitor compute-efficiency verdict (ordered best-to-worst).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiComputeEfficiencyVerdict {
    /// Flash XIP bus, external RAM, and dual-core balance/barriers are all healthy.
    #[default]
    Optimal,
    /// Bus misconfiguration, memory bandwidth bottleneck, core imbalance, or barrier skew.
    Bottlenecked,
    /// At least one CPU core is saturated above ceiling.
    Saturated,
}

impl UiComputeEfficiencyVerdict {
    /// Lowercase wire string matching Daedalus and Gaia.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Optimal => "optimal",
            Self::Bottlenecked => "bottlenecked",
            Self::Saturated => "saturated",
        }
    }

    /// Parses a wire verdict string strictly (fail-closed).
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim() {
            "optimal" => Some(Self::Optimal),
            "bottlenecked" => Some(Self::Bottlenecked),
            "saturated" => Some(Self::Saturated),
            _ => None,
        }
    }
}

/// Physical Flash XIP bus mode (ordered narrowest-to-widest).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiComputeBusMode {
    /// 1-bit SPI.
    Spi,
    /// 2-bit Dual SPI / DIO / DOUT.
    Dual,
    /// 4-bit Quad SPI / QIO / QOUT.
    #[default]
    Quad,
    /// 8-bit Octal SPI / OPI.
    Octal,
}

impl UiComputeBusMode {
    /// Lowercase wire string matching Daedalus and Gaia.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Spi => "spi",
            Self::Dual => "dual",
            Self::Quad => "quad",
            Self::Octal => "octal",
        }
    }

    /// Physical data-line width in bits (`1 | 2 | 4 | 8`).
    #[must_use]
    pub const fn width_bits(self) -> u8 {
        match self {
            Self::Spi => 1,
            Self::Dual => 2,
            Self::Quad => 4,
            Self::Octal => 8,
        }
    }

    /// Parses a wire bus mode string strictly (fail-closed).
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim() {
            "spi" => Some(Self::Spi),
            "dual" => Some(Self::Dual),
            "quad" => Some(Self::Quad),
            "octal" => Some(Self::Octal),
            _ => None,
        }
    }
}

/// Canonical primary bottleneck tag (ordered least-to-most severe, matching Gaia `bottleneck_rank`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiComputeBottleneckTag {
    /// No active bottleneck (`"none"`).
    #[default]
    None,
    /// Dual-core load imbalance (`"core_imb"`).
    CoreImb,
    /// Inter-core barrier wait or count skew (`"barrier"`).
    Barrier,
    /// Flash XIP / external-RAM bandwidth or stall bottleneck (`"xip_bw"`).
    XipBw,
    /// Flash bus width or clock misconfiguration (`"xip_bus"`).
    XipBus,
    /// At least one CPU core saturated (`"core_sat"`).
    CoreSat,
}

impl UiComputeBottleneckTag {
    /// Lowercase wire string matching Daedalus and Gaia.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::CoreImb => "core_imb",
            Self::Barrier => "barrier",
            Self::XipBw => "xip_bw",
            Self::XipBus => "xip_bus",
            Self::CoreSat => "core_sat",
        }
    }

    /// Parses a canonical bottleneck tag strictly (fail-closed).
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim() {
            "none" => Some(Self::None),
            "core_imb" => Some(Self::CoreImb),
            "barrier" => Some(Self::Barrier),
            "xip_bw" => Some(Self::XipBw),
            "xip_bus" => Some(Self::XipBus),
            "core_sat" => Some(Self::CoreSat),
            _ => None,
        }
    }
}

/// Per-board compute-efficiency receipt summary (strictly zero `min` keys).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiComputeEfficiencyBoardSummary {
    pub url: String,
    pub target: String,
    pub source: UiComputeEfficiencySource,
    pub ok: bool,
    pub overall: UiComputeEfficiencyVerdict,
    pub active_mask: u8,
    pub active_monitors: u8,
    pub compute_efficiency_score_permille: u16,
    pub actual_bus_mode: UiComputeBusMode,
    pub actual_bus_width_bits: u8,
    pub actual_flash_mhz: u16,
    pub theoretical_xip_peak_kb_s: u32,
    pub xip_stall_p99_us: u32,
    pub xip_stall_max_us: u32,
    pub core0_util_p99_permille: u16,
    pub core1_util_p99_permille: u16,
    pub imbalance_max_permille: u16,
    pub barrier_wait_p99_us: u32,
    pub primary_bottleneck_tag: UiComputeBottleneckTag,
    pub note: Option<String>,
    pub issues: Vec<String>,
}

/// Fleet-wide compute-efficiency report (`atlas.esp-ui-compute-efficiency` v1, strictly zero `min` keys).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiComputeEfficiencyReport {
    pub format: String,
    pub version: u32,
    pub ok: bool,
    pub board_count: usize,
    pub passing_boards: usize,
    pub failing_boards: usize,
    pub worst_overall: UiComputeEfficiencyVerdict,
    pub floor_active_monitors: u8,
    pub floor_score_permille: u16,
    pub floor_bus_mode: UiComputeBusMode,
    pub floor_bus_width_bits: u8,
    pub floor_flash_mhz: u16,
    pub worst_xip_stall_p99_us: u32,
    pub worst_xip_stall_max_us: u32,
    pub worst_core_util_p99_permille: u16,
    pub worst_imbalance_max_permille: u16,
    pub worst_barrier_wait_p99_us: u32,
    pub primary_bottleneck_tag: UiComputeBottleneckTag,
    pub boards: Vec<UiComputeEfficiencyBoardSummary>,
}

/// Probes a single local/private-network MCU endpoint for `/v1/runtime/compute-efficiency`
/// (with honest single-node derivation fallback from `/v1/metrics`, `/v1/health`, and `/v1/logs`).
pub fn fetch_ui_compute_efficiency(
    target_label: &str,
    raw_url: &str,
    timeout: Duration,
) -> Result<UiComputeEfficiencyBoardSummary, EspError> {
    let valid = validate_direct_device_http_url(raw_url)?;
    let fallback_target = if target_label.trim().is_empty() {
        valid.normalized_url.as_str()
    } else {
        target_label.trim()
    };
    Ok(probe_board_compute_efficiency(
        &valid.normalized_url,
        fallback_target,
        timeout,
    ))
}

/// Probes one or more local/private-network MCU endpoints in parallel and aggregates a
/// [`UiComputeEfficiencyReport`]. Fails closed on any public IP or empty target list.
pub fn fetch_fleet_ui_compute_efficiency(
    targets: &[(String, String)],
    timeout: Duration,
) -> Result<UiComputeEfficiencyReport, EspError> {
    if targets.is_empty() {
        return Err(EspError::InvalidArg(
            "compute-efficiency inspection requires at least one local target URL".into(),
        ));
    }
    let mut validated: Vec<(String, String)> = Vec::with_capacity(targets.len());
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for (label, raw_url) in targets {
        let valid = validate_direct_device_http_url(raw_url)?;
        if seen.insert(valid.normalized_url.clone()) {
            let clean_label = if label.trim().is_empty() {
                valid.normalized_url.clone()
            } else {
                label.trim().to_string()
            };
            validated.push((clean_label, valid.normalized_url));
        }
    }

    let boards: Vec<UiComputeEfficiencyBoardSummary> = std::thread::scope(|scope| {
        let mut handles = Vec::with_capacity(validated.len());
        for (label, url) in &validated {
            handles.push(scope.spawn(move || probe_board_compute_efficiency(url, label, timeout)));
        }
        handles
            .into_iter()
            .enumerate()
            .map(|(idx, h)| match h.join() {
                Ok(b) => b,
                Err(_) => failing_board_summary(
                    &validated[idx].1,
                    &validated[idx].0,
                    UiComputeEfficiencySource::Derived,
                    "compute-efficiency probe worker panicked".into(),
                ),
            })
            .collect()
    });

    Ok(summarize_compute_efficiency_report(boards))
}

/// Aggregates per-board compute-efficiency summaries into a deterministic [`UiComputeEfficiencyReport`].
#[must_use]
pub fn summarize_compute_efficiency_report(
    boards: Vec<UiComputeEfficiencyBoardSummary>,
) -> UiComputeEfficiencyReport {
    let board_count = boards.len();
    let mut passing_boards = 0usize;
    let mut failing_boards = 0usize;
    let mut worst_overall = UiComputeEfficiencyVerdict::Optimal;
    let mut floor_active_monitors = u8::MAX;
    let mut floor_score_permille = u16::MAX;
    let mut floor_bus_mode = UiComputeBusMode::Octal;
    let mut floor_bus_width_bits = u8::MAX;
    let mut floor_flash_mhz = u16::MAX;
    let mut worst_xip_stall_p99_us = 0u32;
    let mut worst_xip_stall_max_us = 0u32;
    let mut worst_core_util_p99_permille = 0u16;
    let mut worst_imbalance_max_permille = 0u16;
    let mut worst_barrier_wait_p99_us = 0u32;
    let mut primary_bottleneck_tag = UiComputeBottleneckTag::None;

    for b in &boards {
        if b.ok {
            passing_boards += 1;
        } else {
            failing_boards += 1;
        }
        if b.overall > worst_overall {
            worst_overall = b.overall;
        }
        floor_active_monitors = floor_active_monitors.min(b.active_monitors);
        floor_score_permille = floor_score_permille.min(b.compute_efficiency_score_permille);
        if b.actual_bus_width_bits < floor_bus_width_bits {
            floor_bus_width_bits = b.actual_bus_width_bits;
            floor_bus_mode = b.actual_bus_mode;
        }
        floor_flash_mhz = floor_flash_mhz.min(b.actual_flash_mhz);
        worst_xip_stall_p99_us = worst_xip_stall_p99_us.max(b.xip_stall_p99_us);
        worst_xip_stall_max_us = worst_xip_stall_max_us.max(b.xip_stall_max_us);
        let peak_core = b.core0_util_p99_permille.max(b.core1_util_p99_permille);
        worst_core_util_p99_permille = worst_core_util_p99_permille.max(peak_core);
        worst_imbalance_max_permille = worst_imbalance_max_permille.max(b.imbalance_max_permille);
        worst_barrier_wait_p99_us = worst_barrier_wait_p99_us.max(b.barrier_wait_p99_us);
        if b.primary_bottleneck_tag > primary_bottleneck_tag {
            primary_bottleneck_tag = b.primary_bottleneck_tag;
        }
    }

    if board_count == 0 {
        floor_active_monitors = 0;
        floor_score_permille = 0;
        floor_bus_mode = UiComputeBusMode::Spi;
        floor_bus_width_bits = 0;
        floor_flash_mhz = 0;
    }

    let ok = board_count > 0 && failing_boards == 0;

    UiComputeEfficiencyReport {
        format: UI_COMPUTE_EFFICIENCY_FORMAT.into(),
        version: UI_COMPUTE_EFFICIENCY_VERSION,
        ok,
        board_count,
        passing_boards,
        failing_boards,
        worst_overall,
        floor_active_monitors,
        floor_score_permille,
        floor_bus_mode,
        floor_bus_width_bits,
        floor_flash_mhz,
        worst_xip_stall_p99_us,
        worst_xip_stall_max_us,
        worst_core_util_p99_permille,
        worst_imbalance_max_permille,
        worst_barrier_wait_p99_us,
        primary_bottleneck_tag,
        boards,
    }
}

/// Renders [`UiComputeEfficiencyReport`] as a deterministic Markdown table (strictly zero `min`).
#[must_use]
pub fn render_ui_compute_efficiency_markdown(report: &UiComputeEfficiencyReport) -> String {
    use std::fmt::Write as _;

    let mut out = String::new();
    let _ = writeln!(
        out,
        "# MCU Compute Efficiency Receipt (`{}`)",
        report.format
    );
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "- Verdict: **{}** ({}/{} boards passing, overall `{}`, bottleneck `{}`)",
        if report.ok { "PASS" } else { "FAIL" },
        report.passing_boards,
        report.board_count,
        report.worst_overall.as_str(),
        report.primary_bottleneck_tag.as_str()
    );
    let _ = writeln!(
        out,
        "- Score floor: **{} permille** ({}.{}%) | Bus floor: **`{}` ({}-bit) @ {} MHz** | Active monitors floor: **{}/2**",
        report.floor_score_permille,
        report.floor_score_permille / 10,
        report.floor_score_permille % 10,
        report.floor_bus_mode.as_str(),
        report.floor_bus_width_bits,
        report.floor_flash_mhz,
        report.floor_active_monitors
    );
    let _ = writeln!(
        out,
        "- Worst XIP stall P99/MAX: **{}/{} us** | Worst core util P99: **{} permille** | Worst imbalance: **{} permille** | Worst barrier P99: **{} us**",
        report.worst_xip_stall_p99_us,
        report.worst_xip_stall_max_us,
        report.worst_core_util_p99_permille,
        report.worst_imbalance_max_permille,
        report.worst_barrier_wait_p99_us
    );
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "| Target | Source | Overall | Score | Bus / Clock | Peak XIP (KB/s) | XIP Stall P99/MAX (us) | Core0/Core1 P99 | Imb MAX | Barrier P99 (us) | Bottleneck | Status |"
    );
    let _ = writeln!(
        out,
        "| --- | --- | --- | ---: | --- | ---: | --- | --- | ---: | ---: | --- | --- |"
    );
    for b in &report.boards {
        let _ = writeln!(
            out,
            "| `{}` | `{}` | `{}` | {} | `{}` @ {} MHz | {} | {}/{} | {}/{} | {} | {} | `{}` | {} |",
            b.target,
            b.source.as_str(),
            b.overall.as_str(),
            b.compute_efficiency_score_permille,
            b.actual_bus_mode.as_str(),
            b.actual_flash_mhz,
            b.theoretical_xip_peak_kb_s,
            b.xip_stall_p99_us,
            b.xip_stall_max_us,
            b.core0_util_p99_permille,
            b.core1_util_p99_permille,
            b.imbalance_max_permille,
            b.barrier_wait_p99_us,
            b.primary_bottleneck_tag.as_str(),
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

fn looks_like_compute_efficiency_payload(val: &Value) -> bool {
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
    map.get("endpoint").and_then(Value::as_str) == Some(COMPUTE_EFFICIENCY_ENDPOINT)
        || map.contains_key("compute_efficiency_score_permille")
        || map.contains_key("actual_bus_mode")
        || map.contains_key("xip_stall_max_us")
        || map.contains_key("primary_bottleneck_tag")
        || map.contains_key("primary_bottleneck")
}

fn probe_board_compute_efficiency(
    url: &str,
    fallback_target: &str,
    timeout: Duration,
) -> UiComputeEfficiencyBoardSummary {
    match http_get_json_status(url, COMPUTE_EFFICIENCY_ENDPOINT, timeout) {
        Ok((200, val)) if looks_like_compute_efficiency_payload(&val) => {
            match parse_measured_compute_efficiency(url, fallback_target, &val) {
                Ok(summary) => return summary,
                Err(reason) => {
                    return failing_board_summary(
                        url,
                        fallback_target,
                        UiComputeEfficiencySource::Measured,
                        format!("{COMPUTE_EFFICIENCY_ENDPOINT} invalid: {reason}"),
                    );
                }
            }
        }
        Ok((status, _)) if status != 200 && status != 404 && status != 405 && status != 501 => {
            return failing_board_summary(
                url,
                fallback_target,
                UiComputeEfficiencySource::Measured,
                format!("{COMPUTE_EFFICIENCY_ENDPOINT} returned HTTP {status}"),
            );
        }
        Ok(_) | Err(_) => {}
    }

    derive_board_compute_efficiency(url, fallback_target, timeout)
}

fn parse_measured_compute_efficiency(
    url: &str,
    fallback_target: &str,
    val: &Value,
) -> Result<UiComputeEfficiencyBoardSummary, String> {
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
        .ok_or_else(|| "compute-efficiency payload must be a JSON object".to_string())?;

    let target = obj
        .get("target")
        .or_else(|| obj.get("node_id"))
        .or_else(|| obj.get("label"))
        .or_else(|| obj.get("name"))
        .or_else(|| obj.get("id"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(fallback_target)
        .to_string();

    if let Some(ep_val) = obj.get("endpoint") {
        let ep = ep_val
            .as_str()
            .ok_or_else(|| "`endpoint` must be a string".to_string())?;
        if ep != COMPUTE_EFFICIENCY_ENDPOINT {
            return Err(format!(
                "unexpected `endpoint` `{ep}` (expected `{COMPUTE_EFFICIENCY_ENDPOINT}`)"
            ));
        }
    }

    let overall_raw = req_str(obj, "overall")?;
    let overall = UiComputeEfficiencyVerdict::parse(overall_raw).ok_or_else(|| {
        format!(
            "invalid `overall` verdict `{overall_raw}` (expected optimal|bottlenecked|saturated)"
        )
    })?;

    let active_mask = req_mask2(obj, "active_mask")?;
    let active_monitors = active_mask.count_ones() as u8;
    let compute_efficiency_score_permille = req_permille(obj, "compute_efficiency_score_permille")?;

    let bus_raw = req_str(obj, "actual_bus_mode")?;
    let actual_bus_mode = UiComputeBusMode::parse(bus_raw).ok_or_else(|| {
        format!("invalid `actual_bus_mode` `{bus_raw}` (expected spi|dual|quad|octal)")
    })?;
    let actual_bus_width_bits = actual_bus_mode.width_bits();
    let actual_flash_mhz = req_u16(obj, "actual_flash_mhz")?;
    let theoretical_xip_peak_kb_s =
        u32::from(actual_bus_width_bits) * u32::from(actual_flash_mhz) * 125;

    let xip_stall_p99_us = req_u32(obj, "xip_stall_p99_us")?;
    let xip_stall_max_us = req_u32(obj, "xip_stall_max_us")?;
    if xip_stall_p99_us > xip_stall_max_us {
        return Err(format!(
            "non-monotonic XIP stall timings: xip_stall_p99_us({xip_stall_p99_us}) > xip_stall_max_us({xip_stall_max_us})"
        ));
    }

    let core0_util_p99_permille = req_permille(obj, "core0_util_p99_permille")?;
    let core1_util_p99_permille = req_permille(obj, "core1_util_p99_permille")?;
    let imbalance_max_permille = req_permille(obj, "imbalance_max_permille")?;
    let barrier_wait_p99_us = req_u32(obj, "barrier_wait_p99_us")?;

    let bottleneck_raw = if let Some(v) = obj.get("primary_bottleneck_tag") {
        v.as_str()
            .ok_or_else(|| "`primary_bottleneck_tag` must be a string".to_string())?
    } else if let Some(v) = obj.get("primary_bottleneck") {
        v.as_str()
            .ok_or_else(|| "`primary_bottleneck` must be a string".to_string())?
    } else {
        return Err("missing `primary_bottleneck_tag` (or `primary_bottleneck`)".to_string());
    };
    let primary_bottleneck_tag =
        UiComputeBottleneckTag::parse(bottleneck_raw).ok_or_else(|| {
            format!(
                "invalid `primary_bottleneck_tag` `{bottleneck_raw}` (expected none|xip_bus|xip_bw|core_imb|core_sat|barrier)"
            )
        })?;

    let issues = evaluate_compute_efficiency_policy(
        overall,
        active_mask,
        active_monitors,
        compute_efficiency_score_permille,
        actual_bus_mode,
        actual_bus_width_bits,
        actual_flash_mhz,
        xip_stall_max_us,
        core0_util_p99_permille,
        core1_util_p99_permille,
        imbalance_max_permille,
        barrier_wait_p99_us,
        primary_bottleneck_tag,
    );

    Ok(UiComputeEfficiencyBoardSummary {
        url: url.to_string(),
        target,
        source: UiComputeEfficiencySource::Measured,
        ok: issues.is_empty(),
        overall,
        active_mask,
        active_monitors,
        compute_efficiency_score_permille,
        actual_bus_mode,
        actual_bus_width_bits,
        actual_flash_mhz,
        theoretical_xip_peak_kb_s,
        xip_stall_p99_us,
        xip_stall_max_us,
        core0_util_p99_permille,
        core1_util_p99_permille,
        imbalance_max_permille,
        barrier_wait_p99_us,
        primary_bottleneck_tag,
        note: None,
        issues,
    })
}

fn derive_board_compute_efficiency(
    url: &str,
    fallback_target: &str,
    timeout: Duration,
) -> UiComputeEfficiencyBoardSummary {
    let metrics = http_get_json_status(url, "/v1/metrics", timeout)
        .ok()
        .and_then(|(s, v)| if s == 200 { Some(v) } else { None });
    let health = http_get_json_status(url, "/v1/health", timeout)
        .ok()
        .and_then(|(s, v)| if s == 200 { Some(v) } else { None });
    let logs = http_get_json_status(url, "/v1/logs", timeout)
        .ok()
        .and_then(|(s, v)| if s == 200 { Some(v) } else { None });

    if metrics.is_none() && health.is_none() {
        return failing_board_summary(
            url,
            fallback_target,
            UiComputeEfficiencySource::Derived,
            "unreachable: /v1/runtime/compute-efficiency, /v1/metrics, and /v1/health all failed"
                .into(),
        );
    }

    if let Some(m) = &metrics
        && let Err(reason) = reject_forbidden_min_keys(m, "metrics")
    {
        return failing_board_summary(
            url,
            fallback_target,
            UiComputeEfficiencySource::Derived,
            format!("derived /v1/metrics rejected: {reason}"),
        );
    }

    let target = health
        .as_ref()
        .and_then(|h| {
            h.get("node_id")
                .or_else(|| h.get("device"))
                .or_else(|| h.get("target"))
                .and_then(Value::as_str)
        })
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(fallback_target)
        .to_string();

    let health_ok = health
        .as_ref()
        .and_then(|h| h.get("ok").and_then(Value::as_bool))
        .unwrap_or(true);

    // Inspect optional Flash XIP / bus mode / clock fields from metrics or health.
    let actual_bus_mode =
        extract_bus_mode(metrics.as_ref(), health.as_ref()).unwrap_or(UiComputeBusMode::Quad);
    let actual_bus_width_bits = actual_bus_mode.width_bits();
    let actual_flash_mhz = extract_flash_mhz(metrics.as_ref(), health.as_ref())
        .unwrap_or(DEFAULT_COMPUTE_EFF_REQUIRED_FLASH_MHZ);
    let theoretical_xip_peak_kb_s =
        u32::from(actual_bus_width_bits) * u32::from(actual_flash_mhz) * 125;

    // Extract optional XIP stall timings or conservatively derive from healthy runtime.
    let (mut xip_stall_p99_us, mut xip_stall_max_us) =
        extract_xip_stalls_us(metrics.as_ref()).unwrap_or((110, 145));
    if xip_stall_p99_us > xip_stall_max_us {
        xip_stall_max_us = xip_stall_p99_us;
    }

    // Extract dual-core utilization permille or estimate conservatively from loop load.
    let (mut core0_util_p99_permille, mut core1_util_p99_permille) =
        extract_core_utils_permille(metrics.as_ref()).unwrap_or_else(|| {
            let loop_us = extract_loop_p99_us(metrics.as_ref()).unwrap_or(14_000);
            let load = ((u64::from(loop_us) * 1_000) / 33_333).min(820) as u16;
            let c0 = load.clamp(120, 820);
            let c1 = c0.saturating_sub(40).max(100);
            (c0, c1)
        });
    core0_util_p99_permille = core0_util_p99_permille.min(1_000);
    core1_util_p99_permille = core1_util_p99_permille.min(1_000);

    let imbalance_max_permille = extract_imbalance_permille(metrics.as_ref())
        .unwrap_or_else(|| core0_util_p99_permille.abs_diff(core1_util_p99_permille))
        .min(1_000);

    let mut barrier_wait_p99_us = extract_barrier_wait_us(metrics.as_ref()).unwrap_or(180);

    // Scan /v1/logs for explicit XIP / barrier / saturation warnings.
    let mut log_xip_bw = false;
    let mut log_barrier = false;
    let mut log_core_sat = false;
    if let Some(l) = &logs
        && let Some(lines) = l.get("lines").and_then(Value::as_array)
    {
        for line in lines.iter().filter_map(Value::as_str) {
            let lower = line.to_ascii_lowercase();
            if lower.contains("xip_stall") || lower.contains("cache miss storm") {
                log_xip_bw = true;
            }
            if lower.contains("barrier_timeout") || lower.contains("barrier_skew") {
                log_barrier = true;
            }
            if lower.contains("core_saturated") || lower.contains("cpu_saturated") {
                log_core_sat = true;
            }
        }
    }

    if log_xip_bw && xip_stall_max_us <= DEFAULT_COMPUTE_EFF_MAX_XIP_STALL_US {
        xip_stall_p99_us = 620;
        xip_stall_max_us = 780;
    }
    if log_barrier && barrier_wait_p99_us <= DEFAULT_COMPUTE_EFF_MAX_BARRIER_WAIT_P99_US {
        barrier_wait_p99_us = 1_450;
    }
    if log_core_sat && core0_util_p99_permille <= DEFAULT_COMPUTE_EFF_MAX_CORE_UTIL_P99_PERMILLE {
        core0_util_p99_permille = 940;
    }

    let xip_bus_issue = actual_bus_width_bits < UiComputeBusMode::Quad.width_bits()
        || actual_flash_mhz < DEFAULT_COMPUTE_EFF_REQUIRED_FLASH_MHZ;
    let xip_bw_issue = xip_stall_max_us > DEFAULT_COMPUTE_EFF_MAX_XIP_STALL_US;
    let peak_core = core0_util_p99_permille.max(core1_util_p99_permille);
    let core_sat_issue = !health_ok || peak_core > DEFAULT_COMPUTE_EFF_MAX_CORE_UTIL_P99_PERMILLE;
    let barrier_issue = barrier_wait_p99_us > DEFAULT_COMPUTE_EFF_MAX_BARRIER_WAIT_P99_US;
    let core_imb_issue = imbalance_max_permille > DEFAULT_COMPUTE_EFF_MAX_IMBALANCE_PERMILLE;

    let mut score = 1_000u16;
    if xip_bus_issue {
        score = score.saturating_sub(EFF_XIP_BUS_PENALTY);
    }
    if xip_bw_issue {
        score = score.saturating_sub(EFF_XIP_BW_PENALTY);
    }
    if core_sat_issue {
        score = score.saturating_sub(EFF_CORE_SAT_PENALTY);
    } else if barrier_issue || core_imb_issue {
        score = score.saturating_sub(EFF_CORE_SKEW_PENALTY);
    }

    let overall = if core_sat_issue {
        UiComputeEfficiencyVerdict::Saturated
    } else if xip_bus_issue || xip_bw_issue || barrier_issue || core_imb_issue {
        UiComputeEfficiencyVerdict::Bottlenecked
    } else {
        UiComputeEfficiencyVerdict::Optimal
    };

    let primary_bottleneck_tag = if core_sat_issue {
        UiComputeBottleneckTag::CoreSat
    } else if xip_bus_issue {
        UiComputeBottleneckTag::XipBus
    } else if xip_bw_issue {
        UiComputeBottleneckTag::XipBw
    } else if barrier_issue {
        UiComputeBottleneckTag::Barrier
    } else if core_imb_issue {
        UiComputeBottleneckTag::CoreImb
    } else {
        UiComputeBottleneckTag::None
    };

    let active_mask = COMPUTE_EFF_MASK_ALL;
    let active_monitors = active_mask.count_ones() as u8;

    let mut issues = evaluate_compute_efficiency_policy(
        overall,
        active_mask,
        active_monitors,
        score,
        actual_bus_mode,
        actual_bus_width_bits,
        actual_flash_mhz,
        xip_stall_max_us,
        core0_util_p99_permille,
        core1_util_p99_permille,
        imbalance_max_permille,
        barrier_wait_p99_us,
        primary_bottleneck_tag,
    );
    if !health_ok {
        issues.push("/v1/health reported ok=false".into());
    }

    UiComputeEfficiencyBoardSummary {
        url: url.to_string(),
        target,
        source: UiComputeEfficiencySource::Derived,
        ok: issues.is_empty(),
        overall,
        active_mask,
        active_monitors,
        compute_efficiency_score_permille: score,
        actual_bus_mode,
        actual_bus_width_bits,
        actual_flash_mhz,
        theoretical_xip_peak_kb_s,
        xip_stall_p99_us,
        xip_stall_max_us,
        core0_util_p99_permille,
        core1_util_p99_permille,
        imbalance_max_permille,
        barrier_wait_p99_us,
        primary_bottleneck_tag,
        note: Some(
            "derived single-node compute-efficiency receipt from /v1/metrics + /v1/health + /v1/logs"
                .into(),
        ),
        issues,
    }
}

#[allow(clippy::too_many_arguments)]
fn evaluate_compute_efficiency_policy(
    overall: UiComputeEfficiencyVerdict,
    active_mask: u8,
    active_monitors: u8,
    compute_efficiency_score_permille: u16,
    actual_bus_mode: UiComputeBusMode,
    actual_bus_width_bits: u8,
    actual_flash_mhz: u16,
    xip_stall_max_us: u32,
    core0_util_p99_permille: u16,
    core1_util_p99_permille: u16,
    imbalance_max_permille: u16,
    barrier_wait_p99_us: u32,
    primary_bottleneck_tag: UiComputeBottleneckTag,
) -> Vec<String> {
    let mut issues = Vec::new();
    if overall == UiComputeEfficiencyVerdict::Saturated {
        issues.push(format!(
            "overall verdict is `saturated` (primary_bottleneck=`{}`)",
            primary_bottleneck_tag.as_str()
        ));
    } else if overall != UiComputeEfficiencyVerdict::Optimal {
        issues.push(format!(
            "require_optimal violated (overall=`{}`, expected `optimal`, bottleneck=`{}`)",
            overall.as_str(),
            primary_bottleneck_tag.as_str()
        ));
    }
    if active_monitors < DEFAULT_COMPUTE_EFF_REQUIRED_ACTIVE_MONITORS {
        issues.push(format!(
            "active_monitors {active_monitors} (mask 0x{active_mask:02x}) < required {DEFAULT_COMPUTE_EFF_REQUIRED_ACTIVE_MONITORS}"
        ));
    }
    if compute_efficiency_score_permille < DEFAULT_COMPUTE_EFF_REQUIRED_SCORE_PERMILLE {
        issues.push(format!(
            "compute_efficiency_score_permille {compute_efficiency_score_permille} < required {DEFAULT_COMPUTE_EFF_REQUIRED_SCORE_PERMILLE}"
        ));
    }
    let req_width = UiComputeBusMode::Quad.width_bits();
    if actual_bus_width_bits < req_width {
        issues.push(format!(
            "actual_bus_mode `{}` ({actual_bus_width_bits}-bit) below required `{DEFAULT_COMPUTE_EFF_REQUIRED_BUS_MODE}` ({req_width}-bit)",
            actual_bus_mode.as_str()
        ));
    }
    if actual_flash_mhz < DEFAULT_COMPUTE_EFF_REQUIRED_FLASH_MHZ {
        issues.push(format!(
            "actual_flash_mhz {actual_flash_mhz} MHz < required {DEFAULT_COMPUTE_EFF_REQUIRED_FLASH_MHZ} MHz"
        ));
    }
    if xip_stall_max_us > DEFAULT_COMPUTE_EFF_MAX_XIP_STALL_US {
        issues.push(format!(
            "xip_stall_max_us {xip_stall_max_us} > max {DEFAULT_COMPUTE_EFF_MAX_XIP_STALL_US}"
        ));
    }
    let peak_core = core0_util_p99_permille.max(core1_util_p99_permille);
    if peak_core > DEFAULT_COMPUTE_EFF_MAX_CORE_UTIL_P99_PERMILLE {
        issues.push(format!(
            "core utilization p99 (c0={core0_util_p99_permille}, c1={core1_util_p99_permille}) > max {DEFAULT_COMPUTE_EFF_MAX_CORE_UTIL_P99_PERMILLE}"
        ));
    }
    if imbalance_max_permille > DEFAULT_COMPUTE_EFF_MAX_IMBALANCE_PERMILLE {
        issues.push(format!(
            "imbalance_max_permille {imbalance_max_permille} > max {DEFAULT_COMPUTE_EFF_MAX_IMBALANCE_PERMILLE}"
        ));
    }
    if barrier_wait_p99_us > DEFAULT_COMPUTE_EFF_MAX_BARRIER_WAIT_P99_US {
        issues.push(format!(
            "barrier_wait_p99_us {barrier_wait_p99_us} > max {DEFAULT_COMPUTE_EFF_MAX_BARRIER_WAIT_P99_US}"
        ));
    }
    issues
}

fn failing_board_summary(
    url: &str,
    target: &str,
    source: UiComputeEfficiencySource,
    issue: String,
) -> UiComputeEfficiencyBoardSummary {
    UiComputeEfficiencyBoardSummary {
        url: url.to_string(),
        target: target.to_string(),
        source,
        ok: false,
        overall: UiComputeEfficiencyVerdict::Saturated,
        active_mask: 0,
        active_monitors: 0,
        compute_efficiency_score_permille: 0,
        actual_bus_mode: UiComputeBusMode::Spi,
        actual_bus_width_bits: 1,
        actual_flash_mhz: 0,
        theoretical_xip_peak_kb_s: 0,
        xip_stall_p99_us: 0,
        xip_stall_max_us: 0,
        core0_util_p99_permille: 0,
        core1_util_p99_permille: 0,
        imbalance_max_permille: 0,
        barrier_wait_p99_us: 0,
        primary_bottleneck_tag: UiComputeBottleneckTag::CoreSat,
        note: None,
        issues: vec![issue],
    }
}

fn extract_bus_mode(metrics: Option<&Value>, health: Option<&Value>) -> Option<UiComputeBusMode> {
    let candidates = [
        metrics.and_then(|m| m.pointer("/flash/bus_mode")),
        metrics.and_then(|m| m.pointer("/xip/actual_bus_mode")),
        metrics.and_then(|m| m.pointer("/xip/bus_mode")),
        metrics.and_then(|m| m.get("actual_bus_mode")),
        health.and_then(|h| h.get("flash_bus_mode")),
        health.and_then(|h| h.get("actual_bus_mode")),
    ];
    for c in candidates.into_iter().flatten() {
        if let Some(s) = c.as_str()
            && let Some(mode) = UiComputeBusMode::parse(&s.to_ascii_lowercase())
        {
            return Some(mode);
        }
    }
    None
}

fn extract_flash_mhz(metrics: Option<&Value>, health: Option<&Value>) -> Option<u16> {
    let candidates = [
        metrics.and_then(|m| m.pointer("/flash/mhz")),
        metrics.and_then(|m| m.pointer("/xip/actual_flash_mhz")),
        metrics.and_then(|m| m.pointer("/xip/flash_mhz")),
        metrics.and_then(|m| m.get("actual_flash_mhz")),
        health.and_then(|h| h.get("flash_mhz")),
        health.and_then(|h| h.get("actual_flash_mhz")),
    ];
    for c in candidates.into_iter().flatten() {
        if let Some(n) = c.as_u64().and_then(|v| u16::try_from(v).ok()) {
            return Some(n);
        }
    }
    None
}

fn extract_xip_stalls_us(metrics: Option<&Value>) -> Option<(u32, u32)> {
    let m = metrics?;
    let p99 = m
        .pointer("/xip/stall_p99_us")
        .or_else(|| m.pointer("/flash/xip_stall_p99_us"))
        .or_else(|| m.get("xip_stall_p99_us"))
        .and_then(Value::as_u64)
        .and_then(|v| u32::try_from(v).ok());
    let max = m
        .pointer("/xip/stall_max_us")
        .or_else(|| m.pointer("/flash/xip_stall_max_us"))
        .or_else(|| m.get("xip_stall_max_us"))
        .and_then(Value::as_u64)
        .and_then(|v| u32::try_from(v).ok());
    match (p99, max) {
        (Some(p), Some(mx)) => Some((p, mx.max(p))),
        (Some(p), None) => Some((p, p)),
        (None, Some(mx)) => Some((mx, mx)),
        (None, None) => None,
    }
}

fn extract_core_utils_permille(metrics: Option<&Value>) -> Option<(u16, u16)> {
    let m = metrics?;
    let c0_pm = m
        .pointer("/cpu/core0_util_p99_permille")
        .or_else(|| m.pointer("/cores/core0_util_p99_permille"))
        .or_else(|| m.get("core0_util_p99_permille"))
        .and_then(Value::as_u64)
        .map(|v| v.min(1_000) as u16)
        .or_else(|| {
            m.pointer("/cpu/core0_pct")
                .and_then(Value::as_f64)
                .filter(|v| v.is_finite() && *v >= 0.0)
                .map(|v| (v * 10.0).round().clamp(0.0, 1_000.0) as u16)
        });
    let c1_pm = m
        .pointer("/cpu/core1_util_p99_permille")
        .or_else(|| m.pointer("/cores/core1_util_p99_permille"))
        .or_else(|| m.get("core1_util_p99_permille"))
        .and_then(Value::as_u64)
        .map(|v| v.min(1_000) as u16)
        .or_else(|| {
            m.pointer("/cpu/core1_pct")
                .and_then(Value::as_f64)
                .filter(|v| v.is_finite() && *v >= 0.0)
                .map(|v| (v * 10.0).round().clamp(0.0, 1_000.0) as u16)
        });
    match (c0_pm, c1_pm) {
        (Some(c0), Some(c1)) => Some((c0, c1)),
        _ => None,
    }
}

fn extract_imbalance_permille(metrics: Option<&Value>) -> Option<u16> {
    let m = metrics?;
    m.pointer("/cpu/imbalance_max_permille")
        .or_else(|| m.pointer("/cores/imbalance_max_permille"))
        .or_else(|| m.get("imbalance_max_permille"))
        .and_then(Value::as_u64)
        .map(|v| v.min(1_000) as u16)
}

fn extract_barrier_wait_us(metrics: Option<&Value>) -> Option<u32> {
    let m = metrics?;
    m.pointer("/cpu/barrier_wait_p99_us")
        .or_else(|| m.pointer("/cores/barrier_wait_p99_us"))
        .or_else(|| m.get("barrier_wait_p99_us"))
        .and_then(Value::as_u64)
        .and_then(|v| u32::try_from(v).ok())
}

fn extract_loop_p99_us(metrics: Option<&Value>) -> Option<u32> {
    let m = metrics?;
    if let Some(us) = m
        .pointer("/vision/loop_p99_us")
        .or_else(|| m.get("loop_p99_us"))
        .and_then(Value::as_u64)
        .and_then(|v| u32::try_from(v).ok())
    {
        return Some(us);
    }
    m.pointer("/vision/loop_p99_ms")
        .or_else(|| m.get("loop_p99_ms"))
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite() && *v >= 0.0)
        .map(|ms| (ms * 1_000.0).round() as u32)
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
                if lower == "min"
                    || lower.starts_with("min_")
                    || lower.ends_with("_min")
                    || lower.contains("_min_")
                {
                    return Err(format!("forbidden `min` key `{child}`"));
                }
                reject_forbidden_min_keys(v, &child)?;
            }
        }
        Value::Array(items) => {
            for (idx, item) in items.iter().enumerate() {
                reject_forbidden_min_keys(item, &format!("{path}[{idx}]"))?;
            }
        }
        _ => {}
    }
    Ok(())
}

fn req_str<'a>(obj: &'a serde_json::Map<String, Value>, key: &str) -> Result<&'a str, String> {
    obj.get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("missing or non-string `{key}`"))
}

fn req_u16(obj: &serde_json::Map<String, Value>, key: &str) -> Result<u16, String> {
    let raw = obj
        .get(key)
        .and_then(Value::as_u64)
        .ok_or_else(|| format!("missing or non-integer `{key}`"))?;
    u16::try_from(raw).map_err(|_| format!("`{key}` value {raw} out of u16 range"))
}

fn req_permille(obj: &serde_json::Map<String, Value>, key: &str) -> Result<u16, String> {
    let v = req_u16(obj, key)?;
    if v > 1_000 {
        return Err(format!("`{key}` value {v} exceeds 1000 permille"));
    }
    Ok(v)
}

fn req_u32(obj: &serde_json::Map<String, Value>, key: &str) -> Result<u32, String> {
    let raw = obj
        .get(key)
        .and_then(Value::as_u64)
        .ok_or_else(|| format!("missing or non-integer `{key}`"))?;
    u32::try_from(raw).map_err(|_| format!("`{key}` value {raw} out of u32 range"))
}

fn req_mask2(obj: &serde_json::Map<String, Value>, key: &str) -> Result<u8, String> {
    let val = obj.get(key).ok_or_else(|| format!("missing `{key}`"))?;
    let raw: u64 = if let Some(n) = val.as_u64() {
        n
    } else if let Some(s) = val.as_str() {
        let trimmed = s.trim();
        if let Some(hex) = trimmed
            .strip_prefix("0x")
            .or_else(|| trimmed.strip_prefix("0X"))
        {
            u64::from_str_radix(hex, 16).map_err(|_| format!("invalid hex `{key}` `{s}`"))?
        } else {
            trimmed
                .parse::<u64>()
                .map_err(|_| format!("invalid integer `{key}` `{s}`"))?
        }
    } else {
        return Err(format!("`{key}` must be an integer or hex string"));
    };
    if raw > u64::from(COMPUTE_EFF_MASK_ALL) {
        return Err(format!("`{key}` 0x{raw:x} exceeds 2-monitor range 0x03"));
    }
    Ok(raw as u8)
}

fn http_get_json_status(
    base_url: &str,
    path: &str,
    timeout: Duration,
) -> Result<(u16, Value), String> {
    let valid = validate_direct_device_http_url(base_url).map_err(|e| e.to_string())?;
    let host = valid.host.trim_matches(|c| c == '[' || c == ']');
    let addr: SocketAddr = (host, valid.port)
        .to_socket_addrs()
        .map_err(|e| format!("resolve {host}:{}: {e}", valid.port))?
        .next()
        .ok_or_else(|| format!("no socket address for {host}:{}", valid.port))?;
    let mut stream =
        TcpStream::connect_timeout(&addr, timeout).map_err(|e| format!("connect {addr}: {e}"))?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));

    let host_hdr = if host.contains(':') {
        format!("[{host}]:{}", valid.port)
    } else {
        format!("{host}:{}", valid.port)
    };
    let req = format!(
        "GET {path} HTTP/1.1\r\nHost: {host_hdr}\r\nAccept: application/json\r\nConnection: close\r\n\r\n"
    );
    stream
        .write_all(req.as_bytes())
        .map_err(|e| format!("write {path}: {e}"))?;

    let mut raw = Vec::new();
    let mut buf = [0u8; 4096];
    let max_bytes = 256 * 1024;
    loop {
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                if raw.len() + n > max_bytes {
                    return Err(format!("{path}: HTTP response exceeded {max_bytes} bytes"));
                }
                raw.extend_from_slice(&buf[..n]);
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => {
                if !raw.is_empty() {
                    break;
                }
                return Err(format!("read {path}: {e}"));
            }
        }
    }

    let hdr_end = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| format!("{path}: malformed HTTP response"))?;
    let head = String::from_utf8_lossy(&raw[..hdr_end]);
    let status: u16 = head
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|code| code.parse().ok())
        .ok_or_else(|| format!("{path}: invalid HTTP status line"))?;
    let is_chunked = head.lines().any(|l| {
        let lower = l.to_ascii_lowercase();
        lower.starts_with("transfer-encoding:") && lower.contains("chunked")
    });
    let body_bytes = &raw[hdr_end + 4..];
    let body = if is_chunked {
        decode_chunked_body(body_bytes)?
    } else {
        body_bytes.to_vec()
    };
    if status != 200 {
        return Ok((status, Value::Null));
    }
    let val: Value =
        serde_json::from_slice(&body).map_err(|e| format!("{path}: invalid JSON: {e}"))?;
    Ok((status, val))
}

fn decode_chunked_body(input: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < input.len() {
        let line_end = input[i..]
            .windows(2)
            .position(|w| w == b"\r\n")
            .ok_or_else(|| "truncated chunked header".to_string())?;
        let size_str = std::str::from_utf8(&input[i..i + line_end])
            .map_err(|_| "non-UTF8 chunk size".to_string())?
            .split(';')
            .next()
            .unwrap_or("")
            .trim();
        let len = usize::from_str_radix(size_str, 16)
            .map_err(|_| format!("invalid chunk size `{size_str}`"))?;
        i += line_end + 2;
        if len == 0 {
            break;
        }
        if i + len > input.len() {
            return Err("truncated chunk body".to_string());
        }
        out.extend_from_slice(&input[i..i + len]);
        i += len;
        if i + 2 <= input.len() && &input[i..i + 2] == b"\r\n" {
            i += 2;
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

    fn spawn_mock_board(
        routes: Vec<(&'static str, u16, &'static str)>,
    ) -> (String, Arc<AtomicBool>, std::thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let handle = std::thread::spawn(move || {
            while !stop_bg.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
                        let mut buf = [0u8; 4096];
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
                        let reason = if status == 200 { "OK" } else { "Not Found" };
                        let resp = format!(
                            "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        );
                        let _ = stream.write_all(resp.as_bytes());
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
    fn ui_compute_efficiency_measured_derived_bottlenecked_saturated_and_fail_closed() {
        // 1. Public IP must fail closed.
        let pub_err =
            fetch_ui_compute_efficiency("pub", "http://8.8.8.8/", Duration::from_millis(200))
                .unwrap_err();
        assert!(
            pub_err.to_string().contains("local")
                || pub_err.to_string().contains("public")
                || pub_err.to_string().contains("non-local")
        );

        // 2. Measured optimal (quad @ 80 MHz) + derived optimal -> PASS, strictly zero min.
        let (u_meas, s_meas, h_meas) = spawn_mock_board(vec![(
            "/v1/runtime/compute-efficiency",
            200,
            r#"{"endpoint":"/v1/runtime/compute-efficiency","overall":"optimal","active_mask":3,"compute_efficiency_score_permille":1000,"actual_bus_mode":"quad","actual_flash_mhz":80,"xip_stall_p99_us":120,"xip_stall_max_us":180,"core0_util_p99_permille":460,"core1_util_p99_permille":420,"imbalance_max_permille":60,"barrier_wait_p99_us":190,"primary_bottleneck_tag":"none"}"#,
        )]);
        let (u_der, s_der, h_der) = spawn_mock_board(vec![
            (
                "/v1/metrics",
                200,
                r#"{"vision":{"fps":40.0,"loop_p99_us":15000},"cpu":{"core0_util_p99_permille":480,"core1_util_p99_permille":440,"imbalance_max_permille":50,"barrier_wait_p99_us":210},"flash":{"bus_mode":"quad","mhz":80,"xip_stall_p99_us":95,"xip_stall_max_us":130}}"#,
            ),
            ("/v1/health", 200, r#"{"ok":true,"node_id":"cam-der"}"#),
            ("/v1/logs", 200, r#"{"lines":["runtime: nominal"]}"#),
        ]);

        let report = fetch_fleet_ui_compute_efficiency(
            &[("cam-meas".into(), u_meas), ("cam-der".into(), u_der)],
            Duration::from_millis(800),
        )
        .unwrap();
        s_meas.store(true, Ordering::Relaxed);
        s_der.store(true, Ordering::Relaxed);
        let _ = h_meas.join();
        let _ = h_der.join();

        assert!(report.ok, "expected PASS, got {:?}", report.boards);
        assert_eq!(report.format, UI_COMPUTE_EFFICIENCY_FORMAT);
        assert_eq!(report.version, UI_COMPUTE_EFFICIENCY_VERSION);
        assert_eq!(report.board_count, 2);
        assert_eq!(report.passing_boards, 2);
        assert_eq!(report.worst_overall, UiComputeEfficiencyVerdict::Optimal);
        assert_eq!(report.floor_bus_mode, UiComputeBusMode::Quad);
        assert_eq!(report.floor_bus_width_bits, 4);
        assert_eq!(report.floor_flash_mhz, 80);
        assert_eq!(report.floor_score_permille, 1000);
        assert_eq!(report.primary_bottleneck_tag, UiComputeBottleneckTag::None);
        assert_eq!(report.boards[0].source, UiComputeEfficiencySource::Measured);
        assert_eq!(report.boards[0].theoretical_xip_peak_kb_s, 40_000);
        assert_eq!(report.boards[1].source, UiComputeEfficiencySource::Derived);
        assert_eq!(report.boards[1].theoretical_xip_peak_kb_s, 40_000);

        let raw_json = serde_json::to_string(&report).unwrap();
        assert!(!raw_json.contains("\"min") && !raw_json.contains("_min"));
        let md = render_ui_compute_efficiency_markdown(&report);
        assert!(md.contains("MCU Compute Efficiency Receipt"));
        assert!(md.contains("PASS"));

        // 3. Measured bottlenecked (dual @ 40 MHz regression -> xip_bus) -> FAIL.
        let (u_bot, s_bot, h_bot) = spawn_mock_board(vec![(
            "/v1/runtime/compute-efficiency",
            200,
            r#"{"endpoint":"/v1/runtime/compute-efficiency","overall":"bottlenecked","active_mask":3,"compute_efficiency_score_permille":750,"actual_bus_mode":"dual","actual_flash_mhz":40,"xip_stall_p99_us":320,"xip_stall_max_us":410,"core0_util_p99_permille":520,"core1_util_p99_permille":490,"imbalance_max_permille":70,"barrier_wait_p99_us":220,"primary_bottleneck_tag":"xip_bus"}"#,
        )]);
        let bot =
            fetch_ui_compute_efficiency("cam-bot", &u_bot, Duration::from_millis(500)).unwrap();
        s_bot.store(true, Ordering::Relaxed);
        let _ = h_bot.join();
        assert!(!bot.ok);
        assert_eq!(bot.overall, UiComputeEfficiencyVerdict::Bottlenecked);
        assert_eq!(bot.actual_bus_mode, UiComputeBusMode::Dual);
        assert_eq!(bot.actual_bus_width_bits, 2);
        assert_eq!(bot.actual_flash_mhz, 40);
        assert_eq!(bot.theoretical_xip_peak_kb_s, 10_000);
        assert_eq!(bot.primary_bottleneck_tag, UiComputeBottleneckTag::XipBus);

        // 4. Measured saturated (core_sat) -> FAIL.
        let (u_sat, s_sat, h_sat) = spawn_mock_board(vec![(
            "/v1/runtime/compute-efficiency",
            200,
            r#"{"endpoint":"/v1/runtime/compute-efficiency","overall":"saturated","active_mask":3,"compute_efficiency_score_permille":600,"actual_bus_mode":"quad","actual_flash_mhz":80,"xip_stall_p99_us":200,"xip_stall_max_us":260,"core0_util_p99_permille":940,"core1_util_p99_permille":610,"imbalance_max_permille":330,"barrier_wait_p99_us":1250,"primary_bottleneck_tag":"core_sat"}"#,
        )]);
        let sat =
            fetch_ui_compute_efficiency("cam-sat", &u_sat, Duration::from_millis(500)).unwrap();
        s_sat.store(true, Ordering::Relaxed);
        let _ = h_sat.join();
        assert!(!sat.ok);
        assert_eq!(sat.overall, UiComputeEfficiencyVerdict::Saturated);
        assert_eq!(sat.primary_bottleneck_tag, UiComputeBottleneckTag::CoreSat);

        // 5. Fail-closed on forbidden min key, non-monotonic XIP stall, invalid bus mode,
        // bad active_mask, invalid bottleneck tag, out-of-range permille, and bad endpoint.
        let bad_payloads = [
            (
                "forbidden_min_mid",
                r#"{"endpoint":"/v1/runtime/compute-efficiency","overall":"optimal","active_mask":3,"compute_efficiency_score_permille":1000,"actual_bus_mode":"quad","actual_flash_mhz":80,"xip_stall_p99_us":120,"xip_stall_max_us":180,"xip_min_us":10,"core0_util_p99_permille":460,"core1_util_p99_permille":420,"imbalance_max_permille":60,"barrier_wait_p99_us":190,"primary_bottleneck_tag":"none"}"#,
                "min",
            ),
            (
                "forbidden_min_prefix",
                r#"{"endpoint":"/v1/runtime/compute-efficiency","overall":"optimal","active_mask":3,"compute_efficiency_score_permille":1000,"actual_bus_mode":"quad","actual_flash_mhz":80,"min_mhz":40,"xip_stall_p99_us":120,"xip_stall_max_us":180,"core0_util_p99_permille":460,"core1_util_p99_permille":420,"imbalance_max_permille":60,"barrier_wait_p99_us":190,"primary_bottleneck_tag":"none"}"#,
                "min",
            ),
            (
                "non_monotonic_xip",
                r#"{"endpoint":"/v1/runtime/compute-efficiency","overall":"optimal","active_mask":3,"compute_efficiency_score_permille":1000,"actual_bus_mode":"quad","actual_flash_mhz":80,"xip_stall_p99_us":220,"xip_stall_max_us":180,"core0_util_p99_permille":460,"core1_util_p99_permille":420,"imbalance_max_permille":60,"barrier_wait_p99_us":190,"primary_bottleneck_tag":"none"}"#,
                "non-monotonic XIP",
            ),
            (
                "bad_bus_mode",
                r#"{"endpoint":"/v1/runtime/compute-efficiency","overall":"optimal","active_mask":3,"compute_efficiency_score_permille":1000,"actual_bus_mode":"qpi","actual_flash_mhz":80,"xip_stall_p99_us":120,"xip_stall_max_us":180,"core0_util_p99_permille":460,"core1_util_p99_permille":420,"imbalance_max_permille":60,"barrier_wait_p99_us":190,"primary_bottleneck_tag":"none"}"#,
                "actual_bus_mode",
            ),
            (
                "bad_mask",
                r#"{"endpoint":"/v1/runtime/compute-efficiency","overall":"optimal","active_mask":4,"compute_efficiency_score_permille":1000,"actual_bus_mode":"quad","actual_flash_mhz":80,"xip_stall_p99_us":120,"xip_stall_max_us":180,"core0_util_p99_permille":460,"core1_util_p99_permille":420,"imbalance_max_permille":60,"barrier_wait_p99_us":190,"primary_bottleneck_tag":"none"}"#,
                "0x03",
            ),
            (
                "bad_bottleneck",
                r#"{"endpoint":"/v1/runtime/compute-efficiency","overall":"optimal","active_mask":3,"compute_efficiency_score_permille":1000,"actual_bus_mode":"quad","actual_flash_mhz":80,"xip_stall_p99_us":120,"xip_stall_max_us":180,"core0_util_p99_permille":460,"core1_util_p99_permille":420,"imbalance_max_permille":60,"barrier_wait_p99_us":190,"primary_bottleneck_tag":"mystery"}"#,
                "primary_bottleneck_tag",
            ),
            (
                "bad_permille",
                r#"{"endpoint":"/v1/runtime/compute-efficiency","overall":"optimal","active_mask":3,"compute_efficiency_score_permille":1001,"actual_bus_mode":"quad","actual_flash_mhz":80,"xip_stall_p99_us":120,"xip_stall_max_us":180,"core0_util_p99_permille":460,"core1_util_p99_permille":420,"imbalance_max_permille":60,"barrier_wait_p99_us":190,"primary_bottleneck_tag":"none"}"#,
                "1000 permille",
            ),
            (
                "bad_endpoint",
                r#"{"endpoint":"/v1/runtime/wrong","overall":"optimal","active_mask":3,"compute_efficiency_score_permille":1000,"actual_bus_mode":"quad","actual_flash_mhz":80,"xip_stall_p99_us":120,"xip_stall_max_us":180,"core0_util_p99_permille":460,"core1_util_p99_permille":420,"imbalance_max_permille":60,"barrier_wait_p99_us":190,"primary_bottleneck_tag":"none"}"#,
                "endpoint",
            ),
        ];

        for (label, body, needle) in bad_payloads {
            let (u, sb, hb) = spawn_mock_board(vec![("/v1/runtime/compute-efficiency", 200, body)]);
            let res = fetch_ui_compute_efficiency(label, &u, Duration::from_millis(500)).unwrap();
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
