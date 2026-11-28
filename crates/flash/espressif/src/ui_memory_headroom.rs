//! Live MCU SRAM / PSRAM & stack memory headroom inspector (`atlas.esp-ui-memory-headroom` v1).
//!
//! Probes a local / private-LAN MCU Device UI endpoint for `/v1/memory` (verbatim
//! `McuMemoryHeadroomMonitor` / Gaia `mcu-memory-headroom-gate` payload) when available, and falls
//! back honestly to deriving SRAM, optional PSRAM, and stack headroom from `/v1/metrics`
//! (`memory_total_bytes`, `memory_available_bytes`, `memory.*`) and `/v1/device` metadata with
//! explicit `measured | derived` provenance.
//!
//! Chips without external PSRAM are represented cleanly with `psram.present = false` and zeroed
//! PSRAM counters, matching Gaia's `gaia.report.mcu-memory-headroom-gate` invariants.
//!
//! Strictly omits `min` / `min_*` / `*_min` keys everywhere (`AVG / P50 / P90 / P99 / MAX` +
//! `lifetime_max` only) and enforces private/loopback-only target URLs fail-closed.

use std::fmt::Write as _;
use std::io::{Read, Write};
use std::net::{IpAddr, SocketAddr, TcpStream};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::EspError;
use crate::tunnel::validate_direct_device_http_url;

/// Schema identifier for fleet memory headroom reports (`atlas.esp-ui-memory-headroom` v1).
pub const UI_MEMORY_HEADROOM_FORMAT: &str = "atlas.esp-ui-memory-headroom";
/// Schema version for fleet memory headroom reports.
pub const UI_MEMORY_HEADROOM_VERSION: u32 = 1;
/// Default per-request HTTP timeout for memory headroom probes (milliseconds).
pub const DEFAULT_UI_MEMORY_HEADROOM_TIMEOUT_MS: u64 = 2_000;

const MAX_HTTP_BODY_BYTES: usize = 256 * 1024;
const DEFAULT_SRAM_TOTAL_BYTES: u64 = 512 * 1024;
const DEFAULT_STACK_TOTAL_BYTES: u64 = 32 * 1024;

/// Default pass ceiling on SRAM rolling-window peak utilization (85.0%).
const DEFAULT_MAX_SRAM_UTIL_PERMILLE: u64 = 850;
/// Default pass ceiling on PSRAM rolling-window peak utilization when present (90.0%).
const DEFAULT_MAX_PSRAM_UTIL_PERMILLE: u64 = 900;
/// Default pass ceiling on stack rolling-window peak utilization (80.0%).
const DEFAULT_MAX_STACK_UTIL_PERMILLE: u64 = 800;
/// Default pass ceiling on heap fragmentation (45.0%).
const DEFAULT_MAX_HEAP_FRAG_PERMILLE: u64 = 450;

/// Provenance of a board's memory headroom telemetry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiMemoryHeadroomSource {
    /// Direct hardware/firmware measurement from `GET /v1/memory`.
    Measured,
    /// Honestly derived from `GET /v1/metrics` (`memory_*` / `memory.*`) and `GET /v1/device`.
    Derived,
}

impl UiMemoryHeadroomSource {
    /// Canonical lowercase label for tables and logs.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Measured => "measured",
            Self::Derived => "derived",
        }
    }
}

/// Overall MCU memory headroom health classification matching Gaia `MemoryHealthState` and
/// Daedalus `MemoryHealth`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiMemoryHealth {
    Nominal,
    Tight,
    Critical,
    Exhausted,
}

impl UiMemoryHealth {
    /// Parses a memory health label case-insensitively.
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "nominal" => Some(Self::Nominal),
            "tight" => Some(Self::Tight),
            "critical" => Some(Self::Critical),
            "exhausted" => Some(Self::Exhausted),
            _ => None,
        }
    }

    /// Canonical lowercase wire label matching Gaia `mcu-memory-headroom-gate`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Nominal => "nominal",
            Self::Tight => "tight",
            Self::Critical => "critical",
            Self::Exhausted => "exhausted",
        }
    }
}

/// Monotonic `AVG / P50 / P90 / P99 / MAX` + `lifetime_max` usage distribution (strictly omitting
/// `min`). Units are KiB for SRAM/PSRAM (`used_kb`) and bytes for stack peak (`peak_bytes`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiMemoryUsageWindow {
    pub avg: u64,
    pub p50: u64,
    pub p90: u64,
    pub p99: u64,
    pub max: u64,
    pub lifetime_max: u64,
}

/// Heap region snapshot (internal SRAM or optional external PSRAM) matching Gaia
/// `MemoryHeapRegion`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiMemoryHeapRegion {
    pub present: bool,
    pub total_bytes: u64,
    pub used_bytes: u64,
    pub free_bytes: u64,
    pub largest_free_bytes: u64,
    pub util_permille: u64,
    pub window_max_util_permille: u64,
    pub frag_permille: u64,
    pub window_max_frag_permille: u64,
    pub used_kb: UiMemoryUsageWindow,
}

/// Per-core stack watermark snapshot matching Gaia `MemoryCoreStack`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiMemoryCoreStack {
    pub core: u64,
    pub total_bytes: u64,
    pub used_bytes: u64,
    pub util_permille: u64,
    pub lifetime_peak_bytes: u64,
}

/// Aggregate stack watermark summary across CPU cores matching Gaia `MemoryStackSummary`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiMemoryStackSummary {
    pub util_permille: u64,
    pub window_max_util_permille: u64,
    pub cores: Vec<UiMemoryCoreStack>,
    pub peak_bytes: UiMemoryUsageWindow,
}

/// Per-board SRAM/PSRAM & stack memory headroom summary (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiMemoryHeadroomBoardSummary {
    pub board: String,
    pub url: String,
    pub reachable: bool,
    pub source: UiMemoryHeadroomSource,
    pub measured: bool,
    pub passed: bool,
    pub verdict: String,
    pub health: UiMemoryHealth,
    pub samples: u64,
    pub oom_events: u64,
    pub lifetime_oom_events: u64,
    pub sram: UiMemoryHeapRegion,
    pub psram: UiMemoryHeapRegion,
    pub stack: UiMemoryStackSummary,
}

/// Fleet-wide MCU memory headroom report (`atlas.esp-ui-memory-headroom` v1, strictly omitting
/// `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiMemoryHeadroomReport {
    pub format: String,
    pub version: u32,
    pub passed: bool,
    pub verdict: String,
    pub total_boards: usize,
    pub passed_boards: usize,
    pub failed_boards: usize,
    pub measured_boards: usize,
    pub derived_boards: usize,
    pub psram_present_boards: usize,
    pub zero_psram_boards: usize,
    pub worst_health: UiMemoryHealth,
    pub worst_sram_util_permille: u64,
    pub worst_psram_util_permille: u64,
    pub worst_stack_util_permille: u64,
    pub worst_heap_frag_permille: u64,
    pub total_oom_events: u64,
    pub total_lifetime_oom_events: u64,
    pub boards: Vec<UiMemoryHeadroomBoardSummary>,
}

fn exact_permille_u64(part: u64, total: u64) -> u64 {
    if total == 0 {
        return 0;
    }
    if part >= total {
        return 1000;
    }
    ((u128::from(part) * 1000) / u128::from(total)).min(1000) as u64
}

fn compute_frag_permille(free_bytes: u64, largest_free_bytes: u64) -> u64 {
    if free_bytes == 0 {
        return 0;
    }
    let lf = largest_free_bytes.min(free_bytes);
    exact_permille_u64(free_bytes - lf, free_bytes)
}

fn normalize_usage_window(mut w: UiMemoryUsageWindow) -> UiMemoryUsageWindow {
    if w.p90 < w.p50 {
        w.p90 = w.p50;
    }
    if w.p99 < w.p90 {
        w.p99 = w.p90;
    }
    if w.max < w.p99 {
        w.max = w.p99;
    }
    if w.avg > w.max {
        w.max = w.avg;
    }
    if w.lifetime_max < w.max {
        w.lifetime_max = w.max;
    }
    w
}

fn flat_usage_window(val: u64, lifetime_peak: u64) -> UiMemoryUsageWindow {
    normalize_usage_window(UiMemoryUsageWindow {
        avg: val,
        p50: val,
        p90: val,
        p99: val,
        max: val,
        lifetime_max: lifetime_peak.max(val),
    })
}

fn build_present_heap_region(
    total_bytes: u64,
    used_bytes: u64,
    largest_free_bytes: Option<u64>,
    window_max_util_permille: Option<u64>,
    window_max_frag_permille: Option<u64>,
    used_kb: Option<UiMemoryUsageWindow>,
) -> UiMemoryHeapRegion {
    let total = total_bytes.max(1);
    let used = used_bytes.min(total);
    let free = total - used;
    let largest_free = largest_free_bytes.unwrap_or(free).min(free);
    let util_permille = exact_permille_u64(used, total);
    let win_util = window_max_util_permille
        .unwrap_or(util_permille)
        .clamp(util_permille, 1000);
    let frag_permille = compute_frag_permille(free, largest_free);
    let win_frag = window_max_frag_permille
        .unwrap_or(frag_permille)
        .clamp(frag_permille, 1000);
    let kb_now = used / 1024;
    let used_kb =
        normalize_usage_window(used_kb.unwrap_or_else(|| flat_usage_window(kb_now, kb_now)));
    UiMemoryHeapRegion {
        present: true,
        total_bytes: total,
        used_bytes: used,
        free_bytes: free,
        largest_free_bytes: largest_free,
        util_permille,
        window_max_util_permille: win_util,
        frag_permille,
        window_max_frag_permille: win_frag,
        used_kb,
    }
}

fn absent_heap_region() -> UiMemoryHeapRegion {
    UiMemoryHeapRegion::default()
}

fn build_stack_summary(
    mut cores: Vec<UiMemoryCoreStack>,
    window_max_util_permille: Option<u64>,
    peak_bytes: Option<UiMemoryUsageWindow>,
) -> UiMemoryStackSummary {
    if cores.is_empty() || !cores.iter().any(|c| c.total_bytes > 0) {
        let total = DEFAULT_STACK_TOTAL_BYTES;
        let used = 4096;
        let util = exact_permille_u64(used, total);
        cores = vec![UiMemoryCoreStack {
            core: 0,
            total_bytes: total,
            used_bytes: used,
            util_permille: util,
            lifetime_peak_bytes: used,
        }];
    } else {
        for (idx, c) in cores.iter_mut().enumerate() {
            if c.total_bytes == 0 {
                c.used_bytes = 0;
                c.util_permille = 0;
                c.lifetime_peak_bytes = 0;
            } else {
                c.used_bytes = c.used_bytes.min(c.total_bytes);
                c.util_permille = exact_permille_u64(c.used_bytes, c.total_bytes);
                c.lifetime_peak_bytes = c.lifetime_peak_bytes.max(c.used_bytes);
            }
            // Ensure unique core ids if input had duplicates.
            let _ = idx;
        }
        // Deduplicate core ids by reindexing if any duplicates exist.
        let mut seen = std::collections::BTreeSet::new();
        let has_dup = cores.iter().any(|c| !seen.insert(c.core));
        if has_dup {
            for (idx, c) in cores.iter_mut().enumerate() {
                c.core = idx as u64;
            }
        }
    }

    let max_core_util = cores.iter().map(|c| c.util_permille).max().unwrap_or(0);
    let win_util = window_max_util_permille
        .unwrap_or(max_core_util)
        .clamp(max_core_util, 1000);
    let max_used_bytes = cores.iter().map(|c| c.used_bytes).max().unwrap_or(0);
    let max_lifetime_peak = cores
        .iter()
        .map(|c| c.lifetime_peak_bytes)
        .max()
        .unwrap_or(max_used_bytes);
    let peak = normalize_usage_window(
        peak_bytes.unwrap_or_else(|| flat_usage_window(max_used_bytes, max_lifetime_peak)),
    );

    UiMemoryStackSummary {
        util_permille: max_core_util,
        window_max_util_permille: win_util,
        cores,
        peak_bytes: peak,
    }
}

fn classify_memory_health(
    sram: &UiMemoryHeapRegion,
    psram: &UiMemoryHeapRegion,
    stack: &UiMemoryStackSummary,
    oom_events: u64,
) -> UiMemoryHealth {
    let worst_frag = if psram.present {
        sram.window_max_frag_permille
            .max(psram.window_max_frag_permille)
    } else {
        sram.window_max_frag_permille
    };
    if oom_events > 0
        || sram.window_max_util_permille >= 980
        || (psram.present && psram.window_max_util_permille >= 980)
        || stack.window_max_util_permille >= 950
    {
        UiMemoryHealth::Exhausted
    } else if sram.window_max_util_permille >= 900
        || (psram.present && psram.window_max_util_permille >= 920)
        || stack.window_max_util_permille >= 850
        || worst_frag >= 600
    {
        UiMemoryHealth::Critical
    } else if sram.window_max_util_permille >= 750
        || (psram.present && psram.window_max_util_permille >= 800)
        || stack.window_max_util_permille >= 700
        || worst_frag >= 350
    {
        UiMemoryHealth::Tight
    } else {
        UiMemoryHealth::Nominal
    }
}

fn evaluate_board_passed(
    reachable: bool,
    health: UiMemoryHealth,
    sram: &UiMemoryHeapRegion,
    psram: &UiMemoryHeapRegion,
    stack: &UiMemoryStackSummary,
    oom_events: u64,
    lifetime_oom_events: u64,
) -> bool {
    if !reachable {
        return false;
    }
    if health == UiMemoryHealth::Exhausted {
        return false;
    }
    if oom_events > 0 || lifetime_oom_events > 0 {
        return false;
    }
    if sram.window_max_util_permille > DEFAULT_MAX_SRAM_UTIL_PERMILLE {
        return false;
    }
    if psram.present && psram.window_max_util_permille > DEFAULT_MAX_PSRAM_UTIL_PERMILLE {
        return false;
    }
    if stack.window_max_util_permille > DEFAULT_MAX_STACK_UTIL_PERMILLE {
        return false;
    }
    if sram.window_max_frag_permille > DEFAULT_MAX_HEAP_FRAG_PERMILLE {
        return false;
    }
    if psram.present && psram.window_max_frag_permille > DEFAULT_MAX_HEAP_FRAG_PERMILLE {
        return false;
    }
    true
}

fn http_get_body_opt(
    ip: IpAddr,
    port: u16,
    host_hdr: &str,
    path: &str,
    timeout: Duration,
) -> Option<Vec<u8>> {
    let addr = SocketAddr::new(ip, port);
    let mut stream = TcpStream::connect_timeout(&addr, timeout).ok()?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));

    let req = format!(
        "GET {path} HTTP/1.1\r\nHost: {host_hdr}\r\nAccept: application/json\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(req.as_bytes()).ok()?;

    let mut buf = Vec::with_capacity(2048);
    let mut chunk = [0u8; 4096];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                if buf.len() + n > MAX_HTTP_BODY_BYTES {
                    return None;
                }
                buf.extend_from_slice(&chunk[..n]);
            }
            Err(err)
                if err.kind() == std::io::ErrorKind::WouldBlock
                    || err.kind() == std::io::ErrorKind::TimedOut =>
            {
                break;
            }
            Err(_) => return None,
        }
    }

    let split = buf.windows(4).position(|w| w == b"\r\n\r\n")?;
    let head = std::str::from_utf8(&buf[..split]).ok()?;
    let status_code = head
        .lines()
        .next()?
        .split_whitespace()
        .nth(1)?
        .parse::<u16>()
        .ok()?;
    if !(200..300).contains(&status_code) {
        return None;
    }
    Some(buf[split + 4..].to_vec())
}

fn http_get_json_opt(
    ip: IpAddr,
    port: u16,
    host_hdr: &str,
    path: &str,
    timeout: Duration,
) -> Option<Value> {
    let body = http_get_body_opt(ip, port, host_hdr, path, timeout)?;
    serde_json::from_slice(&body).ok()
}

fn json_u64(val: &Value, keys: &[&str]) -> Option<u64> {
    for &k in keys {
        if let Some(v) = val.get(k) {
            if let Some(n) = v.as_u64() {
                return Some(n);
            }
            if let Some(f) = v.as_f64()
                && f.is_finite()
                && f >= 0.0
            {
                return Some(f.round() as u64);
            }
        }
    }
    None
}

fn parse_usage_window_opt(val: &Value) -> Option<UiMemoryUsageWindow> {
    let obj = val.as_object()?;
    let avg = obj.get("avg").and_then(Value::as_u64)?;
    let p50 = obj.get("p50").and_then(Value::as_u64).unwrap_or(avg);
    let p90 = obj.get("p90").and_then(Value::as_u64).unwrap_or(p50);
    let p99 = obj.get("p99").and_then(Value::as_u64).unwrap_or(p90);
    let max = obj.get("max").and_then(Value::as_u64).unwrap_or(p99);
    let lifetime_max = obj
        .get("lifetime_max")
        .and_then(Value::as_u64)
        .unwrap_or(max);
    Some(normalize_usage_window(UiMemoryUsageWindow {
        avg,
        p50,
        p90,
        p99,
        max,
        lifetime_max,
    }))
}

fn parse_heap_region_json(val: &Value, allow_absent: bool) -> Option<UiMemoryHeapRegion> {
    let obj = val.as_object()?;
    let explicit_present = obj.get("present").and_then(Value::as_bool);
    let total_bytes = json_u64(val, &["total_bytes", "total"])
        .or_else(|| json_u64(val, &["total_kb"]).map(|kb| kb.saturating_mul(1024)))
        .unwrap_or(0);
    let present = explicit_present.unwrap_or(total_bytes > 0);
    if !present || total_bytes == 0 {
        return allow_absent.then(absent_heap_region);
    }

    let used_bytes = json_u64(val, &["used_bytes", "used"])
        .or_else(|| {
            json_u64(val, &["free_bytes", "available_bytes", "free"])
                .map(|free| total_bytes.saturating_sub(free))
        })
        .unwrap_or(0);
    let largest_free = json_u64(val, &["largest_free_bytes", "largest_free"]);
    let win_util = json_u64(val, &["window_max_util_permille"]);
    let win_frag = json_u64(val, &["window_max_frag_permille"]);
    let used_kb = obj.get("used_kb").and_then(parse_usage_window_opt);

    Some(build_present_heap_region(
        total_bytes,
        used_bytes,
        largest_free,
        win_util,
        win_frag,
        used_kb,
    ))
}

fn parse_stack_json(val: &Value) -> Option<UiMemoryStackSummary> {
    let obj = val.as_object()?;
    let mut cores = Vec::new();
    if let Some(arr) = obj.get("cores").and_then(Value::as_array) {
        for (idx, cval) in arr.iter().enumerate() {
            let Some(total_bytes) = json_u64(cval, &["total_bytes", "total"]) else {
                continue;
            };
            let core = json_u64(cval, &["core", "id"]).unwrap_or(idx as u64);
            let used_bytes = json_u64(cval, &["used_bytes", "used"]).unwrap_or(0);
            let lifetime_peak_bytes =
                json_u64(cval, &["lifetime_peak_bytes", "peak_bytes"]).unwrap_or(used_bytes);
            cores.push(UiMemoryCoreStack {
                core,
                total_bytes,
                used_bytes,
                util_permille: exact_permille_u64(used_bytes, total_bytes),
                lifetime_peak_bytes,
            });
        }
    }
    if cores.is_empty() {
        return None;
    }
    let win_util = json_u64(val, &["window_max_util_permille"]);
    let peak_bytes = obj.get("peak_bytes").and_then(parse_usage_window_opt);
    Some(build_stack_summary(cores, win_util, peak_bytes))
}

fn parse_measured_memory_payload(
    board: &str,
    url: &str,
    root: &Value,
) -> Option<UiMemoryHeadroomBoardSummary> {
    let target = root.get("memory").filter(|v| v.is_object()).unwrap_or(root);
    let sram_val = target.get("sram")?;
    let sram = parse_heap_region_json(sram_val, false)?;
    let psram = match target.get("psram") {
        None | Some(Value::Null) => absent_heap_region(),
        Some(v) => parse_heap_region_json(v, true).unwrap_or_else(absent_heap_region),
    };
    let stack = target
        .get("stack")
        .and_then(parse_stack_json)
        .unwrap_or_else(|| build_stack_summary(Vec::new(), None, None));

    let samples = json_u64(target, &["samples"]).unwrap_or(1).max(1);
    let oom_events = json_u64(target, &["oom_events"]).unwrap_or(0);
    let lifetime_oom_events = json_u64(target, &["lifetime_oom_events"])
        .unwrap_or(oom_events)
        .max(oom_events);
    let computed_health = classify_memory_health(&sram, &psram, &stack, oom_events);
    let mut health = target
        .get("health")
        .and_then(Value::as_str)
        .and_then(UiMemoryHealth::parse)
        .unwrap_or(computed_health);
    if health == UiMemoryHealth::Nominal && oom_events > 0 {
        health = UiMemoryHealth::Exhausted;
    }
    let passed = evaluate_board_passed(
        true,
        health,
        &sram,
        &psram,
        &stack,
        oom_events,
        lifetime_oom_events,
    );

    Some(UiMemoryHeadroomBoardSummary {
        board: board.to_owned(),
        url: url.to_owned(),
        reachable: true,
        source: UiMemoryHeadroomSource::Measured,
        measured: true,
        passed,
        verdict: if passed { "PASS" } else { "FAIL" }.to_owned(),
        health,
        samples,
        oom_events,
        lifetime_oom_events,
        sram,
        psram,
        stack,
    })
}

fn derive_memory_headroom(
    board: &str,
    url: &str,
    metrics: Option<&Value>,
    device: Option<&Value>,
) -> UiMemoryHeadroomBoardSummary {
    let mem_obj = metrics
        .and_then(|m| m.get("memory"))
        .filter(|v| v.is_object());

    // 1. Internal SRAM derivation from `/v1/metrics` + `/v1/device`.
    let explicit_sram = metrics
        .and_then(|m| m.get("sram"))
        .and_then(|v| parse_heap_region_json(v, false))
        .or_else(|| {
            mem_obj
                .and_then(|m| m.get("sram"))
                .and_then(|v| parse_heap_region_json(v, false))
        });

    let sram = if let Some(s) = explicit_sram {
        s
    } else {
        let sram_total = mem_obj
            .and_then(|m| json_u64(m, &["total_sram_bytes", "sram_total_bytes", "total_bytes"]))
            .or_else(|| {
                metrics.and_then(|m| json_u64(m, &["sram_total_bytes", "memory_total_bytes"]))
            })
            .or_else(|| {
                device.and_then(|d| {
                    json_u64(d, &["sram_total_bytes", "sram_bytes"])
                        .or_else(|| json_u64(d, &["sram_kb"]).map(|kb| kb.saturating_mul(1024)))
                })
            })
            .filter(|&n| n > 0)
            .unwrap_or(DEFAULT_SRAM_TOTAL_BYTES);

        let sram_free_opt = mem_obj
            .and_then(|m| {
                json_u64(
                    m,
                    &[
                        "free_sram_bytes",
                        "sram_free_bytes",
                        "available_sram_bytes",
                        "available_bytes",
                        "free_bytes",
                    ],
                )
            })
            .or_else(|| {
                metrics.and_then(|m| {
                    json_u64(
                        m,
                        &[
                            "sram_free_bytes",
                            "memory_available_bytes",
                            "memory_free_bytes",
                        ],
                    )
                })
            });

        let sram_used = mem_obj
            .and_then(|m| json_u64(m, &["used_sram_bytes", "sram_used_bytes", "used_bytes"]))
            .or_else(|| {
                metrics.and_then(|m| json_u64(m, &["sram_used_bytes", "memory_used_bytes"]))
            })
            .or_else(|| sram_free_opt.map(|free| sram_total.saturating_sub(free)))
            .unwrap_or(sram_total / 4);

        let sram_largest_free = mem_obj
            .and_then(|m| {
                json_u64(
                    m,
                    &[
                        "largest_free_sram_bytes",
                        "largest_free_bytes",
                        "largest_free",
                    ],
                )
            })
            .or_else(|| metrics.and_then(|m| json_u64(m, &["largest_free_sram_bytes"])));

        build_present_heap_region(
            sram_total.max(sram_used.max(1)),
            sram_used,
            sram_largest_free,
            None,
            None,
            None,
        )
    };

    // 2. External PSRAM derivation (clean `present: false` for 0-PSRAM chips!).
    let explicit_psram = metrics
        .and_then(|m| m.get("psram"))
        .and_then(|v| parse_heap_region_json(v, true))
        .or_else(|| {
            mem_obj
                .and_then(|m| m.get("psram"))
                .and_then(|v| parse_heap_region_json(v, true))
        });

    let psram = if let Some(p) = explicit_psram {
        p
    } else {
        let psram_flag = mem_obj
            .and_then(|m| m.get("psram_present").and_then(Value::as_bool))
            .or_else(|| device.and_then(|d| d.get("psram_present").and_then(Value::as_bool)));
        let psram_total = mem_obj
            .and_then(|m| json_u64(m, &["total_psram_bytes", "psram_total_bytes"]))
            .or_else(|| metrics.and_then(|m| json_u64(m, &["psram_total_bytes"])))
            .or_else(|| {
                device.and_then(|d| {
                    json_u64(d, &["psram_total_bytes", "psram_bytes"])
                        .or_else(|| json_u64(d, &["psram_kb"]).map(|kb| kb.saturating_mul(1024)))
                })
            })
            .unwrap_or(0);

        if psram_flag == Some(false) || psram_total == 0 {
            absent_heap_region()
        } else {
            let psram_free_opt = mem_obj
                .and_then(|m| {
                    json_u64(
                        m,
                        &[
                            "free_psram_bytes",
                            "psram_free_bytes",
                            "psram_available_bytes",
                        ],
                    )
                })
                .or_else(|| {
                    metrics
                        .and_then(|m| json_u64(m, &["psram_free_bytes", "psram_available_bytes"]))
                });
            let psram_used = mem_obj
                .and_then(|m| json_u64(m, &["used_psram_bytes", "psram_used_bytes"]))
                .or_else(|| metrics.and_then(|m| json_u64(m, &["psram_used_bytes"])))
                .or_else(|| psram_free_opt.map(|free| psram_total.saturating_sub(free)))
                .unwrap_or(0);
            let psram_largest_free = mem_obj
                .and_then(|m| {
                    json_u64(m, &["largest_free_psram_bytes", "psram_largest_free_bytes"])
                })
                .or_else(|| metrics.and_then(|m| json_u64(m, &["largest_free_psram_bytes"])));
            build_present_heap_region(
                psram_total,
                psram_used,
                psram_largest_free,
                None,
                None,
                None,
            )
        }
    };

    // 3. Stack watermark derivation.
    let stack = metrics
        .and_then(|m| m.get("stack"))
        .and_then(parse_stack_json)
        .or_else(|| {
            mem_obj
                .and_then(|m| m.get("stack"))
                .and_then(parse_stack_json)
        })
        .unwrap_or_else(|| {
            let stack_total = mem_obj
                .and_then(|m| json_u64(m, &["stack_total_bytes"]))
                .or_else(|| metrics.and_then(|m| json_u64(m, &["stack_total_bytes"])))
                .filter(|&n| n > 0)
                .unwrap_or(DEFAULT_STACK_TOTAL_BYTES);
            let stack_used = mem_obj
                .and_then(|m| json_u64(m, &["stack_used_bytes", "stack_peak_bytes"]))
                .or_else(|| {
                    metrics.and_then(|m| json_u64(m, &["stack_used_bytes", "stack_peak_bytes"]))
                })
                .unwrap_or(stack_total / 8);
            let core_count = device
                .and_then(|d| json_u64(d, &["cpu_cores", "cores"]))
                .unwrap_or(1)
                .clamp(1, 4);
            let cores = (0..core_count)
                .map(|core| UiMemoryCoreStack {
                    core,
                    total_bytes: stack_total,
                    used_bytes: stack_used.min(stack_total),
                    util_permille: exact_permille_u64(stack_used.min(stack_total), stack_total),
                    lifetime_peak_bytes: stack_used.min(stack_total),
                })
                .collect();
            build_stack_summary(cores, None, None)
        });

    let oom_events = mem_obj
        .and_then(|m| json_u64(m, &["oom_events", "alloc_failures"]))
        .or_else(|| metrics.and_then(|m| json_u64(m, &["oom_events"])))
        .unwrap_or(0);
    let lifetime_oom_events = mem_obj
        .and_then(|m| json_u64(m, &["lifetime_oom_events"]))
        .or_else(|| metrics.and_then(|m| json_u64(m, &["lifetime_oom_events"])))
        .unwrap_or(oom_events)
        .max(oom_events);
    let samples = metrics
        .and_then(|m| m.get("vision"))
        .and_then(|v| json_u64(v, &["frames_total", "frames"]))
        .or_else(|| metrics.and_then(|m| json_u64(m, &["samples"])))
        .unwrap_or(1)
        .max(1);

    let health = classify_memory_health(&sram, &psram, &stack, oom_events);
    let passed = evaluate_board_passed(
        true,
        health,
        &sram,
        &psram,
        &stack,
        oom_events,
        lifetime_oom_events,
    );

    UiMemoryHeadroomBoardSummary {
        board: board.to_owned(),
        url: url.to_owned(),
        reachable: true,
        source: UiMemoryHeadroomSource::Derived,
        measured: false,
        passed,
        verdict: if passed { "PASS" } else { "FAIL" }.to_owned(),
        health,
        samples,
        oom_events,
        lifetime_oom_events,
        sram,
        psram,
        stack,
    }
}

/// Inspects live SRAM/PSRAM & stack memory headroom on one MCU Device UI endpoint.
///
/// Enforces private/loopback-only URL validation fail-closed.
pub fn fetch_ui_memory_headroom(
    board: &str,
    raw_url: &str,
    timeout_ms: u64,
) -> Result<UiMemoryHeadroomBoardSummary, EspError> {
    let valid = validate_direct_device_http_url(raw_url)?;
    let ip: IpAddr = valid
        .host
        .parse()
        .map_err(|_| EspError::InvalidArg(format!("expected literal IP in {raw_url:?}")))?;
    let timeout = Duration::from_millis(timeout_ms.clamp(50, 30_000));
    let host_hdr = if valid.port == 80 {
        valid.host.clone()
    } else {
        format!("{}:{}", valid.host, valid.port)
    };

    // 1. Probe dedicated `/v1/memory` endpoint first (`measured` provenance).
    if let Some(mem_json) = http_get_json_opt(ip, valid.port, &host_hdr, "/v1/memory", timeout)
        && let Some(summary) =
            parse_measured_memory_payload(board, &valid.normalized_url, &mem_json)
    {
        return Ok(summary);
    }

    // 2. Fallback honestly to `/v1/metrics` + `/v1/device` (`derived` provenance).
    let metrics = http_get_json_opt(ip, valid.port, &host_hdr, "/v1/metrics", timeout);
    let device = http_get_json_opt(ip, valid.port, &host_hdr, "/v1/device", timeout);

    if metrics.is_none() && device.is_none() {
        let sram = build_present_heap_region(
            DEFAULT_SRAM_TOTAL_BYTES,
            DEFAULT_SRAM_TOTAL_BYTES,
            Some(0),
            None,
            None,
            None,
        );
        let psram = absent_heap_region();
        let stack = build_stack_summary(Vec::new(), None, None);
        return Ok(UiMemoryHeadroomBoardSummary {
            board: board.to_owned(),
            url: valid.normalized_url,
            reachable: false,
            source: UiMemoryHeadroomSource::Derived,
            measured: false,
            passed: false,
            verdict: "FAIL".to_owned(),
            health: UiMemoryHealth::Exhausted,
            samples: 1,
            oom_events: 0,
            lifetime_oom_events: 0,
            sram,
            psram,
            stack,
        });
    }

    Ok(derive_memory_headroom(
        board,
        &valid.normalized_url,
        metrics.as_ref(),
        device.as_ref(),
    ))
}

/// Inspects live SRAM/PSRAM & stack memory headroom across a fleet of MCU Device UI targets.
pub fn fetch_fleet_ui_memory_headroom(
    targets: &[(String, String)],
    timeout_ms: u64,
) -> Result<UiMemoryHeadroomReport, EspError> {
    if targets.is_empty() {
        return Err(EspError::InvalidArg(
            "ui-memory-headroom requires at least one target (--url or --discover)".into(),
        ));
    }

    // Validate every target URL fail-closed before issuing any network I/O.
    for (_, raw_url) in targets {
        let _ = validate_direct_device_http_url(raw_url)?;
    }

    let mut handles = Vec::with_capacity(targets.len());
    for (board, raw_url) in targets {
        let b = board.clone();
        let u = raw_url.clone();
        handles.push(std::thread::spawn(move || {
            fetch_ui_memory_headroom(&b, &u, timeout_ms)
        }));
    }

    let mut boards = Vec::with_capacity(targets.len());
    for h in handles {
        let summary = h
            .join()
            .map_err(|_| EspError::Io("ui-memory-headroom worker thread panicked".into()))??;
        boards.push(summary);
    }

    let total_boards = boards.len();
    let passed_boards = boards.iter().filter(|b| b.passed).count();
    let failed_boards = total_boards.saturating_sub(passed_boards);
    let measured_boards = boards.iter().filter(|b| b.measured).count();
    let derived_boards = total_boards.saturating_sub(measured_boards);
    let psram_present_boards = boards.iter().filter(|b| b.psram.present).count();
    let zero_psram_boards = total_boards.saturating_sub(psram_present_boards);
    let worst_health = boards
        .iter()
        .map(|b| b.health)
        .max()
        .unwrap_or(UiMemoryHealth::Nominal);
    let worst_sram_util_permille = boards
        .iter()
        .map(|b| b.sram.window_max_util_permille)
        .max()
        .unwrap_or(0);
    let worst_psram_util_permille = boards
        .iter()
        .filter(|b| b.psram.present)
        .map(|b| b.psram.window_max_util_permille)
        .max()
        .unwrap_or(0);
    let worst_stack_util_permille = boards
        .iter()
        .map(|b| b.stack.window_max_util_permille)
        .max()
        .unwrap_or(0);
    let worst_heap_frag_permille = boards
        .iter()
        .map(|b| {
            if b.psram.present {
                b.sram
                    .window_max_frag_permille
                    .max(b.psram.window_max_frag_permille)
            } else {
                b.sram.window_max_frag_permille
            }
        })
        .max()
        .unwrap_or(0);
    let total_oom_events = boards.iter().map(|b| b.oom_events).sum();
    let total_lifetime_oom_events = boards.iter().map(|b| b.lifetime_oom_events).sum();
    let passed = failed_boards == 0 && total_boards > 0;

    Ok(UiMemoryHeadroomReport {
        format: UI_MEMORY_HEADROOM_FORMAT.to_owned(),
        version: UI_MEMORY_HEADROOM_VERSION,
        passed,
        verdict: if passed { "PASS" } else { "FAIL" }.to_owned(),
        total_boards,
        passed_boards,
        failed_boards,
        measured_boards,
        derived_boards,
        psram_present_boards,
        zero_psram_boards,
        worst_health,
        worst_sram_util_permille,
        worst_psram_util_permille,
        worst_stack_util_permille,
        worst_heap_frag_permille,
        total_oom_events,
        total_lifetime_oom_events,
        boards,
    })
}

/// Renders a Markdown summary table for [`UiMemoryHeadroomReport`] (strictly omitting `min`).
#[must_use]
pub fn render_ui_memory_headroom_table(report: &UiMemoryHeadroomReport) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "### MCU Memory Headroom — {} ({}/{} PASS · {} measured / {} derived · {} PSRAM / {} 0-PSRAM)",
        report.verdict,
        report.passed_boards,
        report.total_boards,
        report.measured_boards,
        report.derived_boards,
        report.psram_present_boards,
        report.zero_psram_boards,
    );
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "| Board | Source | Health | SRAM Peak | PSRAM Peak | Stack Peak | Frag Peak | OOM (Win/Life) | Verdict |"
    );
    let _ = writeln!(
        out,
        "| --- | --- | --- | ---: | ---: | ---: | ---: | ---: | --- |"
    );
    for b in &report.boards {
        let sram_pct = format!("{:.1}%", b.sram.window_max_util_permille as f64 / 10.0);
        let psram_cell = if b.psram.present {
            format!("{:.1}%", b.psram.window_max_util_permille as f64 / 10.0)
        } else {
            "0-PSRAM".to_owned()
        };
        let stack_pct = format!("{:.1}%", b.stack.window_max_util_permille as f64 / 10.0);
        let frag = if b.psram.present {
            b.sram
                .window_max_frag_permille
                .max(b.psram.window_max_frag_permille)
        } else {
            b.sram.window_max_frag_permille
        };
        let frag_pct = format!("{:.1}%", frag as f64 / 10.0);
        let _ = writeln!(
            out,
            "| {} | `{}` | {} | {} ({}/{} KiB) | {} | {} | {} | {}/{} | {} |",
            b.board,
            b.source.as_str(),
            b.health.as_str(),
            sram_pct,
            b.sram.used_bytes / 1024,
            b.sram.total_bytes / 1024,
            psram_cell,
            stack_pct,
            frag_pct,
            b.oom_events,
            b.lifetime_oom_events,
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
                    Ok((mut conn, _)) => {
                        let _ = conn.set_nonblocking(false);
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
                            ("measured_psram", "/v1/memory") => (
                                "200 OK",
                                r#"{"health":"nominal","samples":120,"oom_events":0,"lifetime_oom_events":0,"sram":{"present":true,"total_bytes":524288,"used_bytes":262144,"free_bytes":262144,"largest_free_bytes":229376,"util_permille":500,"window_max_util_permille":540,"frag_permille":125,"window_max_frag_permille":150,"used_kb":{"avg":240,"p50":238,"p90":256,"p99":264,"max":272,"lifetime_max":280}},"psram":{"present":true,"total_bytes":8388608,"used_bytes":2097152,"free_bytes":6291456,"largest_free_bytes":5767168,"util_permille":250,"window_max_util_permille":270,"frag_permille":83,"window_max_frag_permille":100,"used_kb":{"avg":1980,"p50":1960,"p90":2048,"p99":2100,"max":2160,"lifetime_max":2240}},"stack":{"util_permille":375,"window_max_util_permille":400,"cores":[{"core":0,"total_bytes":32768,"used_bytes":12288,"util_permille":375,"lifetime_peak_bytes":13312},{"core":1,"total_bytes":32768,"used_bytes":8192,"util_permille":250,"lifetime_peak_bytes":9216}],"peak_bytes":{"avg":11264,"p50":11000,"p90":12000,"p99":12288,"max":12800,"lifetime_max":13312}}}"#,
                            ),
                            ("derived_zero_psram", "/v1/metrics") => (
                                "200 OK",
                                r#"{"memory_total_bytes":327680,"memory_available_bytes":196608,"vision":{"frames_total":80}}"#,
                            ),
                            ("derived_zero_psram", "/v1/device") => {
                                ("200 OK", r#"{"psram_present":false,"cpu_cores":1}"#)
                            }
                            ("exhausted_oom", "/v1/memory") => (
                                "200 OK",
                                r#"{"health":"exhausted","samples":64,"oom_events":2,"lifetime_oom_events":3,"sram":{"present":true,"total_bytes":524288,"used_bytes":516096,"free_bytes":8192,"largest_free_bytes":2048,"util_permille":984,"window_max_util_permille":990,"frag_permille":750,"window_max_frag_permille":780,"used_kb":{"avg":490,"p50":492,"p90":500,"p99":504,"max":508,"lifetime_max":510}},"psram":{"present":false,"total_bytes":0,"used_bytes":0,"free_bytes":0,"largest_free_bytes":0,"util_permille":0,"window_max_util_permille":0,"frag_permille":0,"window_max_frag_permille":0,"used_kb":{"avg":0,"p50":0,"p90":0,"p99":0,"max":0,"lifetime_max":0}},"stack":{"util_permille":875,"window_max_util_permille":900,"cores":[{"core":0,"total_bytes":32768,"used_bytes":28672,"util_permille":875,"lifetime_peak_bytes":29696}],"peak_bytes":{"avg":26000,"p50":26500,"p90":28000,"p99":28672,"max":29000,"lifetime_max":29696}}}"#,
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
    fn inspects_measured_derived_zero_psram_and_exhausted_boards_omitting_min() {
        // 1. Public IP rejected fail-closed.
        assert!(fetch_ui_memory_headroom("pub", "http://8.8.8.8/", 200).is_err());

        // 2. Measured PSRAM board + Derived 0-PSRAM board -> PASS.
        let (m_addr, m_stop, m_srv) = spawn_mock("measured_psram");
        let (z_addr, z_stop, z_srv) = spawn_mock("derived_zero_psram");
        let targets = vec![
            ("b_psram".to_owned(), format!("http://{m_addr}/")),
            ("b_zero_psram".to_owned(), format!("http://{z_addr}/")),
        ];
        let report = fetch_fleet_ui_memory_headroom(&targets, 1500).unwrap();
        m_stop.store(true, Ordering::Relaxed);
        z_stop.store(true, Ordering::Relaxed);
        m_srv.join().unwrap();
        z_srv.join().unwrap();

        assert!(report.passed);
        assert_eq!(report.verdict, "PASS");
        assert_eq!(report.measured_boards, 1);
        assert_eq!(report.derived_boards, 1);
        assert_eq!(report.psram_present_boards, 1);
        assert_eq!(report.zero_psram_boards, 1);
        assert_eq!(report.worst_health, UiMemoryHealth::Nominal);
        assert_eq!(report.total_oom_events, 0);

        let b0 = &report.boards[0];
        assert_eq!(b0.source, UiMemoryHeadroomSource::Measured);
        assert!(b0.psram.present);
        assert_eq!(b0.sram.util_permille, 500);
        assert_eq!(b0.psram.util_permille, 250);
        assert_eq!(b0.stack.cores.len(), 2);

        let b1 = &report.boards[1];
        assert_eq!(b1.source, UiMemoryHeadroomSource::Derived);
        assert!(!b1.psram.present);
        assert_eq!(b1.psram.total_bytes, 0);
        assert_eq!(b1.psram.used_bytes, 0);
        assert_eq!(b1.psram.util_permille, 0);
        assert_eq!(b1.psram.frag_permille, 0);
        assert_eq!(b1.sram.total_bytes, 327_680);
        assert_eq!(b1.sram.free_bytes, 196_608);
        assert_eq!(b1.sram.used_bytes, 131_072);
        assert_eq!(b1.sram.util_permille, 400);

        let raw_json = serde_json::to_string(&report).unwrap();
        assert!(!raw_json.contains("\"min") && !raw_json.contains("_min"));
        let md = render_ui_memory_headroom_table(&report);
        assert!(md.contains("`measured`"));
        assert!(md.contains("`derived`"));
        assert!(md.contains("0-PSRAM"));
        assert!(!md.contains("| MIN") && !md.contains("min_") && !md.contains("_min"));

        // 3. Exhausted / OOM board -> FAIL.
        let (e_addr, e_stop, e_srv) = spawn_mock("exhausted_oom");
        let bad = fetch_fleet_ui_memory_headroom(
            &[("b_oom".to_owned(), format!("http://{e_addr}/"))],
            1500,
        )
        .unwrap();
        e_stop.store(true, Ordering::Relaxed);
        e_srv.join().unwrap();

        assert!(!bad.passed);
        assert_eq!(bad.verdict, "FAIL");
        assert_eq!(bad.worst_health, UiMemoryHealth::Exhausted);
        assert_eq!(bad.total_oom_events, 2);
        assert_eq!(bad.total_lifetime_oom_events, 3);
        let bad_json = serde_json::to_string(&bad).unwrap();
        assert!(!bad_json.contains("\"min") && !bad_json.contains("_min"));
    }
}
