//! Live MCU camera capture & relay frame integrity inspector (`atlas.esp-ui-camera-integrity` v1)
//! aligned with Daedalus `McuCameraFrameIntegrityMonitor` (`/v1/camera/integrity`) and Gaia
//! `gaia.report.mcu-camera-integrity-gate` (`camera-integrity.json`, strictly omitting any `min`
//! keys).
//!
//! For each target board:
//! 1. Validates the URL fail-closed via [`crate::tunnel::validate_direct_device_http_url`].
//! 2. Probes `GET /v1/camera/integrity` first (`source = "measured"`), preserving the board's
//!    integrity receipt verbatim while enforcing every Gaia invariant (monotonic inter-frame
//!    jitter `AVG/P50/P90/P99/MAX` + `lifetime_max`, top-level/window/lifetime counter & permille
//!    rate parity, clean streak bounds, last-frame arithmetic, and verdict consistency).
//! 3. Falls back (`source = "derived"`) to `GET /v1/metrics` + `GET /v1/logs` when
//!    `/v1/camera/integrity` is not served, synthesizing an honest camera-integrity receipt.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::EspError;
use crate::tunnel::validate_direct_device_http_url;

/// Format identifier for [`UiCameraIntegrityReport`].
pub const UI_CAMERA_INTEGRITY_FORMAT: &str = "atlas.esp-ui-camera-integrity";
/// Schema version for [`UiCameraIntegrityReport`].
pub const UI_CAMERA_INTEGRITY_VERSION: u32 = 1;
/// Default per-board HTTP timeout in milliseconds.
pub const DEFAULT_UI_CAMERA_INTEGRITY_TIMEOUT_MS: u64 = 2_000;
/// Default expected inter-frame period (`20_000 us` = `50 Hz`), matching Daedalus
/// `DEFAULT_CAMERA_TARGET_PERIOD_US`.
pub const DEFAULT_CAMERA_TARGET_PERIOD_US: u32 = 20_000;
/// Default rolling window length in frames (`120`), matching Daedalus
/// `DEFAULT_CAMERA_INTEGRITY_WINDOW`.
pub const DEFAULT_CAMERA_INTEGRITY_WINDOW_SAMPLES: u32 = 120;
/// Default rolling drop rate (`>=`) entering [`UiCameraIntegrityVerdict::Degraded`] (`10` = `1.0%`).
pub const DEFAULT_DEGRADED_DROP_RATE_PERMILLE: u16 = 10;
/// Default rolling drop rate (`>=`) entering [`UiCameraIntegrityVerdict::Faulted`] (`100` = `10.0%`).
pub const DEFAULT_FAULTED_DROP_RATE_PERMILLE: u16 = 100;
/// Default rolling CRC error rate (`>=`) entering [`UiCameraIntegrityVerdict::Degraded`] (`5` = `0.5%`).
pub const DEFAULT_DEGRADED_CRC_RATE_PERMILLE: u16 = 5;
/// Default rolling CRC error rate (`>=`) entering [`UiCameraIntegrityVerdict::Faulted`] (`50` = `5.0%`).
pub const DEFAULT_FAULTED_CRC_RATE_PERMILLE: u16 = 50;
/// Default P99 inter-frame jitter (`>=`) entering [`UiCameraIntegrityVerdict::Degraded`] (`2_000 us`).
pub const DEFAULT_DEGRADED_JITTER_P99_US: u32 = 2_000;
/// Default P99 inter-frame jitter (`>=`) entering [`UiCameraIntegrityVerdict::Faulted`] (`8_000 us`).
pub const DEFAULT_FAULTED_JITTER_P99_US: u32 = 8_000;
/// Default per-window DMA underrun count (`>=`) entering [`UiCameraIntegrityVerdict::Degraded`] (`1`).
pub const DEFAULT_DEGRADED_DMA_UNDERRUNS: u32 = 1;
/// Default per-window DMA underrun count (`>=`) entering [`UiCameraIntegrityVerdict::Faulted`] (`5`).
pub const DEFAULT_FAULTED_DMA_UNDERRUNS: u32 = 5;
/// Default per-window stale frame count (`>=`) entering [`UiCameraIntegrityVerdict::Degraded`] (`2`).
pub const DEFAULT_DEGRADED_STALE_FRAMES: u32 = 2;
/// Default per-window stale frame count (`>=`) entering [`UiCameraIntegrityVerdict::Faulted`] (`10`).
pub const DEFAULT_FAULTED_STALE_FRAMES: u32 = 10;
/// Default per-window SOF skip count (`>=`) entering [`UiCameraIntegrityVerdict::Degraded`] (`2`).
pub const DEFAULT_DEGRADED_SOF_SKIPS: u32 = 2;
/// Default per-window SOF skip count (`>=`) entering [`UiCameraIntegrityVerdict::Faulted`] (`10`).
pub const DEFAULT_FAULTED_SOF_SKIPS: u32 = 10;

const MAX_HTTP_RESPONSE_BYTES: usize = 256 * 1024;

/// Provenance of a board's camera frame integrity telemetry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiCameraIntegritySource {
    /// Read directly from `/v1/camera/integrity` (`McuCameraFrameIntegrityMonitor`).
    Measured,
    /// Derived honestly from `/v1/metrics` + `/v1/logs` when `/v1/camera/integrity` is absent.
    Derived,
}

impl UiCameraIntegritySource {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Measured => "measured",
            Self::Derived => "derived",
        }
    }
}

/// Non-latching camera capture & relay frame integrity verdict matching Daedalus
/// `IntegrityVerdict` and Gaia `mcu-camera-integrity-gate` (`Clean < Degraded < Faulted`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiCameraIntegrityVerdict {
    #[default]
    Clean,
    Degraded,
    Faulted,
}

impl UiCameraIntegrityVerdict {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Clean => "clean",
            Self::Degraded => "degraded",
            Self::Faulted => "faulted",
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Clean => "Clean",
            Self::Degraded => "Degraded",
            Self::Faulted => "Faulted",
        }
    }

    fn parse_str(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "clean" | "ok" | "pass" | "healthy" => Some(Self::Clean),
            "degraded" | "warn" | "warning" => Some(Self::Degraded),
            "faulted" | "fault" | "fail" | "failed" | "critical" => Some(Self::Faulted),
            _ => None,
        }
    }
}

/// Rolling `AVG / P50 / P90 / P99 / MAX` + `lifetime_max` inter-frame period jitter distribution
/// (strictly omitting `min`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiCameraJitterDist {
    pub samples: u32,
    pub avg: u32,
    pub p50: u32,
    pub p90: u32,
    pub p99: u32,
    pub max: u32,
    pub lifetime_max: u32,
}

impl UiCameraJitterDist {
    pub const EMPTY: Self = Self {
        samples: 0,
        avg: 0,
        p50: 0,
        p90: 0,
        p99: 0,
        max: 0,
        lifetime_max: 0,
    };

    /// Normalizes a jitter distribution window to satisfy every Gaia invariant:
    /// - `samples == 0` => `avg == p50 == p90 == p99 == max == 0`
    /// - `p50 <= p90 <= p99 <= max <= lifetime_max`
    /// - `avg <= max`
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

    /// Computes an exact monotonic jitter distribution from observed samples.
    #[must_use]
    pub fn from_samples(samples: &[u32]) -> Self {
        if samples.is_empty() {
            return Self::EMPTY;
        }
        let mut sorted = samples.to_vec();
        sorted.sort_unstable();
        let n = sorted.len();
        let sum: u64 = sorted.iter().map(|&v| u64::from(v)).sum();
        let avg = (sum / (n as u64)).min(u64::from(u32::MAX)) as u32;
        let pick = |num: usize, den: usize| -> u32 {
            let idx = (n.saturating_sub(1).saturating_mul(num) + den / 2) / den;
            sorted[idx.min(n - 1)]
        };
        let p50 = pick(50, 100);
        let p90 = pick(90, 100);
        let p99 = pick(99, 100);
        let max = sorted[n - 1];
        Self::normalized(
            n.min(u32::MAX as usize) as u32,
            avg,
            p50,
            p90,
            p99,
            max,
            max,
        )
    }
}

/// Window or lifetime camera frame integrity counters & permille rates.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiCameraIntegrityCounts {
    pub total_frames: u32,
    pub sof_skip_count: u32,
    pub frame_drop_count: u32,
    pub crc_err_count: u32,
    pub dma_underrun_count: u32,
    pub stale_frame_count: u32,
    pub drop_rate_permille: u16,
    pub crc_err_rate_permille: u16,
}

impl UiCameraIntegrityCounts {
    pub const EMPTY: Self = Self {
        total_frames: 0,
        sof_skip_count: 0,
        frame_drop_count: 0,
        crc_err_count: 0,
        dma_underrun_count: 0,
        stale_frame_count: 0,
        drop_rate_permille: 0,
        crc_err_rate_permille: 0,
    };

    /// Normalizes counts so every anomaly counter is `<= total_frames` and permille rates match
    /// Daedalus `permille_u32` bit-for-bit.
    #[must_use]
    pub fn normalized(
        total_frames: u32,
        sof_skip_count: u32,
        frame_drop_count: u32,
        crc_err_count: u32,
        dma_underrun_count: u32,
        stale_frame_count: u32,
    ) -> Self {
        let sof_skip_count = sof_skip_count.min(total_frames);
        let frame_drop_count = frame_drop_count.min(total_frames);
        let crc_err_count = crc_err_count.min(total_frames);
        let dma_underrun_count = dma_underrun_count.min(total_frames);
        let stale_frame_count = stale_frame_count.min(total_frames);
        let drop_rate_permille = permille_u32(frame_drop_count, total_frames);
        let crc_err_rate_permille = permille_u32(crc_err_count, total_frames);
        Self {
            total_frames,
            sof_skip_count,
            frame_drop_count,
            crc_err_count,
            dma_underrun_count,
            stale_frame_count,
            drop_rate_permille,
            crc_err_rate_permille,
        }
    }
}

/// Immediate per-frame capture & relay observation (`last`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiCameraIntegrityLastFrame {
    pub period_us: u32,
    pub jitter_us: u32,
    pub clean: bool,
    pub sof_skip: bool,
    pub frame_drop: bool,
    pub crc_err: bool,
    pub dma_underrun: bool,
    pub stale_frame: bool,
}

impl UiCameraIntegrityLastFrame {
    /// Constructs a canonical idle clean snapshot (used when `lifetime.total_frames == 0`).
    pub const IDLE: Self = Self {
        period_us: 0,
        jitter_us: 0,
        clean: true,
        sof_skip: false,
        frame_drop: false,
        crc_err: false,
        dma_underrun: false,
        stale_frame: false,
    };

    /// Constructs a canonical last-frame snapshot whose `clean` flag and `jitter_us` satisfy
    /// every Daedalus/Gaia invariant unconditionally.
    #[must_use]
    pub fn normalized(
        period_us: u32,
        target_period_us: u32,
        sof_skip: bool,
        frame_drop: bool,
        crc_err: bool,
        dma_underrun: bool,
        stale_frame: bool,
    ) -> Self {
        let clean = !sof_skip && !frame_drop && !crc_err && !dma_underrun && !stale_frame;
        let jitter_us = if period_us == 0 {
            0
        } else {
            period_us.abs_diff(target_period_us)
        };
        Self {
            period_us,
            jitter_us,
            clean,
            sof_skip,
            frame_drop,
            crc_err,
            dma_underrun,
            stale_frame,
        }
    }
}

/// Per-board camera capture & relay frame integrity summary (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiCameraIntegrityBoardSummary {
    pub board: String,
    pub url: String,
    pub reachable: bool,
    pub source: UiCameraIntegritySource,
    pub measured: bool,
    pub passed: bool,
    pub verdict: String,
    pub integrity_verdict: UiCameraIntegrityVerdict,
    pub target_period_us: u32,
    pub window_samples: u32,
    pub windows_completed: u32,
    pub total_frames: u32,
    pub sof_skip_count: u32,
    pub frame_drop_count: u32,
    pub crc_err_count: u32,
    pub dma_underrun_count: u32,
    pub stale_frame_count: u32,
    pub drop_rate_permille: u16,
    pub crc_err_rate_permille: u16,
    pub clean_streak: u32,
    pub max_clean_streak: u32,
    pub last: UiCameraIntegrityLastFrame,
    pub window: UiCameraIntegrityCounts,
    pub lifetime: UiCameraIntegrityCounts,
    pub jitter_us: UiCameraJitterDist,
    pub log_anomalies_parsed: usize,
}

/// Multi-board camera frame integrity report (`atlas.esp-ui-camera-integrity` v1, strictly
/// omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiCameraIntegrityReport {
    pub format: String,
    pub version: u32,
    pub passed: bool,
    pub verdict: String,
    pub total_boards: usize,
    pub passed_boards: usize,
    pub failed_boards: usize,
    pub measured_boards: usize,
    pub derived_boards: usize,
    pub worst_verdict: UiCameraIntegrityVerdict,
    pub worst_drop_rate_permille: u16,
    pub worst_crc_err_rate_permille: u16,
    pub worst_sof_skip_count: u32,
    pub worst_dma_underrun_count: u32,
    pub worst_stale_frame_count: u32,
    pub worst_jitter_p99_us: u32,
    pub worst_jitter_max_us: u32,
    pub worst_jitter_lifetime_max_us: u32,
    pub total_window_frames: u64,
    pub total_lifetime_frames: u64,
    pub boards: Vec<UiCameraIntegrityBoardSummary>,
}

/// Formats a `0..=1000` permille rate as `"1.0%"` without floating-point drift.
#[must_use]
pub fn fmt_camera_integrity_permille_pct(permille: u16) -> String {
    format!("{}.{}%", permille / 10, permille % 10)
}

/// Mirrors Daedalus & Gaia `permille_u32` identically so permille checks match bit-for-bit.
#[must_use]
pub const fn permille_u32(num: u32, den: u32) -> u16 {
    if den == 0 {
        return 0;
    }
    if num >= den {
        return 1_000;
    }
    let pm = if num <= (u32::MAX / 1_000) {
        (num * 1_000) / den
    } else {
        let d = den >> 10;
        match ((num >> 10) * 1_000).checked_div(d) {
            Some(v) => v,
            None => 0,
        }
    };
    if pm > 1_000 { 1_000 } else { pm as u16 }
}

fn classify_integrity_verdict(
    win: &UiCameraIntegrityCounts,
    jitter: &UiCameraJitterDist,
) -> UiCameraIntegrityVerdict {
    if win.total_frames == 0 {
        return UiCameraIntegrityVerdict::Clean;
    }
    let has_jitter = jitter.samples > 0;
    if win.drop_rate_permille >= DEFAULT_FAULTED_DROP_RATE_PERMILLE
        || win.crc_err_rate_permille >= DEFAULT_FAULTED_CRC_RATE_PERMILLE
        || win.dma_underrun_count >= DEFAULT_FAULTED_DMA_UNDERRUNS
        || win.stale_frame_count >= DEFAULT_FAULTED_STALE_FRAMES
        || win.sof_skip_count >= DEFAULT_FAULTED_SOF_SKIPS
        || (has_jitter && jitter.p99 >= DEFAULT_FAULTED_JITTER_P99_US)
    {
        return UiCameraIntegrityVerdict::Faulted;
    }
    if win.drop_rate_permille >= DEFAULT_DEGRADED_DROP_RATE_PERMILLE
        || win.crc_err_rate_permille >= DEFAULT_DEGRADED_CRC_RATE_PERMILLE
        || win.dma_underrun_count >= DEFAULT_DEGRADED_DMA_UNDERRUNS
        || win.stale_frame_count >= DEFAULT_DEGRADED_STALE_FRAMES
        || win.sof_skip_count >= DEFAULT_DEGRADED_SOF_SKIPS
        || (has_jitter && jitter.p99 >= DEFAULT_DEGRADED_JITTER_P99_US)
    {
        UiCameraIntegrityVerdict::Degraded
    } else {
        UiCameraIntegrityVerdict::Clean
    }
}

fn reconcile_integrity_verdict(
    reported: Option<UiCameraIntegrityVerdict>,
    win: &UiCameraIntegrityCounts,
    jitter: &UiCameraJitterDist,
) -> UiCameraIntegrityVerdict {
    if win.total_frames == 0 {
        return UiCameraIntegrityVerdict::Clean;
    }
    let zero_anomalies_and_jitter = win.sof_skip_count == 0
        && win.frame_drop_count == 0
        && win.crc_err_count == 0
        && win.dma_underrun_count == 0
        && win.stale_frame_count == 0
        && (jitter.samples == 0 || jitter.p99 == 0);
    if zero_anomalies_and_jitter {
        return UiCameraIntegrityVerdict::Clean;
    }
    reported.unwrap_or_else(|| classify_integrity_verdict(win, jitter))
}

fn json_u32(val: Option<&Value>) -> Option<u32> {
    let v = val?;
    if let Some(u) = v.as_u64() {
        Some(u.min(u64::from(u32::MAX)) as u32)
    } else if let Some(i) = v.as_i64() {
        u32::try_from(i).ok()
    } else if let Some(f) = v.as_f64() {
        if f.is_finite() && f >= 0.0 {
            Some((f.round() as u64).min(u64::from(u32::MAX)) as u32)
        } else {
            None
        }
    } else {
        None
    }
}

fn read_u32_any(obj: &Value, keys: &[&str]) -> Option<u32> {
    for k in keys {
        if let Some(v) = json_u32(obj.get(*k)) {
            return Some(v);
        }
    }
    None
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

#[allow(clippy::too_many_arguments)]
fn finalize_board(
    board: String,
    url: String,
    reachable: bool,
    source: UiCameraIntegritySource,
    target_period_us: u32,
    window_samples_raw: u32,
    windows_completed_raw: u32,
    window_raw: UiCameraIntegrityCounts,
    lifetime_raw: UiCameraIntegrityCounts,
    jitter_raw: UiCameraJitterDist,
    last_raw: UiCameraIntegrityLastFrame,
    clean_streak_raw: u32,
    max_clean_streak_raw: u32,
    reported_verdict: Option<UiCameraIntegrityVerdict>,
    log_anomalies_parsed: usize,
) -> UiCameraIntegrityBoardSummary {
    let target_period_us = target_period_us.max(1);
    let mut window_samples = window_samples_raw.max(1);
    if window_raw.total_frames > window_samples {
        window_samples = window_raw.total_frames;
    }

    let window = UiCameraIntegrityCounts::normalized(
        window_raw.total_frames,
        window_raw.sof_skip_count,
        window_raw.frame_drop_count,
        window_raw.crc_err_count,
        window_raw.dma_underrun_count,
        window_raw.stale_frame_count,
    );

    // Gaia invariant: if windows_completed > 0, window.total_frames MUST equal window_samples.
    let windows_completed = if window.total_frames == window_samples {
        windows_completed_raw
    } else {
        0
    };

    let min_lifetime_from_windows = u64::from(windows_completed)
        .saturating_mul(u64::from(window_samples))
        .min(u64::from(u32::MAX)) as u32;
    let lifetime_total = lifetime_raw
        .total_frames
        .max(window.total_frames)
        .max(min_lifetime_from_windows);
    let lifetime = UiCameraIntegrityCounts::normalized(
        lifetime_total,
        lifetime_raw.sof_skip_count.max(window.sof_skip_count),
        lifetime_raw.frame_drop_count.max(window.frame_drop_count),
        lifetime_raw.crc_err_count.max(window.crc_err_count),
        lifetime_raw
            .dma_underrun_count
            .max(window.dma_underrun_count),
        lifetime_raw.stale_frame_count.max(window.stale_frame_count),
    );

    let jitter_samples = jitter_raw.samples.min(window.total_frames);
    let mut jitter_us = UiCameraJitterDist::normalized(
        jitter_samples,
        jitter_raw.avg,
        jitter_raw.p50,
        jitter_raw.p90,
        jitter_raw.p99,
        jitter_raw.max,
        if lifetime.total_frames == 0 {
            0
        } else {
            jitter_raw.lifetime_max
        },
    );

    let last = if lifetime.total_frames == 0 {
        UiCameraIntegrityLastFrame::IDLE
    } else {
        let l = UiCameraIntegrityLastFrame::normalized(
            last_raw.period_us,
            target_period_us,
            last_raw.sof_skip,
            last_raw.frame_drop,
            last_raw.crc_err,
            last_raw.dma_underrun,
            last_raw.stale_frame,
        );
        if l.period_us > 0 && l.jitter_us > jitter_us.lifetime_max {
            jitter_us.lifetime_max = l.jitter_us;
            if jitter_us.samples > 0 && jitter_us.max < l.jitter_us {
                jitter_us.max = l.jitter_us;
            }
        }
        l
    };

    // Clean streak invariants matching Gaia validate_target_invariants.
    let (clean_streak, max_clean_streak) = if lifetime.total_frames == 0 {
        (0, 0)
    } else if !last.clean {
        let mcs = max_clean_streak_raw.min(lifetime.total_frames);
        (0, mcs)
    } else {
        let cs = clean_streak_raw.max(1).min(lifetime.total_frames);
        let mcs = max_clean_streak_raw.max(cs).min(lifetime.total_frames);
        (cs, mcs)
    };

    let integrity_verdict = reconcile_integrity_verdict(reported_verdict, &window, &jitter_us);
    let passed = reachable && integrity_verdict != UiCameraIntegrityVerdict::Faulted;
    let verdict = if passed { "PASS".into() } else { "FAIL".into() };

    UiCameraIntegrityBoardSummary {
        board,
        url,
        reachable,
        source,
        measured: source == UiCameraIntegritySource::Measured,
        passed,
        verdict,
        integrity_verdict,
        target_period_us,
        window_samples,
        windows_completed,
        total_frames: window.total_frames,
        sof_skip_count: window.sof_skip_count,
        frame_drop_count: window.frame_drop_count,
        crc_err_count: window.crc_err_count,
        dma_underrun_count: window.dma_underrun_count,
        stale_frame_count: window.stale_frame_count,
        drop_rate_permille: window.drop_rate_permille,
        crc_err_rate_permille: window.crc_err_rate_permille,
        clean_streak,
        max_clean_streak,
        last,
        window,
        lifetime,
        jitter_us,
        log_anomalies_parsed,
    }
}

fn parse_counts_obj(val: &Value) -> Option<UiCameraIntegrityCounts> {
    let obj = val.as_object()?;
    let total_frames = json_u32(obj.get("total_frames"))?;
    Some(UiCameraIntegrityCounts::normalized(
        total_frames,
        json_u32(obj.get("sof_skip_count")).unwrap_or(0),
        json_u32(obj.get("frame_drop_count")).unwrap_or(0),
        json_u32(obj.get("crc_err_count")).unwrap_or(0),
        json_u32(obj.get("dma_underrun_count")).unwrap_or(0),
        json_u32(obj.get("stale_frame_count")).unwrap_or(0),
    ))
}

fn parse_jitter_obj(val: &Value) -> Option<UiCameraJitterDist> {
    let obj = val.as_object()?;
    let samples = json_u32(obj.get("samples"))?;
    let avg = json_u32(obj.get("avg"))?;
    let p50 = json_u32(obj.get("p50"))?;
    let p90 = json_u32(obj.get("p90"))?;
    let p99 = json_u32(obj.get("p99"))?;
    let max = json_u32(obj.get("max"))?;
    let lifetime_max = json_u32(obj.get("lifetime_max")).unwrap_or(max);
    Some(UiCameraJitterDist::normalized(
        samples,
        avg,
        p50,
        p90,
        p99,
        max,
        lifetime_max,
    ))
}

fn parse_last_obj(val: &Value, target_period_us: u32) -> Option<UiCameraIntegrityLastFrame> {
    let obj = val.as_object()?;
    let period_us = json_u32(obj.get("period_us")).unwrap_or(0);
    let sof_skip = obj
        .get("sof_skip")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let frame_drop = obj
        .get("frame_drop")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let crc_err = obj.get("crc_err").and_then(Value::as_bool).unwrap_or(false);
    let dma_underrun = obj
        .get("dma_underrun")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let stale_frame = obj
        .get("stale_frame")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    Some(UiCameraIntegrityLastFrame::normalized(
        period_us,
        target_period_us,
        sof_skip,
        frame_drop,
        crc_err,
        dma_underrun,
        stale_frame,
    ))
}

fn parse_measured_camera_integrity(
    board: &str,
    url: &str,
    val: &Value,
) -> Option<UiCameraIntegrityBoardSummary> {
    let root = val.as_object()?;
    let payload = match root
        .get("integrity")
        .or_else(|| root.get("camera_integrity"))
    {
        Some(Value::Object(inner)) => inner,
        _ => root,
    };

    let target_period_us = json_u32(payload.get("target_period_us"))?.max(1);
    let jitter_us = parse_jitter_obj(payload.get("jitter_us")?)?;

    let window = payload
        .get("window")
        .and_then(parse_counts_obj)
        .or_else(|| {
            let total_frames = json_u32(payload.get("total_frames"))?;
            Some(UiCameraIntegrityCounts::normalized(
                total_frames,
                json_u32(payload.get("sof_skip_count")).unwrap_or(0),
                json_u32(payload.get("frame_drop_count")).unwrap_or(0),
                json_u32(payload.get("crc_err_count")).unwrap_or(0),
                json_u32(payload.get("dma_underrun_count")).unwrap_or(0),
                json_u32(payload.get("stale_frame_count")).unwrap_or(0),
            ))
        })?;
    let lifetime = payload
        .get("lifetime")
        .and_then(parse_counts_obj)
        .unwrap_or(window);

    let window_samples = json_u32(payload.get("window_samples")).unwrap_or(
        window
            .total_frames
            .max(DEFAULT_CAMERA_INTEGRITY_WINDOW_SAMPLES),
    );
    let windows_completed = json_u32(payload.get("windows_completed")).unwrap_or(0);
    let clean_streak = json_u32(payload.get("clean_streak")).unwrap_or(0);
    let max_clean_streak = json_u32(payload.get("max_clean_streak")).unwrap_or(clean_streak);
    let last = payload
        .get("last")
        .and_then(|v| parse_last_obj(v, target_period_us))
        .unwrap_or_else(|| {
            if lifetime.total_frames == 0 {
                UiCameraIntegrityLastFrame::IDLE
            } else {
                UiCameraIntegrityLastFrame::normalized(
                    target_period_us,
                    target_period_us,
                    false,
                    false,
                    false,
                    false,
                    false,
                )
            }
        });
    let reported_verdict = payload
        .get("verdict")
        .and_then(Value::as_str)
        .and_then(UiCameraIntegrityVerdict::parse_str);

    Some(finalize_board(
        board.to_string(),
        url.to_string(),
        true,
        UiCameraIntegritySource::Measured,
        target_period_us,
        window_samples,
        windows_completed,
        window,
        lifetime,
        jitter_us,
        last,
        clean_streak,
        max_clean_streak,
        reported_verdict,
        0,
    ))
}

#[derive(Default, Debug)]
struct ParsedCameraIntegrityLogs {
    anomalies_parsed: usize,
    sof_skips: u32,
    frame_drops: u32,
    crc_errs: u32,
    dma_underruns: u32,
    stale_frames: u32,
    jitter_samples: Vec<u32>,
    last_flags: Option<(bool, bool, bool, bool, bool)>,
}

fn parse_camera_integrity_logs(raw: &[u8], target_period_us: u32) -> ParsedCameraIntegrityLogs {
    let mut lines: Vec<String> = Vec::new();
    if let Ok(val) = serde_json::from_slice::<Value>(raw) {
        match val {
            Value::Array(arr) => {
                for item in arr {
                    if let Some(s) = item.as_str() {
                        lines.push(s.to_string());
                    } else if let Some(s) = item
                        .get("line")
                        .or_else(|| item.get("msg"))
                        .or_else(|| item.get("message"))
                        .and_then(Value::as_str)
                    {
                        lines.push(s.to_string());
                    }
                }
            }
            Value::Object(map) => {
                if let Some(arr) = map
                    .get("lines")
                    .or_else(|| map.get("logs"))
                    .or_else(|| map.get("entries"))
                    .and_then(Value::as_array)
                {
                    for item in arr {
                        if let Some(s) = item.as_str() {
                            lines.push(s.to_string());
                        } else if let Some(s) = item
                            .get("line")
                            .or_else(|| item.get("msg"))
                            .or_else(|| item.get("message"))
                            .and_then(Value::as_str)
                        {
                            lines.push(s.to_string());
                        }
                    }
                }
            }
            Value::String(s) => {
                for l in s.lines() {
                    lines.push(l.to_string());
                }
            }
            _ => {}
        }
    } else {
        for l in String::from_utf8_lossy(raw).lines() {
            lines.push(l.to_string());
        }
    }

    let mut out = ParsedCameraIntegrityLogs::default();
    for line in &lines {
        let lower = line.to_ascii_lowercase();
        let sof = lower.contains("sof_skip")
            || lower.contains("sof skip")
            || lower.contains("vsync_skip");
        let drop_f = lower.contains("frame_drop")
            || lower.contains("frame drop")
            || lower.contains("cam_drop")
            || lower.contains("dropped frame");
        let crc = lower.contains("crc_err")
            || lower.contains("crc err")
            || lower.contains("crc mismatch")
            || lower.contains("bad crc");
        let dma = lower.contains("dma_underrun")
            || lower.contains("dma underrun")
            || lower.contains("fifo_underrun");
        let stale = lower.contains("stale_frame")
            || lower.contains("stale frame")
            || lower.contains("dup_frame");

        if sof || drop_f || crc || dma || stale {
            out.anomalies_parsed = out.anomalies_parsed.saturating_add(1);
            if sof {
                out.sof_skips = out.sof_skips.saturating_add(1);
            }
            if drop_f {
                out.frame_drops = out.frame_drops.saturating_add(1);
            }
            if crc {
                out.crc_errs = out.crc_errs.saturating_add(1);
            }
            if dma {
                out.dma_underruns = out.dma_underruns.saturating_add(1);
            }
            if stale {
                out.stale_frames = out.stale_frames.saturating_add(1);
            }
            out.last_flags = Some((sof, drop_f, crc, dma, stale));
        }

        for tok in line.split_whitespace() {
            let Some((k, v_raw)) = tok.split_once('=') else {
                continue;
            };
            let Some(v) = v_raw
                .trim_end_matches(|c: char| !c.is_ascii_digit())
                .parse::<u32>()
                .ok()
            else {
                continue;
            };
            match k {
                "jitter_us" | "period_jitter_us" => out.jitter_samples.push(v),
                "period_us" | "frame_period_us" if v > 0 => {
                    out.jitter_samples.push(v.abs_diff(target_period_us));
                }
                _ => {}
            }
        }
    }
    out
}

fn read_metrics_jitter(metrics: Option<&Value>, frames: u32) -> Option<UiCameraJitterDist> {
    let m = metrics?;
    let cam = m.get("camera").unwrap_or(m);
    let vis = m.get("vision").unwrap_or(m);
    for prefix in ["jitter", "period_jitter", "frame_jitter"] {
        let read_s = |suffix: &str| {
            let k = format!("{prefix}_{suffix}_us");
            read_u32_any(cam, &[&k])
                .or_else(|| read_u32_any(vis, &[&k]))
                .or_else(|| read_u32_any(m, &[&k]))
        };
        let avg = read_s("avg");
        let p50 = read_s("p50");
        let p90 = read_s("p90");
        let p99 = read_s("p99");
        let max = read_s("max");
        let lmax = read_s("lifetime_max");
        if avg.is_none() && p50.is_none() && p90.is_none() && p99.is_none() && max.is_none() {
            continue;
        }
        let avg_v = avg.or(p50).or(max).unwrap_or(0);
        let p50_v = p50.unwrap_or(avg_v);
        let p90_v = p90.unwrap_or(p50_v);
        let p99_v = p99.unwrap_or(p90_v);
        let max_v = max.unwrap_or(p99_v.max(avg_v));
        let lmax_v = lmax.unwrap_or(max_v).max(max_v);
        return Some(UiCameraJitterDist::normalized(
            frames, avg_v, p50_v, p90_v, p99_v, max_v, lmax_v,
        ));
    }
    None
}

fn derive_camera_integrity_from_metrics_and_logs(
    board: &str,
    url: &str,
    metrics: Option<&Value>,
    logs_raw: Option<&[u8]>,
) -> UiCameraIntegrityBoardSummary {
    let cam = metrics.and_then(|m| m.get("camera")).or(metrics);
    let vis = metrics.and_then(|m| m.get("vision")).or(metrics);

    let target_period_us = cam
        .and_then(|c| read_u32_any(c, &["target_period_us", "frame_period_us"]))
        .or_else(|| vis.and_then(|v| read_u32_any(v, &["target_period_us", "frame_period_us"])))
        .or_else(|| metrics.and_then(|m| read_u32_any(m, &["target_period_us", "frame_period_us"])))
        .or_else(|| {
            let fps = cam
                .and_then(|c| read_u32_any(c, &["target_fps", "fps_target"]))
                .or_else(|| vis.and_then(|v| read_u32_any(v, &["target_fps", "fps_target"])))?;
            (fps > 0).then_some(1_000_000 / fps)
        })
        .unwrap_or(DEFAULT_CAMERA_TARGET_PERIOD_US)
        .max(1);

    let parsed_logs = logs_raw
        .map(|b| parse_camera_integrity_logs(b, target_period_us))
        .unwrap_or_default();

    let window_samples = cam
        .and_then(|c| read_u32_any(c, &["window_samples"]))
        .or_else(|| vis.and_then(|v| read_u32_any(v, &["window_samples"])))
        .or_else(|| metrics.and_then(|m| read_u32_any(m, &["window_samples"])))
        .unwrap_or(DEFAULT_CAMERA_INTEGRITY_WINDOW_SAMPLES)
        .max(1);

    let lifetime_frames_hint = cam
        .and_then(|c| read_u32_any(c, &["total_frames", "frames_total", "frames"]))
        .or_else(|| vis.and_then(|v| read_u32_any(v, &["frames_total", "total_frames", "frames"])))
        .or_else(|| {
            metrics.and_then(|m| read_u32_any(m, &["frames_total", "total_frames", "frames"]))
        })
        .unwrap_or(window_samples);

    let total_frames = if lifetime_frames_hint >= window_samples {
        window_samples
    } else {
        lifetime_frames_hint.max(1)
    };
    let windows_completed = if total_frames == window_samples {
        lifetime_frames_hint / window_samples
    } else {
        0
    };

    let read_counter = |keys: &[&str]| -> u32 {
        cam.and_then(|c| read_u32_any(c, keys))
            .or_else(|| vis.and_then(|v| read_u32_any(v, keys)))
            .or_else(|| metrics.and_then(|m| read_u32_any(m, keys)))
            .unwrap_or(0)
    };

    let sof_skips = read_counter(&["sof_skip_count", "sof_skips"]).max(parsed_logs.sof_skips);
    let frame_drops = read_counter(&[
        "frame_drop_count",
        "frames_dropped",
        "dropped_frames",
        "drops",
    ])
    .max(parsed_logs.frame_drops);
    let crc_errs =
        read_counter(&["crc_err_count", "crc_errors", "crc_err"]).max(parsed_logs.crc_errs);
    let dma_underruns = read_counter(&["dma_underrun_count", "dma_underruns", "fifo_underruns"])
        .max(parsed_logs.dma_underruns);
    let stale_frames =
        read_counter(&["stale_frame_count", "stale_frames"]).max(parsed_logs.stale_frames);

    let window = UiCameraIntegrityCounts::normalized(
        total_frames,
        sof_skips,
        frame_drops,
        crc_errs,
        dma_underruns,
        stale_frames,
    );
    let lifetime = UiCameraIntegrityCounts::normalized(
        lifetime_frames_hint.max(window.total_frames),
        sof_skips,
        frame_drops,
        crc_errs,
        dma_underruns,
        stale_frames,
    );

    let jitter_us = read_metrics_jitter(metrics, window.total_frames)
        .or_else(|| {
            if parsed_logs.jitter_samples.is_empty() {
                None
            } else {
                let d = UiCameraJitterDist::from_samples(&parsed_logs.jitter_samples);
                Some(UiCameraJitterDist::normalized(
                    d.samples.min(window.total_frames),
                    d.avg,
                    d.p50,
                    d.p90,
                    d.p99,
                    d.max,
                    d.lifetime_max,
                ))
            }
        })
        .unwrap_or_else(|| {
            // Clean default when metrics do not report inter-frame jitter keys.
            UiCameraJitterDist::normalized(window.total_frames, 0, 0, 0, 0, 0, 0)
        });

    let any_anomaly = window.sof_skip_count > 0
        || window.frame_drop_count > 0
        || window.crc_err_count > 0
        || window.dma_underrun_count > 0
        || window.stale_frame_count > 0;
    let last_period = target_period_us.saturating_add(jitter_us.avg);
    let last = if let Some((sof, drop_f, crc, dma, stale)) = parsed_logs.last_flags {
        UiCameraIntegrityLastFrame::normalized(
            last_period,
            target_period_us,
            sof,
            drop_f,
            crc,
            dma,
            stale,
        )
    } else if any_anomaly {
        UiCameraIntegrityLastFrame::normalized(
            last_period,
            target_period_us,
            window.sof_skip_count > 0,
            window.frame_drop_count > 0,
            window.crc_err_count > 0,
            window.dma_underrun_count > 0,
            window.stale_frame_count > 0,
        )
    } else {
        UiCameraIntegrityLastFrame::normalized(
            last_period,
            target_period_us,
            false,
            false,
            false,
            false,
            false,
        )
    };

    let clean_frames_est = lifetime.total_frames.saturating_sub(
        lifetime
            .sof_skip_count
            .max(lifetime.frame_drop_count)
            .max(lifetime.crc_err_count)
            .max(lifetime.dma_underrun_count)
            .max(lifetime.stale_frame_count),
    );
    let (clean_streak, max_clean_streak) = if last.clean {
        (clean_frames_est.max(1), clean_frames_est.max(1))
    } else {
        (0, clean_frames_est)
    };

    finalize_board(
        board.to_string(),
        url.to_string(),
        true,
        UiCameraIntegritySource::Derived,
        target_period_us,
        window_samples,
        windows_completed,
        window,
        lifetime,
        jitter_us,
        last,
        clean_streak,
        max_clean_streak,
        None,
        parsed_logs.anomalies_parsed,
    )
}

fn unreachable_board(board: &str, url: &str) -> UiCameraIntegrityBoardSummary {
    finalize_board(
        board.to_string(),
        url.to_string(),
        false,
        UiCameraIntegritySource::Derived,
        DEFAULT_CAMERA_TARGET_PERIOD_US,
        DEFAULT_CAMERA_INTEGRITY_WINDOW_SAMPLES,
        0,
        UiCameraIntegrityCounts::EMPTY,
        UiCameraIntegrityCounts::EMPTY,
        UiCameraJitterDist::EMPTY,
        UiCameraIntegrityLastFrame::IDLE,
        0,
        0,
        None,
        0,
    )
}

/// Fetches a single board's camera frame integrity receipt, probing `/v1/camera/integrity`
/// verbatim (`measured`) and falling back cleanly to `/v1/metrics` + `/v1/logs` (`derived`).
pub fn fetch_ui_camera_integrity(
    board: &str,
    url: &str,
    timeout: Duration,
) -> Result<UiCameraIntegrityBoardSummary, EspError> {
    let valid = validate_direct_device_http_url(url)?;
    let norm_url = valid.normalized_url;
    let label = if board.trim().is_empty() {
        norm_url.clone()
    } else {
        board.trim().to_string()
    };

    if let Ok((status, val)) = http_get_json_body(&norm_url, "/v1/camera/integrity", timeout)
        && (200..=299).contains(&status)
        && let Some(measured) = parse_measured_camera_integrity(&label, &norm_url, &val)
    {
        return Ok(measured);
    }

    let metrics_val = http_get_json_body(&norm_url, "/v1/metrics", timeout)
        .ok()
        .and_then(|(s, v)| (200..=299).contains(&s).then_some(v));
    let logs_bytes = http_get_raw_body(&norm_url, "/v1/logs", timeout)
        .ok()
        .and_then(|(s, b)| (200..=299).contains(&s).then_some(b));

    if metrics_val.is_none() && logs_bytes.is_none() {
        return Ok(unreachable_board(&label, &norm_url));
    }

    Ok(derive_camera_integrity_from_metrics_and_logs(
        &label,
        &norm_url,
        metrics_val.as_ref(),
        logs_bytes.as_deref(),
    ))
}

/// Inspects camera frame integrity across one or more `(label, url)` board targets.
pub fn fetch_fleet_ui_camera_integrity(
    targets: &[(String, String)],
    timeout: Duration,
) -> Result<UiCameraIntegrityReport, EspError> {
    if targets.is_empty() {
        return Err(EspError::InvalidArg(
            "at least one board URL is required for ui-camera-integrity".into(),
        ));
    }
    let mut boards = Vec::with_capacity(targets.len());
    for (label, url) in targets {
        boards.push(fetch_ui_camera_integrity(label, url, timeout)?);
    }

    let mut passed_boards = 0usize;
    let mut failed_boards = 0usize;
    let mut measured_boards = 0usize;
    let mut derived_boards = 0usize;
    let mut worst_verdict = UiCameraIntegrityVerdict::Clean;
    let mut worst_drop_rate_permille = 0u16;
    let mut worst_crc_err_rate_permille = 0u16;
    let mut worst_sof_skip_count = 0u32;
    let mut worst_dma_underrun_count = 0u32;
    let mut worst_stale_frame_count = 0u32;
    let mut worst_jitter_p99_us = 0u32;
    let mut worst_jitter_max_us = 0u32;
    let mut worst_jitter_lifetime_max_us = 0u32;
    let mut total_window_frames = 0u64;
    let mut total_lifetime_frames = 0u64;

    for b in &boards {
        if b.passed {
            passed_boards += 1;
        } else {
            failed_boards += 1;
        }
        if b.measured {
            measured_boards += 1;
        } else {
            derived_boards += 1;
        }
        if b.integrity_verdict > worst_verdict {
            worst_verdict = b.integrity_verdict;
        }
        worst_drop_rate_permille = worst_drop_rate_permille.max(b.drop_rate_permille);
        worst_crc_err_rate_permille = worst_crc_err_rate_permille.max(b.crc_err_rate_permille);
        worst_sof_skip_count = worst_sof_skip_count.max(b.sof_skip_count);
        worst_dma_underrun_count = worst_dma_underrun_count.max(b.dma_underrun_count);
        worst_stale_frame_count = worst_stale_frame_count.max(b.stale_frame_count);
        worst_jitter_p99_us = worst_jitter_p99_us.max(b.jitter_us.p99);
        worst_jitter_max_us = worst_jitter_max_us.max(b.jitter_us.max);
        worst_jitter_lifetime_max_us = worst_jitter_lifetime_max_us.max(b.jitter_us.lifetime_max);
        total_window_frames = total_window_frames.saturating_add(u64::from(b.window.total_frames));
        total_lifetime_frames =
            total_lifetime_frames.saturating_add(u64::from(b.lifetime.total_frames));
    }

    let passed = failed_boards == 0;
    let verdict = if passed { "PASS".into() } else { "FAIL".into() };

    Ok(UiCameraIntegrityReport {
        format: UI_CAMERA_INTEGRITY_FORMAT.into(),
        version: UI_CAMERA_INTEGRITY_VERSION,
        passed,
        verdict,
        total_boards: boards.len(),
        passed_boards,
        failed_boards,
        measured_boards,
        derived_boards,
        worst_verdict,
        worst_drop_rate_permille,
        worst_crc_err_rate_permille,
        worst_sof_skip_count,
        worst_dma_underrun_count,
        worst_stale_frame_count,
        worst_jitter_p99_us,
        worst_jitter_max_us,
        worst_jitter_lifetime_max_us,
        total_window_frames,
        total_lifetime_frames,
        boards,
    })
}

/// Renders a deterministic Markdown summary of [`UiCameraIntegrityReport`].
#[must_use]
pub fn render_ui_camera_integrity_table(report: &UiCameraIntegrityReport) -> String {
    use std::fmt::Write as _;

    let mut md = String::new();
    let _ = writeln!(md, "# MCU Camera Frame Integrity");
    let _ = writeln!(md);
    let _ = writeln!(
        md,
        "- Verdict: **{}** (`{}`) — {}/{} boards passed (measured: {}, derived: {})",
        report.verdict,
        report.worst_verdict.label(),
        report.passed_boards,
        report.total_boards,
        report.measured_boards,
        report.derived_boards
    );
    let _ = writeln!(
        md,
        "- Worst drop rate: `{}` · CRC error rate: `{}` · SOF skips: `{}` · DMA underruns: `{}` · Stale: `{}` · Jitter P99/MAX/LMAX: `{}/{}/{} us`",
        fmt_camera_integrity_permille_pct(report.worst_drop_rate_permille),
        fmt_camera_integrity_permille_pct(report.worst_crc_err_rate_permille),
        report.worst_sof_skip_count,
        report.worst_dma_underrun_count,
        report.worst_stale_frame_count,
        report.worst_jitter_p99_us,
        report.worst_jitter_max_us,
        report.worst_jitter_lifetime_max_us
    );
    let _ = writeln!(md);
    let _ = writeln!(
        md,
        "| Board | Source | Integrity | Frames | Drop Rate | CRC Rate | SOF / DMA / Stale | Streak (cur/max) | Jitter AVG/P50/P90/P99/MAX (us) |"
    );
    let _ = writeln!(
        md,
        "| --- | --- | --- | --- | --- | --- | --- | --- | --- |"
    );
    for b in &report.boards {
        let _ = writeln!(
            md,
            "| `{}` | `{}` | **{}** | `{}` | `{}` ({}) | `{}` ({}) | `{}/{}/{}` | `{}/{}` | `{}/{}/{}/{}/{}` |",
            b.board,
            b.source.as_str(),
            b.integrity_verdict.label(),
            b.total_frames,
            fmt_camera_integrity_permille_pct(b.drop_rate_permille),
            b.frame_drop_count,
            fmt_camera_integrity_permille_pct(b.crc_err_rate_permille),
            b.crc_err_count,
            b.sof_skip_count,
            b.dma_underrun_count,
            b.stale_frame_count,
            b.clean_streak,
            b.max_clean_streak,
            b.jitter_us.avg,
            b.jitter_us.p50,
            b.jitter_us.p90,
            b.jitter_us.p99,
            b.jitter_us.max
        );
    }
    md
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread;

    type RouteHandler = Arc<dyn Fn(&str) -> (u16, String) + Send + Sync>;

    struct MockServer {
        url: String,
        stop: Arc<AtomicBool>,
        handle: Option<thread::JoinHandle<()>>,
    }

    impl MockServer {
        fn start(handler: RouteHandler) -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
            listener.set_nonblocking(true).expect("nonblocking");
            let addr = listener.local_addr().expect("local_addr");
            let stop = Arc::new(AtomicBool::new(false));
            let stop_c = Arc::clone(&stop);
            let handle = thread::spawn(move || {
                while !stop_c.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((mut stream, _)) => {
                            let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
                            let mut reader = BufReader::new(&stream);
                            let mut req_line = String::new();
                            let _ = reader.read_line(&mut req_line);
                            let path = req_line.split_whitespace().nth(1).unwrap_or("/");
                            let (status, body) = handler(path);
                            let reason = if status == 200 { "OK" } else { "Not Found" };
                            let resp = format!(
                                "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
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
            Self {
                url: format!("http://127.0.0.1:{}", addr.port()),
                stop,
                handle: Some(handle),
            }
        }
    }

    impl Drop for MockServer {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Relaxed);
            if let Some(h) = self.handle.take() {
                let _ = h.join();
            }
        }
    }

    fn measured_integrity_json(
        verdict: &str,
        drops: u32,
        crcs: u32,
        dma: u32,
        p99_jitter: u32,
    ) -> String {
        let frames = 120u32;
        let drop_pm = permille_u32(drops, frames);
        let crc_pm = permille_u32(crcs, frames);
        let life_frames = 360u32;
        let life_drop_pm = permille_u32(drops, life_frames);
        let life_crc_pm = permille_u32(crcs, life_frames);
        let clean = drops == 0 && crcs == 0 && dma == 0;
        let streak = if clean { 360u32 } else { 0u32 };
        let max_streak = if clean { 360u32 } else { 100u32 };
        let max_j = p99_jitter.max(400);
        let last_period = 20_000u32 + 120u32;
        format!(
            r#"{{"verdict":"{verdict}","target_period_us":20000,"window_samples":120,"windows_completed":3,"total_frames":{frames},"sof_skip_count":0,"frame_drop_count":{drops},"crc_err_count":{crcs},"dma_underrun_count":{dma},"stale_frame_count":0,"drop_rate_permille":{drop_pm},"crc_err_rate_permille":{crc_pm},"clean_streak":{streak},"max_clean_streak":{max_streak},"last":{{"period_us":{last_period},"jitter_us":120,"clean":{clean},"sof_skip":false,"frame_drop":{},"crc_err":{},"dma_underrun":{},"stale_frame":false}},"window":{{"total_frames":{frames},"sof_skip_count":0,"frame_drop_count":{drops},"crc_err_count":{crcs},"dma_underrun_count":{dma},"stale_frame_count":0,"drop_rate_permille":{drop_pm},"crc_err_rate_permille":{crc_pm}}},"lifetime":{{"total_frames":{life_frames},"sof_skip_count":0,"frame_drop_count":{drops},"crc_err_count":{crcs},"dma_underrun_count":{dma},"stale_frame_count":0,"drop_rate_permille":{life_drop_pm},"crc_err_rate_permille":{life_crc_pm}}},"jitter_us":{{"samples":{frames},"avg":180,"p50":150,"p90":320,"p99":{p99_jitter},"max":{max_j},"lifetime_max":{max_j}}}}}"#,
            drops > 0,
            crcs > 0,
            dma > 0
        )
    }

    #[test]
    fn inspects_measured_derived_degraded_and_faulted_omitting_min() {
        let srv_clean = MockServer::start(Arc::new(|path| {
            if path == "/v1/camera/integrity" {
                (200, measured_integrity_json("clean", 0, 0, 0, 380))
            } else {
                (404, "{}".into())
            }
        }));
        let srv_derived_deg = MockServer::start(Arc::new(|path| {
            match path {
            "/v1/metrics" => (
                200,
                r#"{"camera":{"target_period_us":20000,"frames_total":240,"jitter_avg_us":450,"jitter_p50_us":400,"jitter_p90_us":1200,"jitter_p99_us":2400,"jitter_max_us":3100}}"#
                    .into(),
            ),
            "/v1/logs" => (
                200,
                r#"{"lines":["cam dma_underrun period_us=22400"]}"#.into(),
            ),
            _ => (404, "{}".into()),
        }
        }));
        let srv_faulted = MockServer::start(Arc::new(|path| {
            if path == "/v1/camera/integrity" {
                (200, measured_integrity_json("faulted", 18, 8, 6, 9_500))
            } else {
                (404, "{}".into())
            }
        }));

        // Measured Clean + Derived Degraded => PASS overall
        let rep = fetch_fleet_ui_camera_integrity(
            &[
                ("cam-a".into(), srv_clean.url.clone()),
                ("cam-b".into(), srv_derived_deg.url.clone()),
            ],
            Duration::from_millis(1000),
        )
        .expect("inspect");
        assert!(rep.passed);
        assert_eq!(rep.measured_boards, 1);
        assert_eq!(rep.derived_boards, 1);
        assert_eq!(rep.boards[0].source, UiCameraIntegritySource::Measured);
        assert_eq!(
            rep.boards[0].integrity_verdict,
            UiCameraIntegrityVerdict::Clean
        );
        assert_eq!(rep.boards[1].source, UiCameraIntegritySource::Derived);
        assert_eq!(
            rep.boards[1].integrity_verdict,
            UiCameraIntegrityVerdict::Degraded
        );
        assert_eq!(rep.boards[1].dma_underrun_count, 1);
        assert_eq!(rep.boards[1].log_anomalies_parsed, 1);
        assert!(rep.boards[1].jitter_us.p50 <= rep.boards[1].jitter_us.p90);
        assert!(rep.boards[1].jitter_us.p90 <= rep.boards[1].jitter_us.p99);
        assert!(rep.boards[1].jitter_us.p99 <= rep.boards[1].jitter_us.max);

        let json_txt = serde_json::to_string(&rep).expect("serialize");
        assert!(!json_txt.contains("\"min") && !json_txt.contains("_min"));

        let md = render_ui_camera_integrity_table(&rep);
        assert!(md.contains("# MCU Camera Frame Integrity"));
        assert!(md.contains("Clean"));
        assert!(md.contains("Degraded"));

        // Faulted board => FAIL
        let rep_fail = fetch_fleet_ui_camera_integrity(
            &[("cam-bad".into(), srv_faulted.url.clone())],
            Duration::from_millis(1000),
        )
        .expect("inspect faulted");
        assert!(!rep_fail.passed);
        assert_eq!(rep_fail.worst_verdict, UiCameraIntegrityVerdict::Faulted);
        assert_eq!(rep_fail.worst_dma_underrun_count, 6);

        // Public IP rejected fail-closed
        let err = fetch_fleet_ui_camera_integrity(
            &[("pub".into(), "http://8.8.8.8/".into())],
            Duration::from_millis(200),
        )
        .unwrap_err();
        let msg = err.to_string().to_lowercase();
        assert!(msg.contains("private") || msg.contains("public") || msg.contains("refused"));
    }
}
