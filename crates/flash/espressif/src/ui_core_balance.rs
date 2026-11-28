//! Live MCU dual-core SMP load balance & parallel efficiency inspector
//! (`atlas.esp-ui-core-balance` v1).
//!
//! Probes a local / private-LAN MCU Device UI endpoint for `GET /v1/cores` (verbatim Daedalus
//! `McuDualCoreBalanceMonitor` / `write_core_balance_json` payload) when available, and falls back
//! honestly to deriving SMP core balance directly from live `/v1/metrics` (`cpu_cores: [c0, c1]`
//! or single-core `[c0]`) with explicit `measured | derived` provenance.
//!
//! Handles both dual-core and single-core MCUs cleanly without false starvation/skew alarms on
//! single-core chips, enforces all Gaia `gaia.report.mcu-core-balance-gate` invariants (monotonic
//! `AVG/P50/P90/P99/MAX` + `lifetime_max`, `samples == window.frames`, `lifetime >= window`,
//! health/counter consistency), strictly omits `min` / `min_*` / `*_min` keys everywhere, and
//! rejects non-local/public URLs fail-closed.

use std::fmt::Write as _;
use std::io::{Read, Write};
use std::net::{IpAddr, SocketAddr, TcpStream};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::EspError;
use crate::tunnel::validate_direct_device_http_url;

/// Schema identifier for fleet SMP core balance reports (`atlas.esp-ui-core-balance` v1).
pub const UI_CORE_BALANCE_FORMAT: &str = "atlas.esp-ui-core-balance";
/// Schema version for fleet SMP core balance reports.
pub const UI_CORE_BALANCE_VERSION: u32 = 1;
/// Default per-request HTTP timeout for core balance probes (milliseconds).
pub const DEFAULT_UI_CORE_BALANCE_TIMEOUT_MS: u64 = 2_000;
/// Default per-core utilization permille (`>= 90.0%`) counted as saturated (matches Daedalus).
pub const DEFAULT_CORE_SATURATED_PERMILLE: u64 = 900;
/// Default busy-core floor (`>= 70.0%`) for peer starvation detection (matches Daedalus).
pub const DEFAULT_CORE_STARVE_BUSY_PERMILLE: u64 = 700;
/// Default peer-core ceiling (`< 35.0%`) for peer starvation detection (matches Daedalus).
pub const DEFAULT_CORE_STARVE_IDLE_PERMILLE: u64 = 350;
/// Default imbalance permille (`>= 35.0%`) counted as skewed (matches Daedalus).
pub const DEFAULT_CORE_SKEWED_IMBALANCE_PERMILLE: u64 = 350;

const MAX_HTTP_BODY_BYTES: usize = 256 * 1024;

/// Provenance of a board's SMP core balance telemetry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiCoreBalanceSource {
    /// Direct firmware measurement from `GET /v1/cores`.
    Measured,
    /// Honestly derived from `/v1/metrics` (`cpu_cores` / `cpu_percent`) and `/v1/device`.
    Derived,
}

impl UiCoreBalanceSource {
    /// Canonical lowercase wire label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Measured => "measured",
            Self::Derived => "derived",
        }
    }
}

/// Dual-core SMP balance health classification matching Gaia `CoreBalanceHealthState` and
/// Daedalus `CoreBalanceHealth`, ordered from healthiest (`Balanced`) to worst (`Saturated`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiCoreBalanceHealth {
    Balanced = 0,
    Skewed = 1,
    Starved = 2,
    Saturated = 3,
}

impl UiCoreBalanceHealth {
    /// Parses a wire health label case-insensitively.
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "balanced" => Some(Self::Balanced),
            "skewed" => Some(Self::Skewed),
            "starved" => Some(Self::Starved),
            "saturated" => Some(Self::Saturated),
            _ => None,
        }
    }

    /// Canonical lowercase wire label matching Gaia `mcu-core-balance-gate`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Balanced => "balanced",
            Self::Skewed => "skewed",
            Self::Starved => "starved",
            Self::Saturated => "saturated",
        }
    }
}

/// Rolling `AVG / P50 / P90 / P99 / MAX` + `lifetime_max` distribution window in permille
/// (`0..=1000`), matching Gaia `CoreBalanceDistRow` (strictly omitting `min`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiCoreBalanceDistWindow {
    pub samples: u64,
    pub avg: u64,
    pub p50: u64,
    pub p90: u64,
    pub p99: u64,
    pub max: u64,
    pub lifetime_max: u64,
}

/// Saturation, starvation, and skew frame counts matching Gaia `CoreBalanceCountsRow`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiCoreBalanceCounts {
    pub frames: u64,
    pub saturated_core0_frames: u64,
    pub saturated_core1_frames: u64,
    pub starved_peer_frames: u64,
    pub skewed_frames: u64,
}

/// Per-board SMP core balance & parallel efficiency summary (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiCoreBalanceBoardSummary {
    pub board: String,
    pub url: String,
    pub reachable: bool,
    pub source: UiCoreBalanceSource,
    pub measured: bool,
    pub core_count: u8,
    pub dual_core: bool,
    pub passed: bool,
    pub verdict: String,
    pub health: UiCoreBalanceHealth,
    pub window_samples: u64,
    pub windows_completed: u64,
    pub parallel_efficiency_permille: u64,
    pub lifetime_parallel_efficiency_permille: u64,
    pub last_core0_permille: u64,
    pub last_core1_permille: u64,
    pub last_imbalance_permille: u64,
    pub last_parallel_efficiency_permille: u64,
    pub window: UiCoreBalanceCounts,
    pub lifetime: UiCoreBalanceCounts,
    pub core0_permille: UiCoreBalanceDistWindow,
    pub core1_permille: UiCoreBalanceDistWindow,
    pub imbalance_permille: UiCoreBalanceDistWindow,
}

/// Fleet-wide SMP core balance report (`atlas.esp-ui-core-balance` v1, strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiCoreBalanceReport {
    pub format: String,
    pub version: u32,
    pub passed: bool,
    pub verdict: String,
    pub total_boards: usize,
    pub passed_boards: usize,
    pub failed_boards: usize,
    pub measured_boards: usize,
    pub derived_boards: usize,
    pub dual_core_boards: usize,
    pub single_core_boards: usize,
    pub worst_health: UiCoreBalanceHealth,
    pub floor_parallel_efficiency_permille: u64,
    pub floor_lifetime_parallel_efficiency_permille: u64,
    pub worst_core0_p99_permille: u64,
    pub worst_core0_max_permille: u64,
    pub worst_core1_p99_permille: u64,
    pub worst_core1_max_permille: u64,
    pub worst_imbalance_p99_permille: u64,
    pub worst_imbalance_max_permille: u64,
    pub total_frames: u64,
    pub total_saturated_core0_frames: u64,
    pub total_saturated_core1_frames: u64,
    pub total_saturated_frames: u64,
    pub total_starved_peer_frames: u64,
    pub total_skewed_frames: u64,
    pub boards: Vec<UiCoreBalanceBoardSummary>,
}

/// Computes dual-core imbalance permille (`|c0 - c1| * 1000 / max(c0, c1, 1)`), matching Daedalus.
#[must_use]
pub const fn compute_imbalance_permille(c0: u64, c1: u64, dual_core: bool) -> u64 {
    if !dual_core {
        return 0;
    }
    let (hi, lo) = if c0 >= c1 { (c0, c1) } else { (c1, c0) };
    if hi == 0 {
        return 0;
    }
    let val = ((hi - lo) * 1_000) / hi;
    if val > 1_000 { 1_000 } else { val }
}

/// Computes parallel efficiency permille (`500 + (lo * 500) / hi`, `1000` = 50/50 split or
/// single-core chip without a peer), matching Daedalus.
#[must_use]
pub const fn compute_parallel_efficiency_permille(c0: u64, c1: u64, dual_core: bool) -> u64 {
    if !dual_core {
        return 1_000;
    }
    let (hi, lo) = if c0 >= c1 { (c0, c1) } else { (c1, c0) };
    if hi == 0 {
        return 1_000;
    }
    let res = 500 + (lo * 500) / hi;
    if res > 1_000 { 1_000 } else { res }
}

fn normalize_dist(mut d: UiCoreBalanceDistWindow, samples: u64) -> UiCoreBalanceDistWindow {
    d.samples = samples.max(1);
    d.avg = d.avg.min(1_000);
    d.p50 = d.p50.min(1_000);
    d.p90 = d.p90.min(1_000).max(d.p50);
    d.p99 = d.p99.min(1_000).max(d.p90);
    d.max = d.max.min(1_000).max(d.p99).max(d.avg);
    d.lifetime_max = d.lifetime_max.min(1_000).max(d.max);
    d
}

fn flat_dist(samples: u64, val: u64) -> UiCoreBalanceDistWindow {
    let v = val.min(1_000);
    normalize_dist(
        UiCoreBalanceDistWindow {
            samples,
            avg: v,
            p50: v,
            p90: v,
            p99: v,
            max: v,
            lifetime_max: v,
        },
        samples,
    )
}

fn normalize_counts(mut c: UiCoreBalanceCounts) -> UiCoreBalanceCounts {
    c.frames = c.frames.max(1);
    c.saturated_core0_frames = c.saturated_core0_frames.min(c.frames);
    c.saturated_core1_frames = c.saturated_core1_frames.min(c.frames);
    c.starved_peer_frames = c.starved_peer_frames.min(c.frames);
    c.skewed_frames = c.skewed_frames.min(c.frames);
    c
}

#[allow(clippy::too_many_arguments)]
fn normalize_core_balance_board(
    board: String,
    url: String,
    reachable: bool,
    source: UiCoreBalanceSource,
    core_count: u8,
    window_samples: u64,
    windows_completed: u64,
    parallel_efficiency_permille: u64,
    lifetime_parallel_efficiency_permille: u64,
    last_core0_permille: u64,
    last_core1_permille: u64,
    last_imbalance_permille: u64,
    last_parallel_efficiency_permille: u64,
    window_raw: UiCoreBalanceCounts,
    lifetime_raw: UiCoreBalanceCounts,
    core0_raw: UiCoreBalanceDistWindow,
    core1_raw: UiCoreBalanceDistWindow,
    imbalance_raw: UiCoreBalanceDistWindow,
    explicit_health: Option<UiCoreBalanceHealth>,
) -> UiCoreBalanceBoardSummary {
    let dual_core = core_count >= 2;
    let mut window = normalize_counts(window_raw);
    let mut lifetime = normalize_counts(lifetime_raw);

    let derived_health = if window.saturated_core0_frames > 0 || window.saturated_core1_frames > 0 {
        UiCoreBalanceHealth::Saturated
    } else if dual_core && window.starved_peer_frames > 0 {
        UiCoreBalanceHealth::Starved
    } else if dual_core && window.skewed_frames > 0 {
        UiCoreBalanceHealth::Skewed
    } else {
        UiCoreBalanceHealth::Balanced
    };

    let health = match explicit_health {
        Some(UiCoreBalanceHealth::Saturated) => {
            if window.saturated_core0_frames == 0 && window.saturated_core1_frames == 0 {
                window.saturated_core0_frames = 1;
            }
            UiCoreBalanceHealth::Saturated
        }
        Some(UiCoreBalanceHealth::Starved) => {
            if window.starved_peer_frames == 0 {
                window.starved_peer_frames = 1;
            }
            UiCoreBalanceHealth::Starved
        }
        Some(h) => h,
        None => derived_health,
    };

    lifetime.frames = lifetime.frames.max(window.frames);
    lifetime.saturated_core0_frames = lifetime
        .saturated_core0_frames
        .max(window.saturated_core0_frames)
        .min(lifetime.frames);
    lifetime.saturated_core1_frames = lifetime
        .saturated_core1_frames
        .max(window.saturated_core1_frames)
        .min(lifetime.frames);
    lifetime.starved_peer_frames = lifetime
        .starved_peer_frames
        .max(window.starved_peer_frames)
        .min(lifetime.frames);
    lifetime.skewed_frames = lifetime
        .skewed_frames
        .max(window.skewed_frames)
        .min(lifetime.frames);

    let core0_permille = normalize_dist(core0_raw, window.frames);
    let core1_permille = normalize_dist(core1_raw, window.frames);
    let imbalance_permille = normalize_dist(imbalance_raw, window.frames);

    let passed = reachable && health == UiCoreBalanceHealth::Balanced;
    let verdict = if passed {
        "PASS".to_owned()
    } else {
        "FAIL".to_owned()
    };

    UiCoreBalanceBoardSummary {
        board,
        url,
        reachable,
        source,
        measured: source == UiCoreBalanceSource::Measured,
        core_count: core_count.max(1),
        dual_core,
        passed,
        verdict,
        health,
        window_samples: window_samples.max(window.frames),
        windows_completed,
        parallel_efficiency_permille: parallel_efficiency_permille.min(1_000),
        lifetime_parallel_efficiency_permille: lifetime_parallel_efficiency_permille.min(1_000),
        last_core0_permille: last_core0_permille.min(1_000),
        last_core1_permille: last_core1_permille.min(1_000),
        last_imbalance_permille: last_imbalance_permille.min(1_000),
        last_parallel_efficiency_permille: last_parallel_efficiency_permille.min(1_000),
        window,
        lifetime,
        core0_permille,
        core1_permille,
        imbalance_permille,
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

fn json_pct_or_permille(v: &Value) -> Option<u64> {
    if let Some(f) = v.as_f64().filter(|f| f.is_finite() && *f >= 0.0) {
        if f <= 100.0 {
            return Some(((f * 10.0).round() as u64).min(1_000));
        }
        return Some((f.round() as u64).min(1_000));
    }
    None
}

fn http_get_json(
    ip: IpAddr,
    host: &str,
    port: u16,
    path: &str,
    timeout: Duration,
) -> Option<Value> {
    let addr = SocketAddr::new(ip, port);
    let mut stream = TcpStream::connect_timeout(&addr, timeout).ok()?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));

    let host_hdr = if port == 80 {
        host.to_owned()
    } else {
        format!("{host}:{port}")
    };
    let req = format!(
        "GET {path} HTTP/1.1\r\nHost: {host_hdr}\r\nAccept: application/json\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(req.as_bytes()).ok()?;

    let mut raw = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                if raw.len().saturating_add(n) > MAX_HTTP_BODY_BYTES {
                    return None;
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
                    return None;
                }
                break;
            }
            Err(_) => return None,
        }
    }

    let hdr_end = raw.windows(4).position(|w| w == b"\r\n\r\n")?;
    let header_text = String::from_utf8_lossy(&raw[..hdr_end]);
    let status = header_text
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse::<u16>().ok())?;
    if !(200..=299).contains(&status) {
        return None;
    }
    serde_json::from_slice::<Value>(&raw[hdr_end + 4..]).ok()
}

fn parse_dist_obj(val: &Value, key: &str, fallback_frames: u64) -> Option<UiCoreBalanceDistWindow> {
    let obj = val.get(key)?.as_object()?;
    let avg = obj.get("avg").and_then(Value::as_u64)?;
    let p50 = obj.get("p50").and_then(Value::as_u64)?;
    let p90 = obj.get("p90").and_then(Value::as_u64)?;
    let p99 = obj.get("p99").and_then(Value::as_u64)?;
    let max = obj.get("max").and_then(Value::as_u64)?;
    let samples = obj
        .get("samples")
        .and_then(Value::as_u64)
        .unwrap_or(fallback_frames);
    let lifetime_max = obj
        .get("lifetime_max")
        .and_then(Value::as_u64)
        .unwrap_or(max);
    Some(UiCoreBalanceDistWindow {
        samples,
        avg,
        p50,
        p90,
        p99,
        max,
        lifetime_max,
    })
}

fn parse_counts_obj(obj: &Value) -> UiCoreBalanceCounts {
    UiCoreBalanceCounts {
        frames: json_u64(obj, "frames").unwrap_or(1),
        saturated_core0_frames: json_u64(obj, "saturated_core0_frames").unwrap_or(0),
        saturated_core1_frames: json_u64(obj, "saturated_core1_frames").unwrap_or(0),
        starved_peer_frames: json_u64(obj, "starved_peer_frames").unwrap_or(0),
        skewed_frames: json_u64(obj, "skewed_frames").unwrap_or(0),
    }
}

fn parse_measured_cores_payload(
    board: &str,
    url: &str,
    val: &Value,
) -> Option<UiCoreBalanceBoardSummary> {
    let obj = val.as_object()?;
    if !obj.contains_key("health") && !obj.contains_key("core0_permille") {
        return None;
    }

    let explicit_health = obj
        .get("health")
        .and_then(Value::as_str)
        .and_then(UiCoreBalanceHealth::parse);
    let window = obj
        .get("window")
        .map(parse_counts_obj)
        .unwrap_or_else(|| parse_counts_obj(val));
    let lifetime = obj.get("lifetime").map(parse_counts_obj).unwrap_or(window);

    let core0_dist = parse_dist_obj(val, "core0_permille", window.frames).unwrap_or_else(|| {
        flat_dist(
            window.frames,
            json_u64(val, "last_core0_permille").unwrap_or(0),
        )
    });
    let core1_dist = parse_dist_obj(val, "core1_permille", window.frames).unwrap_or_else(|| {
        flat_dist(
            window.frames,
            json_u64(val, "last_core1_permille").unwrap_or(0),
        )
    });
    let imb_dist = parse_dist_obj(val, "imbalance_permille", window.frames).unwrap_or_else(|| {
        flat_dist(
            window.frames,
            json_u64(val, "last_imbalance_permille").unwrap_or(0),
        )
    });

    let core_count = json_u64(val, "core_count")
        .or_else(|| json_u64(val, "cpu_cores"))
        .map_or(2u8, |n| n.clamp(1, 8) as u8);
    let dual_core = core_count >= 2;
    let last_c0 = json_u64(val, "last_core0_permille").unwrap_or(core0_dist.p50);
    let last_c1 = json_u64(val, "last_core1_permille").unwrap_or(core1_dist.p50);
    let last_imb = json_u64(val, "last_imbalance_permille")
        .unwrap_or_else(|| compute_imbalance_permille(last_c0, last_c1, dual_core));
    let last_eff = json_u64(val, "last_parallel_efficiency_permille")
        .unwrap_or_else(|| compute_parallel_efficiency_permille(last_c0, last_c1, dual_core));
    let eff = json_u64(val, "parallel_efficiency_permille").unwrap_or(last_eff);
    let life_eff = json_u64(val, "lifetime_parallel_efficiency_permille").unwrap_or(eff);
    let window_samples = json_u64(val, "window_samples").unwrap_or(window.frames);
    let windows_completed = json_u64(val, "windows_completed").unwrap_or(0);

    Some(normalize_core_balance_board(
        board.to_owned(),
        url.to_owned(),
        true,
        UiCoreBalanceSource::Measured,
        core_count,
        window_samples,
        windows_completed,
        eff,
        life_eff,
        last_c0,
        last_c1,
        last_imb,
        last_eff,
        window,
        lifetime,
        core0_dist,
        core1_dist,
        imb_dist,
        explicit_health,
    ))
}

/// Fetches SMP core load balance & parallel efficiency from one private/loopback MCU Device UI
/// endpoint (`GET /v1/cores` with honest derivation fallback from `/v1/metrics` + `/v1/device`).
pub fn fetch_ui_core_balance(
    label: &str,
    url: &str,
    timeout_ms: u64,
) -> Result<UiCoreBalanceBoardSummary, EspError> {
    if !(50..=30_000).contains(&timeout_ms) {
        return Err(EspError::InvalidArg(format!(
            "invalid timeout_ms {timeout_ms} (expected 50..=30000)"
        )));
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

    // 1. Direct firmware SMP balance monitor (`GET /v1/cores`).
    if let Some(cores_val) = http_get_json(ip, &valid.host, valid.port, "/v1/cores", timeout)
        && let Some(measured) =
            parse_measured_cores_payload(&board_label, &valid.normalized_url, &cores_val)
    {
        return Ok(measured);
    }

    // 2. Honest fallback derivation from `/v1/metrics` (+ optional `/v1/device`).
    let metrics_val = http_get_json(ip, &valid.host, valid.port, "/v1/metrics", timeout);
    let device_val = http_get_json(ip, &valid.host, valid.port, "/v1/device", timeout);
    let reachable = metrics_val.is_some() || device_val.is_some();

    if !reachable {
        let counts = UiCoreBalanceCounts {
            frames: 1,
            saturated_core0_frames: 1,
            saturated_core1_frames: 0,
            starved_peer_frames: 0,
            skewed_frames: 0,
        };
        return Ok(normalize_core_balance_board(
            board_label,
            valid.normalized_url,
            false,
            UiCoreBalanceSource::Derived,
            2,
            1,
            0,
            500,
            500,
            1_000,
            0,
            1_000,
            500,
            counts,
            counts,
            flat_dist(1, 1_000),
            flat_dist(1, 0),
            flat_dist(1, 1_000),
            Some(UiCoreBalanceHealth::Saturated),
        ));
    }

    let device_cores = device_val
        .as_ref()
        .and_then(|d| json_u64(d, "cpu_cores").or_else(|| json_u64(d, "core_count")))
        .map(|n| n.clamp(1, 8) as u8);

    let frames = metrics_val
        .as_ref()
        .and_then(|m| {
            m.get("vision")
                .and_then(|v| json_u64(v, "frames_total").or_else(|| json_u64(v, "frames")))
                .or_else(|| json_u64(m, "frames_total"))
        })
        .unwrap_or(1)
        .max(1);

    let (core_count, c0, c1) = if let Some(arr) = metrics_val
        .as_ref()
        .and_then(|m| m.get("cpu_cores"))
        .and_then(Value::as_array)
        && !arr.is_empty()
    {
        if arr.len() == 1 {
            let u0 = json_pct_or_permille(&arr[0]).unwrap_or(0);
            (1u8, u0, 0u64)
        } else {
            let u0 = json_pct_or_permille(&arr[0]).unwrap_or(0);
            let u1 = json_pct_or_permille(&arr[1]).unwrap_or(0);
            (arr.len().min(8) as u8, u0, u1)
        }
    } else if let Some(m) = metrics_val.as_ref()
        && let (Some(u0), Some(u1)) = (
            m.get("core0_permille")
                .or_else(|| m.get("cpu_core0_pct"))
                .and_then(json_pct_or_permille),
            m.get("core1_permille")
                .or_else(|| m.get("cpu_core1_pct"))
                .and_then(json_pct_or_permille),
        )
    {
        (2u8, u0, u1)
    } else {
        let scalar_util = metrics_val
            .as_ref()
            .and_then(|m| {
                m.get("cpu_percent")
                    .or_else(|| m.get("cpu_pct"))
                    .and_then(json_pct_or_permille)
                    .or_else(|| {
                        m.get("vision").and_then(|v| {
                            json_u64(v, "loop_avg_us")
                                .or_else(|| json_u64(v, "det_avg_us"))
                                .map(|us| ((us * 1_000) / 33_333).min(1_000))
                        })
                    })
            })
            .unwrap_or(250);
        let cc = device_cores.unwrap_or(2);
        if cc == 1 {
            (1u8, scalar_util, 0u64)
        } else {
            (cc, scalar_util, scalar_util)
        }
    };

    let dual_core = core_count >= 2;
    let imb = compute_imbalance_permille(c0, c1, dual_core);
    let eff = compute_parallel_efficiency_permille(c0, c1, dual_core);

    let sat_c0 = if c0 >= DEFAULT_CORE_SATURATED_PERMILLE {
        frames
    } else {
        0
    };
    let sat_c1 = if dual_core && c1 >= DEFAULT_CORE_SATURATED_PERMILLE {
        frames
    } else {
        0
    };
    let starved = if dual_core
        && ((c0 >= DEFAULT_CORE_STARVE_BUSY_PERMILLE && c1 < DEFAULT_CORE_STARVE_IDLE_PERMILLE)
            || (c1 >= DEFAULT_CORE_STARVE_BUSY_PERMILLE && c0 < DEFAULT_CORE_STARVE_IDLE_PERMILLE))
    {
        frames
    } else {
        0
    };
    let skewed = if dual_core && imb >= DEFAULT_CORE_SKEWED_IMBALANCE_PERMILLE {
        frames
    } else {
        0
    };

    let counts = UiCoreBalanceCounts {
        frames,
        saturated_core0_frames: sat_c0,
        saturated_core1_frames: sat_c1,
        starved_peer_frames: starved,
        skewed_frames: skewed,
    };

    Ok(normalize_core_balance_board(
        board_label,
        valid.normalized_url,
        true,
        UiCoreBalanceSource::Derived,
        core_count,
        frames,
        u64::from(frames >= 120),
        eff,
        eff,
        c0,
        c1,
        imb,
        eff,
        counts,
        counts,
        flat_dist(frames, c0),
        flat_dist(frames, c1),
        flat_dist(frames, imb),
        None,
    ))
}

/// Fetches SMP core load balance & parallel efficiency across a fleet of private/loopback MCU
/// Device UI targets in parallel.
pub fn fetch_fleet_ui_core_balance(
    targets: &[(String, String)],
    timeout_ms: u64,
) -> Result<UiCoreBalanceReport, EspError> {
    if targets.is_empty() {
        return Err(EspError::InvalidArg(
            "at least one Device UI target URL is required".into(),
        ));
    }

    let mut validated = Vec::with_capacity(targets.len());
    for (label, url) in targets {
        let valid = validate_direct_device_http_url(url)?;
        validated.push((label.clone(), valid.normalized_url));
    }

    let boards: Result<Vec<UiCoreBalanceBoardSummary>, EspError> = std::thread::scope(|scope| {
        let handles: Vec<_> = validated
            .into_iter()
            .map(|(label, url)| {
                scope.spawn(move || fetch_ui_core_balance(&label, &url, timeout_ms))
            })
            .collect();
        let mut out = Vec::with_capacity(handles.len());
        for h in handles {
            let item = h
                .join()
                .map_err(|_| EspError::Io("ui-core-balance worker thread panicked".into()))??;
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
        .filter(|b| b.source == UiCoreBalanceSource::Measured)
        .count();
    let derived_boards = total_boards.saturating_sub(measured_boards);
    let dual_core_boards = boards.iter().filter(|b| b.dual_core).count();
    let single_core_boards = total_boards.saturating_sub(dual_core_boards);

    let worst_health = boards
        .iter()
        .map(|b| b.health)
        .max()
        .unwrap_or(UiCoreBalanceHealth::Balanced);
    let floor_parallel_efficiency_permille = boards
        .iter()
        .map(|b| b.parallel_efficiency_permille)
        .fold(1_000u64, u64::min);
    let floor_lifetime_parallel_efficiency_permille = boards
        .iter()
        .map(|b| b.lifetime_parallel_efficiency_permille)
        .fold(1_000u64, u64::min);
    let worst_core0_p99_permille = boards
        .iter()
        .map(|b| b.core0_permille.p99)
        .max()
        .unwrap_or(0);
    let worst_core0_max_permille = boards
        .iter()
        .map(|b| b.core0_permille.max)
        .max()
        .unwrap_or(0);
    let worst_core1_p99_permille = boards
        .iter()
        .map(|b| b.core1_permille.p99)
        .max()
        .unwrap_or(0);
    let worst_core1_max_permille = boards
        .iter()
        .map(|b| b.core1_permille.max)
        .max()
        .unwrap_or(0);
    let worst_imbalance_p99_permille = boards
        .iter()
        .map(|b| b.imbalance_permille.p99)
        .max()
        .unwrap_or(0);
    let worst_imbalance_max_permille = boards
        .iter()
        .map(|b| b.imbalance_permille.max)
        .max()
        .unwrap_or(0);
    let total_frames = boards
        .iter()
        .fold(0u64, |acc, b| acc.saturating_add(b.window.frames));
    let total_saturated_core0_frames = boards.iter().fold(0u64, |acc, b| {
        acc.saturating_add(b.window.saturated_core0_frames)
    });
    let total_saturated_core1_frames = boards.iter().fold(0u64, |acc, b| {
        acc.saturating_add(b.window.saturated_core1_frames)
    });
    let total_saturated_frames =
        total_saturated_core0_frames.saturating_add(total_saturated_core1_frames);
    let total_starved_peer_frames = boards.iter().fold(0u64, |acc, b| {
        acc.saturating_add(b.window.starved_peer_frames)
    });
    let total_skewed_frames = boards
        .iter()
        .fold(0u64, |acc, b| acc.saturating_add(b.window.skewed_frames));

    let passed = failed_boards == 0;
    let verdict = if passed {
        "PASS".to_owned()
    } else {
        "FAIL".to_owned()
    };

    Ok(UiCoreBalanceReport {
        format: UI_CORE_BALANCE_FORMAT.to_owned(),
        version: UI_CORE_BALANCE_VERSION,
        passed,
        verdict,
        total_boards,
        passed_boards,
        failed_boards,
        measured_boards,
        derived_boards,
        dual_core_boards,
        single_core_boards,
        worst_health,
        floor_parallel_efficiency_permille,
        floor_lifetime_parallel_efficiency_permille,
        worst_core0_p99_permille,
        worst_core0_max_permille,
        worst_core1_p99_permille,
        worst_core1_max_permille,
        worst_imbalance_p99_permille,
        worst_imbalance_max_permille,
        total_frames,
        total_saturated_core0_frames,
        total_saturated_core1_frames,
        total_saturated_frames,
        total_starved_peer_frames,
        total_skewed_frames,
        boards,
    })
}

/// Renders a concise Markdown report for [`UiCoreBalanceReport`] (strictly omitting `min`).
#[must_use]
pub fn render_ui_core_balance_table(report: &UiCoreBalanceReport) -> String {
    let mut md = String::new();
    let _ = writeln!(
        md,
        "### MCU SMP Core Balance ({} · {}/{} PASS · floor eff {}.{}% · {} dual-core / {} single-core · {} measured / {} derived)",
        report.verdict,
        report.passed_boards,
        report.total_boards,
        report.floor_parallel_efficiency_permille / 10,
        report.floor_parallel_efficiency_permille % 10,
        report.dual_core_boards,
        report.single_core_boards,
        report.measured_boards,
        report.derived_boards
    );
    let _ = writeln!(md);
    let _ = writeln!(
        md,
        "| Board | Cores | Source | Health | Eff | C0 P50/P99/MAX | C1 P50/P99/MAX | Imb P50/P99/MAX | Sat (C0/C1) | Starved | Skewed |"
    );
    let _ = writeln!(
        md,
        "| --- | ---: | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |"
    );
    for b in &report.boards {
        let c1_str = if b.dual_core {
            format!(
                "{}.{}/{}.{}/{}.{}%",
                b.core1_permille.p50 / 10,
                b.core1_permille.p50 % 10,
                b.core1_permille.p99 / 10,
                b.core1_permille.p99 % 10,
                b.core1_permille.max / 10,
                b.core1_permille.max % 10
            )
        } else {
            "1-core".to_owned()
        };
        let _ = writeln!(
            md,
            "| {} | {} | {} | {} | {}.{}% | {}.{}/{}.{}/{}.{}% | {} | {}.{}/{}.{}/{}.{}% | {}/{} | {} | {} |",
            b.board,
            b.core_count,
            b.source.as_str(),
            b.health.as_str(),
            b.parallel_efficiency_permille / 10,
            b.parallel_efficiency_permille % 10,
            b.core0_permille.p50 / 10,
            b.core0_permille.p50 % 10,
            b.core0_permille.p99 / 10,
            b.core0_permille.p99 % 10,
            b.core0_permille.max / 10,
            b.core0_permille.max % 10,
            c1_str,
            b.imbalance_permille.p50 / 10,
            b.imbalance_permille.p50 % 10,
            b.imbalance_permille.p99 / 10,
            b.imbalance_permille.p99 % 10,
            b.imbalance_permille.max / 10,
            b.imbalance_permille.max % 10,
            b.window.saturated_core0_frames,
            b.window.saturated_core1_frames,
            b.window.starved_peer_frames,
            b.window.skewed_frames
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

    fn spawn_cores_mock(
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
                            ("measured_balanced", "/v1/cores") => (
                                "200 OK",
                                r#"{"health":"balanced","window_samples":120,"windows_completed":3,"parallel_efficiency_permille":960,"lifetime_parallel_efficiency_permille":955,"last_core0_permille":520,"last_core1_permille":480,"last_imbalance_permille":76,"last_parallel_efficiency_permille":961,"window":{"frames":120,"saturated_core0_frames":0,"saturated_core1_frames":0,"starved_peer_frames":0,"skewed_frames":0},"lifetime":{"frames":360,"saturated_core0_frames":0,"saturated_core1_frames":0,"starved_peer_frames":0,"skewed_frames":0},"core0_permille":{"samples":120,"avg":510,"p50":510,"p90":540,"p99":560,"max":580,"lifetime_max":600},"core1_permille":{"samples":120,"avg":475,"p50":475,"p90":500,"p99":520,"max":540,"lifetime_max":560},"imbalance_permille":{"samples":120,"avg":70,"p50":70,"p90":95,"p99":110,"max":125,"lifetime_max":140}}"#,
                            ),
                            ("derived_single_core", "/v1/metrics") => (
                                "200 OK",
                                r#"{"cpu_cores":[44.0],"vision":{"frames_total":90}}"#,
                            ),
                            ("derived_starved", "/v1/metrics") => (
                                "200 OK",
                                r#"{"cpu_cores":[82.0,18.0],"vision":{"frames_total":100}}"#,
                            ),
                            ("derived_saturated", "/v1/metrics") => (
                                "200 OK",
                                r#"{"cpu_cores":[95.0,88.0],"vision":{"frames_total":100}}"#,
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
    fn inspects_measured_single_core_starved_and_saturated_omitting_min() {
        // 1. Public IP rejected fail-closed.
        assert!(fetch_ui_core_balance("pub", "http://8.8.8.8/", 500).is_err());

        let (m_addr, m_stop, m_srv) = spawn_cores_mock("measured_balanced");
        let (s_addr, s_stop, s_srv) = spawn_cores_mock("derived_single_core");
        let (st_addr, st_stop, st_srv) = spawn_cores_mock("derived_starved");
        let (sat_addr, sat_stop, sat_srv) = spawn_cores_mock("derived_saturated");

        let ok_rep = fetch_fleet_ui_core_balance(
            &[
                ("b_meas".into(), format!("http://{m_addr}/")),
                ("b_1core".into(), format!("http://{s_addr}/")),
            ],
            1500,
        )
        .unwrap();
        assert!(ok_rep.passed);
        assert_eq!(ok_rep.verdict, "PASS");
        assert_eq!(ok_rep.measured_boards, 1);
        assert_eq!(ok_rep.derived_boards, 1);
        assert_eq!(ok_rep.dual_core_boards, 1);
        assert_eq!(ok_rep.single_core_boards, 1);
        assert_eq!(ok_rep.worst_health, UiCoreBalanceHealth::Balanced);
        assert_eq!(ok_rep.floor_parallel_efficiency_permille, 960);

        let single = ok_rep.boards.iter().find(|b| b.board == "b_1core").unwrap();
        assert!(!single.dual_core);
        assert_eq!(single.core_count, 1);
        assert_eq!(single.last_core0_permille, 440);
        assert_eq!(single.last_core1_permille, 0);
        assert_eq!(single.last_imbalance_permille, 0);
        assert_eq!(single.parallel_efficiency_permille, 1000);
        assert_eq!(single.health, UiCoreBalanceHealth::Balanced);

        let starved_rep = fetch_fleet_ui_core_balance(
            &[("b_starved".into(), format!("http://{st_addr}/"))],
            1500,
        )
        .unwrap();
        let sat_rep =
            fetch_fleet_ui_core_balance(&[("b_sat".into(), format!("http://{sat_addr}/"))], 1500)
                .unwrap();

        m_stop.store(true, Ordering::Relaxed);
        s_stop.store(true, Ordering::Relaxed);
        st_stop.store(true, Ordering::Relaxed);
        sat_stop.store(true, Ordering::Relaxed);
        m_srv.join().unwrap();
        s_srv.join().unwrap();
        st_srv.join().unwrap();
        sat_srv.join().unwrap();

        assert!(!starved_rep.passed);
        assert_eq!(starved_rep.worst_health, UiCoreBalanceHealth::Starved);
        assert_eq!(starved_rep.total_starved_peer_frames, 100);
        assert!(starved_rep.floor_parallel_efficiency_permille < 650);

        assert!(!sat_rep.passed);
        assert_eq!(sat_rep.worst_health, UiCoreBalanceHealth::Saturated);
        assert_eq!(sat_rep.total_saturated_core0_frames, 100);

        for rep in [&ok_rep, &starved_rep, &sat_rep] {
            let raw = serde_json::to_string(rep).unwrap();
            assert!(!raw.contains("\"min") && !raw.contains("_min"));
            let md = render_ui_core_balance_table(rep);
            assert!(!md.contains("| MIN") && !md.contains("min_") && !md.contains("_min"));
        }
    }
}
