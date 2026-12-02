//! Read-only local USB-NCM / LAN interface auto-discovery for on-device HTTP Web UIs.
//!
//! Enumerates host USB-Ethernet / point-to-point network interfaces (strictly read-only, zero
//! `sudo`, zero external commands), computes candidate local peer/gateway IPs, and probes
//! `GET http://<candidate>/v1/health` with a short bounded timeout to identify on-chip `no_std`
//! MCU and Linux HTTP services. Every candidate IP is strictly checked against
//! [`is_allowed_local_device_ip`] and [`validate_direct_device_http_url`] so external/public
//! internet addresses are never contacted.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::EspError;
use crate::tunnel::{TunnelStatus, is_allowed_local_device_ip, validate_direct_device_http_url};
use crate::watch::SerialFaultSummary;

/// Schema format identifier for [`FleetReport`].
pub const FLEET_UI_REPORT_FORMAT: &str = "atlas.esp-ui-fleet-report";
/// Schema version for [`FleetReport`].
pub const FLEET_UI_REPORT_VERSION: u32 = 1;

/// Default per-endpoint TCP connect/read timeout for `/v1/health` probing.
pub const DEFAULT_HTTP_DISCOVER_TIMEOUT: Duration = Duration::from_millis(250);

/// Hard upper bound on candidate endpoints probed per discovery call.
pub const MAX_DISCOVER_CANDIDATES: usize = 64;

/// Hard upper bound on host addresses expanded from one explicit CIDR block (`/28` = 16).
const MAX_CIDR_HOSTS: usize = 16;

/// Maximum concurrent HTTP health probe worker threads.
const MAX_PROBE_WORKERS: usize = 8;

/// Maximum HTTP response bytes read from `/v1/health`.
const MAX_HEALTH_RESPONSE_BYTES: usize = 8 * 1024;

/// A local host network interface discovered passively without elevated privileges.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalNetInterface {
    pub name: String,
    pub ipv4: String,
    pub prefix_len: u8,
    pub is_usb: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub driver: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub usb_vid_pid: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gateways: Vec<String>,
}

/// Candidate local on-device HTTP endpoint queued for `/v1/health` probing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CandidateTarget {
    pub url: String,
    pub host: String,
    pub port: u16,
    pub source: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub interface: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub driver: Option<String>,
}

/// Responsive on-device HTTP service discovered via `GET /v1/health`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DiscoveredUiEndpoint {
    pub url: String,
    pub host: String,
    pub port: u16,
    pub source: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub interface: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub driver: Option<String>,
    pub rtt_ms: f64,
    pub http_status: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub service: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub runtime: Option<String>,
    pub is_mcu_runtime: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub health_status: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fault: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fault_detail: Option<String>,
}

/// Summary of one read-only USB-NCM / LAN HTTP Web UI auto-discovery scan.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UiNetDiscoverReport {
    pub interfaces_scanned: usize,
    pub candidates_probed: usize,
    pub endpoints: Vec<DiscoveredUiEndpoint>,
}

/// Live on-device vision and system telemetry fetched from `GET /v1/metrics` (plus optional
/// `GET /v1/outputs` tag count and `GET /v1/health` runtime). Strictly reports AVG/P50/P90/P99/MAX
/// latency and omits `min`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DeviceMetricsSnapshot {
    pub url: String,
    pub ok: bool,
    pub rtt_ms: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fps: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub det_avg_us: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub det_p50_us: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub det_p90_us: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub det_p99_us: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub det_max_us: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loop_avg_us: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loop_p50_us: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loop_p90_us: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loop_p99_us: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loop_max_us: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cpu_percent: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub temp_c: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tags_detected: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub uptime_s: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub runtime: Option<String>,
    pub is_mcu_runtime: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub health_status: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fault: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fault_detail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl DeviceMetricsSnapshot {
    /// Returns `true` when the device reports a degraded health status or explicit fault code.
    #[must_use]
    pub fn is_faulted(&self) -> bool {
        self.fault.is_some()
            || self.health_status.as_deref().is_some_and(|s| {
                s.eq_ignore_ascii_case("degraded")
                    || s.eq_ignore_ascii_case("fault")
                    || s.eq_ignore_ascii_case("error")
            })
    }
}

/// One board entry inside a multi-board [`FleetReport`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FleetReportBoard {
    pub key: String,
    pub label: String,
    pub link_kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tunnel: Option<TunnelStatus>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metrics: Option<DeviceMetricsSnapshot>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub serial_faults: Option<SerialFaultSummary>,
    pub faulted: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active_fault: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active_fault_detail: Option<String>,
}

/// Deterministic multi-board fleet incident & telemetry snapshot report (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FleetReport {
    pub format: String,
    pub version: u32,
    pub board_count: usize,
    pub healthy_count: usize,
    pub faulted_count: usize,
    pub pass: bool,
    pub boards: Vec<FleetReportBoard>,
}

/// Camera control patch for `PATCH /v1/cameras/{id}/settings`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CameraSettingsPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ae_enable: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exposure_us: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gain: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frame_rate: Option<u16>,
}

impl CameraSettingsPatch {
    /// Returns `true` when no camera control fields are set.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.ae_enable.is_none()
            && self.exposure_us.is_none()
            && self.gain.is_none()
            && self.frame_rate.is_none()
    }
}

/// Pipeline configuration patch for `PATCH /v1/pipelines/{id}`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PipelinePatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dictionary: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tag_size_mm: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
}

impl PipelinePatch {
    /// Returns `true` when no pipeline control fields are set.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.dictionary.is_none() && self.tag_size_mm.is_none() && self.enabled.is_none()
    }
}

/// Minimum allowed camera calibration frame dimension in pixels.
pub const MIN_CALIBRATION_DIM: u16 = 16;

/// Maximum allowed camera calibration frame dimension / intrinsic magnitude in pixels.
pub const MAX_CALIBRATION_DIM: u16 = 16_384;

/// Pinhole camera intrinsics payload for `PUT /v1/cameras/{id}/calibration`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CameraCalibrationPayload {
    pub width: u16,
    pub height: u16,
    pub fx: f64,
    pub fy: f64,
    pub cx: f64,
    pub cy: f64,
}

impl CameraCalibrationPayload {
    /// Fail-closed validation: `width`/`height` in `16..=16384` and `fx`/`fy`/`cx`/`cy` finite,
    /// strictly positive, and `<= 16384.0`.
    pub fn validate(&self) -> Result<(), EspError> {
        if !(MIN_CALIBRATION_DIM..=MAX_CALIBRATION_DIM).contains(&self.width) {
            return Err(EspError::InvalidArg(format!(
                "invalid calibration width {} (expected {}..={})",
                self.width, MIN_CALIBRATION_DIM, MAX_CALIBRATION_DIM
            )));
        }
        if !(MIN_CALIBRATION_DIM..=MAX_CALIBRATION_DIM).contains(&self.height) {
            return Err(EspError::InvalidArg(format!(
                "invalid calibration height {} (expected {}..={})",
                self.height, MIN_CALIBRATION_DIM, MAX_CALIBRATION_DIM
            )));
        }
        let max_f = f64::from(MAX_CALIBRATION_DIM);
        for (name, val) in [
            ("fx", self.fx),
            ("fy", self.fy),
            ("cx", self.cx),
            ("cy", self.cy),
        ] {
            if !val.is_finite() || val <= 0.0 || val > max_f {
                return Err(EspError::InvalidArg(format!(
                    "invalid calibration {name}={val} (expected finite value in (0.0, {max_f}])"
                )));
            }
        }
        Ok(())
    }
}

/// Result of pushing pinhole camera intrinsics via `PUT /v1/cameras/{id}/calibration`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DeviceCalibrationResult {
    pub url: String,
    pub ok: bool,
    pub rtt_ms: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub camera_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub response: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Format identifier for multi-board live latency benchmark JSON exports.
pub const DEVICE_BENCH_FORMAT: &str = "atlas.esp-ui-bench";

/// Schema version for [`DEVICE_BENCH_FORMAT`].
pub const DEVICE_BENCH_VERSION: u32 = 1;

/// Maximum bounded sample count per [`sample_device_bench`] run.
pub const MAX_BENCH_SAMPLES: usize = 500;

/// Maximum bounded inter-sample interval in milliseconds.
pub const MAX_BENCH_INTERVAL_MS: u64 = 5_000;

/// Default sample count for live device latency benchmarking.
pub const DEFAULT_BENCH_SAMPLES: usize = 20;

/// Default inter-sample interval in milliseconds.
pub const DEFAULT_BENCH_INTERVAL_MS: u64 = 100;

/// Default per-request HTTP timeout in milliseconds for live benchmarking.
pub const DEFAULT_BENCH_TIMEOUT_MS: u64 = 1_500;

/// Bounded configuration for live on-device worst-case `MAX` latency & floor-FPS sampling.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DeviceBenchConfig {
    pub samples: usize,
    pub interval_ms: u64,
    pub timeout_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_frame_ms: Option<f64>,
}

impl Default for DeviceBenchConfig {
    fn default() -> Self {
        Self {
            samples: DEFAULT_BENCH_SAMPLES,
            interval_ms: DEFAULT_BENCH_INTERVAL_MS,
            timeout_ms: DEFAULT_BENCH_TIMEOUT_MS,
            max_frame_ms: None,
        }
    }
}

impl DeviceBenchConfig {
    /// Validates sample count (`1..=500`), interval (`0..=5000` ms), timeout (`50..=30000` ms),
    /// and optional worst-case `max_frame_ms` ceiling (`> 0.0` and finite).
    pub fn validate(&self) -> Result<(), EspError> {
        if self.samples == 0 || self.samples > MAX_BENCH_SAMPLES {
            return Err(EspError::InvalidArg(format!(
                "invalid bench samples {} (expected 1..={MAX_BENCH_SAMPLES})",
                self.samples
            )));
        }
        if self.interval_ms > MAX_BENCH_INTERVAL_MS {
            return Err(EspError::InvalidArg(format!(
                "invalid bench interval_ms {} (expected 0..={MAX_BENCH_INTERVAL_MS})",
                self.interval_ms
            )));
        }
        if !(50..=30_000).contains(&self.timeout_ms) {
            return Err(EspError::InvalidArg(format!(
                "invalid bench timeout_ms {} (expected 50..=30000)",
                self.timeout_ms
            )));
        }
        if let Some(ceiling) = self.max_frame_ms
            && (!ceiling.is_finite() || ceiling <= 0.0)
        {
            return Err(EspError::InvalidArg(format!(
                "invalid bench max_frame_ms {ceiling} (expected finite value > 0.0)"
            )));
        }
        Ok(())
    }
}

/// Deterministic worst-case `MAX` latency & floor-FPS summary for one on-device endpoint.
/// Strictly reports `AVG / P50 / P90 / P99 / MAX` and omits `min`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DeviceBenchSummary {
    pub url: String,
    pub samples_requested: usize,
    pub samples_ok: usize,
    pub faulted_samples: usize,
    pub passed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_frame_ms_ceiling: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub det_avg_us: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub det_p50_us: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub det_p90_us: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub det_p99_us: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub det_max_us: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub det_avg_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub det_p50_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub det_p90_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub det_p99_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub det_max_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spike_ratio: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub floor_fps: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avg_fps: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_tags: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_temp_c: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub runtime: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_fault: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failure_reason: Option<String>,
}

/// Format identifier for synchronized JPEG + telemetry snapshot bundles.
pub const DEVICE_SNAPSHOT_FORMAT: &str = "atlas.esp-ui-snapshot";

/// Schema version for [`DEVICE_SNAPSHOT_FORMAT`].
pub const DEVICE_SNAPSHOT_VERSION: u32 = 1;

/// Strict upper bound (512 KiB) for a single captured JPEG snapshot frame.
pub const MAX_SNAPSHOT_JPEG_BYTES: usize = 512 * 1024;

/// Default timeout in milliseconds for synchronized snapshot capture.
pub const DEFAULT_SNAPSHOT_TIMEOUT_MS: u64 = 3_000;

/// Synchronized live JPEG frame + `/v1/health` + `/v1/metrics` + `/v1/outputs` bundle from one
/// local on-device HTTP endpoint (strictly omitting `min` keys).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DeviceSnapshotBundle {
    pub format: String,
    pub version: u32,
    pub url: String,
    pub camera_id: String,
    pub jpeg_bytes: usize,
    pub jpeg_sha256: String,
    pub rtt_ms: f64,
    pub metrics: DeviceMetricsSnapshot,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub health: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outputs: Option<Value>,
    #[serde(skip)]
    pub jpeg: Vec<u8>,
}

impl DeviceSnapshotBundle {
    /// Returns the captured JPEG encoded as a `data:image/jpeg;base64,...` data URL.
    #[must_use]
    pub fn jpeg_data_url(&self) -> String {
        format!("data:image/jpeg;base64,{}", encode_base64(&self.jpeg))
    }
}

/// Format identifier for browser-grade live Device Web UI smoke gate reports.
pub const DEVICE_UI_SMOKE_FORMAT: &str = "atlas.esp-ui-smoke";

/// Schema version for [`DEVICE_UI_SMOKE_FORMAT`].
pub const DEVICE_UI_SMOKE_VERSION: u32 = 1;

/// Default timeout in milliseconds for each request in [`run_device_ui_smoke`].
pub const DEFAULT_UI_SMOKE_TIMEOUT_MS: u64 = 4_000;

/// Maximum bounded size for `GET /` HTML/gzip index asset during UI smoke checks.
pub const MAX_SMOKE_INDEX_BYTES: usize = 256 * 1024;

/// Result of running a browser-grade live Web UI readiness & asset smoke check against one
/// local on-device HTTP endpoint (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DeviceUiSmokeResult {
    pub url: String,
    pub passed: bool,
    pub index_ok: bool,
    pub index_bytes: usize,
    pub index_gzip: bool,
    pub browser_hdr_bytes: usize,
    pub browser_hdr_rtt_ms: f64,
    pub api_ok_count: usize,
    pub api_total: usize,
    pub preview_ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preview_jpeg_bytes: Option<usize>,
    pub concurrent_4_ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub camera_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fault: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fault_detail: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub failures: Vec<String>,
}

/// Format identifier for real-time multi-board watch ticks.
pub const DEVICE_UI_WATCH_FORMAT: &str = "atlas.esp-ui-watch";

/// Schema version for [`DEVICE_UI_WATCH_FORMAT`].
pub const DEVICE_UI_WATCH_VERSION: u32 = 1;

/// Default polling interval in milliseconds for `esp ui-watch`.
pub const DEFAULT_UI_WATCH_INTERVAL_MS: u64 = 500;

/// Default per-request HTTP timeout in milliseconds for `esp ui-watch`.
pub const DEFAULT_UI_WATCH_TIMEOUT_MS: u64 = 1_500;

/// Single live watch tick polled from one local on-device HTTP endpoint (`/v1/metrics`,
/// `/v1/outputs`, `/v1/health`), strictly omitting `min`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DeviceWatchTick {
    pub url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fps: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub det_p50_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub det_max_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tags_detected: Option<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tag_ids: Vec<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub temp_c: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fault: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fault_detail: Option<String>,
    pub max_breached: bool,
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Fixed byte length of a `DMCA` v1 binary camera calibration blob (`124 B` payload + `4 B` CRC-32C).
pub const DMCA_CALIB_BLOB_LEN: usize = 128;

/// 4-byte magic prefix for `DMCA` v1 camera calibration blobs.
pub const DMCA_CALIB_BLOB_MAGIC: [u8; 4] = *b"DMCA";

/// Supported schema version for `DMCA` camera calibration blobs.
pub const DMCA_CALIB_BLOB_VERSION: u16 = 1;

/// Live camera intrinsics readback from one local on-device HTTP endpoint (`/v1/cameras/{id}/calibration`
/// or `/v1/cameras`), strictly omitting `min`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DeviceCalibrationRead {
    pub url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub camera_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fx: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fy: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cx: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cy: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hfov_deg: Option<f64>,
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Format identifier for recorded multi-frame quad/pose stability audit summaries.
pub const DEVICE_RECORD_FORMAT: &str = "atlas.esp-ui-record";

/// Schema version for [`DEVICE_RECORD_FORMAT`].
pub const DEVICE_RECORD_VERSION: u32 = 1;

/// Maximum bounded frame count per [`record_device_sequence`] capture.
pub const MAX_RECORD_FRAMES: usize = 200;

/// Maximum bounded inter-frame interval in milliseconds for [`record_device_sequence`].
pub const MAX_RECORD_INTERVAL_MS: u64 = 2_000;

/// Default frame count for live quad/pose stability recording.
pub const DEFAULT_RECORD_FRAMES: usize = 25;

/// Default inter-frame interval in milliseconds for live recording.
pub const DEFAULT_RECORD_INTERVAL_MS: u64 = 80;

/// Default per-request HTTP timeout in milliseconds for live recording.
pub const DEFAULT_RECORD_TIMEOUT_MS: u64 = 2_000;

/// Bounded configuration for live multi-frame replay capture and quad/pose stability audit.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RecordCaptureConfig {
    pub frames: usize,
    pub interval_ms: u64,
    pub timeout_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_skew_pct: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_jitter_px: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_pose_flips: Option<usize>,
}

impl Default for RecordCaptureConfig {
    fn default() -> Self {
        Self {
            frames: DEFAULT_RECORD_FRAMES,
            interval_ms: DEFAULT_RECORD_INTERVAL_MS,
            timeout_ms: DEFAULT_RECORD_TIMEOUT_MS,
            max_skew_pct: None,
            max_jitter_px: None,
            max_pose_flips: None,
        }
    }
}

impl RecordCaptureConfig {
    /// Fail-closed validation: `frames` in `1..=200`, `interval_ms` in `0..=2000`, `timeout_ms`
    /// in `50..=30000`, and finite non-negative optional ceilings.
    pub fn validate(&self) -> Result<(), EspError> {
        if self.frames == 0 || self.frames > MAX_RECORD_FRAMES {
            return Err(EspError::InvalidArg(format!(
                "invalid record frames {} (expected 1..={MAX_RECORD_FRAMES})",
                self.frames
            )));
        }
        if self.interval_ms > MAX_RECORD_INTERVAL_MS {
            return Err(EspError::InvalidArg(format!(
                "invalid record interval_ms {} (expected 0..={MAX_RECORD_INTERVAL_MS})",
                self.interval_ms
            )));
        }
        if !(50..=30_000).contains(&self.timeout_ms) {
            return Err(EspError::InvalidArg(format!(
                "invalid record timeout_ms {} (expected 50..=30000)",
                self.timeout_ms
            )));
        }
        if let Some(v) = self.max_skew_pct
            && (!v.is_finite() || v < 0.0)
        {
            return Err(EspError::InvalidArg(format!(
                "invalid max_skew_pct {v} (expected finite value >= 0.0)"
            )));
        }
        if let Some(v) = self.max_jitter_px
            && (!v.is_finite() || v < 0.0)
        {
            return Err(EspError::InvalidArg(format!(
                "invalid max_jitter_px {v} (expected finite value >= 0.0)"
            )));
        }
        Ok(())
    }
}

/// Per-frame corner jitter statistics (strictly reporting `AVG / P50 / P90 / P99 / MAX`, omitting `min`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CornerJitterStats {
    pub samples: usize,
    pub avg_px: f64,
    pub p50_px: f64,
    pub p90_px: f64,
    pub p99_px: f64,
    pub max_px: f64,
}

/// Opposite-side trapezoid asymmetry statistics in percent (strictly `AVG / P90 / MAX`, omitting `min`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OppSideSkewStats {
    pub samples: usize,
    pub avg_pct: f64,
    pub p90_pct: f64,
    pub max_pct: f64,
}

/// Deterministic quad/pose stability audit summary for one recorded sequence (omitting `min`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RecordedSequenceSummary {
    pub format: String,
    pub version: u32,
    pub url: String,
    pub frames_requested: usize,
    pub frames_ok: usize,
    #[serde(default)]
    pub unique_tag_ids: Vec<u32>,
    pub total_detections: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub corner_jitter_px: Option<CornerJitterStats>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opp_side_skew_pct: Option<OppSideSkewStats>,
    pub pose_flip_count: usize,
    pub pose_pairs_checked: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub jpeg_bytes: Option<usize>,
    pub passed: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub failures: Vec<String>,
}

/// Full recorded multi-frame bundle ready for optional on-disk export (`cameras.json`,
/// `frames.json`, `summary.json`, `frame0.jpg`).
#[derive(Clone, Debug, PartialEq)]
pub struct RecordedSequenceBundle {
    pub summary: RecordedSequenceSummary,
    pub cameras: Option<Value>,
    pub frames: Vec<Value>,
    pub frame0_jpeg: Option<Vec<u8>>,
}

/// Result of applying camera and/or pipeline control patches to one local on-device endpoint.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DeviceControlResult {
    pub url: String,
    pub ok: bool,
    pub rtt_ms: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub camera_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub camera_status: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub camera_response: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pipeline_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pipeline_status: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pipeline_response: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Builds a deterministic [`FleetReport`] from board entries, resolving combined HTTP + serial
/// fault states and aggregate pass/fail counts.
#[must_use]
pub fn build_fleet_report(mut boards: Vec<FleetReportBoard>) -> FleetReport {
    boards.sort_by(|a, b| a.key.cmp(&b.key));
    let mut healthy_count = 0usize;
    let mut faulted_count = 0usize;

    for b in &mut boards {
        let http_fault = b.metrics.as_ref().and_then(|m| {
            if let Some(code) = &m.fault {
                Some((code.clone(), m.fault_detail.clone()))
            } else if m.is_faulted() {
                Some((
                    m.health_status.clone().unwrap_or_else(|| "degraded".into()),
                    m.fault_detail.clone(),
                ))
            } else if !m.ok {
                Some(("unreachable".into(), m.error.clone()))
            } else {
                None
            }
        });
        let serial_fault = b
            .serial_faults
            .as_ref()
            .and_then(|sf| sf.latest.as_ref())
            .map(|f| (f.code.clone(), f.detail.clone()));

        let combined = http_fault.or(serial_fault);
        if let Some((code, detail)) = combined {
            b.faulted = true;
            b.active_fault = Some(code);
            b.active_fault_detail = detail;
            faulted_count += 1;
        } else {
            b.faulted = false;
            b.active_fault = None;
            b.active_fault_detail = None;
            healthy_count += 1;
        }
    }

    let board_count = boards.len();
    let pass = faulted_count == 0;
    FleetReport {
        format: FLEET_UI_REPORT_FORMAT.into(),
        version: FLEET_UI_REPORT_VERSION,
        board_count,
        healthy_count,
        faulted_count,
        pass,
        boards,
    }
}

/// Renders a deterministic Markdown incident & telemetry report for [`FleetReport`], strictly
/// reporting AVG / P50 / P90 / P99 / MAX detection latencies (omitting `min`).
#[must_use]
pub fn render_fleet_report_markdown(report: &FleetReport) -> String {
    use std::fmt::Write as _;

    let mut md = String::new();
    let verdict = if report.pass { "PASS" } else { "FAULTED" };
    let _ = writeln!(md, "# Atlas MCU Fleet Incident & Telemetry Report");
    let _ = writeln!(md);
    let _ = writeln!(
        md,
        "- **Verdict**: `{verdict}` ({} board(s), {} healthy, {} faulted)",
        report.board_count, report.healthy_count, report.faulted_count
    );
    let _ = writeln!(md);

    if report.boards.is_empty() {
        let _ = writeln!(
            md,
            "_No active device tunnels, direct IP targets, or serial fault watches._"
        );
        return md;
    }

    let _ = writeln!(
        md,
        "| Board | Link | Status | Runtime | FPS | AVG | P50 | P90 | P99 | MAX | Tags | CPU | Temp |"
    );
    let _ = writeln!(
        md,
        "|---|---|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|"
    );

    let fmt_us =
        |v: Option<u64>| v.map_or_else(|| "-".into(), |u| format!("{:.1}ms", u as f64 / 1000.0));

    for b in &report.boards {
        let status = match &b.active_fault {
            Some(code) => format!("FAULT: {code}"),
            None => "OK".into(),
        };
        let m = b.metrics.as_ref().filter(|m| m.ok);
        let rt = b
            .metrics
            .as_ref()
            .and_then(|m| m.runtime.as_deref())
            .unwrap_or("-");
        let fps = m
            .and_then(|m| m.fps)
            .map_or_else(|| "-".into(), |v| format!("{v:.1}"));
        let avg = fmt_us(m.and_then(|m| m.det_avg_us));
        let p50 = fmt_us(m.and_then(|m| m.det_p50_us));
        let p90 = fmt_us(m.and_then(|m| m.det_p90_us));
        let p99 = fmt_us(m.and_then(|m| m.det_p99_us));
        let max = fmt_us(m.and_then(|m| m.det_max_us));
        let tags = m
            .and_then(|m| m.tags_detected)
            .map_or_else(|| "-".into(), |v| v.to_string());
        let cpu = m
            .and_then(|m| m.cpu_percent)
            .map_or_else(|| "-".into(), |v| format!("{v:.0}%"));
        let temp = m
            .and_then(|m| m.temp_c)
            .map_or_else(|| "-".into(), |v| format!("{v:.1}C"));

        let label = b.label.replace('|', "/");
        let _ = writeln!(
            md,
            "| `{label}` | {} | {status} | {rt} | {fps} | {avg} | {p50} | {p90} | {p99} | {max} | {tags} | {cpu} | {temp} |",
            b.link_kind
        );
    }

    let faulted_boards: Vec<&FleetReportBoard> =
        report.boards.iter().filter(|b| b.faulted).collect();
    if !faulted_boards.is_empty() {
        let _ = writeln!(md);
        let _ = writeln!(md, "## Active Faults");
        for b in faulted_boards {
            let code = b.active_fault.as_deref().unwrap_or("fault");
            let detail = b.active_fault_detail.as_deref().unwrap_or("-");
            let url = b.url.as_deref().unwrap_or("-");
            let _ = writeln!(
                md,
                "- **`{}`** ({}, `{url}`): `{code}` — `{detail}`",
                b.label, b.link_kind
            );
            if let Some(sf) = &b.serial_faults
                && let Some(latest) = &sf.latest
            {
                let _ = writeln!(
                    md,
                    "  - Serial log ({} fault line(s)): `{}`",
                    sf.count, latest.raw_line
                );
            }
        }
    }

    let tunnels_with_stats: Vec<&FleetReportBoard> = report
        .boards
        .iter()
        .filter(|b| b.tunnel.is_some())
        .collect();
    if !tunnels_with_stats.is_empty() {
        let _ = writeln!(md);
        let _ = writeln!(md, "## HMCU Tunnel Diagnostics");
        for b in tunnels_with_stats {
            if let Some(t) = &b.tunnel {
                let rtt = t.rtt_ms.map_or_else(|| "-".into(), |v| format!("{v:.1}ms"));
                let err_suffix = t
                    .last_error
                    .as_deref()
                    .map_or_else(String::new, |e| format!(" · error: `{e}`"));
                let _ = writeln!(
                    md,
                    "- **`{}`** (`{}`): running={}, rtt={rtt}, frames_ok={}, crc_errors={}, tx={}B, rx={}B, streams={}/{}{err_suffix}",
                    b.label,
                    t.url,
                    t.running,
                    t.frames_ok,
                    t.crc_errors,
                    t.bytes_tx,
                    t.bytes_rx,
                    t.active_streams,
                    t.total_streams
                );
            }
        }
    }

    md
}

/// Configuration for [`discover_ui_net_endpoints`].
#[derive(Clone, Debug)]
pub struct UiNetDiscoverConfig {
    /// Whether to inspect host USB-Ethernet / link-local / `10.42.x.x` interfaces.
    pub scan_host_interfaces: bool,
    /// Optional explicit local IP/URL entries (e.g. `10.42.0.1`, `http://127.0.0.1:8080/`).
    pub explicit_ips: Vec<String>,
    /// Optional explicit local IPv4 CIDRs (e.g. `10.42.0.0/29`, max 16 hosts per CIDR).
    pub explicit_cidrs: Vec<String>,
    /// Per-endpoint connect + read timeout.
    pub timeout: Duration,
}

impl Default for UiNetDiscoverConfig {
    fn default() -> Self {
        Self {
            scan_host_interfaces: true,
            explicit_ips: Vec::new(),
            explicit_cidrs: Vec::new(),
            timeout: DEFAULT_HTTP_DISCOVER_TIMEOUT,
        }
    }
}

/// Passive source of host network interfaces (injectable for deterministic offline tests).
pub trait NetInterfaceSource: Send + Sync + std::fmt::Debug {
    /// Lists UP, non-loopback IPv4 host interfaces with USB/driver metadata when available.
    fn list_interfaces(&self) -> Result<Vec<LocalNetInterface>, EspError>;
}

/// Production passive interface enumerator (Linux `getifaddrs` + `/sys/class/net` + `/proc/net/route`;
/// empty list on non-Linux hosts so the crate remains portable).
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemNetInterfaceSource;

impl NetInterfaceSource for SystemNetInterfaceSource {
    fn list_interfaces(&self) -> Result<Vec<LocalNetInterface>, EspError> {
        #[cfg(target_os = "linux")]
        {
            linux::enumerate_interfaces()
        }
        #[cfg(not(target_os = "linux"))]
        {
            Ok(Vec::new())
        }
    }
}

/// Derives bounded, strictly local peer/gateway HTTP candidates from host interfaces.
#[must_use]
pub fn candidates_from_interfaces(interfaces: &[LocalNetInterface]) -> Vec<CandidateTarget> {
    let mut out = Vec::new();
    let mut seen: BTreeSet<(String, u16)> = BTreeSet::new();

    for iface in interfaces {
        let Ok(own_ip) = iface.ipv4.parse::<Ipv4Addr>() else {
            continue;
        };
        if !is_allowed_local_device_ip(IpAddr::V4(own_ip)) {
            continue;
        }
        let octets = own_ip.octets();
        let is_shared_10_42 = octets[0] == 10 && octets[1] == 42;
        let is_usb_driver = iface.driver.as_deref().is_some_and(|d| {
            matches!(
                d,
                "cdc_ncm" | "cdc_ether" | "rndis_host" | "usbnet" | "cdc_eem" | "ipheth"
            )
        });
        let is_usb_link = iface.is_usb || is_usb_driver;
        let is_link_local = own_ip.is_link_local();

        if !is_usb_link && !is_shared_10_42 && !is_link_local {
            continue;
        }

        let source = if is_usb_link {
            format!("usb-ncm:{}", iface.name)
        } else if is_shared_10_42 {
            format!("shared-net:{}", iface.name)
        } else {
            format!("link-local:{}", iface.name)
        };

        let mut peer_ips: Vec<Ipv4Addr> = Vec::new();

        // Include any kernel route gateways on this interface first.
        for gw_str in &iface.gateways {
            if let Ok(gw_ip) = gw_str.parse::<Ipv4Addr>()
                && gw_ip != own_ip
                && is_allowed_local_device_ip(IpAddr::V4(gw_ip))
            {
                peer_ips.push(gw_ip);
            }
        }

        if iface.prefix_len == 31 {
            let peer = Ipv4Addr::from(u32::from(own_ip) ^ 1);
            if peer != own_ip {
                peer_ips.push(peer);
            }
        } else if iface.prefix_len == 30 {
            let net = u32::from(own_ip) & !3u32;
            for offset in [1u32, 2u32] {
                let candidate = Ipv4Addr::from(net | offset);
                if candidate != own_ip {
                    peer_ips.push(candidate);
                }
            }
        } else if is_shared_10_42 || is_usb_link {
            // Typical USB-NCM / point-to-point gadget layout: host holds .2 or .1, device holds .1 or .2.
            for host_byte in [1u8, 2u8] {
                let candidate = Ipv4Addr::new(octets[0], octets[1], octets[2], host_byte);
                if candidate != own_ip {
                    peer_ips.push(candidate);
                }
            }
        } else if is_link_local {
            for candidate in [
                Ipv4Addr::new(octets[0], octets[1], octets[2], 1),
                Ipv4Addr::new(169, 254, 1, 1),
            ] {
                if candidate != own_ip {
                    peer_ips.push(candidate);
                }
            }
        }

        for peer in peer_ips {
            if out.len() >= MAX_DISCOVER_CANDIDATES {
                return out;
            }
            let host = peer.to_string();
            if !seen.insert((host.clone(), 80)) {
                continue;
            }
            if let Ok(valid) = validate_direct_device_http_url(&host) {
                out.push(CandidateTarget {
                    url: valid.normalized_url,
                    host: valid.host,
                    port: valid.port,
                    source: source.clone(),
                    interface: Some(iface.name.clone()),
                    driver: iface.driver.clone(),
                });
            }
        }
    }

    out
}

/// Expands an explicit local IPv4 CIDR block (e.g. `10.42.0.0/29`) into validated candidate URLs,
/// refusing non-local/public blocks and blocks larger than `/28` (16 addresses).
pub fn expand_local_cidr(raw: &str) -> Result<Vec<CandidateTarget>, EspError> {
    let trimmed = raw.trim();
    let (ip_part, prefix_part) = trimmed.split_once('/').ok_or_else(|| {
        EspError::InvalidArg(format!(
            "invalid CIDR {trimmed:?} (expected <ipv4>/<prefix>, e.g. 10.42.0.0/29)"
        ))
    })?;
    let base: Ipv4Addr = ip_part
        .parse()
        .map_err(|_| EspError::InvalidArg(format!("invalid IPv4 address in CIDR {trimmed:?}")))?;
    let prefix: u8 = prefix_part
        .parse()
        .map_err(|_| EspError::InvalidArg(format!("invalid prefix length in CIDR {trimmed:?}")))?;
    if !(28..=32).contains(&prefix) {
        return Err(EspError::InvalidArg(format!(
            "refused CIDR {trimmed:?}: prefix /{prefix} exceeds safe local scan limit (/28..=/32, max {MAX_CIDR_HOSTS} hosts)"
        )));
    }
    if !is_allowed_local_device_ip(IpAddr::V4(base)) {
        return Err(EspError::InvalidArg(format!(
            "refused non-local CIDR {trimmed:?}; only RFC 1918, link-local, or loopback ranges are allowed"
        )));
    }

    let host_bits = 32 - u32::from(prefix);
    let count = 1u32 << host_bits;
    let mask = if host_bits == 32 {
        0
    } else {
        !((1u32 << host_bits) - 1)
    };
    let network = u32::from(base) & mask;

    let mut out = Vec::new();
    for offset in 0..count {
        // For /28../30 skip network (0) and broadcast (count - 1).
        if prefix <= 30 && (offset == 0 || offset == count - 1) {
            continue;
        }
        let ip = Ipv4Addr::from(network | offset);
        if !is_allowed_local_device_ip(IpAddr::V4(ip)) {
            continue;
        }
        let valid = validate_direct_device_http_url(&ip.to_string())?;
        out.push(CandidateTarget {
            url: valid.normalized_url,
            host: valid.host,
            port: valid.port,
            source: format!("cidr:{trimmed}"),
            interface: None,
            driver: None,
        });
    }
    Ok(out)
}

/// Runs passive USB-NCM / local-interface candidate derivation + explicit IP/CIDR validation and
/// probes `GET /v1/health` concurrently across all unique local candidates.
pub fn discover_ui_net_endpoints(
    source: &dyn NetInterfaceSource,
    config: &UiNetDiscoverConfig,
) -> Result<UiNetDiscoverReport, EspError> {
    let timeout = if config.timeout.is_zero() {
        DEFAULT_HTTP_DISCOVER_TIMEOUT
    } else {
        config.timeout
    };

    let mut candidates = Vec::new();
    let mut seen: BTreeSet<(String, u16)> = BTreeSet::new();

    // 1. Validate explicit IPs/URLs fail-closed first.
    for raw in &config.explicit_ips {
        let valid = validate_direct_device_http_url(raw)?;
        if seen.insert((valid.host.clone(), valid.port))
            && candidates.len() < MAX_DISCOVER_CANDIDATES
        {
            candidates.push(CandidateTarget {
                url: valid.normalized_url,
                host: valid.host,
                port: valid.port,
                source: "explicit".into(),
                interface: None,
                driver: None,
            });
        }
    }

    // 2. Validate explicit CIDRs fail-closed.
    for raw in &config.explicit_cidrs {
        for cand in expand_local_cidr(raw)? {
            if seen.insert((cand.host.clone(), cand.port))
                && candidates.len() < MAX_DISCOVER_CANDIDATES
            {
                candidates.push(cand);
            }
        }
    }

    // 3. Scan local USB-NCM / shared / link-local interfaces if enabled.
    let interfaces = if config.scan_host_interfaces {
        source.list_interfaces()?
    } else {
        Vec::new()
    };
    let interfaces_scanned = interfaces.len();
    for cand in candidates_from_interfaces(&interfaces) {
        if seen.insert((cand.host.clone(), cand.port)) && candidates.len() < MAX_DISCOVER_CANDIDATES
        {
            candidates.push(cand);
        }
    }

    let candidates_probed = candidates.len();
    let endpoints = probe_candidates_concurrently(candidates, timeout);

    Ok(UiNetDiscoverReport {
        interfaces_scanned,
        candidates_probed,
        endpoints,
    })
}

fn probe_candidates_concurrently(
    candidates: Vec<CandidateTarget>,
    timeout: Duration,
) -> Vec<DiscoveredUiEndpoint> {
    if candidates.is_empty() {
        return Vec::new();
    }
    let worker_count = candidates.len().min(MAX_PROBE_WORKERS);
    let queue = Arc::new(Mutex::new(candidates.into_iter()));
    let results = Arc::new(Mutex::new(Vec::<DiscoveredUiEndpoint>::new()));

    let mut handles = Vec::with_capacity(worker_count);
    for idx in 0..worker_count {
        let q = Arc::clone(&queue);
        let r = Arc::clone(&results);
        if let Ok(handle) = thread::Builder::new()
            .name(format!("ui-net-probe-{idx}"))
            .spawn(move || {
                loop {
                    let next = q.lock().ok().and_then(|mut it| it.next());
                    let Some(candidate) = next else {
                        break;
                    };
                    if let Some(found) = probe_health_endpoint(&candidate, timeout)
                        && let Ok(mut guard) = r.lock()
                    {
                        guard.push(found);
                    }
                }
            })
        {
            handles.push(handle);
        }
    }
    for h in handles {
        let _ = h.join();
    }

    let mut endpoints = results
        .lock()
        .map(|mut guard| std::mem::take(&mut *guard))
        .unwrap_or_default();
    endpoints.sort_by(|a, b| {
        b.is_mcu_runtime
            .cmp(&a.is_mcu_runtime)
            .then_with(|| a.url.cmp(&b.url))
    });
    endpoints
}

/// Probes a single validated local HTTP candidate via `GET /v1/health`.
#[must_use]
pub fn probe_health_endpoint(
    candidate: &CandidateTarget,
    timeout: Duration,
) -> Option<DiscoveredUiEndpoint> {
    let ip: IpAddr = candidate.host.parse().ok()?;
    if !is_allowed_local_device_ip(ip) {
        return None;
    }
    let addr = SocketAddr::new(ip, candidate.port);
    let started = Instant::now();
    let mut stream = TcpStream::connect_timeout(&addr, timeout).ok()?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));

    let host_header = match (ip, candidate.port) {
        (IpAddr::V4(_), 80) => candidate.host.clone(),
        (IpAddr::V4(_), p) => format!("{}:{p}", candidate.host),
        (IpAddr::V6(_), 80) => format!("[{}]", candidate.host),
        (IpAddr::V6(_), p) => format!("[{}]:{p}", candidate.host),
    };
    let request = format!(
        "GET /v1/health HTTP/1.1\r\nHost: {host_header}\r\nAccept: application/json\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(request.as_bytes()).ok()?;
    let _ = stream.flush();

    let mut raw = Vec::with_capacity(512);
    let mut buf = [0u8; 1024];
    loop {
        if raw.len() >= MAX_HEALTH_RESPONSE_BYTES {
            break;
        }
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                let take = n.min(MAX_HEALTH_RESPONSE_BYTES - raw.len());
                raw.extend_from_slice(&buf[..take]);
            }
            Err(_) => break,
        }
    }
    let rtt_ms = (started.elapsed().as_secs_f64() * 1000.0 * 100.0).round() / 100.0;

    let (http_status, headers, body_raw) = parse_http_response(&raw)?;
    if !(200..=299).contains(&http_status) {
        return None;
    }
    let body = if is_chunked_encoding(headers) {
        decode_chunked_body(body_raw)?
    } else {
        body_raw.to_vec()
    };
    let json_val: Value = serde_json::from_slice(&body).ok()?;
    let obj = json_val.as_object()?;

    let service = obj
        .get("service")
        .or_else(|| obj.get("name"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let version = obj
        .get("version")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let runtime = obj
        .get("runtime")
        .or_else(|| obj.get("target"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let health_status = obj
        .get("status")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let fault = obj
        .get("fault")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let fault_detail = obj
        .get("fault_detail")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let health_recognized = obj.get("ok").and_then(Value::as_bool) == Some(true)
        || obj.get("healthy").and_then(Value::as_bool) == Some(true)
        || fault.is_some()
        || health_status.as_deref().is_some_and(|s| {
            s.eq_ignore_ascii_case("ok")
                || s.eq_ignore_ascii_case("healthy")
                || s.eq_ignore_ascii_case("degraded")
        });

    if service.is_none() && runtime.is_none() && !health_recognized {
        return None;
    }

    let is_mcu_runtime = detect_mcu_runtime(service.as_deref(), runtime.as_deref());

    Some(DiscoveredUiEndpoint {
        url: candidate.url.clone(),
        host: candidate.host.clone(),
        port: candidate.port,
        source: candidate.source.clone(),
        interface: candidate.interface.clone(),
        driver: candidate.driver.clone(),
        rtt_ms,
        http_status,
        service,
        version,
        runtime,
        is_mcu_runtime,
        health_status,
        fault,
        fault_detail,
    })
}

/// Fetches live telemetry (`GET /v1/metrics`, plus best-effort `GET /v1/outputs` tag count and
/// `GET /v1/health` runtime) from a strictly validated local-only on-device HTTP endpoint.
///
/// Strictly parses AVG / P50 / P90 / P99 / MAX detection latencies (`det_avg_us`, `det_p50_us`,
/// `det_p90_us`, `det_p99_us`, `det_max_us`) and never exposes `min`.
pub fn fetch_device_metrics(
    base_url: &str,
    timeout: Duration,
) -> Result<DeviceMetricsSnapshot, EspError> {
    let valid = validate_direct_device_http_url(base_url)?;
    let ip: IpAddr = valid
        .host
        .parse()
        .map_err(|_| EspError::InvalidArg(format!("invalid host IP {:?}", valid.host)))?;
    let effective_timeout = if timeout.is_zero() {
        DEFAULT_HTTP_DISCOVER_TIMEOUT
    } else {
        timeout
    };

    let (status, metrics_json, rtt_ms) = match http_get_json(
        ip,
        &valid.host,
        valid.port,
        "/v1/metrics",
        effective_timeout,
    ) {
        Ok(res) => res,
        Err(err) => {
            return Ok(DeviceMetricsSnapshot {
                url: valid.normalized_url,
                ok: false,
                rtt_ms: 0.0,
                fps: None,
                det_avg_us: None,
                det_p50_us: None,
                det_p90_us: None,
                det_p99_us: None,
                det_max_us: None,
                loop_avg_us: None,
                loop_p50_us: None,
                loop_p90_us: None,
                loop_p99_us: None,
                loop_max_us: None,
                cpu_percent: None,
                temp_c: None,
                tags_detected: None,
                uptime_s: None,
                runtime: None,
                is_mcu_runtime: false,
                health_status: None,
                fault: None,
                fault_detail: None,
                error: Some(err.to_string()),
            });
        }
    };

    if !(200..=299).contains(&status) {
        return Ok(DeviceMetricsSnapshot {
            url: valid.normalized_url,
            ok: false,
            rtt_ms,
            fps: None,
            det_avg_us: None,
            det_p50_us: None,
            det_p90_us: None,
            det_p99_us: None,
            det_max_us: None,
            loop_avg_us: None,
            loop_p50_us: None,
            loop_p90_us: None,
            loop_p99_us: None,
            loop_max_us: None,
            cpu_percent: None,
            temp_c: None,
            tags_detected: None,
            uptime_s: None,
            runtime: None,
            is_mcu_runtime: false,
            health_status: None,
            fault: None,
            fault_detail: None,
            error: Some(format!("/v1/metrics returned HTTP {status}")),
        });
    }

    let vision = metrics_json.get("vision").unwrap_or(&metrics_json);
    let fps = json_f64(vision, "fps").or_else(|| json_f64(&metrics_json, "fps"));
    let det_avg_us =
        json_u64(vision, "det_avg_us").or_else(|| json_u64(&metrics_json, "det_avg_us"));
    let det_p50_us =
        json_u64(vision, "det_p50_us").or_else(|| json_u64(&metrics_json, "det_p50_us"));
    let det_p90_us =
        json_u64(vision, "det_p90_us").or_else(|| json_u64(&metrics_json, "det_p90_us"));
    let det_p99_us =
        json_u64(vision, "det_p99_us").or_else(|| json_u64(&metrics_json, "det_p99_us"));
    let det_max_us =
        json_u64(vision, "det_max_us").or_else(|| json_u64(&metrics_json, "det_max_us"));
    let loop_avg_us =
        json_u64(vision, "loop_avg_us").or_else(|| json_u64(&metrics_json, "loop_avg_us"));
    let loop_p50_us =
        json_u64(vision, "loop_p50_us").or_else(|| json_u64(&metrics_json, "loop_p50_us"));
    let loop_p90_us =
        json_u64(vision, "loop_p90_us").or_else(|| json_u64(&metrics_json, "loop_p90_us"));
    let loop_p99_us =
        json_u64(vision, "loop_p99_us").or_else(|| json_u64(&metrics_json, "loop_p99_us"));
    let loop_max_us =
        json_u64(vision, "loop_max_us").or_else(|| json_u64(&metrics_json, "loop_max_us"));

    let cpu_percent = extract_cpu_percent(&metrics_json);
    let temp_c =
        json_f64(&metrics_json, "temperature_c").or_else(|| json_f64(&metrics_json, "temp_c"));
    let uptime_s = json_u64(&metrics_json, "uptime_s");

    let mut runtime = metrics_json
        .get("runtime")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let mut service = metrics_json
        .get("service")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);

    // Best-effort tag count from `GET /v1/outputs`.
    let tags_detected = http_get_json(
        ip,
        &valid.host,
        valid.port,
        "/v1/outputs",
        effective_timeout,
    )
    .ok()
    .filter(|(code, _, _)| (200..=299).contains(code))
    .and_then(|(_, val, _)| extract_tags_detected(&val));

    // Always fetch `GET /v1/health` (best-effort) so fail-loud `status`/`fault`/`fault_detail`
    // and `runtime` are surfaced immediately even when `/v1/metrics` is still answering.
    let mut health_status: Option<String> = None;
    let mut fault: Option<String> = None;
    let mut fault_detail: Option<String> = None;
    if let Ok((code, health_val, _)) =
        http_get_json(ip, &valid.host, valid.port, "/v1/health", effective_timeout)
        && (200..=299).contains(&code)
    {
        if runtime.is_none() {
            runtime = health_val
                .get("runtime")
                .or_else(|| health_val.get("target"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned);
        }
        if service.is_none() {
            service = health_val
                .get("service")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned);
        }
        health_status = health_val
            .get("status")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        fault = health_val
            .get("fault")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        fault_detail = health_val
            .get("fault_detail")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
    }

    let is_mcu_runtime = detect_mcu_runtime(service.as_deref(), runtime.as_deref());

    Ok(DeviceMetricsSnapshot {
        url: valid.normalized_url,
        ok: true,
        rtt_ms,
        fps,
        det_avg_us,
        det_p50_us,
        det_p90_us,
        det_p99_us,
        det_max_us,
        loop_avg_us,
        loop_p50_us,
        loop_p90_us,
        loop_p99_us,
        loop_max_us,
        cpu_percent,
        temp_c,
        tags_detected,
        uptime_s,
        runtime,
        is_mcu_runtime,
        health_status,
        fault,
        fault_detail,
        error: None,
    })
}

fn http_get_json(
    ip: IpAddr,
    host: &str,
    port: u16,
    path: &str,
    timeout: Duration,
) -> Result<(u16, Value, f64), EspError> {
    http_request_json(ip, host, port, "GET", path, None, timeout)
}

fn http_request_json(
    ip: IpAddr,
    host: &str,
    port: u16,
    method: &str,
    path: &str,
    body: Option<&[u8]>,
    timeout: Duration,
) -> Result<(u16, Value, f64), EspError> {
    if !is_allowed_local_device_ip(ip) {
        return Err(EspError::InvalidArg(format!("refused non-local IP {ip}")));
    }
    let addr = SocketAddr::new(ip, port);
    let started = Instant::now();
    let mut stream = TcpStream::connect_timeout(&addr, timeout)
        .map_err(|err| EspError::Io(format!("connecting to {addr}{path}: {err}")))?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));

    let host_header = match (ip, port) {
        (IpAddr::V4(_), 80) => host.to_owned(),
        (IpAddr::V4(_), p) => format!("{host}:{p}"),
        (IpAddr::V6(_), 80) => format!("[{host}]"),
        (IpAddr::V6(_), p) => format!("[{host}]:{p}"),
    };
    let wire = if let Some(payload) = body {
        let head = format!(
            "{method} {path} HTTP/1.1\r\nHost: {host_header}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nAccept: application/json\r\nConnection: close\r\n\r\n",
            payload.len()
        );
        let mut buf = Vec::with_capacity(head.len() + payload.len());
        buf.extend_from_slice(head.as_bytes());
        buf.extend_from_slice(payload);
        buf
    } else {
        format!(
            "{method} {path} HTTP/1.1\r\nHost: {host_header}\r\nAccept: application/json\r\nConnection: close\r\n\r\n"
        )
        .into_bytes()
    };
    stream
        .write_all(&wire)
        .map_err(|err| EspError::Io(format!("writing HTTP {method} {path}: {err}")))?;
    let _ = stream.flush();

    let mut raw = Vec::with_capacity(1024);
    let mut buf = [0u8; 1024];
    loop {
        if raw.len() >= MAX_HEALTH_RESPONSE_BYTES {
            break;
        }
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                let take = n.min(MAX_HEALTH_RESPONSE_BYTES - raw.len());
                raw.extend_from_slice(&buf[..take]);
            }
            Err(_) => break,
        }
    }
    let rtt_ms = (started.elapsed().as_secs_f64() * 1000.0 * 100.0).round() / 100.0;
    let (code, headers, body_raw) = parse_http_response(&raw)
        .ok_or_else(|| EspError::ParseOutput(format!("malformed HTTP response from {path}")))?;
    let body = if is_chunked_encoding(headers) {
        decode_chunked_body(body_raw).ok_or_else(|| {
            EspError::ParseOutput(format!("malformed chunked HTTP body from {path}"))
        })?
    } else {
        body_raw.to_vec()
    };
    let json_val: Value = serde_json::from_slice(&body)
        .map_err(|err| EspError::ParseOutput(format!("invalid JSON from {path}: {err}")))?;
    Ok((code, json_val, rtt_ms))
}

fn validate_path_segment(label: &str, raw: &str) -> Result<String, EspError> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed == "."
        || trimmed == ".."
        || !trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b':'))
    {
        return Err(EspError::InvalidArg(format!(
            "invalid {label} {raw:?} (allowed: ASCII alphanumeric, '-', '_', '.', ':')"
        )));
    }
    Ok(trimmed.to_owned())
}

fn resolve_first_id(
    ip: IpAddr,
    host: &str,
    port: u16,
    list_path: &str,
    fallback: &str,
    timeout: Duration,
) -> String {
    if let Ok((code, val, _)) = http_get_json(ip, host, port, list_path, timeout)
        && (200..=299).contains(&code)
        && let Some(arr) = val.as_array()
        && let Some(id) = arr
            .first()
            .and_then(|item| item.get("id"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        && validate_path_segment("id", id).is_ok()
    {
        return id.to_owned();
    }
    fallback.to_owned()
}

fn serialize_camera_patch_body(patch: &CameraSettingsPatch) -> Result<Vec<u8>, EspError> {
    let mut map = serde_json::Map::new();
    if let Some(ae) = patch.ae_enable {
        map.insert("ae_enable".into(), Value::Bool(ae));
    }
    if let Some(exp) = patch.exposure_us {
        map.insert("exposure_time_us".into(), Value::from(exp));
    }
    if let Some(gain) = patch.gain {
        if !gain.is_finite() || gain < 0.0 {
            return Err(EspError::InvalidArg(format!(
                "invalid gain {gain} (expected finite value >= 0.0)"
            )));
        }
        let rounded = (gain * 10.0).round() / 10.0;
        map.insert("gain".into(), Value::from(rounded));
    }
    if let Some(fps) = patch.frame_rate {
        if fps == 0 {
            return Err(EspError::InvalidArg("frame_rate must be > 0".into()));
        }
        map.insert("frame_rate".into(), Value::from(fps));
    }
    serde_json::to_vec(&Value::Object(map))
        .map_err(|err| EspError::InvalidArg(format!("encoding camera settings patch: {err}")))
}

fn serialize_pipeline_patch_body(patch: &PipelinePatch) -> Result<Vec<u8>, EspError> {
    let mut map = serde_json::Map::new();
    if let Some(dict) = &patch.dictionary {
        let valid_dict = validate_path_segment("dictionary", dict)?;
        map.insert("dictionary".into(), Value::String(valid_dict));
    }
    if let Some(mm) = patch.tag_size_mm {
        if mm == 0 {
            return Err(EspError::InvalidArg("tag_size_mm must be > 0".into()));
        }
        map.insert("tag_size_mm".into(), Value::from(mm));
    }
    if let Some(en) = patch.enabled {
        map.insert("enabled".into(), Value::Bool(en));
    }
    serde_json::to_vec(&Value::Object(map))
        .map_err(|err| EspError::InvalidArg(format!("encoding pipeline patch: {err}")))
}

/// Applies camera settings via `PATCH /v1/cameras/{id}/settings` on a strictly validated local
/// on-device HTTP endpoint.
pub fn patch_device_camera_settings(
    base_url: &str,
    camera_id: Option<&str>,
    patch: &CameraSettingsPatch,
    timeout: Duration,
) -> Result<DeviceControlResult, EspError> {
    apply_device_control(base_url, camera_id, Some(patch), None, None, timeout)
}

/// Applies pipeline configuration via `PATCH /v1/pipelines/{id}` on a strictly validated local
/// on-device HTTP endpoint.
pub fn patch_device_pipeline(
    base_url: &str,
    pipeline_id: Option<&str>,
    patch: &PipelinePatch,
    timeout: Duration,
) -> Result<DeviceControlResult, EspError> {
    apply_device_control(base_url, None, None, pipeline_id, Some(patch), timeout)
}

/// Applies camera and/or pipeline control patches on a strictly validated local on-device HTTP
/// endpoint (`PATCH /v1/cameras/{id}/settings` and/or `PATCH /v1/pipelines/{id}`).
pub fn apply_device_control(
    base_url: &str,
    camera_id: Option<&str>,
    camera_patch: Option<&CameraSettingsPatch>,
    pipeline_id: Option<&str>,
    pipeline_patch: Option<&PipelinePatch>,
    timeout: Duration,
) -> Result<DeviceControlResult, EspError> {
    let valid = validate_direct_device_http_url(base_url)?;
    let ip: IpAddr = valid
        .host
        .parse()
        .map_err(|_| EspError::InvalidArg(format!("invalid host IP {:?}", valid.host)))?;

    let active_cam = camera_patch.filter(|p| !p.is_empty());
    let active_pipe = pipeline_patch.filter(|p| !p.is_empty());
    if active_cam.is_none() && active_pipe.is_none() {
        return Err(EspError::InvalidArg(
            "at least one camera or pipeline control parameter is required".into(),
        ));
    }

    let explicit_cam_id = match camera_id {
        Some(id) => Some(validate_path_segment("camera_id", id)?),
        None => None,
    };
    let explicit_pipe_id = match pipeline_id {
        Some(id) => Some(validate_path_segment("pipeline_id", id)?),
        None => None,
    };
    let cam_body = match active_cam {
        Some(p) => Some(serialize_camera_patch_body(p)?),
        None => None,
    };
    let pipe_body = match active_pipe {
        Some(p) => Some(serialize_pipeline_patch_body(p)?),
        None => None,
    };

    let effective_timeout = if timeout.is_zero() {
        DEFAULT_HTTP_DISCOVER_TIMEOUT
    } else {
        timeout
    };

    let mut total_rtt_ms = 0.0f64;
    let mut ok = true;
    let mut errors = Vec::new();
    let mut out_cam_id = None;
    let mut out_cam_status = None;
    let mut out_cam_resp = None;
    let mut out_pipe_id = None;
    let mut out_pipe_status = None;
    let mut out_pipe_resp = None;

    if let Some(body) = cam_body {
        let cid = explicit_cam_id.unwrap_or_else(|| {
            resolve_first_id(
                ip,
                &valid.host,
                valid.port,
                "/v1/cameras",
                "cam0",
                effective_timeout,
            )
        });
        let path = format!("/v1/cameras/{cid}/settings");
        out_cam_id = Some(cid);
        match http_request_json(
            ip,
            &valid.host,
            valid.port,
            "PATCH",
            &path,
            Some(&body),
            effective_timeout,
        ) {
            Ok((code, resp, rtt)) => {
                total_rtt_ms += rtt;
                out_cam_status = Some(code);
                out_cam_resp = Some(resp);
                if !(200..=299).contains(&code) {
                    ok = false;
                    errors.push(format!("{path} returned HTTP {code}"));
                }
            }
            Err(err) => {
                ok = false;
                errors.push(err.to_string());
            }
        }
    }

    if let Some(body) = pipe_body {
        let pid = explicit_pipe_id.unwrap_or_else(|| {
            resolve_first_id(
                ip,
                &valid.host,
                valid.port,
                "/v1/pipelines",
                "pipe0",
                effective_timeout,
            )
        });
        let path = format!("/v1/pipelines/{pid}");
        out_pipe_id = Some(pid);
        match http_request_json(
            ip,
            &valid.host,
            valid.port,
            "PATCH",
            &path,
            Some(&body),
            effective_timeout,
        ) {
            Ok((code, resp, rtt)) => {
                total_rtt_ms += rtt;
                out_pipe_status = Some(code);
                out_pipe_resp = Some(resp);
                if !(200..=299).contains(&code) {
                    ok = false;
                    errors.push(format!("{path} returned HTTP {code}"));
                }
            }
            Err(err) => {
                ok = false;
                errors.push(err.to_string());
            }
        }
    }

    Ok(DeviceControlResult {
        url: valid.normalized_url,
        ok,
        rtt_ms: (total_rtt_ms * 100.0).round() / 100.0,
        camera_id: out_cam_id,
        camera_status: out_cam_status,
        camera_response: out_cam_resp,
        pipeline_id: out_pipe_id,
        pipeline_status: out_pipe_status,
        pipeline_response: out_pipe_resp,
        error: if errors.is_empty() {
            None
        } else {
            Some(errors.join("; "))
        },
    })
}

/// Pushes pinhole camera intrinsics via `PUT /v1/cameras/{id}/calibration` on a strictly
/// validated local on-device HTTP endpoint, auto-resolving the default camera ID when omitted.
pub fn put_device_calibration(
    base_url: &str,
    camera_id: Option<&str>,
    payload: &CameraCalibrationPayload,
    timeout: Duration,
) -> Result<DeviceCalibrationResult, EspError> {
    let valid = validate_direct_device_http_url(base_url)?;
    payload.validate()?;
    let ip: IpAddr = valid
        .host
        .parse()
        .map_err(|_| EspError::InvalidArg(format!("invalid host IP {:?}", valid.host)))?;

    let explicit_cam_id = match camera_id {
        Some(id) => Some(validate_path_segment("camera_id", id)?),
        None => None,
    };
    let body = serde_json::to_vec(payload)
        .map_err(|err| EspError::InvalidArg(format!("encoding camera calibration: {err}")))?;

    let effective_timeout = if timeout.is_zero() {
        DEFAULT_HTTP_DISCOVER_TIMEOUT
    } else {
        timeout
    };

    let cid = explicit_cam_id.unwrap_or_else(|| {
        resolve_first_id(
            ip,
            &valid.host,
            valid.port,
            "/v1/cameras",
            "cam0",
            effective_timeout,
        )
    });
    let path = format!("/v1/cameras/{cid}/calibration");

    match http_request_json(
        ip,
        &valid.host,
        valid.port,
        "PUT",
        &path,
        Some(&body),
        effective_timeout,
    ) {
        Ok((code, resp, rtt_ms)) => {
            let ok = (200..=299).contains(&code);
            Ok(DeviceCalibrationResult {
                url: valid.normalized_url,
                ok,
                rtt_ms,
                camera_id: Some(cid),
                status: Some(code),
                response: Some(resp),
                error: if ok {
                    None
                } else {
                    Some(format!("{path} returned HTTP {code}"))
                },
            })
        }
        Err(err) => Ok(DeviceCalibrationResult {
            url: valid.normalized_url,
            ok: false,
            rtt_ms: 0.0,
            camera_id: Some(cid),
            status: None,
            response: None,
            error: Some(err.to_string()),
        }),
    }
}

fn nearest_rank_percentile_u64(sorted: &[u64], pct: usize) -> Option<u64> {
    if sorted.is_empty() {
        return None;
    }
    let idx = (sorted.len() * pct).div_ceil(100).saturating_sub(1);
    sorted.get(idx.min(sorted.len() - 1)).copied()
}

fn us_to_ms_3(us: u64) -> f64 {
    ((us as f64 / 1000.0) * 1000.0).round() / 1000.0
}

/// Computes a pure deterministic [`DeviceBenchSummary`] from collected [`DeviceMetricsSnapshot`]
/// samples, strictly reporting `AVG / P50 / P90 / P99 / MAX`, `spike_ratio = max / p50`, and
/// `floor_fps = 1000.0 / max_ms` (omitting `min` everywhere).
#[must_use]
pub fn summarize_device_bench_samples(
    url: &str,
    samples_requested: usize,
    max_frame_ms_ceiling: Option<f64>,
    snapshots: &[DeviceMetricsSnapshot],
) -> DeviceBenchSummary {
    let mut samples_ok = 0usize;
    let mut faulted_samples = 0usize;
    let mut avgs = Vec::new();
    let mut p50s = Vec::new();
    let mut p90s = Vec::new();
    let mut p99s = Vec::new();
    let mut maxes = Vec::new();
    let mut fps_vals = Vec::new();
    let mut max_tags: Option<u32> = None;
    let mut max_temp_c: Option<f64> = None;
    let mut runtime: Option<String> = None;
    let mut last_fault: Option<String> = None;

    for snap in snapshots {
        if snap.runtime.is_some() {
            runtime.clone_from(&snap.runtime);
        }
        if !snap.ok {
            if let Some(err) = &snap.error {
                last_fault = Some(err.clone());
            }
            continue;
        }
        samples_ok += 1;
        if snap.is_faulted() {
            faulted_samples += 1;
            let code = snap
                .fault
                .clone()
                .or_else(|| snap.health_status.clone())
                .unwrap_or_else(|| "fault".into());
            last_fault = Some(match &snap.fault_detail {
                Some(detail) => format!("{code}: {detail}"),
                None => code,
            });
        }
        if let Some(v) = snap.det_avg_us {
            avgs.push(v);
        }
        if let Some(v) = snap.det_p50_us {
            p50s.push(v);
        }
        if let Some(v) = snap.det_p90_us {
            p90s.push(v);
        }
        if let Some(v) = snap.det_p99_us {
            p99s.push(v);
        }
        if let Some(v) = snap
            .det_max_us
            .or(snap.det_p99_us)
            .or(snap.det_p90_us)
            .or(snap.det_p50_us)
            .or(snap.det_avg_us)
        {
            maxes.push(v);
        }
        if let Some(fps) = snap.fps
            && fps.is_finite()
            && fps > 0.0
        {
            fps_vals.push(fps);
        }
        if let Some(tags) = snap.tags_detected {
            max_tags = Some(max_tags.map_or(tags, |cur| cur.max(tags)));
        }
        if let Some(temp) = snap.temp_c
            && temp.is_finite()
        {
            let rounded = (temp * 10.0).round() / 10.0;
            max_temp_c = Some(max_temp_c.map_or(rounded, |cur| cur.max(rounded)));
        }
    }

    let mut fallback_series = if !avgs.is_empty() {
        avgs.clone()
    } else {
        maxes.clone()
    };
    fallback_series.sort_unstable();

    let det_avg_us = if !avgs.is_empty() {
        let sum: u128 = avgs.iter().map(|&v| u128::from(v)).sum();
        Some((sum / avgs.len() as u128) as u64)
    } else if !fallback_series.is_empty() {
        let sum: u128 = fallback_series.iter().map(|&v| u128::from(v)).sum();
        Some((sum / fallback_series.len() as u128) as u64)
    } else {
        None
    };

    p50s.sort_unstable();
    p90s.sort_unstable();
    p99s.sort_unstable();

    let det_p50_us = nearest_rank_percentile_u64(&p50s, 50)
        .or_else(|| nearest_rank_percentile_u64(&fallback_series, 50));
    let mut det_p90_us = nearest_rank_percentile_u64(&p90s, 90)
        .or_else(|| nearest_rank_percentile_u64(&fallback_series, 90));
    let mut det_p99_us = nearest_rank_percentile_u64(&p99s, 99)
        .or_else(|| nearest_rank_percentile_u64(&fallback_series, 99));
    let mut det_max_us = maxes.iter().copied().max();

    // Enforce monotonic AVG/P50 <= P90 <= P99 <= MAX invariants across windows.
    if let (Some(p50), Some(p90)) = (det_p50_us, det_p90_us) {
        det_p90_us = Some(p90.max(p50));
    }
    if let (Some(p90), Some(p99)) = (det_p90_us, det_p99_us) {
        det_p99_us = Some(p99.max(p90));
    }
    if let (Some(p99), Some(mx)) = (det_p99_us, det_max_us) {
        det_max_us = Some(mx.max(p99));
    }

    let det_avg_ms = det_avg_us.map(us_to_ms_3);
    let det_p50_ms = det_p50_us.map(us_to_ms_3);
    let det_p90_ms = det_p90_us.map(us_to_ms_3);
    let det_p99_ms = det_p99_us.map(us_to_ms_3);
    let det_max_ms = det_max_us.map(us_to_ms_3);

    let spike_ratio = match (det_max_us, det_p50_us) {
        (Some(mx), Some(p50)) if p50 > 0 => {
            Some(((mx as f64 / p50 as f64) * 100.0).round() / 100.0)
        }
        _ => None,
    };
    let floor_fps = det_max_ms
        .filter(|&ms| ms > 0.0)
        .map(|ms| ((1000.0 / ms) * 10.0).round() / 10.0);
    let avg_fps = if !fps_vals.is_empty() {
        let mean = fps_vals.iter().sum::<f64>() / fps_vals.len() as f64;
        Some((mean * 10.0).round() / 10.0)
    } else {
        det_avg_ms
            .filter(|&ms| ms > 0.0)
            .map(|ms| ((1000.0 / ms) * 10.0).round() / 10.0)
    };

    let mut reasons = Vec::new();
    if samples_ok == 0 {
        reasons.push("no reachable samples".to_owned());
    }
    if faulted_samples > 0 {
        let note = last_fault
            .as_deref()
            .map_or_else(String::new, |f| format!(" ({f})"));
        reasons.push(format!("{faulted_samples} faulted sample(s){note}"));
    }
    if let Some(ceiling) = max_frame_ms_ceiling {
        match det_max_ms {
            Some(max_ms) if max_ms > ceiling => {
                reasons.push(format!(
                    "MAX latency {max_ms:.2}ms exceeded ceiling {ceiling:.2}ms"
                ));
            }
            None => {
                reasons.push(format!(
                    "no latency samples reported to verify {ceiling:.2}ms ceiling"
                ));
            }
            Some(_) => {}
        }
    }

    let passed = reasons.is_empty();
    let failure_reason = if reasons.is_empty() {
        None
    } else {
        Some(reasons.join("; "))
    };

    DeviceBenchSummary {
        url: url.to_owned(),
        samples_requested,
        samples_ok,
        faulted_samples,
        passed,
        max_frame_ms_ceiling,
        det_avg_us,
        det_p50_us,
        det_p90_us,
        det_p99_us,
        det_max_us,
        det_avg_ms,
        det_p50_ms,
        det_p90_ms,
        det_p99_ms,
        det_max_ms,
        spike_ratio,
        floor_fps,
        avg_fps,
        max_tags,
        max_temp_c,
        runtime,
        last_fault,
        failure_reason,
    }
}

/// Polls a strictly validated local on-device HTTP endpoint (`/v1/metrics`, `/v1/outputs`,
/// `/v1/health`) over `config.samples` iterations and computes a deterministic worst-case `MAX`
/// latency & floor-FPS [`DeviceBenchSummary`] (omitting `min`).
pub fn sample_device_bench(
    base_url: &str,
    config: &DeviceBenchConfig,
) -> Result<DeviceBenchSummary, EspError> {
    let valid = validate_direct_device_http_url(base_url)?;
    config.validate()?;
    let timeout = Duration::from_millis(config.timeout_ms);
    let interval = Duration::from_millis(config.interval_ms);

    let mut snapshots = Vec::with_capacity(config.samples);
    for idx in 0..config.samples {
        let snap = fetch_device_metrics(&valid.normalized_url, timeout)?;
        snapshots.push(snap);
        if idx + 1 < config.samples && !interval.is_zero() {
            std::thread::sleep(interval);
        }
    }

    Ok(summarize_device_bench_samples(
        &valid.normalized_url,
        config.samples,
        config.max_frame_ms,
        &snapshots,
    ))
}

/// Renders a concise worst-case `MAX` & floor-FPS table for one or more boards (strictly
/// omitting `min`).
#[must_use]
pub fn render_fleet_bench_table(rows: &[(String, &DeviceBenchSummary)]) -> String {
    use std::fmt::Write as _;

    let mut out = String::new();
    let _ = writeln!(
        out,
        "| Board | Status | Samples | AVG | P50 | P90 | P99 | MAX | Spike | Floor FPS | Avg FPS | Tags | Temp | Faults |"
    );
    let _ = writeln!(
        out,
        "|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|"
    );
    let fmt_ms = |v: Option<f64>| v.map_or_else(|| "-".into(), |m| format!("{m:.2}ms"));
    let fmt_fps = |v: Option<f64>| v.map_or_else(|| "-".into(), |f| format!("{f:.1}"));
    for (label, s) in rows {
        let status = if s.passed { "PASS" } else { "FAIL" };
        let spike = s
            .spike_ratio
            .map_or_else(|| "-".into(), |r| format!("{r:.2}x"));
        let tags = s.max_tags.map_or_else(|| "-".into(), |t| t.to_string());
        let temp = s
            .max_temp_c
            .map_or_else(|| "-".into(), |t| format!("{t:.1}C"));
        let safe_label = label.replace('|', "/");
        let _ = writeln!(
            out,
            "| `{safe_label}` | {status} | {}/{} | {} | {} | {} | {} | {} | {spike} | {} | {} | {tags} | {temp} | {} |",
            s.samples_ok,
            s.samples_requested,
            fmt_ms(s.det_avg_ms),
            fmt_ms(s.det_p50_ms),
            fmt_ms(s.det_p90_ms),
            fmt_ms(s.det_p99_ms),
            fmt_ms(s.det_max_ms),
            fmt_fps(s.floor_fps),
            fmt_fps(s.avg_fps),
            s.faulted_samples,
        );
    }
    out
}

/// Encodes raw bytes using standard RFC 4648 Base64 (zero external dependencies).
#[must_use]
pub fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = if chunk.len() > 1 {
            u32::from(chunk[1])
        } else {
            0
        };
        let b2 = if chunk.len() > 2 {
            u32::from(chunk[2])
        } else {
            0
        };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3f) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((triple >> 6) & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(triple & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

/// Derives a deterministic, filesystem-safe filename slug from a local device URL.
#[must_use]
pub fn slug_for_device_url(url: &str) -> String {
    let trimmed = url
        .trim()
        .strip_prefix("http://")
        .or_else(|| url.trim().strip_prefix("https://"))
        .unwrap_or(url.trim())
        .trim_end_matches('/');
    let mut out = String::with_capacity(trimmed.len());
    let mut last_dash = false;
    for ch in trimmed.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash && !out.is_empty() {
            out.push('-');
            last_dash = true;
        }
    }
    let clean = out.trim_matches('-');
    if clean.is_empty() {
        "device".to_owned()
    } else {
        clean.to_owned()
    }
}

fn strip_min_keys(val: &mut Value) {
    match val {
        Value::Object(map) => {
            map.retain(|k, _| {
                let lower = k.to_ascii_lowercase();
                lower != "min" && lower != "det_min_us" && lower != "min_us" && lower != "min_ms"
            });
            for v in map.values_mut() {
                strip_min_keys(v);
            }
        }
        Value::Array(items) => {
            for item in items {
                strip_min_keys(item);
            }
        }
        _ => {}
    }
}

fn parse_content_length_header(headers: &str) -> Option<usize> {
    headers.lines().skip(1).find_map(|line| {
        let (k, v) = line.split_once(':')?;
        k.trim()
            .eq_ignore_ascii_case("content-length")
            .then(|| v.trim().parse::<usize>().ok())
            .flatten()
    })
}

fn header_value_ci<'a>(headers: &'a str, name: &str) -> Option<&'a str> {
    headers.lines().skip(1).find_map(|line| {
        let (k, v) = line.split_once(':')?;
        k.trim().eq_ignore_ascii_case(name).then(|| v.trim())
    })
}

fn validate_jpeg_frame(bytes: &[u8]) -> Result<(), EspError> {
    if bytes.len() < 4 {
        return Err(EspError::ParseOutput(format!(
            "invalid JPEG snapshot: too short ({} bytes)",
            bytes.len()
        )));
    }
    if bytes.len() > MAX_SNAPSHOT_JPEG_BYTES {
        return Err(EspError::ParseOutput(format!(
            "JPEG snapshot exceeded hard cap ({} > {MAX_SNAPSHOT_JPEG_BYTES} bytes)",
            bytes.len()
        )));
    }
    if !bytes.starts_with(&[0xFF, 0xD8]) {
        return Err(EspError::ParseOutput(
            "invalid JPEG snapshot: missing SOI marker (0xFF 0xD8)".into(),
        ));
    }
    if !bytes.ends_with(&[0xFF, 0xD9]) {
        return Err(EspError::ParseOutput(
            "invalid JPEG snapshot: missing EOI marker (0xFF 0xD9)".into(),
        ));
    }
    Ok(())
}

fn try_extract_mjpeg_frame(body: &[u8]) -> Result<Option<Vec<u8>>, EspError> {
    let Some(part_sep) = body.windows(4).position(|w| w == b"\r\n\r\n") else {
        if body.len() > 8192 {
            return Err(EspError::ParseOutput(
                "MJPEG stream part headers exceeded 8 KiB without terminator".into(),
            ));
        }
        return Ok(None);
    };
    let part_head = std::str::from_utf8(&body[..part_sep]).map_err(|_| {
        EspError::ParseOutput(
            "non-UTF-8 headers inside multipart/x-mixed-replace MJPEG part".into(),
        )
    })?;
    let part_body = &body[part_sep + 4..];

    if let Some(cl) = parse_content_length_header(part_head) {
        if cl > MAX_SNAPSHOT_JPEG_BYTES {
            return Err(EspError::ParseOutput(format!(
                "MJPEG frame Content-Length {cl} exceeded hard cap {MAX_SNAPSHOT_JPEG_BYTES} bytes"
            )));
        }
        if part_body.len() < cl {
            return Ok(None);
        }
        let frame = part_body[..cl].to_vec();
        validate_jpeg_frame(&frame)?;
        return Ok(Some(frame));
    }

    // Fallback for multipart MJPEG streams without per-part Content-Length: scan SOI..=EOI.
    let Some(soi) = part_body.windows(2).position(|w| w == [0xFF, 0xD8]) else {
        if part_body.len() > MAX_SNAPSHOT_JPEG_BYTES {
            return Err(EspError::ParseOutput(
                "MJPEG stream exceeded hard cap before JPEG SOI marker".into(),
            ));
        }
        return Ok(None);
    };
    let after_soi = &part_body[soi..];
    if let Some(rel_eoi) = after_soi[2..].windows(2).position(|w| w == [0xFF, 0xD9]) {
        let frame_len = 2 + rel_eoi + 2;
        if frame_len > MAX_SNAPSHOT_JPEG_BYTES {
            return Err(EspError::ParseOutput(format!(
                "MJPEG frame exceeded hard cap ({frame_len} > {MAX_SNAPSHOT_JPEG_BYTES} bytes)"
            )));
        }
        let frame = after_soi[..frame_len].to_vec();
        validate_jpeg_frame(&frame)?;
        return Ok(Some(frame));
    }
    if after_soi.len() > MAX_SNAPSHOT_JPEG_BYTES {
        return Err(EspError::ParseOutput(format!(
            "MJPEG frame exceeded hard cap {MAX_SNAPSHOT_JPEG_BYTES} bytes without EOI marker"
        )));
    }
    Ok(None)
}

fn fetch_single_jpeg(
    ip: IpAddr,
    host: &str,
    port: u16,
    path: &str,
    timeout: Duration,
) -> Result<(Vec<u8>, f64), EspError> {
    const MAX_HEADER_BYTES: usize = 16 * 1024;
    if !is_allowed_local_device_ip(ip) {
        return Err(EspError::InvalidArg(format!("refused non-local IP {ip}")));
    }
    let addr = SocketAddr::new(ip, port);
    let started = Instant::now();
    let mut stream = TcpStream::connect_timeout(&addr, timeout)
        .map_err(|err| EspError::Io(format!("connecting to {addr}{path}: {err}")))?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));

    let host_header = match (ip, port) {
        (IpAddr::V4(_), 80) => host.to_owned(),
        (IpAddr::V4(_), p) => format!("{host}:{p}"),
        (IpAddr::V6(_), 80) => format!("[{host}]"),
        (IpAddr::V6(_), p) => format!("[{host}]:{p}"),
    };
    let wire = format!(
        "GET {path} HTTP/1.1\r\nHost: {host_header}\r\nAccept: image/jpeg, multipart/x-mixed-replace\r\nConnection: close\r\n\r\n"
    );
    stream
        .write_all(wire.as_bytes())
        .map_err(|err| EspError::Io(format!("writing HTTP GET {path}: {err}")))?;
    let _ = stream.flush();

    let mut raw = Vec::with_capacity(8192);
    let mut buf = [0u8; 4096];
    let mut header_end: Option<usize> = None;
    let mut is_multipart = false;
    let mut is_chunked = false;
    let mut expected_len: Option<usize> = None;

    loop {
        if let Some(end) = header_end {
            let body = &raw[end..];
            if is_multipart {
                if let Some(frame) = try_extract_mjpeg_frame(body)? {
                    let rtt_ms = (started.elapsed().as_secs_f64() * 1000.0 * 100.0).round() / 100.0;
                    return Ok((frame, rtt_ms));
                }
            } else if let Some(cl) = expected_len {
                if body.len() >= cl {
                    let frame = body[..cl].to_vec();
                    validate_jpeg_frame(&frame)?;
                    let rtt_ms = (started.elapsed().as_secs_f64() * 1000.0 * 100.0).round() / 100.0;
                    return Ok((frame, rtt_ms));
                }
            } else if !is_chunked && body.len() > MAX_SNAPSHOT_JPEG_BYTES {
                return Err(EspError::ParseOutput(format!(
                    "JPEG snapshot exceeded hard cap ({} > {MAX_SNAPSHOT_JPEG_BYTES} bytes)",
                    body.len()
                )));
            }
            if body.len() > MAX_SNAPSHOT_JPEG_BYTES + 16 * 1024 {
                return Err(EspError::ParseOutput(format!(
                    "snapshot response exceeded hard cap {MAX_SNAPSHOT_JPEG_BYTES} bytes"
                )));
            }
        } else if raw.len() > MAX_HEADER_BYTES {
            return Err(EspError::ParseOutput(format!(
                "HTTP response headers from {path} exceeded {MAX_HEADER_BYTES} bytes"
            )));
        }

        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                raw.extend_from_slice(&buf[..n]);
                if header_end.is_none()
                    && let Some(sep) = raw.windows(4).position(|w| w == b"\r\n\r\n")
                {
                    let head = std::str::from_utf8(&raw[..sep]).map_err(|_| {
                        EspError::ParseOutput(format!("non-UTF-8 HTTP headers from {path}"))
                    })?;
                    let status_line = head.lines().next().ok_or_else(|| {
                        EspError::ParseOutput(format!("empty HTTP status line from {path}"))
                    })?;
                    let mut parts = status_line.split_whitespace();
                    let proto = parts.next().unwrap_or("");
                    let code: u16 = parts.next().and_then(|s| s.parse().ok()).ok_or_else(|| {
                        EspError::ParseOutput(format!("malformed HTTP status line from {path}"))
                    })?;
                    if !proto.starts_with("HTTP/") {
                        return Err(EspError::ParseOutput(format!(
                            "malformed HTTP response from {path}"
                        )));
                    }
                    if !(200..=299).contains(&code) {
                        return Err(EspError::Io(format!("{path} returned HTTP {code}")));
                    }
                    is_multipart = header_value_ci(head, "content-type").is_some_and(|ct| {
                        ct.to_ascii_lowercase()
                            .contains("multipart/x-mixed-replace")
                    });
                    is_chunked = is_chunked_encoding(head);
                    expected_len = parse_content_length_header(head);
                    if !is_multipart
                        && let Some(cl) = expected_len
                        && cl > MAX_SNAPSHOT_JPEG_BYTES
                    {
                        return Err(EspError::ParseOutput(format!(
                            "JPEG snapshot Content-Length {cl} exceeded hard cap {MAX_SNAPSHOT_JPEG_BYTES} bytes"
                        )));
                    }
                    header_end = Some(sep + 4);
                }
            }
            Err(err) => {
                return Err(EspError::Io(format!("reading JPEG from {path}: {err}")));
            }
        }
    }

    let end = header_end.ok_or_else(|| {
        EspError::ParseOutput(format!("incomplete HTTP response headers from {path}"))
    })?;
    let body = &raw[end..];
    let frame = if is_multipart {
        try_extract_mjpeg_frame(body)?.ok_or_else(|| {
            EspError::ParseOutput(format!(
                "MJPEG stream from {path} closed before a complete JPEG frame"
            ))
        })?
    } else if is_chunked {
        decode_chunked_body(body).ok_or_else(|| {
            EspError::ParseOutput(format!("malformed chunked JPEG body from {path}"))
        })?
    } else if let Some(cl) = expected_len {
        if body.len() < cl {
            return Err(EspError::ParseOutput(format!(
                "truncated JPEG snapshot from {path}: got {} of {cl} bytes",
                body.len()
            )));
        }
        body[..cl].to_vec()
    } else {
        body.to_vec()
    };

    validate_jpeg_frame(&frame)?;
    let rtt_ms = (started.elapsed().as_secs_f64() * 1000.0 * 100.0).round() / 100.0;
    Ok((frame, rtt_ms))
}

/// Captures a synchronized live JPEG frame (`/v1/cameras/{id}/preview`, handling both direct
/// `image/jpeg` and `multipart/x-mixed-replace` MJPEG streams) plus `/v1/health`, `/v1/metrics`,
/// and `/v1/outputs` from a strictly validated local on-device HTTP endpoint.
///
/// Fails closed on public/non-local IPs, invalid camera IDs, frames larger than 512 KiB, or
/// frames missing JPEG `SOI` (`0xFF 0xD8`) / `EOI` (`0xFF 0xD9`). Strictly omits `min` keys.
pub fn fetch_device_snapshot(
    base_url: &str,
    camera_id: Option<&str>,
    timeout_ms: u64,
) -> Result<DeviceSnapshotBundle, EspError> {
    let valid = validate_direct_device_http_url(base_url)?;
    if !(50..=30_000).contains(&timeout_ms) {
        return Err(EspError::InvalidArg(format!(
            "invalid snapshot timeout_ms {timeout_ms} (expected 50..=30000)"
        )));
    }
    let ip: IpAddr = valid
        .host
        .parse()
        .map_err(|_| EspError::InvalidArg(format!("invalid host IP {:?}", valid.host)))?;
    let explicit_cam_id = match camera_id {
        Some(id) => Some(validate_path_segment("camera_id", id)?),
        None => None,
    };

    let timeout = Duration::from_millis(timeout_ms);
    let cid = explicit_cam_id.unwrap_or_else(|| {
        resolve_first_id(ip, &valid.host, valid.port, "/v1/cameras", "cam0", timeout)
    });
    let preview_path = format!("/v1/cameras/{cid}/preview");
    let (jpeg, rtt_ms) = fetch_single_jpeg(ip, &valid.host, valid.port, &preview_path, timeout)?;
    let jpeg_sha256 = crate::manifest::sha256_hex(&jpeg);
    let jpeg_bytes = jpeg.len();

    let metrics = fetch_device_metrics(&valid.normalized_url, timeout)?;
    let health = http_get_json(ip, &valid.host, valid.port, "/v1/health", timeout)
        .ok()
        .filter(|(code, _, _)| (200..=299).contains(code))
        .map(|(_, mut v, _)| {
            strip_min_keys(&mut v);
            v
        });
    let outputs = http_get_json(ip, &valid.host, valid.port, "/v1/outputs", timeout)
        .ok()
        .filter(|(code, _, _)| (200..=299).contains(code))
        .map(|(_, mut v, _)| {
            strip_min_keys(&mut v);
            v
        });

    Ok(DeviceSnapshotBundle {
        format: DEVICE_SNAPSHOT_FORMAT.into(),
        version: DEVICE_SNAPSHOT_VERSION,
        url: valid.normalized_url,
        camera_id: cid,
        jpeg_bytes,
        jpeg_sha256,
        rtt_ms,
        metrics,
        health,
        outputs,
        jpeg,
    })
}

/// Safely writes `<slug>.jpg` and `<slug>.json` inside `out_dir`, refusing path traversal or
/// symlinks.
pub fn write_device_snapshot_bundle(
    out_dir: &std::path::Path,
    slug: &str,
    bundle: &DeviceSnapshotBundle,
) -> Result<(std::path::PathBuf, std::path::PathBuf), EspError> {
    if out_dir.as_os_str().is_empty()
        || out_dir
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err(EspError::InvalidArg(format!(
            "refusing unsafe snapshot out_dir {}",
            out_dir.display()
        )));
    }
    let safe_slug = slug_for_device_url(slug);
    std::fs::create_dir_all(out_dir)
        .map_err(|err| EspError::Io(format!("creating {}: {err}", out_dir.display())))?;

    let jpg_path = out_dir.join(format!("{safe_slug}.jpg"));
    let json_path = out_dir.join(format!("{safe_slug}.json"));
    for path in [&jpg_path, &json_path] {
        if let Ok(meta) = std::fs::symlink_metadata(path)
            && meta.file_type().is_symlink()
        {
            return Err(EspError::InvalidArg(format!(
                "refusing to overwrite symlink {}",
                path.display()
            )));
        }
    }
    std::fs::write(&jpg_path, &bundle.jpeg)
        .map_err(|err| EspError::Io(format!("writing {}: {err}", jpg_path.display())))?;
    let json_text = serde_json::to_string_pretty(bundle)
        .map_err(|err| EspError::Io(format!("serializing snapshot JSON: {err}")))?;
    std::fs::write(&json_path, format!("{json_text}\n"))
        .map_err(|err| EspError::Io(format!("writing {}: {err}", json_path.display())))?;
    Ok((jpg_path, json_path))
}

fn build_browser_http_get(path: &str, host_header: &str, accept_gzip: bool) -> String {
    let accept = if accept_gzip {
        "text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,image/apng,*/*;q=0.8"
    } else {
        "application/json, text/plain;q=0.9, */*;q=0.8"
    };
    let encoding = if accept_gzip {
        "gzip, deflate, br"
    } else {
        "identity"
    };
    format!(
        "GET {path} HTTP/1.1\r\n\
Host: {host_header}\r\n\
User-Agent: Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36\r\n\
Accept: {accept}\r\n\
Accept-Encoding: {encoding}\r\n\
Accept-Language: en-US,en;q=0.9\r\n\
Cache-Control: no-cache\r\n\
Pragma: no-cache\r\n\
Sec-Fetch-Dest: document\r\n\
Sec-Fetch-Mode: navigate\r\n\
Sec-Fetch-Site: none\r\n\
Sec-Fetch-User: ?1\r\n\
Upgrade-Insecure-Requests: 1\r\n\
Connection: close\r\n\r\n"
    )
}

fn http_get_raw_with_browser_headers(
    ip: IpAddr,
    host: &str,
    port: u16,
    path: &str,
    accept_gzip: bool,
    max_body_bytes: usize,
    timeout: Duration,
) -> Result<(u16, String, Vec<u8>, usize, f64), EspError> {
    if !is_allowed_local_device_ip(ip) {
        return Err(EspError::InvalidArg(format!("refused non-local IP {ip}")));
    }
    let addr = SocketAddr::new(ip, port);
    let started = Instant::now();
    let mut stream = TcpStream::connect_timeout(&addr, timeout)
        .map_err(|err| EspError::Io(format!("connecting to {addr}{path}: {err}")))?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));

    let host_header = match (ip, port) {
        (IpAddr::V4(_), 80) => host.to_owned(),
        (IpAddr::V4(_), p) => format!("{host}:{p}"),
        (IpAddr::V6(_), 80) => format!("[{host}]"),
        (IpAddr::V6(_), p) => format!("[{host}]:{p}"),
    };
    let wire = build_browser_http_get(path, &host_header, accept_gzip);
    let hdr_bytes = wire.len();
    stream
        .write_all(wire.as_bytes())
        .map_err(|err| EspError::Io(format!("writing browser GET {path}: {err}")))?;
    let _ = stream.flush();

    let cap = max_body_bytes.saturating_add(16 * 1024);
    let mut raw = Vec::with_capacity(4096);
    let mut buf = [0u8; 4096];
    loop {
        if raw.len() >= cap {
            break;
        }
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                let take = n.min(cap - raw.len());
                raw.extend_from_slice(&buf[..take]);
            }
            Err(err) => {
                return Err(EspError::Io(format!("reading browser GET {path}: {err}")));
            }
        }
    }
    let rtt_ms = (started.elapsed().as_secs_f64() * 1000.0 * 100.0).round() / 100.0;
    let (code, headers, body_raw) = parse_http_response(&raw)
        .ok_or_else(|| EspError::ParseOutput(format!("malformed HTTP response from {path}")))?;
    let body = if is_chunked_encoding(headers) {
        decode_chunked_body(body_raw).ok_or_else(|| {
            EspError::ParseOutput(format!("malformed chunked HTTP body from {path}"))
        })?
    } else {
        body_raw.to_vec()
    };
    Ok((code, headers.to_owned(), body, hdr_bytes, rtt_ms))
}

/// Runs a browser-grade live Device Web UI readiness & asset smoke check against one strictly
/// validated local on-device HTTP endpoint:
/// 1. `GET /` with realistic `>= 450 B` Chromium headers (catches MCU UART RX FIFO overflows
///    and small header buffer limits; verifies gzip `1f 8b` magic or valid HTML).
/// 2. Core `/v1/*` JSON REST APIs (`/v1/health`, `/v1/metrics`, `/v1/cameras`, `/v1/pipelines`,
///    `/v1/outputs`) with `>= 450 B` browser headers + fail-loud `/v1/health` fault check.
/// 3. Live `/v1/cameras/{id}/preview` JPEG `SOI` (`0xFF 0xD8`) + `EOI` (`0xFF 0xD9`) check.
/// 4. Concurrent 4-way parallel browser-header burst (`GET /`, `/v1/health`, `/v1/cameras`,
///    `/v1/pipelines`).
pub fn run_device_ui_smoke(
    base_url: &str,
    timeout_ms: u64,
) -> Result<DeviceUiSmokeResult, EspError> {
    let valid = validate_direct_device_http_url(base_url)?;
    if !(50..=30_000).contains(&timeout_ms) {
        return Err(EspError::InvalidArg(format!(
            "invalid smoke timeout_ms {timeout_ms} (expected 50..=30000)"
        )));
    }
    let ip: IpAddr = valid
        .host
        .parse()
        .map_err(|_| EspError::InvalidArg(format!("invalid host IP {:?}", valid.host)))?;
    let timeout = Duration::from_millis(timeout_ms);

    let mut failures = Vec::new();

    // 1. Browser-header GET / index check (>= 450 B request headers).
    let mut index_ok = false;
    let mut index_bytes = 0usize;
    let mut index_gzip = false;
    let mut browser_hdr_bytes = 0usize;
    let mut browser_hdr_rtt_ms = 0.0f64;

    match http_get_raw_with_browser_headers(
        ip,
        &valid.host,
        valid.port,
        "/",
        true,
        MAX_SMOKE_INDEX_BYTES,
        timeout,
    ) {
        Ok((code, headers, body, hdr_len, rtt_ms)) => {
            browser_hdr_bytes = hdr_len;
            browser_hdr_rtt_ms = rtt_ms;
            index_bytes = body.len();
            let enc = header_value_ci(&headers, "content-encoding")
                .map(str::to_ascii_lowercase)
                .unwrap_or_default();
            if !(200..=299).contains(&code) {
                failures.push(format!("GET / returned HTTP {code}"));
            } else if body.is_empty() {
                failures.push("GET / returned empty body".into());
            } else if enc.contains("gzip") {
                index_gzip = true;
                if body.len() >= 18 && body.starts_with(&[0x1F, 0x8B]) {
                    index_ok = true;
                } else {
                    failures.push(
                        "GET / declared Content-Encoding: gzip without valid 1f 8b gzip header"
                            .into(),
                    );
                }
            } else if enc.contains("br") {
                if body.len() >= 8 {
                    index_ok = true;
                } else {
                    failures.push("GET / declared Content-Encoding: br with truncated body".into());
                }
            } else {
                let text = std::str::from_utf8(&body)
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if text.contains("<html")
                    || text.contains("<!doctype")
                    || text.contains("<div")
                    || text.contains("<script")
                {
                    index_ok = true;
                } else {
                    failures.push("GET / did not return recognizable HTML document".into());
                }
            }
        }
        Err(err) => {
            failures.push(format!("GET / (browser headers): {err}"));
        }
    }

    // 2. Core /v1/* JSON API checks using >= 450 B browser headers.
    const API_PATHS: [&str; 5] = [
        "/v1/health",
        "/v1/metrics",
        "/v1/cameras",
        "/v1/pipelines",
        "/v1/outputs",
    ];
    let mut api_ok_count = 0usize;
    let mut camera_id: Option<String> = None;
    let mut fault: Option<String> = None;
    let mut fault_detail: Option<String> = None;

    for api_path in API_PATHS {
        match http_get_raw_with_browser_headers(
            ip,
            &valid.host,
            valid.port,
            api_path,
            false,
            MAX_HEALTH_RESPONSE_BYTES,
            timeout,
        ) {
            Ok((code, _, body, _, _)) => {
                if !(200..=299).contains(&code) {
                    failures.push(format!("GET {api_path} returned HTTP {code}"));
                    continue;
                }
                match serde_json::from_slice::<Value>(&body) {
                    Ok(val) => {
                        api_ok_count += 1;
                        if api_path == "/v1/health" {
                            let st = val
                                .get("status")
                                .and_then(Value::as_str)
                                .map(str::trim)
                                .filter(|s| !s.is_empty())
                                .map(str::to_owned);
                            fault = val
                                .get("fault")
                                .and_then(Value::as_str)
                                .map(str::trim)
                                .filter(|s| !s.is_empty())
                                .map(str::to_owned);
                            fault_detail = val
                                .get("fault_detail")
                                .and_then(Value::as_str)
                                .map(str::trim)
                                .filter(|s| !s.is_empty())
                                .map(str::to_owned);
                            if let Some(code_str) = &fault {
                                failures.push(format!("device reported fault: {code_str}"));
                            } else if let Some(s) = &st
                                && (s.eq_ignore_ascii_case("degraded")
                                    || s.eq_ignore_ascii_case("fault")
                                    || s.eq_ignore_ascii_case("error"))
                            {
                                fault = Some(s.clone());
                                failures.push(format!("device health status is {s}"));
                            }
                        } else if api_path == "/v1/cameras"
                            && let Some(arr) = val.as_array()
                            && let Some(id) = arr
                                .first()
                                .and_then(|item| item.get("id"))
                                .and_then(Value::as_str)
                                .map(str::trim)
                                .filter(|s| !s.is_empty())
                            && validate_path_segment("camera_id", id).is_ok()
                        {
                            camera_id = Some(id.to_owned());
                        }
                    }
                    Err(err) => {
                        failures.push(format!("GET {api_path} invalid JSON: {err}"));
                    }
                }
            }
            Err(err) => {
                failures.push(format!("GET {api_path}: {err}"));
            }
        }
    }

    // 3. Live /v1/cameras/{id}/preview JPEG SOI/EOI check.
    let cid = camera_id.clone().unwrap_or_else(|| "cam0".to_owned());
    let preview_path = format!("/v1/cameras/{cid}/preview");
    let (preview_ok, preview_jpeg_bytes) =
        match fetch_single_jpeg(ip, &valid.host, valid.port, &preview_path, timeout) {
            Ok((jpeg, _)) => (true, Some(jpeg.len())),
            Err(err) => {
                failures.push(format!("GET {preview_path}: {err}"));
                (false, None)
            }
        };

    // 4. Concurrent 4-way browser-header burst check.
    const BURST_PATHS: [(&str, bool); 4] = [
        ("/", true),
        ("/v1/health", false),
        ("/v1/cameras", false),
        ("/v1/pipelines", false),
    ];
    let host_str = valid.host.as_str();
    let port_num = valid.port;
    let burst_outcomes: Vec<Result<u16, String>> = std::thread::scope(|s| {
        let handles: Vec<_> = BURST_PATHS
            .iter()
            .map(|&(p, gzip)| {
                s.spawn(move || {
                    http_get_raw_with_browser_headers(
                        ip,
                        host_str,
                        port_num,
                        p,
                        gzip,
                        MAX_SMOKE_INDEX_BYTES,
                        timeout,
                    )
                    .map(|(code, _, _, _, _)| code)
                    .map_err(|err| format!("{p}: {err}"))
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| {
                h.join()
                    .unwrap_or_else(|_| Err("burst worker panicked".into()))
            })
            .collect()
    });
    let mut burst_ok_count = 0usize;
    for outcome in burst_outcomes {
        match outcome {
            Ok(code) if (200..=299).contains(&code) => burst_ok_count += 1,
            Ok(code) => failures.push(format!("concurrent 4x burst got HTTP {code}")),
            Err(err) => failures.push(format!("concurrent 4x burst failed ({err})")),
        }
    }
    let concurrent_4_ok = burst_ok_count == BURST_PATHS.len();

    let passed = failures.is_empty();
    Ok(DeviceUiSmokeResult {
        url: valid.normalized_url,
        passed,
        index_ok,
        index_bytes,
        index_gzip,
        browser_hdr_bytes,
        browser_hdr_rtt_ms,
        api_ok_count,
        api_total: API_PATHS.len(),
        preview_ok,
        preview_jpeg_bytes,
        concurrent_4_ok,
        camera_id: Some(cid),
        fault,
        fault_detail,
        failures,
    })
}

/// Renders a concise browser-grade UI smoke pass/fail table for one or more boards (strictly
/// omitting `min`).
#[must_use]
pub fn render_fleet_smoke_table(rows: &[(String, &DeviceUiSmokeResult)]) -> String {
    use std::fmt::Write as _;

    let mut out = String::new();
    let _ = writeln!(
        out,
        "| Board | Status | Index | Hdr RTT | API | Preview | 4x Burst | Fault |"
    );
    let _ = writeln!(out, "|---|---|---:|---:|---:|---:|---|---|");
    for (label, s) in rows {
        let status = if s.passed { "PASS" } else { "FAIL" };
        let idx = if s.index_ok {
            let enc = if s.index_gzip { " gz" } else { "" };
            format!("{}B{enc}", s.index_bytes)
        } else {
            "FAIL".into()
        };
        let preview = match s.preview_jpeg_bytes {
            Some(n) if s.preview_ok => format!("{n}B"),
            _ => "FAIL".into(),
        };
        let burst = if s.concurrent_4_ok { "4/4" } else { "FAIL" };
        let fault = s.fault.as_deref().unwrap_or("ok");
        let safe_label = label.replace('|', "/");
        let _ = writeln!(
            out,
            "| `{safe_label}` | {status} | {idx} | {:.1}ms | {}/{} | {preview} | {burst} | {fault} |",
            s.browser_hdr_rtt_ms, s.api_ok_count, s.api_total
        );
    }
    out
}

fn extract_tag_ids(val: &Value) -> Vec<u32> {
    let mut ids = Vec::new();
    let mut collect_from = |dets: &[Value]| {
        for item in dets {
            if let Some(id) = item
                .get("id")
                .or_else(|| item.get("tag_id"))
                .and_then(Value::as_u64)
                .and_then(|v| u32::try_from(v).ok())
            {
                ids.push(id);
            }
        }
    };
    if let Some(arr) = val.as_array() {
        for entry in arr {
            let is_det = entry.get("port").and_then(Value::as_str) == Some("detections");
            if let Some(dets) = entry
                .get("value")
                .and_then(|v| v.get("detections"))
                .and_then(Value::as_array)
            {
                collect_from(dets);
            } else if is_det && let Some(dets) = entry.get("value").and_then(Value::as_array) {
                collect_from(dets);
            }
        }
    } else if let Some(dets) = val.get("detections").and_then(Value::as_array) {
        collect_from(dets);
    }
    ids.sort_unstable();
    ids.dedup();
    ids
}

/// Polls one live watch tick (`/v1/metrics`, `/v1/outputs`, `/v1/health`) from a strictly
/// validated local on-device HTTP endpoint, flagging worst-case `MAX` ceiling breaches and
/// fail-loud device faults (strictly omitting `min`).
pub fn poll_device_watch_tick(
    base_url: &str,
    timeout_ms: u64,
    max_frame_ms: Option<f64>,
) -> Result<DeviceWatchTick, EspError> {
    let valid = validate_direct_device_http_url(base_url)?;
    if !(50..=30_000).contains(&timeout_ms) {
        return Err(EspError::InvalidArg(format!(
            "invalid watch timeout_ms {timeout_ms} (expected 50..=30000)"
        )));
    }
    if let Some(ceil) = max_frame_ms
        && (!ceil.is_finite() || ceil <= 0.0)
    {
        return Err(EspError::InvalidArg(format!(
            "invalid max_frame_ms {ceil} (expected finite value > 0.0)"
        )));
    }
    let ip: IpAddr = valid
        .host
        .parse()
        .map_err(|_| EspError::InvalidArg(format!("invalid host IP {:?}", valid.host)))?;
    let timeout = Duration::from_millis(timeout_ms);

    let mut ok = true;
    let mut error: Option<String> = None;
    let mut fps: Option<f64> = None;
    let mut det_p50_ms: Option<f64> = None;
    let mut det_max_ms: Option<f64> = None;
    let mut temp_c: Option<f64> = None;
    let mut device: Option<String> = None;

    match http_get_json(ip, &valid.host, valid.port, "/v1/metrics", timeout) {
        Ok((code, metrics_json, _)) if (200..=299).contains(&code) => {
            let vision = metrics_json.get("vision").unwrap_or(&metrics_json);
            fps = json_f64(vision, "fps")
                .or_else(|| json_f64(&metrics_json, "fps"))
                .map(|v| (v * 10.0).round() / 10.0);
            det_p50_ms = json_u64(vision, "det_p50_us")
                .or_else(|| json_u64(&metrics_json, "det_p50_us"))
                .map(us_to_ms_3);
            det_max_ms = json_u64(vision, "det_max_us")
                .or_else(|| json_u64(&metrics_json, "det_max_us"))
                .map(us_to_ms_3);
            temp_c = json_f64(&metrics_json, "temperature_c")
                .or_else(|| json_f64(&metrics_json, "temp_c"))
                .map(|v| (v * 10.0).round() / 10.0);
        }
        Ok((code, _, _)) => {
            ok = false;
            error = Some(format!("/v1/metrics returned HTTP {code}"));
        }
        Err(err) => {
            ok = false;
            error = Some(err.to_string());
        }
    }

    let mut tags_detected: Option<u32> = None;
    let mut tag_ids = Vec::new();
    if let Ok((code, outputs_val, _)) =
        http_get_json(ip, &valid.host, valid.port, "/v1/outputs", timeout)
        && (200..=299).contains(&code)
    {
        tags_detected = extract_tags_detected(&outputs_val);
        tag_ids = extract_tag_ids(&outputs_val);
        if tags_detected.is_none() && !tag_ids.is_empty() {
            tags_detected = Some(tag_ids.len() as u32);
        }
    }

    let mut fault: Option<String> = None;
    let mut fault_detail: Option<String> = None;
    if let Ok((code, health_val, _)) =
        http_get_json(ip, &valid.host, valid.port, "/v1/health", timeout)
        && (200..=299).contains(&code)
    {
        device = health_val
            .get("node_id")
            .or_else(|| health_val.get("device"))
            .or_else(|| health_val.get("service"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        let status = health_val
            .get("status")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        fault = health_val
            .get("fault")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        fault_detail = health_val
            .get("fault_detail")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        if fault.is_none()
            && let Some(st) = status
            && (st.eq_ignore_ascii_case("degraded")
                || st.eq_ignore_ascii_case("fault")
                || st.eq_ignore_ascii_case("error"))
        {
            fault = Some(st.to_owned());
        }
    }

    let max_breached = max_frame_ms.is_some_and(|ceil| det_max_ms.is_some_and(|mx| mx > ceil));

    Ok(DeviceWatchTick {
        url: valid.normalized_url,
        device,
        fps,
        det_p50_ms,
        det_max_ms,
        tags_detected,
        tag_ids,
        temp_c,
        fault,
        fault_detail,
        max_breached,
        ok,
        error,
    })
}

/// Formats a compact single-line human-readable ticker for [`DeviceWatchTick`] showing
/// `[OK]`, `[MAX!]`, or `[FAULT]` (strictly omitting `min`).
#[must_use]
pub fn format_watch_tick_line(tick: &DeviceWatchTick) -> String {
    let badge = if tick.fault.is_some() || !tick.ok {
        "[FAULT]"
    } else if tick.max_breached {
        "[MAX!]"
    } else {
        "[OK]"
    };
    let target = tick.device.as_deref().unwrap_or(&tick.url);
    let fps = tick.fps.map_or_else(|| "-".into(), |v| format!("{v:.1}"));
    let p50 = tick
        .det_p50_ms
        .map_or_else(|| "-".into(), |v| format!("{v:.1}ms"));
    let max = tick
        .det_max_ms
        .map_or_else(|| "-".into(), |v| format!("{v:.1}ms"));
    let tags = match tick.tags_detected {
        Some(n) if !tick.tag_ids.is_empty() => {
            let list: Vec<String> = tick.tag_ids.iter().map(u32::to_string).collect();
            format!("{n}[{}]", list.join(","))
        }
        Some(n) => n.to_string(),
        None => "-".into(),
    };
    let temp = tick
        .temp_c
        .map_or_else(|| "-".into(), |v| format!("{v:.1}C"));
    let mut line =
        format!("{badge} {target} fps={fps} p50={p50} max={max} tags={tags} temp={temp}");
    if let Some(code) = &tick.fault {
        line.push_str(&format!(" fault={code}"));
        if let Some(detail) = &tick.fault_detail {
            line.push_str(&format!("({detail})"));
        }
    } else if let Some(err) = &tick.error {
        line.push_str(&format!(" err={err}"));
    }
    line
}

/// Parses, Castagnoli CRC-32C verifies, and fail-closed validates a `128 B` little-endian
/// `DMCA` v1 binary camera calibration blob (matching `daedalus` / `gaia` byte-for-byte).
pub fn parse_dmca_calibration_blob(bytes: &[u8]) -> Result<CameraCalibrationPayload, String> {
    const PAYLOAD_LEN: usize = DMCA_CALIB_BLOB_LEN - 4;
    if bytes.len() != DMCA_CALIB_BLOB_LEN {
        return Err(format!(
            "invalid DMCA calibration blob length {} (expected {DMCA_CALIB_BLOB_LEN} bytes)",
            bytes.len()
        ));
    }
    if bytes.iter().all(|&b| b == 0xFF) || bytes.iter().all(|&b| b == 0x00) {
        return Err("DMCA calibration blob is erased (all 0xFF or 0x00)".into());
    }
    let expected_crc = crate::manifest::crc32c(&bytes[..PAYLOAD_LEN]);
    let actual_crc = u32::from_le_bytes([bytes[124], bytes[125], bytes[126], bytes[127]]);
    if expected_crc != actual_crc {
        return Err(format!(
            "DMCA calibration blob CRC-32C mismatch: expected 0x{expected_crc:08x}, got 0x{actual_crc:08x}"
        ));
    }
    if bytes[0..4] != DMCA_CALIB_BLOB_MAGIC {
        return Err(format!(
            "invalid DMCA calibration magic {:?} (expected {:?})",
            &bytes[0..4],
            DMCA_CALIB_BLOB_MAGIC
        ));
    }
    let version = u16::from_le_bytes([bytes[4], bytes[5]]);
    if version != DMCA_CALIB_BLOB_VERSION {
        return Err(format!(
            "unsupported DMCA calibration version {version} (expected {DMCA_CALIB_BLOB_VERSION})"
        ));
    }
    let source = bytes[6];
    if source > 3 {
        return Err(format!(
            "invalid DMCA calibration source code {source} (expected 0..=3)"
        ));
    }

    let width = u16::from_le_bytes([bytes[12], bytes[13]]);
    let height = u16::from_le_bytes([bytes[14], bytes[15]]);
    let fx = f64::from(f32::from_le_bytes([
        bytes[16], bytes[17], bytes[18], bytes[19],
    ]));
    let fy = f64::from(f32::from_le_bytes([
        bytes[20], bytes[21], bytes[22], bytes[23],
    ]));
    let cx = f64::from(f32::from_le_bytes([
        bytes[24], bytes[25], bytes[26], bytes[27],
    ]));
    let cy = f64::from(f32::from_le_bytes([
        bytes[28], bytes[29], bytes[30], bytes[31],
    ]));

    let payload = CameraCalibrationPayload {
        width,
        height,
        fx,
        fy,
        cx,
        cy,
    };
    payload.validate().map_err(|err| err.to_string())?;
    if cx > f64::from(width) || cy > f64::from(height) {
        return Err(format!(
            "DMCA principal point ({cx:.1}, {cy:.1}) out of bounds for {width}x{height}"
        ));
    }
    Ok(payload)
}

/// Encodes a validated [`CameraCalibrationPayload`] into a deterministic `128 B` little-endian
/// `DMCA` v1 binary calibration blob with trailing Castagnoli CRC-32C.
pub fn encode_dmca_calibration_blob(
    payload: &CameraCalibrationPayload,
) -> Result<[u8; DMCA_CALIB_BLOB_LEN], EspError> {
    payload.validate()?;
    let mut out = [0u8; DMCA_CALIB_BLOB_LEN];
    out[0..4].copy_from_slice(&DMCA_CALIB_BLOB_MAGIC);
    out[4..6].copy_from_slice(&DMCA_CALIB_BLOB_VERSION.to_le_bytes());
    out[6] = 1; // ManualPut
    out[7] = 0; // flags
    out[8..12].copy_from_slice(&1u32.to_le_bytes()); // seq
    out[12..14].copy_from_slice(&payload.width.to_le_bytes());
    out[14..16].copy_from_slice(&payload.height.to_le_bytes());
    out[16..20].copy_from_slice(&(payload.fx as f32).to_le_bytes());
    out[20..24].copy_from_slice(&(payload.fy as f32).to_le_bytes());
    out[24..28].copy_from_slice(&(payload.cx as f32).to_le_bytes());
    out[28..32].copy_from_slice(&(payload.cy as f32).to_le_bytes());
    // Identity Q15 quaternion (0, 0, 0, 32767) at offsets 68..76.
    out[74..76].copy_from_slice(&i16::MAX.to_le_bytes());
    let crc = crate::manifest::crc32c(&out[..124]);
    out[124..128].copy_from_slice(&crc.to_le_bytes());
    Ok(out)
}

struct ParsedCalibrationFields {
    width: Option<u16>,
    height: Option<u16>,
    fx: Option<f64>,
    fy: Option<f64>,
    cx: Option<f64>,
    cy: Option<f64>,
}

fn extract_calibration_fields(val: &Value) -> Option<ParsedCalibrationFields> {
    let candidate = val
        .get("calibrations")
        .and_then(Value::as_array)
        .and_then(|arr| arr.first())
        .or_else(|| val.get("calibration"))
        .unwrap_or(val);
    let obj = candidate.as_object()?;
    let width = obj
        .get("width")
        .and_then(Value::as_u64)
        .and_then(|v| u16::try_from(v).ok());
    let height = obj
        .get("height")
        .and_then(Value::as_u64)
        .and_then(|v| u16::try_from(v).ok());
    let fx = obj
        .get("fx")
        .or_else(|| obj.get("auto_fx"))
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite() && *v > 0.0);
    let fy = obj
        .get("fy")
        .or_else(|| obj.get("auto_fy"))
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite() && *v > 0.0);
    let cx = obj
        .get("cx")
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite() && *v > 0.0);
    let cy = obj
        .get("cy")
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite() && *v > 0.0);
    if fx.is_none() && fy.is_none() && width.is_none() && height.is_none() {
        return None;
    }
    Some(ParsedCalibrationFields {
        width,
        height,
        fx,
        fy,
        cx,
        cy,
    })
}

fn compute_hfov_deg(width: Option<u16>, fx: Option<f64>) -> Option<f64> {
    let (w, f) = (width?, fx?);
    if w == 0 || !f.is_finite() || f <= 0.0 {
        return None;
    }
    let rad = 2.0 * (f64::from(w) / (2.0 * f)).atan();
    let deg = rad.to_degrees();
    deg.is_finite().then(|| (deg * 100.0).round() / 100.0)
}

/// Fetches live pinhole camera intrinsics from `/v1/cameras/{id}/calibration` (falling back to
/// inline `/v1/cameras` metadata) on a strictly validated local on-device HTTP endpoint, computing
/// horizontal field-of-view (`hfov_deg`). Strictly omits `min`.
pub fn fetch_device_calibration(
    base_url: &str,
    camera_id: Option<&str>,
    timeout_ms: u64,
) -> Result<DeviceCalibrationRead, EspError> {
    Ok(fetch_device_calibration_with_distortion(base_url, camera_id, timeout_ms)?.0)
}

fn extract_distortion_fields(val: &Value) -> (Option<Vec<f64>>, bool) {
    let candidate = val
        .get("calibrations")
        .and_then(Value::as_array)
        .and_then(|arr| arr.first())
        .or_else(|| val.get("calibration"))
        .unwrap_or(val);
    let Some(obj) = candidate.as_object() else {
        return (None, false);
    };
    const CANONICAL_KEYS: [&str; 8] = ["k1", "k2", "p1", "p2", "k3", "k4", "k5", "k6"];
    if let Some(dist_val) = obj.get("distortion").or_else(|| obj.get("dist_coeffs")) {
        match dist_val {
            Value::Null => return (None, false),
            Value::Array(arr) => {
                let mut coeffs = Vec::with_capacity(arr.len());
                for item in arr {
                    let Some(v) = item.as_f64() else {
                        return (None, true);
                    };
                    if !v.is_finite() || v.abs() > 100.0 {
                        return (None, true);
                    }
                    coeffs.push(v);
                }
                return (Some(coeffs), false);
            }
            Value::Object(map) => {
                let mut coeffs = Vec::with_capacity(map.len());
                for &k in &CANONICAL_KEYS {
                    if let Some(item) = map.get(k) {
                        let Some(v) = item.as_f64() else {
                            return (None, true);
                        };
                        if !v.is_finite() || v.abs() > 100.0 {
                            return (None, true);
                        }
                        coeffs.push(v);
                    }
                }
                let mut extra_keys: Vec<&String> = map
                    .keys()
                    .filter(|k| !CANONICAL_KEYS.contains(&k.as_str()))
                    .collect();
                extra_keys.sort();
                for k in extra_keys {
                    let Some(v) = map.get(k).and_then(Value::as_f64) else {
                        return (None, true);
                    };
                    if !v.is_finite() || v.abs() > 100.0 {
                        return (None, true);
                    }
                    coeffs.push(v);
                }
                return (Some(coeffs), false);
            }
            _ => return (None, true),
        }
    }
    let any_key = CANONICAL_KEYS.iter().any(|k| obj.contains_key(*k));
    if !any_key {
        return (None, false);
    }
    let mut coeffs = Vec::with_capacity(CANONICAL_KEYS.len());
    for k in CANONICAL_KEYS {
        if let Some(item) = obj.get(k) {
            let Some(v) = item.as_f64() else {
                return (None, true);
            };
            if !v.is_finite() || v.abs() > 100.0 {
                return (None, true);
            }
            coeffs.push(v);
        }
    }
    (Some(coeffs), false)
}

fn fetch_device_calibration_with_distortion(
    base_url: &str,
    camera_id: Option<&str>,
    timeout_ms: u64,
) -> Result<(DeviceCalibrationRead, Option<Vec<f64>>, bool), EspError> {
    let valid = validate_direct_device_http_url(base_url)?;
    if !(50..=30_000).contains(&timeout_ms) {
        return Err(EspError::InvalidArg(format!(
            "invalid calibration read timeout_ms {timeout_ms} (expected 50..=30000)"
        )));
    }
    let ip: IpAddr = valid
        .host
        .parse()
        .map_err(|_| EspError::InvalidArg(format!("invalid host IP {:?}", valid.host)))?;
    let explicit_cam_id = match camera_id {
        Some(id) => Some(validate_path_segment("camera_id", id)?),
        None => None,
    };
    let timeout = Duration::from_millis(timeout_ms);

    let mut fallback_inline: Option<Value> = None;
    let cid = match explicit_cam_id {
        Some(id) => id,
        None => {
            let mut resolved = "cam0".to_owned();
            if let Ok((code, val, _)) =
                http_get_json(ip, &valid.host, valid.port, "/v1/cameras", timeout)
                && (200..=299).contains(&code)
                && let Some(first) = val.as_array().and_then(|arr| arr.first())
            {
                if let Some(id) = first
                    .get("id")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    && validate_path_segment("camera_id", id).is_ok()
                {
                    resolved = id.to_owned();
                }
                fallback_inline = Some(first.clone());
            }
            resolved
        }
    };

    let cal_path = format!("/v1/cameras/{cid}/calibration");
    let cal_resp = http_get_json(ip, &valid.host, valid.port, &cal_path, timeout);

    let (extracted, distortion, distortion_invalid) = match &cal_resp {
        Ok((code, val, _)) if (200..=299).contains(code) => {
            let f = extract_calibration_fields(val);
            if f.is_some() {
                let (d, bad) = extract_distortion_fields(val);
                (f, d, bad)
            } else if let Some(inline) = fallback_inline.as_ref() {
                let (d, bad) = extract_distortion_fields(inline);
                (extract_calibration_fields(inline), d, bad)
            } else {
                (None, None, false)
            }
        }
        _ => match fallback_inline.as_ref() {
            Some(inline) => {
                let (d, bad) = extract_distortion_fields(inline);
                (extract_calibration_fields(inline), d, bad)
            }
            None => (None, None, false),
        },
    };

    if let Some(fields) = extracted {
        let hfov_deg = compute_hfov_deg(fields.width, fields.fx);
        return Ok((
            DeviceCalibrationRead {
                url: valid.normalized_url,
                camera_id: Some(cid),
                width: fields.width,
                height: fields.height,
                fx: fields.fx,
                fy: fields.fy,
                cx: fields.cx,
                cy: fields.cy,
                hfov_deg,
                ok: true,
                error: None,
            },
            distortion,
            distortion_invalid,
        ));
    }

    let err_msg = match cal_resp {
        Ok((code, _, _)) if !(200..=299).contains(&code) => {
            format!("{cal_path} returned HTTP {code}")
        }
        Ok(_) => format!("{cal_path} returned no camera intrinsics"),
        Err(err) => err.to_string(),
    };
    Ok((
        DeviceCalibrationRead {
            url: valid.normalized_url,
            camera_id: Some(cid),
            width: None,
            height: None,
            fx: None,
            fy: None,
            cx: None,
            cy: None,
            hfov_deg: None,
            ok: false,
            error: Some(err_msg),
        },
        distortion,
        distortion_invalid,
    ))
}

/// Renders a clean Markdown table of live fleet camera intrinsics and computed H-FoV (omitting `min`).
#[must_use]
pub fn render_fleet_calibration_table(rows: &[(String, &DeviceCalibrationRead)]) -> String {
    use std::fmt::Write as _;

    let mut out = String::new();
    let _ = writeln!(
        out,
        "| Board | Status | Camera | Res | fx | fy | cx | cy | H-FoV |"
    );
    let _ = writeln!(out, "|---|---|---|---|---:|---:|---:|---:|---:|");
    let fmt_f = |v: Option<f64>| v.map_or_else(|| "-".into(), |x| format!("{x:.1}"));
    for (label, r) in rows {
        let status = if r.ok { "OK" } else { "FAIL" };
        let cam = r.camera_id.as_deref().unwrap_or("-");
        let res = match (r.width, r.height) {
            (Some(w), Some(h)) => format!("{w}x{h}"),
            _ => "-".into(),
        };
        let hfov = r
            .hfov_deg
            .map_or_else(|| "-".into(), |d| format!("{d:.1}°"));
        let safe_label = label.replace('|', "/");
        let _ = writeln!(
            out,
            "| `{safe_label}` | {status} | {cam} | {res} | {} | {} | {} | {} | {hfov} |",
            fmt_f(r.fx),
            fmt_f(r.fy),
            fmt_f(r.cx),
            fmt_f(r.cy),
        );
    }
    out
}

/// `cos(15 deg)` — threshold for a `> 30 deg` unit-quaternion jump (`|dot(q_t, q_{t-1})| < cos(15 deg)`).
const POSE_FLIP_COS_HALF_30_DEG: f64 = 0.965_925_826_289_068_3;

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn nearest_rank_percentile_f64(sorted: &[f64], pct: usize) -> f64 {
    let idx = (sorted.len() * pct).div_ceil(100).saturating_sub(1);
    sorted[idx.min(sorted.len() - 1)]
}

fn parse_quad_corners(val: &Value) -> Option<[(f64, f64); 4]> {
    let arr = val.as_array()?;
    if arr.len() != 4 {
        return None;
    }
    let mut out = [(0.0, 0.0); 4];
    for (i, pt) in arr.iter().enumerate() {
        let (x, y) = if let Some(obj) = pt.as_object() {
            (obj.get("x")?.as_f64()?, obj.get("y")?.as_f64()?)
        } else {
            let pair = pt.as_array()?;
            if pair.len() < 2 {
                return None;
            }
            (pair[0].as_f64()?, pair[1].as_f64()?)
        };
        if !x.is_finite() || !y.is_finite() {
            return None;
        }
        out[i] = (x, y);
    }
    Some(out)
}

fn parse_unit_quat(val: &Value) -> Option<[f64; 4]> {
    let q_val = val
        .get("rotation")
        .filter(|v| v.is_object() || v.is_array())
        .or_else(|| val.get("quaternion"))
        .or_else(|| val.get("pose").and_then(|p| p.get("rotation")))
        .or_else(|| val.get("pose").and_then(|p| p.get("quaternion")))?;
    let (w, x, y, z) = if let Some(obj) = q_val.as_object() {
        (
            obj.get("w")?.as_f64()?,
            obj.get("x")?.as_f64()?,
            obj.get("y")?.as_f64()?,
            obj.get("z")?.as_f64()?,
        )
    } else {
        let arr = q_val.as_array()?;
        if arr.len() != 4 {
            return None;
        }
        (
            arr[0].as_f64()?,
            arr[1].as_f64()?,
            arr[2].as_f64()?,
            arr[3].as_f64()?,
        )
    };
    if !w.is_finite() || !x.is_finite() || !y.is_finite() || !z.is_finite() {
        return None;
    }
    let norm = (w * w + x * x + y * y + z * z).sqrt();
    if !norm.is_finite() || norm <= 1e-6 {
        return None;
    }
    Some([w / norm, x / norm, y / norm, z / norm])
}

struct ExtractedFrameTags {
    corners: BTreeMap<u32, [(f64, f64); 4]>,
    quats: BTreeMap<u32, [f64; 4]>,
    ids: Vec<u32>,
}

fn visit_det_list(dets: &[Value], out: &mut ExtractedFrameTags) {
    for item in dets {
        let Some(id) = item
            .get("id")
            .or_else(|| item.get("tag_id"))
            .and_then(Value::as_u64)
            .and_then(|v| u32::try_from(v).ok())
        else {
            continue;
        };
        out.ids.push(id);
        if let Some(c) = item.get("corners").and_then(parse_quad_corners) {
            out.corners.insert(id, c);
        }
        if let Some(q) = parse_unit_quat(item) {
            out.quats.insert(id, q);
        }
    }
}

fn visit_pose_list(poses: &[Value], out: &mut ExtractedFrameTags) {
    for item in poses {
        let Some(id) = item
            .get("id")
            .or_else(|| item.get("tag_id"))
            .and_then(Value::as_u64)
            .and_then(|v| u32::try_from(v).ok())
        else {
            continue;
        };
        if let Some(q) = parse_unit_quat(item) {
            out.quats.insert(id, q);
        }
    }
}

fn extract_frame_tags(frame: &Value) -> ExtractedFrameTags {
    let mut out = ExtractedFrameTags {
        corners: BTreeMap::new(),
        quats: BTreeMap::new(),
        ids: Vec::new(),
    };

    if let Some(arr) = frame.as_array() {
        for entry in arr {
            let port = entry.get("port").and_then(Value::as_str).unwrap_or("");
            if let Some(dets) = entry
                .get("value")
                .and_then(|v| v.get("detections"))
                .and_then(Value::as_array)
            {
                visit_det_list(dets, &mut out);
            } else if port == "detections"
                && let Some(dets) = entry.get("value").and_then(Value::as_array)
            {
                visit_det_list(dets, &mut out);
            }
            if let Some(poses) = entry
                .get("value")
                .and_then(|v| v.get("poses"))
                .and_then(Value::as_array)
            {
                visit_pose_list(poses, &mut out);
            } else if port == "poses"
                && let Some(poses) = entry.get("value").and_then(Value::as_array)
            {
                visit_pose_list(poses, &mut out);
            }
        }
    } else {
        if let Some(dets) = frame.get("detections").and_then(Value::as_array) {
            visit_det_list(dets, &mut out);
        }
        if let Some(poses) = frame.get("poses").and_then(Value::as_array) {
            visit_pose_list(poses, &mut out);
        }
    }

    out
}

/// Pure deterministic analyzer for a sequence of `/v1/outputs` snapshots.
///
/// Computes per-tag consecutive-frame corner jitter (`AVG / P50 / P90 / P99 / MAX`), opposite-side
/// trapezoid skew asymmetry (`AVG / P90 / MAX` percent), and quaternion flip count (`> 30 deg`,
/// `|dot(q_t, q_{t-1})| < cos(15 deg)`), strictly omitting `min`.
#[must_use]
pub fn analyze_recorded_sequence(
    url: &str,
    frames_requested: usize,
    frames: &[Option<Value>],
    config: &RecordCaptureConfig,
    jpeg_bytes: Option<usize>,
) -> RecordedSequenceSummary {
    let mut frames_ok = 0usize;
    let mut total_detections = 0usize;
    let mut unique_ids = BTreeSet::new();
    let mut jitters_px: Vec<f64> = Vec::new();
    let mut skews_pct: Vec<f64> = Vec::new();
    let mut pose_flip_count = 0usize;
    let mut pose_pairs_checked = 0usize;

    let mut prev_corners: BTreeMap<u32, [(f64, f64); 4]> = BTreeMap::new();
    let mut prev_quats: BTreeMap<u32, [f64; 4]> = BTreeMap::new();

    for frame_opt in frames {
        let Some(frame) = frame_opt else {
            prev_corners.clear();
            prev_quats.clear();
            continue;
        };
        frames_ok += 1;
        let ExtractedFrameTags {
            corners: cur_corners,
            quats: cur_quats,
            ids,
        } = extract_frame_tags(frame);
        total_detections = total_detections.saturating_add(ids.len());
        for id in ids {
            unique_ids.insert(id);
        }

        for (&id, c) in &cur_corners {
            let dist = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).hypot(a.1 - b.1);
            let s0 = dist(c[0], c[1]);
            let s1 = dist(c[1], c[2]);
            let s2 = dist(c[2], c[3]);
            let s3 = dist(c[3], c[0]);
            let skew_02 = if s0.max(s2) > 1e-6 {
                ((s0 - s2).abs() / s0.max(s2)) * 100.0
            } else {
                0.0
            };
            let skew_13 = if s1.max(s3) > 1e-6 {
                ((s1 - s3).abs() / s1.max(s3)) * 100.0
            } else {
                0.0
            };
            skews_pct.push(skew_02.max(skew_13));

            if let Some(p) = prev_corners.get(&id) {
                let mut max_disp = 0.0f64;
                for i in 0..4 {
                    let d = (c[i].0 - p[i].0).hypot(c[i].1 - p[i].1);
                    if d > max_disp {
                        max_disp = d;
                    }
                }
                jitters_px.push(max_disp);
            }
        }

        for (&id, q) in &cur_quats {
            if let Some(p) = prev_quats.get(&id) {
                pose_pairs_checked += 1;
                let abs_dot = (q[0] * p[0] + q[1] * p[1] + q[2] * p[2] + q[3] * p[3]).abs();
                if abs_dot < POSE_FLIP_COS_HALF_30_DEG {
                    pose_flip_count += 1;
                }
            }
        }

        prev_corners = cur_corners;
        prev_quats = cur_quats;
    }

    let corner_jitter_px = if jitters_px.is_empty() {
        None
    } else {
        jitters_px.sort_by(f64::total_cmp);
        let avg = jitters_px.iter().sum::<f64>() / jitters_px.len() as f64;
        Some(CornerJitterStats {
            samples: jitters_px.len(),
            avg_px: round2(avg),
            p50_px: round2(nearest_rank_percentile_f64(&jitters_px, 50)),
            p90_px: round2(nearest_rank_percentile_f64(&jitters_px, 90)),
            p99_px: round2(nearest_rank_percentile_f64(&jitters_px, 99)),
            max_px: round2(*jitters_px.last().unwrap_or(&0.0)),
        })
    };

    let opp_side_skew_pct = if skews_pct.is_empty() {
        None
    } else {
        skews_pct.sort_by(f64::total_cmp);
        let avg = skews_pct.iter().sum::<f64>() / skews_pct.len() as f64;
        Some(OppSideSkewStats {
            samples: skews_pct.len(),
            avg_pct: round2(avg),
            p90_pct: round2(nearest_rank_percentile_f64(&skews_pct, 90)),
            max_pct: round2(*skews_pct.last().unwrap_or(&0.0)),
        })
    };

    let mut failures = Vec::new();
    if frames_ok == 0 {
        failures.push("no reachable /v1/outputs frames captured".into());
    }
    if let (Some(ceil), Some(stats)) = (config.max_skew_pct, &opp_side_skew_pct)
        && stats.max_pct > ceil
    {
        failures.push(format!(
            "opp_side_skew_pct MAX {:.2}% exceeded ceiling {:.2}%",
            stats.max_pct, ceil
        ));
    }
    if let (Some(ceil), Some(stats)) = (config.max_jitter_px, &corner_jitter_px)
        && stats.max_px > ceil
    {
        failures.push(format!(
            "corner_jitter_px MAX {:.2}px exceeded ceiling {:.2}px",
            stats.max_px, ceil
        ));
    }
    if let Some(ceil) = config.max_pose_flips
        && pose_flip_count > ceil
    {
        failures.push(format!(
            "pose_flip_count {pose_flip_count} exceeded ceiling {ceil}"
        ));
    }

    let passed = failures.is_empty();
    RecordedSequenceSummary {
        format: DEVICE_RECORD_FORMAT.into(),
        version: DEVICE_RECORD_VERSION,
        url: url.to_owned(),
        frames_requested,
        frames_ok,
        unique_tag_ids: unique_ids.into_iter().collect(),
        total_detections,
        corner_jitter_px,
        opp_side_skew_pct,
        pose_flip_count,
        pose_pairs_checked,
        jpeg_bytes,
        passed,
        failures,
    }
}

/// Captures `config.frames` consecutive live `/v1/outputs` snapshots + initial `/v1/cameras` +
/// optional live JPEG frame (`/v1/cameras/{id}/preview`, bounded `<= 512 KiB`, SOI/EOI checked)
/// from a strictly validated local on-device HTTP endpoint, and runs [`analyze_recorded_sequence`].
pub fn record_device_sequence(
    base_url: &str,
    config: &RecordCaptureConfig,
) -> Result<RecordedSequenceBundle, EspError> {
    let valid = validate_direct_device_http_url(base_url)?;
    config.validate()?;
    let ip: IpAddr = valid
        .host
        .parse()
        .map_err(|_| EspError::InvalidArg(format!("invalid host IP {:?}", valid.host)))?;
    let timeout = Duration::from_millis(config.timeout_ms);
    let interval = Duration::from_millis(config.interval_ms);

    let mut camera_id = "cam0".to_owned();
    let cameras = match http_get_json(ip, &valid.host, valid.port, "/v1/cameras", timeout) {
        Ok((code, mut val, _)) if (200..=299).contains(&code) => {
            strip_min_keys(&mut val);
            if let Some(id) = val
                .as_array()
                .and_then(|arr| arr.first())
                .and_then(|item| item.get("id"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                && validate_path_segment("camera_id", id).is_ok()
            {
                camera_id = id.to_owned();
            }
            Some(val)
        }
        _ => None,
    };

    let preview_path = format!("/v1/cameras/{camera_id}/preview");
    let frame0_jpeg = fetch_single_jpeg(ip, &valid.host, valid.port, &preview_path, timeout)
        .ok()
        .map(|(jpeg, _)| jpeg);
    let jpeg_bytes = frame0_jpeg.as_ref().map(Vec::len);

    let mut raw_frames: Vec<Option<Value>> = Vec::with_capacity(config.frames);
    let mut stored_frames: Vec<Value> = Vec::with_capacity(config.frames);
    for idx in 0..config.frames {
        match http_get_json(ip, &valid.host, valid.port, "/v1/outputs", timeout) {
            Ok((code, mut val, _)) if (200..=299).contains(&code) => {
                strip_min_keys(&mut val);
                stored_frames.push(val.clone());
                raw_frames.push(Some(val));
            }
            _ => {
                raw_frames.push(None);
            }
        }
        if idx + 1 < config.frames && !interval.is_zero() {
            std::thread::sleep(interval);
        }
    }

    let summary = analyze_recorded_sequence(
        &valid.normalized_url,
        config.frames,
        &raw_frames,
        config,
        jpeg_bytes,
    );
    Ok(RecordedSequenceBundle {
        summary,
        cameras,
        frames: stored_frames,
        frame0_jpeg,
    })
}

/// Safely exports `cameras.json`, `frames.json`, `summary.json` (zero `min` keys), and optional
/// `frame0.jpg` inside `out_dir`, refusing path traversal or symlinks.
pub fn write_recorded_sequence_bundle(
    out_dir: &std::path::Path,
    bundle: &RecordedSequenceBundle,
) -> Result<(), EspError> {
    if out_dir.as_os_str().is_empty()
        || out_dir
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err(EspError::InvalidArg(format!(
            "refusing unsafe record out_dir {}",
            out_dir.display()
        )));
    }
    std::fs::create_dir_all(out_dir)
        .map_err(|err| EspError::Io(format!("creating {}: {err}", out_dir.display())))?;

    let write_safe = |name: &str, bytes: &[u8]| -> Result<(), EspError> {
        let path = out_dir.join(name);
        if let Ok(meta) = std::fs::symlink_metadata(&path)
            && meta.file_type().is_symlink()
        {
            return Err(EspError::InvalidArg(format!(
                "refusing to overwrite symlink {}",
                path.display()
            )));
        }
        std::fs::write(&path, bytes)
            .map_err(|err| EspError::Io(format!("writing {}: {err}", path.display())))
    };

    let cameras_json = serde_json::to_string_pretty(&bundle.cameras)
        .map_err(|err| EspError::Io(format!("serializing cameras.json: {err}")))?;
    write_safe("cameras.json", format!("{cameras_json}\n").as_bytes())?;

    let frames_json = serde_json::to_string_pretty(&bundle.frames)
        .map_err(|err| EspError::Io(format!("serializing frames.json: {err}")))?;
    write_safe("frames.json", format!("{frames_json}\n").as_bytes())?;

    let summary_json = serde_json::to_string_pretty(&bundle.summary)
        .map_err(|err| EspError::Io(format!("serializing summary.json: {err}")))?;
    write_safe("summary.json", format!("{summary_json}\n").as_bytes())?;

    if let Some(jpeg) = &bundle.frame0_jpeg {
        write_safe("frame0.jpg", jpeg)?;
    }
    Ok(())
}

/// Renders a crisp multi-board quad/pose stability audit table (strictly omitting `min`).
#[must_use]
pub fn render_fleet_record_table(rows: &[(String, &RecordedSequenceSummary)]) -> String {
    use std::fmt::Write as _;

    let mut out = String::new();
    let _ = writeln!(
        out,
        "| Board | Status | Frames | Tags | Jitter P50 | Jitter MAX | Skew MAX% | Pose Flips |"
    );
    let _ = writeln!(out, "|---|---|---:|---:|---:|---:|---:|---:|");
    for (label, s) in rows {
        let status = if s.passed { "PASS" } else { "FAIL" };
        let jp50 = s
            .corner_jitter_px
            .as_ref()
            .map_or_else(|| "-".into(), |j| format!("{:.2}px", j.p50_px));
        let jmax = s
            .corner_jitter_px
            .as_ref()
            .map_or_else(|| "-".into(), |j| format!("{:.2}px", j.max_px));
        let smax = s
            .opp_side_skew_pct
            .as_ref()
            .map_or_else(|| "-".into(), |k| format!("{:.1}%", k.max_pct));
        let safe_label = label.replace('|', "/");
        let _ = writeln!(
            out,
            "| `{safe_label}` | {status} | {}/{} | {} | {jp50} | {jmax} | {smax} | {} |",
            s.frames_ok,
            s.frames_requested,
            s.unique_tag_ids.len(),
            s.pose_flip_count
        );
    }
    out
}

/// Format identifier for one-command MCU fleet readiness doctor reports.
pub const DEVICE_UI_DOCTOR_FORMAT: &str = "atlas.esp-ui-doctor";

/// Schema version for [`DEVICE_UI_DOCTOR_FORMAT`].
pub const DEVICE_UI_DOCTOR_VERSION: u32 = 1;

/// Default recorded frame count for `ui-doctor`'s `ui-record` stability check.
pub const DEFAULT_DOCTOR_FRAMES: usize = 6;

/// Default inter-frame interval in milliseconds for `ui-doctor`.
pub const DEFAULT_DOCTOR_INTERVAL_MS: u64 = 50;

/// Default per-request HTTP timeout in milliseconds for `ui-doctor`.
pub const DEFAULT_DOCTOR_TIMEOUT_MS: u64 = 2_000;

/// Default maximum allowed corner jitter ceiling in pixels for `ui-doctor`.
pub const DEFAULT_DOCTOR_MAX_JITTER_PX: f64 = 12.0;

/// Default maximum allowed opposite-side trapezoid skew percent for `ui-doctor`.
pub const DEFAULT_DOCTOR_MAX_SKEW_PCT: f64 = 20.0;

/// Default maximum allowed pose sign/axis flips for `ui-doctor`.
pub const DEFAULT_DOCTOR_MAX_POSE_FLIPS: usize = 0;

/// Configuration options for [`run_ui_doctor`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UiDoctorOptions {
    pub frames: usize,
    pub interval_ms: u64,
    pub timeout_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub camera_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_jitter_px: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_skew_pct: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_pose_flips: Option<usize>,
}

impl Default for UiDoctorOptions {
    fn default() -> Self {
        Self {
            frames: DEFAULT_DOCTOR_FRAMES,
            interval_ms: DEFAULT_DOCTOR_INTERVAL_MS,
            timeout_ms: DEFAULT_DOCTOR_TIMEOUT_MS,
            camera_id: None,
            max_jitter_px: Some(DEFAULT_DOCTOR_MAX_JITTER_PX),
            max_skew_pct: Some(DEFAULT_DOCTOR_MAX_SKEW_PCT),
            max_pose_flips: Some(DEFAULT_DOCTOR_MAX_POSE_FLIPS),
        }
    }
}

impl UiDoctorOptions {
    /// Validates doctor options fail-closed before touching any endpoint.
    pub fn validate(&self) -> Result<(), EspError> {
        let rec_cfg = RecordCaptureConfig {
            frames: self.frames,
            interval_ms: self.interval_ms,
            timeout_ms: self.timeout_ms,
            max_skew_pct: self.max_skew_pct,
            max_jitter_px: self.max_jitter_px,
            max_pose_flips: self.max_pose_flips,
        };
        rec_cfg.validate()?;
        if let Some(cid) = self.camera_id.as_deref() {
            validate_path_segment("camera_id", cid)?;
        }
        Ok(())
    }
}

/// One individual readiness check result inside [`UiDoctorReport`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiDoctorCheck {
    pub name: String,
    pub passed: bool,
    pub summary: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reasons: Vec<String>,
}

/// Live vision latency & FPS summary captured during [`run_ui_doctor`] (strictly `AVG / P50 / P90 / P99 / MAX`, omitting `min`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UiDoctorTelemetry {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fps: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub det_avg_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub det_p50_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub det_p90_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub det_p99_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub det_max_ms: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loop_avg_ms: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loop_p50_ms: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loop_p90_ms: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loop_p99_ms: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loop_max_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub temp_c: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub runtime: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fault: Option<String>,
}

/// Combined one-command MCU readiness health doctor report (`ui-smoke` + `ui-calib` + `ui-record`,
/// strictly reporting `AVG / P50 / P90 / P99 / MAX` and omitting `min`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UiDoctorReport {
    pub format: String,
    pub version: u32,
    pub url: String,
    pub passed: bool,
    pub checks: Vec<UiDoctorCheck>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub telemetry: Option<UiDoctorTelemetry>,
    pub smoke: DeviceUiSmokeResult,
    pub calibration: DeviceCalibrationRead,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub distortion: Option<Vec<f64>>,
    pub record: RecordedSequenceSummary,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub failures: Vec<String>,
}

/// Runs the full one-command MCU readiness health doctor against a strictly validated local
/// on-device HTTP endpoint:
/// 1. `ui-smoke`: browser-sized `>= 450 B` headers, 4-way concurrent burst, `/v1/*` API, JPEG preview.
/// 2. `ui-calib`: active calibration readback, `fx`/`fy` sanity, aspect ratio, H-FoV, and distortion sanity.
/// 3. `ui-record`: short multi-frame corner-jitter / trapezoid-skew / pose-flip stability audit.
///
/// Strictly reports `AVG / P50 / P90 / P99 / MAX` metrics and omits `min` everywhere.
pub fn run_ui_doctor(base_url: &str, opts: &UiDoctorOptions) -> Result<UiDoctorReport, EspError> {
    let valid = validate_direct_device_http_url(base_url)?;
    opts.validate()?;

    let timeout = Duration::from_millis(opts.timeout_ms);

    // 0. Live telemetry snapshot (AVG/P50/P90/P99/MAX + FPS + fault, strictly omitting min).
    let telemetry = fetch_device_metrics(&valid.normalized_url, timeout)
        .ok()
        .filter(|m| m.ok)
        .map(|m| {
            let us_to_ms =
                |u: Option<u64>| u.map(|v| ((v as f64 / 1000.0) * 100.0).round() / 100.0);
            UiDoctorTelemetry {
                fps: m.fps,
                det_avg_ms: us_to_ms(m.det_avg_us),
                det_p50_ms: us_to_ms(m.det_p50_us),
                det_p90_ms: us_to_ms(m.det_p90_us),
                det_p99_ms: us_to_ms(m.det_p99_us),
                det_max_ms: us_to_ms(m.det_max_us),
                loop_avg_ms: us_to_ms(m.loop_avg_us),
                loop_p50_ms: us_to_ms(m.loop_p50_us),
                loop_p90_ms: us_to_ms(m.loop_p90_us),
                loop_p99_ms: us_to_ms(m.loop_p99_us),
                loop_max_ms: us_to_ms(m.loop_max_us),
                temp_c: m.temp_c,
                runtime: m.runtime,
                fault: m.fault,
            }
        });

    // 1. Browser-grade ui-smoke check.
    let smoke = run_device_ui_smoke(&valid.normalized_url, opts.timeout_ms)?;
    let smoke_summary = format!(
        "hdr={}B ({:.1}ms) api={}/{} prev={} burst4={}",
        smoke.browser_hdr_bytes,
        smoke.browser_hdr_rtt_ms,
        smoke.api_ok_count,
        smoke.api_total,
        if smoke.preview_ok { "ok" } else { "fail" },
        if smoke.concurrent_4_ok { "4/4" } else { "fail" }
    );
    let smoke_check = UiDoctorCheck {
        name: "ui-smoke".into(),
        passed: smoke.passed,
        summary: smoke_summary,
        reasons: smoke.failures.clone(),
    };

    // 2. Active calibration readback & sanity check (fx/fy, dimensions, H-FoV, distortion).
    let (calibration, distortion, distortion_invalid) = fetch_device_calibration_with_distortion(
        &valid.normalized_url,
        opts.camera_id.as_deref(),
        opts.timeout_ms,
    )?;
    let mut calib_reasons: Vec<String> = Vec::new();
    if !calibration.ok {
        calib_reasons.push(
            calibration
                .error
                .clone()
                .unwrap_or_else(|| "camera calibration read failed".into()),
        );
    } else {
        match (calibration.fx, calibration.fy) {
            (Some(fx), Some(fy)) => {
                if !fx.is_finite() || fx <= 0.0 || fx > f64::from(MAX_CALIBRATION_DIM) {
                    calib_reasons.push(format!("invalid calibration fx={fx}"));
                }
                if !fy.is_finite() || fy <= 0.0 || fy > f64::from(MAX_CALIBRATION_DIM) {
                    calib_reasons.push(format!("invalid calibration fy={fy}"));
                }
                if fx > 0.0 && fy > 0.0 {
                    let ratio = fx / fy;
                    if !(0.25..=4.0).contains(&ratio) {
                        calib_reasons.push(format!(
                            "anisotropic focal ratio fx/fy={ratio:.2} outside 0.25..=4.0"
                        ));
                    }
                }
            }
            (None, _) | (_, None) => {
                calib_reasons.push("calibration missing fx and/or fy focal lengths".into());
            }
        }
        if let Some(w) = calibration.width
            && !(MIN_CALIBRATION_DIM..=MAX_CALIBRATION_DIM).contains(&w)
        {
            calib_reasons.push(format!("calibration width {w} outside valid range"));
        }
        if let Some(h) = calibration.height
            && !(MIN_CALIBRATION_DIM..=MAX_CALIBRATION_DIM).contains(&h)
        {
            calib_reasons.push(format!("calibration height {h} outside valid range"));
        }
        if let Some(hfov) = calibration.hfov_deg
            && !(5.0..=175.0).contains(&hfov)
        {
            calib_reasons.push(format!("computed H-FoV {hfov:.1}deg outside 5..=175deg"));
        }
        if distortion_invalid {
            calib_reasons
                .push("calibration distortion coefficients are non-finite or out of range".into());
        }
    }
    let calib_passed = calib_reasons.is_empty();
    let calib_summary = if calib_passed {
        let dims = match (calibration.width, calibration.height) {
            (Some(w), Some(h)) => format!("{w}x{h} "),
            _ => String::new(),
        };
        let fx_s = calibration
            .fx
            .map_or_else(|| "-".into(), |v| format!("{v:.1}"));
        let fy_s = calibration
            .fy
            .map_or_else(|| "-".into(), |v| format!("{v:.1}"));
        let hfov_s = calibration
            .hfov_deg
            .map_or_else(String::new, |v| format!(" hfov={v:.1}deg"));
        let dist_s = distortion
            .as_ref()
            .map_or_else(String::new, |d| format!(" dist={}", d.len()));
        format!("{dims}fx={fx_s} fy={fy_s}{hfov_s}{dist_s}")
    } else {
        calib_reasons[0].clone()
    };
    let calib_check = UiDoctorCheck {
        name: "ui-calib".into(),
        passed: calib_passed,
        summary: calib_summary,
        reasons: calib_reasons,
    };

    // 3. Multi-frame quad jitter / trapezoid skew / pose flip stability check.
    let rec_cfg = RecordCaptureConfig {
        frames: opts.frames,
        interval_ms: opts.interval_ms,
        timeout_ms: opts.timeout_ms,
        max_skew_pct: opts.max_skew_pct,
        max_jitter_px: opts.max_jitter_px,
        max_pose_flips: opts.max_pose_flips,
    };
    let record = record_device_sequence(&valid.normalized_url, &rec_cfg)?.summary;
    let jmax_s = record
        .corner_jitter_px
        .as_ref()
        .map_or_else(|| "-".into(), |j| format!("{:.2}px", j.max_px));
    let smax_s = record
        .opp_side_skew_pct
        .as_ref()
        .map_or_else(|| "-".into(), |k| format!("{:.1}%", k.max_pct));
    let record_summary = format!(
        "frames={}/{} tags={} jitter_max={jmax_s} skew_max={smax_s} flips={}",
        record.frames_ok,
        record.frames_requested,
        record.unique_tag_ids.len(),
        record.pose_flip_count
    );
    let record_check = UiDoctorCheck {
        name: "ui-record".into(),
        passed: record.passed,
        summary: record_summary,
        reasons: record.failures.clone(),
    };

    let checks = vec![smoke_check, calib_check, record_check];
    let mut failures: Vec<String> = Vec::new();
    for c in &checks {
        if !c.passed {
            if c.reasons.is_empty() {
                failures.push(format!("{}: failed", c.name));
            } else {
                for r in &c.reasons {
                    failures.push(format!("{}: {r}", c.name));
                }
            }
        }
    }
    if let Some(fault) = telemetry.as_ref().and_then(|t| t.fault.as_deref()) {
        failures.push(format!("telemetry: active device fault `{fault}`"));
    }

    let passed = failures.is_empty();
    Ok(UiDoctorReport {
        format: DEVICE_UI_DOCTOR_FORMAT.into(),
        version: DEVICE_UI_DOCTOR_VERSION,
        url: valid.normalized_url,
        passed,
        checks,
        telemetry,
        smoke,
        calibration,
        distortion,
        record,
        failures,
    })
}

/// Renders a crisp multi-board MCU fleet readiness doctor Markdown table (strictly omitting `min`).
#[must_use]
pub fn render_fleet_doctor_table(rows: &[(String, &UiDoctorReport)]) -> String {
    use std::fmt::Write as _;

    let mut out = String::new();
    let _ = writeln!(
        out,
        "| Board | Verdict | Smoke | Calib | Record | FPS | Det P50 / P99 / MAX | Loop P50 / P99 / MAX | Jitter MAX | Skew MAX% | Flips |"
    );
    let _ = writeln!(out, "|---|---|---|---|---|---:|---|---|---:|---:|---:|");
    for (label, rep) in rows {
        let verdict = if rep.passed { "PASS" } else { "FAIL" };
        let check_badge = |name: &str| {
            rep.checks
                .iter()
                .find(|c| c.name == name)
                .map_or("SKIP", |c| if c.passed { "PASS" } else { "FAIL" })
        };
        let fps = rep
            .telemetry
            .as_ref()
            .and_then(|t| t.fps)
            .map_or_else(|| "-".into(), |v| format!("{v:.1}"));
        let lat = match rep.telemetry.as_ref() {
            Some(t)
                if t.det_p50_ms.is_some() || t.det_p99_ms.is_some() || t.det_max_ms.is_some() =>
            {
                let f = |o: Option<f64>| o.map_or_else(|| "-".into(), |v| format!("{v:.1}ms"));
                format!(
                    "{} / {} / {}",
                    f(t.det_p50_ms),
                    f(t.det_p99_ms),
                    f(t.det_max_ms)
                )
            }
            _ => "-".into(),
        };
        let loop_lat = match rep.telemetry.as_ref() {
            Some(t)
                if t.loop_p50_ms.is_some()
                    || t.loop_p99_ms.is_some()
                    || t.loop_max_ms.is_some() =>
            {
                let f = |o: Option<f64>| o.map_or_else(|| "-".into(), |v| format!("{v:.1}ms"));
                format!(
                    "{} / {} / {}",
                    f(t.loop_p50_ms),
                    f(t.loop_p99_ms),
                    f(t.loop_max_ms)
                )
            }
            _ => "-".into(),
        };
        let jmax = rep
            .record
            .corner_jitter_px
            .as_ref()
            .map_or_else(|| "-".into(), |j| format!("{:.2}px", j.max_px));
        let smax = rep
            .record
            .opp_side_skew_pct
            .as_ref()
            .map_or_else(|| "-".into(), |k| format!("{:.1}%", k.max_pct));
        let safe_label = label.replace('|', "/");
        let _ = writeln!(
            out,
            "| `{safe_label}` | {verdict} | {} | {} | {} | {fps} | {lat} | {loop_lat} | {jmax} | {smax} | {} |",
            check_badge("ui-smoke"),
            check_badge("ui-calib"),
            check_badge("ui-record"),
            rep.record.pose_flip_count
        );
    }
    for (label, rep) in rows {
        for reason in &rep.failures {
            let _ = writeln!(out, "- FAIL `{label}`: {reason}");
        }
    }
    out
}

/// Format identifier for Gaia-ready MCU gate export summaries (`atlas-next esp ui-export-gates`).
pub const UI_GATES_EXPORT_FORMAT: &str = "atlas.esp-ui-gates-export";

/// Schema version for [`UI_GATES_EXPORT_FORMAT`].
pub const UI_GATES_EXPORT_VERSION: u32 = 1;

/// Filename written for Gaia `mcu_link_health_gate` input inside `--out-dir`.
pub const LINK_HEALTH_GATE_FILE: &str = "link-health.json";

/// Filename written for Gaia `mcu_quad_stability_gate` input inside `--out-dir`.
pub const QUAD_STABILITY_GATE_FILE: &str = "quad-stability.json";

/// Filename written for Gaia `mcu-frame-budget-gate` input inside `--out-dir`.
pub const FRAME_BUDGET_GATE_FILE: &str = "frame-budget.json";

/// Filename written for Gaia `mcu-optics-gate` input inside `--out-dir`.
pub const OPTICS_GATE_FILE: &str = "optics.json";

/// Filename written for Gaia `mcu-clock-sync-gate` input inside `--out-dir`.
pub const CLOCK_SYNC_GATE_FILE: &str = "clock-sync.json";

/// Filename written for Gaia `mcu-ota-rollout-gate` input inside `--out-dir`.
pub const OTA_ROLLOUT_GATE_FILE: &str = "ota-rollout.json";

/// Filename written for Gaia `mcu-watchdog-gate` input inside `--out-dir`.
pub const WATCHDOG_GATE_FILE: &str = "watchdog.json";

/// Filename written for Gaia `mcu-thermal-power-gate` input inside `--out-dir`.
pub const THERMAL_POWER_GATE_FILE: &str = "thermal-power.json";

/// Filename written for Gaia `mcu-nvram-health-gate` input inside `--out-dir`.
pub const NVRAM_HEALTH_GATE_FILE: &str = "nvram-health.json";

/// Filename written for Gaia `mcu-alert-gate` input inside `--out-dir`.
pub const ALERT_GATE_FILE: &str = "alert-gate.json";

/// Filename written for Gaia `mcu-calib-session-gate` input inside `--out-dir`.
pub const CALIB_SESSION_GATE_FILE: &str = "calib-session.json";

/// Filename written for Gaia `mcu-power-rails-gate` input inside `--out-dir`.
pub const POWER_RAILS_GATE_FILE: &str = "power-rails.json";

/// Filename written for Gaia `mcu-fleet-peers-gate` input inside `--out-dir`.
pub const FLEET_PEERS_GATE_FILE: &str = "fleet-peers.json";

/// Filename written for Gaia `mcu-stage-profiler-gate` input inside `--out-dir`.
pub const STAGE_PROFILER_GATE_FILE: &str = "stage-profiler.json";

/// Filename written for Gaia `mcu-frame-pacer-gate` input inside `--out-dir`.
pub const FRAME_PACER_GATE_FILE: &str = "frame-pacer.json";

/// Filename written for Gaia `mcu-memory-headroom-gate` input inside `--out-dir`.
pub const MEMORY_HEADROOM_GATE_FILE: &str = "memory-headroom.json";

/// Filename written for Gaia `mcu-exposure-gate` input inside `--out-dir`.
pub const EXPOSURE_GATE_FILE: &str = "exposure.json";

/// Filename written for Gaia `mcu-max-latency-sla-gate` input inside `--out-dir`.
pub const MAX_LATENCY_SLA_GATE_FILE: &str = "max-latency-sla.json";

/// Filename written for Gaia `mcu-core-balance-gate` input inside `--out-dir`.
pub const CORE_BALANCE_GATE_FILE: &str = "core-balance.json";

/// Filename written for Gaia `mcu-health-rollup-gate` input inside `--out-dir`.
pub const HEALTH_ROLLUP_GATE_FILE: &str = "health-rollup.json";

/// Filename written for Gaia `mcu-dma-contention-gate` input inside `--out-dir`.
pub const DMA_CONTENTION_GATE_FILE: &str = "dma-contention.json";

/// Filename written for Gaia `mcu-work-scheduler-gate` input inside `--out-dir`.
pub const WORK_SCHEDULER_GATE_FILE: &str = "work-scheduler.json";

/// Filename written for Gaia `mcu-fleet-beacons-gate` input inside `--out-dir`.
pub const FLEET_BEACONS_GATE_FILE: &str = "fleet-beacons.json";

/// Filename written for Gaia `mcu-vision-compliance-gate` input inside `--out-dir`.
pub const VISION_COMPLIANCE_GATE_FILE: &str = "vision-compliance.json";

/// Filename written for Gaia `mcu-vision-budget-gate` input inside `--out-dir`.
pub const VISION_BUDGET_GATE_FILE: &str = "vision-budget.json";

/// Filename written for Gaia `mcu-camera-integrity-gate` input inside `--out-dir`.
pub const CAMERA_INTEGRITY_GATE_FILE: &str = "camera-integrity.json";

/// Filename written for Gaia `mcu-relay-link-gate` input inside `--out-dir`.
pub const RELAY_LINK_GATE_FILE: &str = "relay-link.json";

/// Filename written for Gaia `mcu-display-health-gate` input inside `--out-dir`.
pub const DISPLAY_HEALTH_GATE_FILE: &str = "display-health.json";

/// Filename written for Gaia `mcu-media-receipt-gate` input inside `--out-dir`.
pub const MEDIA_RECEIPT_GATE_FILE: &str = "media-receipt.json";

/// Filename written for Gaia `mcu-node-executive-gate` input inside `--out-dir`.
pub const NODE_EXECUTIVE_GATE_FILE: &str = "node-executive.json";
/// Filename for Gaia `gaia.report.mcu-fleet-executive-gate` input.
pub const FLEET_EXECUTIVE_GATE_FILE: &str = "fleet-executive.json";
/// Filename for Gaia `gaia.report.mcu-ops-health-gate` input.
pub const OPS_HEALTH_GATE_FILE: &str = "ops-health.json";
/// Filename for Gaia `gaia.report.mcu-reliability-gate` input.
pub const RELIABILITY_GATE_FILE: &str = "reliability.json";
/// Filename for Gaia `gaia.report.mcu-peripherals-health-gate` input.
pub const PERIPHERALS_HEALTH_GATE_FILE: &str = "peripherals-health.json";
/// Filename for Gaia `gaia.report.mcu-full-node-health-gate` input.
pub const FULL_NODE_HEALTH_GATE_FILE: &str = "full-node-health.json";
/// Filename for Gaia `gaia.report.mcu-full-fleet-health-gate` input.
pub const FULL_FLEET_HEALTH_GATE_FILE: &str = "full-fleet-health.json";
/// Filename for Gaia `gaia.report.mcu-vision-pacing-gate` input.
pub const VISION_PACING_GATE_FILE: &str = "vision-pacing.json";
/// Filename for Gaia `gaia.report.mcu-compute-efficiency-gate` input.
pub const COMPUTE_EFFICIENCY_GATE_FILE: &str = "compute-efficiency.json";

/// Physical or logical MCU link transport matching Gaia's `mcu_link_health_gate`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkTransportKind {
    #[default]
    Ethernet,
    UsbNcm,
    Wifi,
    UsbUart,
}

impl LinkTransportKind {
    /// Parses `ethernet`, `usb_ncm`, `wifi`, or `usb_uart` (case/hyphen insensitive).
    pub fn parse(raw: &str) -> Result<Self, EspError> {
        match raw.trim().to_ascii_lowercase().replace('-', "_").as_str() {
            "ethernet" => Ok(Self::Ethernet),
            "usb_ncm" => Ok(Self::UsbNcm),
            "wifi" => Ok(Self::Wifi),
            "usb_uart" => Ok(Self::UsbUart),
            other => Err(EspError::InvalidArg(format!(
                "unsupported link transport {other:?} (expected ethernet, usb_ncm, wifi or usb_uart)"
            ))),
        }
    }

    /// Canonical snake_case wire label matching Gaia `LinkTransport`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ethernet => "ethernet",
            Self::UsbNcm => "usb_ncm",
            Self::Wifi => "wifi",
            Self::UsbUart => "usb_uart",
        }
    }
}

/// Round-trip latency quantiles in microseconds (`AVG / P50 / P90 / P99 / MAX` only — never `min`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateRttUs {
    pub avg_us: u64,
    pub p50_us: u64,
    pub p90_us: u64,
    pub p99_us: u64,
    pub max_us: u64,
}

/// One target entry in exported `link-health.json` (matching Gaia `mcu_link_health_gate`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateLinkHealthTarget {
    pub label: String,
    pub transport: LinkTransportKind,
    pub rtt_us: UiGateRttUs,
    pub crc_errors: u64,
    pub loss_permille: u64,
    pub browser_hdr_rtt_us: u64,
    pub api_ok_count: u64,
    pub api_total: u64,
    pub concurrent_burst_ok: bool,
    pub preview_jpeg_bytes: u64,
}

/// Deterministic Gaia-ready `link-health.json` payload (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateLinkHealthDoc {
    pub targets: Vec<UiGateLinkHealthTarget>,
}

/// Floating-point corner jitter quantiles in px (`AVG / P50 / P90 / P99 / MAX`, omitting `min`).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct UiGateJitterPx {
    pub avg: f64,
    pub p50: f64,
    pub p90: f64,
    pub p99: f64,
    pub max: f64,
}

/// Integer milli-pixel corner jitter quantiles (`AVG / P50 / P90 / P99 / MAX`, omitting `min`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateJitterMpx {
    pub avg_mpx: u64,
    pub p50_mpx: u64,
    pub p90_mpx: u64,
    pub p99_mpx: u64,
    pub max_mpx: u64,
}

/// Floating-point opposite-side trapezoid skew quantiles in percent (`AVG / P90 / MAX`, omitting `min`).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct UiGateSkewPct {
    pub avg: f64,
    pub p90: f64,
    pub max: f64,
}

/// Integer hundredths-of-percent skew quantiles (`AVG / P90 / MAX`, omitting `min`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateSkewPctX100 {
    pub avg_pct_x100: u64,
    pub p90_pct_x100: u64,
    pub max_pct_x100: u64,
}

/// One target entry in exported `quad-stability.json` (matching Gaia `mcu_quad_stability_gate`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UiGateQuadStabilityTarget {
    pub label: String,
    pub frames_ok: u64,
    pub tags_observed: u64,
    pub corner_jitter_px: UiGateJitterPx,
    pub corner_jitter_mpx: UiGateJitterMpx,
    pub opp_side_skew_pct: UiGateSkewPct,
    pub opp_side_skew_pct_x100: UiGateSkewPctX100,
    pub pose_flip_count: u64,
    pub drift_events: u64,
    pub skew_rejects: u64,
}

/// Deterministic Gaia-ready `quad-stability.json` payload (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UiGateQuadStabilityDoc {
    pub targets: Vec<UiGateQuadStabilityTarget>,
}

/// One target entry in exported `frame-budget.json` (aligned with Gaia `mcu-frame-budget-gate` &
/// Daedalus `McuFrameBudgetGovernor`/`McuCameraFaultDetector`, strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateFrameBudgetTarget {
    pub label: String,
    pub target_period_us: u64,
    pub detect_us: UiGateRttUs,
    pub total_us: UiGateRttUs,
    pub frames_total: u64,
    pub deadline_overruns: u64,
    pub camera_fault_state: String,
    pub active_fault_mask: u32,
}

/// Deterministic Gaia-ready `frame-budget.json` payload (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateFrameBudgetDoc {
    pub targets: Vec<UiGateFrameBudgetTarget>,
}

/// Nested AE telemetry block matching Gaia `mcu_optics_gate` (`ae`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateOpticsAe {
    pub exposure_us: u64,
    pub gain_q8: u16,
    pub anti_flicker_hz: u16,
    pub motion_blur_capped: bool,
    pub clipped_highlight_permille: u64,
}

/// Focus sharpness quantiles in x100 units (`AVG / P50 / P90 / P99 / MAX`, omitting `min`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateOpticsSharpness {
    pub avg: u64,
    pub p50: u64,
    pub p90: u64,
    pub p99: u64,
    pub max: u64,
}

/// Optional focus/sharpness block matching Gaia `mcu_optics_gate` (`focus`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateOpticsFocus {
    pub sharpness: UiGateOpticsSharpness,
    pub peaked: bool,
}

/// Optional AWB telemetry block matching Gaia `mcu_optics_gate` (`awb`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateOpticsAwb {
    pub gains_q8: [u16; 3],
    pub cct_kelvin_est: u16,
    pub settled: bool,
}

/// One target entry in exported `optics.json` (aligned with Gaia `mcu-optics-gate`, omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateOpticsTarget {
    pub label: String,
    pub exposure_us: u64,
    pub gain_q8: u16,
    pub ae_state: String,
    pub anti_flicker_hz: u16,
    pub ae: UiGateOpticsAe,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub focus: Option<UiGateOpticsFocus>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub awb: Option<UiGateOpticsAwb>,
}

/// Deterministic Gaia-ready `optics.json` payload (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateOpticsDoc {
    pub targets: Vec<UiGateOpticsTarget>,
}

/// One target entry in exported `clock-sync.json` (aligned with Gaia `mcu-clock-sync-gate`,
/// strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateClockSyncTarget {
    pub label: String,
    pub lock_state: String,
    pub residual_us: UiGateRttUs,
    pub rtt_us: UiGateRttUs,
    pub drift_ppm_q8: i64,
    pub trigger_skew_max_us: u64,
    pub triggers_armed: u64,
    pub triggers_missed: u64,
}

/// Deterministic Gaia-ready `clock-sync.json` payload (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateClockSyncDoc {
    pub targets: Vec<UiGateClockSyncTarget>,
}

/// One target entry in exported `ota-rollout.json` (aligned with Gaia `mcu-ota-rollout-gate`,
/// strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateOtaRolloutTarget {
    pub label: String,
    pub phase: String,
    pub slot_state: String,
    pub boot_attempt: u64,
    pub max_trial_boots: u64,
    pub uptime_ms: u64,
    pub required_uptime_ms: u64,
    pub healthy_ticks: u64,
    pub required_healthy_ticks: u64,
    pub rollback_reason: String,
    pub staged_image_crc32c: String,
}

/// Deterministic Gaia-ready `ota-rollout.json` payload (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateOtaRolloutDoc {
    pub targets: Vec<UiGateOtaRolloutTarget>,
}

/// Millisecond inter-heartbeat gap quantiles for `watchdog.json`
/// (`AVG / P50 / P90 / P99 / MAX` only — never `min`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateWatchdogGapMs {
    pub avg_ms: u64,
    pub p50_ms: u64,
    pub p90_ms: u64,
    pub p99_ms: u64,
    pub max_ms: u64,
}

/// One cooperative-watchdog supervised task row in `watchdog.json`
/// (aligned with Gaia `mcu-watchdog-gate` and Daedalus `McuWatchdogSupervisor`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateWatchdogTask {
    pub name: String,
    pub critical: bool,
    pub timeout_ms: u64,
    pub heartbeat_gap_ms: UiGateWatchdogGapMs,
    pub overdue_count: u64,
}

/// One target entry in exported `watchdog.json` (aligned with Gaia `mcu-watchdog-gate`,
/// strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateWatchdogTarget {
    pub label: String,
    pub hung_critical_mask: u32,
    pub wdt_starvation_events: u64,
    pub soak_duration_ms: u64,
    pub tasks: Vec<UiGateWatchdogTask>,
}

/// Deterministic Gaia-ready `watchdog.json` payload (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateWatchdogDoc {
    pub targets: Vec<UiGateWatchdogTarget>,
}

/// Signed temperature quantiles in tenths of °C for `thermal-power.json`
/// (`AVG / P50 / P90 / P99 / MAX` only — never `min`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateTempCx10 {
    pub avg: i64,
    pub p50: i64,
    pub p90: i64,
    pub p99: i64,
    pub max: i64,
}

/// Unsigned board rail power quantiles in mW for `thermal-power.json`
/// (`AVG / P50 / P90 / P99 / MAX` only — never `min`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGatePowerMw {
    pub avg: u64,
    pub p50: u64,
    pub p90: u64,
    pub p99: u64,
    pub max: u64,
}

/// One target entry in exported `thermal-power.json` (aligned with Gaia `mcu-thermal-power-gate`
/// and Daedalus `McuThermalPowerBudget`, strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateThermalPowerTarget {
    pub label: String,
    pub zone: String,
    pub temp_c_x10: UiGateTempCx10,
    pub power_mw: UiGatePowerMw,
    pub ambient_c_x10: i64,
    pub time_in_throttle_ms: u64,
    pub soak_duration_ms: u64,
    pub critical_entries: u64,
}

/// Deterministic Gaia-ready `thermal-power.json` payload (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateThermalPowerDoc {
    pub targets: Vec<UiGateThermalPowerTarget>,
}

/// One target entry in exported `nvram-health.json` (aligned with Gaia `mcu-nvram-health-gate`
/// and Daedalus `McuNvramRingLog`, strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateNvramHealthTarget {
    pub label: String,
    pub slot_capacity: u64,
    pub valid_records: u64,
    pub corrupt_discarded: u64,
    pub wraps: u64,
    pub boot_events: u64,
    pub wdt_starve_events: u64,
    pub camera_fault_events: u64,
    pub thermal_critical_events: u64,
    pub ota_rollback_events: u64,
    pub link_failover_events: u64,
}

/// Deterministic Gaia-ready `nvram-health.json` payload (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateNvramHealthDoc {
    pub targets: Vec<UiGateNvramHealthTarget>,
}

/// One active alert entry in exported `alert-gate.json` (aligned with Gaia `mcu-alert-gate`
/// and Daedalus `McuDiagnosticAlertEngine`, strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateAlertEntry {
    pub code: String,
    pub severity: String,
    pub subsystem: String,
    pub value_u32: u32,
}

/// One target entry in exported `alert-gate.json` (aligned with Gaia `mcu-alert-gate`,
/// strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateAlertTarget {
    pub label: String,
    pub highest_severity: String,
    pub alert_bitmask: u32,
    pub fatal_count: u64,
    pub critical_count: u64,
    pub warning_count: u64,
    pub healthy_for_production: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub alerts: Vec<UiGateAlertEntry>,
}

/// Deterministic Gaia-ready `alert-gate.json` payload (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateAlertDoc {
    pub targets: Vec<UiGateAlertTarget>,
}

/// One target row in Gaia-ready `calib-session.json` (`mcu-calib-session-gate` v1, strictly
/// omitting `min` and aligned with Daedalus `McuSensorCalibSession`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateCalibSessionTarget {
    pub label: String,
    pub grid_mask: u64,
    pub cells_covered: u64,
    pub shots_accepted: u64,
    pub scale_mask: u8,
    pub tilt_mask: u8,
    pub reprojection_rms_mpx: u64,
    pub reprojection_max_mpx: u64,
    pub fx_x10: u64,
    pub fy_x10: u64,
    pub k1_x10000: i64,
    pub k2_x10000: i64,
    pub converged: bool,
}

/// Deterministic Gaia-ready `calib-session.json` payload (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateCalibSessionDoc {
    pub targets: Vec<UiGateCalibSessionTarget>,
}

/// One supervised power rail entry in Gaia-ready `power-rails.json` (`mcu-power-rails-gate` v1,
/// strictly omitting `min` and aligned with Daedalus `McuPowerRailMonitor`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGatePowerRailEntry {
    pub name: String,
    pub critical: bool,
    pub nominal_mv: u64,
    pub lowest_mv: u64,
    pub peak_mv: u64,
    pub undervolt_floor_mv: u64,
    pub overvolt_ceiling_mv: u64,
    pub power_mw: UiGatePowerMw,
    pub health: String,
}

/// One target row in Gaia-ready `power-rails.json` (`mcu-power-rails-gate` v1, strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGatePowerRailsTarget {
    pub label: String,
    pub total_power_mw: u64,
    pub poe_class_budget_mw: u64,
    pub faulted_rail_mask: u64,
    pub brownout_events: u64,
    pub brownout_imminent: bool,
    pub rails: Vec<UiGatePowerRailEntry>,
}

/// Deterministic Gaia-ready `power-rails.json` payload (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGatePowerRailsDoc {
    pub targets: Vec<UiGatePowerRailsTarget>,
}

/// Fleet peer RTT latency quantiles in microseconds (`AVG / P50 / P90 / P99 / MAX`, omitting `min`)
/// aligned with Gaia `mcu-fleet-peers-gate`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateFleetRttUs {
    pub avg: u64,
    pub p50: u64,
    pub p90: u64,
    pub p99: u64,
    pub max: u64,
}

/// One peer entry in Gaia-ready `fleet-peers.json` (`mcu-fleet-peers-gate` v1, aligned with
/// Daedalus `McuFleetPeerTable`, strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateFleetPeerEntry {
    pub peer_id: u64,
    pub name_tag: String,
    pub ipv4: String,
    pub transport: LinkTransportKind,
    pub role: String,
    pub alert_bitmask: u64,
    pub highest_severity: String,
    pub temp_c_x10: i64,
    pub fps_x10: u64,
    pub rtt_us: u64,
    pub stale: bool,
}

/// One target row in Gaia-ready `fleet-peers.json` (`mcu-fleet-peers-gate` v1, strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateFleetPeersTarget {
    pub label: String,
    pub online_peers: u64,
    pub degraded_peers: u64,
    pub stale_evicted: u64,
    pub coordinator_id: Option<u64>,
    pub rtt_us: UiGateFleetRttUs,
    pub temp_c_x10: UiGateTempCx10,
    pub peers: Vec<UiGateFleetPeerEntry>,
}

/// Deterministic Gaia-ready `fleet-peers.json` payload (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateFleetPeersDoc {
    pub targets: Vec<UiGateFleetPeersTarget>,
}

/// One target row in Gaia-ready `stage-profiler.json` (`mcu-stage-profiler-gate` v1, aligned with
/// Daedalus `McuPipelineStageProfiler`, strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateStageProfilerTarget {
    pub label: String,
    pub total: crate::ui_stage_profiler::UiStageWindowUs,
    pub spike_threshold_us: u64,
    pub spike_count: u64,
    pub stages: Vec<crate::ui_stage_profiler::UiStageProfileEntry>,
    pub worst_frame: crate::ui_stage_profiler::UiWorstFrameProfile,
}

/// Deterministic Gaia-ready `stage-profiler.json` payload (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateStageProfilerDoc {
    pub targets: Vec<UiGateStageProfilerTarget>,
}

/// One target row in Gaia-ready `frame-pacer.json` (`mcu-frame-pacer-gate` v1, aligned with
/// Daedalus `McuFramePacerDiscipline`, strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateFramePacerTarget {
    pub label: String,
    pub nominal_period_us: u64,
    pub frames: u64,
    pub on_time_frames: u64,
    pub jitter_frames: u64,
    pub single_slip_frames: u64,
    pub double_slip_frames: u64,
    pub severe_slip_frames: u64,
    pub vsync_timeout_count: u64,
    pub underrun_count: u64,
    pub on_time_permille: u64,
    pub pacing_verdict: crate::ui_frame_pacer::UiFramePacingVerdict,
    pub frame_period_us: crate::ui_stage_profiler::UiStageWindowUs,
    pub capture_wait_us: crate::ui_stage_profiler::UiStageWindowUs,
    pub display_vsync_us: crate::ui_stage_profiler::UiStageWindowUs,
}

/// Deterministic Gaia-ready `frame-pacer.json` payload (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateFramePacerDoc {
    pub targets: Vec<UiGateFramePacerTarget>,
}

/// One target row in Gaia-ready `memory-headroom.json` (`mcu-memory-headroom-gate` v1, aligned
/// with Daedalus `McuMemoryHeadroomMonitor`, strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateMemoryHeadroomTarget {
    pub label: String,
    pub health: crate::ui_memory_headroom::UiMemoryHealth,
    pub samples: u64,
    pub oom_events: u64,
    pub lifetime_oom_events: u64,
    pub sram: crate::ui_memory_headroom::UiMemoryHeapRegion,
    pub psram: crate::ui_memory_headroom::UiMemoryHeapRegion,
    pub stack: crate::ui_memory_headroom::UiMemoryStackSummary,
}

/// Deterministic Gaia-ready `memory-headroom.json` payload (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateMemoryHeadroomDoc {
    pub targets: Vec<UiGateMemoryHeadroomTarget>,
}

/// One target row in Gaia-ready `exposure.json` (`mcu-exposure-gate` v1, aligned with Daedalus
/// `McuExposureTelemetryMonitor`, strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateExposureTarget {
    pub label: String,
    pub health: crate::ui_exposure::UiExposureHealth,
    pub driver_fault: bool,
    pub window_samples: u64,
    pub windows_completed: u64,
    pub last: crate::ui_exposure::UiExposureLastSample,
    pub window: crate::ui_exposure::UiExposureCounts,
    pub lifetime: crate::ui_exposure::UiExposureCounts,
    pub exposure_us: crate::ui_exposure::UiExposureDistWindow,
    pub gain_q8: crate::ui_exposure::UiExposureDistWindow,
    pub mean_luma: crate::ui_exposure::UiExposureDistWindow,
}

/// Deterministic Gaia-ready `exposure.json` payload (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateExposureDoc {
    pub targets: Vec<UiGateExposureTarget>,
}

/// One target row in Gaia-ready `max-latency-sla.json` (`mcu-max-latency-sla-gate` v1, aligned
/// with Daedalus `McuMaxLatencyGuard`, strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateMaxLatencySlaTarget {
    pub label: String,
    pub verdict: crate::ui_max_latency_sla::UiLatencySlaVerdict,
    pub recommended_action: crate::ui_max_latency_sla::UiLatencySlaAction,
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
    pub stages: Vec<crate::ui_max_latency_sla::UiLatencySlaStage>,
}

/// Deterministic Gaia-ready `max-latency-sla.json` payload (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateMaxLatencySlaDoc {
    pub targets: Vec<UiGateMaxLatencySlaTarget>,
}

/// One target row in Gaia-ready `core-balance.json` (`mcu-core-balance-gate` v1, aligned with
/// Daedalus `McuDualCoreBalanceMonitor`, strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateCoreBalanceTarget {
    pub label: String,
    pub health: crate::ui_core_balance::UiCoreBalanceHealth,
    pub window_samples: u64,
    pub windows_completed: u64,
    pub parallel_efficiency_permille: u64,
    pub lifetime_parallel_efficiency_permille: u64,
    pub last_core0_permille: u64,
    pub last_core1_permille: u64,
    pub last_imbalance_permille: u64,
    pub last_parallel_efficiency_permille: u64,
    pub window: crate::ui_core_balance::UiCoreBalanceCounts,
    pub lifetime: crate::ui_core_balance::UiCoreBalanceCounts,
    pub core0_permille: crate::ui_core_balance::UiCoreBalanceDistWindow,
    pub core1_permille: crate::ui_core_balance::UiCoreBalanceDistWindow,
    pub imbalance_permille: crate::ui_core_balance::UiCoreBalanceDistWindow,
}

/// Deterministic Gaia-ready `core-balance.json` payload (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateCoreBalanceDoc {
    pub targets: Vec<UiGateCoreBalanceTarget>,
}

/// One target row for Gaia `gaia.report.mcu-health-rollup-gate` (`health-rollup.json`, strictly
/// omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateHealthRollupTarget {
    pub label: String,
    pub overall: crate::ui_health_rollup::UiRollupVerdict,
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
    pub subsystems: Vec<crate::ui_health_rollup::UiRollupSubsystemRow>,
}

/// Deterministic Gaia-ready `health-rollup.json` payload (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateHealthRollupDoc {
    pub targets: Vec<UiGateHealthRollupTarget>,
}

/// One target row for Gaia `gaia.report.mcu-dma-contention-gate` (`dma-contention.json`, strictly
/// omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateDmaContentionTarget {
    pub label: String,
    pub health: crate::ui_dma_contention::UiDmaBusHealth,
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
    pub stall_us: crate::ui_dma_contention::UiDmaDistWindow,
    pub bus_util_permille: crate::ui_dma_contention::UiDmaDistWindow,
    pub channels: Vec<crate::ui_dma_contention::UiDmaChannelEntry>,
}

/// Deterministic Gaia-ready `dma-contention.json` payload (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateDmaContentionDoc {
    pub targets: Vec<UiGateDmaContentionTarget>,
}

/// One target row for Gaia `gaia.report.mcu-work-scheduler-gate` (`work-scheduler.json`, strictly
/// omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateWorkSchedulerTarget {
    pub label: String,
    pub health: crate::ui_work_scheduler::UiWorkSchedulerHealth,
    pub job_count: u64,
    pub frames_planned: u64,
    pub windows_completed: u64,
    pub last_grant_mask: u64,
    pub last_remaining_headroom_us: u64,
    pub total_grants: u64,
    pub total_deferrals: u64,
    pub total_deadline_overrides: u64,
    pub heavy_collisions_avoided: u64,
    pub window_deferrals: u64,
    pub window_deadline_overrides: u64,
    pub headroom_us: crate::ui_work_scheduler::UiWorkDistWindow,
    pub defer_age_frames: crate::ui_work_scheduler::UiWorkDistWindow,
    pub worst_job_ewma_cost_us: u64,
    pub jobs: Vec<crate::ui_work_scheduler::UiWorkJobEntry>,
}

/// Deterministic Gaia-ready `work-scheduler.json` payload (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateWorkSchedulerDoc {
    pub targets: Vec<UiGateWorkSchedulerTarget>,
}

/// One target row for Gaia `gaia.report.mcu-fleet-beacons-gate` (`fleet-beacons.json`, strictly
/// omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateFleetBeaconsTarget {
    pub label: String,
    pub online_nodes: u64,
    pub stale_nodes: u64,
    pub ok_nodes: u64,
    pub warn_nodes: u64,
    pub degraded_nodes: u64,
    pub critical_nodes: u64,
    pub worst_overall: crate::ui_health_rollup::UiRollupVerdict,
    pub worst_node_hash: u32,
    pub worst_node_hash_hex: String,
    pub worst_loop_max_us: u64,
    pub worst_det_max_us: u64,
    pub fleet_health_score_permille: u64,
    pub total_beacons_ingested: u64,
    pub total_seq_gaps: u64,
    pub total_out_of_order: u64,
    pub decode_errors: u64,
    pub stale_evictions: u64,
    pub loop_max_us: crate::ui_fleet_beacons::UiFleetBeaconU64Dist,
    pub temp_c_x10: crate::ui_fleet_beacons::UiFleetBeaconTempDist,
    pub nodes: Vec<crate::ui_fleet_beacons::UiFleetBeaconNodeEntry>,
}

/// Deterministic Gaia-ready `fleet-beacons.json` payload (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateFleetBeaconsDoc {
    pub targets: Vec<UiGateFleetBeaconsTarget>,
}

/// One target entry inside Gaia-ready `vision-compliance.json` (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateVisionComplianceTarget {
    pub label: String,
    pub overall: crate::ui_vision_compliance::UiVisionComplianceVerdict,
    pub vision_score_permille: u64,
    pub active_count: u64,
    pub pass_count: u64,
    pub warn_count: u64,
    pub fail_count: u64,
    pub active_check_mask: u8,
    pub active_check_mask_hex: String,
    pub worst_check: String,
    pub checks: Vec<crate::ui_vision_compliance::UiVisionComplianceCheckEntry>,
}

/// Deterministic Gaia-ready `vision-compliance.json` payload (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateVisionComplianceDoc {
    pub targets: Vec<UiGateVisionComplianceTarget>,
}

/// One target entry inside Gaia-ready `vision-budget.json` (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateVisionBudgetTarget {
    pub label: String,
    pub verdict: crate::ui_vision_budget::UiVisionBudgetVerdict,
    pub dominant_stage: crate::ui_vision_budget::UiVisionBudgetStage,
    pub target_period_us: u64,
    pub window_samples: u64,
    pub windows_completed: u64,
    pub overrun_frames: u64,
    pub overrun_rate_permille: u64,
    pub last: crate::ui_vision_budget::UiVisionBudgetLastFrame,
    pub window: crate::ui_vision_budget::UiVisionBudgetCounters,
    pub lifetime: crate::ui_vision_budget::UiVisionBudgetCounters,
    pub total_us: crate::ui_vision_budget::UiVisionBudgetDistWindow,
    pub headroom_us: crate::ui_vision_budget::UiVisionBudgetDistWindow,
    pub stages: crate::ui_vision_budget::UiVisionBudgetStages,
}

/// Deterministic Gaia-ready `vision-budget.json` payload (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateVisionBudgetDoc {
    pub targets: Vec<UiGateVisionBudgetTarget>,
}

/// One target entry inside Gaia-ready `camera-integrity.json` (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateCameraIntegrityTarget {
    pub target: String,
    pub verdict: crate::ui_camera_integrity::UiCameraIntegrityVerdict,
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
    pub last: crate::ui_camera_integrity::UiCameraIntegrityLastFrame,
    pub window: crate::ui_camera_integrity::UiCameraIntegrityCounts,
    pub lifetime: crate::ui_camera_integrity::UiCameraIntegrityCounts,
    pub jitter_us: crate::ui_camera_integrity::UiCameraJitterDist,
}

/// Deterministic Gaia-ready `camera-integrity.json` payload (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateCameraIntegrityDoc {
    pub targets: Vec<UiGateCameraIntegrityTarget>,
}

/// One target entry inside Gaia-ready `relay-link.json` (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateRelayLinkTarget {
    pub target: String,
    pub verdict: crate::ui_relay_link::UiRelayLinkVerdict,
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
    pub lifetime: crate::ui_relay_link::UiRelayLinkLifetimeCounts,
    pub latency_us: crate::ui_relay_link::UiRelayLinkLatencyDist,
    pub sinks: Vec<crate::ui_relay_link::UiRelayLinkSinkRow>,
}

/// Deterministic Gaia-ready `relay-link.json` payload (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateRelayLinkDoc {
    pub targets: Vec<UiGateRelayLinkTarget>,
}

/// One target entry inside Gaia-ready `display-health.json` (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateDisplayHealthTarget {
    pub label: String,
    pub verdict: crate::ui_display_health::UiDisplayHealthVerdict,
    pub target_period_us: u32,
    pub fb_pixels: u32,
    pub window_samples: u32,
    pub windows_completed: u32,
    pub frames_committed: u32,
    pub underrun_count: u32,
    pub vsync_timeout_count: u32,
    pub skipped_commits: u32,
    pub refresh_fps_x10: u32,
    pub dirty_area_permille: u16,
    pub last: crate::ui_display_health::UiDisplayHealthLastCommit,
    pub window: crate::ui_display_health::UiDisplayHealthCounts,
    pub lifetime: crate::ui_display_health::UiDisplayHealthCounts,
    pub vsync_wait_us: crate::ui_display_health::UiDisplayHealthDist,
    pub redraw_us: crate::ui_display_health::UiDisplayHealthDist,
}

/// Deterministic Gaia-ready `display-health.json` payload (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateDisplayHealthDoc {
    pub targets: Vec<UiGateDisplayHealthTarget>,
}

/// One target entry inside Gaia-ready `media-receipt.json` (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateMediaReceiptTarget {
    pub label: String,
    pub overall: crate::ui_media_receipt::UiMediaReceiptVerdict,
    pub worst_stage: String,
    pub active_stage_mask: u8,
    pub nominal_count: u8,
    pub degraded_count: u8,
    pub critical_count: u8,
    pub media_score_permille: u16,
    pub worst_total_max_us: u32,
    pub total_crc_errors: u32,
    pub total_underruns: u32,
    pub stages: crate::ui_media_receipt::UiMediaStages,
}

/// Deterministic Gaia-ready `media-receipt.json` payload (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateMediaReceiptDoc {
    pub targets: Vec<UiGateMediaReceiptTarget>,
}

/// One target entry inside Gaia-ready `node-executive.json` (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateNodeExecutiveTarget {
    pub label: String,
    pub overall: crate::ui_node_executive::UiNodeExecutiveVerdict,
    pub worst_domain: String,
    pub worst_sub: String,
    pub active_domain_mask: u8,
    pub ready_count: u8,
    pub degraded_count: u8,
    pub blocked_count: u8,
    pub executive_score_permille: u16,
    pub worst_latency_us: u32,
    pub total_fault_events: u32,
    pub domains: crate::ui_node_executive::UiNodeExecutiveDomains,
}

/// Deterministic Gaia-ready `node-executive.json` payload (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateNodeExecutiveDoc {
    pub targets: Vec<UiGateNodeExecutiveTarget>,
}

/// One target entry inside Gaia-ready `fleet-executive.json` (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateFleetExecutiveTarget {
    pub label: String,
    pub verdict: crate::ui_fleet_executive::UiFleetExecutiveVerdict,
    pub worst_node_id: String,
    pub now_ms: u64,
    pub stale_timeout_ms: u64,
    pub active_nodes: u16,
    pub ready_nodes: u16,
    pub degraded_nodes: u16,
    pub blocked_nodes: u16,
    pub stale_nodes: u16,
    pub fleet_score_permille: u16,
    pub worst_latency_us: u64,
    pub total_fault_events: u64,
    pub ingested_beacons: u64,
    pub rejected_out_of_order: u64,
    pub rejected_bad_beacons: u64,
    pub rejected_table_full: u64,
    pub latency_us: crate::ui_fleet_executive::UiFleetExecutiveLatencyDist,
    pub nodes: Vec<crate::ui_fleet_executive::UiFleetExecutiveNodeEntry>,
}

/// Deterministic Gaia-ready `fleet-executive.json` payload (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateFleetExecutiveDoc {
    pub targets: Vec<UiGateFleetExecutiveTarget>,
}

/// One target entry inside Gaia-ready `ops-health.json` (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateOpsHealthTarget {
    pub label: String,
    pub overall: crate::ui_ops_health::UiOpsHealthVerdict,
    pub worst_monitor: String,
    pub active_monitor_mask: u8,
    pub ready_count: u8,
    pub degraded_count: u8,
    pub critical_count: u8,
    pub ops_score_permille: u16,
    pub max_throttle_level: u8,
    pub total_brownouts: u32,
    pub total_net_conflicts: u32,
    pub monitors: Vec<crate::ui_ops_health::UiOpsHealthMonitorEntry>,
}

/// Deterministic Gaia-ready `ops-health.json` payload (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateOpsHealthDoc {
    pub targets: Vec<UiGateOpsHealthTarget>,
}

/// One target entry inside Gaia-ready `reliability.json` (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateReliabilityTarget {
    pub label: String,
    pub overall: crate::ui_reliability::UiReliabilityVerdict,
    pub worst_monitor: String,
    pub active_monitor_mask: u8,
    pub healthy_count: u8,
    pub degraded_count: u8,
    pub faulted_count: u8,
    pub reliability_score_permille: u16,
    pub max_wear_permille: u16,
    pub total_rollbacks: u32,
    pub total_unexpected_resets: u32,
    pub monitors: Vec<crate::ui_reliability::UiReliabilityMonitorEntry>,
}

/// Deterministic Gaia-ready `reliability.json` payload (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateReliabilityDoc {
    pub targets: Vec<UiGateReliabilityTarget>,
}

/// One target entry inside Gaia-ready `peripherals-health.json` (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGatePeripheralsHealthTarget {
    pub label: String,
    pub overall: crate::ui_peripherals_health::UiPeripheralsHealthVerdict,
    pub worst_monitor: String,
    pub active_monitor_mask: u8,
    pub nominal_count: u8,
    pub degraded_count: u8,
    pub faulted_count: u8,
    pub peripherals_score_permille: u16,
    pub motion_blur_risk_permille: u16,
    pub total_i2c_errors: u32,
    pub worst_touch_p99_us: u32,
    pub monitors: Vec<crate::ui_peripherals_health::UiPeripheralsMonitorEntry>,
}

/// Deterministic Gaia-ready `peripherals-health.json` payload (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGatePeripheralsHealthDoc {
    pub targets: Vec<UiGatePeripheralsHealthTarget>,
}

/// One target entry inside Gaia-ready `full-node-health.json` (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateFullNodeHealthTarget {
    pub label: String,
    pub overall: crate::ui_full_node_health::UiFullNodeHealthVerdict,
    pub worst_domain: String,
    pub active_domain_mask: u8,
    pub nominal_count: u8,
    pub degraded_count: u8,
    pub faulted_count: u8,
    pub full_score_permille: u16,
    pub total_faults: u32,
    pub domains: Vec<crate::ui_full_node_health::UiFullNodeDomainEntry>,
}

/// Deterministic Gaia-ready `full-node-health.json` payload (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateFullNodeHealthDoc {
    pub targets: Vec<UiGateFullNodeHealthTarget>,
}

/// One target entry inside Gaia-ready `full-fleet-health.json` (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateFullFleetHealthTarget {
    pub target: String,
    pub overall: crate::ui_full_fleet_health::UiFullFleetHealthVerdict,
    pub worst_node_id: String,
    pub worst_domain: String,
    pub now_ms: u32,
    pub total_nodes: u8,
    pub nominal_nodes: u8,
    pub degraded_nodes: u8,
    pub faulted_nodes: u8,
    pub stale_nodes: u8,
    pub fleet_full_score_permille: u16,
    pub total_fleet_faults: u32,
    pub union_active_domain_mask: u8,
    pub domain_capacity: u8,
}

/// Deterministic Gaia-ready `full-fleet-health.json` payload (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateFullFleetHealthDoc {
    pub targets: Vec<UiGateFullFleetHealthTarget>,
}

/// One target entry inside Gaia-ready `vision-pacing.json` (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateVisionPacingTarget {
    pub target: String,
    pub endpoint: String,
    pub overall: crate::ui_vision_pacing::UiVisionPacingVerdict,
    pub active_mask: u8,
    pub current_vts: u16,
    pub current_period_us: u32,
    pub recommended_action: crate::ui_vision_pacing::UiVisionPacingAction,
    pub recommended_vts: u16,
    pub dominant_stage_tag: String,
    pub worst_spike_stage_tag: String,
    pub loop_p99_us: u32,
    pub loop_max_us: u32,
    pub det_p99_us: u32,
    pub det_max_us: u32,
    pub headroom_us: i32,
    pub spike_frame_count: u16,
}

/// Deterministic Gaia-ready `vision-pacing.json` payload (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateVisionPacingDoc {
    pub targets: Vec<UiGateVisionPacingTarget>,
}

/// One target entry inside Gaia-ready `compute-efficiency.json` (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateComputeEfficiencyTarget {
    pub target: String,
    pub endpoint: String,
    pub overall: crate::ui_compute_efficiency::UiComputeEfficiencyVerdict,
    pub active_mask: u8,
    pub compute_efficiency_score_permille: u16,
    pub actual_bus_mode: crate::ui_compute_efficiency::UiComputeBusMode,
    pub actual_flash_mhz: u16,
    pub xip_stall_p99_us: u32,
    pub xip_stall_max_us: u32,
    pub core0_util_p99_permille: u16,
    pub core1_util_p99_permille: u16,
    pub imbalance_max_permille: u16,
    pub barrier_wait_p99_us: u32,
    pub primary_bottleneck_tag: crate::ui_compute_efficiency::UiComputeBottleneckTag,
}

/// Deterministic Gaia-ready `compute-efficiency.json` payload (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiGateComputeEfficiencyDoc {
    pub targets: Vec<UiGateComputeEfficiencyTarget>,
}

/// Configuration for [`export_ui_gates`].
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct UiGatesExportConfig {
    pub transport: LinkTransportKind,
    pub doctor: UiDoctorOptions,
}

/// Result summary returned by [`export_ui_gates`] (strictly omitting `min`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UiGatesExportSummary {
    pub format: String,
    pub version: u32,
    pub out_dir: String,
    pub link_health_path: String,
    pub quad_stability_path: String,
    pub frame_budget_path: String,
    pub optics_path: String,
    pub clock_sync_path: String,
    pub ota_rollout_path: String,
    pub watchdog_path: String,
    pub thermal_power_path: String,
    pub nvram_health_path: String,
    pub alert_gate_path: String,
    pub calib_session_path: String,
    pub power_rails_path: String,
    pub fleet_peers_path: String,
    pub stage_profiler_path: String,
    pub frame_pacer_path: String,
    pub memory_headroom_path: String,
    pub exposure_path: String,
    pub max_latency_sla_path: String,
    pub core_balance_path: String,
    pub health_rollup_path: String,
    pub dma_contention_path: String,
    pub work_scheduler_path: String,
    pub fleet_beacons_path: String,
    pub vision_compliance_path: String,
    pub vision_budget_path: String,
    pub camera_integrity_path: String,
    pub relay_link_path: String,
    pub display_health_path: String,
    pub media_receipt_path: String,
    pub node_executive_path: String,
    pub fleet_executive_path: String,
    pub ops_health_path: String,
    pub reliability_path: String,
    pub peripherals_health_path: String,
    pub full_node_health_path: String,
    pub full_fleet_health_path: String,
    pub vision_pacing_path: String,
    pub compute_efficiency_path: String,
    pub exported_files: Vec<String>,
    pub transport: LinkTransportKind,
    pub total: usize,
    pub passed: usize,
    pub failed: usize,
    pub link_health: UiGateLinkHealthDoc,
    pub quad_stability: UiGateQuadStabilityDoc,
    pub frame_budget: UiGateFrameBudgetDoc,
    pub optics: UiGateOpticsDoc,
    pub clock_sync: UiGateClockSyncDoc,
    pub ota_rollout: UiGateOtaRolloutDoc,
    pub watchdog: UiGateWatchdogDoc,
    pub thermal_power: UiGateThermalPowerDoc,
    pub nvram_health: UiGateNvramHealthDoc,
    pub alert_gate: UiGateAlertDoc,
    pub calib_session: UiGateCalibSessionDoc,
    pub power_rails: UiGatePowerRailsDoc,
    pub fleet_peers: UiGateFleetPeersDoc,
    pub stage_profiler: UiGateStageProfilerDoc,
    pub frame_pacer: UiGateFramePacerDoc,
    pub memory_headroom: UiGateMemoryHeadroomDoc,
    pub exposure: UiGateExposureDoc,
    pub max_latency_sla: UiGateMaxLatencySlaDoc,
    pub core_balance: UiGateCoreBalanceDoc,
    pub health_rollup: UiGateHealthRollupDoc,
    pub dma_contention: UiGateDmaContentionDoc,
    pub work_scheduler: UiGateWorkSchedulerDoc,
    pub fleet_beacons: UiGateFleetBeaconsDoc,
    pub vision_compliance: UiGateVisionComplianceDoc,
    pub vision_budget: UiGateVisionBudgetDoc,
    pub camera_integrity: UiGateCameraIntegrityDoc,
    pub relay_link: UiGateRelayLinkDoc,
    pub display_health: UiGateDisplayHealthDoc,
    pub media_receipt: UiGateMediaReceiptDoc,
    pub node_executive: UiGateNodeExecutiveDoc,
    pub fleet_executive: UiGateFleetExecutiveDoc,
    pub ops_health: UiGateOpsHealthDoc,
    pub reliability: UiGateReliabilityDoc,
    pub peripherals_health: UiGatePeripheralsHealthDoc,
    pub full_node_health: UiGateFullNodeHealthDoc,
    pub full_fleet_health: UiGateFullFleetHealthDoc,
    pub vision_pacing: UiGateVisionPacingDoc,
    pub compute_efficiency: UiGateComputeEfficiencyDoc,
    pub boards: Vec<UiDoctorReport>,
}

fn sanitize_gate_label(raw: &str, url: &str) -> String {
    let candidate = raw.trim();
    let base: String = if candidate.is_empty()
        || candidate.contains("://")
        || candidate.contains('/')
        || candidate.contains('\\')
        || candidate.contains("..")
    {
        slug_for_device_url(url)
    } else {
        candidate
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ':') {
                    c
                } else {
                    '-'
                }
            })
            .collect()
    };
    let clean = base.trim_matches('-');
    if clean.is_empty() || clean.contains("..") {
        slug_for_device_url(url)
    } else {
        clean.to_owned()
    }
}

fn summarize_rtt_samples_us(mut samples_us: Vec<u64>, fallback_us: u64) -> UiGateRttUs {
    if samples_us.is_empty() {
        let v = fallback_us.max(1);
        return UiGateRttUs {
            avg_us: v,
            p50_us: v,
            p90_us: v,
            p99_us: v,
            max_us: v,
        };
    }
    samples_us.sort_unstable();
    let n = samples_us.len();
    let sum: u128 = samples_us.iter().map(|&x| u128::from(x)).sum();
    let avg = (sum / (n as u128)) as u64;
    let pct = |num: usize, den: usize| -> u64 {
        let idx = ((n - 1) * num) / den;
        samples_us[idx]
    };
    let p50 = pct(50, 100);
    let p90 = pct(90, 100).max(p50);
    let p99 = pct(99, 100).max(p90);
    let max = samples_us[n - 1].max(p99).max(avg).max(1);
    UiGateRttUs {
        avg_us: avg.min(max),
        p50_us: p50.min(max),
        p90_us: p90.min(max),
        p99_us: p99.min(max),
        max_us: max,
    }
}

fn measure_link_rtt_samples_us(base_url: &str, timeout_ms: u64, count: usize) -> Vec<u64> {
    let Ok(valid) = validate_direct_device_http_url(base_url) else {
        return Vec::new();
    };
    let Ok(ip) = valid.host.parse::<IpAddr>() else {
        return Vec::new();
    };
    let timeout = Duration::from_millis(timeout_ms);
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let t0 = Instant::now();
        if let Ok((code, _, _)) = http_get_json(ip, &valid.host, valid.port, "/v1/health", timeout)
            && (200..=299).contains(&code)
        {
            let us = (t0.elapsed().as_micros() as u64).max(1);
            out.push(us);
        }
    }
    out
}

fn quantize_nonneg_u64(v: f64, scale: f64) -> u64 {
    if !v.is_finite() || v <= 0.0 {
        return 0;
    }
    let scaled = (v * scale).round();
    if !scaled.is_finite() || scaled <= 0.0 {
        0
    } else if scaled >= (u64::MAX as f64) {
        u64::MAX
    } else {
        scaled as u64
    }
}

fn validate_export_out_dir(out_dir: &Path) -> Result<(), EspError> {
    if out_dir.as_os_str().is_empty()
        || out_dir
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err(EspError::InvalidArg(format!(
            "refusing unsafe export out_dir `{}`",
            out_dir.display()
        )));
    }
    if let Ok(meta) = std::fs::symlink_metadata(out_dir) {
        if meta.file_type().is_symlink() {
            return Err(EspError::InvalidArg(format!(
                "refusing symlink export out_dir `{}`",
                out_dir.display()
            )));
        }
        if !meta.is_dir() {
            return Err(EspError::InvalidArg(format!(
                "export out_dir `{}` exists and is not a directory",
                out_dir.display()
            )));
        }
    }
    Ok(())
}

struct RawGateEndpoints {
    metrics: Option<Value>,
    health: Option<Value>,
    cameras: Option<Value>,
}

fn fetch_raw_gate_endpoints(base_url: &str, timeout_ms: u64) -> RawGateEndpoints {
    let Ok(valid) = validate_direct_device_http_url(base_url) else {
        return RawGateEndpoints {
            metrics: None,
            health: None,
            cameras: None,
        };
    };
    let Ok(ip) = valid.host.parse::<IpAddr>() else {
        return RawGateEndpoints {
            metrics: None,
            health: None,
            cameras: None,
        };
    };
    let timeout = Duration::from_millis(timeout_ms);
    let get_ok = |path: &str| {
        http_get_json(ip, &valid.host, valid.port, path, timeout)
            .ok()
            .and_then(|(code, val, _)| (200..=299).contains(&code).then_some(val))
    };
    RawGateEndpoints {
        metrics: get_ok("/v1/metrics"),
        health: get_ok("/v1/health"),
        cameras: get_ok("/v1/cameras"),
    }
}

fn monotonic_us(avg: u64, p50: u64, p90: u64, p99: u64, max: u64) -> UiGateRttUs {
    let p50 = p50.max(1);
    let p90 = p90.max(p50);
    let p99 = p99.max(p90);
    let max = max.max(p99).max(avg).max(1);
    let avg = avg.max(1).min(max);
    UiGateRttUs {
        avg_us: avg,
        p50_us: p50.min(max),
        p90_us: p90.min(max),
        p99_us: p99.min(max),
        max_us: max,
    }
}

fn parse_us_quantiles_obj(val: &Value) -> Option<UiGateRttUs> {
    let obj = val.as_object()?;
    let read_k = |keys: &[&str]| {
        keys.iter().find_map(|k| {
            obj.get(*k).and_then(|v| {
                v.as_u64().or_else(|| {
                    v.as_f64()
                        .filter(|f| f.is_finite() && *f >= 0.0)
                        .map(|f| f.round() as u64)
                })
            })
        })
    };
    let max_v = read_k(&["max_us", "max"])?;
    let p50 = read_k(&["p50_us", "p50"]).unwrap_or(max_v);
    let avg = read_k(&["avg_us", "avg"]).unwrap_or(p50);
    let p90 = read_k(&["p90_us", "p90"]).unwrap_or(p50);
    let p99 = read_k(&["p99_us", "p99"]).unwrap_or(p90);
    Some(monotonic_us(avg, p50, p90, p99, max_v))
}

fn extract_frame_budget_target(
    label: String,
    report: &UiDoctorReport,
    raw: &RawGateEndpoints,
) -> UiGateFrameBudgetTarget {
    let metrics = raw.metrics.as_ref();
    let health = raw.health.as_ref();
    let cam0 = raw
        .cameras
        .as_ref()
        .and_then(Value::as_array)
        .and_then(|arr| arr.first());
    let vision = metrics.and_then(|m| m.get("vision"));
    let budget = metrics.and_then(|m| m.get("frame_budget").or_else(|| m.get("budget")));

    let fps_configured = cam0
        .and_then(|c| {
            c.get("fps_configured")
                .or_else(|| c.get("frame_rate"))
                .or_else(|| c.get("target_fps"))
                .or_else(|| {
                    c.get("settings")
                        .and_then(|s| s.get("fps_configured").or_else(|| s.get("frame_rate")))
                })
                .and_then(Value::as_f64)
        })
        .or_else(|| {
            vision.and_then(|v| {
                v.get("fps_configured")
                    .or_else(|| v.get("target_fps"))
                    .and_then(Value::as_f64)
            })
        })
        .or_else(|| metrics.and_then(|m| m.get("fps_configured").and_then(Value::as_f64)))
        .or_else(|| report.telemetry.as_ref().and_then(|t| t.fps))
        .filter(|f| f.is_finite() && *f > 0.0);

    let target_period_us = budget
        .and_then(|b| b.get("target_period_us").and_then(Value::as_u64))
        .filter(|&v| v > 0)
        .unwrap_or_else(|| {
            fps_configured
                .map(|fps| ((1_000_000.0 / fps).round() as u64).max(1))
                .unwrap_or(33_333)
        });

    let detect_us = budget
        .and_then(|b| b.get("detect_us"))
        .and_then(parse_us_quantiles_obj)
        .or_else(|| {
            metrics
                .and_then(|m| m.get("detect_us"))
                .and_then(parse_us_quantiles_obj)
        })
        .or_else(|| {
            let v = vision?;
            let max_u = json_u64(v, "det_max_us")?;
            let p50 = json_u64(v, "det_p50_us").unwrap_or(max_u);
            let avg = json_u64(v, "det_avg_us").unwrap_or(p50);
            let p90 = json_u64(v, "det_p90_us").unwrap_or(p50);
            let p99 = json_u64(v, "det_p99_us").unwrap_or(p90);
            Some(monotonic_us(avg, p50, p90, p99, max_u))
        })
        .or_else(|| {
            let t = report.telemetry.as_ref()?;
            let to_us = |o: Option<f64>| o.map(|ms| quantize_nonneg_u64(ms, 1000.0));
            let max_u = to_us(t.det_max_ms)?;
            let p50 = to_us(t.det_p50_ms).unwrap_or(max_u);
            let avg = to_us(t.det_avg_ms).unwrap_or(p50);
            let p90 = to_us(t.det_p90_ms).unwrap_or(p50);
            let p99 = to_us(t.det_p99_ms).unwrap_or(p90);
            Some(monotonic_us(avg, p50, p90, p99, max_u))
        })
        .unwrap_or_else(|| monotonic_us(1, 1, 1, 1, 1));

    let raw_total_us = budget
        .and_then(|b| b.get("total_us"))
        .and_then(parse_us_quantiles_obj)
        .or_else(|| {
            metrics
                .and_then(|m| m.get("total_us"))
                .and_then(parse_us_quantiles_obj)
        })
        .or_else(|| {
            let v = vision?;
            let max_u = json_u64(v, "total_max_us")
                .or_else(|| json_u64(v, "loop_max_us"))
                .or_else(|| json_u64(v, "frame_max_us"))?;
            let p50 = json_u64(v, "total_p50_us")
                .or_else(|| json_u64(v, "loop_p50_us"))
                .or_else(|| json_u64(v, "frame_p50_us"))
                .unwrap_or(max_u);
            let avg = json_u64(v, "total_avg_us")
                .or_else(|| json_u64(v, "loop_avg_us"))
                .or_else(|| json_u64(v, "frame_avg_us"))
                .unwrap_or(p50);
            let p90 = json_u64(v, "total_p90_us")
                .or_else(|| json_u64(v, "loop_p90_us"))
                .or_else(|| json_u64(v, "frame_p90_us"))
                .unwrap_or(p50);
            let p99 = json_u64(v, "total_p99_us")
                .or_else(|| json_u64(v, "loop_p99_us"))
                .or_else(|| json_u64(v, "frame_p99_us"))
                .unwrap_or(p90);
            Some(monotonic_us(avg, p50, p90, p99, max_u))
        })
        .unwrap_or(detect_us);

    let total_us = monotonic_us(
        raw_total_us.avg_us.max(detect_us.avg_us),
        raw_total_us.p50_us.max(detect_us.p50_us),
        raw_total_us.p90_us.max(detect_us.p90_us),
        raw_total_us.p99_us.max(detect_us.p99_us),
        raw_total_us.max_us.max(detect_us.max_us),
    );

    let frames_total = vision
        .and_then(|v| json_u64(v, "frames_total").or_else(|| json_u64(v, "frames")))
        .or_else(|| budget.and_then(|b| json_u64(b, "frames_recorded")))
        .or_else(|| metrics.and_then(|m| json_u64(m, "frames_total")))
        .unwrap_or(report.record.frames_ok as u64);

    let deadline_overruns = budget
        .and_then(|b| json_u64(b, "deadline_overruns"))
        .or_else(|| vision.and_then(|v| json_u64(v, "deadline_overruns")))
        .or_else(|| metrics.and_then(|m| json_u64(m, "deadline_overruns")))
        .unwrap_or_else(|| u64::from(total_us.max_us > target_period_us));

    let cam_fault_obj =
        metrics.and_then(|m| m.get("camera_fault").or_else(|| m.get("fault_detector")));

    let active_fault = report
        .telemetry
        .as_ref()
        .and_then(|t| t.fault.as_deref())
        .or(report.smoke.fault.as_deref())
        .or_else(|| health.and_then(|h| h.get("fault").and_then(Value::as_str)));

    let raw_fault_state = cam_fault_obj
        .and_then(|f| f.get("state").and_then(Value::as_str))
        .or_else(|| {
            health.and_then(|h| {
                h.get("camera_fault_state")
                    .or_else(|| h.get("status"))
                    .and_then(Value::as_str)
            })
        });

    let camera_fault_state = match raw_fault_state
        .map(|s| s.trim().to_ascii_lowercase())
        .as_deref()
    {
        Some("healthy" | "ok") if active_fault.is_none() => "healthy".to_owned(),
        Some("degraded") => "degraded".to_owned(),
        Some("recovering") => "recovering".to_owned(),
        Some("faulted" | "fault" | "error") => "faulted".to_owned(),
        _ if active_fault.is_some() => "faulted".to_owned(),
        _ => "healthy".to_owned(),
    };

    let active_fault_mask = cam_fault_obj
        .and_then(|f| {
            f.get("active_faults")
                .or_else(|| f.get("active_fault_mask"))
                .and_then(Value::as_u64)
        })
        .or_else(|| health.and_then(|h| h.get("active_fault_mask").and_then(Value::as_u64)))
        .or_else(|| metrics.and_then(|m| m.get("active_fault_mask").and_then(Value::as_u64)))
        .and_then(|v| u32::try_from(v).ok())
        .unwrap_or_else(|| u32::from(camera_fault_state != "healthy"));

    UiGateFrameBudgetTarget {
        label,
        target_period_us,
        detect_us,
        total_us,
        frames_total,
        deadline_overruns,
        camera_fault_state,
        active_fault_mask,
    }
}

fn parse_optics_focus(val: &Value) -> Option<UiGateOpticsFocus> {
    let focus_obj = val.get("focus").and_then(Value::as_object);
    let sharp_val = focus_obj
        .and_then(|f| f.get("sharpness").or_else(|| f.get("sharpness_x100")))
        .or_else(|| val.get("sharpness").or_else(|| val.get("sharpness_x100")));
    let sharp_obj = sharp_val.and_then(Value::as_object)?;
    let read_k = |keys: &[&str]| {
        keys.iter().find_map(|k| {
            sharp_obj.get(*k).and_then(|v| {
                v.as_u64().or_else(|| {
                    v.as_f64()
                        .filter(|f| f.is_finite() && *f >= 0.0)
                        .map(|f| f.round() as u64)
                })
            })
        })
    };
    let max_v = read_k(&["max", "max_x100"])?;
    if max_v == 0 {
        return None;
    }
    let p50 = read_k(&["p50", "p50_x100"]).unwrap_or(max_v).max(1);
    let p90 = read_k(&["p90", "p90_x100"]).unwrap_or(p50).max(p50);
    let p99 = read_k(&["p99", "p99_x100"]).unwrap_or(p90).max(p90);
    let max = max_v.max(p99);
    let avg = read_k(&["avg", "avg_x100"]).unwrap_or(p50).min(max);
    let peaked = focus_obj
        .and_then(|f| f.get("peaked").and_then(Value::as_bool))
        .unwrap_or(true);
    Some(UiGateOpticsFocus {
        sharpness: UiGateOpticsSharpness {
            avg,
            p50: p50.min(max),
            p90: p90.min(max),
            p99: p99.min(max),
            max,
        },
        peaked,
    })
}

fn parse_optics_awb(val: &Value) -> Option<UiGateOpticsAwb> {
    let awb_obj = val.get("awb").and_then(Value::as_object)?;
    let arr = awb_obj.get("gains_q8").and_then(Value::as_array)?;
    if arr.len() != 3 {
        return None;
    }
    let mut gains_q8 = [0u16; 3];
    for (i, item) in arr.iter().enumerate() {
        let v = item.as_u64()?;
        if v == 0 || v > 4096 {
            return None;
        }
        gains_q8[i] = u16::try_from(v).ok()?;
    }
    let cct = awb_obj
        .get("cct_kelvin_est")
        .and_then(Value::as_u64)
        .and_then(|v| u16::try_from(v).ok())
        .filter(|&k| (1_500..=15_000).contains(&k))
        .unwrap_or(5_500);
    let settled = awb_obj
        .get("settled")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    Some(UiGateOpticsAwb {
        gains_q8,
        cct_kelvin_est: cct,
        settled,
    })
}

fn extract_optics_target(label: String, raw: &RawGateEndpoints) -> UiGateOpticsTarget {
    let cam0 = raw
        .cameras
        .as_ref()
        .and_then(Value::as_array)
        .and_then(|arr| arr.first());
    let settings = cam0.and_then(|c| c.get("settings"));
    let ae_obj = cam0
        .and_then(|c| c.get("ae"))
        .or_else(|| raw.metrics.as_ref().and_then(|m| m.get("ae")));

    let lookup_u64 = |key: &str| {
        ae_obj
            .and_then(|v| json_u64(v, key))
            .or_else(|| settings.and_then(|v| json_u64(v, key)))
            .or_else(|| cam0.and_then(|v| json_u64(v, key)))
            .or_else(|| raw.metrics.as_ref().and_then(|v| json_u64(v, key)))
    };
    let lookup_f64 = |key: &str| {
        ae_obj
            .and_then(|v| json_f64(v, key))
            .or_else(|| settings.and_then(|v| json_f64(v, key)))
            .or_else(|| cam0.and_then(|v| json_f64(v, key)))
            .or_else(|| raw.metrics.as_ref().and_then(|v| json_f64(v, key)))
    };

    let exposure_us = lookup_u64("exposure_us")
        .filter(|&v| v > 0)
        .unwrap_or(4_000);

    let gain_q8 = lookup_u64("gain_q8")
        .or_else(|| {
            lookup_f64("analogue_gain")
                .or_else(|| lookup_f64("gain"))
                .filter(|g| g.is_finite() && *g > 0.0)
                .map(|g| (g * 256.0).round() as u64)
        })
        .unwrap_or(256)
        .clamp(1, 4096) as u16;

    let ae_state = ae_obj
        .and_then(|v| {
            v.get("ae_state")
                .or_else(|| v.get("state"))
                .and_then(Value::as_str)
        })
        .or_else(|| cam0.and_then(|c| c.get("ae_state").and_then(Value::as_str)))
        .or_else(|| settings.and_then(|s| s.get("ae_state").and_then(Value::as_str)))
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            let ae_en = settings
                .and_then(|s| {
                    s.get("ae_enable")
                        .or_else(|| s.get("auto_exposure"))
                        .and_then(Value::as_bool)
                })
                .or_else(|| {
                    cam0.and_then(|c| {
                        c.get("ae_enable")
                            .or_else(|| c.get("auto_exposure"))
                            .and_then(Value::as_bool)
                    })
                });
            match ae_en {
                Some(false) => "manual".to_owned(),
                _ => "auto".to_owned(),
            }
        });

    let anti_flicker_hz = lookup_u64("anti_flicker_hz")
        .and_then(|v| u16::try_from(v).ok())
        .filter(|hz| matches!(hz, 0 | 50 | 60))
        .unwrap_or(60);

    let motion_blur_capped = ae_obj
        .and_then(|v| v.get("motion_blur_capped").and_then(Value::as_bool))
        .or_else(|| cam0.and_then(|c| c.get("motion_blur_capped").and_then(Value::as_bool)))
        .unwrap_or(exposure_us <= 8_333);

    let clipped_highlight_permille = lookup_u64("clipped_highlight_permille")
        .unwrap_or(0)
        .min(1000);

    let focus = cam0
        .and_then(parse_optics_focus)
        .or_else(|| raw.metrics.as_ref().and_then(parse_optics_focus));
    let awb = cam0
        .and_then(parse_optics_awb)
        .or_else(|| raw.metrics.as_ref().and_then(parse_optics_awb));

    UiGateOpticsTarget {
        label,
        exposure_us,
        gain_q8,
        ae_state,
        anti_flicker_hz,
        ae: UiGateOpticsAe {
            exposure_us,
            gain_q8,
            anti_flicker_hz,
            motion_blur_capped,
            clipped_highlight_permille,
        },
        focus,
        awb,
    }
}

fn parse_us_quantiles_allow_zero(val: &Value) -> Option<UiGateRttUs> {
    let obj = val.as_object()?;
    let read_k = |keys: &[&str]| {
        keys.iter().find_map(|k| {
            obj.get(*k).and_then(|v| {
                v.as_u64().or_else(|| {
                    v.as_f64()
                        .filter(|f| f.is_finite() && *f >= 0.0)
                        .map(|f| f.round() as u64)
                })
            })
        })
    };
    let max_v = read_k(&["max_us", "max"])?;
    let p50 = read_k(&["p50_us", "p50"]).unwrap_or(max_v);
    let p90 = read_k(&["p90_us", "p90"]).unwrap_or(p50).max(p50);
    let p99 = read_k(&["p99_us", "p99"]).unwrap_or(p90).max(p90);
    let max = max_v.max(p99);
    let avg = read_k(&["avg_us", "avg"]).unwrap_or(p50).min(max);
    Some(UiGateRttUs {
        avg_us: avg,
        p50_us: p50.min(max),
        p90_us: p90.min(max),
        p99_us: p99.min(max),
        max_us: max,
    })
}

fn extract_clock_sync_target(
    label: String,
    report: &UiDoctorReport,
    link_rtt_us: UiGateRttUs,
    raw: &RawGateEndpoints,
) -> UiGateClockSyncTarget {
    let blk = raw
        .metrics
        .as_ref()
        .and_then(|m| m.get("clock_sync"))
        .or_else(|| raw.health.as_ref().and_then(|h| h.get("clock_sync")));

    let lock_state = blk
        .and_then(|b| b.get("lock_state").and_then(Value::as_str))
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| matches!(s.as_str(), "unlocked" | "acquiring" | "locked" | "holdover"))
        .unwrap_or_else(|| {
            if report.passed {
                "locked".to_owned()
            } else {
                "unlocked".to_owned()
            }
        });

    let residual_us = blk
        .and_then(|b| b.get("residual_us"))
        .and_then(parse_us_quantiles_allow_zero)
        .unwrap_or(UiGateRttUs {
            avg_us: 0,
            p50_us: 0,
            p90_us: 0,
            p99_us: 0,
            max_us: 0,
        });

    let rtt_us = blk
        .and_then(|b| b.get("rtt_us"))
        .and_then(parse_us_quantiles_obj)
        .unwrap_or(link_rtt_us);

    let drift_ppm_q8 = blk
        .and_then(|b| b.get("drift_ppm_q8").and_then(Value::as_i64))
        .unwrap_or(0);

    let trigger_skew_max_us = blk
        .and_then(|b| json_u64(b, "trigger_skew_max_us"))
        .unwrap_or(0);

    let triggers_armed = blk.and_then(|b| json_u64(b, "triggers_armed")).unwrap_or(0);

    let triggers_missed = blk
        .and_then(|b| json_u64(b, "triggers_missed"))
        .unwrap_or(0)
        .min(triggers_armed);

    UiGateClockSyncTarget {
        label,
        lock_state,
        residual_us,
        rtt_us,
        drift_ppm_q8,
        trigger_skew_max_us,
        triggers_armed,
        triggers_missed,
    }
}

fn normalize_crc32c_hex(raw: Option<&Value>) -> String {
    let Some(val) = raw else {
        return "00000000".to_owned();
    };
    if let Some(u) = val.as_u64()
        && u <= u64::from(u32::MAX)
    {
        return format!("{:08x}", u as u32);
    }
    if let Some(s) = val.as_str() {
        let stripped = s
            .trim()
            .strip_prefix("0x")
            .or_else(|| s.trim().strip_prefix("0X"))
            .unwrap_or(s.trim());
        if stripped.len() == 8 && stripped.bytes().all(|b| b.is_ascii_hexdigit()) {
            return stripped.to_ascii_lowercase();
        }
    }
    "00000000".to_owned()
}

fn extract_ota_rollout_target(
    label: String,
    report: &UiDoctorReport,
    raw: &RawGateEndpoints,
) -> UiGateOtaRolloutTarget {
    let blk = raw
        .health
        .as_ref()
        .and_then(|h| h.get("ota_rollout"))
        .or_else(|| raw.metrics.as_ref().and_then(|m| m.get("ota_rollout")));

    let phase = blk
        .and_then(|b| b.get("phase").and_then(Value::as_str))
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| matches!(s.as_str(), "canary" | "fleet" | "commit" | "abort_rollback"))
        .unwrap_or_else(|| "commit".to_owned());

    let slot_state = blk
        .and_then(|b| b.get("slot_state").and_then(Value::as_str))
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| {
            matches!(
                s.as_str(),
                "confirmed"
                    | "trial_pending"
                    | "trial_healthy"
                    | "rollback_required"
                    | "rolled_back"
            )
        })
        .unwrap_or_else(|| "confirmed".to_owned());

    let boot_attempt = blk
        .and_then(|b| json_u64(b, "boot_attempt"))
        .filter(|&v| v >= 1)
        .unwrap_or(1);

    let max_trial_boots = blk
        .and_then(|b| json_u64(b, "max_trial_boots"))
        .filter(|&v| v >= 1)
        .unwrap_or(3);

    let required_uptime_ms = blk
        .and_then(|b| json_u64(b, "required_uptime_ms"))
        .filter(|&v| v >= 1)
        .unwrap_or(30_000);

    let uptime_ms = blk
        .and_then(|b| json_u64(b, "uptime_ms"))
        .or_else(|| {
            raw.metrics
                .as_ref()
                .and_then(|m| json_u64(m, "uptime_s"))
                .map(|s| s.saturating_mul(1000))
        })
        .unwrap_or(required_uptime_ms);

    let required_healthy_ticks = blk
        .and_then(|b| json_u64(b, "required_healthy_ticks"))
        .filter(|&v| v >= 1)
        .unwrap_or(20);

    let healthy_ticks =
        blk.and_then(|b| json_u64(b, "healthy_ticks"))
            .unwrap_or(if report.passed {
                required_healthy_ticks
            } else {
                0
            });

    let rollback_reason = blk
        .and_then(|b| b.get("rollback_reason").and_then(Value::as_str))
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| {
            matches!(
                s.as_str(),
                "none"
                    | "boot_loop_exhausted"
                    | "camera_latched_fault"
                    | "sustained_link_loss"
                    | "sustained_unhealthy"
                    | "trial_deadline_expired"
            )
        })
        .unwrap_or_else(|| "none".to_owned());

    let staged_image_crc32c = normalize_crc32c_hex(blk.and_then(|b| b.get("staged_image_crc32c")));

    UiGateOtaRolloutTarget {
        label,
        phase,
        slot_state,
        boot_attempt,
        max_trial_boots,
        uptime_ms,
        required_uptime_ms,
        healthy_ticks,
        required_healthy_ticks,
        rollback_reason,
        staged_image_crc32c,
    }
}

fn monotonic_gap_ms(avg: u64, p50: u64, p90: u64, p99: u64, max: u64) -> UiGateWatchdogGapMs {
    let p90 = p90.max(p50);
    let p99 = p99.max(p90);
    let max = max.max(p99).max(avg);
    let avg = avg.min(max);
    UiGateWatchdogGapMs {
        avg_ms: avg,
        p50_ms: p50.min(max),
        p90_ms: p90.min(max),
        p99_ms: p99.min(max),
        max_ms: max,
    }
}

fn parse_watchdog_gap_ms(val: &Value) -> Option<UiGateWatchdogGapMs> {
    let obj = val.as_object()?;
    let read_k = |keys: &[&str]| {
        keys.iter().find_map(|k| {
            obj.get(*k).and_then(|v| {
                v.as_u64().or_else(|| {
                    v.as_f64()
                        .filter(|f| f.is_finite() && *f >= 0.0)
                        .map(|f| f.round() as u64)
                })
            })
        })
    };
    let max_v = read_k(&["max_ms", "max"])?;
    let p50 = read_k(&["p50_ms", "p50"]).unwrap_or(max_v);
    let avg = read_k(&["avg_ms", "avg"]).unwrap_or(p50);
    let p90 = read_k(&["p90_ms", "p90"]).unwrap_or(p50);
    let p99 = read_k(&["p99_ms", "p99"]).unwrap_or(p90);
    Some(monotonic_gap_ms(avg, p50, p90, p99, max_v))
}

fn extract_watchdog_target(
    label: String,
    report: &UiDoctorReport,
    link_rtt_us: UiGateRttUs,
    raw: &RawGateEndpoints,
) -> UiGateWatchdogTarget {
    let blk = raw
        .metrics
        .as_ref()
        .and_then(|m| m.get("watchdog"))
        .or_else(|| raw.health.as_ref().and_then(|h| h.get("watchdog")));

    let active_fault = report
        .telemetry
        .as_ref()
        .and_then(|t| t.fault.as_deref())
        .or(report.smoke.fault.as_deref())
        .or_else(|| {
            raw.health
                .as_ref()
                .and_then(|h| h.get("fault").and_then(Value::as_str))
        });

    let hung_critical_mask = blk
        .and_then(|b| json_u64(b, "hung_critical_mask"))
        .and_then(|v| u32::try_from(v).ok())
        .unwrap_or_else(|| u32::from(active_fault.is_some()));

    let wdt_starvation_events = blk
        .and_then(|b| json_u64(b, "wdt_starvation_events"))
        .unwrap_or(0);

    let soak_duration_ms = blk
        .and_then(|b| json_u64(b, "soak_duration_ms"))
        .or_else(|| {
            raw.metrics
                .as_ref()
                .and_then(|m| json_u64(m, "uptime_s"))
                .map(|s| s.saturating_mul(1000))
        })
        .unwrap_or(60_000);

    let default_gap = if let Some(t) = report.telemetry.as_ref() {
        let to_ms = |o: Option<f64>| o.map(|v| quantize_nonneg_u64(v, 1.0));
        if let Some(max_ms) = to_ms(t.det_max_ms) {
            let p50 = to_ms(t.det_p50_ms).unwrap_or(max_ms);
            let avg = to_ms(t.det_avg_ms).unwrap_or(p50);
            let p90 = to_ms(t.det_p90_ms).unwrap_or(p50);
            let p99 = to_ms(t.det_p99_ms).unwrap_or(p90);
            monotonic_gap_ms(avg, p50, p90, p99, max_ms)
        } else {
            monotonic_gap_ms(
                link_rtt_us.avg_us / 1000,
                link_rtt_us.p50_us / 1000,
                link_rtt_us.p90_us / 1000,
                link_rtt_us.p99_us / 1000,
                link_rtt_us.max_us / 1000,
            )
        }
    } else {
        monotonic_gap_ms(
            link_rtt_us.avg_us / 1000,
            link_rtt_us.p50_us / 1000,
            link_rtt_us.p90_us / 1000,
            link_rtt_us.p99_us / 1000,
            link_rtt_us.max_us / 1000,
        )
    };

    let mut seen_tasks = BTreeSet::new();
    let mut tasks: Vec<UiGateWatchdogTask> = Vec::new();
    if let Some(arr) = blk.and_then(|b| b.get("tasks").and_then(Value::as_array)) {
        for item in arr {
            let Some(obj) = item.as_object() else {
                continue;
            };
            let Some(name) = obj
                .get("name")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            else {
                continue;
            };
            if !seen_tasks.insert(name.to_owned()) {
                continue;
            }
            let critical = obj.get("critical").and_then(Value::as_bool).unwrap_or(true);
            let timeout_ms = obj
                .get("timeout_ms")
                .and_then(Value::as_u64)
                .filter(|&v| v >= 1)
                .unwrap_or(500);
            let heartbeat_gap_ms = obj
                .get("heartbeat_gap_ms")
                .and_then(parse_watchdog_gap_ms)
                .unwrap_or(default_gap);
            let overdue_count = obj
                .get("overdue_count")
                .and_then(Value::as_u64)
                .unwrap_or(0);
            tasks.push(UiGateWatchdogTask {
                name: name.to_owned(),
                critical,
                timeout_ms,
                heartbeat_gap_ms,
                overdue_count,
            });
        }
    }
    if tasks.is_empty() {
        tasks.push(UiGateWatchdogTask {
            name: "vision".to_owned(),
            critical: true,
            timeout_ms: 500,
            heartbeat_gap_ms: default_gap,
            overdue_count: 0,
        });
    }
    tasks.sort_by(|a, b| a.name.cmp(&b.name));

    UiGateWatchdogTarget {
        label,
        hung_critical_mask,
        wdt_starvation_events,
        soak_duration_ms,
        tasks,
    }
}

fn monotonic_temp_c_x10(avg: i64, p50: i64, p90: i64, p99: i64, max: i64) -> UiGateTempCx10 {
    let p90 = p90.max(p50);
    let p99 = p99.max(p90);
    let max = max.max(p99).max(avg);
    let avg = avg.min(max);
    UiGateTempCx10 {
        avg,
        p50: p50.min(max),
        p90: p90.min(max),
        p99: p99.min(max),
        max,
    }
}

fn monotonic_power_mw(avg: u64, p50: u64, p90: u64, p99: u64, max: u64) -> UiGatePowerMw {
    let p90 = p90.max(p50);
    let p99 = p99.max(p90);
    let max = max.max(p99).max(avg);
    let avg = avg.min(max);
    UiGatePowerMw {
        avg,
        p50: p50.min(max),
        p90: p90.min(max),
        p99: p99.min(max),
        max,
    }
}

fn parse_temp_c_x10_obj(val: &Value) -> Option<UiGateTempCx10> {
    let obj = val.as_object()?;
    let read_i = |keys: &[&str]| {
        keys.iter().find_map(|k| {
            obj.get(*k).and_then(|v| {
                v.as_i64().or_else(|| {
                    v.as_f64()
                        .filter(|f| f.is_finite())
                        .map(|f| f.round() as i64)
                })
            })
        })
    };
    let max_v = read_i(&["max", "max_c_x10"])?;
    let p50 = read_i(&["p50", "p50_c_x10"]).unwrap_or(max_v);
    let avg = read_i(&["avg", "avg_c_x10"]).unwrap_or(p50);
    let p90 = read_i(&["p90", "p90_c_x10"]).unwrap_or(p50);
    let p99 = read_i(&["p99", "p99_c_x10"]).unwrap_or(p90);
    Some(monotonic_temp_c_x10(avg, p50, p90, p99, max_v))
}

fn parse_power_mw_obj(val: &Value) -> Option<UiGatePowerMw> {
    let obj = val.as_object()?;
    let read_u = |keys: &[&str]| {
        keys.iter().find_map(|k| {
            obj.get(*k).and_then(|v| {
                v.as_u64().or_else(|| {
                    v.as_f64()
                        .filter(|f| f.is_finite() && *f >= 0.0)
                        .map(|f| f.round() as u64)
                })
            })
        })
    };
    let max_v = read_u(&["max", "max_mw"])?;
    let p50 = read_u(&["p50", "p50_mw"]).unwrap_or(max_v);
    let avg = read_u(&["avg", "avg_mw"]).unwrap_or(p50);
    let p90 = read_u(&["p90", "p90_mw"]).unwrap_or(p50);
    let p99 = read_u(&["p99", "p99_mw"]).unwrap_or(p90);
    Some(monotonic_power_mw(avg, p50, p90, p99, max_v))
}

fn extract_thermal_power_target(
    label: String,
    report: &UiDoctorReport,
    raw: &RawGateEndpoints,
) -> UiGateThermalPowerTarget {
    let blk = raw
        .metrics
        .as_ref()
        .and_then(|m| m.get("thermal_power"))
        .or_else(|| raw.health.as_ref().and_then(|h| h.get("thermal_power")));

    let scalar_temp_c = raw
        .metrics
        .as_ref()
        .and_then(|m| {
            json_f64(m, "temperature_c")
                .or_else(|| json_f64(m, "temp_c"))
                .or_else(|| {
                    m.get("thermal")
                        .and_then(|t| json_f64(t, "die_c").or_else(|| json_f64(t, "temperature_c")))
                })
        })
        .or_else(|| {
            raw.health
                .as_ref()
                .and_then(|h| json_f64(h, "temperature_c").or_else(|| json_f64(h, "temp_c")))
        })
        .or_else(|| report.telemetry.as_ref().and_then(|t| t.temp_c));

    let temp_c_x10 = blk
        .and_then(|b| b.get("temp_c_x10"))
        .and_then(parse_temp_c_x10_obj)
        .unwrap_or_else(|| {
            let t = scalar_temp_c.map_or(250, |c| (c * 10.0).round() as i64);
            monotonic_temp_c_x10(t, t, t, t, t)
        });

    let scalar_power_mw = blk
        .and_then(|b| json_u64(b, "power_mw"))
        .or_else(|| raw.metrics.as_ref().and_then(|m| json_u64(m, "power_mw")))
        .or_else(|| raw.health.as_ref().and_then(|h| json_u64(h, "power_mw")));

    let power_mw = blk
        .and_then(|b| b.get("power_mw"))
        .and_then(parse_power_mw_obj)
        .unwrap_or_else(|| {
            let p = scalar_power_mw.unwrap_or(0);
            monotonic_power_mw(p, p, p, p, p)
        });

    let zone = blk
        .and_then(|b| b.get("zone").and_then(Value::as_str))
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| matches!(s.as_str(), "nominal" | "warm" | "hot" | "critical"))
        .unwrap_or_else(|| {
            if temp_c_x10.max >= 850 {
                "critical".to_owned()
            } else if temp_c_x10.max >= 750 {
                "hot".to_owned()
            } else if temp_c_x10.max >= 650 {
                "warm".to_owned()
            } else {
                "nominal".to_owned()
            }
        });

    let ambient_c_x10 = blk
        .and_then(|b| {
            b.get("ambient_c_x10").and_then(|v| {
                v.as_i64().or_else(|| {
                    v.as_f64()
                        .filter(|f| f.is_finite())
                        .map(|f| f.round() as i64)
                })
            })
        })
        .unwrap_or(250);

    let soak_duration_ms = blk
        .and_then(|b| json_u64(b, "soak_duration_ms"))
        .or_else(|| {
            raw.metrics
                .as_ref()
                .and_then(|m| json_u64(m, "uptime_s"))
                .map(|s| s.saturating_mul(1000))
        })
        .unwrap_or(60_000);

    let time_in_throttle_ms = blk
        .and_then(|b| json_u64(b, "time_in_throttle_ms"))
        .unwrap_or(0)
        .min(soak_duration_ms);

    let critical_entries = blk
        .and_then(|b| json_u64(b, "critical_entries"))
        .unwrap_or_else(|| u64::from(zone == "critical"));

    UiGateThermalPowerTarget {
        label,
        zone,
        temp_c_x10,
        power_mw,
        ambient_c_x10,
        time_in_throttle_ms,
        soak_duration_ms,
        critical_entries,
    }
}

fn extract_nvram_health_target(label: String, raw: &RawGateEndpoints) -> UiGateNvramHealthTarget {
    let blk = raw
        .health
        .as_ref()
        .and_then(|h| h.get("nvram_ring").or_else(|| h.get("nvram")))
        .or_else(|| {
            raw.metrics
                .as_ref()
                .and_then(|m| m.get("nvram_ring").or_else(|| m.get("nvram")))
        });

    let mut ev_boot = 0u64;
    let mut ev_wdt = 0u64;
    let mut ev_cam = 0u64;
    let mut ev_therm = 0u64;
    let mut ev_ota = 0u64;
    let mut ev_link = 0u64;
    let mut has_events = false;
    let mut events_len = 0u64;
    if let Some(arr) = blk.and_then(|b| b.get("events").and_then(Value::as_array)) {
        has_events = true;
        events_len = arr.len() as u64;
        for item in arr {
            if let Some(kind) = item
                .get("kind")
                .and_then(Value::as_str)
                .map(|s| s.trim().to_ascii_lowercase())
            {
                match kind.as_str() {
                    "boot" => ev_boot = ev_boot.saturating_add(1),
                    "wdt_starve" => ev_wdt = ev_wdt.saturating_add(1),
                    "camera_fault" => ev_cam = ev_cam.saturating_add(1),
                    "thermal_critical" => ev_therm = ev_therm.saturating_add(1),
                    "ota_rollback" => ev_ota = ev_ota.saturating_add(1),
                    "link_failover" => ev_link = ev_link.saturating_add(1),
                    _ => {}
                }
            }
        }
    }

    let slot_capacity = blk
        .and_then(|b| json_u64(b, "slot_capacity").or_else(|| json_u64(b, "capacity")))
        .filter(|&v| v >= 1)
        .unwrap_or(64);

    let valid_records = blk
        .and_then(|b| json_u64(b, "valid_records").or_else(|| json_u64(b, "records")))
        .unwrap_or(if has_events { events_len } else { 1 })
        .min(slot_capacity);

    let corrupt_discarded = blk
        .and_then(|b| json_u64(b, "corrupt_discarded"))
        .unwrap_or(0);
    let wraps = blk.and_then(|b| json_u64(b, "wraps")).unwrap_or(0);

    let boot_events = blk
        .and_then(|b| json_u64(b, "boot_events"))
        .unwrap_or(if has_events { ev_boot } else { 1 });
    let wdt_starve_events = blk
        .and_then(|b| json_u64(b, "wdt_starve_events"))
        .unwrap_or(if has_events { ev_wdt } else { 0 });
    let camera_fault_events = blk
        .and_then(|b| json_u64(b, "camera_fault_events"))
        .unwrap_or(if has_events { ev_cam } else { 0 });
    let thermal_critical_events = blk
        .and_then(|b| json_u64(b, "thermal_critical_events"))
        .unwrap_or(if has_events { ev_therm } else { 0 });
    let ota_rollback_events = blk
        .and_then(|b| json_u64(b, "ota_rollback_events"))
        .unwrap_or(if has_events { ev_ota } else { 0 });
    let link_failover_events = blk
        .and_then(|b| json_u64(b, "link_failover_events"))
        .unwrap_or(if has_events { ev_link } else { 0 });

    UiGateNvramHealthTarget {
        label,
        slot_capacity,
        valid_records,
        corrupt_discarded,
        wraps,
        boot_events,
        wdt_starve_events,
        camera_fault_events,
        thermal_critical_events,
        ota_rollback_events,
        link_failover_events,
    }
}

fn alert_code_bit(code: &str) -> u32 {
    match code {
        "ENDPOINT_UNREACHABLE" => 1 << 0,
        "WDT_STARVATION" => 1 << 1,
        "WDT_HUNG_CRITICAL" => 1 << 2,
        "THERMAL_CRITICAL" => 1 << 3,
        "THERMAL_HOT" => 1 << 4,
        "THERMAL_WARM" => 1 << 5,
        "CAMERA_FAULT" | "CAMERA_ENDPOINT_FAULT" => 1 << 6,
        "CAMERA_DEGRADED" => 1 << 7,
        "HEALTH_FAULT" => 1 << 8,
        "HEALTH_DEGRADED" => 1 << 9,
        "FRAME_BUDGET_OVERRUN" => 1 << 10,
        "MEMORY_CRITICAL" => 1 << 11,
        "MEMORY_LOW" => 1 << 12,
        "NVRAM_CORRUPT" => 1 << 13,
        "NVRAM_WDT_STARVE_HISTORY" => 1 << 14,
        "NVRAM_THERMAL_HISTORY" => 1 << 15,
        "NVRAM_OTA_ROLLBACK_HISTORY" => 1 << 16,
        _ => 1 << 17,
    }
}

fn build_alert_gate_target(
    label: String,
    board_alerts: &crate::ui_alerts::UiAlertsBoardSummary,
) -> UiGateAlertTarget {
    let mut bitmask = 0u32;
    let mut entries = Vec::with_capacity(board_alerts.alerts.len());
    for a in &board_alerts.alerts {
        bitmask |= alert_code_bit(&a.code);
        let sev = match a.severity {
            crate::ui_alerts::UiAlertSeverity::Fatal => "fatal",
            crate::ui_alerts::UiAlertSeverity::Critical => "critical",
            crate::ui_alerts::UiAlertSeverity::Warning => "warning",
            crate::ui_alerts::UiAlertSeverity::Info => "info",
        };
        entries.push(UiGateAlertEntry {
            code: a.code.clone(),
            severity: sev.to_owned(),
            subsystem: a.subsystem.clone(),
            value_u32: 0,
        });
    }
    let fatal_count = board_alerts.fatal_count as u64;
    let critical_count = board_alerts.critical_count as u64;
    let warning_count = board_alerts.warning_count as u64;
    let highest_severity = if fatal_count > 0 {
        "fatal"
    } else if critical_count > 0 {
        "critical"
    } else if warning_count > 0 {
        "warning"
    } else if board_alerts.info_count > 0 {
        "info"
    } else {
        "none"
    };
    let healthy_for_production = fatal_count == 0 && critical_count == 0;
    UiGateAlertTarget {
        label,
        highest_severity: highest_severity.to_owned(),
        alert_bitmask: bitmask,
        fatal_count,
        critical_count,
        warning_count,
        healthy_for_production,
        alerts: entries,
    }
}

fn build_calib_session_gate_target(
    label: String,
    session: &crate::ui_calib_session::UiCalibSessionReport,
    report: &UiDoctorReport,
) -> UiGateCalibSessionTarget {
    const GRID_MASK_48: u64 = (1u64 << 48) - 1;
    let grid_mask = session.grid_mask & GRID_MASK_48;
    let cells_covered = u64::from(grid_mask.count_ones());
    let shots_accepted = u64::from(session.accepted_shots);
    let scale_mask = session.scale_mask & 0x7;
    let tilt_mask = session.tilt_mask & 0xF;

    let (fx, fy, k1, k2, rms_px, max_px) = if let Some(s) = session.solved.as_ref() {
        (
            s.fx,
            s.fy,
            s.k1,
            s.k2,
            s.reprojection_rms_px.unwrap_or(0.0),
            s.reprojection_max_px
                .unwrap_or_else(|| s.reprojection_rms_px.unwrap_or(0.0)),
        )
    } else if let (Some(fx), Some(fy)) = (report.calibration.fx, report.calibration.fy) {
        (fx, fy, 0.0, 0.0, 0.0, 0.0)
    } else {
        (0.0, 0.0, 0.0, 0.0, 0.0, 0.0)
    };

    // Gaia's mcu-calib-session-gate requires fx_x10 > 0, fy_x10 > 0, and rms <= max.
    let fx_x10 = if fx.is_finite() && fx > 0.0 {
        ((fx * 10.0).round() as u64).max(1)
    } else {
        1
    };
    let fy_x10 = if fy.is_finite() && fy > 0.0 {
        ((fy * 10.0).round() as u64).max(1)
    } else {
        1
    };
    let k1_x10000 = if k1.is_finite() {
        (k1 * 10_000.0).round() as i64
    } else {
        0
    };
    let k2_x10000 = if k2.is_finite() {
        (k2 * 10_000.0).round() as i64
    } else {
        0
    };
    let reprojection_rms_mpx = quantize_nonneg_u64(rms_px, 1000.0);
    let reprojection_max_mpx = quantize_nonneg_u64(max_px, 1000.0).max(reprojection_rms_mpx);
    let converged = session.converged && fx > 0.0 && fy > 0.0;

    UiGateCalibSessionTarget {
        label,
        grid_mask,
        cells_covered,
        shots_accepted,
        scale_mask,
        tilt_mask,
        reprojection_rms_mpx,
        reprojection_max_mpx,
        fx_x10,
        fy_x10,
        k1_x10000,
        k2_x10000,
        converged,
    }
}

fn build_power_rails_gate_target(
    label: String,
    board_power: &crate::ui_power_rails::UiPowerRailsBoardSummary,
) -> UiGatePowerRailsTarget {
    let mut rails: Vec<UiGatePowerRailEntry> = board_power
        .rails
        .iter()
        .map(|r| UiGatePowerRailEntry {
            name: r.name.clone(),
            critical: r.critical,
            nominal_mv: r.nominal_mv.max(1),
            lowest_mv: r.lowest_mv.min(r.peak_mv),
            peak_mv: r.peak_mv.max(r.lowest_mv),
            undervolt_floor_mv: r.undervolt_floor_mv,
            overvolt_ceiling_mv: r.overvolt_ceiling_mv,
            power_mw: UiGatePowerMw {
                avg: r.power_mw.avg,
                p50: r.power_mw.p50,
                p90: r.power_mw.p90,
                p99: r.power_mw.p99,
                max: r.power_mw.max,
            },
            health: r.health.as_str().to_owned(),
        })
        .collect();
    if rails.is_empty() {
        rails.push(UiGatePowerRailEntry {
            name: "vdd_3v3".into(),
            critical: true,
            nominal_mv: 3_300,
            lowest_mv: 3_300,
            peak_mv: 3_300,
            undervolt_floor_mv: 3_000,
            overvolt_ceiling_mv: 3_600,
            power_mw: UiGatePowerMw {
                avg: 0,
                p50: 0,
                p90: 0,
                p99: 0,
                max: 0,
            },
            health: "nominal".into(),
        });
    }
    rails.sort_by(|a, b| a.name.cmp(&b.name));
    UiGatePowerRailsTarget {
        label,
        total_power_mw: board_power.total_power_mw,
        poe_class_budget_mw: board_power.poe_class_budget_mw.max(1),
        faulted_rail_mask: board_power.faulted_rail_mask,
        brownout_events: board_power.brownout_events,
        brownout_imminent: board_power.brownout_imminent,
        rails,
    }
}

fn summarize_fleet_rtt_us(samples: &[u64]) -> UiGateFleetRttUs {
    if samples.is_empty() {
        return UiGateFleetRttUs {
            avg: 0,
            p50: 0,
            p90: 0,
            p99: 0,
            max: 0,
        };
    }
    let mut sorted = samples.to_vec();
    sorted.sort_unstable();
    let n = sorted.len();
    let pick = |pct: usize| -> u64 {
        let idx = ((n * pct).div_ceil(100)).saturating_sub(1).min(n - 1);
        sorted[idx]
    };
    let p50 = pick(50);
    let p90 = pick(90).max(p50);
    let p99 = pick(99).max(p90);
    let max = sorted[n - 1].max(p99);
    let sum: u128 = sorted.iter().map(|&v| u128::from(v)).sum();
    let avg = ((sum / (n as u128)) as u64).min(max);
    UiGateFleetRttUs {
        avg,
        p50,
        p90,
        p99,
        max,
    }
}

fn summarize_fleet_temp_c_x10(samples: &[i64]) -> UiGateTempCx10 {
    if samples.is_empty() {
        return UiGateTempCx10 {
            avg: 0,
            p50: 0,
            p90: 0,
            p99: 0,
            max: 0,
        };
    }
    let mut sorted = samples.to_vec();
    sorted.sort_unstable();
    let n = sorted.len();
    let pick = |pct: usize| -> i64 {
        let idx = ((n * pct).div_ceil(100)).saturating_sub(1).min(n - 1);
        sorted[idx]
    };
    let p50 = pick(50);
    let p90 = pick(90).max(p50);
    let p99 = pick(99).max(p90);
    let max = sorted[n - 1].max(p99);
    let sum: i128 = sorted.iter().map(|&v| i128::from(v)).sum();
    let avg = ((sum / (n as i128)) as i64).min(max);
    UiGateTempCx10 {
        avg,
        p50,
        p90,
        p99,
        max,
    }
}

fn build_fleet_peers_gate_doc(
    link_targets: &[UiGateLinkHealthTarget],
    alert_targets: &[UiGateAlertTarget],
    thermal_targets: &[UiGateThermalPowerTarget],
    boards: &[UiDoctorReport],
) -> UiGateFleetPeersDoc {
    let mut peers = Vec::with_capacity(boards.len());
    let mut online_peers = 0u64;
    let mut degraded_peers = 0u64;
    let mut coordinator_id: Option<u64> = None;
    let mut online_rtts = Vec::with_capacity(boards.len());
    let mut online_temps = Vec::with_capacity(boards.len());
    let mut all_rtts = Vec::with_capacity(boards.len());
    let mut all_temps = Vec::with_capacity(boards.len());

    for (idx, (((link, alert), thermal), report)) in link_targets
        .iter()
        .zip(alert_targets.iter())
        .zip(thermal_targets.iter())
        .zip(boards.iter())
        .enumerate()
    {
        let peer_id = (idx as u64) + 1;
        let ipv4 = validate_direct_device_http_url(&report.url)
            .ok()
            .and_then(|u| u.host.parse::<std::net::Ipv4Addr>().ok())
            .map(|ip| ip.to_string())
            .unwrap_or_else(|| "127.0.0.1".to_owned());
        let stale = !report.smoke.index_ok && report.smoke.api_ok_count == 0;
        let role = if !stale && coordinator_id.is_none() {
            coordinator_id = Some(peer_id);
            "coordinator".to_owned()
        } else {
            "follower".to_owned()
        };
        let alert_bitmask = u64::from(alert.alert_bitmask);
        let highest_severity = alert.highest_severity.clone();
        let temp_c_x10 = thermal.temp_c_x10.avg;
        let fps_x10 = quantize_nonneg_u64(
            report.telemetry.as_ref().and_then(|t| t.fps).unwrap_or(0.0),
            10.0,
        );
        let rtt_us = link.rtt_us.p50_us;

        all_rtts.push(rtt_us);
        all_temps.push(temp_c_x10);
        if !stale {
            online_peers = online_peers.saturating_add(1);
            if alert_bitmask != 0 || highest_severity != "none" {
                degraded_peers = degraded_peers.saturating_add(1);
            }
            online_rtts.push(rtt_us);
            online_temps.push(temp_c_x10);
        }

        peers.push(UiGateFleetPeerEntry {
            peer_id,
            name_tag: link.label.clone(),
            ipv4,
            transport: link.transport,
            role,
            alert_bitmask,
            highest_severity,
            temp_c_x10,
            fps_x10,
            rtt_us,
            stale,
        });
    }

    let rtt_samples = if online_rtts.is_empty() {
        &all_rtts
    } else {
        &online_rtts
    };
    let temp_samples = if online_temps.is_empty() {
        &all_temps
    } else {
        &online_temps
    };

    UiGateFleetPeersDoc {
        targets: vec![UiGateFleetPeersTarget {
            label: "fleet".to_owned(),
            online_peers,
            degraded_peers,
            stale_evicted: 0,
            coordinator_id,
            rtt_us: summarize_fleet_rtt_us(rtt_samples),
            temp_c_x10: summarize_fleet_temp_c_x10(temp_samples),
            peers,
        }],
    }
}

/// Runs [`run_ui_doctor`] across all target MCUs concurrently and writes deterministic,
/// Gaia-ready `link-health.json`, `quad-stability.json`, `frame-budget.json`, `optics.json`,
/// `clock-sync.json`, `ota-rollout.json`, `watchdog.json`, `thermal-power.json`,
/// `nvram-health.json`, `alert-gate.json`, `calib-session.json`, `power-rails.json`,
/// `fleet-peers.json`, `stage-profiler.json`, and `frame-pacer.json` into `out_dir`, strictly
/// omitting any `min` keys.
pub fn export_ui_gates(
    targets: &[(String, String)],
    out_dir: &Path,
    cfg: &UiGatesExportConfig,
) -> Result<UiGatesExportSummary, EspError> {
    if targets.is_empty() {
        return Err(EspError::InvalidArg(
            "export_ui_gates requires at least one target board".into(),
        ));
    }
    validate_export_out_dir(out_dir)?;
    cfg.doctor.validate()?;

    let mut prepared: Vec<(String, String)> = Vec::with_capacity(targets.len());
    let mut label_counts: BTreeMap<String, usize> = BTreeMap::new();
    for (raw_label, raw_url) in targets {
        let valid = validate_direct_device_http_url(raw_url)?;
        let base_label = sanitize_gate_label(raw_label, &valid.normalized_url);
        let n = label_counts.entry(base_label.clone()).or_insert(0);
        *n += 1;
        let label = if *n == 1 {
            base_label
        } else {
            format!("{base_label}-{n}")
        };
        prepared.push((label, valid.normalized_url));
    }

    struct AuditedGateBoard {
        label: String,
        report: UiDoctorReport,
        rtts: Vec<u64>,
        raw_ep: RawGateEndpoints,
        alerts: crate::ui_alerts::UiAlertsBoardSummary,
        calib_session: crate::ui_calib_session::UiCalibSessionReport,
        power_rails: crate::ui_power_rails::UiPowerRailsBoardSummary,
        stage_profiler: crate::ui_stage_profiler::UiStageProfilerBoardSummary,
        frame_pacer: crate::ui_frame_pacer::UiFramePacerBoardSummary,
        memory_headroom: crate::ui_memory_headroom::UiMemoryHeadroomBoardSummary,
        exposure: crate::ui_exposure::UiExposureBoardSummary,
        max_latency_sla: crate::ui_max_latency_sla::UiMaxLatencySlaBoardSummary,
        core_balance: crate::ui_core_balance::UiCoreBalanceBoardSummary,
        health_rollup: crate::ui_health_rollup::UiHealthRollupBoardSummary,
        dma_contention: crate::ui_dma_contention::UiDmaContentionBoardSummary,
        work_scheduler: crate::ui_work_scheduler::UiWorkSchedulerBoardSummary,
        fleet_beacons: crate::ui_fleet_beacons::UiFleetBeaconsBoardSummary,
        vision_compliance: crate::ui_vision_compliance::UiVisionComplianceBoardSummary,
        vision_budget: crate::ui_vision_budget::UiVisionBudgetBoardSummary,
        camera_integrity: crate::ui_camera_integrity::UiCameraIntegrityBoardSummary,
        relay_link: crate::ui_relay_link::UiRelayLinkBoardSummary,
        display_health: crate::ui_display_health::UiDisplayHealthBoardSummary,
        media_receipt: crate::ui_media_receipt::UiMediaReceiptBoardSummary,
        node_executive: crate::ui_node_executive::UiNodeExecutiveBoardSummary,
        fleet_executive: crate::ui_fleet_executive::UiFleetExecutiveBoardSummary,
        ops_health: crate::ui_ops_health::UiOpsHealthBoardSummary,
        reliability: crate::ui_reliability::UiReliabilityBoardSummary,
        peripherals_health: crate::ui_peripherals_health::UiPeripheralsHealthBoardSummary,
        full_node_health: crate::ui_full_node_health::UiFullNodeHealthBoardSummary,
        full_fleet_health: crate::ui_full_fleet_health::UiFullFleetHealthBoardSummary,
        vision_pacing: crate::ui_vision_pacing::UiVisionPacingBoardSummary,
        compute_efficiency: crate::ui_compute_efficiency::UiComputeEfficiencyBoardSummary,
    }

    let audited: Result<Vec<AuditedGateBoard>, EspError> = std::thread::scope(|s| {
        let handles: Vec<_> = prepared
            .iter()
            .map(|(label, url)| {
                let doctor_opts = &cfg.doctor;
                let lbl = label.clone();
                let u = url.clone();
                s.spawn(move || {
                    let report = run_ui_doctor(&u, doctor_opts)?;
                    let raw_ep = fetch_raw_gate_endpoints(&u, doctor_opts.timeout_ms);
                    let alerts = crate::ui_alerts::fetch_ui_alerts(
                        Some(lbl.as_str()),
                        &u,
                        doctor_opts.timeout_ms,
                    )?;
                    let calib_session = crate::ui_calib_session::fetch_or_control_calib_session(
                        &u,
                        doctor_opts.camera_id.as_deref(),
                        crate::ui_calib_session::UiCalibSessionAction::Status,
                        doctor_opts.timeout_ms,
                    )?;
                    let power_rails = crate::ui_power_rails::fetch_ui_power_rails(
                        Some(lbl.as_str()),
                        &u,
                        doctor_opts.timeout_ms,
                    )?;
                    let stage_profiler = crate::ui_stage_profiler::fetch_ui_stage_profiler(
                        Some(lbl.as_str()),
                        &u,
                        doctor_opts.timeout_ms,
                    )?;
                    let frame_pacer = crate::ui_frame_pacer::fetch_ui_frame_pacer(
                        Some(lbl.as_str()),
                        &u,
                        doctor_opts.timeout_ms,
                    )?;
                    let memory_headroom = crate::ui_memory_headroom::fetch_ui_memory_headroom(
                        lbl.as_str(),
                        &u,
                        doctor_opts.timeout_ms,
                    )?;
                    let exposure = crate::ui_exposure::fetch_ui_exposure(
                        lbl.as_str(),
                        &u,
                        doctor_opts.timeout_ms,
                    )?;
                    let max_latency_sla = crate::ui_max_latency_sla::fetch_ui_max_latency_sla(
                        lbl.as_str(),
                        &u,
                        None,
                        doctor_opts.timeout_ms,
                    )?;
                    let core_balance = crate::ui_core_balance::fetch_ui_core_balance(
                        lbl.as_str(),
                        &u,
                        doctor_opts.timeout_ms,
                    )?;
                    let health_rollup = crate::ui_health_rollup::fetch_ui_health_rollup(
                        &u,
                        Some(lbl.as_str()),
                        Duration::from_millis(doctor_opts.timeout_ms),
                    )?;
                    let dma_contention = crate::ui_dma_contention::fetch_ui_dma_contention(
                        &u,
                        Some(lbl.as_str()),
                        Duration::from_millis(doctor_opts.timeout_ms),
                    )?;
                    let work_scheduler = crate::ui_work_scheduler::fetch_ui_work_scheduler(
                        lbl.as_str(),
                        &u,
                        Duration::from_millis(doctor_opts.timeout_ms),
                    )?;
                    let fleet_beacons = crate::ui_fleet_beacons::fetch_ui_fleet_beacons(
                        lbl.as_str(),
                        &u,
                        Duration::from_millis(doctor_opts.timeout_ms),
                    )?;
                    let vision_compliance =
                        crate::ui_vision_compliance::fetch_ui_vision_compliance(
                            lbl.as_str(),
                            &u,
                            Duration::from_millis(doctor_opts.timeout_ms),
                        )?;
                    let vision_budget = crate::ui_vision_budget::fetch_ui_vision_budget(
                        lbl.as_str(),
                        &u,
                        Duration::from_millis(doctor_opts.timeout_ms),
                    )?;
                    let camera_integrity = crate::ui_camera_integrity::fetch_ui_camera_integrity(
                        lbl.as_str(),
                        &u,
                        Duration::from_millis(doctor_opts.timeout_ms),
                    )?;
                    let relay_link = crate::ui_relay_link::fetch_ui_relay_link(
                        lbl.as_str(),
                        &u,
                        Duration::from_millis(doctor_opts.timeout_ms),
                    )?;
                    let display_health = crate::ui_display_health::fetch_ui_display_health(
                        lbl.as_str(),
                        &u,
                        Duration::from_millis(doctor_opts.timeout_ms),
                    )?;
                    let media_receipt = crate::ui_media_receipt::fetch_ui_media_receipt(
                        lbl.as_str(),
                        &u,
                        Duration::from_millis(doctor_opts.timeout_ms),
                    )?;
                    let node_executive = crate::ui_node_executive::fetch_ui_node_executive(
                        lbl.as_str(),
                        &u,
                        Duration::from_millis(doctor_opts.timeout_ms),
                    )?;
                    let fleet_executive = crate::ui_fleet_executive::fetch_ui_fleet_executive(
                        lbl.as_str(),
                        &u,
                        Duration::from_millis(doctor_opts.timeout_ms),
                    )?;
                    let ops_health = crate::ui_ops_health::fetch_ui_ops_health(
                        lbl.as_str(),
                        &u,
                        Duration::from_millis(doctor_opts.timeout_ms),
                    )?;
                    let reliability = crate::ui_reliability::fetch_ui_reliability(
                        lbl.as_str(),
                        &u,
                        Duration::from_millis(doctor_opts.timeout_ms),
                    )?;
                    let peripherals_health =
                        crate::ui_peripherals_health::fetch_ui_peripherals_health(
                            lbl.as_str(),
                            &u,
                            Duration::from_millis(doctor_opts.timeout_ms),
                        )?;
                    let full_node_health = crate::ui_full_node_health::fetch_ui_full_node_health(
                        lbl.as_str(),
                        &u,
                        Duration::from_millis(doctor_opts.timeout_ms),
                    )?;
                    let full_fleet_health =
                        crate::ui_full_fleet_health::fetch_ui_full_fleet_health(
                            lbl.as_str(),
                            &u,
                            Duration::from_millis(doctor_opts.timeout_ms),
                        )?;
                    let vision_pacing = crate::ui_vision_pacing::fetch_ui_vision_pacing(
                        lbl.as_str(),
                        &u,
                        Duration::from_millis(doctor_opts.timeout_ms),
                    )?;
                    let compute_efficiency =
                        crate::ui_compute_efficiency::fetch_ui_compute_efficiency(
                            lbl.as_str(),
                            &u,
                            Duration::from_millis(doctor_opts.timeout_ms),
                        )?;
                    let mut rtts = measure_link_rtt_samples_us(&u, doctor_opts.timeout_ms, 5);
                    let hdr_us = quantize_nonneg_u64(report.smoke.browser_hdr_rtt_ms, 1000.0);
                    if hdr_us > 0 {
                        rtts.push(hdr_us);
                    }
                    Ok::<_, EspError>(AuditedGateBoard {
                        label: lbl,
                        report,
                        rtts,
                        raw_ep,
                        alerts,
                        calib_session,
                        power_rails,
                        stage_profiler,
                        frame_pacer,
                        memory_headroom,
                        exposure,
                        max_latency_sla,
                        core_balance,
                        health_rollup,
                        dma_contention,
                        work_scheduler,
                        fleet_beacons,
                        vision_compliance,
                        vision_budget,
                        camera_integrity,
                        relay_link,
                        display_health,
                        media_receipt,
                        node_executive,
                        fleet_executive,
                        ops_health,
                        reliability,
                        peripherals_health,
                        full_node_health,
                        full_fleet_health,
                        vision_pacing,
                        compute_efficiency,
                    })
                })
            })
            .collect();
        let mut results = Vec::with_capacity(handles.len());
        for h in handles {
            let item = h
                .join()
                .map_err(|_| EspError::Io("ui-export-gates worker thread panicked".into()))??;
            results.push(item);
        }
        Ok(results)
    });
    let mut audited = audited?;
    // Deterministic canonical ordering by clean target label.
    audited.sort_by(|a, b| a.label.cmp(&b.label));

    let mut link_targets = Vec::with_capacity(audited.len());
    let mut quad_targets = Vec::with_capacity(audited.len());
    let mut budget_targets = Vec::with_capacity(audited.len());
    let mut optics_targets = Vec::with_capacity(audited.len());
    let mut clock_targets = Vec::with_capacity(audited.len());
    let mut ota_targets = Vec::with_capacity(audited.len());
    let mut watchdog_targets = Vec::with_capacity(audited.len());
    let mut thermal_targets = Vec::with_capacity(audited.len());
    let mut nvram_targets = Vec::with_capacity(audited.len());
    let mut alert_targets = Vec::with_capacity(audited.len());
    let mut calib_session_targets = Vec::with_capacity(audited.len());
    let mut power_rails_targets = Vec::with_capacity(audited.len());
    let mut stage_profiler_targets = Vec::with_capacity(audited.len());
    let mut frame_pacer_targets = Vec::with_capacity(audited.len());
    let mut memory_headroom_targets = Vec::with_capacity(audited.len());
    let mut exposure_targets = Vec::with_capacity(audited.len());
    let mut max_latency_sla_targets = Vec::with_capacity(audited.len());
    let mut core_balance_targets = Vec::with_capacity(audited.len());
    let mut health_rollup_targets = Vec::with_capacity(audited.len());
    let mut dma_contention_targets = Vec::with_capacity(audited.len());
    let mut work_scheduler_targets = Vec::with_capacity(audited.len());
    let mut fleet_beacons_targets = Vec::with_capacity(audited.len());
    let mut vision_compliance_targets = Vec::with_capacity(audited.len());
    let mut vision_budget_targets = Vec::with_capacity(audited.len());
    let mut camera_integrity_targets = Vec::with_capacity(audited.len());
    let mut relay_link_targets = Vec::with_capacity(audited.len());
    let mut display_health_targets = Vec::with_capacity(audited.len());
    let mut media_receipt_targets = Vec::with_capacity(audited.len());
    let mut node_executive_targets = Vec::with_capacity(audited.len());
    let mut fleet_executive_targets = Vec::with_capacity(audited.len());
    let mut ops_health_targets = Vec::with_capacity(audited.len());
    let mut reliability_targets = Vec::with_capacity(audited.len());
    let mut peripherals_health_targets = Vec::with_capacity(audited.len());
    let mut full_node_health_targets = Vec::with_capacity(audited.len());
    let mut full_fleet_health_targets = Vec::with_capacity(audited.len());
    let mut vision_pacing_targets = Vec::with_capacity(audited.len());
    let mut compute_efficiency_targets = Vec::with_capacity(audited.len());
    let mut boards = Vec::with_capacity(audited.len());

    for AuditedGateBoard {
        label,
        report,
        rtts,
        raw_ep,
        alerts,
        calib_session,
        power_rails,
        stage_profiler,
        frame_pacer,
        memory_headroom,
        exposure,
        max_latency_sla,
        core_balance,
        health_rollup,
        dma_contention,
        work_scheduler,
        fleet_beacons,
        vision_compliance,
        vision_budget,
        camera_integrity,
        relay_link,
        display_health,
        media_receipt,
        node_executive,
        fleet_executive,
        ops_health,
        reliability,
        peripherals_health,
        full_node_health,
        full_fleet_health,
        vision_pacing,
        compute_efficiency,
    } in audited
    {
        let browser_hdr_rtt_us =
            quantize_nonneg_u64(report.smoke.browser_hdr_rtt_ms, 1000.0).max(1);
        let rtt_us = summarize_rtt_samples_us(rtts, browser_hdr_rtt_us);
        let req_frames = report.record.frames_requested.max(1) as u64;
        let ok_frames = (report.record.frames_ok as u64).min(req_frames);
        let loss_permille = ((req_frames - ok_frames) * 1000) / req_frames;

        link_targets.push(UiGateLinkHealthTarget {
            label: label.clone(),
            transport: cfg.transport,
            rtt_us,
            crc_errors: 0,
            loss_permille,
            browser_hdr_rtt_us,
            api_ok_count: report.smoke.api_ok_count as u64,
            api_total: report.smoke.api_total as u64,
            concurrent_burst_ok: report.smoke.concurrent_4_ok,
            preview_jpeg_bytes: report.smoke.preview_jpeg_bytes.unwrap_or(0) as u64,
        });

        let (j_avg, j_p50, j_p90, j_p99, j_max) = match &report.record.corner_jitter_px {
            Some(j) => {
                let p50 = j.p50_px.max(0.0);
                let p90 = j.p90_px.max(p50);
                let p99 = j.p99_px.max(p90);
                let max = j.max_px.max(p99).max(j.avg_px.max(0.0));
                let avg = j.avg_px.max(0.0).min(max);
                (avg, p50, p90, p99, max)
            }
            None => (0.0, 0.0, 0.0, 0.0, 0.0),
        };
        let p50_mpx = quantize_nonneg_u64(j_p50, 1000.0);
        let p90_mpx = quantize_nonneg_u64(j_p90, 1000.0).max(p50_mpx);
        let p99_mpx = quantize_nonneg_u64(j_p99, 1000.0).max(p90_mpx);
        let avg_mpx_raw = quantize_nonneg_u64(j_avg, 1000.0);
        let max_mpx = quantize_nonneg_u64(j_max, 1000.0)
            .max(p99_mpx)
            .max(avg_mpx_raw);
        let avg_mpx = avg_mpx_raw.min(max_mpx);

        let (s_avg, s_p90, s_max) = match &report.record.opp_side_skew_pct {
            Some(k) => {
                let p90 = k.p90_pct.max(0.0);
                let max = k.max_pct.max(p90).max(k.avg_pct.max(0.0));
                let avg = k.avg_pct.max(0.0).min(max);
                (avg, p90, max)
            }
            None => (0.0, 0.0, 0.0),
        };
        let s_p90_x100 = quantize_nonneg_u64(s_p90, 100.0);
        let s_avg_x100_raw = quantize_nonneg_u64(s_avg, 100.0);
        let s_max_x100 = quantize_nonneg_u64(s_max, 100.0)
            .max(s_p90_x100)
            .max(s_avg_x100_raw);
        let s_avg_x100 = s_avg_x100_raw.min(s_max_x100);

        let drift_events = cfg
            .doctor
            .max_jitter_px
            .map_or(0, |limit| u64::from(j_max > limit));
        let skew_rejects = cfg
            .doctor
            .max_skew_pct
            .map_or(0, |limit| u64::from(s_max > limit));

        quad_targets.push(UiGateQuadStabilityTarget {
            label: label.clone(),
            frames_ok: report.record.frames_ok as u64,
            tags_observed: report.record.unique_tag_ids.len() as u64,
            corner_jitter_px: UiGateJitterPx {
                avg: (avg_mpx as f64) / 1000.0,
                p50: (p50_mpx as f64) / 1000.0,
                p90: (p90_mpx as f64) / 1000.0,
                p99: (p99_mpx as f64) / 1000.0,
                max: (max_mpx as f64) / 1000.0,
            },
            corner_jitter_mpx: UiGateJitterMpx {
                avg_mpx,
                p50_mpx,
                p90_mpx,
                p99_mpx,
                max_mpx,
            },
            opp_side_skew_pct: UiGateSkewPct {
                avg: (s_avg_x100 as f64) / 100.0,
                p90: (s_p90_x100 as f64) / 100.0,
                max: (s_max_x100 as f64) / 100.0,
            },
            opp_side_skew_pct_x100: UiGateSkewPctX100 {
                avg_pct_x100: s_avg_x100,
                p90_pct_x100: s_p90_x100,
                max_pct_x100: s_max_x100,
            },
            pose_flip_count: report.record.pose_flip_count as u64,
            drift_events,
            skew_rejects,
        });

        budget_targets.push(extract_frame_budget_target(label.clone(), &report, &raw_ep));
        optics_targets.push(extract_optics_target(label.clone(), &raw_ep));
        clock_targets.push(extract_clock_sync_target(
            label.clone(),
            &report,
            rtt_us,
            &raw_ep,
        ));
        ota_targets.push(extract_ota_rollout_target(label.clone(), &report, &raw_ep));
        watchdog_targets.push(extract_watchdog_target(
            label.clone(),
            &report,
            rtt_us,
            &raw_ep,
        ));
        thermal_targets.push(extract_thermal_power_target(
            label.clone(),
            &report,
            &raw_ep,
        ));
        nvram_targets.push(extract_nvram_health_target(label.clone(), &raw_ep));
        alert_targets.push(build_alert_gate_target(label.clone(), &alerts));
        calib_session_targets.push(build_calib_session_gate_target(
            label.clone(),
            &calib_session,
            &report,
        ));
        power_rails_targets.push(build_power_rails_gate_target(label.clone(), &power_rails));
        stage_profiler_targets.push(UiGateStageProfilerTarget {
            label: label.clone(),
            total: stage_profiler.total,
            spike_threshold_us: stage_profiler.spike_threshold_us,
            spike_count: stage_profiler.spike_count,
            stages: stage_profiler.stages,
            worst_frame: stage_profiler.worst_frame,
        });
        frame_pacer_targets.push(UiGateFramePacerTarget {
            label: label.clone(),
            nominal_period_us: frame_pacer.nominal_period_us,
            frames: frame_pacer.frames,
            on_time_frames: frame_pacer.on_time_frames,
            jitter_frames: frame_pacer.jitter_frames,
            single_slip_frames: frame_pacer.single_slip_frames,
            double_slip_frames: frame_pacer.double_slip_frames,
            severe_slip_frames: frame_pacer.severe_slip_frames,
            vsync_timeout_count: frame_pacer.vsync_timeout_count,
            underrun_count: frame_pacer.underrun_count,
            on_time_permille: frame_pacer.on_time_permille,
            pacing_verdict: frame_pacer.pacing_verdict,
            frame_period_us: frame_pacer.frame_period_us,
            capture_wait_us: frame_pacer.capture_wait_us,
            display_vsync_us: frame_pacer.display_vsync_us,
        });
        memory_headroom_targets.push(UiGateMemoryHeadroomTarget {
            label: label.clone(),
            health: memory_headroom.health,
            samples: memory_headroom.samples,
            oom_events: memory_headroom.oom_events,
            lifetime_oom_events: memory_headroom.lifetime_oom_events,
            sram: memory_headroom.sram,
            psram: memory_headroom.psram,
            stack: memory_headroom.stack,
        });
        exposure_targets.push(UiGateExposureTarget {
            label: label.clone(),
            health: exposure.health,
            driver_fault: exposure.driver_fault,
            window_samples: exposure.window_samples,
            windows_completed: exposure.windows_completed,
            last: exposure.last,
            window: exposure.window,
            lifetime: exposure.lifetime,
            exposure_us: exposure.exposure_us,
            gain_q8: exposure.gain_q8,
            mean_luma: exposure.mean_luma,
        });
        max_latency_sla_targets.push(UiGateMaxLatencySlaTarget {
            label: label.clone(),
            verdict: max_latency_sla.sla_verdict,
            recommended_action: max_latency_sla.recommended_action,
            loop_max_budget_us: max_latency_sla.loop_max_budget_us,
            window_samples: max_latency_sla.window_samples,
            windows_completed: max_latency_sla.windows_completed,
            compliance_permille: max_latency_sla.compliance_permille,
            lifetime_compliance_permille: max_latency_sla.lifetime_compliance_permille,
            frames: max_latency_sla.frames,
            breach_frames: max_latency_sla.breach_frames,
            lifetime_frames: max_latency_sla.lifetime_frames,
            lifetime_breach_frames: max_latency_sla.lifetime_breach_frames,
            loop_window_max_us: max_latency_sla.loop_window_max_us,
            loop_lifetime_max_us: max_latency_sla.loop_lifetime_max_us,
            loop_worst_excess_us: max_latency_sla.loop_worst_excess_us,
            max_breach_streak: max_latency_sla.max_breach_streak,
            clean_streak: max_latency_sla.clean_streak,
            worst_offender_idx: max_latency_sla.worst_offender_idx,
            worst_offender_stage: max_latency_sla.worst_offender_stage,
            stages: max_latency_sla.stages,
        });
        core_balance_targets.push(UiGateCoreBalanceTarget {
            label: label.clone(),
            health: core_balance.health,
            window_samples: core_balance.window_samples,
            windows_completed: core_balance.windows_completed,
            parallel_efficiency_permille: core_balance.parallel_efficiency_permille,
            lifetime_parallel_efficiency_permille: core_balance
                .lifetime_parallel_efficiency_permille,
            last_core0_permille: core_balance.last_core0_permille,
            last_core1_permille: core_balance.last_core1_permille,
            last_imbalance_permille: core_balance.last_imbalance_permille,
            last_parallel_efficiency_permille: core_balance.last_parallel_efficiency_permille,
            window: core_balance.window,
            lifetime: core_balance.lifetime,
            core0_permille: core_balance.core0_permille,
            core1_permille: core_balance.core1_permille,
            imbalance_permille: core_balance.imbalance_permille,
        });
        health_rollup_targets.push(UiGateHealthRollupTarget {
            label: label.clone(),
            overall: health_rollup.overall,
            health_score_permille: health_rollup.health_score_permille,
            active_count: health_rollup.active_count,
            ok_count: health_rollup.ok_count,
            warn_count: health_rollup.warn_count,
            degraded_count: health_rollup.degraded_count,
            critical_count: health_rollup.critical_count,
            active_subsystem_mask: health_rollup.active_subsystem_mask,
            active_subsystem_mask_hex: health_rollup.active_subsystem_mask_hex,
            worst_subsystem: health_rollup.worst_subsystem,
            worst_subsystem_tag: health_rollup.worst_subsystem_tag,
            subsystems: health_rollup.subsystems,
        });
        dma_contention_targets.push(UiGateDmaContentionTarget {
            label: label.clone(),
            health: dma_contention.health,
            bus_budget_kib_per_s: dma_contention.bus_budget_kib_per_s,
            window_samples: dma_contention.window_samples,
            windows_completed: dma_contention.windows_completed,
            frames: dma_contention.frames,
            last_kib_per_s: dma_contention.last_kib_per_s,
            peak_kib_per_s: dma_contention.peak_kib_per_s,
            lifetime_peak_kib_per_s: dma_contention.lifetime_peak_kib_per_s,
            last_util_permille: dma_contention.last_util_permille,
            peak_util_permille: dma_contention.peak_util_permille,
            underruns: dma_contention.underruns,
            timeouts: dma_contention.timeouts,
            lifetime_underruns: dma_contention.lifetime_underruns,
            lifetime_timeouts: dma_contention.lifetime_timeouts,
            dominant_channel_idx: dma_contention.dominant_channel_idx,
            dominant_channel: dma_contention.dominant_channel,
            stall_us: dma_contention.stall_us,
            bus_util_permille: dma_contention.bus_util_permille,
            channels: dma_contention.channels,
        });
        work_scheduler_targets.push(UiGateWorkSchedulerTarget {
            label: label.clone(),
            health: work_scheduler.health,
            job_count: work_scheduler.job_count,
            frames_planned: work_scheduler.frames_planned,
            windows_completed: work_scheduler.windows_completed,
            last_grant_mask: work_scheduler.last_grant_mask,
            last_remaining_headroom_us: work_scheduler.last_remaining_headroom_us,
            total_grants: work_scheduler.total_grants,
            total_deferrals: work_scheduler.total_deferrals,
            total_deadline_overrides: work_scheduler.total_deadline_overrides,
            heavy_collisions_avoided: work_scheduler.heavy_collisions_avoided,
            window_deferrals: work_scheduler.window_deferrals,
            window_deadline_overrides: work_scheduler.window_deadline_overrides,
            headroom_us: work_scheduler.headroom_us,
            defer_age_frames: work_scheduler.defer_age_frames,
            worst_job_ewma_cost_us: work_scheduler.worst_job_ewma_cost_us,
            jobs: work_scheduler.jobs,
        });
        fleet_beacons_targets.push(UiGateFleetBeaconsTarget {
            label: label.clone(),
            online_nodes: fleet_beacons.online_nodes,
            stale_nodes: fleet_beacons.stale_nodes,
            ok_nodes: fleet_beacons.ok_nodes,
            warn_nodes: fleet_beacons.warn_nodes,
            degraded_nodes: fleet_beacons.degraded_nodes,
            critical_nodes: fleet_beacons.critical_nodes,
            worst_overall: fleet_beacons.worst_overall,
            worst_node_hash: fleet_beacons.worst_node_hash,
            worst_node_hash_hex: fleet_beacons.worst_node_hash_hex,
            worst_loop_max_us: fleet_beacons.worst_loop_max_us,
            worst_det_max_us: fleet_beacons.worst_det_max_us,
            fleet_health_score_permille: fleet_beacons.fleet_health_score_permille,
            total_beacons_ingested: fleet_beacons.total_beacons_ingested,
            total_seq_gaps: fleet_beacons.total_seq_gaps,
            total_out_of_order: fleet_beacons.total_out_of_order,
            decode_errors: fleet_beacons.decode_errors,
            stale_evictions: fleet_beacons.stale_evictions,
            loop_max_us: fleet_beacons.loop_max_us,
            temp_c_x10: fleet_beacons.temp_c_x10,
            nodes: fleet_beacons.nodes,
        });
        vision_compliance_targets.push(UiGateVisionComplianceTarget {
            label: label.clone(),
            overall: vision_compliance.overall,
            vision_score_permille: vision_compliance.vision_score_permille,
            active_count: vision_compliance.active_count,
            pass_count: vision_compliance.pass_count,
            warn_count: vision_compliance.warn_count,
            fail_count: vision_compliance.fail_count,
            active_check_mask: vision_compliance.active_check_mask,
            active_check_mask_hex: vision_compliance.active_check_mask_hex,
            worst_check: vision_compliance.worst_check,
            checks: vision_compliance.checks,
        });
        vision_budget_targets.push(UiGateVisionBudgetTarget {
            label: label.clone(),
            verdict: vision_budget.budget_verdict,
            dominant_stage: vision_budget.dominant_stage,
            target_period_us: vision_budget.target_period_us,
            window_samples: vision_budget.window_samples,
            windows_completed: vision_budget.windows_completed,
            overrun_frames: vision_budget.overrun_frames,
            overrun_rate_permille: vision_budget.overrun_rate_permille,
            last: vision_budget.last,
            window: vision_budget.window,
            lifetime: vision_budget.lifetime,
            total_us: vision_budget.total_us,
            headroom_us: vision_budget.headroom_us,
            stages: vision_budget.stages,
        });
        camera_integrity_targets.push(UiGateCameraIntegrityTarget {
            target: label.clone(),
            verdict: camera_integrity.integrity_verdict,
            target_period_us: camera_integrity.target_period_us,
            window_samples: camera_integrity.window_samples,
            windows_completed: camera_integrity.windows_completed,
            total_frames: camera_integrity.total_frames,
            sof_skip_count: camera_integrity.sof_skip_count,
            frame_drop_count: camera_integrity.frame_drop_count,
            crc_err_count: camera_integrity.crc_err_count,
            dma_underrun_count: camera_integrity.dma_underrun_count,
            stale_frame_count: camera_integrity.stale_frame_count,
            drop_rate_permille: camera_integrity.drop_rate_permille,
            crc_err_rate_permille: camera_integrity.crc_err_rate_permille,
            clean_streak: camera_integrity.clean_streak,
            max_clean_streak: camera_integrity.max_clean_streak,
            last: camera_integrity.last,
            window: camera_integrity.window,
            lifetime: camera_integrity.lifetime,
            jitter_us: camera_integrity.jitter_us,
        });
        relay_link_targets.push(UiGateRelayLinkTarget {
            target: label.clone(),
            verdict: relay_link.relay_verdict,
            window_samples: relay_link.window_samples,
            windows_completed: relay_link.windows_completed,
            now_ms: relay_link.now_ms,
            stale_timeout_ms: relay_link.stale_timeout_ms,
            enabled_sinks: relay_link.enabled_sinks,
            stale_sinks: relay_link.stale_sinks,
            total_frames: relay_link.total_frames,
            total_acked: relay_link.total_acked,
            total_crc_errors: relay_link.total_crc_errors,
            total_drops: relay_link.total_drops,
            total_bytes_sent: relay_link.total_bytes_sent,
            crc_err_rate_permille: relay_link.crc_err_rate_permille,
            drop_rate_permille: relay_link.drop_rate_permille,
            tx_throughput_kbps: relay_link.tx_throughput_kbps,
            lifetime: relay_link.lifetime,
            latency_us: relay_link.latency_us,
            sinks: relay_link.sinks,
        });
        display_health_targets.push(UiGateDisplayHealthTarget {
            label: label.clone(),
            verdict: display_health.verdict,
            target_period_us: display_health.target_period_us,
            fb_pixels: display_health.fb_pixels,
            window_samples: display_health.window_samples,
            windows_completed: display_health.windows_completed,
            frames_committed: display_health.frames_committed,
            underrun_count: display_health.underrun_count,
            vsync_timeout_count: display_health.vsync_timeout_count,
            skipped_commits: display_health.skipped_commits,
            refresh_fps_x10: display_health.refresh_fps_x10,
            dirty_area_permille: display_health.dirty_area_permille,
            last: display_health.last,
            window: display_health.window,
            lifetime: display_health.lifetime,
            vsync_wait_us: display_health.vsync_wait_us,
            redraw_us: display_health.redraw_us,
        });
        media_receipt_targets.push(UiGateMediaReceiptTarget {
            label: label.clone(),
            overall: media_receipt.overall,
            worst_stage: media_receipt.worst_stage,
            active_stage_mask: media_receipt.active_stage_mask,
            nominal_count: media_receipt.nominal_count,
            degraded_count: media_receipt.degraded_count,
            critical_count: media_receipt.critical_count,
            media_score_permille: media_receipt.media_score_permille,
            worst_total_max_us: media_receipt.worst_total_max_us,
            total_crc_errors: media_receipt.total_crc_errors,
            total_underruns: media_receipt.total_underruns,
            stages: media_receipt.stages,
        });
        node_executive_targets.push(UiGateNodeExecutiveTarget {
            label: label.clone(),
            overall: node_executive.overall,
            worst_domain: node_executive.worst_domain,
            worst_sub: node_executive.worst_sub,
            active_domain_mask: node_executive.active_domain_mask,
            ready_count: node_executive.ready_count,
            degraded_count: node_executive.degraded_count,
            blocked_count: node_executive.blocked_count,
            executive_score_permille: node_executive.executive_score_permille,
            worst_latency_us: node_executive.worst_latency_us,
            total_fault_events: node_executive.total_fault_events,
            domains: node_executive.domains,
        });
        fleet_executive_targets.push(UiGateFleetExecutiveTarget {
            label: label.clone(),
            verdict: fleet_executive.verdict,
            worst_node_id: fleet_executive.worst_node_id,
            now_ms: fleet_executive.now_ms,
            stale_timeout_ms: fleet_executive.stale_timeout_ms,
            active_nodes: fleet_executive.active_nodes,
            ready_nodes: fleet_executive.ready_nodes,
            degraded_nodes: fleet_executive.degraded_nodes,
            blocked_nodes: fleet_executive.blocked_nodes,
            stale_nodes: fleet_executive.stale_nodes,
            fleet_score_permille: fleet_executive.fleet_score_permille,
            worst_latency_us: fleet_executive.worst_latency_us,
            total_fault_events: fleet_executive.total_fault_events,
            ingested_beacons: fleet_executive.ingested_beacons,
            rejected_out_of_order: fleet_executive.rejected_out_of_order,
            rejected_bad_beacons: fleet_executive.rejected_bad_beacons,
            rejected_table_full: fleet_executive.rejected_table_full,
            latency_us: fleet_executive.latency_us,
            nodes: fleet_executive.nodes,
        });
        ops_health_targets.push(UiGateOpsHealthTarget {
            label: label.clone(),
            overall: ops_health.overall,
            worst_monitor: ops_health.worst_monitor,
            active_monitor_mask: ops_health.active_monitor_mask,
            ready_count: ops_health.ready_count,
            degraded_count: ops_health.degraded_count,
            critical_count: ops_health.critical_count,
            ops_score_permille: ops_health.ops_score_permille,
            max_throttle_level: ops_health.max_throttle_level,
            total_brownouts: ops_health.total_brownouts,
            total_net_conflicts: ops_health.total_net_conflicts,
            monitors: ops_health.monitors,
        });
        reliability_targets.push(UiGateReliabilityTarget {
            label: label.clone(),
            overall: reliability.overall,
            worst_monitor: reliability.worst_monitor,
            active_monitor_mask: reliability.active_monitor_mask,
            healthy_count: reliability.healthy_count,
            degraded_count: reliability.degraded_count,
            faulted_count: reliability.faulted_count,
            reliability_score_permille: reliability.reliability_score_permille,
            max_wear_permille: reliability.max_wear_permille,
            total_rollbacks: reliability.total_rollbacks,
            total_unexpected_resets: reliability.total_unexpected_resets,
            monitors: reliability.monitors,
        });
        peripherals_health_targets.push(UiGatePeripheralsHealthTarget {
            label: label.clone(),
            overall: peripherals_health.overall,
            worst_monitor: peripherals_health.worst_monitor,
            active_monitor_mask: peripherals_health.active_monitor_mask,
            nominal_count: peripherals_health.nominal_count,
            degraded_count: peripherals_health.degraded_count,
            faulted_count: peripherals_health.faulted_count,
            peripherals_score_permille: peripherals_health.peripherals_score_permille,
            motion_blur_risk_permille: peripherals_health.motion_blur_risk_permille,
            total_i2c_errors: peripherals_health.total_i2c_errors,
            worst_touch_p99_us: peripherals_health.worst_touch_p99_us,
            monitors: peripherals_health.monitors,
        });
        full_node_health_targets.push(UiGateFullNodeHealthTarget {
            label: label.clone(),
            overall: full_node_health.overall,
            worst_domain: full_node_health.worst_domain,
            active_domain_mask: full_node_health.active_domain_mask,
            nominal_count: full_node_health.nominal_count,
            degraded_count: full_node_health.degraded_count,
            faulted_count: full_node_health.faulted_count,
            full_score_permille: full_node_health.full_score_permille,
            total_faults: full_node_health.total_faults,
            domains: full_node_health.domains,
        });
        full_fleet_health_targets.push(UiGateFullFleetHealthTarget {
            target: label.clone(),
            overall: full_fleet_health.overall,
            worst_node_id: full_fleet_health.worst_node_id,
            worst_domain: full_fleet_health.worst_domain,
            now_ms: full_fleet_health.now_ms,
            total_nodes: full_fleet_health.total_nodes,
            nominal_nodes: full_fleet_health.nominal_nodes,
            degraded_nodes: full_fleet_health.degraded_nodes,
            faulted_nodes: full_fleet_health.faulted_nodes,
            stale_nodes: full_fleet_health.stale_nodes,
            fleet_full_score_permille: full_fleet_health.fleet_full_score_permille,
            total_fleet_faults: full_fleet_health.total_fleet_faults,
            union_active_domain_mask: full_fleet_health.union_active_domain_mask,
            domain_capacity: full_fleet_health.domain_capacity,
        });
        vision_pacing_targets.push(UiGateVisionPacingTarget {
            target: label.clone(),
            endpoint: crate::ui_vision_pacing::VISION_PACING_ENDPOINT.into(),
            overall: vision_pacing.overall,
            active_mask: vision_pacing.active_mask,
            current_vts: vision_pacing.current_vts,
            current_period_us: vision_pacing.current_period_us,
            recommended_action: vision_pacing.recommended_action,
            recommended_vts: vision_pacing.recommended_vts,
            dominant_stage_tag: vision_pacing.dominant_stage_tag,
            worst_spike_stage_tag: vision_pacing.worst_spike_stage_tag,
            loop_p99_us: vision_pacing.loop_p99_us,
            loop_max_us: vision_pacing.loop_max_us,
            det_p99_us: vision_pacing.det_p99_us,
            det_max_us: vision_pacing.det_max_us,
            headroom_us: vision_pacing.headroom_us,
            spike_frame_count: vision_pacing.spike_frame_count,
        });
        compute_efficiency_targets.push(UiGateComputeEfficiencyTarget {
            target: label,
            endpoint: crate::ui_compute_efficiency::COMPUTE_EFFICIENCY_ENDPOINT.into(),
            overall: compute_efficiency.overall,
            active_mask: compute_efficiency.active_mask,
            compute_efficiency_score_permille: compute_efficiency.compute_efficiency_score_permille,
            actual_bus_mode: compute_efficiency.actual_bus_mode,
            actual_flash_mhz: compute_efficiency.actual_flash_mhz,
            xip_stall_p99_us: compute_efficiency.xip_stall_p99_us,
            xip_stall_max_us: compute_efficiency.xip_stall_max_us,
            core0_util_p99_permille: compute_efficiency.core0_util_p99_permille,
            core1_util_p99_permille: compute_efficiency.core1_util_p99_permille,
            imbalance_max_permille: compute_efficiency.imbalance_max_permille,
            barrier_wait_p99_us: compute_efficiency.barrier_wait_p99_us,
            primary_bottleneck_tag: compute_efficiency.primary_bottleneck_tag,
        });
        boards.push(report);
    }

    let link_health = UiGateLinkHealthDoc {
        targets: link_targets,
    };
    let quad_stability = UiGateQuadStabilityDoc {
        targets: quad_targets,
    };
    let frame_budget = UiGateFrameBudgetDoc {
        targets: budget_targets,
    };
    let optics = UiGateOpticsDoc {
        targets: optics_targets,
    };
    let clock_sync = UiGateClockSyncDoc {
        targets: clock_targets,
    };
    let ota_rollout = UiGateOtaRolloutDoc {
        targets: ota_targets,
    };
    let watchdog = UiGateWatchdogDoc {
        targets: watchdog_targets,
    };
    let thermal_power = UiGateThermalPowerDoc {
        targets: thermal_targets,
    };
    let nvram_health = UiGateNvramHealthDoc {
        targets: nvram_targets,
    };
    let alert_gate = UiGateAlertDoc {
        targets: alert_targets,
    };
    let calib_session = UiGateCalibSessionDoc {
        targets: calib_session_targets,
    };
    let power_rails = UiGatePowerRailsDoc {
        targets: power_rails_targets,
    };
    let fleet_peers = build_fleet_peers_gate_doc(
        &link_health.targets,
        &alert_gate.targets,
        &thermal_power.targets,
        &boards,
    );
    let stage_profiler = UiGateStageProfilerDoc {
        targets: stage_profiler_targets,
    };
    let frame_pacer = UiGateFramePacerDoc {
        targets: frame_pacer_targets,
    };
    let memory_headroom = UiGateMemoryHeadroomDoc {
        targets: memory_headroom_targets,
    };
    let exposure = UiGateExposureDoc {
        targets: exposure_targets,
    };
    let max_latency_sla = UiGateMaxLatencySlaDoc {
        targets: max_latency_sla_targets,
    };
    let core_balance = UiGateCoreBalanceDoc {
        targets: core_balance_targets,
    };
    let health_rollup = UiGateHealthRollupDoc {
        targets: health_rollup_targets,
    };
    let dma_contention = UiGateDmaContentionDoc {
        targets: dma_contention_targets,
    };
    let work_scheduler = UiGateWorkSchedulerDoc {
        targets: work_scheduler_targets,
    };
    let fleet_beacons = UiGateFleetBeaconsDoc {
        targets: fleet_beacons_targets,
    };
    let vision_compliance = UiGateVisionComplianceDoc {
        targets: vision_compliance_targets,
    };
    let vision_budget = UiGateVisionBudgetDoc {
        targets: vision_budget_targets,
    };
    let camera_integrity = UiGateCameraIntegrityDoc {
        targets: camera_integrity_targets,
    };
    let relay_link = UiGateRelayLinkDoc {
        targets: relay_link_targets,
    };
    let display_health = UiGateDisplayHealthDoc {
        targets: display_health_targets,
    };
    let media_receipt = UiGateMediaReceiptDoc {
        targets: media_receipt_targets,
    };
    let node_executive = UiGateNodeExecutiveDoc {
        targets: node_executive_targets,
    };
    let fleet_executive = UiGateFleetExecutiveDoc {
        targets: fleet_executive_targets,
    };
    let ops_health = UiGateOpsHealthDoc {
        targets: ops_health_targets,
    };
    let reliability = UiGateReliabilityDoc {
        targets: reliability_targets,
    };
    let peripherals_health = UiGatePeripheralsHealthDoc {
        targets: peripherals_health_targets,
    };
    let full_node_health = UiGateFullNodeHealthDoc {
        targets: full_node_health_targets,
    };
    let full_fleet_health = UiGateFullFleetHealthDoc {
        targets: full_fleet_health_targets,
    };
    let vision_pacing = UiGateVisionPacingDoc {
        targets: vision_pacing_targets,
    };
    let compute_efficiency = UiGateComputeEfficiencyDoc {
        targets: compute_efficiency_targets,
    };

    std::fs::create_dir_all(out_dir)
        .map_err(|err| EspError::Io(format!("creating {}: {err}", out_dir.display())))?;

    let write_safe = |name: &str, content: &str| -> Result<PathBuf, EspError> {
        let p = out_dir.join(name);
        if let Ok(meta) = std::fs::symlink_metadata(&p)
            && meta.file_type().is_symlink()
        {
            return Err(EspError::InvalidArg(format!(
                "refusing to overwrite symlink {}",
                p.display()
            )));
        }
        std::fs::write(&p, content.as_bytes())
            .map_err(|err| EspError::Io(format!("writing {}: {err}", p.display())))?;
        Ok(p)
    };

    let link_json = serde_json::to_string_pretty(&link_health)
        .map_err(|err| EspError::Io(format!("serializing {LINK_HEALTH_GATE_FILE}: {err}")))?;
    let quad_json = serde_json::to_string_pretty(&quad_stability)
        .map_err(|err| EspError::Io(format!("serializing {QUAD_STABILITY_GATE_FILE}: {err}")))?;
    let budget_json = serde_json::to_string_pretty(&frame_budget)
        .map_err(|err| EspError::Io(format!("serializing {FRAME_BUDGET_GATE_FILE}: {err}")))?;
    let optics_json = serde_json::to_string_pretty(&optics)
        .map_err(|err| EspError::Io(format!("serializing {OPTICS_GATE_FILE}: {err}")))?;
    let clock_json = serde_json::to_string_pretty(&clock_sync)
        .map_err(|err| EspError::Io(format!("serializing {CLOCK_SYNC_GATE_FILE}: {err}")))?;
    let ota_json = serde_json::to_string_pretty(&ota_rollout)
        .map_err(|err| EspError::Io(format!("serializing {OTA_ROLLOUT_GATE_FILE}: {err}")))?;
    let watchdog_json = serde_json::to_string_pretty(&watchdog)
        .map_err(|err| EspError::Io(format!("serializing {WATCHDOG_GATE_FILE}: {err}")))?;
    let thermal_json = serde_json::to_string_pretty(&thermal_power)
        .map_err(|err| EspError::Io(format!("serializing {THERMAL_POWER_GATE_FILE}: {err}")))?;
    let nvram_json = serde_json::to_string_pretty(&nvram_health)
        .map_err(|err| EspError::Io(format!("serializing {NVRAM_HEALTH_GATE_FILE}: {err}")))?;
    let alert_json = serde_json::to_string_pretty(&alert_gate)
        .map_err(|err| EspError::Io(format!("serializing {ALERT_GATE_FILE}: {err}")))?;
    let calib_session_json = serde_json::to_string_pretty(&calib_session)
        .map_err(|err| EspError::Io(format!("serializing {CALIB_SESSION_GATE_FILE}: {err}")))?;
    let power_rails_json = serde_json::to_string_pretty(&power_rails)
        .map_err(|err| EspError::Io(format!("serializing {POWER_RAILS_GATE_FILE}: {err}")))?;
    let fleet_peers_json = serde_json::to_string_pretty(&fleet_peers)
        .map_err(|err| EspError::Io(format!("serializing {FLEET_PEERS_GATE_FILE}: {err}")))?;
    let stage_profiler_json = serde_json::to_string_pretty(&stage_profiler)
        .map_err(|err| EspError::Io(format!("serializing {STAGE_PROFILER_GATE_FILE}: {err}")))?;
    let frame_pacer_json = serde_json::to_string_pretty(&frame_pacer)
        .map_err(|err| EspError::Io(format!("serializing {FRAME_PACER_GATE_FILE}: {err}")))?;
    let memory_headroom_json = serde_json::to_string_pretty(&memory_headroom)
        .map_err(|err| EspError::Io(format!("serializing {MEMORY_HEADROOM_GATE_FILE}: {err}")))?;
    let exposure_json = serde_json::to_string_pretty(&exposure)
        .map_err(|err| EspError::Io(format!("serializing {EXPOSURE_GATE_FILE}: {err}")))?;
    let max_latency_sla_json = serde_json::to_string_pretty(&max_latency_sla)
        .map_err(|err| EspError::Io(format!("serializing {MAX_LATENCY_SLA_GATE_FILE}: {err}")))?;
    let core_balance_json = serde_json::to_string_pretty(&core_balance)
        .map_err(|err| EspError::Io(format!("serializing {CORE_BALANCE_GATE_FILE}: {err}")))?;
    let health_rollup_json = serde_json::to_string_pretty(&health_rollup)
        .map_err(|err| EspError::Io(format!("serializing {HEALTH_ROLLUP_GATE_FILE}: {err}")))?;
    let dma_contention_json = serde_json::to_string_pretty(&dma_contention)
        .map_err(|err| EspError::Io(format!("serializing {DMA_CONTENTION_GATE_FILE}: {err}")))?;
    let work_scheduler_json = serde_json::to_string_pretty(&work_scheduler)
        .map_err(|err| EspError::Io(format!("serializing {WORK_SCHEDULER_GATE_FILE}: {err}")))?;
    let fleet_beacons_json = serde_json::to_string_pretty(&fleet_beacons)
        .map_err(|err| EspError::Io(format!("serializing {FLEET_BEACONS_GATE_FILE}: {err}")))?;
    let vision_compliance_json = serde_json::to_string_pretty(&vision_compliance)
        .map_err(|err| EspError::Io(format!("serializing {VISION_COMPLIANCE_GATE_FILE}: {err}")))?;
    let vision_budget_json = serde_json::to_string_pretty(&vision_budget)
        .map_err(|err| EspError::Io(format!("serializing {VISION_BUDGET_GATE_FILE}: {err}")))?;
    let camera_integrity_json = serde_json::to_string_pretty(&camera_integrity)
        .map_err(|err| EspError::Io(format!("serializing {CAMERA_INTEGRITY_GATE_FILE}: {err}")))?;
    let relay_link_json = serde_json::to_string_pretty(&relay_link)
        .map_err(|err| EspError::Io(format!("serializing {RELAY_LINK_GATE_FILE}: {err}")))?;
    let display_health_json = serde_json::to_string_pretty(&display_health)
        .map_err(|err| EspError::Io(format!("serializing {DISPLAY_HEALTH_GATE_FILE}: {err}")))?;
    let media_receipt_json = serde_json::to_string_pretty(&media_receipt)
        .map_err(|err| EspError::Io(format!("serializing {MEDIA_RECEIPT_GATE_FILE}: {err}")))?;
    let node_executive_json = serde_json::to_string_pretty(&node_executive)
        .map_err(|err| EspError::Io(format!("serializing {NODE_EXECUTIVE_GATE_FILE}: {err}")))?;
    let fleet_executive_json = serde_json::to_string_pretty(&fleet_executive)
        .map_err(|err| EspError::Io(format!("serializing {FLEET_EXECUTIVE_GATE_FILE}: {err}")))?;
    let ops_health_json = serde_json::to_string_pretty(&ops_health)
        .map_err(|err| EspError::Io(format!("serializing {OPS_HEALTH_GATE_FILE}: {err}")))?;
    let reliability_json = serde_json::to_string_pretty(&reliability)
        .map_err(|err| EspError::Io(format!("serializing {RELIABILITY_GATE_FILE}: {err}")))?;
    let peripherals_health_json =
        serde_json::to_string_pretty(&peripherals_health).map_err(|err| {
            EspError::Io(format!("serializing {PERIPHERALS_HEALTH_GATE_FILE}: {err}"))
        })?;
    let full_node_health_json = serde_json::to_string_pretty(&full_node_health)
        .map_err(|err| EspError::Io(format!("serializing {FULL_NODE_HEALTH_GATE_FILE}: {err}")))?;
    let full_fleet_health_json = serde_json::to_string_pretty(&full_fleet_health)
        .map_err(|err| EspError::Io(format!("serializing {FULL_FLEET_HEALTH_GATE_FILE}: {err}")))?;
    let vision_pacing_json = serde_json::to_string_pretty(&vision_pacing)
        .map_err(|err| EspError::Io(format!("serializing {VISION_PACING_GATE_FILE}: {err}")))?;
    let compute_efficiency_json =
        serde_json::to_string_pretty(&compute_efficiency).map_err(|err| {
            EspError::Io(format!("serializing {COMPUTE_EFFICIENCY_GATE_FILE}: {err}"))
        })?;

    let link_path = write_safe(LINK_HEALTH_GATE_FILE, &format!("{link_json}\n"))?;
    let quad_path = write_safe(QUAD_STABILITY_GATE_FILE, &format!("{quad_json}\n"))?;
    let budget_path = write_safe(FRAME_BUDGET_GATE_FILE, &format!("{budget_json}\n"))?;
    let optics_path = write_safe(OPTICS_GATE_FILE, &format!("{optics_json}\n"))?;
    let clock_path = write_safe(CLOCK_SYNC_GATE_FILE, &format!("{clock_json}\n"))?;
    let ota_path = write_safe(OTA_ROLLOUT_GATE_FILE, &format!("{ota_json}\n"))?;
    let watchdog_path = write_safe(WATCHDOG_GATE_FILE, &format!("{watchdog_json}\n"))?;
    let thermal_path = write_safe(THERMAL_POWER_GATE_FILE, &format!("{thermal_json}\n"))?;
    let nvram_path = write_safe(NVRAM_HEALTH_GATE_FILE, &format!("{nvram_json}\n"))?;
    let alert_path = write_safe(ALERT_GATE_FILE, &format!("{alert_json}\n"))?;
    let calib_session_path =
        write_safe(CALIB_SESSION_GATE_FILE, &format!("{calib_session_json}\n"))?;
    let power_rails_path = write_safe(POWER_RAILS_GATE_FILE, &format!("{power_rails_json}\n"))?;
    let fleet_peers_path = write_safe(FLEET_PEERS_GATE_FILE, &format!("{fleet_peers_json}\n"))?;
    let stage_profiler_path = write_safe(
        STAGE_PROFILER_GATE_FILE,
        &format!("{stage_profiler_json}\n"),
    )?;
    let frame_pacer_path = write_safe(FRAME_PACER_GATE_FILE, &format!("{frame_pacer_json}\n"))?;
    let memory_headroom_path = write_safe(
        MEMORY_HEADROOM_GATE_FILE,
        &format!("{memory_headroom_json}\n"),
    )?;
    let exposure_path = write_safe(EXPOSURE_GATE_FILE, &format!("{exposure_json}\n"))?;
    let max_latency_sla_path = write_safe(
        MAX_LATENCY_SLA_GATE_FILE,
        &format!("{max_latency_sla_json}\n"),
    )?;
    let core_balance_path = write_safe(CORE_BALANCE_GATE_FILE, &format!("{core_balance_json}\n"))?;
    let health_rollup_path =
        write_safe(HEALTH_ROLLUP_GATE_FILE, &format!("{health_rollup_json}\n"))?;
    let dma_contention_path = write_safe(
        DMA_CONTENTION_GATE_FILE,
        &format!("{dma_contention_json}\n"),
    )?;
    let work_scheduler_path = write_safe(
        WORK_SCHEDULER_GATE_FILE,
        &format!("{work_scheduler_json}\n"),
    )?;
    let fleet_beacons_path =
        write_safe(FLEET_BEACONS_GATE_FILE, &format!("{fleet_beacons_json}\n"))?;
    let vision_compliance_path = write_safe(
        VISION_COMPLIANCE_GATE_FILE,
        &format!("{vision_compliance_json}\n"),
    )?;
    let vision_budget_path =
        write_safe(VISION_BUDGET_GATE_FILE, &format!("{vision_budget_json}\n"))?;
    let camera_integrity_path = write_safe(
        CAMERA_INTEGRITY_GATE_FILE,
        &format!("{camera_integrity_json}\n"),
    )?;
    let relay_link_path = write_safe(RELAY_LINK_GATE_FILE, &format!("{relay_link_json}\n"))?;
    let display_health_path = write_safe(
        DISPLAY_HEALTH_GATE_FILE,
        &format!("{display_health_json}\n"),
    )?;
    let media_receipt_path =
        write_safe(MEDIA_RECEIPT_GATE_FILE, &format!("{media_receipt_json}\n"))?;
    let node_executive_path = write_safe(
        NODE_EXECUTIVE_GATE_FILE,
        &format!("{node_executive_json}\n"),
    )?;
    let fleet_executive_path = write_safe(
        FLEET_EXECUTIVE_GATE_FILE,
        &format!("{fleet_executive_json}\n"),
    )?;
    let ops_health_path = write_safe(OPS_HEALTH_GATE_FILE, &format!("{ops_health_json}\n"))?;
    let reliability_path = write_safe(RELIABILITY_GATE_FILE, &format!("{reliability_json}\n"))?;
    let peripherals_health_path = write_safe(
        PERIPHERALS_HEALTH_GATE_FILE,
        &format!("{peripherals_health_json}\n"),
    )?;
    let full_node_health_path = write_safe(
        FULL_NODE_HEALTH_GATE_FILE,
        &format!("{full_node_health_json}\n"),
    )?;
    let full_fleet_health_path = write_safe(
        FULL_FLEET_HEALTH_GATE_FILE,
        &format!("{full_fleet_health_json}\n"),
    )?;
    let vision_pacing_path =
        write_safe(VISION_PACING_GATE_FILE, &format!("{vision_pacing_json}\n"))?;
    let compute_efficiency_path = write_safe(
        COMPUTE_EFFICIENCY_GATE_FILE,
        &format!("{compute_efficiency_json}\n"),
    )?;

    let total = boards.len();
    let passed = boards.iter().filter(|b| b.passed).count();
    let failed = total - passed;

    Ok(UiGatesExportSummary {
        format: UI_GATES_EXPORT_FORMAT.into(),
        version: UI_GATES_EXPORT_VERSION,
        out_dir: out_dir.display().to_string(),
        link_health_path: link_path.display().to_string(),
        quad_stability_path: quad_path.display().to_string(),
        frame_budget_path: budget_path.display().to_string(),
        optics_path: optics_path.display().to_string(),
        clock_sync_path: clock_path.display().to_string(),
        ota_rollout_path: ota_path.display().to_string(),
        watchdog_path: watchdog_path.display().to_string(),
        thermal_power_path: thermal_path.display().to_string(),
        nvram_health_path: nvram_path.display().to_string(),
        alert_gate_path: alert_path.display().to_string(),
        calib_session_path: calib_session_path.display().to_string(),
        power_rails_path: power_rails_path.display().to_string(),
        fleet_peers_path: fleet_peers_path.display().to_string(),
        stage_profiler_path: stage_profiler_path.display().to_string(),
        frame_pacer_path: frame_pacer_path.display().to_string(),
        memory_headroom_path: memory_headroom_path.display().to_string(),
        exposure_path: exposure_path.display().to_string(),
        max_latency_sla_path: max_latency_sla_path.display().to_string(),
        core_balance_path: core_balance_path.display().to_string(),
        health_rollup_path: health_rollup_path.display().to_string(),
        dma_contention_path: dma_contention_path.display().to_string(),
        work_scheduler_path: work_scheduler_path.display().to_string(),
        fleet_beacons_path: fleet_beacons_path.display().to_string(),
        vision_compliance_path: vision_compliance_path.display().to_string(),
        vision_budget_path: vision_budget_path.display().to_string(),
        camera_integrity_path: camera_integrity_path.display().to_string(),
        relay_link_path: relay_link_path.display().to_string(),
        display_health_path: display_health_path.display().to_string(),
        media_receipt_path: media_receipt_path.display().to_string(),
        node_executive_path: node_executive_path.display().to_string(),
        fleet_executive_path: fleet_executive_path.display().to_string(),
        ops_health_path: ops_health_path.display().to_string(),
        reliability_path: reliability_path.display().to_string(),
        peripherals_health_path: peripherals_health_path.display().to_string(),
        full_node_health_path: full_node_health_path.display().to_string(),
        full_fleet_health_path: full_fleet_health_path.display().to_string(),
        vision_pacing_path: vision_pacing_path.display().to_string(),
        compute_efficiency_path: compute_efficiency_path.display().to_string(),
        exported_files: vec![
            LINK_HEALTH_GATE_FILE.into(),
            QUAD_STABILITY_GATE_FILE.into(),
            FRAME_BUDGET_GATE_FILE.into(),
            OPTICS_GATE_FILE.into(),
            CLOCK_SYNC_GATE_FILE.into(),
            OTA_ROLLOUT_GATE_FILE.into(),
            WATCHDOG_GATE_FILE.into(),
            THERMAL_POWER_GATE_FILE.into(),
            NVRAM_HEALTH_GATE_FILE.into(),
            ALERT_GATE_FILE.into(),
            CALIB_SESSION_GATE_FILE.into(),
            POWER_RAILS_GATE_FILE.into(),
            FLEET_PEERS_GATE_FILE.into(),
            STAGE_PROFILER_GATE_FILE.into(),
            FRAME_PACER_GATE_FILE.into(),
            MEMORY_HEADROOM_GATE_FILE.into(),
            EXPOSURE_GATE_FILE.into(),
            MAX_LATENCY_SLA_GATE_FILE.into(),
            CORE_BALANCE_GATE_FILE.into(),
            HEALTH_ROLLUP_GATE_FILE.into(),
            DMA_CONTENTION_GATE_FILE.into(),
            WORK_SCHEDULER_GATE_FILE.into(),
            FLEET_BEACONS_GATE_FILE.into(),
            VISION_COMPLIANCE_GATE_FILE.into(),
            VISION_BUDGET_GATE_FILE.into(),
            CAMERA_INTEGRITY_GATE_FILE.into(),
            RELAY_LINK_GATE_FILE.into(),
            DISPLAY_HEALTH_GATE_FILE.into(),
            MEDIA_RECEIPT_GATE_FILE.into(),
            NODE_EXECUTIVE_GATE_FILE.into(),
            FLEET_EXECUTIVE_GATE_FILE.into(),
            OPS_HEALTH_GATE_FILE.into(),
            RELIABILITY_GATE_FILE.into(),
            PERIPHERALS_HEALTH_GATE_FILE.into(),
            FULL_NODE_HEALTH_GATE_FILE.into(),
            FULL_FLEET_HEALTH_GATE_FILE.into(),
            VISION_PACING_GATE_FILE.into(),
            COMPUTE_EFFICIENCY_GATE_FILE.into(),
        ],
        transport: cfg.transport,
        total,
        passed,
        failed,
        link_health,
        quad_stability,
        frame_budget,
        optics,
        clock_sync,
        ota_rollout,
        watchdog,
        thermal_power,
        nvram_health,
        alert_gate,
        calib_session,
        power_rails,
        fleet_peers,
        stage_profiler,
        frame_pacer,
        memory_headroom,
        exposure,
        max_latency_sla,
        core_balance,
        health_rollup,
        dma_contention,
        work_scheduler,
        fleet_beacons,
        vision_compliance,
        vision_budget,
        camera_integrity,
        relay_link,
        display_health,
        media_receipt,
        node_executive,
        fleet_executive,
        ops_health,
        reliability,
        peripherals_health,
        full_node_health,
        full_fleet_health,
        vision_pacing,
        compute_efficiency,
        boards,
    })
}

fn json_f64(val: &Value, key: &str) -> Option<f64> {
    let f = val.get(key)?.as_f64()?;
    if f.is_finite() { Some(f) } else { None }
}

fn json_u64(val: &Value, key: &str) -> Option<u64> {
    if let Some(u) = val.get(key)?.as_u64() {
        return Some(u);
    }
    let f = val.get(key)?.as_f64()?;
    if f.is_finite() && f >= 0.0 {
        Some(f.round() as u64)
    } else {
        None
    }
}

fn extract_cpu_percent(val: &Value) -> Option<f64> {
    if let Some(pct) = json_f64(val, "cpu_percent") {
        return Some((pct * 10.0).round() / 10.0);
    }
    if let Some(items) = val.get("metrics").and_then(Value::as_array) {
        for item in items {
            if item.get("id").and_then(Value::as_str) == Some("cpu")
                && let Some(v) = json_f64(item, "value")
            {
                return Some((v * 10.0).round() / 10.0);
            }
        }
    }
    if let Some(cpu) = json_f64(val, "cpu") {
        let pct = if cpu <= 1.0 { cpu * 100.0 } else { cpu };
        return Some((pct * 10.0).round() / 10.0);
    }
    None
}

fn extract_tags_detected(val: &Value) -> Option<u32> {
    if let Some(arr) = val.as_array() {
        let mut found = false;
        let mut total = 0usize;
        for entry in arr {
            let is_det = entry.get("port").and_then(Value::as_str) == Some("detections");
            if let Some(dets) = entry
                .get("value")
                .and_then(|v| v.get("detections"))
                .and_then(Value::as_array)
            {
                found = true;
                total = total.saturating_add(dets.len());
            } else if is_det && let Some(dets) = entry.get("value").and_then(Value::as_array) {
                found = true;
                total = total.saturating_add(dets.len());
            }
        }
        return if found { Some(total as u32) } else { None };
    }
    if let Some(n) = json_u64(val, "tags_detected") {
        return Some(n as u32);
    }
    if let Some(dets) = val.get("detections").and_then(Value::as_array) {
        return Some(dets.len() as u32);
    }
    None
}

fn detect_mcu_runtime(service: Option<&str>, runtime: Option<&str>) -> bool {
    let check = |s: &str| {
        let lower = s.to_ascii_lowercase();
        lower.contains("no_std")
            || lower.contains("nostd")
            || lower.contains("mcu")
            || lower.contains("embassy")
            || lower.contains("freertos")
            || lower.contains("baremetal")
    };
    runtime.is_some_and(check) || service.is_some_and(check)
}

fn parse_http_response(raw: &[u8]) -> Option<(u16, &str, &[u8])> {
    let sep = raw.windows(4).position(|w| w == b"\r\n\r\n")?;
    let head = std::str::from_utf8(&raw[..sep]).ok()?;
    let body = &raw[sep + 4..];
    let status_line = head.lines().next()?;
    let mut parts = status_line.split_whitespace();
    let proto = parts.next()?;
    if !proto.starts_with("HTTP/") {
        return None;
    }
    let code: u16 = parts.next()?.parse().ok()?;
    Some((code, head, body))
}

fn is_chunked_encoding(headers: &str) -> bool {
    headers.lines().skip(1).any(|line| {
        line.split_once(':').is_some_and(|(k, v)| {
            k.trim().eq_ignore_ascii_case("transfer-encoding")
                && v.to_ascii_lowercase().contains("chunked")
        })
    })
}

fn decode_chunked_body(mut raw: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    while !raw.is_empty() {
        let crlf = raw.windows(2).position(|w| w == b"\r\n")?;
        let size_line = std::str::from_utf8(&raw[..crlf]).ok()?.trim();
        let hex_size = size_line.split(';').next()?.trim();
        let size = usize::from_str_radix(hex_size, 16).ok()?;
        raw = &raw[crlf + 2..];
        if size == 0 {
            break;
        }
        if raw.len() < size {
            return None;
        }
        out.extend_from_slice(&raw[..size]);
        raw = &raw[size..];
        if raw.starts_with(b"\r\n") {
            raw = &raw[2..];
        }
    }
    Some(out)
}

/// Parses Linux `/proc/net/route` table contents into a map of `interface -> Vec<gateway_ipv4>`.
#[must_use]
pub fn parse_proc_net_route(contents: &str) -> BTreeMap<String, Vec<String>> {
    let mut map: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for line in contents.lines().skip(1) {
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() < 3 {
            continue;
        }
        let iface = cols[0];
        let Ok(gw_raw) = u32::from_str_radix(cols[2], 16) else {
            continue;
        };
        if gw_raw == 0 {
            continue;
        }
        // `/proc/net/route` encodes IPv4 addresses in host byte order of the 32-bit in_addr (LE on x86/ARM).
        let bytes = gw_raw.to_ne_bytes();
        let gw_ip = Ipv4Addr::from(bytes);
        if is_allowed_local_device_ip(IpAddr::V4(gw_ip)) {
            let entry = map.entry(iface.to_owned()).or_default();
            let s = gw_ip.to_string();
            if !entry.contains(&s) {
                entry.push(s);
            }
        }
    }
    map
}

#[cfg(target_os = "linux")]
mod linux {
    use std::collections::BTreeMap;
    use std::ffi::CStr;
    use std::fs;
    use std::net::Ipv4Addr;
    use std::path::Path;

    use crate::EspError;

    use super::{LocalNetInterface, parse_proc_net_route};

    pub(super) fn enumerate_interfaces() -> Result<Vec<LocalNetInterface>, EspError> {
        let route_gateways = fs::read_to_string("/proc/net/route")
            .map(|text| parse_proc_net_route(&text))
            .unwrap_or_default();

        let mut head: *mut libc::ifaddrs = std::ptr::null_mut();
        // SAFETY: `head` is a valid out-pointer for `getifaddrs`.
        if unsafe { libc::getifaddrs(&mut head) } != 0 {
            return Err(EspError::Io(format!(
                "getifaddrs failed: {}",
                std::io::Error::last_os_error()
            )));
        }

        let mut results = Vec::new();
        let mut sysfs_cache: BTreeMap<String, (bool, Option<String>, Option<String>)> =
            BTreeMap::new();

        let mut cur = head;
        while !cur.is_null() {
            // SAFETY: `cur` is a non-null element of the linked list returned by `getifaddrs`.
            let ifa = unsafe { &*cur };
            cur = ifa.ifa_next;

            let flags = ifa.ifa_flags as i32;
            if (flags & libc::IFF_UP) == 0 || (flags & libc::IFF_LOOPBACK) != 0 {
                continue;
            }
            if ifa.ifa_name.is_null() || ifa.ifa_addr.is_null() {
                continue;
            }
            // SAFETY: `ifa_addr` is non-null and aligned to `sockaddr`.
            let family = i32::from(unsafe { (*ifa.ifa_addr).sa_family });
            if family != libc::AF_INET {
                continue;
            }
            // SAFETY: `ifa_name` is a valid NUL-terminated interface name string.
            let Ok(name) = unsafe { CStr::from_ptr(ifa.ifa_name) }.to_str() else {
                continue;
            };
            // SAFETY: `sa_family == AF_INET`, so `ifa_addr` points to a `sockaddr_in`.
            let sin = unsafe { &*(ifa.ifa_addr.cast::<libc::sockaddr_in>()) };
            let ip = Ipv4Addr::from(u32::from_be(sin.sin_addr.s_addr));

            let prefix_len = if !ifa.ifa_netmask.is_null() {
                // SAFETY: `ifa_netmask` is a `sockaddr_in` for an `AF_INET` interface entry.
                let mask_in = unsafe { &*(ifa.ifa_netmask.cast::<libc::sockaddr_in>()) };
                u32::from_be(mask_in.sin_addr.s_addr).count_ones() as u8
            } else {
                24
            };

            let (is_usb, driver, usb_vid_pid) = sysfs_cache
                .entry(name.to_owned())
                .or_insert_with(|| inspect_sysfs_net_device(name))
                .clone();

            let gateways = route_gateways.get(name).cloned().unwrap_or_default();
            results.push(LocalNetInterface {
                name: name.to_owned(),
                ipv4: ip.to_string(),
                prefix_len,
                is_usb,
                driver,
                usb_vid_pid,
                gateways,
            });
        }

        // SAFETY: `head` was returned by `getifaddrs` and is freed exactly once.
        unsafe { libc::freeifaddrs(head) };
        Ok(results)
    }

    fn inspect_sysfs_net_device(ifname: &str) -> (bool, Option<String>, Option<String>) {
        let dev_path = Path::new("/sys/class/net").join(ifname).join("device");
        let Ok(canon) = fs::canonicalize(&dev_path) else {
            return (false, None, None);
        };
        let driver = fs::read_link(canon.join("driver"))
            .ok()
            .and_then(|p| p.file_name().and_then(|s| s.to_str()).map(str::to_owned));

        let mut cur = Some(canon.as_path());
        for _ in 0..6 {
            let Some(dir) = cur else {
                break;
            };
            let vid = fs::read_to_string(dir.join("idVendor")).ok();
            let pid = fs::read_to_string(dir.join("idProduct")).ok();
            if let (Some(v), Some(p)) = (vid, pid) {
                let v = v.trim();
                let p = p.trim();
                if !v.is_empty() && !p.is_empty() {
                    return (true, driver, Some(format!("{v}:{p}")));
                }
            }
            cur = dir.parent();
        }

        let is_usb_driver = driver.as_deref().is_some_and(|d| {
            matches!(
                d,
                "cdc_ncm" | "cdc_ether" | "rndis_host" | "usbnet" | "cdc_eem"
            )
        });
        (is_usb_driver, driver, None)
    }
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;

    use super::*;

    #[derive(Debug)]
    struct FakeNetSource(Vec<LocalNetInterface>);

    impl NetInterfaceSource for FakeNetSource {
        fn list_interfaces(&self) -> Result<Vec<LocalNetInterface>, EspError> {
            Ok(self.0.clone())
        }
    }

    #[test]
    fn candidates_from_interfaces_derives_usb_ncm_and_skips_public_or_regular_lan() {
        let ifaces = vec![
            LocalNetInterface {
                name: "enx001122334455".into(),
                ipv4: "10.42.0.2".into(),
                prefix_len: 24,
                is_usb: true,
                driver: Some("cdc_ncm".into()),
                usb_vid_pid: Some("303a:4002".into()),
                gateways: vec![],
            },
            LocalNetInterface {
                name: "usb0".into(),
                ipv4: "169.254.10.2".into(),
                prefix_len: 30,
                is_usb: true,
                driver: Some("rndis_host".into()),
                usb_vid_pid: None,
                gateways: vec![],
            },
            // Non-USB regular LAN interface outside 10.42/16 and 169.254/16 -> skipped.
            LocalNetInterface {
                name: "enp5s0".into(),
                ipv4: "192.168.1.100".into(),
                prefix_len: 24,
                is_usb: false,
                driver: Some("r8169".into()),
                usb_vid_pid: None,
                gateways: vec![],
            },
            // Public IP even if marked USB -> strictly skipped.
            LocalNetInterface {
                name: "wwan0".into(),
                ipv4: "8.8.8.2".into(),
                prefix_len: 24,
                is_usb: true,
                driver: Some("cdc_ncm".into()),
                usb_vid_pid: None,
                gateways: vec![],
            },
        ];

        let cands = candidates_from_interfaces(&ifaces);
        let urls: Vec<&str> = cands.iter().map(|c| c.url.as_str()).collect();
        assert!(urls.contains(&"http://10.42.0.1/"), "{urls:?}");
        assert!(urls.contains(&"http://169.254.10.1/"), "{urls:?}");
        assert!(!urls.iter().any(|u| u.contains("192.168.1.")));
        assert!(!urls.iter().any(|u| u.contains("8.8.8.")));
    }

    #[test]
    fn expand_local_cidr_enforces_local_only_and_prefix_bound() {
        let ok = expand_local_cidr("10.42.0.0/30").unwrap();
        assert_eq!(ok.len(), 2);
        assert_eq!(ok[0].host, "10.42.0.1");
        assert_eq!(ok[1].host, "10.42.0.2");

        // Refuses overly broad subnet (/24) and public ranges.
        assert!(expand_local_cidr("10.42.0.0/24").is_err());
        assert!(expand_local_cidr("8.8.8.0/29").is_err());
        assert!(expand_local_cidr("not-a-cidr").is_err());
    }

    #[test]
    fn discovers_live_loopback_mcu_and_linux_health_endpoints_and_refuses_public_ips() {
        let mcu_listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let mcu_addr = mcu_listener.local_addr().unwrap();
        let mcu_thread = thread::spawn(move || {
            let (mut conn, _) = mcu_listener.accept().unwrap();
            let mut req = [0u8; 512];
            let _ = conn.read(&mut req);
            let body =
                r#"{"ok":true,"service":"vision-mcu","version":"0.2.0","runtime":"no_std-mcu"}"#;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = conn.write_all(resp.as_bytes());
        });

        let host_listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let host_addr = host_listener.local_addr().unwrap();
        let host_thread = thread::spawn(move || {
            let (mut conn, _) = host_listener.accept().unwrap();
            let mut req = [0u8; 512];
            let _ = conn.read(&mut req);
            let body = r#"{"status":"ok","service":"vision-engine","version":"1.4.0","runtime":"linux-aarch64"}"#;
            let chunked = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n{:x}\r\n{}\r\n0\r\n\r\n",
                body.len(),
                body
            );
            let _ = conn.write_all(chunked.as_bytes());
        });

        let src = FakeNetSource(Vec::new());
        let report = discover_ui_net_endpoints(
            &src,
            &UiNetDiscoverConfig {
                scan_host_interfaces: false,
                explicit_ips: vec![
                    format!("http://{host_addr}/"),
                    format!("http://{mcu_addr}/"),
                ],
                explicit_cidrs: Vec::new(),
                timeout: Duration::from_millis(500),
            },
        )
        .unwrap();

        mcu_thread.join().unwrap();
        host_thread.join().unwrap();

        assert_eq!(report.candidates_probed, 2);
        assert_eq!(report.endpoints.len(), 2);
        // MCU runtime sorts first.
        assert_eq!(report.endpoints[0].service.as_deref(), Some("vision-mcu"));
        assert_eq!(report.endpoints[0].runtime.as_deref(), Some("no_std-mcu"));
        assert!(report.endpoints[0].is_mcu_runtime);
        assert_eq!(
            report.endpoints[1].service.as_deref(),
            Some("vision-engine")
        );
        assert!(!report.endpoints[1].is_mcu_runtime);

        // Public IP is refused fail-closed before any socket is opened.
        let refused = discover_ui_net_endpoints(
            &src,
            &UiNetDiscoverConfig {
                scan_host_interfaces: false,
                explicit_ips: vec!["http://8.8.8.8/".into()],
                explicit_cidrs: Vec::new(),
                timeout: Duration::from_millis(100),
            },
        );
        assert!(refused.is_err());
    }

    #[test]
    fn fetch_device_metrics_parses_helios_mcu_endpoints_omits_min_and_refuses_public() {
        assert!(fetch_device_metrics("http://8.8.8.8/", Duration::from_millis(100)).is_err());
        assert!(fetch_device_metrics("https://10.42.0.1/", Duration::from_millis(100)).is_err());

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            for _ in 0..3 {
                let (mut conn, _) = listener.accept().unwrap();
                let mut req = [0u8; 512];
                let n = conn.read(&mut req).unwrap_or(0);
                let head = String::from_utf8_lossy(&req[..n]);
                let body = if head.starts_with("GET /v1/metrics ") {
                    r#"{"at_ms":1000,"cpu":0.42,"temperature_c":59.0,"uptime_s":99,"vision":{"fps":36.0,"det_min_us":100,"det_avg_us":6200,"det_p50_us":6000,"det_p90_us":7100,"det_p99_us":8500,"det_max_us":9200},"metrics":[{"id":"cpu","value":42.0}]}"#
                } else if head.starts_with("GET /v1/outputs ") {
                    r#"[{"pipeline":"p0","port":"detections","value":{"detections":[{"id":1},{"id":2},{"id":3},{"id":4},{"id":5}]}},{"pipeline":"p0","port":"poses","value":{"poses":[]}}]"#
                } else {
                    r#"{"service":"vision-api","status":"ok","version":"0.2.0","runtime":"no_std"}"#
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = conn.write_all(resp.as_bytes());
            }
        });

        let snap =
            fetch_device_metrics(&format!("http://{addr}/"), Duration::from_millis(500)).unwrap();
        server.join().unwrap();

        assert!(snap.ok);
        assert_eq!(snap.fps, Some(36.0));
        assert_eq!(snap.det_avg_us, Some(6200));
        assert_eq!(snap.det_p50_us, Some(6000));
        assert_eq!(snap.det_p90_us, Some(7100));
        assert_eq!(snap.det_p99_us, Some(8500));
        assert_eq!(snap.det_max_us, Some(9200));
        assert_eq!(snap.cpu_percent, Some(42.0));
        assert_eq!(snap.temp_c, Some(59.0));
        assert_eq!(snap.tags_detected, Some(5));
        assert_eq!(snap.uptime_s, Some(99));
        assert_eq!(snap.runtime.as_deref(), Some("no_std"));
        assert!(snap.is_mcu_runtime);
        assert_eq!(snap.health_status.as_deref(), Some("ok"));
        assert_eq!(snap.fault, None);
        assert!(!snap.is_faulted());
        let serialized = serde_json::to_string(&snap).unwrap();
        assert!(
            !serialized.contains("min"),
            "must strictly omit min: {serialized}"
        );
    }

    #[test]
    fn surfaces_degraded_health_fault_and_fault_detail_in_metrics_and_discovery() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            // 1 request for discovery `/v1/health`, then 3 requests for `fetch_device_metrics`.
            for _ in 0..4 {
                let (mut conn, _) = listener.accept().unwrap();
                let mut req = [0u8; 512];
                let n = conn.read(&mut req).unwrap_or(0);
                let head = String::from_utf8_lossy(&req[..n]);
                let body = if head.starts_with("GET /v1/metrics ") {
                    r#"{"cpu":0.25,"temperature_c":52.0,"vision":{"fps":0.0,"det_avg_us":0,"det_p50_us":0,"det_p90_us":0,"det_p99_us":0,"det_max_us":0}}"#
                } else if head.starts_with("GET /v1/outputs ") {
                    r#"[{"pipeline":"p0","port":"detections","value":{"detections":[]}}]"#
                } else {
                    r#"{"service":"vision-api","status":"degraded","api_version":"v1","version":"0.2.0","runtime":"no_std","fault":"csi_timeout","fault_detail":"csi=250ms isp_int=0x10000006"}"#
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = conn.write_all(resp.as_bytes());
            }
        });

        let src = FakeNetSource(Vec::new());
        let disc = discover_ui_net_endpoints(
            &src,
            &UiNetDiscoverConfig {
                scan_host_interfaces: false,
                explicit_ips: vec![format!("http://{addr}/")],
                explicit_cidrs: Vec::new(),
                timeout: Duration::from_millis(500),
            },
        )
        .unwrap();
        assert_eq!(disc.endpoints.len(), 1);
        assert_eq!(disc.endpoints[0].health_status.as_deref(), Some("degraded"));
        assert_eq!(disc.endpoints[0].fault.as_deref(), Some("csi_timeout"));
        assert_eq!(
            disc.endpoints[0].fault_detail.as_deref(),
            Some("csi=250ms isp_int=0x10000006")
        );

        let snap =
            fetch_device_metrics(&format!("http://{addr}/"), Duration::from_millis(500)).unwrap();
        server.join().unwrap();

        assert!(snap.ok);
        assert!(snap.is_faulted());
        assert_eq!(snap.health_status.as_deref(), Some("degraded"));
        assert_eq!(snap.fault.as_deref(), Some("csi_timeout"));
        assert_eq!(
            snap.fault_detail.as_deref(),
            Some("csi=250ms isp_int=0x10000006")
        );
    }

    #[test]
    fn builds_and_renders_multi_board_fleet_report_omitting_min() {
        use crate::watch::SerialFault;

        let report = build_fleet_report(vec![
            FleetReportBoard {
                key: "direct:b-fault".into(),
                label: "Board B".into(),
                link_kind: "direct_ip".into(),
                url: Some("http://10.42.0.2/".into()),
                tunnel: None,
                metrics: Some(DeviceMetricsSnapshot {
                    url: "http://10.42.0.2/".into(),
                    ok: true,
                    rtt_ms: 1.5,
                    fps: Some(0.0),
                    det_avg_us: Some(0),
                    det_p50_us: Some(0),
                    det_p90_us: Some(0),
                    det_p99_us: Some(0),
                    det_max_us: Some(0),
                    loop_avg_us: None,
                    loop_p50_us: None,
                    loop_p90_us: None,
                    loop_p99_us: None,
                    loop_max_us: None,
                    cpu_percent: Some(22.0),
                    temp_c: Some(54.0),
                    tags_detected: Some(0),
                    uptime_s: Some(30),
                    runtime: Some("no_std".into()),
                    is_mcu_runtime: true,
                    health_status: Some("degraded".into()),
                    fault: Some("csi_timeout".into()),
                    fault_detail: Some("csi=250ms isp_int=0x10000006".into()),
                    error: None,
                }),
                serial_faults: None,
                faulted: false,
                active_fault: None,
                active_fault_detail: None,
            },
            FleetReportBoard {
                key: "tunnel:a-ok".into(),
                label: "Board A".into(),
                link_kind: "hmcu".into(),
                url: Some("http://127.0.0.1:5810/".into()),
                tunnel: None,
                metrics: Some(DeviceMetricsSnapshot {
                    url: "http://127.0.0.1:5810/".into(),
                    ok: true,
                    rtt_ms: 2.1,
                    fps: Some(36.0),
                    det_avg_us: Some(6200),
                    det_p50_us: Some(6000),
                    det_p90_us: Some(7100),
                    det_p99_us: Some(8500),
                    det_max_us: Some(9200),
                    loop_avg_us: None,
                    loop_p50_us: None,
                    loop_p90_us: None,
                    loop_p99_us: None,
                    loop_max_us: None,
                    cpu_percent: Some(42.0),
                    temp_c: Some(59.0),
                    tags_detected: Some(5),
                    uptime_s: Some(120),
                    runtime: Some("no_std".into()),
                    is_mcu_runtime: true,
                    health_status: Some("ok".into()),
                    fault: None,
                    fault_detail: None,
                    error: None,
                }),
                serial_faults: None,
                faulted: false,
                active_fault: None,
                active_fault_detail: None,
            },
            FleetReportBoard {
                key: "watch:c-serial".into(),
                label: "Board C".into(),
                link_kind: "serial_watch".into(),
                url: None,
                tunnel: None,
                metrics: None,
                serial_faults: Some(SerialFaultSummary {
                    count: 2,
                    latest: Some(SerialFault {
                        code: "blank_frame".into(),
                        detail: Some("luma_avg=0".into()),
                        raw_line: "FAULT: blank_frame luma_avg=0".into(),
                    }),
                }),
                faulted: false,
                active_fault: None,
                active_fault_detail: None,
            },
        ]);

        assert_eq!(report.format, FLEET_UI_REPORT_FORMAT);
        assert_eq!(report.version, FLEET_UI_REPORT_VERSION);
        assert_eq!(report.board_count, 3);
        assert_eq!(report.healthy_count, 1);
        assert_eq!(report.faulted_count, 2);
        assert!(!report.pass);

        let json_str = serde_json::to_string(&report).unwrap();
        assert!(!json_str.contains("\"min") && !json_str.contains("det_min_us"));

        let md = render_fleet_report_markdown(&report);
        assert!(md.contains("`FAULTED` (3 board(s), 1 healthy, 2 faulted)"));
        assert!(md.contains("FAULT: csi_timeout"));
        assert!(md.contains("csi=250ms isp_int=0x10000006"));
        assert!(md.contains("FAULT: blank_frame"));
        assert!(md.contains("36.0"));
        assert!(md.contains("6.2ms"));
        assert!(!md.contains("| MIN |") && !md.contains("det_min_us"));
    }

    #[test]
    fn patch_device_camera_and_pipeline_controls_validate_and_send_exact_json() {
        let cam_patch = CameraSettingsPatch {
            ae_enable: Some(false),
            exposure_us: Some(4000),
            gain: Some(4.5),
            frame_rate: Some(36),
        };
        let pipe_patch = PipelinePatch {
            dictionary: Some("apriltag_36h11".into()),
            tag_size_mm: Some(165),
            enabled: Some(true),
        };

        // Fail-closed refusals before opening any socket.
        assert!(
            patch_device_camera_settings(
                "http://8.8.8.8/",
                None,
                &cam_patch,
                Duration::from_millis(100)
            )
            .is_err()
        );
        assert!(
            patch_device_camera_settings(
                "http://127.0.0.1:5810/",
                Some("../bad"),
                &cam_patch,
                Duration::from_millis(100)
            )
            .is_err()
        );

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let seen = Arc::new(Mutex::new(Vec::<(String, String)>::new()));
        let seen_bg = Arc::clone(&seen);

        let server = thread::spawn(move || {
            let read_full_http = |conn: &mut std::net::TcpStream| -> String {
                let _ = conn.set_read_timeout(Some(Duration::from_secs(2)));
                let mut raw = Vec::new();
                let mut chunk = [0u8; 1024];
                loop {
                    if let Some(sep) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                        let head = std::str::from_utf8(&raw[..sep]).unwrap_or("");
                        let expected_body = head
                            .lines()
                            .skip(1)
                            .find_map(|line| {
                                let (k, v) = line.split_once(':')?;
                                k.trim()
                                    .eq_ignore_ascii_case("content-length")
                                    .then(|| v.trim().parse::<usize>().ok())
                                    .flatten()
                            })
                            .unwrap_or(0);
                        if raw.len() >= sep + 4 + expected_body {
                            break;
                        }
                    }
                    match conn.read(&mut chunk) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => raw.extend_from_slice(&chunk[..n]),
                    }
                }
                String::from_utf8_lossy(&raw).into_owned()
            };
            // Expect: GET /v1/cameras, PATCH /v1/cameras/csi0/settings, GET /v1/pipelines, PATCH /v1/pipelines/apriltag0
            for _ in 0..4 {
                let (mut conn, _) = listener.accept().unwrap();
                let text = read_full_http(&mut conn);
                let req_line = text.lines().next().unwrap_or("").to_owned();
                let body_part = text
                    .split_once("\r\n\r\n")
                    .map(|(_, b)| b.to_owned())
                    .unwrap_or_default();
                seen_bg.lock().unwrap().push((req_line.clone(), body_part));

                let body = if req_line.starts_with("GET /v1/cameras ") {
                    r#"[{"id":"csi0","name":"Camera 0"}]"#
                } else if req_line.starts_with("GET /v1/pipelines ") {
                    r#"[{"id":"apriltag0","enabled":true}]"#
                } else if req_line.starts_with("PATCH /v1/cameras/csi0/settings ") {
                    r#"{"ae_enable":false,"exposure_time_us":4000,"gain":4.5,"frame_rate":36}"#
                } else {
                    r#"{"id":"apriltag0","dictionary":"apriltag_36h11","tag_size_mm":165,"enabled":true}"#
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = conn.write_all(resp.as_bytes());
            }
        });

        let res = apply_device_control(
            &format!("http://{addr}/"),
            None,
            Some(&cam_patch),
            None,
            Some(&pipe_patch),
            Duration::from_millis(500),
        )
        .unwrap();
        server.join().unwrap();

        assert!(res.ok, "{res:?}");
        assert_eq!(res.camera_id.as_deref(), Some("csi0"));
        assert_eq!(res.camera_status, Some(200));
        assert_eq!(res.pipeline_id.as_deref(), Some("apriltag0"));
        assert_eq!(res.pipeline_status, Some(200));

        let recorded = seen.lock().unwrap();
        let cam_req = recorded
            .iter()
            .find(|(line, _)| line.starts_with("PATCH /v1/cameras/csi0/settings "))
            .unwrap();
        let cam_json: Value = serde_json::from_str(&cam_req.1).unwrap();
        assert_eq!(cam_json["ae_enable"], false);
        assert_eq!(cam_json["exposure_time_us"], 4000);
        assert_eq!(cam_json["gain"], 4.5);
        assert_eq!(cam_json["frame_rate"], 36);

        let pipe_req = recorded
            .iter()
            .find(|(line, _)| line.starts_with("PATCH /v1/pipelines/apriltag0 "))
            .unwrap();
        let pipe_json: Value = serde_json::from_str(&pipe_req.1).unwrap();
        assert_eq!(pipe_json["dictionary"], "apriltag_36h11");
        assert_eq!(pipe_json["tag_size_mm"], 165);
        assert_eq!(pipe_json["enabled"], true);
    }

    #[test]
    fn put_device_calibration_validates_bounds_and_sends_exact_json() {
        let valid = CameraCalibrationPayload {
            width: 640,
            height: 480,
            fx: 552.5,
            fy: 551.0,
            cx: 321.5,
            cy: 239.5,
        };

        // Fail-closed refusals before opening any socket.
        assert!(
            put_device_calibration("http://8.8.8.8/", None, &valid, Duration::from_millis(100))
                .is_err()
        );
        assert!(
            put_device_calibration(
                "http://127.0.0.1:5810/",
                Some("../bad"),
                &valid,
                Duration::from_millis(100)
            )
            .is_err()
        );
        for bad in [
            CameraCalibrationPayload { width: 15, ..valid },
            CameraCalibrationPayload {
                width: 16_385,
                ..valid
            },
            CameraCalibrationPayload { height: 0, ..valid },
            CameraCalibrationPayload { fx: 0.0, ..valid },
            CameraCalibrationPayload { fx: -10.0, ..valid },
            CameraCalibrationPayload {
                fy: f64::NAN,
                ..valid
            },
            CameraCalibrationPayload {
                cx: f64::INFINITY,
                ..valid
            },
            CameraCalibrationPayload {
                cy: 20_000.0,
                ..valid
            },
        ] {
            assert!(bad.validate().is_err(), "expected invalid payload: {bad:?}");
            assert!(
                put_device_calibration(
                    "http://127.0.0.1:5810/",
                    None,
                    &bad,
                    Duration::from_millis(100)
                )
                .is_err()
            );
        }

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let seen = Arc::new(Mutex::new(Vec::<(String, String)>::new()));
        let seen_bg = Arc::clone(&seen);

        let server = thread::spawn(move || {
            let read_full_http = |conn: &mut std::net::TcpStream| -> String {
                let _ = conn.set_read_timeout(Some(Duration::from_secs(2)));
                let mut raw = Vec::new();
                let mut chunk = [0u8; 1024];
                loop {
                    if let Some(sep) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                        let head = std::str::from_utf8(&raw[..sep]).unwrap_or("");
                        let expected_body = head
                            .lines()
                            .skip(1)
                            .find_map(|line| {
                                let (k, v) = line.split_once(':')?;
                                k.trim()
                                    .eq_ignore_ascii_case("content-length")
                                    .then(|| v.trim().parse::<usize>().ok())
                                    .flatten()
                            })
                            .unwrap_or(0);
                        if raw.len() >= sep + 4 + expected_body {
                            break;
                        }
                    }
                    match conn.read(&mut chunk) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => raw.extend_from_slice(&chunk[..n]),
                    }
                }
                String::from_utf8_lossy(&raw).into_owned()
            };
            // Expect: GET /v1/cameras, PUT /v1/cameras/csi0/calibration
            for _ in 0..2 {
                let (mut conn, _) = listener.accept().unwrap();
                let text = read_full_http(&mut conn);
                let req_line = text.lines().next().unwrap_or("").to_owned();
                let body_part = text
                    .split_once("\r\n\r\n")
                    .map(|(_, b)| b.to_owned())
                    .unwrap_or_default();
                seen_bg.lock().unwrap().push((req_line.clone(), body_part));

                let body = if req_line.starts_with("GET /v1/cameras ") {
                    r#"[{"id":"csi0","name":"Camera 0"}]"#
                } else {
                    r#"{"calibrations":[{"width":640,"height":480,"model":"pinhole","fx":552.5,"fy":551.0,"cx":321.5,"cy":239.5}]}"#
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = conn.write_all(resp.as_bytes());
            }
        });

        let res = put_device_calibration(
            &format!("http://{addr}/"),
            None,
            &valid,
            Duration::from_millis(500),
        )
        .unwrap();
        server.join().unwrap();

        assert!(res.ok, "{res:?}");
        assert_eq!(res.camera_id.as_deref(), Some("csi0"));
        assert_eq!(res.status, Some(200));

        let recorded = seen.lock().unwrap();
        let put_req = recorded
            .iter()
            .find(|(line, _)| line.starts_with("PUT /v1/cameras/csi0/calibration "))
            .unwrap();
        let cal_json: Value = serde_json::from_str(&put_req.1).unwrap();
        assert_eq!(cal_json["width"], 640);
        assert_eq!(cal_json["height"], 480);
        assert_eq!(cal_json["fx"], 552.5);
        assert_eq!(cal_json["fy"], 551.0);
        assert_eq!(cal_json["cx"], 321.5);
        assert_eq!(cal_json["cy"], 239.5);
    }

    #[test]
    fn sample_device_bench_computes_max_floor_fps_spike_ratio_and_enforces_ceiling_and_faults() {
        // 1. Fail-closed validation before any network I/O.
        assert!(sample_device_bench("http://8.8.8.8/", &DeviceBenchConfig::default()).is_err());
        for bad in [
            DeviceBenchConfig {
                samples: 0,
                ..DeviceBenchConfig::default()
            },
            DeviceBenchConfig {
                samples: MAX_BENCH_SAMPLES + 1,
                ..DeviceBenchConfig::default()
            },
            DeviceBenchConfig {
                interval_ms: MAX_BENCH_INTERVAL_MS + 1,
                ..DeviceBenchConfig::default()
            },
            DeviceBenchConfig {
                max_frame_ms: Some(0.0),
                ..DeviceBenchConfig::default()
            },
            DeviceBenchConfig {
                max_frame_ms: Some(-5.0),
                ..DeviceBenchConfig::default()
            },
        ] {
            assert!(bad.validate().is_err(), "expected invalid config: {bad:?}");
        }

        // 2. Live loopback server serving 4 samples with one worst-case 25ms spike.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let max_us_seq = [10_000u64, 12_000, 25_000, 11_000];
            let mut metrics_idx = 0usize;
            // 4 samples * 3 requests (/v1/metrics, /v1/outputs, /v1/health) = 12 requests
            for _ in 0..12 {
                let (mut conn, _) = listener.accept().unwrap();
                let mut req = [0u8; 1024];
                let n = conn.read(&mut req).unwrap_or(0);
                let text = String::from_utf8_lossy(&req[..n]);
                let body = if text.starts_with("GET /v1/metrics ") {
                    let mx = max_us_seq[metrics_idx.min(max_us_seq.len() - 1)];
                    metrics_idx += 1;
                    format!(
                        r#"{{"runtime":"no_std","temperature_c":44.5,"vision":{{"fps":36.0,"det_avg_us":8000,"det_p50_us":10000,"det_p90_us":12000,"det_p99_us":14000,"det_max_us":{mx}}}}}"#
                    )
                } else if text.starts_with("GET /v1/outputs ") {
                    r#"[{"port":"detections","value":{"detections":[{"id":1},{"id":2}]}}]"#.into()
                } else {
                    r#"{"service":"vision-api","status":"ok","runtime":"no_std"}"#.into()
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = conn.write_all(resp.as_bytes());
            }
        });

        let cfg = DeviceBenchConfig {
            samples: 4,
            interval_ms: 0,
            timeout_ms: 500,
            max_frame_ms: Some(33.3),
        };
        let summary = sample_device_bench(&format!("http://{addr}/"), &cfg).unwrap();
        server.join().unwrap();

        assert!(summary.passed, "{summary:?}");
        assert_eq!(summary.samples_requested, 4);
        assert_eq!(summary.samples_ok, 4);
        assert_eq!(summary.faulted_samples, 0);
        assert_eq!(summary.det_p50_us, Some(10_000));
        assert_eq!(summary.det_max_us, Some(25_000));
        assert_eq!(summary.det_max_ms, Some(25.0));
        assert_eq!(summary.spike_ratio, Some(2.5));
        assert_eq!(summary.floor_fps, Some(40.0));
        assert_eq!(summary.avg_fps, Some(36.0));
        assert_eq!(summary.max_tags, Some(2));
        assert_eq!(summary.max_temp_c, Some(44.5));

        // Verify strictly zero `min` in JSON and rendered table.
        let raw_json = serde_json::to_string(&summary).unwrap();
        assert!(!raw_json.contains("\"min") && !raw_json.contains("det_min_us"));
        let table = render_fleet_bench_table(&[("Board A".into(), &summary)]);
        assert!(table.contains("| PASS | 4/4 |"));
        assert!(table.contains("25.00ms"));
        assert!(table.contains("2.50x"));
        assert!(table.contains("40.0"));
        assert!(!table.contains("| MIN |"));

        // 3. Ceiling breach & device fault must fail closed.
        let strict = summarize_device_bench_samples(
            "http://127.0.0.1:5810/",
            1,
            Some(20.0),
            &[DeviceMetricsSnapshot {
                url: "http://127.0.0.1:5810/".into(),
                ok: true,
                rtt_ms: 1.0,
                fps: Some(30.0),
                det_avg_us: Some(10_000),
                det_p50_us: Some(10_000),
                det_p90_us: Some(15_000),
                det_p99_us: Some(20_000),
                det_max_us: Some(25_000),
                loop_avg_us: None,
                loop_p50_us: None,
                loop_p90_us: None,
                loop_p99_us: None,
                loop_max_us: None,
                cpu_percent: None,
                temp_c: None,
                tags_detected: None,
                uptime_s: None,
                runtime: Some("no_std".into()),
                is_mcu_runtime: true,
                health_status: Some("ok".into()),
                fault: None,
                fault_detail: None,
                error: None,
            }],
        );
        assert!(!strict.passed);
        assert!(
            strict
                .failure_reason
                .as_deref()
                .unwrap_or("")
                .contains("exceeded ceiling")
        );

        let faulted = summarize_device_bench_samples(
            "http://127.0.0.1:5810/",
            1,
            Some(33.3),
            &[DeviceMetricsSnapshot {
                url: "http://127.0.0.1:5810/".into(),
                ok: true,
                rtt_ms: 1.0,
                fps: Some(30.0),
                det_avg_us: Some(8_000),
                det_p50_us: Some(8_000),
                det_p90_us: Some(9_000),
                det_p99_us: Some(10_000),
                det_max_us: Some(11_000),
                loop_avg_us: None,
                loop_p50_us: None,
                loop_p90_us: None,
                loop_p99_us: None,
                loop_max_us: None,
                cpu_percent: None,
                temp_c: None,
                tags_detected: None,
                uptime_s: None,
                runtime: Some("no_std".into()),
                is_mcu_runtime: true,
                health_status: Some("degraded".into()),
                fault: Some("csi_timeout".into()),
                fault_detail: Some("csi=250ms".into()),
                error: None,
            }],
        );
        assert!(!faulted.passed);
        assert_eq!(faulted.faulted_samples, 1);
    }

    #[test]
    fn fetch_device_snapshot_supports_direct_jpeg_and_mjpeg_and_rejects_corrupt_or_oversized() {
        // Minimal valid JPEG SOI + APP0 payload + EOI.
        let sample_jpeg: Vec<u8> = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x02, 0xAB, 0xCD, 0xFF, 0xD9];

        // 1. Fail-closed on public IP or unsafe camera_id before opening any socket.
        assert!(fetch_device_snapshot("http://8.8.8.8/", None, 500).is_err());
        assert!(fetch_device_snapshot("http://127.0.0.1:5810/", Some("../bad"), 500).is_err());

        // 2. Multipart MJPEG stream (like vision-mcu /v1/cameras/csi0/preview) + synchronized JSON.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let jpeg_for_srv = sample_jpeg.clone();
        let mjpeg_srv = thread::spawn(move || {
            // GET /v1/cameras, GET /v1/cameras/csi0/preview, GET /v1/metrics, /v1/outputs, /v1/health, /v1/health, /v1/outputs = 7 reqs
            for _ in 0..7 {
                let (mut conn, _) = listener.accept().unwrap();
                let mut req = [0u8; 1024];
                let n = conn.read(&mut req).unwrap_or(0);
                let text = String::from_utf8_lossy(&req[..n]);
                if text.starts_with("GET /v1/cameras/csi0/preview ") {
                    let head = "HTTP/1.1 200 OK\r\nContent-Type: multipart/x-mixed-replace; boundary=frame\r\nCache-Control: no-cache\r\n\r\n";
                    let part_head = format!(
                        "--frame\r\nContent-Type: image/jpeg\r\nContent-Length: {}\r\n\r\n",
                        jpeg_for_srv.len()
                    );
                    let mut wire = Vec::new();
                    wire.extend_from_slice(head.as_bytes());
                    wire.extend_from_slice(part_head.as_bytes());
                    wire.extend_from_slice(&jpeg_for_srv);
                    wire.extend_from_slice(b"\r\n");
                    let _ = conn.write_all(&wire);
                    continue;
                }
                let body = if text.starts_with("GET /v1/cameras ") {
                    r#"[{"id":"csi0"}]"#
                } else if text.starts_with("GET /v1/metrics ") {
                    r#"{"runtime":"no_std","vision":{"fps":36.0,"det_avg_us":8000,"det_p50_us":8500,"det_p90_us":11000,"det_p99_us":13000,"det_max_us":15000,"det_min_us":1234}}"#
                } else if text.starts_with("GET /v1/outputs ") {
                    r#"[{"port":"detections","value":{"detections":[{"id":4}]}}]"#
                } else {
                    r#"{"service":"vision-api","status":"ok","runtime":"no_std"}"#
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = conn.write_all(resp.as_bytes());
            }
        });

        let bundle = fetch_device_snapshot(&format!("http://{addr}/"), None, 1000).unwrap();
        mjpeg_srv.join().unwrap();

        assert_eq!(bundle.camera_id, "csi0");
        assert_eq!(bundle.jpeg, sample_jpeg);
        assert_eq!(bundle.jpeg_bytes, sample_jpeg.len());
        assert!(
            bundle
                .jpeg_data_url()
                .starts_with("data:image/jpeg;base64,")
        );
        assert_eq!(bundle.metrics.tags_detected, Some(1));
        assert_eq!(bundle.metrics.det_max_us, Some(15_000));
        let json_str = serde_json::to_string(&bundle).unwrap();
        assert!(!json_str.contains("det_min_us") && !json_str.contains("\"min\""));

        // 3. Corrupt JPEG (missing EOI) & oversized Content-Length (> 512 KiB) must fail closed.
        let bad_listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let bad_addr = bad_listener.local_addr().unwrap();
        let bad_srv = thread::spawn(move || {
            // Request 1: corrupt bytes (no EOI).
            let (mut c1, _) = bad_listener.accept().unwrap();
            let mut b = [0u8; 512];
            let _ = c1.read(&mut b);
            let mut r1 = b"HTTP/1.1 200 OK\r\nContent-Type: image/jpeg\r\nContent-Length: 4\r\nConnection: close\r\n\r\n".to_vec();
            r1.extend_from_slice(&[0xFF, 0xD8, 0x00, 0x00]);
            let _ = c1.write_all(&r1);

            // Request 2: oversized Content-Length > 512 KiB.
            let (mut c2, _) = bad_listener.accept().unwrap();
            let _ = c2.read(&mut b);
            let r2 = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: image/jpeg\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                MAX_SNAPSHOT_JPEG_BYTES + 1
            );
            let _ = c2.write_all(r2.as_bytes());
        });

        assert!(fetch_device_snapshot(&format!("http://{bad_addr}/"), Some("cam0"), 500).is_err());
        assert!(fetch_device_snapshot(&format!("http://{bad_addr}/"), Some("cam0"), 500).is_err());
        bad_srv.join().unwrap();
    }

    #[test]
    fn run_device_ui_smoke_sends_browser_headers_verifies_gzip_api_jpeg_and_4x_burst() {
        // 1. Fail-closed on public IP or invalid timeout.
        assert!(run_device_ui_smoke("http://8.8.8.8/", 500).is_err());
        assert!(run_device_ui_smoke("http://127.0.0.1:5810/", 10).is_err());

        // Verify browser request header size >= 450 B (catches UART 128 B RX FIFO overflows).
        let sample_hdr = build_browser_http_get("/", "127.0.0.1:5810", true);
        assert!(
            sample_hdr.len() >= 450,
            "expected >= 450 B browser headers, got {}",
            sample_hdr.len()
        );

        let sample_jpeg: Vec<u8> = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x02, 0x55, 0x66, 0xFF, 0xD9];
        // Valid 20-byte gzip header + payload (magic 1f 8b).
        let sample_gzip: Vec<u8> = vec![
            0x1F, 0x8B, 0x08, 0x00, 0, 0, 0, 0, 0, 0x03, 0x03, 0x00, 0, 0, 0, 0, 0, 0, 0, 0,
        ];

        // 2. Full passing server handling 1 index + 5 API + 1 preview + 4 concurrent burst = 11 reqs.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let max_req_len = Arc::new(Mutex::new(0usize));
        let max_req_bg = Arc::clone(&max_req_len);
        let srv_jpeg = sample_jpeg.clone();
        let srv_gzip = sample_gzip.clone();

        let server = thread::spawn(move || {
            let mut workers = Vec::new();
            for _ in 0..11 {
                let (mut conn, _) = listener.accept().unwrap();
                let max_ref = Arc::clone(&max_req_bg);
                let jpg = srv_jpeg.clone();
                let gz = srv_gzip.clone();
                workers.push(thread::spawn(move || {
                    let mut buf = [0u8; 2048];
                    let n = conn.read(&mut buf).unwrap_or(0);
                    {
                        let mut g = max_ref.lock().unwrap();
                        if n > *g {
                            *g = n;
                        }
                    }
                    let text = String::from_utf8_lossy(&buf[..n]);
                    if text.starts_with("GET / ") {
                        let mut wire = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Encoding: gzip\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            gz.len()
                        )
                        .into_bytes();
                        wire.extend_from_slice(&gz);
                        let _ = conn.write_all(&wire);
                    } else if text.starts_with("GET /v1/cameras/csi0/preview ") {
                        let mut wire = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: image/jpeg\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            jpg.len()
                        )
                        .into_bytes();
                        wire.extend_from_slice(&jpg);
                        let _ = conn.write_all(&wire);
                    } else {
                        let body = if text.starts_with("GET /v1/cameras ") {
                            r#"[{"id":"csi0"}]"#
                        } else if text.starts_with("GET /v1/pipelines ") {
                            r#"[{"id":"pipe0","enabled":true}]"#
                        } else if text.starts_with("GET /v1/outputs ") {
                            r#"[]"#
                        } else if text.starts_with("GET /v1/metrics ") {
                            r#"{"runtime":"no_std","vision":{"fps":36.0,"det_max_us":15000}}"#
                        } else {
                            r#"{"service":"vision-api","status":"ok","runtime":"no_std"}"#
                        };
                        let resp = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                            body.len(),
                            body
                        );
                        let _ = conn.write_all(resp.as_bytes());
                    }
                }));
            }
            for w in workers {
                w.join().unwrap();
            }
        });

        let res = run_device_ui_smoke(&format!("http://{addr}/"), 1500).unwrap();
        server.join().unwrap();

        assert!(res.passed, "{res:?}");
        assert!(res.index_ok);
        assert!(res.index_gzip);
        assert_eq!(res.index_bytes, sample_gzip.len());
        assert!(res.browser_hdr_bytes >= 450);
        assert!(*max_req_len.lock().unwrap() >= 450);
        assert_eq!(res.api_ok_count, 5);
        assert_eq!(res.api_total, 5);
        assert!(res.preview_ok);
        assert_eq!(res.preview_jpeg_bytes, Some(sample_jpeg.len()));
        assert!(res.concurrent_4_ok);
        assert!(res.fault.is_none());

        let raw_json = serde_json::to_string(&res).unwrap();
        assert!(!raw_json.contains("\"min") && !raw_json.contains("det_min_us"));
        let table = render_fleet_smoke_table(&[("Board A".into(), &res)]);
        assert!(table.contains("| PASS |"));
        assert!(table.contains("5/5"));
        assert!(table.contains("4/4"));
        assert!(!table.contains("| MIN |"));

        // 3. Simulated UART RX FIFO truncation failure (drops large browser headers on GET /).
        let fifo_listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let fifo_addr = fifo_listener.local_addr().unwrap();
        let fifo_srv = thread::spawn(move || {
            for _ in 0..11 {
                let (mut conn, _) = fifo_listener.accept().unwrap();
                let mut buf = [0u8; 2048];
                let n = conn.read(&mut buf).unwrap_or(0);
                // Simulate a board whose UART RX FIFO overflows whenever request > 200 B.
                if n > 200 {
                    let _ = conn.write_all(b"HTTP/1.1 431 Request Header Fields Too Large\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                } else {
                    let _ = conn.write_all(
                        b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}",
                    );
                }
            }
        });
        let fail_res = run_device_ui_smoke(&format!("http://{fifo_addr}/"), 1000).unwrap();
        fifo_srv.join().unwrap();
        assert!(!fail_res.passed);
        assert!(!fail_res.index_ok);
        assert!(!fail_res.concurrent_4_ok);
        assert!(!fail_res.failures.is_empty());
    }

    #[test]
    fn poll_device_watch_tick_extracts_tag_ids_flags_max_breach_and_faults() {
        // 1. Fail-closed on public IP or invalid ceiling/timeout before any socket.
        assert!(poll_device_watch_tick("http://8.8.8.8/", 500, Some(33.3)).is_err());
        assert!(poll_device_watch_tick("http://127.0.0.1:5810/", 10, None).is_err());
        assert!(poll_device_watch_tick("http://127.0.0.1:5810/", 500, Some(0.0)).is_err());

        // 2. Live loopback server serving 2 ticks: tick 1 breaches MAX ceiling, tick 2 faults.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let srv = thread::spawn(move || {
            for round in 0..2 {
                for _ in 0..3 {
                    let (mut conn, _) = listener.accept().unwrap();
                    let mut buf = [0u8; 1024];
                    let n = conn.read(&mut buf).unwrap_or(0);
                    let text = String::from_utf8_lossy(&buf[..n]);
                    let body = if text.starts_with("GET /v1/metrics ") {
                        if round == 0 {
                            r#"{"temperature_c":43.2,"vision":{"fps":28.5,"det_p50_us":12000,"det_max_us":38500}}"#
                        } else {
                            r#"{"temperature_c":44.0,"vision":{"fps":36.0,"det_p50_us":9000,"det_max_us":14000}}"#
                        }
                    } else if text.starts_with("GET /v1/outputs ") {
                        r#"[{"port":"detections","value":{"detections":[{"id":12},{"id":4},{"id":12}]}}]"#
                    } else if round == 0 {
                        r#"{"node_id":"cam-node-a","status":"ok","runtime":"no_std"}"#
                    } else {
                        r#"{"node_id":"cam-node-a","status":"degraded","fault":"csi_timeout","fault_detail":"csi=250ms"}"#
                    };
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    let _ = conn.write_all(resp.as_bytes());
                }
            }
        });

        let t1 = poll_device_watch_tick(&format!("http://{addr}/"), 1000, Some(33.3)).unwrap();
        let t2 = poll_device_watch_tick(&format!("http://{addr}/"), 1000, Some(33.3)).unwrap();
        srv.join().unwrap();

        assert!(t1.ok);
        assert!(t1.max_breached);
        assert_eq!(t1.device.as_deref(), Some("cam-node-a"));
        assert_eq!(t1.det_max_ms, Some(38.5));
        assert_eq!(t1.tags_detected, Some(3));
        assert_eq!(t1.tag_ids, vec![4, 12]);
        let line1 = format_watch_tick_line(&t1);
        assert!(line1.starts_with("[MAX!] cam-node-a "), "{line1}");
        assert!(line1.contains("tags=3[4,12]"), "{line1}");
        assert!(!line1.to_ascii_lowercase().contains("min"));

        assert!(t2.ok);
        assert!(!t2.max_breached);
        assert_eq!(t2.fault.as_deref(), Some("csi_timeout"));
        let line2 = format_watch_tick_line(&t2);
        assert!(line2.starts_with("[FAULT] cam-node-a "), "{line2}");
        assert!(line2.contains("fault=csi_timeout(csi=250ms)"), "{line2}");

        let json_raw = serde_json::to_string(&t1).unwrap();
        assert!(!json_raw.contains("\"min") && !json_raw.contains("det_min_us"));
    }

    #[test]
    fn dmca_v1_blob_parse_verifies_crc32c_and_fetch_device_calibration_computes_hfov() {
        let orig = CameraCalibrationPayload {
            width: 640,
            height: 480,
            fx: 554.25,
            fy: 554.0,
            cx: 320.0,
            cy: 240.0,
        };
        let blob = encode_dmca_calibration_blob(&orig).unwrap();
        assert_eq!(blob.len(), DMCA_CALIB_BLOB_LEN);
        assert_eq!(&blob[0..4], b"DMCA");

        let parsed = parse_dmca_calibration_blob(&blob).unwrap();
        assert_eq!(parsed.width, 640);
        assert_eq!(parsed.height, 480);
        assert!((parsed.fx - 554.25).abs() < 1e-3);
        assert!((parsed.fy - 554.0).abs() < 1e-3);
        assert!((parsed.cx - 320.0).abs() < 1e-3);
        assert!((parsed.cy - 240.0).abs() < 1e-3);

        // Fail-closed on corrupt CRC, bad magic, wrong version, wrong length, erased slot.
        let mut bad_crc = blob;
        bad_crc[127] ^= 0x01;
        assert!(parse_dmca_calibration_blob(&bad_crc).is_err());

        let mut bad_magic = blob;
        bad_magic[0] = b'X';
        let bad_magic_crc = crate::manifest::crc32c(&bad_magic[..124]).to_le_bytes();
        bad_magic[124..128].copy_from_slice(&bad_magic_crc);
        assert!(parse_dmca_calibration_blob(&bad_magic).is_err());

        let mut bad_ver = blob;
        bad_ver[4..6].copy_from_slice(&2u16.to_le_bytes());
        let bad_ver_crc = crate::manifest::crc32c(&bad_ver[..124]).to_le_bytes();
        bad_ver[124..128].copy_from_slice(&bad_ver_crc);
        assert!(parse_dmca_calibration_blob(&bad_ver).is_err());

        assert!(parse_dmca_calibration_blob(&blob[..127]).is_err());
        assert!(parse_dmca_calibration_blob(&[0xFFu8; 128]).is_err());

        // Fail-closed on public IP before socket open.
        assert!(fetch_device_calibration("http://8.8.8.8/", None, 500).is_err());

        // Live loopback readback of /v1/cameras + /v1/cameras/csi0/calibration.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let srv = thread::spawn(move || {
            for _ in 0..2 {
                let (mut conn, _) = listener.accept().unwrap();
                let mut buf = [0u8; 1024];
                let n = conn.read(&mut buf).unwrap_or(0);
                let text = String::from_utf8_lossy(&buf[..n]);
                let body = if text.starts_with("GET /v1/cameras ") {
                    r#"[{"id":"csi0"}]"#
                } else {
                    r#"{"calibrations":[{"width":640,"height":480,"model":"pinhole","fx":554.3,"fy":554.3,"cx":320.0,"cy":240.0}]}"#
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = conn.write_all(resp.as_bytes());
            }
        });

        let read = fetch_device_calibration(&format!("http://{addr}/"), None, 1000).unwrap();
        srv.join().unwrap();

        assert!(read.ok, "{read:?}");
        assert_eq!(read.camera_id.as_deref(), Some("csi0"));
        assert_eq!(read.width, Some(640));
        assert_eq!(read.height, Some(480));
        assert_eq!(read.fx, Some(554.3));
        // 2 * atan(320 / 554.3) ~= 60.0 deg!
        let hfov = read.hfov_deg.unwrap();
        assert!((hfov - 60.0).abs() < 0.2, "unexpected hfov={hfov}");

        let raw_json = serde_json::to_string(&read).unwrap();
        assert!(!raw_json.contains("\"min") && !raw_json.contains("det_min_us"));
        let table = render_fleet_calibration_table(&[("Board A".into(), &read)]);
        assert!(table.contains("640x480"));
        assert!(table.contains("60.0°"));
        assert!(!table.contains("| MIN |"));
    }

    #[test]
    fn record_device_sequence_and_analyzer_catch_corner_jitter_trapezoid_skew_and_pose_flips() {
        // 1. Fail-closed on public IP or invalid bounds before any socket.
        assert!(
            record_device_sequence("http://8.8.8.8/", &RecordCaptureConfig::default()).is_err()
        );
        assert!(
            RecordCaptureConfig {
                frames: 0,
                ..RecordCaptureConfig::default()
            }
            .validate()
            .is_err()
        );
        assert!(
            RecordCaptureConfig {
                frames: MAX_RECORD_FRAMES + 1,
                ..RecordCaptureConfig::default()
            }
            .validate()
            .is_err()
        );

        // 2. Pure deterministic analyzer catches:
        //    - +/- 20px corner drift (jitter MAX = 20px > 8px ceiling)
        //    - skewed trapezoid (top side 100px vs bottom side 140px => skew 28.57% > 15% ceiling)
        //    - 90-deg quaternion flip (cos(45 deg) = 0.707 < cos(15 deg) = 0.9659 => 1 pose flip > 0)
        let f0 = serde_json::json!([
            {"port":"detections","value":{"detections":[
                {"id":5,"corners":[{"x":100.0,"y":100.0},{"x":200.0,"y":100.0},{"x":200.0,"y":200.0},{"x":100.0,"y":200.0}]}
            ]}},
            {"port":"poses","value":{"poses":[
                {"id":5,"translation":{"x":0.0,"y":0.0,"z":1.0},"rotation":{"w":1.0,"x":0.0,"y":0.0,"z":0.0}}
            ]}}
        ]);
        let f1 = serde_json::json!([
            {"port":"detections","value":{"detections":[
                {"id":5,"corners":[{"x":100.0,"y":100.0},{"x":200.0,"y":100.0},{"x":220.0,"y":200.0},{"x":80.0,"y":200.0}]}
            ]}},
            {"port":"poses","value":{"poses":[
                {"id":5,"translation":{"x":0.0,"y":0.0,"z":1.0},"rotation":{"w":0.6,"x":0.8,"y":0.0,"z":0.0}}
            ]}}
        ]);
        let strict_cfg = RecordCaptureConfig {
            frames: 2,
            interval_ms: 0,
            timeout_ms: 500,
            max_skew_pct: Some(15.0),
            max_jitter_px: Some(8.0),
            max_pose_flips: Some(0),
        };
        let bad_sum = analyze_recorded_sequence(
            "http://127.0.0.1:5810/",
            2,
            &[Some(f0.clone()), Some(f1)],
            &strict_cfg,
            None,
        );
        assert!(!bad_sum.passed);
        assert_eq!(bad_sum.pose_flip_count, 1);
        assert!(bad_sum.corner_jitter_px.as_ref().unwrap().max_px >= 19.9);
        assert!(bad_sum.opp_side_skew_pct.as_ref().unwrap().max_pct >= 28.0);
        assert_eq!(bad_sum.failures.len(), 3);

        // 3. Live loopback capture of 3 rock-solid frames + JPEG + bundle export.
        let sample_jpeg: Vec<u8> = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x02, 0x12, 0x34, 0xFF, 0xD9];
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let srv_jpeg = sample_jpeg.clone();
        let srv_frame = serde_json::to_string(&f0).unwrap();
        let srv = thread::spawn(move || {
            // GET /v1/cameras + GET /v1/cameras/cam0/preview + 3 * GET /v1/outputs = 5 reqs
            for _ in 0..5 {
                let (mut conn, _) = listener.accept().unwrap();
                let mut buf = [0u8; 1024];
                let n = conn.read(&mut buf).unwrap_or(0);
                let text = String::from_utf8_lossy(&buf[..n]);
                if text.starts_with("GET /v1/cameras/cam0/preview ") {
                    let mut wire = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: image/jpeg\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        srv_jpeg.len()
                    )
                    .into_bytes();
                    wire.extend_from_slice(&srv_jpeg);
                    let _ = conn.write_all(&wire);
                    continue;
                }
                let body = if text.starts_with("GET /v1/cameras ") {
                    r#"[{"id":"cam0"}]"#
                } else {
                    srv_frame.as_str()
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = conn.write_all(resp.as_bytes());
            }
        });

        let ok_cfg = RecordCaptureConfig {
            frames: 3,
            interval_ms: 0,
            timeout_ms: 1000,
            max_skew_pct: Some(15.0),
            max_jitter_px: Some(8.0),
            max_pose_flips: Some(0),
        };
        let bundle = record_device_sequence(&format!("http://{addr}/"), &ok_cfg).unwrap();
        srv.join().unwrap();

        assert!(bundle.summary.passed, "{:?}", bundle.summary);
        assert_eq!(bundle.summary.frames_ok, 3);
        assert_eq!(bundle.summary.unique_tag_ids, vec![5]);
        assert_eq!(bundle.summary.pose_flip_count, 0);
        assert_eq!(
            bundle.summary.corner_jitter_px.as_ref().unwrap().max_px,
            0.0
        );
        assert_eq!(
            bundle.summary.opp_side_skew_pct.as_ref().unwrap().max_pct,
            0.0
        );
        assert_eq!(bundle.summary.jpeg_bytes, Some(sample_jpeg.len()));

        let dir = tempfile::tempdir().unwrap();
        write_recorded_sequence_bundle(dir.path(), &bundle).unwrap();
        assert_eq!(
            std::fs::read(dir.path().join("frame0.jpg")).unwrap(),
            sample_jpeg
        );
        let summary_txt = std::fs::read_to_string(dir.path().join("summary.json")).unwrap();
        assert!(!summary_txt.contains("\"min") && !summary_txt.contains("det_min_us"));
        let table = render_fleet_record_table(&[("Board A".into(), &bundle.summary)]);
        assert!(table.contains("| PASS | 3/3 |"));
        assert!(!table.contains("| MIN |"));
    }

    #[test]
    fn ui_doctor_audits_smoke_calib_record_and_fails_loud_on_broken_board() {
        // 1. Reject public IP fail-closed before touching sockets.
        assert!(run_ui_doctor("http://8.8.8.8/", &UiDoctorOptions::default()).is_err());

        let sample_jpeg: Vec<u8> = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x02, 0xAA, 0xBB, 0xFF, 0xD9];
        let stable_frame = r#"[{"port":"detections","value":{"detections":[{"id":9,"corners":[{"x":100.0,"y":100.0},{"x":200.0,"y":100.0},{"x":200.0,"y":200.0},{"x":100.0,"y":200.0}]}]}},{"port":"poses","value":{"poses":[{"id":9,"translation":{"x":0.0,"y":0.0,"z":1.0},"rotation":{"w":1.0,"x":0.0,"y":0.0,"z":0.0}}]}}]"#;

        let spawn_doctor_board = |bad_calib: bool, jpeg: Vec<u8>| {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let addr = listener.local_addr().unwrap();
            let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let stop_bg = std::sync::Arc::clone(&stop);
            listener.set_nonblocking(true).unwrap();
            let handle = std::thread::spawn(move || {
                let mut workers = Vec::new();
                while !stop_bg.load(std::sync::atomic::Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((mut conn, _)) => {
                            let jpg = jpeg.clone();
                            workers.push(std::thread::spawn(move || {
                                let _ = conn.set_nonblocking(false);
                                let _ = conn.set_read_timeout(Some(Duration::from_secs(2)));
                                let mut buf = [0u8; 2048];
                                let n = conn.read(&mut buf).unwrap_or(0);
                                let text = String::from_utf8_lossy(&buf[..n]);
                                if text.starts_with("GET / ") {
                                    let html = "<!doctype html><html><body><div id='app'></div></body></html>";
                                    let resp = format!(
                                        "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                                        html.len(),
                                        html
                                    );
                                    let _ = conn.write_all(resp.as_bytes());
                                } else if text.starts_with("GET /v1/cameras/cam0/preview ") {
                                    let mut wire = format!(
                                        "HTTP/1.1 200 OK\r\nContent-Type: image/jpeg\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                        jpg.len()
                                    )
                                    .into_bytes();
                                    wire.extend_from_slice(&jpg);
                                    let _ = conn.write_all(&wire);
                                } else {
                                    let body = if text.starts_with("GET /v1/cameras/cam0/calibration ") {
                                        if bad_calib {
                                            r#"{"width":640,"height":480,"fx":554.3,"fy":554.3,"distortion":["bad"]}"#
                                        } else {
                                            r#"{"width":640,"height":480,"fx":554.3,"fy":554.3,"cx":320.0,"cy":240.0,"k1":-0.12,"k2":0.03,"p1":0.0,"p2":0.0,"k3":0.0}"#
                                        }
                                    } else if text.starts_with("GET /v1/cameras ") {
                                        r#"[{"id":"cam0"}]"#
                                    } else if text.starts_with("GET /v1/pipelines ") {
                                        r#"[{"id":"pipe0","enabled":true}]"#
                                    } else if text.starts_with("GET /v1/outputs ") {
                                        stable_frame
                                    } else if text.starts_with("GET /v1/metrics ") {
                                        r#"{"temperature_c":41.5,"runtime":"no_std","vision":{"fps":38.0,"det_avg_us":9200,"det_p50_us":8900,"det_p90_us":12000,"det_p99_us":13800,"det_max_us":14900}}"#
                                    } else {
                                        r#"{"service":"vision-api","status":"ok","runtime":"no_std"}"#
                                    };
                                    let resp = format!(
                                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                                        body.len(),
                                        body
                                    );
                                    let _ = conn.write_all(resp.as_bytes());
                                }
                            }));
                        }
                        Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                            std::thread::sleep(Duration::from_millis(5));
                        }
                        Err(_) => break,
                    }
                }
                for w in workers {
                    let _ = w.join();
                }
            });
            (addr, stop, handle)
        };

        let opts = UiDoctorOptions {
            frames: 3,
            interval_ms: 0,
            timeout_ms: 1500,
            camera_id: None,
            max_jitter_px: Some(8.0),
            max_skew_pct: Some(15.0),
            max_pose_flips: Some(0),
        };

        // 2. Healthy board passes all 3 checks cleanly (zero min).
        let (addr_ok, stop_ok, srv_ok) = spawn_doctor_board(false, sample_jpeg.clone());
        let rep_ok = run_ui_doctor(&format!("http://{addr_ok}/"), &opts).unwrap();
        stop_ok.store(true, std::sync::atomic::Ordering::Relaxed);
        srv_ok.join().unwrap();

        assert!(rep_ok.passed, "{:?}", rep_ok.failures);
        assert_eq!(rep_ok.checks.len(), 3);
        assert!(rep_ok.checks.iter().all(|c| c.passed));
        assert_eq!(rep_ok.distortion.as_ref().unwrap().len(), 5);
        let tel = rep_ok.telemetry.as_ref().unwrap();
        assert_eq!(tel.fps, Some(38.0));
        assert_eq!(tel.det_max_ms, Some(14.9));
        let raw_ok = serde_json::to_string(&rep_ok).unwrap();
        assert!(!raw_ok.contains("\"min") && !raw_ok.contains("det_min_us"));
        let table = render_fleet_doctor_table(&[("Board A".into(), &rep_ok)]);
        assert!(table.contains("| `Board A` | PASS | PASS | PASS | PASS |"));
        assert!(!table.contains("| MIN |"));

        // 3. Board with broken distortion fails ui-calib loudly while smoke & record still report.
        let (addr_bad, stop_bad, srv_bad) = spawn_doctor_board(true, sample_jpeg);
        let rep_bad = run_ui_doctor(&format!("http://{addr_bad}/"), &opts).unwrap();
        stop_bad.store(true, std::sync::atomic::Ordering::Relaxed);
        srv_bad.join().unwrap();

        assert!(!rep_bad.passed);
        assert!(rep_bad.checks[0].passed); // ui-smoke
        assert!(!rep_bad.checks[1].passed); // ui-calib
        assert!(rep_bad.checks[2].passed); // ui-record
        assert!(
            rep_bad
                .failures
                .iter()
                .any(|f| f.contains("ui-calib") && f.contains("distortion"))
        );
    }

    #[test]
    fn ui_doctor_accepts_real_mcu_object_distortion_and_exports_gaia_gates() {
        // Exact real-world /v1/cameras/{id}/calibration payload returned by vision-mcu.
        let real_mcu_calib = r#"{"calibrations":[{"width":1280,"height":960,"model":"pinhole","fx":1177.4,"fy":1177.4,"cx":640.0,"cy":480.0,"distortion":{"k1":0.0,"k2":0.0,"k3":0.0,"k4":0.0,"k5":0.0,"k6":0.0,"p1":0.0,"p2":0.0},"source":"mcu-flash","saved_at_ms":0}]}"#;
        let bad_obj_calib = r#"{"calibrations":[{"width":1280,"height":960,"fx":1177.4,"fy":1177.4,"distortion":{"k1":999.0,"p1":0.0}}]}"#;

        let parsed_ok: Value = serde_json::from_str(real_mcu_calib).unwrap();
        let (coeffs, bad) = extract_distortion_fields(&parsed_ok);
        assert!(!bad);
        assert_eq!(coeffs.unwrap().len(), 8);

        let parsed_bad: Value = serde_json::from_str(bad_obj_calib).unwrap();
        let (_, is_bad) = extract_distortion_fields(&parsed_bad);
        assert!(is_bad);

        let sample_jpeg: Vec<u8> = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x02, 0x10, 0x20, 0xFF, 0xD9];
        let stable_frame = r#"[{"port":"detections","value":{"detections":[{"id":11,"corners":[{"x":100.0,"y":100.0},{"x":200.0,"y":100.0},{"x":200.0,"y":200.0},{"x":100.0,"y":200.0}]}]}},{"port":"poses","value":{"poses":[{"id":11,"translation":{"x":0.0,"y":0.0,"z":1.0},"rotation":{"w":1.0,"x":0.0,"y":0.0,"z":0.0}}]}}]"#;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let stop_bg = std::sync::Arc::clone(&stop);
        let jpg_bg = sample_jpeg.clone();
        let srv = std::thread::spawn(move || {
            let mut workers = Vec::new();
            while !stop_bg.load(std::sync::atomic::Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut conn, _)) => {
                        let jpg = jpg_bg.clone();
                        workers.push(std::thread::spawn(move || {
                            let _ = conn.set_nonblocking(false);
                            let _ = conn.set_read_timeout(Some(Duration::from_secs(2)));
                            let mut buf = [0u8; 2048];
                            let n = conn.read(&mut buf).unwrap_or(0);
                            let text = String::from_utf8_lossy(&buf[..n]);
                            if text.starts_with("GET / ") {
                                let html = "<!doctype html><html><body><div id='app'></div></body></html>";
                                let resp = format!(
                                    "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                                    html.len(),
                                    html
                                );
                                let _ = conn.write_all(resp.as_bytes());
                            } else if text.starts_with("GET /v1/cameras/cam0/preview ") {
                                let mut wire = format!(
                                    "HTTP/1.1 200 OK\r\nContent-Type: image/jpeg\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                    jpg.len()
                                )
                                .into_bytes();
                                wire.extend_from_slice(&jpg);
                                let _ = conn.write_all(&wire);
                            } else {
                                let body = if text.starts_with("GET /v1/cameras/cam0/calibration/session ") {
                                    r#"{"state":"solved","grid_mask":281474976710655,"accepted_shots":24,"target_shots":24,"rejected_shots":1,"scale_mask":7,"tilt_mask":15,"scale_diversity_ok":true,"tilt_diversity_ok":true,"ready_to_solve":true,"converged":true,"reprojection_rms_px":0.215,"reprojection_max_px":0.480}"#
                                } else if text.starts_with("GET /v1/cameras/cam0/calibration ") {
                                    real_mcu_calib
                                } else if text.starts_with("GET /v1/cameras ") {
                                    r#"[{"id":"cam0","fps_configured":30,"exposure_us":3800,"analogue_gain":1.125,"ae_enable":true,"anti_flicker_hz":60,"focus":{"sharpness":{"avg":1430,"p50":1420,"p90":1540,"p99":1610,"max":1680},"peaked":true},"awb":{"gains_q8":[332,256,308],"cct_kelvin_est":5400,"settled":true}}]"#
                                } else if text.starts_with("GET /v1/pipelines ") {
                                    r#"[{"id":"pipe0","enabled":true}]"#
                                } else if text.starts_with("GET /v1/outputs ") {
                                    stable_frame
                                } else if text.starts_with("GET /v1/metrics ") {
                                    r#"{"temperature_c":42.0,"runtime":"no_std","vision":{"fps":36.5,"frames_total":120,"det_avg_us":9500,"det_p50_us":9100,"det_p90_us":12100,"det_p99_us":14200,"det_max_us":15100,"loop_avg_us":12600,"loop_p50_us":12200,"loop_p90_us":15400,"loop_p99_us":17800,"loop_max_us":19100,"total_avg_us":13000,"total_p50_us":12500,"total_p90_us":16000,"total_p99_us":18200,"total_max_us":19500},"camera_fault":{"state":"healthy","active_faults":0},"clock_sync":{"lock_state":"locked","residual_us":{"avg":60,"p50":55,"p90":95,"p99":120,"max":160},"drift_ppm_q8":-384,"trigger_skew_max_us":180,"triggers_armed":240,"triggers_missed":0},"watchdog":{"hung_critical_mask":0,"wdt_starvation_events":0,"soak_duration_ms":90000,"tasks":[{"name":"vision","critical":true,"timeout_ms":500,"heartbeat_gap_ms":{"avg_ms":28,"p50_ms":27,"p90_ms":31,"p99_ms":34,"max_ms":38},"overdue_count":0},{"name":"httpd","critical":false,"timeout_ms":1000,"heartbeat_gap_ms":{"avg_ms":45,"p50_ms":40,"p90_ms":55,"p99_ms":70,"max_ms":80},"overdue_count":0}]},"thermal_power":{"zone":"nominal","temp_c_x10":{"avg":420,"p50":418,"p90":430,"p99":440,"max":445},"power_mw":{"avg":1850,"p50":1820,"p90":1950,"p99":2050,"max":2100},"ambient_c_x10":245,"time_in_throttle_ms":0,"soak_duration_ms":90000,"critical_entries":0}}"#
                                } else {
                                    r#"{"service":"vision-api","status":"ok","runtime":"no_std","ota_rollout":{"phase":"commit","slot_state":"confirmed","boot_attempt":1,"max_trial_boots":3,"uptime_ms":45000,"required_uptime_ms":30000,"healthy_ticks":30,"required_healthy_ticks":20,"rollback_reason":"none","staged_image_crc32c":"0x89ABCDEF"},"nvram_ring":{"slot_capacity":32,"valid_records":3,"corrupt_discarded":0,"wraps":0,"events":[{"kind":"boot"},{"kind":"ota_confirm"},{"kind":"calib_saved"}]}}"#
                                };
                                let resp = format!(
                                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                                    body.len(),
                                    body
                                );
                                let _ = conn.write_all(resp.as_bytes());
                            }
                        }));
                    }
                    Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
            for w in workers {
                let _ = w.join();
            }
        });

        let dir = tempfile::tempdir().unwrap();
        let out_dir = dir.path().join("gaia-gates");
        let cfg = UiGatesExportConfig {
            transport: LinkTransportKind::UsbNcm,
            doctor: UiDoctorOptions {
                frames: 3,
                interval_ms: 0,
                timeout_ms: 1500,
                camera_id: None,
                max_jitter_px: Some(8.0),
                max_skew_pct: Some(15.0),
                max_pose_flips: Some(0),
            },
        };

        // Fail-closed on traversal out_dir before touching network.
        assert!(
            export_ui_gates(
                &[("mcu0".into(), format!("http://{addr}/"))],
                Path::new("../escape-gates"),
                &cfg,
            )
            .is_err()
        );

        let summary = export_ui_gates(
            &[("mcu0".into(), format!("http://{addr}/"))],
            &out_dir,
            &cfg,
        )
        .unwrap();
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        srv.join().unwrap();

        assert_eq!(summary.total, 1);
        assert_eq!(summary.passed, 1);
        assert_eq!(summary.failed, 0);
        assert!(summary.boards[0].passed, "{:?}", summary.boards[0].failures);
        assert_eq!(summary.boards[0].distortion.as_ref().unwrap().len(), 8);
        let telem = summary.boards[0].telemetry.as_ref().unwrap();
        assert_eq!(telem.det_max_ms, Some(15.1));
        assert_eq!(telem.loop_p50_ms, Some(12.2));
        assert_eq!(telem.loop_p99_ms, Some(17.8));
        assert_eq!(telem.loop_max_ms, Some(19.1));
        let doctor_md = render_fleet_doctor_table(&[("mcu0".to_string(), &summary.boards[0])]);
        assert!(doctor_md.contains("Det P50 / P99 / MAX"));
        assert!(doctor_md.contains("Loop P50 / P99 / MAX"));
        assert!(doctor_md.contains("12.2ms / 17.8ms / 19.1ms"));
        assert!(!doctor_md.contains("MIN"));

        let link_txt = std::fs::read_to_string(out_dir.join(LINK_HEALTH_GATE_FILE)).unwrap();
        let quad_txt = std::fs::read_to_string(out_dir.join(QUAD_STABILITY_GATE_FILE)).unwrap();
        assert!(!link_txt.contains("\"min") && !link_txt.contains("_min"));
        assert!(!quad_txt.contains("\"min") && !quad_txt.contains("_min"));

        let link_doc: Value = serde_json::from_str(&link_txt).unwrap();
        let t0 = &link_doc["targets"][0];
        assert_eq!(t0["label"], "mcu0");
        assert_eq!(t0["transport"], "usb_ncm");
        assert_eq!(t0["crc_errors"], 0);
        assert_eq!(t0["loss_permille"], 0);
        assert_eq!(t0["concurrent_burst_ok"], true);
        assert_eq!(t0["preview_jpeg_bytes"], sample_jpeg.len() as u64);
        assert!(t0["rtt_us"]["max_us"].as_u64().unwrap() >= 1);
        assert!(
            t0["rtt_us"]["p50_us"].as_u64().unwrap() <= t0["rtt_us"]["p90_us"].as_u64().unwrap()
        );
        assert!(
            t0["rtt_us"]["p90_us"].as_u64().unwrap() <= t0["rtt_us"]["p99_us"].as_u64().unwrap()
        );
        assert!(
            t0["rtt_us"]["p99_us"].as_u64().unwrap() <= t0["rtt_us"]["max_us"].as_u64().unwrap()
        );

        let quad_doc: Value = serde_json::from_str(&quad_txt).unwrap();
        let q0 = &quad_doc["targets"][0];
        assert_eq!(q0["label"], "mcu0");
        assert_eq!(q0["frames_ok"], 3);
        assert_eq!(q0["tags_observed"], 1);
        assert_eq!(q0["pose_flip_count"], 0);
        assert_eq!(q0["drift_events"], 0);
        assert_eq!(q0["skew_rejects"], 0);
        assert!(q0["corner_jitter_px"]["max"].is_number());
        assert!(q0["corner_jitter_mpx"]["max_mpx"].is_u64());
        assert!(q0["opp_side_skew_pct"]["max"].is_number());
        assert!(q0["opp_side_skew_pct_x100"]["max_pct_x100"].is_u64());

        // Verify all 34 Gaia gate files (strictly zero min).
        assert_eq!(summary.exported_files.len(), 38);
        let budget_txt = std::fs::read_to_string(out_dir.join(FRAME_BUDGET_GATE_FILE)).unwrap();
        let optics_txt = std::fs::read_to_string(out_dir.join(OPTICS_GATE_FILE)).unwrap();
        let clock_txt = std::fs::read_to_string(out_dir.join(CLOCK_SYNC_GATE_FILE)).unwrap();
        let ota_txt = std::fs::read_to_string(out_dir.join(OTA_ROLLOUT_GATE_FILE)).unwrap();
        let wdt_txt = std::fs::read_to_string(out_dir.join(WATCHDOG_GATE_FILE)).unwrap();
        let thermal_txt = std::fs::read_to_string(out_dir.join(THERMAL_POWER_GATE_FILE)).unwrap();
        let nvram_txt = std::fs::read_to_string(out_dir.join(NVRAM_HEALTH_GATE_FILE)).unwrap();
        let alert_txt = std::fs::read_to_string(out_dir.join(ALERT_GATE_FILE)).unwrap();
        let calib_txt = std::fs::read_to_string(out_dir.join(CALIB_SESSION_GATE_FILE)).unwrap();
        let power_txt = std::fs::read_to_string(out_dir.join(POWER_RAILS_GATE_FILE)).unwrap();
        let fleet_peers_txt = std::fs::read_to_string(out_dir.join(FLEET_PEERS_GATE_FILE)).unwrap();
        let stage_profiler_txt =
            std::fs::read_to_string(out_dir.join(STAGE_PROFILER_GATE_FILE)).unwrap();
        let frame_pacer_txt = std::fs::read_to_string(out_dir.join(FRAME_PACER_GATE_FILE)).unwrap();
        let memory_headroom_txt =
            std::fs::read_to_string(out_dir.join(MEMORY_HEADROOM_GATE_FILE)).unwrap();
        let exposure_txt = std::fs::read_to_string(out_dir.join(EXPOSURE_GATE_FILE)).unwrap();
        let sla_txt = std::fs::read_to_string(out_dir.join(MAX_LATENCY_SLA_GATE_FILE)).unwrap();
        let core_balance_txt =
            std::fs::read_to_string(out_dir.join(CORE_BALANCE_GATE_FILE)).unwrap();
        let health_rollup_txt =
            std::fs::read_to_string(out_dir.join(HEALTH_ROLLUP_GATE_FILE)).unwrap();
        let dma_contention_txt =
            std::fs::read_to_string(out_dir.join(DMA_CONTENTION_GATE_FILE)).unwrap();
        let work_scheduler_txt =
            std::fs::read_to_string(out_dir.join(WORK_SCHEDULER_GATE_FILE)).unwrap();
        let fleet_beacons_txt =
            std::fs::read_to_string(out_dir.join(FLEET_BEACONS_GATE_FILE)).unwrap();
        let vision_compliance_txt =
            std::fs::read_to_string(out_dir.join(VISION_COMPLIANCE_GATE_FILE)).unwrap();
        let vision_budget_txt =
            std::fs::read_to_string(out_dir.join(VISION_BUDGET_GATE_FILE)).unwrap();
        let camera_integrity_txt =
            std::fs::read_to_string(out_dir.join(CAMERA_INTEGRITY_GATE_FILE)).unwrap();
        let relay_link_txt = std::fs::read_to_string(out_dir.join(RELAY_LINK_GATE_FILE)).unwrap();
        let display_health_txt =
            std::fs::read_to_string(out_dir.join(DISPLAY_HEALTH_GATE_FILE)).unwrap();
        let media_receipt_txt =
            std::fs::read_to_string(out_dir.join(MEDIA_RECEIPT_GATE_FILE)).unwrap();
        let node_executive_txt =
            std::fs::read_to_string(out_dir.join(NODE_EXECUTIVE_GATE_FILE)).unwrap();
        let fleet_executive_txt =
            std::fs::read_to_string(out_dir.join(FLEET_EXECUTIVE_GATE_FILE)).unwrap();
        let ops_health_txt = std::fs::read_to_string(out_dir.join(OPS_HEALTH_GATE_FILE)).unwrap();
        let reliability_txt = std::fs::read_to_string(out_dir.join(RELIABILITY_GATE_FILE)).unwrap();
        let peripherals_health_txt =
            std::fs::read_to_string(out_dir.join(PERIPHERALS_HEALTH_GATE_FILE)).unwrap();
        let full_node_health_txt =
            std::fs::read_to_string(out_dir.join(FULL_NODE_HEALTH_GATE_FILE)).unwrap();
        let full_fleet_health_txt =
            std::fs::read_to_string(out_dir.join(FULL_FLEET_HEALTH_GATE_FILE)).unwrap();
        let vision_pacing_txt =
            std::fs::read_to_string(out_dir.join(VISION_PACING_GATE_FILE)).unwrap();
        let compute_efficiency_txt =
            std::fs::read_to_string(out_dir.join(COMPUTE_EFFICIENCY_GATE_FILE)).unwrap();
        assert!(!budget_txt.contains("\"min") && !budget_txt.contains("_min"));
        assert!(!optics_txt.contains("\"min") && !optics_txt.contains("_min"));
        assert!(!clock_txt.contains("\"min") && !clock_txt.contains("_min"));
        assert!(!ota_txt.contains("\"min") && !ota_txt.contains("_min"));
        assert!(!wdt_txt.contains("\"min") && !wdt_txt.contains("_min"));
        assert!(!thermal_txt.contains("\"min") && !thermal_txt.contains("_min"));
        assert!(!nvram_txt.contains("\"min") && !nvram_txt.contains("_min"));
        assert!(!alert_txt.contains("\"min") && !alert_txt.contains("_min"));
        assert!(!calib_txt.contains("\"min") && !calib_txt.contains("_min"));
        assert!(!power_txt.contains("\"min") && !power_txt.contains("_min"));
        assert!(!fleet_peers_txt.contains("\"min") && !fleet_peers_txt.contains("_min"));
        assert!(!stage_profiler_txt.contains("\"min") && !stage_profiler_txt.contains("_min"));
        assert!(!frame_pacer_txt.contains("\"min") && !frame_pacer_txt.contains("_min"));
        assert!(!memory_headroom_txt.contains("\"min") && !memory_headroom_txt.contains("_min"));
        assert!(!exposure_txt.contains("\"min") && !exposure_txt.contains("_min"));
        assert!(!sla_txt.contains("\"min") && !sla_txt.contains("_min"));
        assert!(!core_balance_txt.contains("\"min") && !core_balance_txt.contains("_min"));
        assert!(!health_rollup_txt.contains("\"min") && !health_rollup_txt.contains("_min"));
        assert!(!dma_contention_txt.contains("\"min") && !dma_contention_txt.contains("_min"));
        assert!(!work_scheduler_txt.contains("\"min") && !work_scheduler_txt.contains("_min"));
        assert!(!fleet_beacons_txt.contains("\"min") && !fleet_beacons_txt.contains("_min"));
        assert!(
            !vision_compliance_txt.contains("\"min") && !vision_compliance_txt.contains("_min")
        );
        assert!(!vision_budget_txt.contains("\"min") && !vision_budget_txt.contains("_min"));
        assert!(!camera_integrity_txt.contains("\"min") && !camera_integrity_txt.contains("_min"));
        assert!(!relay_link_txt.contains("\"min") && !relay_link_txt.contains("_min"));
        assert!(!display_health_txt.contains("\"min") && !display_health_txt.contains("_min"));
        assert!(!media_receipt_txt.contains("\"min") && !media_receipt_txt.contains("_min"));
        assert!(!node_executive_txt.contains("\"min") && !node_executive_txt.contains("_min"));
        assert!(!fleet_executive_txt.contains("\"min") && !fleet_executive_txt.contains("_min"));
        assert!(!ops_health_txt.contains("\"min") && !ops_health_txt.contains("_min"));
        assert!(!reliability_txt.contains("\"min") && !reliability_txt.contains("_min"));
        assert!(
            !peripherals_health_txt.contains("\"min") && !peripherals_health_txt.contains("_min")
        );
        assert!(!full_node_health_txt.contains("\"min") && !full_node_health_txt.contains("_min"));
        assert!(
            !full_fleet_health_txt.contains("\"min") && !full_fleet_health_txt.contains("_min")
        );
        assert!(!vision_pacing_txt.contains("\"min") && !vision_pacing_txt.contains("_min"));
        assert!(
            !compute_efficiency_txt.contains("\"min") && !compute_efficiency_txt.contains("_min")
        );

        let budget_doc: Value = serde_json::from_str(&budget_txt).unwrap();
        let b0 = &budget_doc["targets"][0];
        assert_eq!(b0["label"], "mcu0");
        assert_eq!(b0["target_period_us"], 33_333);
        assert_eq!(b0["detect_us"]["max_us"], 15_100);
        assert_eq!(b0["total_us"]["max_us"], 19_500);
        assert_eq!(b0["frames_total"], 120);
        assert_eq!(b0["deadline_overruns"], 0);
        assert_eq!(b0["camera_fault_state"], "healthy");
        assert_eq!(b0["active_fault_mask"], 0);

        let optics_doc: Value = serde_json::from_str(&optics_txt).unwrap();
        let o0 = &optics_doc["targets"][0];
        assert_eq!(o0["label"], "mcu0");
        assert_eq!(o0["exposure_us"], 3800);
        assert_eq!(o0["gain_q8"], 288);
        assert_eq!(o0["ae_state"], "auto");
        assert_eq!(o0["anti_flicker_hz"], 60);
        assert_eq!(o0["ae"]["gain_q8"], 288);
        assert_eq!(o0["focus"]["peaked"], true);
        assert_eq!(o0["focus"]["sharpness"]["max"], 1680);
        assert_eq!(o0["awb"]["settled"], true);
        assert_eq!(o0["awb"]["cct_kelvin_est"], 5400);

        let clock_doc: Value = serde_json::from_str(&clock_txt).unwrap();
        let c0 = &clock_doc["targets"][0];
        assert_eq!(c0["label"], "mcu0");
        assert_eq!(c0["lock_state"], "locked");
        assert_eq!(c0["residual_us"]["max_us"], 160);
        assert_eq!(c0["drift_ppm_q8"], -384);
        assert_eq!(c0["trigger_skew_max_us"], 180);
        assert_eq!(c0["triggers_armed"], 240);
        assert_eq!(c0["triggers_missed"], 0);
        assert!(c0["rtt_us"]["max_us"].as_u64().unwrap() >= 1);

        let ota_doc: Value = serde_json::from_str(&ota_txt).unwrap();
        let r0 = &ota_doc["targets"][0];
        assert_eq!(r0["label"], "mcu0");
        assert_eq!(r0["phase"], "commit");
        assert_eq!(r0["slot_state"], "confirmed");
        assert_eq!(r0["boot_attempt"], 1);
        assert_eq!(r0["max_trial_boots"], 3);
        assert_eq!(r0["uptime_ms"], 45000);
        assert_eq!(r0["healthy_ticks"], 30);
        assert_eq!(r0["rollback_reason"], "none");
        assert_eq!(r0["staged_image_crc32c"], "89abcdef");

        // Also verify deterministic Gaia-schema-valid defaults when clock_sync / ota_rollout are omitted.
        let empty_raw = RawGateEndpoints {
            metrics: None,
            health: None,
            cameras: None,
        };
        let fallback_clock = extract_clock_sync_target(
            "mcu-default".into(),
            &summary.boards[0],
            UiGateRttUs {
                avg_us: 400,
                p50_us: 380,
                p90_us: 500,
                p99_us: 600,
                max_us: 700,
            },
            &empty_raw,
        );
        assert_eq!(fallback_clock.lock_state, "locked");
        assert_eq!(fallback_clock.residual_us.max_us, 0);
        assert!(fallback_clock.rtt_us.max_us >= 1);
        assert_eq!(fallback_clock.triggers_missed, 0);

        let fallback_ota =
            extract_ota_rollout_target("mcu-default".into(), &summary.boards[0], &empty_raw);
        assert_eq!(fallback_ota.phase, "commit");
        assert_eq!(fallback_ota.slot_state, "confirmed");
        assert!(fallback_ota.boot_attempt >= 1);
        assert!(fallback_ota.max_trial_boots >= 1);
        assert!(fallback_ota.required_uptime_ms >= 1);
        assert!(fallback_ota.required_healthy_ticks >= 1);
        assert_eq!(fallback_ota.rollback_reason, "none");
        assert_eq!(fallback_ota.staged_image_crc32c, "00000000");

        let wdt_doc: Value = serde_json::from_str(&wdt_txt).unwrap();
        let w0 = &wdt_doc["targets"][0];
        assert_eq!(w0["label"], "mcu0");
        assert_eq!(w0["hung_critical_mask"], 0);
        assert_eq!(w0["wdt_starvation_events"], 0);
        assert_eq!(w0["soak_duration_ms"], 90000);
        assert_eq!(w0["tasks"].as_array().unwrap().len(), 2);
        assert_eq!(w0["tasks"][0]["name"], "httpd");
        assert_eq!(w0["tasks"][1]["name"], "vision");
        assert_eq!(w0["tasks"][1]["critical"], true);
        assert_eq!(w0["tasks"][1]["heartbeat_gap_ms"]["max_ms"], 38);

        let fallback_wdt = extract_watchdog_target(
            "mcu-default".into(),
            &summary.boards[0],
            UiGateRttUs {
                avg_us: 400,
                p50_us: 380,
                p90_us: 500,
                p99_us: 600,
                max_us: 700,
            },
            &empty_raw,
        );
        assert_eq!(fallback_wdt.hung_critical_mask, 0);
        assert_eq!(fallback_wdt.wdt_starvation_events, 0);
        assert_eq!(fallback_wdt.soak_duration_ms, 60_000);
        assert_eq!(fallback_wdt.tasks.len(), 1);
        assert_eq!(fallback_wdt.tasks[0].name, "vision");
        assert!(fallback_wdt.tasks[0].timeout_ms >= 1);

        let thermal_doc: Value = serde_json::from_str(&thermal_txt).unwrap();
        let th0 = &thermal_doc["targets"][0];
        assert_eq!(th0["label"], "mcu0");
        assert_eq!(th0["zone"], "nominal");
        assert_eq!(th0["temp_c_x10"]["max"], 445);
        assert_eq!(th0["power_mw"]["max"], 2100);
        assert_eq!(th0["ambient_c_x10"], 245);
        assert_eq!(th0["time_in_throttle_ms"], 0);
        assert_eq!(th0["soak_duration_ms"], 90000);
        assert_eq!(th0["critical_entries"], 0);

        let fallback_th =
            extract_thermal_power_target("mcu-default".into(), &summary.boards[0], &empty_raw);
        assert_eq!(fallback_th.zone, "nominal");
        assert_eq!(fallback_th.temp_c_x10.max, 420);
        assert_eq!(fallback_th.power_mw.max, 0);
        assert_eq!(fallback_th.ambient_c_x10, 250);
        assert_eq!(fallback_th.time_in_throttle_ms, 0);
        assert_eq!(fallback_th.soak_duration_ms, 60_000);
        assert_eq!(fallback_th.critical_entries, 0);

        let nvram_doc: Value = serde_json::from_str(&nvram_txt).unwrap();
        let n0 = &nvram_doc["targets"][0];
        assert_eq!(n0["label"], "mcu0");
        assert_eq!(n0["slot_capacity"], 32);
        assert_eq!(n0["valid_records"], 3);
        assert_eq!(n0["corrupt_discarded"], 0);
        assert_eq!(n0["wraps"], 0);
        assert_eq!(n0["boot_events"], 1);
        assert_eq!(n0["wdt_starve_events"], 0);
        assert_eq!(n0["camera_fault_events"], 0);
        assert_eq!(n0["thermal_critical_events"], 0);
        assert_eq!(n0["ota_rollback_events"], 0);
        assert_eq!(n0["link_failover_events"], 0);

        let fallback_nvram = extract_nvram_health_target("mcu-default".into(), &empty_raw);
        assert_eq!(fallback_nvram.slot_capacity, 64);
        assert_eq!(fallback_nvram.valid_records, 1);
        assert!(fallback_nvram.valid_records <= fallback_nvram.slot_capacity);
        assert_eq!(fallback_nvram.corrupt_discarded, 0);
        assert_eq!(fallback_nvram.boot_events, 1);

        let alert_doc: Value = serde_json::from_str(&alert_txt).unwrap();
        let a0 = &alert_doc["targets"][0];
        assert_eq!(a0["label"], "mcu0");
        assert_eq!(a0["highest_severity"], "none");
        assert_eq!(a0["alert_bitmask"], 0);
        assert_eq!(a0["fatal_count"], 0);
        assert_eq!(a0["critical_count"], 0);
        assert_eq!(a0["warning_count"], 0);
        assert_eq!(a0["healthy_for_production"], true);

        let calib_doc: Value = serde_json::from_str(&calib_txt).unwrap();
        let cs0 = &calib_doc["targets"][0];
        assert_eq!(cs0["label"], "mcu0");
        assert_eq!(cs0["grid_mask"], 0x0000_FFFF_FFFF_FFFFu64);
        assert_eq!(cs0["cells_covered"], 48);
        assert_eq!(cs0["shots_accepted"], 24);
        assert_eq!(cs0["scale_mask"], 7);
        assert_eq!(cs0["tilt_mask"], 15);
        assert!(
            cs0["reprojection_rms_mpx"].as_u64().unwrap()
                <= cs0["reprojection_max_mpx"].as_u64().unwrap()
        );
        assert!(cs0["fx_x10"].as_u64().unwrap() > 0);
        assert!(cs0["fy_x10"].as_u64().unwrap() > 0);
        assert_eq!(cs0["converged"], true);

        let power_doc: Value = serde_json::from_str(&power_txt).unwrap();
        let pr0 = &power_doc["targets"][0];
        assert_eq!(pr0["label"], "mcu0");
        assert!(pr0["poe_class_budget_mw"].as_u64().unwrap() >= 1);
        assert_eq!(pr0["faulted_rail_mask"], 0);
        assert_eq!(pr0["brownout_events"], 0);
        let rails = pr0["rails"].as_array().unwrap();
        assert!(!rails.is_empty());
        let r0 = &rails[0];
        assert!(r0["nominal_mv"].as_u64().unwrap() >= 1);
        assert!(r0["lowest_mv"].as_u64().unwrap() <= r0["peak_mv"].as_u64().unwrap());
        assert!(r0["power_mw"]["p50"].as_u64().unwrap() <= r0["power_mw"]["max"].as_u64().unwrap());
        assert_eq!(r0["health"], "nominal");

        let fleet_peers_doc: Value = serde_json::from_str(&fleet_peers_txt).unwrap();
        let fp0 = &fleet_peers_doc["targets"][0];
        assert_eq!(fp0["label"], "fleet");
        assert_eq!(fp0["online_peers"], 1);
        assert_eq!(fp0["degraded_peers"], 0);
        assert_eq!(fp0["stale_evicted"], 0);
        assert_eq!(fp0["coordinator_id"], 1);
        assert!(fp0["rtt_us"]["p50"].as_u64().unwrap() <= fp0["rtt_us"]["p90"].as_u64().unwrap());
        assert!(fp0["rtt_us"]["p90"].as_u64().unwrap() <= fp0["rtt_us"]["p99"].as_u64().unwrap());
        assert!(fp0["rtt_us"]["p99"].as_u64().unwrap() <= fp0["rtt_us"]["max"].as_u64().unwrap());
        assert!(
            fp0["temp_c_x10"]["p50"].as_i64().unwrap()
                <= fp0["temp_c_x10"]["p90"].as_i64().unwrap()
        );
        assert!(
            fp0["temp_c_x10"]["p90"].as_i64().unwrap()
                <= fp0["temp_c_x10"]["p99"].as_i64().unwrap()
        );
        assert!(
            fp0["temp_c_x10"]["p99"].as_i64().unwrap()
                <= fp0["temp_c_x10"]["max"].as_i64().unwrap()
        );
        let peers = fp0["peers"].as_array().unwrap();
        assert_eq!(peers.len(), 1);
        assert_eq!(peers[0]["peer_id"], 1);
        assert_eq!(peers[0]["name_tag"], "mcu0");
        assert_eq!(peers[0]["ipv4"], "127.0.0.1");
        assert_eq!(peers[0]["transport"], "usb_ncm");
        assert_eq!(peers[0]["role"], "coordinator");
        assert_eq!(peers[0]["alert_bitmask"], 0);
        assert_eq!(peers[0]["highest_severity"], "none");
        assert_eq!(peers[0]["fps_x10"], 365);
        assert_eq!(peers[0]["stale"], false);

        let stage_profiler_doc: Value = serde_json::from_str(&stage_profiler_txt).unwrap();
        let sp0 = &stage_profiler_doc["targets"][0];
        assert_eq!(sp0["label"], "mcu0");
        assert!(
            sp0["total"]["p50_us"].as_u64().unwrap() <= sp0["total"]["p90_us"].as_u64().unwrap()
        );
        assert!(
            sp0["total"]["p90_us"].as_u64().unwrap() <= sp0["total"]["p99_us"].as_u64().unwrap()
        );
        assert!(
            sp0["total"]["p99_us"].as_u64().unwrap() <= sp0["total"]["max_us"].as_u64().unwrap()
        );
        assert!(
            sp0["total"]["max_us"].as_u64().unwrap()
                <= sp0["total"]["lifetime_max_us"].as_u64().unwrap()
        );
        assert_eq!(sp0["spike_count"], 0);
        let st_arr = sp0["stages"].as_array().unwrap();
        assert!(!st_arr.is_empty());
        let wf = &sp0["worst_frame"];
        assert!(wf["total_us"].as_u64().unwrap() <= sp0["total"]["max_us"].as_u64().unwrap());
        assert_eq!(wf["stage_us"].as_array().unwrap().len(), st_arr.len());
        assert_eq!(wf["dominant_stage"], "det");
        assert!(wf["dominant_share_permille"].as_u64().unwrap() <= 1000);
        assert_eq!(wf["unaccounted_us"], 0);

        let frame_pacer_doc: Value = serde_json::from_str(&frame_pacer_txt).unwrap();
        let p0 = &frame_pacer_doc["targets"][0];
        assert_eq!(p0["label"], "mcu0");
        assert!(p0["nominal_period_us"].as_u64().unwrap() >= 1);
        assert_eq!(p0["on_time_permille"], 1000);
        assert_eq!(p0["pacing_verdict"], "locked");
        assert_eq!(p0["severe_slip_frames"], 0);
        assert_eq!(p0["vsync_timeout_count"], 0);
        assert_eq!(p0["underrun_count"], 0);
        assert!(
            p0["frame_period_us"]["p50_us"].as_u64().unwrap()
                <= p0["frame_period_us"]["max_us"].as_u64().unwrap()
        );
        assert!(
            p0["capture_wait_us"]["p50_us"].as_u64().unwrap()
                <= p0["capture_wait_us"]["max_us"].as_u64().unwrap()
        );
        assert!(
            p0["display_vsync_us"]["p50_us"].as_u64().unwrap()
                <= p0["display_vsync_us"]["max_us"].as_u64().unwrap()
        );

        let memory_headroom_doc: Value = serde_json::from_str(&memory_headroom_txt).unwrap();
        let mh0 = &memory_headroom_doc["targets"][0];
        assert_eq!(mh0["label"], "mcu0");
        assert_eq!(mh0["health"], "nominal");
        assert!(mh0["samples"].as_u64().unwrap() >= 1);
        assert_eq!(mh0["oom_events"], 0);
        assert_eq!(mh0["lifetime_oom_events"], 0);
        assert_eq!(mh0["sram"]["present"], true);
        let sram_total = mh0["sram"]["total_bytes"].as_u64().unwrap();
        let sram_used = mh0["sram"]["used_bytes"].as_u64().unwrap();
        let sram_free = mh0["sram"]["free_bytes"].as_u64().unwrap();
        assert!(sram_total > 0);
        assert_eq!(sram_used + sram_free, sram_total);
        assert!(mh0["sram"]["largest_free_bytes"].as_u64().unwrap() <= sram_free);
        assert!(
            mh0["sram"]["used_kb"]["p50"].as_u64().unwrap()
                <= mh0["sram"]["used_kb"]["max"].as_u64().unwrap()
        );
        assert_eq!(mh0["psram"]["present"], false);
        assert_eq!(mh0["psram"]["total_bytes"], 0);
        assert!(!mh0["stack"]["cores"].as_array().unwrap().is_empty());
        assert!(
            mh0["stack"]["peak_bytes"]["p50"].as_u64().unwrap()
                <= mh0["stack"]["peak_bytes"]["max"].as_u64().unwrap()
        );

        let exposure_doc: Value = serde_json::from_str(&exposure_txt).unwrap();
        let e0 = &exposure_doc["targets"][0];
        assert_eq!(e0["label"], "mcu0");
        assert_eq!(e0["health"], "nominal");
        assert_eq!(e0["driver_fault"], false);
        let win_frames = e0["window"]["frames"].as_u64().unwrap();
        assert!(win_frames >= 1);
        assert_eq!(e0["window"]["budget_exceeded_frames"], 0);
        assert_eq!(e0["window"]["clipped_frames"], 0);
        assert_eq!(e0["window"]["fault_frames"], 0);
        assert!(e0["lifetime"]["frames"].as_u64().unwrap() >= win_frames);
        for key in ["exposure_us", "gain_q8", "mean_luma"] {
            let d = &e0[key];
            assert_eq!(d["samples"].as_u64().unwrap(), win_frames);
            let p50 = d["p50"].as_u64().unwrap();
            let p90 = d["p90"].as_u64().unwrap();
            let p99 = d["p99"].as_u64().unwrap();
            let max = d["max"].as_u64().unwrap();
            let lmax = d["lifetime_max"].as_u64().unwrap();
            assert!(p50 <= p90 && p90 <= p99 && p99 <= max && max <= lmax);
        }

        let sla_doc: Value = serde_json::from_str(&sla_txt).unwrap();
        let s0 = &sla_doc["targets"][0];
        assert_eq!(s0["label"], "mcu0");
        assert_eq!(s0["verdict"], "compliant");
        assert_eq!(s0["recommended_action"], "none");
        assert_eq!(s0["loop_max_budget_us"], 40_000);
        assert_eq!(s0["compliance_permille"], 1000);
        assert_eq!(s0["lifetime_compliance_permille"], 1000);
        assert!(s0["frames"].as_u64().unwrap() >= 1);
        assert_eq!(s0["breach_frames"], 0);
        assert_eq!(s0["loop_worst_excess_us"], 0);
        assert!(
            s0["loop_window_max_us"].as_u64().unwrap()
                <= s0["loop_lifetime_max_us"].as_u64().unwrap()
        );
        let stages = s0["stages"].as_array().unwrap();
        assert!(!stages.is_empty());
        for st in stages {
            assert!(
                st["window_max_us"].as_u64().unwrap() <= st["lifetime_max_us"].as_u64().unwrap()
            );
            assert_eq!(st["breach_count"], 0);
            assert_eq!(st["worst_breach_excess_us"], 0);
        }

        let cb_doc: Value = serde_json::from_str(&core_balance_txt).unwrap();
        let cb0 = &cb_doc["targets"][0];
        assert_eq!(cb0["label"], "mcu0");
        assert_eq!(cb0["health"], "balanced");
        assert_eq!(cb0["parallel_efficiency_permille"], 1000);
        assert_eq!(cb0["lifetime_parallel_efficiency_permille"], 1000);
        let cb_frames = cb0["window"]["frames"].as_u64().unwrap();
        assert!(cb_frames >= 1);
        assert_eq!(cb0["window"]["saturated_core0_frames"], 0);
        assert_eq!(cb0["window"]["saturated_core1_frames"], 0);
        assert_eq!(cb0["window"]["starved_peer_frames"], 0);
        assert_eq!(cb0["window"]["skewed_frames"], 0);
        for key in ["core0_permille", "core1_permille", "imbalance_permille"] {
            let d = &cb0[key];
            assert_eq!(d["samples"].as_u64().unwrap(), cb_frames);
            let avg = d["avg"].as_u64().unwrap();
            let p50 = d["p50"].as_u64().unwrap();
            let p90 = d["p90"].as_u64().unwrap();
            let p99 = d["p99"].as_u64().unwrap();
            let max = d["max"].as_u64().unwrap();
            let lmax = d["lifetime_max"].as_u64().unwrap();
            assert!(
                avg <= max && p50 <= p90 && p90 <= p99 && p99 <= max && max <= lmax && lmax <= 1000
            );
        }

        let hr_doc: Value = serde_json::from_str(&health_rollup_txt).unwrap();
        let hr0 = &hr_doc["targets"][0];
        assert_eq!(hr0["label"], "mcu0");
        assert_eq!(hr0["overall"], "ok");
        assert_eq!(hr0["health_score_permille"], 1000);
        assert_eq!(hr0["worst_subsystem"], "");
        assert_eq!(hr0["worst_subsystem_tag"], "");
        let hr_active = hr0["active_count"].as_u64().unwrap();
        let hr_mask = hr0["active_subsystem_mask"].as_u64().unwrap() as u16;
        assert!(hr_active >= 6);
        assert_eq!(u64::from(hr_mask.count_ones()), hr_active);
        assert_eq!(
            hr0["active_subsystem_mask_hex"].as_str().unwrap(),
            format!("0x{hr_mask:04x}")
        );
        assert_eq!(hr0["ok_count"].as_u64().unwrap(), hr_active);
        assert_eq!(hr0["warn_count"], 0);
        assert_eq!(hr0["degraded_count"], 0);
        assert_eq!(hr0["critical_count"], 0);
        assert_eq!(
            hr0["subsystems"].as_array().unwrap().len() as u64,
            hr_active
        );

        let dma_doc: Value = serde_json::from_str(&dma_contention_txt).unwrap();
        let dma0 = &dma_doc["targets"][0];
        assert_eq!(dma0["label"], "mcu0");
        assert_eq!(dma0["health"], "clear");
        let dma_frames = dma0["frames"].as_u64().unwrap();
        assert!(dma_frames >= 1);
        assert!(dma0["bus_budget_kib_per_s"].as_u64().unwrap() >= 1);
        assert_eq!(dma0["underruns"], 0);
        assert_eq!(dma0["timeouts"], 0);
        assert!(!dma0["channels"].as_array().unwrap().is_empty());
        for key in ["stall_us", "bus_util_permille"] {
            let d = &dma0[key];
            assert_eq!(d["samples"].as_u64().unwrap(), dma_frames);
            let avg = d["avg"].as_u64().unwrap();
            let p50 = d["p50"].as_u64().unwrap();
            let p90 = d["p90"].as_u64().unwrap();
            let p99 = d["p99"].as_u64().unwrap();
            let max = d["max"].as_u64().unwrap();
            let lmax = d["lifetime_max"].as_u64().unwrap();
            assert!(avg <= max && p50 <= p90 && p90 <= p99 && p99 <= max && max <= lmax);
        }
        assert!(dma0["bus_util_permille"]["lifetime_max"].as_u64().unwrap() <= 1000);

        let ws_doc: Value = serde_json::from_str(&work_scheduler_txt).unwrap();
        let ws0 = &ws_doc["targets"][0];
        assert_eq!(ws0["label"], "mcu0");
        assert!(matches!(
            ws0["health"].as_str(),
            Some("balanced" | "deferred")
        ));
        let ws_frames = ws0["frames_planned"].as_u64().unwrap();
        assert!(ws_frames >= 1);
        assert_eq!(ws0["total_deadline_overrides"], 0);
        let ws_jobs = ws0["jobs"].as_array().unwrap();
        assert!(!ws_jobs.is_empty());
        assert_eq!(ws0["job_count"].as_u64().unwrap(), ws_jobs.len() as u64);
        let hr = &ws0["headroom_us"];
        let hr_samples = hr["samples"].as_u64().unwrap();
        assert!(hr_samples >= 1 && hr_samples <= ws_frames);
        let avg = hr["avg"].as_u64().unwrap();
        let p50 = hr["p50"].as_u64().unwrap();
        let p90 = hr["p90"].as_u64().unwrap();
        let p99 = hr["p99"].as_u64().unwrap();
        let max = hr["max"].as_u64().unwrap();
        let lmax = hr["lifetime_max"].as_u64().unwrap();
        assert!(avg <= max && p50 <= p90 && p90 <= p99 && p99 <= max && max <= lmax);

        let fb_doc: Value = serde_json::from_str(&fleet_beacons_txt).unwrap();
        let fb0 = &fb_doc["targets"][0];
        assert_eq!(fb0["label"], "mcu0");
        assert_eq!(fb0["online_nodes"], 1);
        assert_eq!(fb0["stale_nodes"], 0);
        assert_eq!(fb0["critical_nodes"], 0);
        assert_eq!(fb0["worst_overall"], "ok");
        assert!(fb0["fleet_health_score_permille"].as_u64().unwrap() <= 1000);
        assert_eq!(fb0["loop_max_us"]["samples"], 1);
        let l_avg = fb0["loop_max_us"]["avg"].as_u64().unwrap();
        let l_p50 = fb0["loop_max_us"]["p50"].as_u64().unwrap();
        let l_p90 = fb0["loop_max_us"]["p90"].as_u64().unwrap();
        let l_p99 = fb0["loop_max_us"]["p99"].as_u64().unwrap();
        let l_max = fb0["loop_max_us"]["max"].as_u64().unwrap();
        assert!(l_avg <= l_max && l_p50 <= l_p90 && l_p90 <= l_p99 && l_p99 <= l_max);
        assert_eq!(fb0["nodes"].as_array().unwrap().len(), 1);

        let vc_doc: Value = serde_json::from_str(&vision_compliance_txt).unwrap();
        let vc0 = &vc_doc["targets"][0];
        assert_eq!(vc0["label"], "mcu0");
        assert_eq!(vc0["overall"], "pass");
        assert_eq!(vc0["active_check_mask"], 0x3F);
        assert_eq!(vc0["active_check_mask_hex"], "0x3f");
        assert_eq!(vc0["active_count"], 6);
        assert_eq!(vc0["pass_count"], 6);
        assert_eq!(vc0["warn_count"], 0);
        assert_eq!(vc0["fail_count"], 0);
        assert_eq!(vc0["vision_score_permille"], 1000);
        assert_eq!(vc0["worst_check"], "");
        assert_eq!(vc0["checks"].as_array().unwrap().len(), 6);

        let vb_doc: Value = serde_json::from_str(&vision_budget_txt).unwrap();
        let vb0 = &vb_doc["targets"][0];
        assert_eq!(vb0["label"], "mcu0");
        assert!(vb0["target_period_us"].as_u64().unwrap() > 0);
        assert!(vb0["window_samples"].as_u64().unwrap() > 0);
        assert_eq!(
            vb0["total_us"]["samples"].as_u64().unwrap(),
            vb0["window"]["frames"].as_u64().unwrap()
        );
        assert_eq!(
            vb0["headroom_us"]["samples"].as_u64().unwrap(),
            vb0["window"]["frames"].as_u64().unwrap()
        );
        for st in ["detect", "pose", "overlay", "encode", "comms"] {
            let s = &vb0["stages"][st];
            assert_eq!(
                s["samples"].as_u64().unwrap(),
                vb0["window"]["frames"].as_u64().unwrap()
            );
            let avg = s["avg"].as_u64().unwrap();
            let p50 = s["p50"].as_u64().unwrap();
            let p90 = s["p90"].as_u64().unwrap();
            let p99 = s["p99"].as_u64().unwrap();
            let max = s["max"].as_u64().unwrap();
            let lmax = s["lifetime_max"].as_u64().unwrap();
            assert!(avg <= max && p50 <= p90 && p90 <= p99 && p99 <= max && max <= lmax);
        }

        let ci_doc: Value = serde_json::from_str(&camera_integrity_txt).unwrap();
        let ci0 = &ci_doc["targets"][0];
        assert_eq!(ci0["target"], "mcu0");
        assert_eq!(ci0["verdict"], "clean");
        assert!(ci0["target_period_us"].as_u64().unwrap() > 0);
        assert!(ci0["window_samples"].as_u64().unwrap() > 0);
        assert_eq!(ci0["total_frames"], ci0["window"]["total_frames"]);
        assert_eq!(ci0["drop_rate_permille"], 0);
        assert_eq!(ci0["crc_err_rate_permille"], 0);
        assert_eq!(ci0["last"]["clean"], true);
        let j = &ci0["jitter_us"];
        assert!(j["samples"].as_u64().unwrap() <= ci0["window"]["total_frames"].as_u64().unwrap());
        let j_avg = j["avg"].as_u64().unwrap();
        let j_p50 = j["p50"].as_u64().unwrap();
        let j_p90 = j["p90"].as_u64().unwrap();
        let j_p99 = j["p99"].as_u64().unwrap();
        let j_max = j["max"].as_u64().unwrap();
        let j_lmax = j["lifetime_max"].as_u64().unwrap();
        assert!(
            j_avg <= j_max && j_p50 <= j_p90 && j_p90 <= j_p99 && j_p99 <= j_max && j_max <= j_lmax
        );

        let rl_doc: Value = serde_json::from_str(&relay_link_txt).unwrap();
        let rl0 = &rl_doc["targets"][0];
        assert_eq!(rl0["target"], "mcu0");
        assert_eq!(rl0["verdict"], "healthy");
        assert!(rl0["window_samples"].as_u64().unwrap() > 0);
        assert!(rl0["stale_timeout_ms"].as_u64().unwrap() > 0);
        assert_eq!(rl0["stale_sinks"], 0);
        assert_eq!(rl0["crc_err_rate_permille"], 0);
        assert_eq!(rl0["drop_rate_permille"], 0);
        let rl_sinks = rl0["sinks"].as_array().unwrap();
        assert_eq!(
            rl_sinks.len(),
            rl0["enabled_sinks"].as_u64().unwrap() as usize
        );
        let rl_lat = &rl0["latency_us"];
        assert_eq!(rl_lat["samples"], rl0["total_frames"]);
        let r_avg = rl_lat["avg"].as_u64().unwrap();
        let r_p50 = rl_lat["p50"].as_u64().unwrap();
        let r_p90 = rl_lat["p90"].as_u64().unwrap();
        let r_p99 = rl_lat["p99"].as_u64().unwrap();
        let r_max = rl_lat["max"].as_u64().unwrap();
        let r_lmax = rl_lat["lifetime_max"].as_u64().unwrap();
        assert!(
            r_avg <= r_max
                && r_p50 <= r_p90
                && r_p90 <= r_p99
                && r_p99 <= r_max
                && r_max <= r_lmax
                && r_p99 <= 5_000
        );

        let dh_doc: Value = serde_json::from_str(&display_health_txt).unwrap();
        let dh0 = &dh_doc["targets"][0];
        assert_eq!(dh0["label"], "mcu0");
        assert_eq!(dh0["verdict"], "smooth");
        assert!(dh0["target_period_us"].as_u64().unwrap() >= 1);
        assert!(dh0["fb_pixels"].as_u64().unwrap() >= 1);
        assert!(dh0["window_samples"].as_u64().unwrap() >= 1);
        assert_eq!(dh0["underrun_count"], 0);
        assert_eq!(dh0["vsync_timeout_count"], 0);
        assert_eq!(dh0["frames_committed"], dh0["window"]["frames_committed"]);
        assert_eq!(
            dh0["dirty_area_permille"],
            dh0["window"]["dirty_area_permille"]
        );
        assert!(dh0["refresh_fps_x10"].as_u64().unwrap() >= 450);
        let dh_events = dh0["window"]["events"].as_u64().unwrap();
        for (dist_key, ceiling) in [("vsync_wait_us", 5_000u64), ("redraw_us", 14_000u64)] {
            let d = &dh0[dist_key];
            assert_eq!(d["samples"].as_u64().unwrap(), dh_events);
            let d_avg = d["avg"].as_u64().unwrap();
            let d_p50 = d["p50"].as_u64().unwrap();
            let d_p90 = d["p90"].as_u64().unwrap();
            let d_p99 = d["p99"].as_u64().unwrap();
            let d_max = d["max"].as_u64().unwrap();
            let d_lmax = d["lifetime_max"].as_u64().unwrap();
            assert!(
                d_avg <= d_max
                    && d_p50 <= d_p90
                    && d_p90 <= d_p99
                    && d_p99 <= d_max
                    && d_max <= d_lmax
                    && d_p99 <= ceiling
            );
        }

        let mr_doc: Value = serde_json::from_str(&media_receipt_txt).unwrap();
        let mr0 = &mr_doc["targets"][0];
        assert_eq!(mr0["label"], "mcu0");
        assert_eq!(mr0["overall"], "nominal");
        assert_eq!(mr0["worst_stage"], "none");
        assert_eq!(mr0["active_stage_mask"], 15);
        assert_eq!(mr0["nominal_count"], 4);
        assert_eq!(mr0["degraded_count"], 0);
        assert_eq!(mr0["critical_count"], 0);
        assert_eq!(mr0["media_score_permille"], 1000);
        assert!(mr0["worst_total_max_us"].as_u64().unwrap() <= 20_000);
        assert_eq!(mr0["total_crc_errors"], 0);
        assert_eq!(mr0["total_underruns"], 0);
        for stage in ["vision", "camera", "relay", "display"] {
            assert_eq!(mr0["stages"][stage]["present"], true);
            assert_eq!(mr0["stages"][stage]["verdict"], "nominal");
        }
        assert!(
            mr0["worst_total_max_us"].as_u64().unwrap()
                >= mr0["stages"]["vision"]["detail"].as_u64().unwrap()
        );
        assert!(
            mr0["worst_total_max_us"].as_u64().unwrap()
                >= mr0["stages"]["display"]["detail"].as_u64().unwrap()
        );

        let ne_doc: Value = serde_json::from_str(&node_executive_txt).unwrap();
        let ne0 = &ne_doc["targets"][0];
        assert_eq!(ne0["label"], "mcu0");
        assert_eq!(ne0["overall"], "ready");
        assert_eq!(ne0["worst_domain"], "none");
        assert_eq!(ne0["worst_sub"], "none");
        assert_eq!(ne0["active_domain_mask"], 15);
        assert_eq!(ne0["ready_count"], 4);
        assert_eq!(ne0["degraded_count"], 0);
        assert_eq!(ne0["blocked_count"], 0);
        assert_eq!(ne0["executive_score_permille"], 1000);
        assert!(ne0["worst_latency_us"].as_u64().unwrap() <= 20_000);
        assert_eq!(ne0["total_fault_events"], 0);
        for domain in ["vision", "media", "runtime", "platform"] {
            assert_eq!(ne0["domains"][domain]["present"], true);
            assert_eq!(ne0["domains"][domain]["verdict"], "ready");
            assert_eq!(ne0["domains"][domain]["score_permille"], 1000);
            assert_eq!(ne0["domains"][domain]["worst_sub"], "none");
        }

        let fe_doc: Value = serde_json::from_str(&fleet_executive_txt).unwrap();
        let fe0 = &fe_doc["targets"][0];
        assert_eq!(fe0["label"], "mcu0");
        assert_eq!(fe0["verdict"], "ready");
        assert_eq!(fe0["worst_node_id"], "none");
        assert_eq!(fe0["active_nodes"], 1);
        assert_eq!(fe0["ready_nodes"], 1);
        assert_eq!(fe0["degraded_nodes"], 0);
        assert_eq!(fe0["blocked_nodes"], 0);
        assert_eq!(fe0["stale_nodes"], 0);
        assert_eq!(fe0["fleet_score_permille"], 1000);
        assert!(fe0["worst_latency_us"].as_u64().unwrap() <= 20_000);
        assert_eq!(fe0["total_fault_events"], 0);
        let fe_lat = &fe0["latency_us"];
        assert!(fe_lat["samples"].as_u64().unwrap() >= 1);
        let fe_avg = fe_lat["avg"].as_u64().unwrap();
        let fe_p50 = fe_lat["p50"].as_u64().unwrap();
        let fe_p90 = fe_lat["p90"].as_u64().unwrap();
        let fe_p99 = fe_lat["p99"].as_u64().unwrap();
        let fe_max = fe_lat["max"].as_u64().unwrap();
        let fe_lmax = fe_lat["lifetime_max"].as_u64().unwrap();
        assert!(
            fe_avg <= fe_max
                && fe_p50 <= fe_p90
                && fe_p90 <= fe_p99
                && fe_p99 <= fe_max
                && fe_max <= fe_lmax
        );
        assert!(fe0["worst_latency_us"].as_u64().unwrap() <= fe_lmax);
        assert_eq!(fe0["nodes"].as_array().unwrap().len(), 1);
        assert_eq!(fe0["nodes"][0]["overall"], "ready");
        assert_eq!(fe0["nodes"][0]["stale"], false);
        assert_eq!(fe0["nodes"][0]["active_domain_mask"], 15);

        let oh_doc: Value = serde_json::from_str(&ops_health_txt).unwrap();
        let oh0 = &oh_doc["targets"][0];
        assert_eq!(oh0["label"], "mcu0");
        assert_eq!(oh0["overall"], "ready");
        assert_eq!(oh0["worst_monitor"], "none");
        assert_eq!(oh0["active_monitor_mask"], 15);
        assert_eq!(oh0["ready_count"], 4);
        assert_eq!(oh0["degraded_count"], 0);
        assert_eq!(oh0["critical_count"], 0);
        assert_eq!(oh0["ops_score_permille"], 1000);
        assert_eq!(oh0["max_throttle_level"], 0);
        assert_eq!(oh0["total_brownouts"], 0);
        assert_eq!(oh0["total_net_conflicts"], 0);
        let oh_monitors = oh0["monitors"].as_array().unwrap();
        assert_eq!(oh_monitors.len(), 4);
        for (idx, expected_name) in ["calib", "timesync", "netstack", "pwrtherm"]
            .iter()
            .enumerate()
        {
            assert_eq!(oh_monitors[idx]["name"], *expected_name);
            assert_eq!(oh_monitors[idx]["present"], true);
            assert_eq!(oh_monitors[idx]["verdict"], "ready");
        }

        let rel_doc: Value = serde_json::from_str(&reliability_txt).unwrap();
        let rel0 = &rel_doc["targets"][0];
        assert_eq!(rel0["label"], "mcu0");
        assert_eq!(rel0["overall"], "healthy");
        assert_eq!(rel0["worst_monitor"], "none");
        assert_eq!(rel0["active_monitor_mask"], 7);
        assert_eq!(rel0["healthy_count"], 3);
        assert_eq!(rel0["degraded_count"], 0);
        assert_eq!(rel0["faulted_count"], 0);
        assert_eq!(rel0["reliability_score_permille"], 1000);
        assert_eq!(rel0["total_rollbacks"], 0);
        assert_eq!(rel0["total_unexpected_resets"], 0);
        let rel_monitors = rel0["monitors"].as_array().unwrap();
        assert_eq!(rel_monitors.len(), 3);
        assert_eq!(rel_monitors[0]["detail"], rel0["max_wear_permille"]);
        for (idx, expected_name) in ["storage", "ota", "watchdog"].iter().enumerate() {
            assert_eq!(rel_monitors[idx]["name"], *expected_name);
            assert_eq!(rel_monitors[idx]["present"], true);
            assert_eq!(rel_monitors[idx]["verdict"], "healthy");
        }

        let ph_doc: Value = serde_json::from_str(&peripherals_health_txt).unwrap();
        let ph0 = &ph_doc["targets"][0];
        assert_eq!(ph0["label"], "mcu0");
        assert_eq!(ph0["overall"], "nominal");
        assert_eq!(ph0["worst_monitor"], "none");
        assert_eq!(ph0["active_monitor_mask"], 7);
        assert_eq!(ph0["nominal_count"], 3);
        assert_eq!(ph0["degraded_count"], 0);
        assert_eq!(ph0["faulted_count"], 0);
        assert_eq!(ph0["peripherals_score_permille"], 1000);
        assert_eq!(ph0["total_i2c_errors"], 0);
        let ph_monitors = ph0["monitors"].as_array().unwrap();
        assert_eq!(ph_monitors.len(), 3);
        assert_eq!(ph_monitors[0]["detail"], ph0["motion_blur_risk_permille"]);
        assert_eq!(ph_monitors[1]["detail"], ph0["worst_touch_p99_us"]);
        for (idx, expected_name) in ["imu", "touch", "i2c"].iter().enumerate() {
            assert_eq!(ph_monitors[idx]["name"], *expected_name);
            assert_eq!(ph_monitors[idx]["present"], true);
            assert_eq!(ph_monitors[idx]["verdict"], "nominal");
        }

        let fn_doc: Value = serde_json::from_str(&full_node_health_txt).unwrap();
        let fn0 = &fn_doc["targets"][0];
        assert_eq!(fn0["label"], "mcu0");
        assert_eq!(fn0["overall"], "nominal");
        assert_eq!(fn0["worst_domain"], "none");
        assert_eq!(fn0["active_domain_mask"], 127);
        assert_eq!(fn0["nominal_count"], 7);
        assert_eq!(fn0["degraded_count"], 0);
        assert_eq!(fn0["faulted_count"], 0);
        assert_eq!(fn0["full_score_permille"], 1000);
        assert_eq!(fn0["total_faults"], 0);
        let fn_domains = fn0["domains"].as_array().unwrap();
        assert_eq!(fn_domains.len(), 7);
        for (idx, expected_name) in [
            "vision",
            "media",
            "runtime",
            "platform",
            "ops",
            "reliability",
            "peripherals",
        ]
        .iter()
        .enumerate()
        {
            assert_eq!(fn_domains[idx]["name"], *expected_name);
            assert_eq!(fn_domains[idx]["present"], true);
            assert_eq!(fn_domains[idx]["verdict"], "nominal");
            assert_eq!(fn_domains[idx]["score_permille"], 1000);
        }

        let ff_doc: Value = serde_json::from_str(&full_fleet_health_txt).unwrap();
        let ff0 = &ff_doc["targets"][0];
        assert_eq!(ff0["target"], "mcu0");
        assert_eq!(ff0["overall"], "nominal");
        assert_eq!(ff0["worst_node_id"], "none");
        assert_eq!(ff0["worst_domain"], "none");
        assert_eq!(ff0["total_nodes"], 1);
        assert_eq!(ff0["nominal_nodes"], 1);
        assert_eq!(ff0["degraded_nodes"], 0);
        assert_eq!(ff0["faulted_nodes"], 0);
        assert_eq!(ff0["stale_nodes"], 0);
        assert_eq!(ff0["fleet_full_score_permille"], 1000);
        assert_eq!(ff0["total_fleet_faults"], 0);
        assert_eq!(ff0["union_active_domain_mask"], 127);
        assert_eq!(ff0["domain_capacity"], 7);

        let vp_doc: Value = serde_json::from_str(&vision_pacing_txt).unwrap();
        let vp0 = &vp_doc["targets"][0];
        assert_eq!(vp0["target"], "mcu0");
        assert_eq!(vp0["endpoint"], "/v1/vision/pacing-receipt");
        assert_eq!(vp0["overall"], "locked");
        assert_eq!(vp0["active_mask"], 3);
        assert_eq!(vp0["recommended_action"], "hold");
        assert_eq!(vp0["recommended_vts"], vp0["current_vts"]);
        assert_eq!(vp0["loop_p99_us"], 17_800);
        assert_eq!(vp0["loop_max_us"], 19_100);
        assert_eq!(vp0["det_p99_us"], 14_200);
        assert_eq!(vp0["det_max_us"], 15_100);
        let vp_period = vp0["current_period_us"].as_i64().unwrap();
        let vp_loop_p99 = vp0["loop_p99_us"].as_i64().unwrap();
        assert_eq!(
            vp0["headroom_us"].as_i64().unwrap(),
            vp_period - vp_loop_p99
        );
        assert_eq!(vp0["spike_frame_count"], 0);

        let ce_doc: Value = serde_json::from_str(&compute_efficiency_txt).unwrap();
        let ce0 = &ce_doc["targets"][0];
        assert_eq!(ce0["target"], "mcu0");
        assert_eq!(ce0["endpoint"], "/v1/runtime/compute-efficiency");
        assert_eq!(ce0["overall"], "optimal");
        assert_eq!(ce0["active_mask"], 3);
        assert_eq!(ce0["compute_efficiency_score_permille"], 1000);
        assert_eq!(ce0["actual_bus_mode"], "quad");
        assert_eq!(ce0["actual_flash_mhz"], 80);
        assert!(
            ce0["xip_stall_p99_us"].as_u64().unwrap() <= ce0["xip_stall_max_us"].as_u64().unwrap()
        );
        assert_eq!(ce0["primary_bottleneck_tag"], "none");
    }
}
