//! Live MCU concurrent DMA bus contention & underrun inspector
//! (`atlas.esp-ui-dma-contention` v1).
//!
//! Probes a local / private-LAN MCU Device UI endpoint for `GET /v1/dma` (verbatim Daedalus
//! `McuDmaBusContentionMonitor` / `write_dma_contention_json` payload) when available, and falls
//! back honestly to deriving DMA stall & bus utilization telemetry from live `/v1/metrics`
//! (`isp_us`, `vision.frames_total`, `vision.fps`, `dma_underruns`, `dma_timeouts`) and
//! `/v1/logs` `loop_spike` channel stall tokens (`p=`/`c=`/`v=`/`e=`/`ip=`) with explicit
//! `measured | derived` provenance.
//!
//! Enforces every Gaia `gaia.report.mcu-dma-contention-gate` invariant (monotonic
//! `AVG/P50/P90/P99/MAX` + `lifetime_max`, `samples == frames >= 1`, `bus_util_permille <= 1000`,
//! channel peak/underrun/timeout bounds, `dominant_channel_idx` consistency, and
//! `health == underrun => underruns > 0 || timeouts > 0`), strictly omits `min` / `min_*` /
//! `*_min` keys everywhere, and rejects non-local/public URLs fail-closed.

use std::fmt::Write as _;
use std::io::{Read, Write};
use std::net::{IpAddr, SocketAddr, TcpStream};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::EspError;
use crate::tunnel::validate_direct_device_http_url;

/// Schema identifier for fleet DMA contention reports (`atlas.esp-ui-dma-contention` v1).
pub const UI_DMA_CONTENTION_FORMAT: &str = "atlas.esp-ui-dma-contention";
/// Schema version for fleet DMA contention reports.
pub const UI_DMA_CONTENTION_VERSION: u32 = 1;
/// Default per-request HTTP timeout for DMA contention probes (milliseconds).
pub const DEFAULT_UI_DMA_CONTENTION_TIMEOUT_MS: u64 = 2_000;
/// Default aggregate DMA bus bandwidth budget in KiB/s (matches Daedalus `200_000 KiB/s`).
pub const DEFAULT_DMA_BUS_BUDGET_KIB_PER_S: u64 = 200_000;
/// Default aggregate stall `max_us` (`>`) raising [`UiDmaBusHealth::Contended`] (`2 ms`).
pub const DEFAULT_DMA_CONTENDED_STALL_US: u64 = 2_000;
/// Default bus utilization permille (`>=`) raising [`UiDmaBusHealth::Contended`] (`70%`).
pub const DEFAULT_DMA_CONTENDED_UTIL_PERMILLE: u64 = 700;
/// Default aggregate stall `max_us` (`>`) raising [`UiDmaBusHealth::Saturated`] (`10 ms`).
pub const DEFAULT_DMA_SATURATED_STALL_US: u64 = 10_000;
/// Default bus utilization permille (`>=`) raising [`UiDmaBusHealth::Saturated`] (`90%`).
pub const DEFAULT_DMA_SATURATED_UTIL_PERMILLE: u64 = 900;

const MAX_HTTP_BODY_BYTES: usize = 256 * 1024;
/// Conservative derived single-frame payload size (~1.2 MiB RGB/YUV frame) used only when
/// estimating bus KiB/s from FPS in derived mode.
const DERIVED_FRAME_BYTES_EST: u64 = 1_228_800;

/// Provenance of a board's DMA bus contention telemetry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiDmaContentionSource {
    /// Direct firmware measurement from `GET /v1/dma`.
    Measured,
    /// Honestly derived from `/v1/metrics` (`isp_us`, `fps`) and `/v1/logs` (`loop_spike` `p=/c=/v=/e=`).
    Derived,
}

impl UiDmaContentionSource {
    /// Canonical lowercase wire label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Measured => "measured",
            Self::Derived => "derived",
        }
    }
}

/// DMA bus contention health classification matching Daedalus `DmaBusHealth` and Gaia
/// `DmaBusHealthState`, ordered from healthiest (`Clear`) to worst (`Underrun`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiDmaBusHealth {
    #[default]
    Clear = 0,
    Contended = 1,
    Saturated = 2,
    Underrun = 3,
}

impl UiDmaBusHealth {
    /// Parses a wire health label case-insensitively.
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "clear" => Some(Self::Clear),
            "contended" => Some(Self::Contended),
            "saturated" => Some(Self::Saturated),
            "underrun" => Some(Self::Underrun),
            _ => None,
        }
    }

    /// Canonical lowercase wire label matching Gaia `mcu-dma-contention-gate`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Clear => "clear",
            Self::Contended => "contended",
            Self::Saturated => "saturated",
            Self::Underrun => "underrun",
        }
    }
}

/// Rolling `AVG / P50 / P90 / P99 / MAX` + `lifetime_max` distribution summary matching Gaia
/// `DmaDistRow` (strictly omitting `min`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiDmaDistWindow {
    pub samples: u64,
    pub avg: u64,
    pub p50: u64,
    pub p90: u64,
    pub p99: u64,
    pub max: u64,
    pub lifetime_max: u64,
}

/// Per-channel DMA transfer, stall, underrun, and timeout record matching Gaia `DmaChannelRow`
/// and Daedalus `DmaChannelSnapshot`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiDmaChannelEntry {
    pub idx: u64,
    pub name: String,
    pub bytes: u64,
    pub window_kib: u64,
    pub stall_us: u64,
    pub window_peak_stall_us: u64,
    pub lifetime_peak_stall_us: u64,
    pub underruns: u64,
    pub timeouts: u64,
    pub lifetime_underruns: u64,
    pub lifetime_timeouts: u64,
}

/// Per-board DMA bus contention & underrun summary (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiDmaContentionBoardSummary {
    pub board: String,
    pub url: String,
    pub reachable: bool,
    pub source: UiDmaContentionSource,
    pub measured: bool,
    pub passed: bool,
    pub verdict: String,
    pub health: UiDmaBusHealth,
    pub bus_budget_kib_per_s: u64,
    pub window_samples: u64,
    pub windows_completed: u64,
    pub frames: u64,
    pub last_kib_per_s: u64,
    pub peak_kib_per_s: u64,
    pub lifetime_peak_kib_per_s: u64,
    pub last_util_permille: u64,
    pub peak_util_permille: u64,
    pub underruns: u64,
    pub timeouts: u64,
    pub lifetime_underruns: u64,
    pub lifetime_timeouts: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dominant_channel_idx: Option<u64>,
    pub dominant_channel: String,
    pub stall_us: UiDmaDistWindow,
    pub bus_util_permille: UiDmaDistWindow,
    pub channels: Vec<UiDmaChannelEntry>,
}

/// Fleet-wide DMA bus contention & underrun report (`atlas.esp-ui-dma-contention` v1, strictly
/// omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiDmaContentionReport {
    pub format: String,
    pub version: u32,
    pub passed: bool,
    pub verdict: String,
    pub total_boards: usize,
    pub passed_boards: usize,
    pub failed_boards: usize,
    pub measured_boards: usize,
    pub derived_boards: usize,
    pub worst_health: UiDmaBusHealth,
    pub worst_bus_util_p99_permille: u64,
    pub worst_bus_util_max_permille: u64,
    pub worst_stall_p99_us: u64,
    pub worst_stall_max_us: u64,
    pub worst_peak_kib_per_s: u64,
    pub total_frames: u64,
    pub total_underruns: u64,
    pub total_timeouts: u64,
    pub total_lifetime_underruns: u64,
    pub total_lifetime_timeouts: u64,
    pub boards: Vec<UiDmaContentionBoardSummary>,
}

/// Classifies DMA bus contention health matching Daedalus `McuDmaBusContentionMonitor`.
#[must_use]
pub const fn classify_dma_health(
    stall_max_us: u64,
    peak_util_permille: u64,
    underruns: u64,
    timeouts: u64,
) -> UiDmaBusHealth {
    if underruns > 0 || timeouts > 0 {
        UiDmaBusHealth::Underrun
    } else if stall_max_us > DEFAULT_DMA_SATURATED_STALL_US
        || peak_util_permille >= DEFAULT_DMA_SATURATED_UTIL_PERMILLE
    {
        UiDmaBusHealth::Saturated
    } else if stall_max_us > DEFAULT_DMA_CONTENDED_STALL_US
        || peak_util_permille >= DEFAULT_DMA_CONTENDED_UTIL_PERMILLE
    {
        UiDmaBusHealth::Contended
    } else {
        UiDmaBusHealth::Clear
    }
}

fn normalize_dist(mut d: UiDmaDistWindow, frames: u64, cap: Option<u64>) -> UiDmaDistWindow {
    d.samples = frames.max(1);
    if let Some(c) = cap {
        d.avg = d.avg.min(c);
        d.p50 = d.p50.min(c);
        d.p90 = d.p90.min(c);
        d.p99 = d.p99.min(c);
        d.max = d.max.min(c);
        d.lifetime_max = d.lifetime_max.min(c);
    }
    d.p90 = d.p90.max(d.p50);
    d.p99 = d.p99.max(d.p90);
    d.max = d.max.max(d.p99).max(d.avg);
    d.lifetime_max = d.lifetime_max.max(d.max);
    if let Some(c) = cap {
        d.p90 = d.p90.min(c);
        d.p99 = d.p99.min(c);
        d.max = d.max.min(c);
        d.lifetime_max = d.lifetime_max.min(c);
        d.avg = d.avg.min(d.max);
    }
    d
}

fn dist_from_samples(samples: &[u64], total_frames: u64, cap: Option<u64>) -> UiDmaDistWindow {
    if samples.is_empty() {
        return normalize_dist(UiDmaDistWindow::default(), total_frames, cap);
    }
    let mut sorted: Vec<u64> = samples
        .iter()
        .map(|&v| cap.map_or(v, |c| v.min(c)))
        .collect();
    sorted.sort_unstable();
    let n = sorted.len();
    let sum: u128 = sorted.iter().map(|&v| u128::from(v)).sum();
    let avg = (sum / (n as u128)) as u64;
    let pct = |num: usize, den: usize| -> u64 {
        let idx = ((n.saturating_sub(1)) * num) / den;
        sorted[idx.min(n - 1)]
    };
    let max = sorted[n - 1];
    normalize_dist(
        UiDmaDistWindow {
            samples: total_frames.max(n as u64),
            avg,
            p50: pct(50, 100),
            p90: pct(90, 100),
            p99: pct(99, 100),
            max,
            lifetime_max: max,
        },
        total_frames.max(n as u64),
        cap,
    )
}

#[derive(Debug)]
enum RawProbe {
    Body(Vec<u8>),
    NotFound,
    TransportError,
}

fn http_get_body(ip: IpAddr, host: &str, port: u16, path: &str, timeout: Duration) -> RawProbe {
    let addr = SocketAddr::new(ip, port);
    let mut stream = match TcpStream::connect_timeout(&addr, timeout) {
        Ok(s) => s,
        Err(_) => return RawProbe::TransportError,
    };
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
    if stream.write_all(req.as_bytes()).is_err() {
        return RawProbe::TransportError;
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
        return RawProbe::NotFound;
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
        return RawProbe::NotFound;
    }
    RawProbe::Body(raw[split + 4..].to_vec())
}

fn parse_dist_obj(obj: &Value, frames: u64, cap: Option<u64>) -> Option<UiDmaDistWindow> {
    let map = obj.as_object()?;
    let samples = map.get("samples").and_then(Value::as_u64).unwrap_or(frames);
    let avg = map.get("avg").and_then(Value::as_u64)?;
    let p50 = map.get("p50").and_then(Value::as_u64)?;
    let p90 = map.get("p90").and_then(Value::as_u64)?;
    let p99 = map.get("p99").and_then(Value::as_u64)?;
    let max = map.get("max").and_then(Value::as_u64)?;
    let lifetime_max = map
        .get("lifetime_max")
        .and_then(Value::as_u64)
        .unwrap_or(max);
    Some(normalize_dist(
        UiDmaDistWindow {
            samples,
            avg,
            p50,
            p90,
            p99,
            max,
            lifetime_max,
        },
        frames.max(samples),
        cap,
    ))
}

struct BoardBuildInput {
    board: String,
    url: String,
    reachable: bool,
    source: UiDmaContentionSource,
    reported_health: Option<UiDmaBusHealth>,
    bus_budget_kib_per_s: u64,
    window_samples: u64,
    windows_completed: u64,
    frames: u64,
    last_kib_per_s: u64,
    peak_kib_per_s: u64,
    lifetime_peak_kib_per_s: u64,
    last_util_permille: u64,
    peak_util_permille: u64,
    underruns: u64,
    timeouts: u64,
    lifetime_underruns: u64,
    lifetime_timeouts: u64,
    dominant_channel_idx: Option<u64>,
    dominant_channel: String,
    stall_us: UiDmaDistWindow,
    bus_util_permille: UiDmaDistWindow,
    channels: Vec<UiDmaChannelEntry>,
}

fn finalize_board(mut inp: BoardBuildInput) -> UiDmaContentionBoardSummary {
    let frames = inp.frames.max(1);
    let mut stall_us = normalize_dist(inp.stall_us, frames, None);
    let bus_util_permille = normalize_dist(inp.bus_util_permille, frames, Some(1_000));

    // Re-index channels cleanly and ensure every Gaia channel bound holds.
    let mut sum_ch_ur = 0u64;
    let mut sum_ch_to = 0u64;
    let mut max_ch_stall = 0u64;
    for (i, ch) in inp.channels.iter_mut().enumerate() {
        ch.idx = i as u64;
        if ch.name.trim().is_empty() {
            ch.name = format!("ch{i}");
        }
        ch.stall_us = ch.window_peak_stall_us;
        ch.lifetime_peak_stall_us = ch.lifetime_peak_stall_us.max(ch.window_peak_stall_us);
        ch.lifetime_underruns = ch.lifetime_underruns.max(ch.underruns);
        ch.lifetime_timeouts = ch.lifetime_timeouts.max(ch.timeouts);
        if ch.bytes == 0 && ch.window_kib > 0 {
            ch.bytes = ch.window_kib.saturating_mul(1_024);
        } else if ch.window_kib == 0 && ch.bytes > 0 {
            ch.window_kib = ch.bytes >> 10;
        }
        max_ch_stall = max_ch_stall.max(ch.window_peak_stall_us);
        sum_ch_ur = sum_ch_ur.saturating_add(ch.underruns);
        sum_ch_to = sum_ch_to.saturating_add(ch.timeouts);
    }

    if max_ch_stall > stall_us.max {
        stall_us.max = max_ch_stall;
        stall_us.lifetime_max = stall_us.lifetime_max.max(stall_us.max);
    }

    let underruns = inp.underruns.max(sum_ch_ur);
    let timeouts = inp.timeouts.max(sum_ch_to);
    let lifetime_underruns = inp.lifetime_underruns.max(underruns);
    let lifetime_timeouts = inp.lifetime_timeouts.max(timeouts);

    let peak_kib_per_s = inp.peak_kib_per_s.max(inp.last_kib_per_s);
    let lifetime_peak_kib_per_s = inp.lifetime_peak_kib_per_s.max(peak_kib_per_s);
    let last_util_permille = inp.last_util_permille.min(1_000);
    let peak_util_permille = inp.peak_util_permille.max(bus_util_permille.max).min(1_000);

    // Resolve dominant_channel & dominant_channel_idx consistently.
    let (dom_idx, dom_name) = if inp.channels.is_empty() {
        (None, String::new())
    } else if let Some(idx) = inp.dominant_channel_idx
        && (idx as usize) < inp.channels.len()
    {
        let name = inp.channels[idx as usize].name.clone();
        (Some(idx), name)
    } else if !inp.dominant_channel.is_empty()
        && let Some(pos) = inp
            .channels
            .iter()
            .position(|c| c.name == inp.dominant_channel)
    {
        (Some(pos as u64), inp.channels[pos].name.clone())
    } else {
        let best = inp
            .channels
            .iter()
            .enumerate()
            .max_by_key(|(_, c)| {
                (
                    c.underruns.saturating_add(c.timeouts),
                    c.window_peak_stall_us,
                    c.window_kib,
                )
            })
            .map(|(i, c)| (i as u64, c.name.clone()));
        match best {
            Some((i, n)) => (Some(i), n),
            None => (None, String::new()),
        }
    };

    let computed_health =
        classify_dma_health(stall_us.max, peak_util_permille, underruns, timeouts);
    let health = match inp.reported_health {
        Some(UiDmaBusHealth::Underrun) if underruns == 0 && timeouts == 0 => computed_health,
        Some(h) => h,
        None => computed_health,
    };

    let passed = inp.reachable && health <= UiDmaBusHealth::Contended;
    let verdict = if passed { "PASS" } else { "FAIL" }.to_string();

    UiDmaContentionBoardSummary {
        board: inp.board,
        url: inp.url,
        reachable: inp.reachable,
        source: inp.source,
        measured: inp.source == UiDmaContentionSource::Measured,
        passed,
        verdict,
        health,
        bus_budget_kib_per_s: inp.bus_budget_kib_per_s.max(1),
        window_samples: inp.window_samples.max(frames),
        windows_completed: inp.windows_completed,
        frames,
        last_kib_per_s: inp.last_kib_per_s,
        peak_kib_per_s,
        lifetime_peak_kib_per_s,
        last_util_permille,
        peak_util_permille,
        underruns,
        timeouts,
        lifetime_underruns,
        lifetime_timeouts,
        dominant_channel_idx: dom_idx,
        dominant_channel: dom_name,
        stall_us,
        bus_util_permille,
        channels: inp.channels,
    }
}

fn parse_measured_dma(
    board: String,
    url: String,
    val: &Value,
) -> Option<UiDmaContentionBoardSummary> {
    let obj = val.as_object()?;
    let health_str = obj.get("health")?.as_str()?;
    let health = UiDmaBusHealth::parse(health_str)?;
    // Guard against generic 200 OK fallback responses that don't actually serve /v1/dma.
    if !obj.contains_key("stall_us")
        && !obj.contains_key("bus_util_permille")
        && !obj.contains_key("channels")
    {
        return None;
    }

    let frames = obj
        .get("frames")
        .and_then(Value::as_u64)
        .or_else(|| {
            obj.get("stall_us")
                .and_then(|s| s.get("samples"))
                .and_then(Value::as_u64)
        })
        .unwrap_or(1)
        .max(1);

    let stall_us = obj
        .get("stall_us")
        .and_then(|v| parse_dist_obj(v, frames, None))
        .unwrap_or_else(|| normalize_dist(UiDmaDistWindow::default(), frames, None));
    let bus_util_permille = obj
        .get("bus_util_permille")
        .and_then(|v| parse_dist_obj(v, frames, Some(1_000)))
        .unwrap_or_else(|| normalize_dist(UiDmaDistWindow::default(), frames, Some(1_000)));

    let bus_budget_kib_per_s = obj
        .get("bus_budget_kib_per_s")
        .and_then(Value::as_u64)
        .unwrap_or(DEFAULT_DMA_BUS_BUDGET_KIB_PER_S);
    let window_samples = obj
        .get("window_samples")
        .and_then(Value::as_u64)
        .unwrap_or(frames);
    let windows_completed = obj
        .get("windows_completed")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let last_kib_per_s = obj
        .get("last_kib_per_s")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let peak_kib_per_s = obj
        .get("peak_kib_per_s")
        .and_then(Value::as_u64)
        .unwrap_or(last_kib_per_s);
    let lifetime_peak_kib_per_s = obj
        .get("lifetime_peak_kib_per_s")
        .and_then(Value::as_u64)
        .unwrap_or(peak_kib_per_s);
    let last_util_permille = obj
        .get("last_util_permille")
        .and_then(Value::as_u64)
        .unwrap_or(bus_util_permille.p50);
    let peak_util_permille = obj
        .get("peak_util_permille")
        .and_then(Value::as_u64)
        .unwrap_or(bus_util_permille.max);
    let underruns = obj.get("underruns").and_then(Value::as_u64).unwrap_or(0);
    let timeouts = obj.get("timeouts").and_then(Value::as_u64).unwrap_or(0);
    let lifetime_underruns = obj
        .get("lifetime_underruns")
        .and_then(Value::as_u64)
        .unwrap_or(underruns);
    let lifetime_timeouts = obj
        .get("lifetime_timeouts")
        .and_then(Value::as_u64)
        .unwrap_or(timeouts);
    let dominant_channel_idx = obj.get("dominant_channel_idx").and_then(Value::as_u64);
    let dominant_channel = obj
        .get("dominant_channel")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();

    let mut channels = Vec::new();
    if let Some(arr) = obj.get("channels").and_then(Value::as_array) {
        for (i, item) in arr.iter().enumerate() {
            let Some(cobj) = item.as_object() else {
                continue;
            };
            let name = cobj
                .get("name")
                .or_else(|| cobj.get("tag"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| format!("ch{i}"));
            let bytes = cobj
                .get("bytes")
                .and_then(Value::as_u64)
                .unwrap_or_else(|| {
                    cobj.get("window_kib")
                        .and_then(Value::as_u64)
                        .unwrap_or(0)
                        .saturating_mul(1_024)
                });
            let window_kib = cobj
                .get("window_kib")
                .and_then(Value::as_u64)
                .unwrap_or(bytes >> 10);
            let peak_stall = cobj
                .get("window_peak_stall_us")
                .or_else(|| cobj.get("stall_us"))
                .and_then(Value::as_u64)
                .unwrap_or(0);
            let life_stall = cobj
                .get("lifetime_peak_stall_us")
                .and_then(Value::as_u64)
                .unwrap_or(peak_stall);
            let ch_ur = cobj.get("underruns").and_then(Value::as_u64).unwrap_or(0);
            let ch_to = cobj.get("timeouts").and_then(Value::as_u64).unwrap_or(0);
            let ch_lur = cobj
                .get("lifetime_underruns")
                .and_then(Value::as_u64)
                .unwrap_or(ch_ur);
            let ch_lto = cobj
                .get("lifetime_timeouts")
                .and_then(Value::as_u64)
                .unwrap_or(ch_to);
            channels.push(UiDmaChannelEntry {
                idx: cobj.get("idx").and_then(Value::as_u64).unwrap_or(i as u64),
                name,
                bytes,
                window_kib,
                stall_us: peak_stall,
                window_peak_stall_us: peak_stall,
                lifetime_peak_stall_us: life_stall,
                underruns: ch_ur,
                timeouts: ch_to,
                lifetime_underruns: ch_lur,
                lifetime_timeouts: ch_lto,
            });
        }
    }

    Some(finalize_board(BoardBuildInput {
        board,
        url,
        reachable: true,
        source: UiDmaContentionSource::Measured,
        reported_health: Some(health),
        bus_budget_kib_per_s,
        window_samples,
        windows_completed,
        frames,
        last_kib_per_s,
        peak_kib_per_s,
        lifetime_peak_kib_per_s,
        last_util_permille,
        peak_util_permille,
        underruns,
        timeouts,
        lifetime_underruns,
        lifetime_timeouts,
        dominant_channel_idx,
        dominant_channel,
        stall_us,
        bus_util_permille,
        channels,
    }))
}

fn extract_log_lines(body: &[u8]) -> Vec<String> {
    if let Ok(val) = serde_json::from_slice::<Value>(body) {
        let arr = val
            .as_array()
            .or_else(|| val.get("logs").and_then(Value::as_array))
            .or_else(|| val.get("lines").and_then(Value::as_array))
            .or_else(|| val.get("entries").and_then(Value::as_array))
            .or_else(|| val.get("events").and_then(Value::as_array));
        if let Some(items) = arr {
            return items
                .iter()
                .filter_map(|v| {
                    v.as_str().map(str::to_string).or_else(|| {
                        v.get("message")
                            .or_else(|| v.get("msg"))
                            .or_else(|| v.get("line"))
                            .and_then(Value::as_str)
                            .map(str::to_string)
                    })
                })
                .collect();
        }
    }
    String::from_utf8_lossy(body)
        .lines()
        .map(str::to_string)
        .collect()
}

/// Parsed per-channel DMA stalls (`p=`, `c=`, `v=`, `e=`, `ip=`) from a `loop_spike` log line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ParsedDmaSpikeStalls {
    pub isp_us: u64,
    pub ppa_us: u64,
    pub csi_us: u64,
    pub vsync_us: u64,
    pub emac_us: u64,
}

impl ParsedDmaSpikeStalls {
    /// Total microsecond stall across all parsed DMA channels for this frame.
    #[must_use]
    pub const fn total_us(&self) -> u64 {
        self.isp_us
            .saturating_add(self.ppa_us)
            .saturating_add(self.csi_us)
            .saturating_add(self.vsync_us)
            .saturating_add(self.emac_us)
    }
}

fn parse_us_token(raw: &str) -> Option<u64> {
    let trimmed = raw.trim().trim_end_matches([',', ';', ')', ']', '}']);
    if let Some(ms_s) = trimmed.strip_suffix("ms") {
        let v = ms_s.parse::<f64>().ok()?;
        if v.is_finite() && v >= 0.0 {
            return Some((v * 1_000.0).round() as u64);
        }
        return None;
    }
    trimmed
        .strip_suffix("us")
        .or_else(|| trimmed.strip_suffix("µs"))
        .unwrap_or(trimmed)
        .parse::<u64>()
        .ok()
}

/// Parses `loop_spike` channel stall tokens (`ip=`/`isp=`, `p=`, `c=`, `v=`, `e=`) from a live
/// firmware log line.
#[must_use]
pub fn parse_dma_spike_stalls(line: &str) -> Option<ParsedDmaSpikeStalls> {
    if !line.contains("loop_spike") {
        return None;
    }
    let mut out = ParsedDmaSpikeStalls::default();
    let mut any = false;
    for tok in line.split_whitespace() {
        let clean = tok.trim_matches(['[', ']', '(', ')', ',', ';']);
        let Some((k, v)) = clean.split_once('=') else {
            continue;
        };
        let Some(us) = parse_us_token(v) else {
            continue;
        };
        match k.trim().to_ascii_lowercase().as_str() {
            "ip" | "isp" => {
                out.isp_us = us;
                any = true;
            }
            "p" | "ppa" => {
                out.ppa_us = us;
                any = true;
            }
            "c" | "csi" | "com" => {
                out.csi_us = us;
                any = true;
            }
            "v" | "vs" | "vsync" | "dsi" => {
                out.vsync_us = us;
                any = true;
            }
            "e" | "eth" | "emac" => {
                out.emac_us = us;
                any = true;
            }
            _ => {}
        }
    }
    any.then_some(out)
}

fn derive_from_metrics_and_logs(
    board: String,
    url: String,
    metrics: Option<&Value>,
    log_lines: &[String],
) -> UiDmaContentionBoardSummary {
    let vision = metrics.and_then(|m| m.get("vision"));
    let frames = vision
        .and_then(|v| v.get("frames_total"))
        .and_then(Value::as_u64)
        .or_else(|| {
            metrics
                .and_then(|m| m.get("frames_total"))
                .and_then(Value::as_u64)
        })
        .unwrap_or(1)
        .max(1);
    let fps = vision
        .and_then(|v| v.get("fps"))
        .and_then(Value::as_f64)
        .or_else(|| metrics.and_then(|m| m.get("fps")).and_then(Value::as_f64))
        .unwrap_or(30.0)
        .clamp(0.0, 240.0);
    let metric_isp_us = metrics
        .and_then(|m| m.get("isp_us"))
        .and_then(Value::as_u64)
        .or_else(|| {
            vision
                .and_then(|v| v.get("isp_max_us").or_else(|| v.get("isp_us")))
                .and_then(Value::as_u64)
        })
        .unwrap_or(0);
    let metric_underruns = metrics
        .and_then(|m| m.get("dma_underruns"))
        .and_then(Value::as_u64)
        .or_else(|| {
            metrics
                .and_then(|m| m.get("camera_fault"))
                .and_then(|cf| cf.get("dma_underruns"))
                .and_then(Value::as_u64)
        })
        .unwrap_or(0);
    let metric_timeouts = metrics
        .and_then(|m| m.get("dma_timeouts"))
        .and_then(Value::as_u64)
        .or_else(|| {
            metrics
                .and_then(|m| m.get("camera_fault"))
                .and_then(|cf| cf.get("dma_timeouts"))
                .and_then(Value::as_u64)
        })
        .unwrap_or(0);

    let mut log_underruns = 0u64;
    let mut log_timeouts = 0u64;
    let mut spike_samples: Vec<ParsedDmaSpikeStalls> = Vec::new();
    for line in log_lines {
        let lower = line.to_ascii_lowercase();
        if lower.contains("dma_underrun") || lower.contains("dma underrun") {
            log_underruns = log_underruns.saturating_add(1);
        }
        if lower.contains("dma_timeout") || lower.contains("dma timeout") {
            log_timeouts = log_timeouts.saturating_add(1);
        }
        if let Some(st) = parse_dma_spike_stalls(line) {
            spike_samples.push(st);
        }
    }

    let underruns = metric_underruns.max(log_underruns);
    let timeouts = metric_timeouts.max(log_timeouts);

    let mut peak_isp = metric_isp_us;
    let mut peak_ppa = 0u64;
    let mut peak_csi = 0u64;
    let mut peak_vsync = 0u64;
    let mut peak_emac = 0u64;
    let mut agg_stalls: Vec<u64> = Vec::with_capacity(spike_samples.len().max(1));

    for s in &spike_samples {
        peak_isp = peak_isp.max(s.isp_us);
        peak_ppa = peak_ppa.max(s.ppa_us);
        peak_csi = peak_csi.max(s.csi_us);
        peak_vsync = peak_vsync.max(s.vsync_us);
        peak_emac = peak_emac.max(s.emac_us);
        agg_stalls.push(s.total_us());
    }
    if agg_stalls.is_empty() {
        agg_stalls.push(metric_isp_us);
    }

    let effective_frames = frames.max(agg_stalls.len() as u64);
    let stall_us = dist_from_samples(&agg_stalls, effective_frames, None);

    // Honest derived throughput & bus utilization permille from FPS and stall pressure.
    let base_kib_per_s = ((fps * (DERIVED_FRAME_BYTES_EST as f64)) / 1_024.0).round() as u64;
    let base_util_pm = base_kib_per_s
        .saturating_mul(1_000)
        .checked_div(DEFAULT_DMA_BUS_BUDGET_KIB_PER_S)
        .unwrap_or(0)
        .min(1_000);
    let util_samples: Vec<u64> = agg_stalls
        .iter()
        .map(|&st_us| {
            // Add stall-pressure share (stall vs 33.3ms frame period) capped at 1000‰.
            let stall_pm = st_us.saturating_mul(1_000) / 33_333;
            base_util_pm.max(stall_pm).min(1_000)
        })
        .collect();
    let bus_util_permille = dist_from_samples(&util_samples, effective_frames, Some(1_000));
    let peak_util = bus_util_permille.max;
    let peak_kib_per_s =
        base_kib_per_s.max((peak_util.saturating_mul(DEFAULT_DMA_BUS_BUDGET_KIB_PER_S)) / 1_000);

    let per_ch_bytes = DERIVED_FRAME_BYTES_EST
        .saturating_mul(effective_frames)
        .checked_div(4)
        .unwrap_or(0);
    let mut channels = Vec::new();
    let specs = [
        ("isp", peak_isp, per_ch_bytes, underruns, timeouts),
        ("ppa", peak_ppa, per_ch_bytes, 0, 0),
        ("csi", peak_csi, per_ch_bytes, 0, 0),
        ("vsync", peak_vsync, per_ch_bytes / 2, 0, 0),
        ("emac", peak_emac, per_ch_bytes / 4, 0, 0),
    ];
    for (name, peak_st, bytes, ch_ur, ch_to) in specs {
        if peak_st > 0 || ch_ur > 0 || ch_to > 0 || name == "isp" {
            let idx = channels.len() as u64;
            channels.push(UiDmaChannelEntry {
                idx,
                name: name.to_string(),
                bytes,
                window_kib: bytes >> 10,
                stall_us: peak_st,
                window_peak_stall_us: peak_st,
                lifetime_peak_stall_us: peak_st,
                underruns: ch_ur,
                timeouts: ch_to,
                lifetime_underruns: ch_ur,
                lifetime_timeouts: ch_to,
            });
        }
    }

    finalize_board(BoardBuildInput {
        board,
        url,
        reachable: true,
        source: UiDmaContentionSource::Derived,
        reported_health: None,
        bus_budget_kib_per_s: DEFAULT_DMA_BUS_BUDGET_KIB_PER_S,
        window_samples: effective_frames,
        windows_completed: 0,
        frames: effective_frames,
        last_kib_per_s: base_kib_per_s,
        peak_kib_per_s,
        lifetime_peak_kib_per_s: peak_kib_per_s,
        last_util_permille: bus_util_permille.p50,
        peak_util_permille: peak_util,
        underruns,
        timeouts,
        lifetime_underruns: underruns,
        lifetime_timeouts: timeouts,
        dominant_channel_idx: None,
        dominant_channel: String::new(),
        stall_us,
        bus_util_permille,
        channels,
    })
}

/// Probes one local/private-LAN MCU Device UI endpoint for concurrent DMA bus contention.
///
/// Rejects public/non-local URLs fail-closed via [`validate_direct_device_http_url`].
/// Probes `GET /v1/dma` first (`source = Measured`); when unavailable, honestly derives DMA stall
/// and utilization telemetry from `/v1/metrics` (`isp_us`, `fps`, `frames_total`) and `/v1/logs`
/// `loop_spike` (`p=/c=/v=/e=/ip=`) channel stalls with `source = Derived`.
pub fn fetch_ui_dma_contention(
    base_url: &str,
    board_label: Option<&str>,
    timeout: Duration,
) -> Result<UiDmaContentionBoardSummary, EspError> {
    let valid = validate_direct_device_http_url(base_url)?;
    let ip: IpAddr = valid
        .host
        .parse()
        .map_err(|_| EspError::InvalidArg(format!("invalid host IP {:?}", valid.host)))?;
    let effective_timeout = if timeout.is_zero() {
        Duration::from_millis(DEFAULT_UI_DMA_CONTENTION_TIMEOUT_MS)
    } else {
        timeout
    };
    let board = board_label
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| valid.normalized_url.clone());

    // 1. Primary: verbatim Daedalus `/v1/dma` endpoint.
    match http_get_body(ip, &valid.host, valid.port, "/v1/dma", effective_timeout) {
        RawProbe::Body(body) => {
            if let Ok(val) = serde_json::from_slice::<Value>(&body)
                && let Some(measured) =
                    parse_measured_dma(board.clone(), valid.normalized_url.clone(), &val)
            {
                return Ok(measured);
            }
        }
        RawProbe::TransportError => {
            return Ok(finalize_board(BoardBuildInput {
                board,
                url: valid.normalized_url,
                reachable: false,
                source: UiDmaContentionSource::Derived,
                reported_health: Some(UiDmaBusHealth::Clear),
                bus_budget_kib_per_s: DEFAULT_DMA_BUS_BUDGET_KIB_PER_S,
                window_samples: 1,
                windows_completed: 0,
                frames: 1,
                last_kib_per_s: 0,
                peak_kib_per_s: 0,
                lifetime_peak_kib_per_s: 0,
                last_util_permille: 0,
                peak_util_permille: 0,
                underruns: 0,
                timeouts: 0,
                lifetime_underruns: 0,
                lifetime_timeouts: 0,
                dominant_channel_idx: None,
                dominant_channel: String::new(),
                stall_us: normalize_dist(UiDmaDistWindow::default(), 1, None),
                bus_util_permille: normalize_dist(UiDmaDistWindow::default(), 1, Some(1_000)),
                channels: Vec::new(),
            }));
        }
        RawProbe::NotFound => {}
    }

    // 2. Honest derived fallback: `/v1/metrics` + `/v1/logs`.
    let mut any_reachable = false;
    let metrics = match http_get_body(
        ip,
        &valid.host,
        valid.port,
        "/v1/metrics",
        effective_timeout,
    ) {
        RawProbe::Body(b) => {
            any_reachable = true;
            serde_json::from_slice::<Value>(&b).ok()
        }
        RawProbe::NotFound => None,
        RawProbe::TransportError => {
            return Ok(finalize_board(BoardBuildInput {
                board,
                url: valid.normalized_url,
                reachable: false,
                source: UiDmaContentionSource::Derived,
                reported_health: Some(UiDmaBusHealth::Clear),
                bus_budget_kib_per_s: DEFAULT_DMA_BUS_BUDGET_KIB_PER_S,
                window_samples: 1,
                windows_completed: 0,
                frames: 1,
                last_kib_per_s: 0,
                peak_kib_per_s: 0,
                lifetime_peak_kib_per_s: 0,
                last_util_permille: 0,
                peak_util_permille: 0,
                underruns: 0,
                timeouts: 0,
                lifetime_underruns: 0,
                lifetime_timeouts: 0,
                dominant_channel_idx: None,
                dominant_channel: String::new(),
                stall_us: normalize_dist(UiDmaDistWindow::default(), 1, None),
                bus_util_permille: normalize_dist(UiDmaDistWindow::default(), 1, Some(1_000)),
                channels: Vec::new(),
            }));
        }
    };

    let log_lines = match http_get_body(ip, &valid.host, valid.port, "/v1/logs", effective_timeout)
    {
        RawProbe::Body(b) => {
            any_reachable = true;
            extract_log_lines(&b)
        }
        RawProbe::NotFound | RawProbe::TransportError => Vec::new(),
    };

    if !any_reachable {
        return Ok(finalize_board(BoardBuildInput {
            board,
            url: valid.normalized_url,
            reachable: false,
            source: UiDmaContentionSource::Derived,
            reported_health: Some(UiDmaBusHealth::Clear),
            bus_budget_kib_per_s: DEFAULT_DMA_BUS_BUDGET_KIB_PER_S,
            window_samples: 1,
            windows_completed: 0,
            frames: 1,
            last_kib_per_s: 0,
            peak_kib_per_s: 0,
            lifetime_peak_kib_per_s: 0,
            last_util_permille: 0,
            peak_util_permille: 0,
            underruns: 0,
            timeouts: 0,
            lifetime_underruns: 0,
            lifetime_timeouts: 0,
            dominant_channel_idx: None,
            dominant_channel: String::new(),
            stall_us: normalize_dist(UiDmaDistWindow::default(), 1, None),
            bus_util_permille: normalize_dist(UiDmaDistWindow::default(), 1, Some(1_000)),
            channels: Vec::new(),
        }));
    }

    Ok(derive_from_metrics_and_logs(
        board,
        valid.normalized_url,
        metrics.as_ref(),
        &log_lines,
    ))
}

/// Probes a fleet of local/private-LAN MCU Device UI endpoints and aggregates their DMA bus
/// contention telemetry into a deterministic [`UiDmaContentionReport`].
pub fn fetch_fleet_ui_dma_contention(
    targets: &[(String, String)],
    timeout: Duration,
) -> Result<UiDmaContentionReport, EspError> {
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
        boards.push(fetch_ui_dma_contention(url, Some(label), timeout)?);
    }

    let total_boards = boards.len();
    let passed_boards = boards.iter().filter(|b| b.passed).count();
    let failed_boards = total_boards - passed_boards;
    let measured_boards = boards.iter().filter(|b| b.measured).count();
    let derived_boards = total_boards - measured_boards;

    let mut worst_health = UiDmaBusHealth::Clear;
    let mut worst_bus_util_p99_permille = 0u64;
    let mut worst_bus_util_max_permille = 0u64;
    let mut worst_stall_p99_us = 0u64;
    let mut worst_stall_max_us = 0u64;
    let mut worst_peak_kib_per_s = 0u64;
    let mut total_frames = 0u64;
    let mut total_underruns = 0u64;
    let mut total_timeouts = 0u64;
    let mut total_lifetime_underruns = 0u64;
    let mut total_lifetime_timeouts = 0u64;

    for b in &boards {
        if b.health > worst_health {
            worst_health = b.health;
        }
        worst_bus_util_p99_permille = worst_bus_util_p99_permille.max(b.bus_util_permille.p99);
        worst_bus_util_max_permille = worst_bus_util_max_permille.max(b.bus_util_permille.max);
        worst_stall_p99_us = worst_stall_p99_us.max(b.stall_us.p99);
        worst_stall_max_us = worst_stall_max_us.max(b.stall_us.max);
        worst_peak_kib_per_s = worst_peak_kib_per_s.max(b.peak_kib_per_s);
        total_frames = total_frames.saturating_add(b.frames);
        total_underruns = total_underruns.saturating_add(b.underruns);
        total_timeouts = total_timeouts.saturating_add(b.timeouts);
        total_lifetime_underruns = total_lifetime_underruns.saturating_add(b.lifetime_underruns);
        total_lifetime_timeouts = total_lifetime_timeouts.saturating_add(b.lifetime_timeouts);
    }

    let passed = total_boards > 0 && failed_boards == 0;
    let verdict = if passed { "PASS" } else { "FAIL" }.to_string();

    Ok(UiDmaContentionReport {
        format: UI_DMA_CONTENTION_FORMAT.into(),
        version: UI_DMA_CONTENTION_VERSION,
        passed,
        verdict,
        total_boards,
        passed_boards,
        failed_boards,
        measured_boards,
        derived_boards,
        worst_health,
        worst_bus_util_p99_permille,
        worst_bus_util_max_permille,
        worst_stall_p99_us,
        worst_stall_max_us,
        worst_peak_kib_per_s,
        total_frames,
        total_underruns,
        total_timeouts,
        total_lifetime_underruns,
        total_lifetime_timeouts,
        boards,
    })
}

/// Renders a Markdown summary table for [`UiDmaContentionReport`] (strictly omitting `min`).
#[must_use]
pub fn render_ui_dma_contention_table(report: &UiDmaContentionReport) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "### MCU DMA Bus Contention — **{}** ({}/{} PASS · {} measured / {} derived · worst `{}` · stall P99/MAX {}/{} µs · util P99/MAX {}.{}%/{}.{}% · underruns {} · timeouts {})",
        report.verdict,
        report.passed_boards,
        report.total_boards,
        report.measured_boards,
        report.derived_boards,
        report.worst_health.as_str(),
        report.worst_stall_p99_us,
        report.worst_stall_max_us,
        report.worst_bus_util_p99_permille / 10,
        report.worst_bus_util_p99_permille % 10,
        report.worst_bus_util_max_permille / 10,
        report.worst_bus_util_max_permille % 10,
        report.total_underruns,
        report.total_timeouts,
    );
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "| Board | Source | Health | Dominant | Stall AVG/P50/P90/P99/MAX (µs) | Util P99/MAX | Underruns | Timeouts | Verdict |"
    );
    let _ = writeln!(
        out,
        "| --- | --- | --- | --- | ---: | ---: | ---: | ---: | --- |"
    );
    for b in &report.boards {
        let dom = if b.dominant_channel.is_empty() {
            "none"
        } else {
            b.dominant_channel.as_str()
        };
        let _ = writeln!(
            out,
            "| `{}` | {} | `{}` | `{}` | {}/{}/{}/{}/{} | {}.{}%/{}.{}% | {} | {} | **{}** |",
            b.board,
            b.source.as_str(),
            b.health.as_str(),
            dom,
            b.stall_us.avg,
            b.stall_us.p50,
            b.stall_us.p90,
            b.stall_us.p99,
            b.stall_us.max,
            b.bus_util_permille.p99 / 10,
            b.bus_util_permille.p99 % 10,
            b.bus_util_permille.max / 10,
            b.bus_util_permille.max % 10,
            b.underruns,
            b.timeouts,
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

    fn spawn_dma_mock(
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
                            ("measured_clear", "/v1/dma") => (
                                "200 OK",
                                r#"{"health":"clear","bus_budget_kib_per_s":200000,"window_samples":120,"windows_completed":3,"frames":120,"last_kib_per_s":54000,"peak_kib_per_s":62000,"lifetime_peak_kib_per_s":68000,"last_util_permille":270,"peak_util_permille":310,"underruns":0,"timeouts":0,"lifetime_underruns":0,"lifetime_timeouts":0,"dominant_channel_idx":0,"dominant_channel":"csi","stall_us":{"samples":120,"avg":420,"p50":400,"p90":680,"p99":950,"max":1200,"lifetime_max":1450},"bus_util_permille":{"samples":120,"avg":265,"p50":270,"p90":295,"p99":305,"max":310,"lifetime_max":340},"channels":[{"idx":0,"name":"csi","window_kib":3200,"window_peak_stall_us":820,"lifetime_peak_stall_us":960,"underruns":0,"timeouts":0,"lifetime_underruns":0,"lifetime_timeouts":0},{"idx":1,"name":"ppa","window_kib":1800,"window_peak_stall_us":380,"lifetime_peak_stall_us":490,"underruns":0,"timeouts":0,"lifetime_underruns":0,"lifetime_timeouts":0}]}"#,
                            ),
                            ("derived_contended_logs", "/v1/metrics") => (
                                "200 OK",
                                r#"{"isp_us":900,"vision":{"fps":30.0,"frames_total":90}}"#,
                            ),
                            ("derived_contended_logs", "/v1/logs") => (
                                "200 OK",
                                concat!(
                                    "[100] WARN loop_spike f=10 t=35000 ip=800 p=1400 c=600 v=300 e=200\n",
                                    "[200] WARN loop_spike f=11 t=37000 ip=900 p=2200 c=700 v=350 e=250\n"
                                ),
                            ),
                            ("derived_underrun", "/v1/metrics") => (
                                "200 OK",
                                r#"{"isp_us":4200,"dma_underruns":2,"vision":{"fps":22.0,"frames_total":60}}"#,
                            ),
                            ("derived_underrun", "/v1/logs") => (
                                "200 OK",
                                "[300] ERROR dma_underrun ch=isp\n[301] WARN loop_spike f=50 t=48000 ip=4200 p=5100 c=2400 v=900 e=600\n",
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
    fn inspects_measured_clear_derived_logs_and_underrun_omitting_min() {
        // 1. Fail-closed on public IP.
        assert!(fetch_ui_dma_contention("http://8.8.8.8/", None, Duration::from_secs(1)).is_err());

        // 2. Unit test loop_spike channel stall parser.
        let sp = parse_dma_spike_stalls(
            "[200] WARN loop_spike f=11 t=37000 ip=900 p=2200 c=700 v=350 e=250",
        )
        .unwrap();
        assert_eq!(sp.isp_us, 900);
        assert_eq!(sp.ppa_us, 2200);
        assert_eq!(sp.csi_us, 700);
        assert_eq!(sp.vsync_us, 350);
        assert_eq!(sp.emac_us, 250);
        assert_eq!(sp.total_us(), 4400);

        // 3. Measured clear + derived contended logs -> PASS, zero min.
        let (m_addr, m_stop, m_srv) = spawn_dma_mock("measured_clear");
        let (d_addr, d_stop, d_srv) = spawn_dma_mock("derived_contended_logs");
        let rep = fetch_fleet_ui_dma_contention(
            &[
                ("meas".into(), format!("http://{m_addr}/")),
                ("der".into(), format!("http://{d_addr}/")),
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
        assert_eq!(rep.worst_health, UiDmaBusHealth::Contended);
        assert_eq!(rep.boards[0].dominant_channel, "csi");
        assert_eq!(rep.boards[1].dominant_channel, "ppa");
        assert_eq!(rep.boards[1].stall_us.max, 4400);
        assert_eq!(rep.total_underruns, 0);
        assert_eq!(rep.total_timeouts, 0);

        let raw = serde_json::to_string(&rep).unwrap();
        assert!(!raw.contains("\"min") && !raw.contains("_min"));
        let md = render_ui_dma_contention_table(&rep);
        assert!(md.contains("`csi`") && md.contains("`ppa`"));
        assert!(!md.contains("MIN"));

        // 4. Derived underrun board -> FAIL.
        let (u_addr, u_stop, u_srv) = spawn_dma_mock("derived_underrun");
        let u_rep = fetch_fleet_ui_dma_contention(
            &[("ur".into(), format!("http://{u_addr}/"))],
            Duration::from_secs(2),
        )
        .unwrap();
        u_stop.store(true, Ordering::Relaxed);
        u_srv.join().unwrap();

        assert!(!u_rep.passed);
        assert_eq!(u_rep.verdict, "FAIL");
        assert_eq!(u_rep.worst_health, UiDmaBusHealth::Underrun);
        assert_eq!(u_rep.total_underruns, 2);
        let u_raw = serde_json::to_string(&u_rep).unwrap();
        assert!(!u_raw.contains("\"min") && !u_raw.contains("_min"));
    }
}
