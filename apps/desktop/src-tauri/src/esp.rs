//! Board-agnostic Espressif USB-serial device management in the desktop core.
//!
//! Exposes `esp.*` calls through [`crate::call::call`]:
//! - `esp.ports` / `esp.health`: passive discovery and non-resetting host/port readiness checks
//!   strictly governed by [`UsbFilter`] (`0x303a` default + exact `ATLAS_ESP_ALLOW_USB`).
//! - `esp.probe` / `esp.flash` / `esp.recover`: ROM-loader operations executed asynchronously as
//!   `atlas-jobs` jobs (`KIND = "esp-op"`) under a quiet [`DeviceClaim`], pausing any active
//!   serial watch on that device before `espflash` opens the port and resuming it afterward.
//!   Manifest-backed flashes and recoveries verify `gaia.flash-manifest` v1 (SHA-256, CRC-32C,
//!   `esp-merged` header sanity, and optional `SHA256SUMS`) fail-closed before claiming or
//!   touching the port.
//! - `esp.watch.start` / `esp.watch.stop` / `esp.watch.tail`: DTR/RTS-safe read-only serial log
//!   watching published as whole-snapshot `esp-watch:<device>` topics, including live FPS and
//!   AVG/P50/P90/P99/MAX telemetry summary (strictly omitting `min`).

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use async_trait::async_trait;
use atlas_driver::DriverError;
use atlas_espressif::{
    BenchTableFormat, BoardInfo, CameraCalibrationPayload, CameraSettingsPatch, CaptureConfig,
    CaptureOpener, CaptureRecord, DEFAULT_BAUD, DEFAULT_BENCH_INTERVAL_MS, DEFAULT_BENCH_SAMPLES,
    DEFAULT_BENCH_TIMEOUT_MS, DEFAULT_DOCTOR_FRAMES, DEFAULT_DOCTOR_INTERVAL_MS,
    DEFAULT_DOCTOR_MAX_JITTER_PX, DEFAULT_DOCTOR_MAX_POSE_FLIPS, DEFAULT_DOCTOR_MAX_SKEW_PCT,
    DEFAULT_DOCTOR_TIMEOUT_MS, DEFAULT_HTTP_DISCOVER_TIMEOUT, DEFAULT_MAX_FPS_DROP_PCT,
    DEFAULT_MAX_JITTER_REGRESSION_PCT, DEFAULT_MAX_JITTER_REGRESSION_PX,
    DEFAULT_MAX_LATENCY_REGRESSION_PCT, DEFAULT_PING_INTERVAL, DEFAULT_PROBE_TIMEOUT,
    DEFAULT_RECORD_FRAMES, DEFAULT_RECORD_INTERVAL_MS, DEFAULT_RECORD_TIMEOUT_MS,
    DEFAULT_SNAPSHOT_TIMEOUT_MS, DEFAULT_UI_ALERTS_TIMEOUT_MS, DEFAULT_UI_CALIB_SESSION_TIMEOUT_MS,
    DEFAULT_UI_CAMERA_INTEGRITY_TIMEOUT_MS, DEFAULT_UI_COMPUTE_EFFICIENCY_TIMEOUT_MS,
    DEFAULT_UI_CORE_BALANCE_TIMEOUT_MS, DEFAULT_UI_DISPLAY_HEALTH_TIMEOUT_MS,
    DEFAULT_UI_DMA_CONTENTION_TIMEOUT_MS, DEFAULT_UI_EXPOSURE_TIMEOUT_MS,
    DEFAULT_UI_FLEET_BEACONS_TIMEOUT_MS, DEFAULT_UI_FLEET_EXECUTIVE_TIMEOUT_MS,
    DEFAULT_UI_FRAME_PACER_TIMEOUT_MS, DEFAULT_UI_FULL_FLEET_HEALTH_TIMEOUT_MS,
    DEFAULT_UI_FULL_NODE_HEALTH_TIMEOUT_MS, DEFAULT_UI_HEALTH_ROLLUP_TIMEOUT_MS,
    DEFAULT_UI_MAX_LATENCY_SLA_TIMEOUT_MS, DEFAULT_UI_MEDIA_RECEIPT_TIMEOUT_MS,
    DEFAULT_UI_MEMORY_HEADROOM_TIMEOUT_MS, DEFAULT_UI_NODE_EXECUTIVE_TIMEOUT_MS,
    DEFAULT_UI_OPS_HEALTH_TIMEOUT_MS, DEFAULT_UI_PERIPHERALS_HEALTH_TIMEOUT_MS,
    DEFAULT_UI_POWER_RAILS_TIMEOUT_MS, DEFAULT_UI_RELAY_LINK_TIMEOUT_MS,
    DEFAULT_UI_RELIABILITY_TIMEOUT_MS, DEFAULT_UI_SMOKE_TIMEOUT_MS, DEFAULT_UI_SOAK_DURATION_S,
    DEFAULT_UI_SOAK_INTERVAL_MS, DEFAULT_UI_SOAK_MAX_FAULTS, DEFAULT_UI_SOAK_TIMEOUT_MS,
    DEFAULT_UI_STAGE_PROFILER_TIMEOUT_MS, DEFAULT_UI_VISION_BUDGET_TIMEOUT_MS,
    DEFAULT_UI_VISION_COMPLIANCE_TIMEOUT_MS, DEFAULT_UI_VISION_PACING_TIMEOUT_MS,
    DEFAULT_UI_WATCH_TIMEOUT_MS, DEFAULT_UI_WORK_SCHEDULER_TIMEOUT_MS, DEVICE_BENCH_FORMAT,
    DEVICE_BENCH_VERSION, DEVICE_RECORD_FORMAT, DEVICE_RECORD_VERSION, DEVICE_SNAPSHOT_FORMAT,
    DEVICE_SNAPSHOT_VERSION, DEVICE_UI_DOCTOR_FORMAT, DEVICE_UI_DOCTOR_VERSION,
    DEVICE_UI_SMOKE_FORMAT, DEVICE_UI_SMOKE_VERSION, DEVICE_UI_WATCH_FORMAT,
    DEVICE_UI_WATCH_VERSION, DefaultCaptureOpener, DeviceBenchConfig, DeviceBenchSummary,
    DeviceCalibrationRead, DeviceCalibrationResult, DeviceControlResult, DeviceMetricsSnapshot,
    DeviceUiSmokeResult, DeviceWatchTick, DiagnosticsConfig, DiagnosticsReport,
    DiagnosticsSeverity, EspError, EspflashRunner, FlashOptions, FlashOutcome, FleetCaptureSummary,
    FleetFlashReport, FleetMatchStatus, FleetPlan, FleetReportBoard, LinkTransportKind,
    PROOF_LIST_FORMAT, PROOF_LIST_VERSION, PROOF_REPORT_HTML_FILE, PipelinePatch, PortSelector,
    PortSource, ProofArchiveConfig, ProofBundleConfig, ProofBundleListReport, ProofBundleSummary,
    ProofDiffConfig, ProofDiffFormat, RELEASE_PREFLIGHT_FORMAT, RELEASE_PREFLIGHT_VERSION,
    RELEASE_SEAL_VERIFY_FORMAT, RELEASE_SEAL_VERIFY_VERSION, RecordCaptureConfig,
    RecordedSequenceSummary, RecoverOutcome, ResetAfter, ResetBefore, SerialFault,
    SerialImageBinding, SerialPortInfo, SoakGateConfig, SoakGateReport, SoakTelemetrySummary,
    SubprocessRunner, SysfsPortSource, SystemNetInterfaceSource, TunnelConfig, TunnelHandle,
    TunnelStatus, TunnelTransport, UiBenchDiffConfig, UiCalibSessionAction, UiDoctorOptions,
    UiDoctorReport, UiGatesExportConfig, UiNetDiscoverConfig, UiNetDiscoverReport, UiSoakConfig,
    UsbFilter, analyze_capture_diagnostics, apply_device_control, archive_proof_bundle,
    build_bench_table, build_fleet_report, build_proof_bundle, capture_serial, check_fleet_health,
    compare_ui_doctor_paths, compare_ui_doctor_reports, default_fail_patterns, diff_proof_bundles,
    discover_ports, discover_ui_net_endpoints, evaluate_soak_gate, execute_fleet_flash,
    export_gaia_hardware_proof, export_ui_gates, extract_proof_archive, fetch_device_calibration,
    fetch_device_metrics, fetch_device_snapshot, fetch_fleet_ui_alerts,
    fetch_fleet_ui_camera_integrity, fetch_fleet_ui_compute_efficiency,
    fetch_fleet_ui_core_balance, fetch_fleet_ui_display_health, fetch_fleet_ui_dma_contention,
    fetch_fleet_ui_exposure, fetch_fleet_ui_fleet_beacons, fetch_fleet_ui_fleet_executive,
    fetch_fleet_ui_frame_pacer, fetch_fleet_ui_full_fleet_health, fetch_fleet_ui_full_node_health,
    fetch_fleet_ui_health_rollup, fetch_fleet_ui_max_latency_sla, fetch_fleet_ui_media_receipt,
    fetch_fleet_ui_memory_headroom, fetch_fleet_ui_node_executive, fetch_fleet_ui_ops_health,
    fetch_fleet_ui_peripherals_health, fetch_fleet_ui_power_rails, fetch_fleet_ui_relay_link,
    fetch_fleet_ui_reliability, fetch_fleet_ui_stage_profiler, fetch_fleet_ui_vision_budget,
    fetch_fleet_ui_vision_compliance, fetch_fleet_ui_vision_pacing, fetch_fleet_ui_work_scheduler,
    fetch_or_control_calib_session, flash_bin, fleet_capture, init_bindings_template,
    list_proof_bundles, load_bindings_file, plan_fleet_flash, poll_device_watch_tick,
    preflight_release_bundle, probe_board, probe_tunnel, put_device_calibration,
    record_device_sequence, recover_board, render_bench_table, render_fleet_doctor_table,
    render_fleet_report_markdown, render_proof_diff, render_release_preflight_table,
    render_release_seal_table, render_ui_alerts_table, render_ui_bench_diff_table,
    render_ui_calib_session_markdown, render_ui_camera_integrity_table,
    render_ui_compute_efficiency_markdown, render_ui_core_balance_table,
    render_ui_display_health_markdown, render_ui_dma_contention_table, render_ui_exposure_table,
    render_ui_fleet_beacons_table, render_ui_fleet_executive_markdown, render_ui_frame_pacer_table,
    render_ui_full_fleet_health_markdown, render_ui_full_node_health_markdown,
    render_ui_health_rollup_table, render_ui_max_latency_sla_table,
    render_ui_media_receipt_markdown, render_ui_memory_headroom_table,
    render_ui_node_executive_markdown, render_ui_ops_health_markdown,
    render_ui_peripherals_health_markdown, render_ui_power_rails_table, render_ui_relay_link_table,
    render_ui_reliability_markdown, render_ui_soak_table, render_ui_stage_profiler_table,
    render_ui_vision_budget_table, render_ui_vision_compliance_table,
    render_ui_vision_pacing_markdown, render_ui_work_scheduler_table, run_device_ui_smoke,
    run_fleet_ui_soak, run_ui_doctor, sample_device_bench, select_port, slug_for_device_url,
    start_tunnel, summarize_serial_faults, summarize_telemetry_lines,
    validate_direct_device_http_url, validate_unix_socket_path, verify_manifest,
    verify_proof_archive, verify_proof_bundle, verify_release_merkle_seal,
    write_device_snapshot_bundle, write_proof_bundle_report, write_recorded_sequence_bundle,
};
use atlas_jobs::{DeviceClaim, Event, JobKind, JobRecord, JobStatus};
use atlas_types::DeviceKey;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::Notify;

use crate::call::{CallError, CallResult, args};
use crate::core::{Core, now_ms};

/// Whole-snapshot topic describing Espressif operations and watch summaries.
pub const TOPIC: &str = "esp";
/// `atlas-jobs` job kind for Espressif probe, flash, and recover operations.
pub const KIND: &str = "esp-op";
/// Maximum buffered serial log lines per watched device.
const LOG_LINES: usize = 200;

/// Whole-snapshot topic for one watched Espressif device's live log tail and telemetry.
#[must_use]
pub fn watch_topic(device: &str) -> String {
    format!("esp-watch:{device}")
}

/// Injectable I/O seams for [`EspManager`].
pub struct EspBackend {
    pub ports: Arc<dyn PortSource>,
    pub runner: Arc<dyn EspflashRunner>,
    pub opener: Arc<dyn CaptureOpener>,
    pub filter: UsbFilter,
}

impl std::fmt::Debug for EspBackend {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EspBackend")
            .field("filter", &self.filter)
            .finish_non_exhaustive()
    }
}

#[derive(Debug)]
struct EmptyPorts;

impl PortSource for EmptyPorts {
    fn list_usb_serial_ports(&self) -> Result<Vec<SerialPortInfo>, EspError> {
        Ok(Vec::new())
    }
}

#[derive(Debug)]
struct DisabledRunner;

impl EspflashRunner for DisabledRunner {
    fn run(&self, _args: &[String]) -> Result<atlas_espressif::CommandOutput, EspError> {
        Err(EspError::Unsupported(
            "Espressif runner is disabled in this mode".into(),
        ))
    }
}

#[derive(Debug)]
struct DisabledOpener;

impl CaptureOpener for DisabledOpener {
    fn open(&self, _port: &SerialPortInfo, _baud: u32) -> Result<Box<dyn io::Read>, EspError> {
        Err(EspError::Unsupported(
            "Espressif serial watch is disabled in this mode".into(),
        ))
    }
}

impl EspBackend {
    /// Production backend using passive Linux sysfs discovery, system `espflash`, and DTR/RTS-safe
    /// read-only serial watching, strictly governed by `filter`.
    #[must_use]
    pub fn real(filter: UsbFilter) -> Self {
        Self {
            ports: Arc::new(SysfsPortSource::new()),
            runner: Arc::new(SubprocessRunner::new()),
            opener: Arc::new(DefaultCaptureOpener),
            filter,
        }
    }

    /// Inert backend used when no Espressif backend was configured (for example, default sim mode):
    /// touches nothing on the host computer.
    #[must_use]
    pub fn disabled() -> Self {
        Self {
            ports: Arc::new(EmptyPorts),
            runner: Arc::new(DisabledRunner),
            opener: Arc::new(DisabledOpener),
            filter: UsbFilter::espressif_only(),
        }
    }
}

#[derive(Clone, Debug)]
enum OpSpec {
    Probe {
        device: String,
        port: SerialPortInfo,
        chip: Option<String>,
        opts: FlashOptions,
    },
    Flash {
        device: String,
        port: SerialPortInfo,
        image_path: PathBuf,
        chip: String,
        offset: u32,
        opts: FlashOptions,
    },
    Recover {
        device: String,
        port: SerialPortInfo,
        image_path: PathBuf,
        chip: String,
        offset: u32,
        opts: FlashOptions,
    },
    FleetFlash {
        devices: Vec<String>,
        plan: FleetPlan,
        filter: UsbFilter,
        opts: FlashOptions,
    },
    FleetCapture {
        devices: Vec<String>,
        serials: Vec<String>,
        bindings: Vec<SerialImageBinding>,
        filter: UsbFilter,
        out_dir: PathBuf,
        config: CaptureConfig,
    },
}

impl OpSpec {
    fn devices(&self) -> Vec<String> {
        match self {
            Self::Probe { device, .. }
            | Self::Flash { device, .. }
            | Self::Recover { device, .. } => vec![device.clone()],
            Self::FleetFlash { devices, .. } | Self::FleetCapture { devices, .. } => {
                devices.clone()
            }
        }
    }

    fn kind_label(&self) -> &'static str {
        match self {
            Self::Probe { .. } => "probe",
            Self::Flash { .. } => "flash",
            Self::Recover { .. } => "recover",
            Self::FleetFlash { .. } => "fleet-flash",
            Self::FleetCapture { .. } => "fleet-capture",
        }
    }
}

/// Last known fleet-capture status, published inside topic [`TOPIC`].
#[derive(Clone, Debug, Serialize)]
pub struct EspCaptureStatus {
    pub op: String,
    pub job: u64,
    pub status: &'static str,
    pub devices: Vec<String>,
    pub out_dir: PathBuf,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<FleetCaptureSummary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub updated_ms: u64,
}

/// Last known fleet-flash status, published inside topic [`TOPIC`].
#[derive(Clone, Debug, Serialize)]
pub struct EspFleetStatus {
    pub op: String,
    pub job: u64,
    pub status: &'static str,
    pub devices: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub report: Option<FleetFlashReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub needs_manual_boot: bool,
    pub retryable: bool,
    pub updated_ms: u64,
}

/// Last known operation status for one Espressif device, published inside topic [`TOPIC`].
#[derive(Clone, Debug, Serialize)]
pub struct EspOpStatus {
    pub op: String,
    pub kind: &'static str,
    pub job: u64,
    pub status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub board: Option<BoardInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flash: Option<FlashOutcome>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recover: Option<RecoverOutcome>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub needs_manual_boot: bool,
    pub retryable: bool,
    pub updated_ms: u64,
}

#[derive(Clone, Debug, Serialize)]
struct EspWatchSummary {
    status: &'static str,
    paused_by_claim: bool,
    lines: usize,
    reconnects: u32,
    fault_count: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    latest_fault: Option<SerialFault>,
}

#[derive(Clone, Debug, Serialize)]
struct EspDeviceView {
    device: String,
    port: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    last_op: Option<EspOpStatus>,
    #[serde(skip_serializing_if = "Option::is_none")]
    watch: Option<EspWatchSummary>,
}

struct WatchSlot {
    device: String,
    port: PathBuf,
    selector: PortSelector,
    baud: u32,
    reattach: bool,
    status: &'static str,
    paused_by_claim: bool,
    stop: Arc<AtomicBool>,
    handle: Option<tokio::task::JoinHandle<()>>,
    lines: VecDeque<CaptureRecord>,
    reconnects: u32,
    error: Option<String>,
}

impl WatchSlot {
    fn snapshot(&self, limit: Option<usize>) -> Value {
        let total = self.lines.len();
        let skip = limit.map_or(0, |n| total.saturating_sub(n));
        let lines: Vec<&CaptureRecord> = self.lines.iter().skip(skip).collect();
        let telemetry: Option<SoakTelemetrySummary> =
            summarize_telemetry_lines(self.lines.iter().map(|r| r.line.as_str()));
        let faults = summarize_serial_faults(self.lines.iter().map(|r| r.line.as_str()));
        let (cfg, frame) = parse_cfg_and_frame(self.lines.iter());
        json!({
            "device": self.device,
            "port": self.port,
            "status": self.status,
            "paused_by_claim": self.paused_by_claim,
            "reconnects": self.reconnects,
            "lines": lines,
            "telemetry": telemetry,
            "cfg": cfg,
            "frame": frame,
            "fault_count": faults.count,
            "latest_fault": faults.latest,
            "error": self.error,
        })
    }

    fn summary(&self) -> EspWatchSummary {
        let faults = summarize_serial_faults(self.lines.iter().map(|r| r.line.as_str()));
        EspWatchSummary {
            status: self.status,
            paused_by_claim: self.paused_by_claim,
            lines: self.lines.len(),
            reconnects: self.reconnects,
            fault_count: faults.count,
            latest_fault: faults.latest,
        }
    }
}

/// Last exported & verified proof bundle status, published inside topic [`TOPIC`].
#[derive(Clone, Debug, Serialize)]
pub struct EspProofBundleStatus {
    pub out_dir: PathBuf,
    pub verified: bool,
    pub summary: ProofBundleSummary,
    pub updated_ms: u64,
}

/// Last non-intrusive `HMCU` v1 single-`PING` probe result, published inside topic [`TOPIC`].
#[derive(Clone, Debug, Serialize)]
pub struct EspUiProbeStatus {
    pub id: String,
    pub transport: TunnelTransport,
    pub responsive: bool,
    pub rtt_ms: Option<f64>,
    pub frames_ok: u64,
    pub crc_errors: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    pub updated_ms: u64,
}

/// Validated direct on-device LAN / USB-NCM / loopback HTTP Web UI target, published in [`TOPIC`].
#[derive(Clone, Debug, Serialize)]
pub struct EspDirectUiTarget {
    pub id: String,
    pub label: String,
    pub url: String,
    pub host: String,
    pub port: u16,
    pub added_ms: u64,
}

#[derive(Default)]
struct State {
    next_op: u64,
    next_tunnel: u64,
    pending: BTreeMap<String, OpSpec>,
    ops_by_device: BTreeMap<String, EspOpStatus>,
    last_fleet: Option<EspFleetStatus>,
    last_capture: Option<EspCaptureStatus>,
    last_soak_gate: Option<SoakGateReport>,
    last_proof_bundle: Option<EspProofBundleStatus>,
    last_diagnostics: Option<DiagnosticsReport>,
    capture_stop: Option<Arc<AtomicBool>>,
    ports_by_device: BTreeMap<String, String>,
    watches: BTreeMap<String, WatchSlot>,
    tunnels: BTreeMap<String, TunnelHandle>,
    ui_probes: BTreeMap<String, EspUiProbeStatus>,
    ui_targets: BTreeMap<String, EspDirectUiTarget>,
    ui_metrics: BTreeMap<String, DeviceMetricsSnapshot>,
    last_ui_net_discover: Option<UiNetDiscoverReport>,
    dirty_watches: BTreeSet<String>,
}

struct Shared {
    backend: EspBackend,
    state: Mutex<State>,
    dirty: Notify,
}

impl Shared {
    fn mark_dirty(&self, watch_device: Option<&str>) {
        if let Some(dev) = watch_device {
            lock(&self.state).dirty_watches.insert(dev.to_owned());
        }
        self.dirty.notify_one();
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|error| error.into_inner())
}

/// Espressif USB-serial device manager held by [`Core`].
#[derive(Clone)]
pub struct EspManager {
    shared: Arc<Shared>,
}

impl std::fmt::Debug for EspManager {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EspManager")
            .field("filter", &self.shared.backend.filter)
            .finish_non_exhaustive()
    }
}

impl EspManager {
    #[must_use]
    pub fn new(backend: EspBackend) -> Self {
        Self {
            shared: Arc::new(Shared {
                backend,
                state: Mutex::new(State::default()),
                dirty: Notify::new(),
            }),
        }
    }

    /// The `atlas-jobs` [`JobKind`] that runs Espressif probe/flash/recover jobs under a quiet
    /// [`DeviceClaim`].
    #[must_use]
    pub fn kind(&self) -> Arc<dyn JobKind> {
        Arc::new(EspOpKind(Arc::clone(&self.shared)))
    }

    fn overview(&self) -> Value {
        let state = lock(&self.shared.state);
        let mut keys: BTreeSet<&String> = BTreeSet::new();
        keys.extend(state.ops_by_device.keys());
        keys.extend(state.watches.keys());
        let devices: BTreeMap<String, EspDeviceView> = keys
            .into_iter()
            .map(|dev| {
                let port = state
                    .watches
                    .get(dev)
                    .map(|w| w.port.display().to_string())
                    .or_else(|| state.ports_by_device.get(dev).cloned())
                    .unwrap_or_default();
                let view = EspDeviceView {
                    device: dev.clone(),
                    port,
                    last_op: state.ops_by_device.get(dev).cloned(),
                    watch: state.watches.get(dev).map(WatchSlot::summary),
                };
                (dev.clone(), view)
            })
            .collect();
        let tunnels: Vec<TunnelStatus> = state.tunnels.values().map(TunnelHandle::status).collect();
        let ui_targets: Vec<EspDirectUiTarget> = state.ui_targets.values().cloned().collect();
        json!({
            "devices": devices,
            "fleet": state.last_fleet,
            "capture": state.last_capture,
            "soak_gate": state.last_soak_gate,
            "proof_bundle": state.last_proof_bundle,
            "diagnostics": state.last_diagnostics,
            "tunnels": tunnels,
            "ui_probes": state.ui_probes,
            "ui_targets": ui_targets,
            "ui_metrics": state.ui_metrics,
            "ui_net_discover": state.last_ui_net_discover,
        })
    }

    fn job_changed(&self, job: &JobRecord) {
        if job.kind != KIND {
            return;
        }
        let step_op = job.steps.first().map(String::as_str);
        let mut state = lock(&self.shared.state);
        let mut touched = false;
        if let Some(status_entry) = state
            .ops_by_device
            .values_mut()
            .find(|op| op.job == job.id.0 || step_op == Some(op.op.as_str()))
        {
            status_entry.job = job.id.0;
            apply_job_status(
                &job.status,
                &mut status_entry.status,
                &mut status_entry.error,
                &mut status_entry.updated_ms,
            );
            touched = true;
        }
        if let Some(fleet) = state
            .last_fleet
            .as_mut()
            .filter(|f| f.job == job.id.0 || step_op == Some(f.op.as_str()))
        {
            fleet.job = job.id.0;
            apply_job_status(
                &job.status,
                &mut fleet.status,
                &mut fleet.error,
                &mut fleet.updated_ms,
            );
            touched = true;
        }
        if let Some(capture) = state
            .last_capture
            .as_mut()
            .filter(|c| c.job == job.id.0 || step_op == Some(c.op.as_str()))
        {
            capture.job = job.id.0;
            apply_job_status(
                &job.status,
                &mut capture.status,
                &mut capture.error,
                &mut capture.updated_ms,
            );
            touched = true;
        }
        drop(state);
        if touched {
            self.shared.dirty.notify_one();
        }
    }

    /// Background publisher loop (spawned once by [`Core`]): keeps topic [`TOPIC`] and every
    /// `esp-watch:<device>` topic updated as whole snapshots.
    pub async fn follow(self, core: Core) {
        struct StopWatchesOnDrop(Arc<Shared>);
        impl Drop for StopWatchesOnDrop {
            fn drop(&mut self) {
                let mut state = lock(&self.0.state);
                for slot in state.watches.values() {
                    slot.stop.store(true, Ordering::Relaxed);
                }
                if let Some(stop) = &state.capture_stop {
                    stop.store(true, Ordering::Relaxed);
                }
                let drained: Vec<TunnelHandle> =
                    std::mem::take(&mut state.tunnels).into_values().collect();
                drop(state);
                drop(drained);
            }
        }
        let _guard = StopWatchesOnDrop(Arc::clone(&self.shared));
        core.publish(TOPIC, self.overview());
        let mut events = core.events().subscribe();
        let mut tunnel_tick = tokio::time::interval(Duration::from_secs(1));
        tunnel_tick.tick().await;
        let mut metrics_tick = tokio::time::interval(Duration::from_secs(2));
        metrics_tick.tick().await;
        let metrics_in_flight = Arc::new(AtomicBool::new(false));
        loop {
            tokio::select! {
                () = self.shared.dirty.notified() => {
                    self.publish_dirty(&core);
                }
                _ = tunnel_tick.tick() => {
                    if !lock(&self.shared.state).tunnels.is_empty() {
                        core.publish(TOPIC, self.overview());
                    }
                }
                _ = metrics_tick.tick() => {
                    let has_attached = {
                        let st = lock(&self.shared.state);
                        !st.tunnels.is_empty() || !st.ui_targets.is_empty()
                    };
                    if has_attached
                        && metrics_in_flight
                            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Relaxed)
                            .is_ok()
                    {
                        let shared_bg = Arc::clone(&self.shared);
                        let flag_bg = Arc::clone(&metrics_in_flight);
                        tokio::spawn(async move {
                            let _ = refresh_ui_fleet_metrics(
                                shared_bg,
                                Duration::from_millis(350),
                            )
                            .await;
                            flag_bg.store(false, Ordering::Release);
                        });
                    }
                }
                event = events.recv() => match event {
                    Ok(Event::Job { job }) if job.kind == KIND => {
                        self.job_changed(&job);
                        self.publish_dirty(&core);
                    }
                    Ok(_) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => return,
                }
            }
        }
    }

    fn publish_dirty(&self, core: &Core) {
        core.publish(TOPIC, self.overview());
        let dirty: Vec<(String, Value)> = {
            let mut state = lock(&self.shared.state);
            let names: Vec<String> = std::mem::take(&mut state.dirty_watches)
                .into_iter()
                .collect();
            names
                .into_iter()
                .filter_map(|dev| {
                    state
                        .watches
                        .get(&dev)
                        .map(|slot| (dev, slot.snapshot(None)))
                })
                .collect()
        };
        for (dev, snapshot) in dirty {
            core.publish(&watch_topic(&dev), snapshot);
        }
    }
}

fn apply_job_status(
    job_status: &JobStatus,
    status: &mut &'static str,
    error: &mut Option<String>,
    updated_ms: &mut u64,
) {
    match job_status {
        JobStatus::Queued => *status = "queued",
        JobStatus::Running => *status = "running",
        JobStatus::Retrying { error: msg, .. } => {
            *status = "retrying";
            if error.is_none() {
                *error = Some(msg.clone());
            }
        }
        JobStatus::Paused => *status = "paused",
        JobStatus::Done => *status = "done",
        JobStatus::Failed { reason } => {
            *status = "failed";
            if error.is_none() {
                *error = Some(reason.clone());
            }
        }
        JobStatus::Unknown { reason, .. } => {
            *status = "unknown";
            if error.is_none() {
                *error = Some(reason.clone());
            }
        }
        JobStatus::Cancelled => *status = "cancelled",
        JobStatus::Interrupted { .. } => *status = "interrupted",
    }
    *updated_ms = now_ms();
}

struct EspOpKind(Arc<Shared>);

#[async_trait]
impl JobKind for EspOpKind {
    fn name(&self) -> &str {
        KIND
    }

    fn resumable(&self) -> bool {
        false
    }

    fn needs_board_identity(&self) -> bool {
        true
    }

    async fn run_step(&self, _claim: &DeviceClaim, step: &str) -> Result<(), DriverError> {
        let spec = lock(&self.0.state)
            .pending
            .get(step)
            .cloned()
            .ok_or_else(|| {
                DriverError::Incompatible(format!("Espressif operation {step} is no longer queued"))
            })?;
        let devices = spec.devices();
        let is_fleet = matches!(spec, OpSpec::FleetFlash { .. });
        let is_capture = matches!(spec, OpSpec::FleetCapture { .. });

        // Pause every active serial watch across all claimed devices and stop any serial UI
        // tunnel bound to a claimed port so serial FDs are closed before espflash opens them.
        let mut paused_watches = Vec::new();
        for dev in &devices {
            if pause_watch_for_claim(&self.0, dev).await {
                paused_watches.push(dev.clone());
            }
        }
        let stopped_tunnels: Vec<TunnelHandle> = {
            let mut state = lock(&self.0.state);
            let claimed_ports: BTreeSet<String> = devices
                .iter()
                .filter_map(|d| state.ports_by_device.get(d).cloned())
                .collect();
            let to_remove: Vec<String> = state
                .tunnels
                .iter()
                .filter(|(id, h)| {
                    if devices.iter().any(|d| d == *id) {
                        return true;
                    }
                    matches!(
                        h.status().transport,
                        TunnelTransport::Serial { ref path, .. }
                            if claimed_ports.contains(&path.display().to_string())
                    )
                })
                .map(|(id, _)| id.clone())
                .collect();
            to_remove
                .into_iter()
                .filter_map(|id| state.tunnels.remove(&id))
                .collect()
        };
        if !stopped_tunnels.is_empty() {
            let _ = tokio::task::spawn_blocking(move || {
                for mut h in stopped_tunnels {
                    h.stop();
                }
            })
            .await;
            self.0.dirty.notify_one();
        }

        let capture_stop = Arc::new(AtomicBool::new(false));
        if is_capture {
            lock(&self.0.state).capture_stop = Some(Arc::clone(&capture_stop));
        }

        let shared = Arc::clone(&self.0);
        let run_spec = spec.clone();
        let stop_bg = Arc::clone(&capture_stop);
        let outcome =
            tokio::task::spawn_blocking(move || execute_op(&shared.backend, &run_spec, &stop_bg))
                .await
                .map_err(|err| DriverError::Other(format!("Espressif task panicked: {err}")));

        if is_capture {
            lock(&self.0.state).capture_stop = None;
        }

        // Resume any watches that were paused for this claim before returning so callers
        // observing `done` / `failed` never race a follow-up `esp.watch.stop`.
        for dev in &paused_watches {
            resume_watch_after_claim(&self.0, dev);
        }

        match outcome {
            Ok(Ok(OpResult::FleetFlash(report))) => {
                let any_failed = report.failed > 0;
                let any_manual = report.results.iter().any(|r| r.needs_manual_boot);
                let any_retryable = report.results.iter().any(|r| r.retryable);
                let err_summary = if any_failed {
                    Some(format!(
                        "fleet-flash failed on {}/{} board(s)",
                        report.failed, report.total
                    ))
                } else {
                    None
                };
                let mut state = lock(&self.0.state);
                state.pending.remove(step);
                if let Some(fleet) = state.last_fleet.as_mut() {
                    fleet.report = Some(report);
                    fleet.error = err_summary.clone();
                    fleet.needs_manual_boot = any_manual;
                    fleet.retryable = any_retryable;
                    fleet.updated_ms = now_ms();
                }
                drop(state);
                if let Some(msg) = err_summary {
                    Err(DriverError::Incompatible(msg))
                } else {
                    Ok(())
                }
            }
            Ok(Ok(OpResult::FleetCapture(summary))) => {
                let err_summary = if summary.ok {
                    None
                } else {
                    let failed = summary.boards.iter().filter(|b| !b.ok).count();
                    Some(format!(
                        "fleet-capture failed on {failed}/{} board(s)",
                        summary.boards.len()
                    ))
                };
                let mut state = lock(&self.0.state);
                state.pending.remove(step);
                if let Some(capture) = state.last_capture.as_mut() {
                    capture.summary = Some(summary);
                    capture.error = err_summary.clone();
                    capture.updated_ms = now_ms();
                }
                drop(state);
                if let Some(msg) = err_summary {
                    Err(DriverError::Incompatible(msg))
                } else {
                    Ok(())
                }
            }
            Ok(Ok(op_result)) => {
                let device_id = &devices[0];
                let mut state = lock(&self.0.state);
                state.pending.remove(step);
                if let Some(entry) = state.ops_by_device.get_mut(device_id) {
                    entry.error = None;
                    entry.needs_manual_boot = false;
                    entry.retryable = false;
                    entry.updated_ms = now_ms();
                    match op_result {
                        OpResult::Probe(info) => entry.board = Some(info),
                        OpResult::Flash(f) => entry.flash = Some(f),
                        OpResult::Recover(r) => entry.recover = Some(r),
                        OpResult::FleetFlash(_) | OpResult::FleetCapture(_) => {}
                    }
                }
                drop(state);
                // `job_changed` transitions `status` to `"done"` only after `atlas-jobs` releases
                // the DeviceClaim and emits `Event::Job`.
                Ok(())
            }
            Ok(Err(err)) => {
                let retryable = err.is_retryable();
                let needs_manual_boot = err.needs_manual_boot();
                let msg = err.to_string();
                let mut state = lock(&self.0.state);
                if !retryable {
                    state.pending.remove(step);
                }
                if is_fleet {
                    if let Some(fleet) = state.last_fleet.as_mut() {
                        fleet.error = Some(msg);
                        fleet.needs_manual_boot = needs_manual_boot;
                        fleet.retryable = retryable;
                        fleet.updated_ms = now_ms();
                    }
                } else if is_capture {
                    if let Some(capture) = state.last_capture.as_mut() {
                        capture.error = Some(msg);
                        capture.updated_ms = now_ms();
                    }
                } else if let Some(entry) = state.ops_by_device.get_mut(&devices[0]) {
                    entry.error = Some(msg);
                    entry.needs_manual_boot = needs_manual_boot;
                    entry.retryable = retryable;
                    entry.updated_ms = now_ms();
                }
                drop(state);
                Err(map_esp_error(err))
            }
            Err(drv_err) => {
                let mut state = lock(&self.0.state);
                state.pending.remove(step);
                if is_fleet {
                    if let Some(fleet) = state.last_fleet.as_mut() {
                        fleet.error = Some(drv_err.to_string());
                        fleet.updated_ms = now_ms();
                    }
                } else if is_capture {
                    if let Some(capture) = state.last_capture.as_mut() {
                        capture.error = Some(drv_err.to_string());
                        capture.updated_ms = now_ms();
                    }
                } else if let Some(entry) = state.ops_by_device.get_mut(&devices[0]) {
                    entry.error = Some(drv_err.to_string());
                    entry.updated_ms = now_ms();
                }
                drop(state);
                Err(drv_err)
            }
        }
    }
}

enum OpResult {
    Probe(BoardInfo),
    Flash(FlashOutcome),
    Recover(RecoverOutcome),
    FleetFlash(FleetFlashReport),
    FleetCapture(FleetCaptureSummary),
}

fn execute_op(
    backend: &EspBackend,
    spec: &OpSpec,
    stop: &AtomicBool,
) -> Result<OpResult, EspError> {
    match spec {
        OpSpec::Probe {
            port, chip, opts, ..
        } => {
            // Re-verify port against UsbFilter right before opening.
            let verified_port = select_port(
                backend.ports.as_ref(),
                &backend.filter,
                &PortSelector::Path(port.path.clone()),
            )?;
            let info = probe_board(
                backend.runner.as_ref(),
                &verified_port,
                chip.as_deref(),
                opts,
            )?;
            Ok(OpResult::Probe(info))
        }
        OpSpec::Flash {
            port,
            image_path,
            chip,
            offset,
            opts,
            ..
        } => {
            let verified_port = select_port(
                backend.ports.as_ref(),
                &backend.filter,
                &PortSelector::Path(port.path.clone()),
            )?;
            let outcome = flash_bin(
                backend.runner.as_ref(),
                &verified_port,
                image_path,
                chip,
                *offset,
                opts,
            )?;
            Ok(OpResult::Flash(outcome))
        }
        OpSpec::Recover {
            port,
            image_path,
            chip,
            offset,
            opts,
            ..
        } => {
            let verified_port = select_port(
                backend.ports.as_ref(),
                &backend.filter,
                &PortSelector::Path(port.path.clone()),
            )?;
            let outcome = recover_board(
                backend.runner.as_ref(),
                &verified_port,
                image_path,
                chip,
                *offset,
                opts,
            )?;
            Ok(OpResult::Recover(outcome))
        }
        OpSpec::FleetFlash {
            plan, filter, opts, ..
        } => {
            // Re-verify every planned port against the active UsbFilter before touching hardware.
            for entry in &plan.entries {
                if let Some(port) = &entry.port {
                    select_port(
                        backend.ports.as_ref(),
                        filter,
                        &PortSelector::Path(port.path.clone()),
                    )?;
                }
            }
            let report = execute_fleet_flash(backend.runner.as_ref(), plan, opts)?;
            Ok(OpResult::FleetFlash(report))
        }
        OpSpec::FleetCapture {
            serials,
            bindings,
            filter,
            out_dir,
            config,
            ..
        } => {
            let summary = fleet_capture(
                backend.ports.as_ref(),
                backend.opener.as_ref(),
                filter,
                serials,
                bindings,
                out_dir,
                config,
                stop,
            )?;
            Ok(OpResult::FleetCapture(summary))
        }
    }
}

fn map_esp_error(err: EspError) -> DriverError {
    if err.is_retryable() {
        DriverError::Unreachable(err.to_string())
    } else {
        DriverError::Incompatible(err.to_string())
    }
}

fn device_key_for_port(port: &SerialPortInfo) -> Result<DeviceKey, CallError> {
    DeviceKey::board(atlas_driver_espressif::FAMILY, port.stable_serial())
        .map_err(|err| CallError(format!("invalid Espressif device key: {err}")))
}

fn resolve_approved_port(
    backend: &EspBackend,
    device: Option<&str>,
    serial: Option<&str>,
    port: Option<&str>,
) -> Result<(DeviceKey, SerialPortInfo), CallError> {
    let device = device.map(str::trim).filter(|s| !s.is_empty());
    let serial = serial.map(str::trim).filter(|s| !s.is_empty());
    let port = port.map(str::trim).filter(|s| !s.is_empty());

    let approved = discover_ports(backend.ports.as_ref(), &backend.filter)
        .map_err(|err| CallError(err.to_string()))?;

    let chosen = if let Some(dev_str) = device {
        let wanted = DeviceKey::parse(dev_str)
            .ok_or_else(|| CallError(format!("invalid device key {dev_str:?}")))?;
        let found = approved
            .into_iter()
            .find(|p| device_key_for_port(p).ok().as_ref() == Some(&wanted))
            .ok_or_else(|| {
                CallError(format!(
                    "no approved Espressif USB-serial port matches device {dev_str:?}"
                ))
            })?;
        if let Some(p_str) = port
            && found.path != Path::new(p_str)
        {
            return Err(CallError(format!(
                "device {dev_str:?} is on {}, not {p_str:?}",
                found.path.display()
            )));
        }
        if let Some(s_str) = serial
            && found.serial.as_deref() != Some(s_str)
            && found.stable_serial() != s_str
        {
            return Err(CallError(format!(
                "device {dev_str:?} does not match serial {s_str:?}"
            )));
        }
        found
    } else if let Some(p_str) = port {
        let selector = PortSelector::Path(PathBuf::from(p_str));
        select_port(backend.ports.as_ref(), &backend.filter, &selector)
            .map_err(|err| CallError(err.to_string()))?
    } else if let Some(s_str) = serial {
        let selector = PortSelector::Serial(s_str.to_owned());
        select_port(backend.ports.as_ref(), &backend.filter, &selector)
            .map_err(|err| CallError(err.to_string()))?
    } else {
        select_port(backend.ports.as_ref(), &backend.filter, &PortSelector::Auto)
            .map_err(|err| CallError(err.to_string()))?
    };
    let key = device_key_for_port(&chosen)?;
    Ok((key, chosen))
}

struct WatchSink {
    shared: Arc<Shared>,
    device: String,
    buf: Vec<u8>,
}

impl WatchSink {
    fn new(shared: Arc<Shared>, device: String) -> Self {
        Self {
            shared,
            device,
            buf: Vec::new(),
        }
    }

    fn flush_line(&mut self, raw: &[u8]) {
        let text = std::str::from_utf8(raw).unwrap_or("").trim();
        if text.is_empty() {
            return;
        }
        let Ok(record) = serde_json::from_str::<CaptureRecord>(text) else {
            return;
        };
        let mut state = lock(&self.shared.state);
        if let Some(slot) = state.watches.get_mut(&self.device) {
            slot.lines.push_back(record);
            while slot.lines.len() > LOG_LINES {
                slot.lines.pop_front();
            }
            state.dirty_watches.insert(self.device.clone());
        }
        drop(state);
        self.shared.dirty.notify_one();
    }
}

impl Write for WatchSink {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.buf.extend_from_slice(data);
        while let Some(pos) = self.buf.iter().position(|&b| b == b'\n') {
            let line: Vec<u8> = self.buf.drain(..=pos).collect();
            self.flush_line(&line);
        }
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn spawn_watch_task(shared: &Arc<Shared>, device: &str) {
    let (selector, baud, reattach, stop) = {
        let mut state = lock(&shared.state);
        let Some(slot) = state.watches.get_mut(device) else {
            return;
        };
        let stop = Arc::new(AtomicBool::new(false));
        slot.stop = Arc::clone(&stop);
        slot.status = "watching";
        slot.paused_by_claim = false;
        slot.error = None;
        (slot.selector.clone(), slot.baud, slot.reattach, stop)
    };
    shared.mark_dirty(Some(device));

    let shared_bg = Arc::clone(shared);
    let dev_bg = device.to_owned();
    let handle = tokio::task::spawn_blocking(move || {
        let config = CaptureConfig {
            baud,
            reattach,
            poll_interval: Duration::from_millis(25),
            ..CaptureConfig::default()
        };
        let mut sink = WatchSink::new(Arc::clone(&shared_bg), dev_bg.clone());
        let res = capture_serial(
            shared_bg.backend.ports.as_ref(),
            shared_bg.backend.opener.as_ref(),
            &shared_bg.backend.filter,
            &selector,
            &config,
            &stop,
            &mut sink,
        );
        let mut state = lock(&shared_bg.state);
        if let Some(slot) = state.watches.get_mut(&dev_bg)
            && Arc::ptr_eq(&slot.stop, &stop)
        {
            match res {
                Ok(report) => {
                    slot.reconnects = slot.reconnects.saturating_add(report.reconnects);
                    if !slot.paused_by_claim && slot.status == "watching" {
                        slot.status = "stopped";
                    }
                }
                Err(err) => {
                    if !slot.paused_by_claim && !stop.load(Ordering::Relaxed) {
                        slot.status = "error";
                        slot.error = Some(err.to_string());
                    }
                }
            }
            state.dirty_watches.insert(dev_bg.clone());
        }
        drop(state);
        shared_bg.dirty.notify_one();
    });

    let mut state = lock(&shared.state);
    if let Some(slot) = state.watches.get_mut(device) {
        slot.handle = Some(handle);
    }
}

async fn pause_watch_for_claim(shared: &Arc<Shared>, device: &str) -> bool {
    let handle = {
        let mut state = lock(&shared.state);
        let Some(slot) = state.watches.get_mut(device) else {
            return false;
        };
        if slot.status != "watching" {
            return false;
        }
        slot.stop.store(true, Ordering::Relaxed);
        slot.status = "paused";
        slot.paused_by_claim = true;
        let handle = slot.handle.take();
        state.dirty_watches.insert(device.to_owned());
        handle
    };
    shared.dirty.notify_one();
    if let Some(handle) = handle {
        let _ = handle.await;
    }
    true
}

fn resume_watch_after_claim(shared: &Arc<Shared>, device: &str) {
    let should_resume = {
        let state = lock(&shared.state);
        state
            .watches
            .get(device)
            .is_some_and(|slot| slot.paused_by_claim && slot.status == "paused")
    };
    if should_resume {
        spawn_watch_task(shared, device);
    }
}

fn parse_reset_before(raw: Option<&str>) -> Result<ResetBefore, CallError> {
    match raw {
        None => Ok(ResetBefore::DefaultReset),
        Some(s) => ResetBefore::parse(s).map_err(|err| CallError(err.to_string())),
    }
}

fn parse_reset_after(raw: Option<&str>) -> Result<ResetAfter, CallError> {
    match raw {
        None => Ok(ResetAfter::HardReset),
        Some(s) => ResetAfter::parse(s).map_err(|err| CallError(err.to_string())),
    }
}

/// Dispatches `esp.*` calls from [`crate::call::call`].
pub async fn call(core: &Core, name: &str, arguments: Value) -> CallResult {
    match name {
        "esp.ports" => list_ports(core).await,
        "esp.health" => health(core).await,
        "esp.probe" => start_probe(core, arguments).await,
        "esp.flash" => start_flash_or_recover(core, arguments, false).await,
        "esp.recover" => start_flash_or_recover(core, arguments, true).await,
        "esp.flash_bin" => start_flash_bin(core, arguments).await,
        "esp.pick_firmware" => pick_firmware(core).await,
        "esp.firmware_profiles" => list_firmware_profiles(core).await,
        "esp.fleet_verify" => fleet_verify(core, arguments).await,
        "esp.fleet_flash" => start_fleet_flash(core, arguments).await,
        "esp.fleet_capture" => start_fleet_capture(core, arguments).await,
        "esp.soak_gate" => run_soak_gate(core, arguments).await,
        "esp.bench_table" => run_bench_table(arguments).await,
        "esp.bindings_init" => run_bindings_init(core, arguments).await,
        "esp.proof_bundle" => run_proof_bundle(core, arguments).await,
        "esp.proof_verify" => run_proof_verify(arguments).await,
        "esp.proof_diff" => run_proof_diff(arguments).await,
        "esp.proof_list" => run_proof_list(core, arguments).await,
        "esp.proof_export_gaia" => run_proof_export_gaia(core, arguments).await,
        "esp.proof_report" => run_proof_report(arguments).await,
        "esp.proof_archive" => run_proof_archive(core, arguments).await,
        "esp.proof_archive_verify" => run_proof_archive_verify(arguments).await,
        "esp.proof_extract" => run_proof_extract(arguments).await,
        "esp.diagnostics" => run_diagnostics(core, arguments).await,
        "esp.watch.start" => watch_start(core, arguments).await,
        "esp.watch.stop" => watch_stop(core, arguments).await,
        "esp.watch.tail" => watch_tail(core, arguments),
        "esp.command" => send_command(core, arguments).await,
        "esp.ui_tunnel_start" => ui_tunnel_start(core, arguments).await,
        "esp.ui_tunnel_stop" => ui_tunnel_stop(core, arguments).await,
        "esp.ui_tunnel_list" => ui_tunnel_list(core),
        "esp.ui_tunnel_probe" => ui_tunnel_probe(core, arguments).await,
        "esp.ui_tunnel_probe_all" => ui_tunnel_probe_all(core, arguments).await,
        "esp.ui_target_add" => ui_target_add(core, arguments),
        "esp.ui_target_remove" => ui_target_remove(core, arguments),
        "esp.ui_target_list" => ui_target_list(core),
        "esp.ui_net_discover" => ui_net_discover(core, arguments).await,
        "esp.ui_fleet_snapshot" => ui_fleet_snapshot(core, arguments).await,
        "esp.ui_fleet_report" => ui_fleet_report(core, arguments).await,
        "esp.ui_fleet_control" => ui_fleet_control(core, arguments).await,
        "esp.ui_fleet_calibration" => ui_fleet_calibration(core, arguments).await,
        "esp.ui_fleet_calibration_read" => ui_fleet_calibration_read(core, arguments).await,
        "esp.ui_fleet_bench" => ui_fleet_bench(core, arguments).await,
        "esp.ui_fleet_capture_snapshot" => ui_fleet_capture_snapshot(core, arguments).await,
        "esp.ui_fleet_smoke" => ui_fleet_smoke(core, arguments).await,
        "esp.ui_fleet_watch_tick" => ui_fleet_watch_tick(core, arguments).await,
        "esp.ui_fleet_record" => ui_fleet_record(core, arguments).await,
        "esp.ui_doctor" => ui_doctor(core, arguments).await,
        "esp.ui_export_gates" => ui_export_gates(core, arguments).await,
        "esp.ui_bench_diff" => ui_bench_diff(arguments).await,
        "esp.ui_soak" => ui_soak(core, arguments).await,
        "esp.ui_alerts" => ui_alerts(core, arguments).await,
        "esp.ui_calib_session" => ui_calib_session(core, arguments).await,
        "esp.ui_power_rails" => ui_power_rails(core, arguments).await,
        "esp.ui_stage_profiler" => ui_stage_profiler(core, arguments).await,
        "esp.ui_frame_pacer" => ui_frame_pacer(core, arguments).await,
        "esp.ui_memory_headroom" => ui_memory_headroom(core, arguments).await,
        "esp.ui_exposure" => ui_exposure(core, arguments).await,
        "esp.ui_max_latency_sla" => ui_max_latency_sla(core, arguments).await,
        "esp.ui_core_balance" => ui_core_balance(core, arguments).await,
        "esp.ui_health_rollup" => ui_health_rollup(core, arguments).await,
        "esp.ui_dma_contention" => ui_dma_contention(core, arguments).await,
        "esp.ui_work_scheduler" => ui_work_scheduler(core, arguments).await,
        "esp.ui_fleet_beacons" => ui_fleet_beacons(core, arguments).await,
        "esp.ui_vision_compliance" => ui_vision_compliance(core, arguments).await,
        "esp.ui_vision_budget" => ui_vision_budget(core, arguments).await,
        "esp.ui_camera_integrity" => ui_camera_integrity(core, arguments).await,
        "esp.ui_relay_link" => ui_relay_link(core, arguments).await,
        "esp.ui_display_health" => ui_display_health(core, arguments).await,
        "esp.ui_media_receipt" => ui_media_receipt(core, arguments).await,
        "esp.ui_node_executive" => ui_node_executive(core, arguments).await,
        "esp.ui_fleet_executive" => ui_fleet_executive(core, arguments).await,
        "esp.ui_ops_health" => ui_ops_health(core, arguments).await,
        "esp.ui_reliability" => ui_reliability(core, arguments).await,
        "esp.ui_peripherals_health" => ui_peripherals_health(core, arguments).await,
        "esp.ui_full_node_health" => ui_full_node_health(core, arguments).await,
        "esp.ui_full_fleet_health" => ui_full_fleet_health(core, arguments).await,
        "esp.ui_vision_pacing" => ui_vision_pacing(core, arguments).await,
        "esp.ui_compute_efficiency" => ui_compute_efficiency(core, arguments).await,
        "esp.release_verify_bundle" => run_release_verify_bundle(arguments).await,
        "esp.release_preflight" => run_release_preflight(arguments).await,
        _ => Err(CallError(format!("no call named `{name}` in this build"))),
    }
}

async fn list_ports(core: &Core) -> CallResult {
    let shared = Arc::clone(&core.esp().shared);
    let ports = tokio::task::spawn_blocking(move || {
        discover_ports(shared.backend.ports.as_ref(), &shared.backend.filter)
    })
    .await
    .map_err(|err| CallError(err.to_string()))?
    .map_err(|err| CallError(err.to_string()))?;
    Ok(json!({ "ports": ports }))
}

async fn health(core: &Core) -> CallResult {
    let shared = Arc::clone(&core.esp().shared);
    let report = tokio::task::spawn_blocking(move || {
        check_fleet_health(
            shared.backend.ports.as_ref(),
            shared.backend.runner.as_ref(),
            &shared.backend.filter,
            &[],
        )
    })
    .await
    .map_err(|err| CallError(err.to_string()))?
    .map_err(|err| CallError(err.to_string()))?;
    serde_json::to_value(report).map_err(|err| CallError(err.to_string()))
}

#[derive(Deserialize)]
struct ProbeArgs {
    #[serde(default)]
    device: Option<String>,
    #[serde(default)]
    serial: Option<String>,
    #[serde(default)]
    port: Option<String>,
    #[serde(default)]
    chip: Option<String>,
    #[serde(default)]
    baud: Option<u32>,
    #[serde(default)]
    before: Option<String>,
    #[serde(default)]
    after: Option<String>,
}

async fn start_probe(core: &Core, arguments: Value) -> CallResult {
    let req: ProbeArgs = args("esp.probe", arguments)?;
    let opts = FlashOptions {
        baud: req.baud,
        before: parse_reset_before(req.before.as_deref())?,
        after: parse_reset_after(req.after.as_deref())?,
    };
    let shared = Arc::clone(&core.esp().shared);
    let (key, port) = tokio::task::spawn_blocking(move || {
        resolve_approved_port(
            &shared.backend,
            req.device.as_deref(),
            req.serial.as_deref(),
            req.port.as_deref(),
        )
    })
    .await
    .map_err(|err| CallError(err.to_string()))??;

    let device_id = key.to_string();
    let spec = OpSpec::Probe {
        device: device_id.clone(),
        port: port.clone(),
        chip: req.chip,
        opts,
    };
    submit_esp_op(core, key, port, spec, None).await
}

#[derive(Deserialize)]
struct FlashArgs {
    #[serde(default)]
    device: Option<String>,
    #[serde(default)]
    serial: Option<String>,
    #[serde(default)]
    port: Option<String>,
    manifest: PathBuf,
    #[serde(default)]
    image: Option<String>,
    #[serde(default)]
    require_sha256sums: bool,
    #[serde(default)]
    baud: Option<u32>,
    #[serde(default)]
    before: Option<String>,
    #[serde(default)]
    after: Option<String>,
}

async fn start_flash_or_recover(core: &Core, arguments: Value, recover: bool) -> CallResult {
    let call_name = if recover { "esp.recover" } else { "esp.flash" };
    let req: FlashArgs = args(call_name, arguments)?;
    let before = parse_reset_before(req.before.as_deref())?;
    let after = parse_reset_after(req.after.as_deref())?;

    // Verify manifest + SHA-256 + CRC-32C + esp-merged header sanity (+ optional SHA256SUMS)
    // AND resolve the approved port strictly via UsbFilter BEFORE claiming or touching the board.
    let shared = Arc::clone(&core.esp().shared);
    let (key, port, verified, chip) = tokio::task::spawn_blocking(move || {
        let verified_manifest = verify_manifest(&req.manifest, req.require_sha256sums)
            .map_err(|err| CallError(err.to_string()))?;
        let verified = match req.image.as_deref() {
            Some(wanted) => verified_manifest
                .images
                .into_iter()
                .find(|img| img.name == wanted)
                .ok_or_else(|| {
                    CallError(format!(
                        "manifest {} has no image named {wanted:?}",
                        req.manifest.display()
                    ))
                })?,
            None => match verified_manifest.images.as_slice() {
                [_] => verified_manifest.images.into_iter().next().unwrap(),
                [] => return Err(CallError("manifest contains no images".into())),
                many => {
                    let names: Vec<&str> = many.iter().map(|i| i.name.as_str()).collect();
                    return Err(CallError(format!(
                        "manifest has multiple images ({}); pass `image`",
                        names.join(", ")
                    )));
                }
            },
        };
        let chip = verified.chip.clone().ok_or_else(|| {
            CallError(format!(
                "manifest image {:?} does not specify a target chip",
                verified.name
            ))
        })?;
        let (key, port) = resolve_approved_port(
            &shared.backend,
            req.device.as_deref(),
            req.serial.as_deref(),
            req.port.as_deref(),
        )?;
        Ok::<_, CallError>((key, port, verified, chip))
    })
    .await
    .map_err(|err| CallError(err.to_string()))??;

    let opts = FlashOptions {
        baud: req.baud.or(verified.baud),
        before,
        after,
    };
    let device_id = key.to_string();
    let verified_json = json!({
        "image": verified.name,
        "chip": chip,
        "offset": verified.flash_offset_hex,
        "format": verified.image_format,
        "size_bytes": verified.size_bytes,
        "sha256": verified.sha256,
        "crc32c": verified.crc32c,
    });
    let spec = if recover {
        OpSpec::Recover {
            device: device_id,
            port: port.clone(),
            image_path: verified.path,
            chip,
            offset: verified.flash_offset,
            opts,
        }
    } else {
        OpSpec::Flash {
            device: device_id,
            port: port.clone(),
            image_path: verified.path,
            chip,
            offset: verified.flash_offset,
            opts,
        }
    };
    submit_esp_op(core, key, port, spec, Some(verified_json)).await
}

#[derive(Deserialize)]
struct FlashBinArgs {
    #[serde(default)]
    device: Option<String>,
    #[serde(default)]
    serial: Option<String>,
    #[serde(default)]
    port: Option<String>,
    path: PathBuf,
    #[serde(default)]
    chip: Option<String>,
    #[serde(default)]
    offset: Option<u32>,
    #[serde(default)]
    recover: bool,
    #[serde(default)]
    baud: Option<u32>,
    #[serde(default)]
    before: Option<String>,
    #[serde(default)]
    after: Option<String>,
}

async fn pick_firmware(core: &Core) -> CallResult {
    let picker = core
        .boards()
        .picker()
        .ok_or_else(|| CallError("this build has no file picker for MCU firmware".into()))?;
    let chosen = tokio::task::spawn_blocking(move || {
        picker.pick(
            "Choose MCU firmware (.bin or flash-manifest.json)",
            &["bin", "json"],
        )
    })
    .await
    .map_err(|err| CallError(err.to_string()))?;
    match chosen {
        Some(path) => {
            let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let kind = if path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("json"))
            {
                "manifest"
            } else {
                "bin"
            };
            Ok(json!({
                "path": path.display().to_string(),
                "name": name,
                "size": size,
                "kind": kind,
            }))
        }
        None => Ok(Value::Null),
    }
}

async fn list_firmware_profiles(core: &Core) -> CallResult {
    let data_dir = core.dirs().map(|d| d.data.join("mcu-firmware"));
    let profiles = tokio::task::spawn_blocking(move || {
        let mut out = Vec::new();
        let mut roots: Vec<PathBuf> = Vec::new();
        if let Some(env_dir) = std::env::var_os("ATLAS_MCU_FIRMWARE_DIR").map(PathBuf::from) {
            roots.push(env_dir);
        }
        if let Some(d) = data_dir {
            roots.push(d);
        }
        if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
            roots.push(home.join(".local/share/atlas/mcu-firmware"));
            roots.push(home.join("Downloads"));
        }
        for root in roots {
            let Ok(entries) = std::fs::read_dir(&root) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_file() {
                    continue;
                }
                let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
                    continue;
                };
                let fname = entry.file_name().to_string_lossy().into_owned();
                let lower = fname.to_ascii_lowercase();
                let is_manifest = ext.eq_ignore_ascii_case("json") && lower.contains("manifest");
                let is_bin = ext.eq_ignore_ascii_case("bin")
                    && (root.ends_with("mcu-firmware")
                        || lower.contains("esp")
                        || lower.contains("mcu")
                        || lower.contains("merged")
                        || lower.contains("firmware"));
                if !is_manifest && !is_bin {
                    continue;
                }
                let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
                let chip_hint = [
                    "esp32p4", "esp32s3", "esp32c6", "esp32c5", "esp32c3", "esp32",
                ]
                .iter()
                .find(|c| lower.contains(*c))
                .copied();
                out.push(json!({
                    "name": fname,
                    "path": path.display().to_string(),
                    "kind": if is_manifest { "manifest" } else { "bin" },
                    "chip": chip_hint,
                    "size": size,
                    "source": root.display().to_string(),
                }));
            }
        }
        out.sort_by(|a, b| {
            a["name"]
                .as_str()
                .unwrap_or("")
                .cmp(b["name"].as_str().unwrap_or(""))
        });
        out.truncate(32);
        out
    })
    .await
    .map_err(|err| CallError(err.to_string()))?;
    Ok(json!({ "profiles": profiles }))
}

async fn start_flash_bin(core: &Core, arguments: Value) -> CallResult {
    let req: FlashBinArgs = args("esp.flash_bin", arguments)?;
    if !req.path.is_file() {
        return Err(CallError(format!(
            "firmware file {} does not exist",
            req.path.display()
        )));
    }
    let before = parse_reset_before(req.before.as_deref())?;
    let after = parse_reset_after(req.after.as_deref())?;
    let shared = Arc::clone(&core.esp().shared);
    let (key, port) = tokio::task::spawn_blocking(move || {
        resolve_approved_port(
            &shared.backend,
            req.device.as_deref(),
            req.serial.as_deref(),
            req.port.as_deref(),
        )
    })
    .await
    .map_err(|err| CallError(err.to_string()))??;

    let device_id = key.to_string();
    let inferred_chip = req
        .chip
        .filter(|c| !c.trim().is_empty())
        .or_else(|| {
            let lower = req.path.to_string_lossy().to_ascii_lowercase();
            [
                "esp32p4", "esp32s3", "esp32c6", "esp32c5", "esp32c3", "esp32",
            ]
            .iter()
            .find(|c| lower.contains(*c))
            .map(|s| (*s).to_owned())
        })
        .unwrap_or_else(|| "esp32s3".to_owned());

    let offset = req.offset.unwrap_or(0x0);
    let opts = FlashOptions {
        baud: req.baud,
        before,
        after,
    };
    let size_bytes = std::fs::metadata(&req.path).map(|m| m.len()).unwrap_or(0);
    let verified_json = json!({
        "image": req.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        "chip": inferred_chip,
        "offset": format!("0x{offset:x}"),
        "format": "raw-bin",
        "size_bytes": size_bytes,
    });
    let spec = if req.recover {
        OpSpec::Recover {
            device: device_id,
            port: port.clone(),
            image_path: req.path,
            chip: inferred_chip,
            offset,
            opts,
        }
    } else {
        OpSpec::Flash {
            device: device_id,
            port: port.clone(),
            image_path: req.path,
            chip: inferred_chip,
            offset,
            opts,
        }
    };
    submit_esp_op(core, key, port, spec, Some(verified_json)).await
}

async fn submit_esp_op(
    core: &Core,
    key: DeviceKey,
    port: SerialPortInfo,
    spec: OpSpec,
    verified: Option<Value>,
) -> CallResult {
    let shared = &core.esp().shared;
    let device_id = key.to_string();
    let port_str = port.path.display().to_string();
    let kind_label = spec.kind_label();

    let (op_id, previous) = {
        let mut state = lock(&shared.state);
        state.next_op += 1;
        let op_id = format!("op:{}", state.next_op);
        state.pending.insert(op_id.clone(), spec);
        state
            .ports_by_device
            .insert(device_id.clone(), port_str.clone());
        // Pre-insert BEFORE `jobs().submit()` so a fast `run_step` / `Event::Job` can never race
        // with initialization or have its recorded payload overwritten.
        let prev = state.ops_by_device.insert(
            device_id.clone(),
            EspOpStatus {
                op: op_id.clone(),
                kind: kind_label,
                job: 0,
                status: "queued",
                board: None,
                flash: None,
                recover: None,
                error: None,
                needs_manual_boot: false,
                retryable: false,
                updated_ms: now_ms(),
            },
        );
        (op_id, prev)
    };

    let claim = DeviceClaim::writes([key]).quiet().at(port_str.clone());
    match core.jobs().submit(KIND, claim, vec![op_id.clone()]).await {
        Ok(job_id) => {
            let current = core
                .jobs()
                .list()
                .into_iter()
                .find(|record| record.id == job_id);
            {
                let mut state = lock(&shared.state);
                if let Some(entry) = state
                    .ops_by_device
                    .get_mut(&device_id)
                    .filter(|e| e.op == op_id)
                {
                    entry.job = job_id.0;
                    if let Some(record) = &current {
                        apply_job_status(
                            &record.status,
                            &mut entry.status,
                            &mut entry.error,
                            &mut entry.updated_ms,
                        );
                    }
                }
            }
            shared.mark_dirty(None);
            core.log().breadcrumb(&format!(
                "esp {kind_label} queued for {device_id} on {port_str} (job {})",
                job_id.0
            ));
            let mut resp = json!({
                "job": job_id.0,
                "op": op_id,
                "kind": kind_label,
                "device": device_id,
                "port": port_str,
            });
            if let Some(v) = verified {
                resp["verified"] = v;
            }
            Ok(resp)
        }
        Err(err) => {
            let mut state = lock(&shared.state);
            state.pending.remove(&op_id);
            if state
                .ops_by_device
                .get(&device_id)
                .is_some_and(|e| e.op == op_id)
            {
                match previous {
                    Some(prev) => {
                        state.ops_by_device.insert(device_id, prev);
                    }
                    None => {
                        state.ops_by_device.remove(&device_id);
                    }
                }
            }
            Err(CallError(err.to_string()))
        }
    }
}

#[derive(Deserialize)]
struct WatchStartArgs {
    #[serde(default)]
    device: Option<String>,
    #[serde(default)]
    serial: Option<String>,
    #[serde(default)]
    port: Option<String>,
    #[serde(default)]
    baud: Option<u32>,
    #[serde(default = "default_true")]
    reattach: bool,
}

const fn default_true() -> bool {
    true
}

async fn watch_start(core: &Core, arguments: Value) -> CallResult {
    let req: WatchStartArgs = args("esp.watch.start", arguments)?;
    let shared = Arc::clone(&core.esp().shared);
    let (key, port) = tokio::task::spawn_blocking(move || {
        resolve_approved_port(
            &shared.backend,
            req.device.as_deref(),
            req.serial.as_deref(),
            req.port.as_deref(),
        )
    })
    .await
    .map_err(|err| CallError(err.to_string()))??;

    let device_id = key.to_string();
    let port_str = port.path.display().to_string();
    let selector = port
        .serial
        .as_deref()
        .map(|s| PortSelector::Serial(s.to_owned()))
        .unwrap_or_else(|| PortSelector::Path(port.path.clone()));
    let baud = req.baud.unwrap_or(DEFAULT_BAUD);

    // Stop any previous watch task on this device cleanly before starting a fresh one.
    let prev_handle = {
        let mut state = lock(&core.esp().shared.state);
        state
            .ports_by_device
            .insert(device_id.clone(), port_str.clone());
        let prev = state.watches.get_mut(&device_id).and_then(|slot| {
            slot.stop.store(true, Ordering::Relaxed);
            slot.handle.take()
        });
        state.watches.insert(
            device_id.clone(),
            WatchSlot {
                device: device_id.clone(),
                port: port.path.clone(),
                selector,
                baud,
                reattach: req.reattach,
                status: "watching",
                paused_by_claim: false,
                stop: Arc::new(AtomicBool::new(false)),
                handle: None,
                lines: VecDeque::new(),
                reconnects: 0,
                error: None,
            },
        );
        prev
    };
    if let Some(handle) = prev_handle {
        let _ = handle.await;
    }

    spawn_watch_task(&core.esp().shared, &device_id);
    core.log()
        .breadcrumb(&format!("esp watch started for {device_id} on {port_str}"));

    Ok(json!({
        "device": device_id,
        "port": port_str,
        "topic": watch_topic(&device_id),
        "status": "watching",
    }))
}

#[derive(Deserialize)]
struct WatchDeviceArgs {
    device: String,
    #[serde(default)]
    limit: Option<usize>,
}

async fn watch_stop(core: &Core, arguments: Value) -> CallResult {
    let req: WatchDeviceArgs = args("esp.watch.stop", arguments)?;
    let (stopped, handle) = {
        let mut state = lock(&core.esp().shared.state);
        let Some(slot) = state.watches.get_mut(&req.device) else {
            return Ok(json!({ "device": req.device, "stopped": false }));
        };
        slot.stop.store(true, Ordering::Relaxed);
        slot.paused_by_claim = false;
        slot.status = "stopped";
        let handle = slot.handle.take();
        state.dirty_watches.insert(req.device.clone());
        (true, handle)
    };
    core.esp().shared.dirty.notify_one();
    if let Some(handle) = handle {
        let _ = handle.await;
    }
    Ok(json!({ "device": req.device, "stopped": stopped }))
}

/// Parses latest `[CFG]` JSON object or `key=value` entries and `[FRAME]` metadata/data from watched serial lines.
fn parse_cfg_and_frame<'a>(
    lines: impl Iterator<Item = &'a CaptureRecord>,
) -> (Option<BTreeMap<String, String>>, Option<Value>) {
    let mut cfg: BTreeMap<String, String> = BTreeMap::new();
    let mut frame: Option<Value> = None;
    for rec in lines {
        let trimmed = rec.line.trim();
        if let Some(rest) = trimmed
            .strip_prefix("[CFG]")
            .or_else(|| trimmed.find("[CFG]").map(|i| &trimmed[i + "[CFG]".len()..]))
        {
            let body = rest.trim();
            if body.starts_with('{')
                && let Ok(Value::Object(obj)) = serde_json::from_str::<Value>(body)
            {
                for (k, v) in obj {
                    let flat = match v {
                        Value::String(s) => s,
                        Value::Number(n) => n.to_string(),
                        Value::Bool(b) => b.to_string(),
                        Value::Array(arr) => arr
                            .iter()
                            .map(|el| match el {
                                Value::String(s) => s.clone(),
                                Value::Number(n) => n.to_string(),
                                Value::Bool(b) => b.to_string(),
                                other => other.to_string(),
                            })
                            .collect::<Vec<_>>()
                            .join(","),
                        Value::Null => continue,
                        other => other.to_string(),
                    };
                    if !k.is_empty() && !flat.is_empty() {
                        cfg.insert(k, flat);
                    }
                }
            } else {
                for tok in body.split_whitespace() {
                    if let Some((k, v)) = tok.split_once('=') {
                        let key = k.trim();
                        let val = v.trim().trim_matches(|c: char| matches!(c, ',' | ';'));
                        if !key.is_empty() && !val.is_empty() {
                            cfg.insert(key.to_owned(), val.to_owned());
                        }
                    }
                }
            }
        } else if let Some(rest) = trimmed.strip_prefix("[FRAME]").or_else(|| {
            trimmed
                .find("[FRAME]")
                .map(|i| &trimmed[i + "[FRAME]".len()..])
        }) {
            let mut map = serde_json::Map::new();
            map.insert("seq".into(), json!(rec.seq));
            map.insert("ts_ms".into(), json!(rec.ts_ms));
            map.insert("raw".into(), json!(trimmed));
            for tok in rest.split_whitespace() {
                if let Some((k, v)) = tok.split_once('=') {
                    let key = k.trim().to_ascii_lowercase();
                    let val = v.trim().trim_matches(|c: char| matches!(c, ',' | ';'));
                    if key.is_empty() || val.is_empty() {
                        continue;
                    }
                    if let Ok(n) = val.parse::<f64>()
                        && n.is_finite()
                        && !matches!(key.as_str(), "data" | "jpeg" | "b64" | "base64")
                    {
                        map.insert(key, json!(n));
                    } else {
                        map.insert(key, json!(val));
                    }
                }
            }
            frame = Some(Value::Object(map));
        }
    }
    let cfg_out = if cfg.is_empty() { None } else { Some(cfg) };
    (cfg_out, frame)
}

#[derive(Deserialize)]
struct CommandArgs {
    #[serde(default)]
    device: Option<String>,
    #[serde(default)]
    port: Option<String>,
    #[serde(default)]
    serial: Option<String>,
    command: String,
}

async fn send_command(core: &Core, arguments: Value) -> CallResult {
    let req: CommandArgs = args("esp.command", arguments)?;
    let cmd = req.command.trim().to_owned();
    if cmd.is_empty() {
        return Err(CallError("esp.command: command must not be empty".into()));
    }
    if cmd.contains('\n') || cmd.contains('\r') {
        return Err(CallError(
            "esp.command: send one single-line command at a time".into(),
        ));
    }
    let shared = Arc::clone(&core.esp().shared);
    let (key, port) = tokio::task::spawn_blocking(move || {
        resolve_approved_port(
            &shared.backend,
            req.device.as_deref(),
            req.serial.as_deref(),
            req.port.as_deref(),
        )
    })
    .await
    .map_err(|e| CallError(e.to_string()))??;

    let device_id = key.to_string();
    let port_path = port.path.clone();
    let port_str = port_path.display().to_string();
    let line = format!("{cmd}\n");

    tokio::task::spawn_blocking(move || -> Result<(), String> {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .open(&port_path)
            .map_err(|e| {
                format!(
                    "could not open {} for command write: {e}",
                    port_path.display()
                )
            })?;
        f.write_all(line.as_bytes())
            .and_then(|()| f.flush())
            .map_err(|e| format!("failed to write command to {}: {e}", port_path.display()))
    })
    .await
    .map_err(|e| CallError(e.to_string()))?
    .map_err(CallError)?;

    core.log()
        .breadcrumb(&format!("esp.command `{cmd}` -> {device_id} ({port_str})"));
    Ok(json!({
        "ok": true,
        "device": device_id,
        "port": port_str,
        "command": cmd,
    }))
}

fn watch_tail(core: &Core, arguments: Value) -> CallResult {
    let req: WatchDeviceArgs = args("esp.watch.tail", arguments)?;
    let state = lock(&core.esp().shared.state);
    let slot = state.watches.get(&req.device).ok_or_else(|| {
        CallError(format!(
            "no Espressif serial watch is active for {}",
            req.device
        ))
    })?;
    Ok(slot.snapshot(req.limit))
}

#[derive(Deserialize)]
struct FleetArgs {
    manifest: PathBuf,
    #[serde(default)]
    bindings_file: Option<PathBuf>,
    #[serde(default)]
    bindings: Vec<String>,
    #[serde(default)]
    require_sha256sums: bool,
    #[serde(default)]
    baud: Option<u32>,
    #[serde(default)]
    before: Option<String>,
    #[serde(default)]
    after: Option<String>,
}

fn build_fleet_plan(
    backend: &EspBackend,
    req: &FleetArgs,
    opts: &FlashOptions,
) -> Result<(atlas_espressif::VerifiedManifest, FleetPlan, UsbFilter), CallError> {
    let mut filter = backend.filter.clone();
    let mut bindings = Vec::new();
    if let Some(path) = &req.bindings_file {
        let loaded = load_bindings_file(path).map_err(|err| CallError(err.to_string()))?;
        for entry in loaded.allow_usb {
            filter.allow_exact(entry);
        }
        bindings.extend(loaded.bindings);
    }
    for spec in &req.bindings {
        let parsed = SerialImageBinding::parse(spec).map_err(|err| CallError(err.to_string()))?;
        bindings.push(parsed);
    }
    let verified = verify_manifest(&req.manifest, req.require_sha256sums)
        .map_err(|err| CallError(err.to_string()))?;
    let ports = discover_ports(backend.ports.as_ref(), &filter)
        .map_err(|err| CallError(err.to_string()))?;
    let plan = plan_fleet_flash(&verified, &ports, &bindings, opts)
        .map_err(|err| CallError(err.to_string()))?;
    Ok((verified, plan, filter))
}

async fn fleet_verify(core: &Core, arguments: Value) -> CallResult {
    let req: FleetArgs = args("esp.fleet_verify", arguments)?;
    let opts = FlashOptions {
        baud: req.baud,
        before: parse_reset_before(req.before.as_deref())?,
        after: parse_reset_after(req.after.as_deref())?,
    };
    let shared = Arc::clone(&core.esp().shared);
    let (verified, plan, _) =
        tokio::task::spawn_blocking(move || build_fleet_plan(&shared.backend, &req, &opts))
            .await
            .map_err(|err| CallError(err.to_string()))??;
    Ok(json!({
        "ready": plan.ready,
        "manifest": verified,
        "plan": plan,
    }))
}

async fn start_fleet_flash(core: &Core, arguments: Value) -> CallResult {
    let req: FleetArgs = args("esp.fleet_flash", arguments)?;
    let opts = FlashOptions {
        baud: req.baud,
        before: parse_reset_before(req.before.as_deref())?,
        after: parse_reset_after(req.after.as_deref())?,
    };
    let shared = Arc::clone(&core.esp().shared);
    let opts_bg = opts.clone();
    let (_, plan, filter) =
        tokio::task::spawn_blocking(move || build_fleet_plan(&shared.backend, &req, &opts_bg))
            .await
            .map_err(|err| CallError(err.to_string()))??;

    // Fail closed before claiming or touching any board if the plan is not 100% ready.
    if !plan.ready || plan.entries.is_empty() {
        return Err(CallError(format!(
            "refusing esp.fleet_flash: fleet plan is not ready (matched={}/{}, ambiguous={}, unmatched={})",
            plan.matched_count, plan.image_count, plan.ambiguous_count, plan.unmatched_count
        )));
    }

    let mut keys = Vec::with_capacity(plan.entries.len());
    let mut device_ids = Vec::with_capacity(plan.entries.len());
    for entry in &plan.entries {
        if entry.status != FleetMatchStatus::Matched {
            return Err(CallError(format!(
                "refusing esp.fleet_flash: image {:?} is not matched ({})",
                entry.image, entry.reason
            )));
        }
        let port = entry.port.as_ref().ok_or_else(|| {
            CallError(format!(
                "refusing esp.fleet_flash: image {:?} has no resolved port",
                entry.image
            ))
        })?;
        let key = device_key_for_port(port)?;
        device_ids.push(key.to_string());
        keys.push(key);
    }

    let shared = &core.esp().shared;
    let (op_id, previous_fleet) = {
        let mut state = lock(&shared.state);
        state.next_op += 1;
        let op_id = format!("op:{}", state.next_op);
        state.pending.insert(
            op_id.clone(),
            OpSpec::FleetFlash {
                devices: device_ids.clone(),
                plan: plan.clone(),
                filter,
                opts,
            },
        );
        let prev = state.last_fleet.replace(EspFleetStatus {
            op: op_id.clone(),
            job: 0,
            status: "queued",
            devices: device_ids.clone(),
            report: None,
            error: None,
            needs_manual_boot: false,
            retryable: false,
            updated_ms: now_ms(),
        });
        (op_id, prev)
    };

    let claim = DeviceClaim::writes(keys).quiet();
    match core.jobs().submit(KIND, claim, vec![op_id.clone()]).await {
        Ok(job_id) => {
            let current = core
                .jobs()
                .list()
                .into_iter()
                .find(|record| record.id == job_id);
            {
                let mut state = lock(&shared.state);
                if let Some(fleet) = state.last_fleet.as_mut().filter(|f| f.op == op_id) {
                    fleet.job = job_id.0;
                    if let Some(record) = &current {
                        apply_job_status(
                            &record.status,
                            &mut fleet.status,
                            &mut fleet.error,
                            &mut fleet.updated_ms,
                        );
                    }
                }
            }
            shared.mark_dirty(None);
            core.log().breadcrumb(&format!(
                "esp fleet-flash queued for {} board(s) (job {})",
                device_ids.len(),
                job_id.0
            ));
            Ok(json!({
                "job": job_id.0,
                "op": op_id,
                "devices": device_ids,
                "plan": plan,
            }))
        }
        Err(err) => {
            let mut state = lock(&shared.state);
            state.pending.remove(&op_id);
            if state.last_fleet.as_ref().is_some_and(|f| f.op == op_id) {
                state.last_fleet = previous_fleet;
            }
            Err(CallError(err.to_string()))
        }
    }
}

/// Maximum allowed duration for one RPC-triggered `esp.fleet_capture` (24 hours).
const MAX_FLEET_CAPTURE_SECS: u64 = 86_400;
/// Default bounded capture duration when neither `timeout_secs` nor `lines` is specified.
const DEFAULT_FLEET_CAPTURE_SECS: u64 = 15;

fn validate_safe_capture_out_dir(path: &Path) -> Result<(), CallError> {
    if path.as_os_str().is_empty() {
        return Err(CallError("out_dir must not be empty".into()));
    }
    if path.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err(CallError(format!(
            "refusing out_dir {} containing parent traversal (`..`)",
            path.display()
        )));
    }
    if let Ok(meta) = std::fs::symlink_metadata(path) {
        if meta.file_type().is_symlink() {
            return Err(CallError(format!(
                "refusing symlink out_dir {}",
                path.display()
            )));
        }
        if !meta.file_type().is_dir() {
            return Err(CallError(format!(
                "out_dir {} exists and is not a directory",
                path.display()
            )));
        }
    }
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
        && let Ok(meta) = std::fs::symlink_metadata(parent)
        && meta.file_type().is_symlink()
    {
        return Err(CallError(format!(
            "refusing out_dir {} under symlink parent {}",
            path.display(),
            parent.display()
        )));
    }
    Ok(())
}

#[derive(Deserialize)]
struct FleetCaptureArgs {
    #[serde(default)]
    out_dir: Option<PathBuf>,
    #[serde(default)]
    serials: Vec<String>,
    #[serde(default)]
    bindings_file: Option<PathBuf>,
    #[serde(default)]
    baud: Option<u32>,
    #[serde(default)]
    lines: Option<u64>,
    #[serde(default)]
    timeout_secs: Option<u64>,
    #[serde(default = "default_true")]
    reattach: bool,
}

async fn start_fleet_capture(core: &Core, arguments: Value) -> CallResult {
    let req: FleetCaptureArgs = args("esp.fleet_capture", arguments)?;
    let out_dir = match req.out_dir {
        Some(dir) => dir,
        None => core
            .dirs()
            .map(|d| {
                d.state
                    .join("esp-captures")
                    .join(format!("soak-{}", now_ms()))
            })
            .ok_or_else(|| CallError("esp.fleet_capture requires `out_dir`".into()))?,
    };
    validate_safe_capture_out_dir(&out_dir)?;

    let timeout_secs = match (req.timeout_secs, req.lines) {
        (Some(0), _) => {
            return Err(CallError(
                "esp.fleet_capture `timeout_secs` must be > 0".into(),
            ));
        }
        (Some(s), _) if s > MAX_FLEET_CAPTURE_SECS => {
            return Err(CallError(format!(
                "esp.fleet_capture `timeout_secs` ({s}) exceeds cap {MAX_FLEET_CAPTURE_SECS}"
            )));
        }
        (Some(s), _) => Some(s),
        (None, Some(0)) => {
            return Err(CallError("esp.fleet_capture `lines` must be > 0".into()));
        }
        (None, Some(_)) => Some(MAX_FLEET_CAPTURE_SECS),
        (None, None) => Some(DEFAULT_FLEET_CAPTURE_SECS),
    };

    let shared = Arc::clone(&core.esp().shared);
    let serials_bg = req.serials.clone();
    let bindings_file = req.bindings_file.clone();
    let (filter, bindings, keys, device_ids) = tokio::task::spawn_blocking(move || {
        let mut filter = shared.backend.filter.clone();
        let mut bindings = Vec::new();
        if let Some(path) = bindings_file {
            let loaded = load_bindings_file(&path).map_err(|err| CallError(err.to_string()))?;
            for entry in loaded.allow_usb {
                filter.allow_exact(entry);
            }
            bindings.extend(loaded.bindings);
        }
        let all_ports = discover_ports(shared.backend.ports.as_ref(), &filter)
            .map_err(|err| CallError(err.to_string()))?;
        let wanted: Vec<SerialPortInfo> = if serials_bg.is_empty() {
            all_ports
        } else {
            let set: BTreeSet<String> = serials_bg
                .iter()
                .map(|s| s.trim().to_ascii_lowercase())
                .collect();
            all_ports
                .into_iter()
                .filter(|p| {
                    p.normalized_serial()
                        .is_some_and(|s| set.contains(&s.to_ascii_lowercase()))
                })
                .collect()
        };
        if wanted.is_empty() {
            return Err(CallError(
                "no approved Espressif USB-serial ports found for esp.fleet_capture".into(),
            ));
        }
        let mut keys = Vec::with_capacity(wanted.len());
        let mut device_ids = Vec::with_capacity(wanted.len());
        for port in &wanted {
            let key = device_key_for_port(port)?;
            device_ids.push(key.to_string());
            keys.push(key);
        }
        Ok::<_, CallError>((filter, bindings, keys, device_ids))
    })
    .await
    .map_err(|err| CallError(err.to_string()))??;

    let config = CaptureConfig {
        baud: req.baud.unwrap_or(DEFAULT_BAUD),
        max_lines: req.lines,
        timeout: timeout_secs.map(Duration::from_secs),
        reattach: req.reattach,
        poll_interval: Duration::from_millis(25),
        ..CaptureConfig::default()
    };

    let shared = &core.esp().shared;
    let (op_id, previous_capture) = {
        let mut state = lock(&shared.state);
        state.next_op += 1;
        let op_id = format!("op:{}", state.next_op);
        state.pending.insert(
            op_id.clone(),
            OpSpec::FleetCapture {
                devices: device_ids.clone(),
                serials: req.serials,
                bindings,
                filter,
                out_dir: out_dir.clone(),
                config,
            },
        );
        let prev = state.last_capture.replace(EspCaptureStatus {
            op: op_id.clone(),
            job: 0,
            status: "queued",
            devices: device_ids.clone(),
            out_dir: out_dir.clone(),
            summary: None,
            error: None,
            updated_ms: now_ms(),
        });
        (op_id, prev)
    };

    let claim = DeviceClaim::writes(keys).quiet();
    match core.jobs().submit(KIND, claim, vec![op_id.clone()]).await {
        Ok(job_id) => {
            let current = core
                .jobs()
                .list()
                .into_iter()
                .find(|record| record.id == job_id);
            {
                let mut state = lock(&shared.state);
                if let Some(capture) = state.last_capture.as_mut().filter(|c| c.op == op_id) {
                    capture.job = job_id.0;
                    if let Some(record) = &current {
                        apply_job_status(
                            &record.status,
                            &mut capture.status,
                            &mut capture.error,
                            &mut capture.updated_ms,
                        );
                    }
                }
            }
            shared.mark_dirty(None);
            core.log().breadcrumb(&format!(
                "esp fleet-capture queued for {} board(s) -> {} (job {})",
                device_ids.len(),
                out_dir.display(),
                job_id.0
            ));
            Ok(json!({
                "job": job_id.0,
                "op": op_id,
                "devices": device_ids,
                "out_dir": out_dir,
            }))
        }
        Err(err) => {
            let mut state = lock(&shared.state);
            state.pending.remove(&op_id);
            if state.last_capture.as_ref().is_some_and(|c| c.op == op_id) {
                state.last_capture = previous_capture;
            }
            Err(CallError(err.to_string()))
        }
    }
}

#[derive(Deserialize)]
struct SoakGateArgs {
    capture_dir: PathBuf,
    #[serde(default)]
    min_duration_secs: Option<u64>,
    #[serde(default)]
    max_gap_ms: Option<u64>,
    #[serde(default)]
    fail_on_pattern: Vec<String>,
}

async fn run_soak_gate(core: &Core, arguments: Value) -> CallResult {
    let req: SoakGateArgs = args("esp.soak_gate", arguments)?;
    let mut fail_patterns = default_fail_patterns();
    fail_patterns.extend(
        req.fail_on_pattern
            .into_iter()
            .filter(|p| !p.trim().is_empty()),
    );
    let config = SoakGateConfig {
        min_duration_secs: req.min_duration_secs,
        max_gap_ms: req.max_gap_ms,
        fail_patterns,
        ..SoakGateConfig::default()
    };
    let capture_dir = req.capture_dir;
    let report = tokio::task::spawn_blocking(move || evaluate_soak_gate(&capture_dir, &config))
        .await
        .map_err(|err| CallError(err.to_string()))?
        .map_err(|err| CallError(err.to_string()))?;

    {
        let mut state = lock(&core.esp().shared.state);
        state.last_soak_gate = Some(report.clone());
    }
    core.esp().shared.mark_dirty(None);

    Ok(json!({
        "ok": report.pass,
        "report": report,
    }))
}

#[derive(Deserialize)]
struct BenchTableArgs {
    capture_dir: PathBuf,
    #[serde(default)]
    format: Option<String>,
}

async fn run_bench_table(arguments: Value) -> CallResult {
    let req: BenchTableArgs = args("esp.bench_table", arguments)?;
    let fmt_str = req.format.as_deref().unwrap_or("md");
    let fmt = BenchTableFormat::parse(fmt_str).map_err(|err| CallError(err.to_string()))?;
    let format_label = match fmt {
        BenchTableFormat::Markdown => "md",
        BenchTableFormat::Json => "json",
        BenchTableFormat::Ascii => "ascii",
    };
    let capture_dir = req.capture_dir;
    let (table, rendered) = tokio::task::spawn_blocking(move || {
        let table = build_bench_table(&capture_dir)?;
        let rendered = render_bench_table(&table, fmt)?;
        Ok::<_, EspError>((table, rendered))
    })
    .await
    .map_err(|err| CallError(err.to_string()))?
    .map_err(|err| CallError(err.to_string()))?;

    Ok(json!({
        "ok": true,
        "format": format_label,
        "table": table,
        "rendered": rendered,
    }))
}

#[derive(Deserialize)]
struct BindingsInitArgs {
    manifest: PathBuf,
    #[serde(default)]
    out_file: Option<PathBuf>,
}

async fn run_bindings_init(core: &Core, arguments: Value) -> CallResult {
    let req: BindingsInitArgs = args("esp.bindings_init", arguments)?;
    if let Some(out_path) = &req.out_file {
        if out_path.as_os_str().is_empty()
            || out_path
                .components()
                .any(|c| matches!(c, Component::ParentDir))
        {
            return Err(CallError(format!(
                "refusing unsafe bindings out_file {}",
                out_path.display()
            )));
        }
        if let Ok(meta) = std::fs::symlink_metadata(out_path)
            && meta.file_type().is_symlink()
        {
            return Err(CallError(format!(
                "refusing to overwrite symlink {}",
                out_path.display()
            )));
        }
    }
    let shared = Arc::clone(&core.esp().shared);
    let out_file = req.out_file.clone();
    let report = tokio::task::spawn_blocking(move || {
        let discovered = discover_ports(shared.backend.ports.as_ref(), &shared.backend.filter)?;
        let report =
            init_bindings_template(&req.manifest, &discovered, &shared.backend.filter.exact)?;
        if let Some(path) = &req.out_file {
            if let Some(parent) = path.parent()
                && !parent.as_os_str().is_empty()
            {
                std::fs::create_dir_all(parent)
                    .map_err(|err| EspError::Io(format!("creating {}: {err}", parent.display())))?;
            }
            let rendered = serde_json::to_string_pretty(&report.template)
                .map_err(|err| EspError::Io(format!("serializing bindings JSON: {err}")))?;
            std::fs::write(path, format!("{rendered}\n"))
                .map_err(|err| EspError::Io(format!("writing {}: {err}", path.display())))?;
        }
        Ok::<_, EspError>(report)
    })
    .await
    .map_err(|err| CallError(err.to_string()))?
    .map_err(|err| CallError(err.to_string()))?;

    let mut resp = json!({
        "ok": true,
        "report": report,
    });
    if let Some(path) = out_file {
        resp["out_file"] = json!(path);
    }
    Ok(resp)
}

#[derive(Deserialize)]
struct ProofBundleArgs {
    capture_dir: PathBuf,
    #[serde(default)]
    out_dir: Option<PathBuf>,
    #[serde(default)]
    manifest: Option<PathBuf>,
    #[serde(default)]
    min_duration_secs: Option<u64>,
    #[serde(default)]
    max_gap_ms: Option<u64>,
    #[serde(default)]
    max_resets: Option<u32>,
    #[serde(default)]
    min_fps: Option<f64>,
    #[serde(default)]
    fail_on_pattern: Vec<String>,
}

async fn run_proof_bundle(core: &Core, arguments: Value) -> CallResult {
    let req: ProofBundleArgs = args("esp.proof_bundle", arguments)?;
    let out_dir = match req.out_dir {
        Some(dir) => dir,
        None => core
            .dirs()
            .map(|d| {
                d.state
                    .join("esp-proof-bundles")
                    .join(format!("proof-{}", now_ms()))
            })
            .ok_or_else(|| CallError("esp.proof_bundle requires `out_dir`".into()))?,
    };
    validate_safe_capture_out_dir(&out_dir)?;

    let mut fail_patterns = default_fail_patterns();
    fail_patterns.extend(
        req.fail_on_pattern
            .into_iter()
            .filter(|p| !p.trim().is_empty()),
    );
    let config = ProofBundleConfig {
        min_duration_secs: req.min_duration_secs,
        max_gap_ms: req.max_gap_ms,
        max_resets: req.max_resets,
        min_fps: req.min_fps,
        fail_patterns,
        manifest_path: req.manifest,
    };
    let capture_dir = req.capture_dir;
    let out_dir_bg = out_dir.clone();
    let verified = tokio::task::spawn_blocking(move || {
        let _ = build_proof_bundle(&capture_dir, &out_dir_bg, &config)?;
        verify_proof_bundle(&out_dir_bg)
    })
    .await
    .map_err(|err| CallError(err.to_string()))?
    .map_err(|err| CallError(err.to_string()))?;

    {
        let mut state = lock(&core.esp().shared.state);
        state.last_proof_bundle = Some(EspProofBundleStatus {
            out_dir: out_dir.clone(),
            verified: true,
            summary: verified.clone(),
            updated_ms: now_ms(),
        });
    }
    core.esp().shared.mark_dirty(None);

    Ok(json!({
        "ok": verified.pass,
        "out_dir": out_dir,
        "verified": true,
        "summary": verified,
    }))
}

#[derive(Deserialize)]
struct ProofVerifyArgs {
    bundle_dir: PathBuf,
}

async fn run_proof_verify(arguments: Value) -> CallResult {
    let req: ProofVerifyArgs = args("esp.proof_verify", arguments)?;
    let bundle_dir = req.bundle_dir;
    let dir_bg = bundle_dir.clone();
    let verified = tokio::task::spawn_blocking(move || verify_proof_bundle(&dir_bg))
        .await
        .map_err(|err| CallError(err.to_string()))?
        .map_err(|err| CallError(err.to_string()))?;

    Ok(json!({
        "ok": verified.pass,
        "bundle_dir": bundle_dir,
        "verified": true,
        "summary": verified,
    }))
}

#[derive(Deserialize)]
struct ProofDiffArgs {
    baseline: PathBuf,
    candidate: PathBuf,
    #[serde(default)]
    format: Option<String>,
    #[serde(default)]
    max_fps_drop_pct: Option<f64>,
    #[serde(default)]
    max_p99_growth_pct: Option<f64>,
    #[serde(default)]
    out_file: Option<PathBuf>,
}

async fn run_proof_diff(arguments: Value) -> CallResult {
    let req: ProofDiffArgs = args("esp.proof_diff", arguments)?;
    let fmt_str = req.format.as_deref().unwrap_or("md");
    let fmt = ProofDiffFormat::parse(fmt_str).map_err(|err| CallError(err.to_string()))?;
    let format_label = match fmt {
        ProofDiffFormat::Markdown => "md",
        ProofDiffFormat::Json => "json",
    };

    if let Some(out_path) = &req.out_file {
        if out_path.as_os_str().is_empty()
            || out_path
                .components()
                .any(|c| matches!(c, Component::ParentDir))
        {
            return Err(CallError(format!(
                "refusing unsafe proof-diff out_file {}",
                out_path.display()
            )));
        }
        if let Ok(meta) = std::fs::symlink_metadata(out_path)
            && meta.file_type().is_symlink()
        {
            return Err(CallError(format!(
                "refusing to overwrite symlink {}",
                out_path.display()
            )));
        }
        if let Some(parent) = out_path.parent()
            && !parent.as_os_str().is_empty()
            && let Ok(meta) = std::fs::symlink_metadata(parent)
            && meta.file_type().is_symlink()
        {
            return Err(CallError(format!(
                "refusing out_file {} under symlink parent {}",
                out_path.display(),
                parent.display()
            )));
        }
    }

    let config = ProofDiffConfig {
        max_fps_drop_pct: req.max_fps_drop_pct,
        max_p99_growth_pct: req.max_p99_growth_pct,
    };
    let out_file = req.out_file.clone();
    let (diff, rendered) = tokio::task::spawn_blocking(move || {
        let diff = diff_proof_bundles(&req.baseline, &req.candidate, &config)?;
        let rendered = render_proof_diff(&diff, fmt)?;
        if let Some(path) = &req.out_file {
            if let Some(parent) = path.parent()
                && !parent.as_os_str().is_empty()
            {
                std::fs::create_dir_all(parent)
                    .map_err(|err| EspError::Io(format!("creating {}: {err}", parent.display())))?;
            }
            std::fs::write(path, &rendered)
                .map_err(|err| EspError::Io(format!("writing {}: {err}", path.display())))?;
        }
        Ok::<_, EspError>((diff, rendered))
    })
    .await
    .map_err(|err| CallError(err.to_string()))?
    .map_err(|err| CallError(err.to_string()))?;

    let mut resp = json!({
        "ok": diff.pass,
        "format": format_label,
        "diff": diff,
        "rendered": rendered,
    });
    if let Some(path) = out_file {
        resp["out_file"] = json!(path);
    }
    Ok(resp)
}

#[derive(Deserialize)]
struct ProofListArgs {
    #[serde(default)]
    dir: Option<PathBuf>,
}

async fn run_proof_list(core: &Core, arguments: Value) -> CallResult {
    let req: ProofListArgs = args("esp.proof_list", arguments)?;
    let (dir, is_default) = match req.dir {
        Some(dir) => (dir, false),
        None => {
            let default_dir = core
                .dirs()
                .map(|d| d.state.join("esp-proof-bundles"))
                .ok_or_else(|| CallError("esp.proof_list requires `dir`".into()))?;
            (default_dir, true)
        }
    };

    let report = tokio::task::spawn_blocking(move || {
        if is_default
            && std::fs::symlink_metadata(&dir)
                .err()
                .is_some_and(|e| e.kind() == io::ErrorKind::NotFound)
        {
            return Ok(ProofBundleListReport {
                format: PROOF_LIST_FORMAT.into(),
                version: PROOF_LIST_VERSION,
                dir,
                count: 0,
                verified_pass_count: 0,
                bundles: Vec::new(),
            });
        }
        list_proof_bundles(&dir)
    })
    .await
    .map_err(|err| CallError(err.to_string()))?
    .map_err(|err| CallError(err.to_string()))?;

    Ok(json!({
        "ok": true,
        "dir": report.dir,
        "list": report,
    }))
}

#[derive(Deserialize)]
struct ProofExportGaiaArgs {
    bundle_dir: PathBuf,
    #[serde(default)]
    out_file: Option<PathBuf>,
}

fn sanitize_filename_stem(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches('-');
    if trimmed.is_empty() {
        format!("proof-{}", now_ms())
    } else {
        trimmed.to_owned()
    }
}

async fn run_proof_export_gaia(core: &Core, arguments: Value) -> CallResult {
    let req: ProofExportGaiaArgs = args("esp.proof_export_gaia", arguments)?;
    let out_file = match req.out_file {
        Some(path) => path,
        None => {
            let stem = req
                .bundle_dir
                .file_name()
                .and_then(|s| s.to_str())
                .map(sanitize_filename_stem)
                .unwrap_or_else(|| format!("proof-{}", now_ms()));
            core.dirs()
                .map(|d| {
                    d.state
                        .join("esp-proof-bundles")
                        .join(format!("{stem}-gaia-hardware-proof.json"))
                })
                .ok_or_else(|| CallError("esp.proof_export_gaia requires `out_file`".into()))?
        }
    };

    let bundle_dir = req.bundle_dir;
    let out_bg = out_file.clone();
    let proof =
        tokio::task::spawn_blocking(move || export_gaia_hardware_proof(&bundle_dir, Some(&out_bg)))
            .await
            .map_err(|err| CallError(err.to_string()))?
            .map_err(|err| CallError(err.to_string()))?;

    Ok(json!({
        "ok": proof.pass,
        "out_file": out_file,
        "gaia_proof": proof,
    }))
}

#[derive(Deserialize)]
struct DiagnosticsArgs {
    capture_dir: PathBuf,
    #[serde(default)]
    max_die_c: Option<f64>,
    #[serde(default)]
    max_heap_drop_bytes: Option<u64>,
    #[serde(default)]
    max_p99_ms: Option<f64>,
}

async fn run_diagnostics(core: &Core, arguments: Value) -> CallResult {
    let req: DiagnosticsArgs = args("esp.diagnostics", arguments)?;
    let mut config = DiagnosticsConfig::default();
    if let Some(v) = req.max_die_c {
        config.max_die_c = Some(v);
    }
    if let Some(v) = req.max_heap_drop_bytes {
        config.max_heap_drop_bytes = Some(v);
    }
    if let Some(v) = req.max_p99_ms {
        config.max_p99_ms = Some(v);
    }

    let capture_dir = req.capture_dir;
    let report =
        tokio::task::spawn_blocking(move || analyze_capture_diagnostics(&capture_dir, &config))
            .await
            .map_err(|err| CallError(err.to_string()))?
            .map_err(|err| CallError(err.to_string()))?;

    {
        let mut state = lock(&core.esp().shared.state);
        state.last_diagnostics = Some(report.clone());
    }
    core.esp().shared.mark_dirty(None);

    let ok = report.severity != DiagnosticsSeverity::Fail;
    Ok(json!({
        "ok": ok,
        "report": report,
    }))
}

#[derive(Deserialize)]
struct ProofReportArgs {
    bundle_dir: PathBuf,
    #[serde(default)]
    out_file: Option<PathBuf>,
}

async fn run_proof_report(arguments: Value) -> CallResult {
    let req: ProofReportArgs = args("esp.proof_report", arguments)?;
    let out_file = req
        .out_file
        .unwrap_or_else(|| req.bundle_dir.join(PROOF_REPORT_HTML_FILE));
    let bundle_dir = req.bundle_dir;
    let out_bg = out_file.clone();
    let meta = tokio::task::spawn_blocking(move || write_proof_bundle_report(&bundle_dir, &out_bg))
        .await
        .map_err(|err| CallError(err.to_string()))?
        .map_err(|err| CallError(err.to_string()))?;

    Ok(json!({
        "ok": meta.pass,
        "out_file": out_file,
        "report": meta,
    }))
}

#[derive(Deserialize)]
struct ProofArchiveArgs {
    bundle_dir: PathBuf,
    #[serde(default)]
    out_file: Option<PathBuf>,
    #[serde(default = "default_true")]
    include_report: bool,
    #[serde(default = "default_true")]
    include_gaia: bool,
}

async fn run_proof_archive(core: &Core, arguments: Value) -> CallResult {
    let req: ProofArchiveArgs = args("esp.proof_archive", arguments)?;
    let out_file = match req.out_file {
        Some(path) => path,
        None => {
            let stem = req
                .bundle_dir
                .file_name()
                .and_then(|s| s.to_str())
                .map(sanitize_filename_stem)
                .unwrap_or_else(|| format!("proof-{}", now_ms()));
            core.dirs()
                .map(|d| {
                    d.state
                        .join("esp-proof-bundles")
                        .join(format!("{stem}.tar"))
                })
                .ok_or_else(|| CallError("esp.proof_archive requires `out_file`".into()))?
        }
    };
    let config = ProofArchiveConfig {
        include_report: req.include_report,
        include_gaia: req.include_gaia,
    };
    let bundle_dir = req.bundle_dir;
    let out_bg = out_file.clone();
    let archive = tokio::task::spawn_blocking(move || {
        let report = archive_proof_bundle(&bundle_dir, &out_bg, &config)?;
        let _ = verify_proof_archive(&out_bg)?;
        Ok::<_, EspError>(report)
    })
    .await
    .map_err(|err| CallError(err.to_string()))?
    .map_err(|err| CallError(err.to_string()))?;

    Ok(json!({
        "ok": archive.pass,
        "out_file": out_file,
        "archive": archive,
    }))
}

#[derive(Deserialize)]
struct ProofArchiveVerifyArgs {
    archive: PathBuf,
}

async fn run_proof_archive_verify(arguments: Value) -> CallResult {
    let req: ProofArchiveVerifyArgs = args("esp.proof_archive_verify", arguments)?;
    let archive_path = req.archive;
    let verified = tokio::task::spawn_blocking(move || verify_proof_archive(&archive_path))
        .await
        .map_err(|err| CallError(err.to_string()))?
        .map_err(|err| CallError(err.to_string()))?;

    Ok(json!({
        "ok": verified.pass,
        "archive": verified,
    }))
}

#[derive(Deserialize)]
struct ProofExtractArgs {
    archive: PathBuf,
    out_dir: PathBuf,
}

async fn run_proof_extract(arguments: Value) -> CallResult {
    let req: ProofExtractArgs = args("esp.proof_extract", arguments)?;
    let extracted =
        tokio::task::spawn_blocking(move || extract_proof_archive(&req.archive, &req.out_dir))
            .await
            .map_err(|err| CallError(err.to_string()))?
            .map_err(|err| CallError(err.to_string()))?;

    Ok(json!({
        "ok": extracted.pass,
        "extraction": extracted,
    }))
}

#[derive(Deserialize)]
struct UiTunnelStartArgs {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    device: Option<String>,
    #[serde(default)]
    serial: Option<String>,
    #[serde(default)]
    port: Option<String>,
    #[serde(default)]
    baud: Option<u32>,
    #[serde(default)]
    unix_socket: Option<String>,
    #[serde(default)]
    bind_port: Option<u16>,
}

async fn ui_tunnel_start(core: &Core, arguments: Value) -> CallResult {
    let req: UiTunnelStartArgs = args("esp.ui_tunnel_start", arguments)?;
    let shared = Arc::clone(&core.esp().shared);

    let (id, label, transport, stop_watch_device, serial_path_key) = if let Some(raw_unix) =
        req.unix_socket.as_deref().filter(|s| !s.trim().is_empty())
    {
        if req.device.is_some() || req.serial.is_some() || req.port.is_some() {
            return Err(CallError(
                "pass either `unix_socket` or `device`/`serial`/`port`, not both".into(),
            ));
        }
        let path = validate_unix_socket_path(raw_unix).map_err(|err| CallError(err.to_string()))?;
        let id = match req.id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(custom) => custom.to_owned(),
            None => {
                let mut state = lock(&shared.state);
                state.next_tunnel = state.next_tunnel.saturating_add(1);
                format!("unix-{}", state.next_tunnel)
            }
        };
        let label = path.display().to_string();
        (id, label, TunnelTransport::UnixSocket { path }, None, None)
    } else {
        let shared_resolve = Arc::clone(&shared);
        let dev_arg = req.device.clone();
        let ser_arg = req.serial.clone();
        let port_arg = req.port.clone();
        let (key, port) = tokio::task::spawn_blocking(move || {
            resolve_approved_port(
                &shared_resolve.backend,
                dev_arg.as_deref(),
                ser_arg.as_deref(),
                port_arg.as_deref(),
            )
        })
        .await
        .map_err(|err| CallError(err.to_string()))??;

        let device_id = key.to_string();
        let baud = req.baud.unwrap_or(DEFAULT_BAUD);
        let id = req
            .id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map_or_else(|| device_id.clone(), str::to_owned);
        let label = format!("{} @ {} baud", port.path.display(), baud);
        let path_key = port.path.display().to_string();
        (
            id,
            label,
            TunnelTransport::from_serial_port(&port, baud),
            Some(device_id),
            Some(path_key),
        )
    };

    // If opening a real USB-serial port, pause/stop any active serial watch on that device first
    // so the tunnel has clean, exclusive access to the tty without resetting the MCU.
    if let Some(dev) = stop_watch_device.as_deref() {
        let _ = pause_watch_for_claim(&shared, dev).await;
    }

    // Stop any previous tunnel with the same ID or same serial port path cleanly before binding.
    let replaced: Vec<TunnelHandle> = {
        let mut state = lock(&shared.state);
        let mut keys = Vec::new();
        if state.tunnels.contains_key(&id) {
            keys.push(id.clone());
        }
        if let Some(ref pkey) = serial_path_key {
            for (tid, h) in &state.tunnels {
                if tid != &id
                    && matches!(
                        h.status().transport,
                        TunnelTransport::Serial { ref path, .. }
                            if path.display().to_string() == *pkey
                    )
                {
                    keys.push(tid.clone());
                }
            }
        }
        keys.into_iter()
            .filter_map(|k| state.tunnels.remove(&k))
            .collect()
    };
    if !replaced.is_empty() {
        let _ = tokio::task::spawn_blocking(move || {
            for mut h in replaced {
                h.stop();
            }
        })
        .await;
    }

    let bind_port = req.bind_port.unwrap_or(0);
    let mut config = TunnelConfig::loopback(id.clone(), label, bind_port, transport);
    config.ping_interval = DEFAULT_PING_INTERVAL;

    let handle = tokio::task::spawn_blocking(move || start_tunnel(config))
        .await
        .map_err(|err| CallError(err.to_string()))?
        .map_err(|err| CallError(err.to_string()))?;

    let status = handle.status();
    lock(&shared.state).tunnels.insert(id, handle);
    shared.dirty.notify_one();

    Ok(json!({
        "ok": true,
        "tunnel": status,
    }))
}

#[derive(Deserialize)]
struct UiTunnelStopArgs {
    id: String,
}

async fn ui_tunnel_stop(core: &Core, arguments: Value) -> CallResult {
    let req: UiTunnelStopArgs = args("esp.ui_tunnel_stop", arguments)?;
    let shared = Arc::clone(&core.esp().shared);
    let removed = {
        let mut state = lock(&shared.state);
        state.ui_metrics.remove(&format!("tunnel:{}", req.id));
        state.tunnels.remove(&req.id)
    };
    let (stopped, final_status) = if let Some(mut handle) = removed {
        let status = tokio::task::spawn_blocking(move || {
            let st = handle.status();
            handle.stop();
            st
        })
        .await
        .map_err(|err| CallError(err.to_string()))?;
        (true, Some(status))
    } else {
        (false, None)
    };
    shared.dirty.notify_one();
    Ok(json!({
        "ok": true,
        "id": req.id,
        "stopped": stopped,
        "tunnel": final_status,
    }))
}

fn ui_tunnel_list(core: &Core) -> CallResult {
    let tunnels: Vec<TunnelStatus> = lock(&core.esp().shared.state)
        .tunnels
        .values()
        .map(TunnelHandle::status)
        .collect();
    Ok(json!({
        "ok": true,
        "tunnels": tunnels,
    }))
}

#[derive(Deserialize)]
struct UiTunnelProbeArgs {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    device: Option<String>,
    #[serde(default)]
    serial: Option<String>,
    #[serde(default)]
    port: Option<String>,
    #[serde(default)]
    baud: Option<u32>,
    #[serde(default)]
    unix_socket: Option<String>,
    #[serde(default)]
    timeout_ms: Option<u64>,
}

fn is_active_job_status(status: &str) -> bool {
    matches!(status, "queued" | "running" | "retrying")
}

async fn ui_tunnel_probe(core: &Core, arguments: Value) -> CallResult {
    let req: UiTunnelProbeArgs = args("esp.ui_tunnel_probe", arguments)?;
    let shared = Arc::clone(&core.esp().shared);

    let timeout = match req.timeout_ms {
        Some(ms) => Duration::from_millis(ms.clamp(50, 5_000)),
        None => DEFAULT_PROBE_TIMEOUT,
    };

    let (probe_id, transport) = if let Some(raw_unix) =
        req.unix_socket.as_deref().filter(|s| !s.trim().is_empty())
    {
        if req.device.is_some() || req.serial.is_some() || req.port.is_some() {
            return Err(CallError(
                "pass either `unix_socket` or `device`/`serial`/`port`, not both".into(),
            ));
        }
        let path = validate_unix_socket_path(raw_unix).map_err(|err| CallError(err.to_string()))?;
        let id = req
            .id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map_or_else(|| path.display().to_string(), str::to_owned);
        (id, TunnelTransport::UnixSocket { path })
    } else {
        let shared_resolve = Arc::clone(&shared);
        let dev_arg = req.device.clone();
        let ser_arg = req.serial.clone();
        let port_arg = req.port.clone();
        let (key, port) = tokio::task::spawn_blocking(move || {
            resolve_approved_port(
                &shared_resolve.backend,
                dev_arg.as_deref(),
                ser_arg.as_deref(),
                port_arg.as_deref(),
            )
        })
        .await
        .map_err(|err| CallError(err.to_string()))??;

        let device_id = key.to_string();
        let port_str = port.path.display().to_string();
        {
            let state = lock(&shared.state);
            if state
                .watches
                .get(&device_id)
                .is_some_and(|w| matches!(w.status, "watching" | "paused"))
            {
                return Err(CallError(format!(
                    "refused HMCU probe on {device_id}: serial port is currently watched; stop Watch first"
                )));
            }
            if state
                .ops_by_device
                .get(&device_id)
                .is_some_and(|op| is_active_job_status(op.status))
                || state
                    .last_fleet
                    .as_ref()
                    .is_some_and(|f| is_active_job_status(f.status))
                || state
                    .last_capture
                    .as_ref()
                    .is_some_and(|c| is_active_job_status(c.status))
            {
                return Err(CallError(format!(
                    "refused HMCU probe on {device_id}: an Espressif operation is currently active on this port"
                )));
            }
            let tunnel_busy = state.tunnels.iter().any(|(tid, h)| {
                tid == &device_id
                    || matches!(
                        h.status().transport,
                        TunnelTransport::Serial { ref path, .. }
                            if path.display().to_string() == port_str
                    )
            });
            if tunnel_busy {
                return Err(CallError(format!(
                    "refused HMCU probe on {device_id}: an HMCU UI tunnel is already active on this port"
                )));
            }
        }

        let baud = req.baud.unwrap_or(DEFAULT_BAUD);
        let id = req
            .id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map_or(device_id, str::to_owned);
        (id, TunnelTransport::from_serial_port(&port, baud))
    };

    let transport_bg = transport.clone();
    let result = tokio::task::spawn_blocking(move || probe_tunnel(&transport_bg, timeout))
        .await
        .map_err(|err| CallError(err.to_string()))?
        .map_err(|err| CallError(err.to_string()))?;

    let status = EspUiProbeStatus {
        id: probe_id.clone(),
        transport,
        responsive: result.responsive,
        rtt_ms: result.rtt_ms,
        frames_ok: result.frames_ok,
        crc_errors: result.crc_errors,
        detail: result.detail.clone(),
        updated_ms: now_ms(),
    };
    lock(&shared.state)
        .ui_probes
        .insert(probe_id, status.clone());
    shared.dirty.notify_one();

    Ok(json!({
        "ok": true,
        "responsive": result.responsive,
        "rtt_ms": result.rtt_ms,
        "frames_ok": result.frames_ok,
        "crc_errors": result.crc_errors,
        "detail": result.detail,
        "probe": status,
    }))
}

#[derive(Deserialize)]
struct UiTargetAddArgs {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    label: Option<String>,
    url: String,
}

fn ui_target_add(core: &Core, arguments: Value) -> CallResult {
    let req: UiTargetAddArgs = args("esp.ui_target_add", arguments)?;
    let parsed =
        validate_direct_device_http_url(&req.url).map_err(|err| CallError(err.to_string()))?;
    let id = req
        .id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map_or_else(
            || format!("direct:{}:{}", parsed.host, parsed.port),
            str::to_owned,
        );
    let label = req
        .label
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map_or_else(
            || {
                if parsed.port == 80 {
                    parsed.host.clone()
                } else {
                    format!("{}:{}", parsed.host, parsed.port)
                }
            },
            str::to_owned,
        );
    let target = EspDirectUiTarget {
        id: id.clone(),
        label,
        url: parsed.normalized_url,
        host: parsed.host,
        port: parsed.port,
        added_ms: now_ms(),
    };
    let shared = &core.esp().shared;
    lock(&shared.state).ui_targets.insert(id, target.clone());
    shared.dirty.notify_one();
    Ok(json!({
        "ok": true,
        "target": target,
    }))
}

#[derive(Deserialize)]
struct UiTargetRemoveArgs {
    id: String,
}

fn ui_target_remove(core: &Core, arguments: Value) -> CallResult {
    let req: UiTargetRemoveArgs = args("esp.ui_target_remove", arguments)?;
    let shared = &core.esp().shared;
    let removed = {
        let mut state = lock(&shared.state);
        state.ui_metrics.remove(&format!("direct:{}", req.id));
        state.ui_targets.remove(&req.id).is_some()
    };
    shared.dirty.notify_one();
    Ok(json!({
        "ok": true,
        "id": req.id,
        "removed": removed,
    }))
}

fn ui_target_list(core: &Core) -> CallResult {
    let targets: Vec<EspDirectUiTarget> = lock(&core.esp().shared.state)
        .ui_targets
        .values()
        .cloned()
        .collect();
    Ok(json!({
        "ok": true,
        "targets": targets,
    }))
}

#[derive(Deserialize)]
struct UiTunnelProbeAllArgs {
    #[serde(default)]
    baud: Option<u32>,
    #[serde(default)]
    timeout_ms: Option<u64>,
}

async fn ui_tunnel_probe_all(core: &Core, arguments: Value) -> CallResult {
    let req: UiTunnelProbeAllArgs = args("esp.ui_tunnel_probe_all", arguments)?;
    let shared = Arc::clone(&core.esp().shared);
    let baud = req.baud.unwrap_or(DEFAULT_BAUD);
    let timeout = match req.timeout_ms {
        Some(ms) => Duration::from_millis(ms.clamp(50, 5_000)),
        None => DEFAULT_PROBE_TIMEOUT,
    };

    let shared_ports = Arc::clone(&shared);
    let approved = tokio::task::spawn_blocking(move || {
        discover_ports(
            shared_ports.backend.ports.as_ref(),
            &shared_ports.backend.filter,
        )
    })
    .await
    .map_err(|err| CallError(err.to_string()))?
    .map_err(|err| CallError(err.to_string()))?;

    let mut idle_targets: Vec<(String, TunnelTransport)> = Vec::new();
    let mut skipped_busy = 0usize;
    {
        let state = lock(&shared.state);
        let fleet_busy = state
            .last_fleet
            .as_ref()
            .is_some_and(|f| is_active_job_status(f.status))
            || state
                .last_capture
                .as_ref()
                .is_some_and(|c| is_active_job_status(c.status));
        for port in &approved {
            let Ok(key) = device_key_for_port(port) else {
                continue;
            };
            let device_id = key.to_string();
            let port_str = port.path.display().to_string();
            let watched = state
                .watches
                .get(&device_id)
                .is_some_and(|w| matches!(w.status, "watching" | "paused"));
            let op_busy = fleet_busy
                || state
                    .ops_by_device
                    .get(&device_id)
                    .is_some_and(|op| is_active_job_status(op.status));
            let tunnel_busy = state.tunnels.iter().any(|(tid, h)| {
                tid == &device_id
                    || matches!(
                        h.status().transport,
                        TunnelTransport::Serial { ref path, .. }
                            if path.display().to_string() == port_str
                    )
            });
            if watched || op_busy || tunnel_busy {
                skipped_busy += 1;
            } else {
                idle_targets.push((device_id, TunnelTransport::from_serial_port(port, baud)));
            }
        }
    }

    let results: Vec<EspUiProbeStatus> = tokio::task::spawn_blocking(move || {
        let mut out = Vec::with_capacity(idle_targets.len());
        for (id, transport) in idle_targets {
            let status = match probe_tunnel(&transport, timeout) {
                Ok(res) => EspUiProbeStatus {
                    id,
                    transport,
                    responsive: res.responsive,
                    rtt_ms: res.rtt_ms,
                    frames_ok: res.frames_ok,
                    crc_errors: res.crc_errors,
                    detail: res.detail,
                    updated_ms: now_ms(),
                },
                Err(err) => EspUiProbeStatus {
                    id,
                    transport,
                    responsive: false,
                    rtt_ms: None,
                    frames_ok: 0,
                    crc_errors: 0,
                    detail: Some(err.to_string()),
                    updated_ms: now_ms(),
                },
            };
            out.push(status);
        }
        out
    })
    .await
    .map_err(|err| CallError(err.to_string()))?;

    let responsive_count = results.iter().filter(|r| r.responsive).count();
    {
        let mut state = lock(&shared.state);
        for st in &results {
            state.ui_probes.insert(st.id.clone(), st.clone());
        }
    }
    shared.dirty.notify_one();

    Ok(json!({
        "ok": true,
        "probed": results.len(),
        "responsive_count": responsive_count,
        "skipped_busy": skipped_busy,
        "results": results,
    }))
}

#[derive(Deserialize)]
struct UiNetDiscoverArgs {
    #[serde(default)]
    ips: Vec<String>,
    #[serde(default)]
    cidrs: Vec<String>,
    #[serde(default)]
    timeout_ms: Option<u64>,
    #[serde(default = "default_true")]
    scan_host_interfaces: bool,
}

async fn ui_net_discover(core: &Core, arguments: Value) -> CallResult {
    let req: UiNetDiscoverArgs = args("esp.ui_net_discover", arguments)?;
    let timeout = match req.timeout_ms {
        Some(ms) => Duration::from_millis(ms.clamp(50, 5_000)),
        None => DEFAULT_HTTP_DISCOVER_TIMEOUT,
    };
    let config = UiNetDiscoverConfig {
        scan_host_interfaces: req.scan_host_interfaces,
        explicit_ips: req.ips,
        explicit_cidrs: req.cidrs,
        timeout,
    };
    let report = tokio::task::spawn_blocking(move || {
        discover_ui_net_endpoints(&SystemNetInterfaceSource, &config)
    })
    .await
    .map_err(|err| CallError(err.to_string()))?
    .map_err(|err| CallError(err.to_string()))?;

    let shared = &core.esp().shared;
    lock(&shared.state).last_ui_net_discover = Some(report.clone());
    shared.dirty.notify_one();

    Ok(json!({
        "ok": true,
        "report": report,
    }))
}

#[derive(Deserialize)]
struct UiFleetSnapshotArgs {
    #[serde(default)]
    timeout_ms: Option<u64>,
}

async fn ui_fleet_snapshot(core: &Core, arguments: Value) -> CallResult {
    let req: UiFleetSnapshotArgs = args("esp.ui_fleet_snapshot", arguments)?;
    let timeout = match req.timeout_ms {
        Some(ms) => Duration::from_millis(ms.clamp(50, 5_000)),
        None => Duration::from_millis(350),
    };
    let shared = Arc::clone(&core.esp().shared);
    let metrics = refresh_ui_fleet_metrics(shared, timeout).await?;
    Ok(json!({
        "ok": true,
        "count": metrics.len(),
        "metrics": metrics,
    }))
}

async fn refresh_ui_fleet_metrics(
    shared: Arc<Shared>,
    timeout: Duration,
) -> Result<BTreeMap<String, DeviceMetricsSnapshot>, CallError> {
    let targets: Vec<(String, String)> = {
        let state = lock(&shared.state);
        let mut list = Vec::new();
        for (id, handle) in &state.tunnels {
            let st = handle.status();
            if st.running {
                list.push((format!("tunnel:{id}"), st.url));
            }
        }
        for (id, target) in &state.ui_targets {
            list.push((format!("direct:{id}"), target.url.clone()));
        }
        list
    };

    let fetched: Vec<(String, DeviceMetricsSnapshot)> = tokio::task::spawn_blocking(move || {
        let mut handles = Vec::with_capacity(targets.len());
        for (key, url) in targets {
            handles.push(std::thread::spawn(move || {
                let snap = match fetch_device_metrics(&url, timeout) {
                    Ok(s) => s,
                    Err(err) => DeviceMetricsSnapshot {
                        url,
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
                    },
                };
                (key, snap)
            }));
        }
        let mut out = Vec::with_capacity(handles.len());
        for h in handles {
            if let Ok(pair) = h.join() {
                out.push(pair);
            }
        }
        out
    })
    .await
    .map_err(|err| CallError(err.to_string()))?;

    let snapshot_map: BTreeMap<String, DeviceMetricsSnapshot> = {
        let mut state = lock(&shared.state);
        let mut next = BTreeMap::new();
        for (key, snap) in fetched {
            let still_exists = key
                .strip_prefix("tunnel:")
                .is_some_and(|id| state.tunnels.contains_key(id))
                || key
                    .strip_prefix("direct:")
                    .is_some_and(|id| state.ui_targets.contains_key(id));
            if still_exists {
                next.insert(key, snap);
            }
        }
        state.ui_metrics = next.clone();
        next
    };
    shared.dirty.notify_one();
    Ok(snapshot_map)
}

#[derive(Deserialize)]
struct UiFleetReportArgs {
    #[serde(default)]
    timeout_ms: Option<u64>,
    #[serde(default = "default_true")]
    refresh: bool,
    #[serde(default)]
    out_file: Option<PathBuf>,
}

async fn ui_fleet_report(core: &Core, arguments: Value) -> CallResult {
    let req: UiFleetReportArgs = args("esp.ui_fleet_report", arguments)?;
    if let Some(path) = &req.out_file {
        for component in path.components() {
            if matches!(component, Component::ParentDir) {
                return Err(CallError(format!(
                    "refused out_file with '..': {}",
                    path.display()
                )));
            }
        }
        if let Ok(meta) = std::fs::symlink_metadata(path)
            && meta.file_type().is_symlink()
        {
            return Err(CallError(format!(
                "refused symlink out_file: {}",
                path.display()
            )));
        }
    }

    let shared = Arc::clone(&core.esp().shared);
    if req.refresh {
        let has_http = {
            let state = lock(&shared.state);
            !state.tunnels.is_empty() || !state.ui_targets.is_empty()
        };
        if has_http {
            let timeout = match req.timeout_ms {
                Some(ms) => Duration::from_millis(ms.clamp(50, 5_000)),
                None => Duration::from_millis(350),
            };
            let _ = refresh_ui_fleet_metrics(Arc::clone(&shared), timeout).await?;
        }
    }

    let boards: Vec<FleetReportBoard> = {
        let state = lock(&shared.state);
        let mut list = Vec::new();
        let mut covered_devices: BTreeSet<String> = BTreeSet::new();

        for (id, handle) in &state.tunnels {
            let st = handle.status();
            let key = format!("tunnel:{id}");
            let metrics = state.ui_metrics.get(&key).cloned();
            let serial_faults = state
                .watches
                .get(id)
                .map(|w| summarize_serial_faults(w.lines.iter().map(|r| r.line.as_str())))
                .filter(|sf| sf.count > 0);
            covered_devices.insert(id.clone());
            list.push(FleetReportBoard {
                key,
                label: id.clone(),
                link_kind: "hmcu".into(),
                url: Some(st.url.clone()),
                tunnel: Some(st),
                metrics,
                serial_faults,
                faulted: false,
                active_fault: None,
                active_fault_detail: None,
            });
        }

        for (id, target) in &state.ui_targets {
            let key = format!("direct:{id}");
            let metrics = state.ui_metrics.get(&key).cloned();
            list.push(FleetReportBoard {
                key,
                label: target.label.clone(),
                link_kind: "direct_ip".into(),
                url: Some(target.url.clone()),
                tunnel: None,
                metrics,
                serial_faults: None,
                faulted: false,
                active_fault: None,
                active_fault_detail: None,
            });
        }

        for (dev, slot) in &state.watches {
            if covered_devices.contains(dev) {
                continue;
            }
            let sf = summarize_serial_faults(slot.lines.iter().map(|r| r.line.as_str()));
            if sf.count > 0 {
                list.push(FleetReportBoard {
                    key: format!("watch:{dev}"),
                    label: dev.clone(),
                    link_kind: "serial_watch".into(),
                    url: None,
                    tunnel: None,
                    metrics: None,
                    serial_faults: Some(sf),
                    faulted: false,
                    active_fault: None,
                    active_fault_detail: None,
                });
            }
        }

        list
    };

    let report = build_fleet_report(boards);
    let markdown = render_fleet_report_markdown(&report);

    if let Some(out_path) = &req.out_file {
        let out_bg = out_path.clone();
        let md_bg = markdown.clone();
        tokio::task::spawn_blocking(move || {
            if let Some(parent) = out_bg.parent()
                && !parent.as_os_str().is_empty()
            {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(&out_bg, md_bg)
        })
        .await
        .map_err(|err| CallError(err.to_string()))?
        .map_err(|err| CallError(format!("writing fleet report: {err}")))?;
    }

    Ok(json!({
        "ok": true,
        "report": report,
        "markdown": markdown,
        "out_file": req.out_file,
    }))
}

#[derive(Deserialize)]
struct UiFleetControlArgs {
    #[serde(default)]
    target_keys: Vec<String>,
    #[serde(default)]
    camera_id: Option<String>,
    #[serde(default)]
    pipeline_id: Option<String>,
    #[serde(default)]
    ae: Option<bool>,
    #[serde(default)]
    exposure_us: Option<u32>,
    #[serde(default)]
    gain: Option<f64>,
    #[serde(default)]
    frame_rate: Option<u16>,
    #[serde(default)]
    dictionary: Option<String>,
    #[serde(default)]
    tag_size_mm: Option<u16>,
    #[serde(default)]
    enabled: Option<bool>,
    #[serde(default)]
    timeout_ms: Option<u64>,
}

async fn ui_fleet_control(core: &Core, arguments: Value) -> CallResult {
    let req: UiFleetControlArgs = args("esp.ui_fleet_control", arguments)?;
    let cam_patch = CameraSettingsPatch {
        ae_enable: req.ae,
        exposure_us: req.exposure_us,
        gain: req.gain,
        frame_rate: req.frame_rate,
    };
    let pipe_patch = PipelinePatch {
        dictionary: req.dictionary,
        tag_size_mm: req.tag_size_mm,
        enabled: req.enabled,
    };
    if cam_patch.is_empty() && pipe_patch.is_empty() {
        return Err(CallError(
            "esp.ui_fleet_control requires at least one camera or pipeline control parameter"
                .into(),
        ));
    }

    let timeout = match req.timeout_ms {
        Some(ms) => Duration::from_millis(ms.clamp(50, 5_000)),
        None => Duration::from_millis(500),
    };

    let shared = Arc::clone(&core.esp().shared);
    let available: BTreeMap<String, String> = {
        let state = lock(&shared.state);
        let mut map = BTreeMap::new();
        for (id, handle) in &state.tunnels {
            let st = handle.status();
            if st.running {
                map.insert(format!("tunnel:{id}"), st.url);
            }
        }
        for (id, target) in &state.ui_targets {
            map.insert(format!("direct:{id}"), target.url.clone());
        }
        map
    };

    let selected: Vec<(String, String)> = if req.target_keys.is_empty() {
        available.into_iter().collect()
    } else {
        let mut out = Vec::with_capacity(req.target_keys.len());
        let mut seen = BTreeSet::new();
        for key in &req.target_keys {
            if !seen.insert(key.clone()) {
                continue;
            }
            let url = available.get(key).cloned().ok_or_else(|| {
                CallError(format!("unknown or inactive Device UI target key {key:?}"))
            })?;
            out.push((key.clone(), url));
        }
        out
    };

    if selected.is_empty() {
        return Err(CallError(
            "no active HMCU tunnels or direct IP targets attached for control broadcast".into(),
        ));
    }

    let camera_id = req.camera_id;
    let pipeline_id = req.pipeline_id;
    let results: BTreeMap<String, DeviceControlResult> = tokio::task::spawn_blocking(move || {
        let mut handles = Vec::with_capacity(selected.len());
        for (key, url) in selected {
            let cid = camera_id.clone();
            let pid = pipeline_id.clone();
            let cp = (!cam_patch.is_empty()).then(|| cam_patch.clone());
            let pp = (!pipe_patch.is_empty()).then(|| pipe_patch.clone());
            handles.push(std::thread::spawn(move || {
                let res = apply_device_control(
                    &url,
                    cid.as_deref(),
                    cp.as_ref(),
                    pid.as_deref(),
                    pp.as_ref(),
                    timeout,
                );
                (key, url, res)
            }));
        }
        let mut map = BTreeMap::new();
        for h in handles {
            if let Ok((key, url, res)) = h.join() {
                match res {
                    Ok(ctrl) => {
                        map.insert(key, ctrl);
                    }
                    Err(err) => {
                        map.insert(
                            key,
                            DeviceControlResult {
                                url,
                                ok: false,
                                rtt_ms: 0.0,
                                camera_id: None,
                                camera_status: None,
                                camera_response: None,
                                pipeline_id: None,
                                pipeline_status: None,
                                pipeline_response: None,
                                error: Some(err.to_string()),
                            },
                        );
                    }
                }
            }
        }
        map
    })
    .await
    .map_err(|err| CallError(err.to_string()))?;

    let total = results.len();
    let succeeded = results.values().filter(|r| r.ok).count();
    let failed = total - succeeded;

    Ok(json!({
        "ok": failed == 0,
        "total": total,
        "succeeded": succeeded,
        "failed": failed,
        "results": results,
    }))
}

#[derive(Deserialize)]
struct UiFleetCalibrationArgs {
    #[serde(default)]
    target_keys: Vec<String>,
    #[serde(default)]
    camera_id: Option<String>,
    width: u16,
    height: u16,
    fx: f64,
    fy: f64,
    cx: f64,
    cy: f64,
    #[serde(default)]
    timeout_ms: Option<u64>,
}

async fn ui_fleet_calibration(core: &Core, arguments: Value) -> CallResult {
    let req: UiFleetCalibrationArgs = args("esp.ui_fleet_calibration", arguments)?;
    let payload = CameraCalibrationPayload {
        width: req.width,
        height: req.height,
        fx: req.fx,
        fy: req.fy,
        cx: req.cx,
        cy: req.cy,
    };
    payload
        .validate()
        .map_err(|err| CallError(err.to_string()))?;

    let timeout = match req.timeout_ms {
        Some(ms) => Duration::from_millis(ms.clamp(50, 5_000)),
        None => Duration::from_millis(500),
    };

    let shared = Arc::clone(&core.esp().shared);
    let available: BTreeMap<String, String> = {
        let state = lock(&shared.state);
        let mut map = BTreeMap::new();
        for (id, handle) in &state.tunnels {
            let st = handle.status();
            if st.running {
                map.insert(format!("tunnel:{id}"), st.url);
            }
        }
        for (id, target) in &state.ui_targets {
            map.insert(format!("direct:{id}"), target.url.clone());
        }
        map
    };

    let selected: Vec<(String, String)> = if req.target_keys.is_empty() {
        available.into_iter().collect()
    } else {
        let mut out = Vec::with_capacity(req.target_keys.len());
        let mut seen = BTreeSet::new();
        for key in &req.target_keys {
            if !seen.insert(key.clone()) {
                continue;
            }
            let url = available.get(key).cloned().ok_or_else(|| {
                CallError(format!("unknown or inactive Device UI target key {key:?}"))
            })?;
            out.push((key.clone(), url));
        }
        out
    };

    if selected.is_empty() {
        return Err(CallError(
            "no active HMCU tunnels or direct IP targets attached for calibration push".into(),
        ));
    }

    let camera_id = req.camera_id;
    let payload_bg = payload.clone();
    let results: BTreeMap<String, DeviceCalibrationResult> =
        tokio::task::spawn_blocking(move || {
            let mut handles = Vec::with_capacity(selected.len());
            for (key, url) in selected {
                let cid = camera_id.clone();
                let cal = payload_bg.clone();
                handles.push(std::thread::spawn(move || {
                    let res = put_device_calibration(&url, cid.as_deref(), &cal, timeout);
                    (key, url, res)
                }));
            }
            let mut map = BTreeMap::new();
            for h in handles {
                if let Ok((key, url, res)) = h.join() {
                    match res {
                        Ok(cal_res) => {
                            map.insert(key, cal_res);
                        }
                        Err(err) => {
                            map.insert(
                                key,
                                DeviceCalibrationResult {
                                    url,
                                    ok: false,
                                    rtt_ms: 0.0,
                                    camera_id: None,
                                    status: None,
                                    response: None,
                                    error: Some(err.to_string()),
                                },
                            );
                        }
                    }
                }
            }
            map
        })
        .await
        .map_err(|err| CallError(err.to_string()))?;

    let total = results.len();
    let succeeded = results.values().filter(|r| r.ok).count();
    let failed = total - succeeded;

    Ok(json!({
        "ok": failed == 0,
        "calibration": payload,
        "total": total,
        "succeeded": succeeded,
        "failed": failed,
        "results": results,
    }))
}

#[derive(Deserialize)]
struct UiFleetBenchArgs {
    #[serde(default)]
    target_keys: Vec<String>,
    #[serde(default)]
    samples: Option<usize>,
    #[serde(default)]
    interval_ms: Option<u64>,
    #[serde(default)]
    timeout_ms: Option<u64>,
    #[serde(default)]
    max_frame_ms: Option<f64>,
}

async fn ui_fleet_bench(core: &Core, arguments: Value) -> CallResult {
    let req: UiFleetBenchArgs = args("esp.ui_fleet_bench", arguments)?;
    let config = DeviceBenchConfig {
        samples: req.samples.unwrap_or(DEFAULT_BENCH_SAMPLES),
        interval_ms: req.interval_ms.unwrap_or(DEFAULT_BENCH_INTERVAL_MS),
        timeout_ms: req.timeout_ms.unwrap_or(DEFAULT_BENCH_TIMEOUT_MS),
        max_frame_ms: req.max_frame_ms,
    };
    config
        .validate()
        .map_err(|err| CallError(err.to_string()))?;

    let shared = Arc::clone(&core.esp().shared);
    let available: BTreeMap<String, String> = {
        let state = lock(&shared.state);
        let mut map = BTreeMap::new();
        for (id, handle) in &state.tunnels {
            let st = handle.status();
            if st.running {
                map.insert(format!("tunnel:{id}"), st.url);
            }
        }
        for (id, target) in &state.ui_targets {
            map.insert(format!("direct:{id}"), target.url.clone());
        }
        map
    };

    let selected: Vec<(String, String)> = if req.target_keys.is_empty() {
        available.into_iter().collect()
    } else {
        let mut out = Vec::with_capacity(req.target_keys.len());
        let mut seen = BTreeSet::new();
        for key in &req.target_keys {
            if !seen.insert(key.clone()) {
                continue;
            }
            let url = available.get(key).cloned().ok_or_else(|| {
                CallError(format!("unknown or inactive Device UI target key {key:?}"))
            })?;
            out.push((key.clone(), url));
        }
        out
    };

    if selected.is_empty() {
        return Err(CallError(
            "no active HMCU tunnels or direct IP targets attached for live benchmark".into(),
        ));
    }

    let cfg_bg = config.clone();
    let results: BTreeMap<String, DeviceBenchSummary> = tokio::task::spawn_blocking(move || {
        let mut handles = Vec::with_capacity(selected.len());
        for (key, url) in selected {
            let cfg = cfg_bg.clone();
            handles.push(std::thread::spawn(move || {
                let res = sample_device_bench(&url, &cfg);
                (key, url, cfg, res)
            }));
        }
        let mut map = BTreeMap::new();
        for h in handles {
            if let Ok((key, url, cfg, res)) = h.join() {
                match res {
                    Ok(summary) => {
                        map.insert(key, summary);
                    }
                    Err(err) => {
                        map.insert(
                            key,
                            DeviceBenchSummary {
                                url,
                                samples_requested: cfg.samples,
                                samples_ok: 0,
                                faulted_samples: 0,
                                passed: false,
                                max_frame_ms_ceiling: cfg.max_frame_ms,
                                det_avg_us: None,
                                det_p50_us: None,
                                det_p90_us: None,
                                det_p99_us: None,
                                det_max_us: None,
                                det_avg_ms: None,
                                det_p50_ms: None,
                                det_p90_ms: None,
                                det_p99_ms: None,
                                det_max_ms: None,
                                spike_ratio: None,
                                floor_fps: None,
                                avg_fps: None,
                                max_tags: None,
                                max_temp_c: None,
                                runtime: None,
                                last_fault: None,
                                failure_reason: Some(err.to_string()),
                            },
                        );
                    }
                }
            }
        }
        map
    })
    .await
    .map_err(|err| CallError(err.to_string()))?;

    let total = results.len();
    let passed = results.values().filter(|r| r.passed).count();
    let failed = total - passed;

    Ok(json!({
        "ok": failed == 0,
        "format": DEVICE_BENCH_FORMAT,
        "version": DEVICE_BENCH_VERSION,
        "config": config,
        "total": total,
        "passed": passed,
        "failed": failed,
        "results": results,
    }))
}

#[derive(Deserialize)]
struct UiFleetCaptureSnapshotArgs {
    #[serde(default)]
    target_keys: Vec<String>,
    #[serde(default)]
    camera_id: Option<String>,
    #[serde(default)]
    timeout_ms: Option<u64>,
    #[serde(default)]
    out_dir: Option<PathBuf>,
}

async fn ui_fleet_capture_snapshot(core: &Core, arguments: Value) -> CallResult {
    let req: UiFleetCaptureSnapshotArgs = args("esp.ui_fleet_capture_snapshot", arguments)?;
    let timeout_ms = req.timeout_ms.unwrap_or(DEFAULT_SNAPSHOT_TIMEOUT_MS);
    if !(50..=30_000).contains(&timeout_ms) {
        return Err(CallError(format!(
            "invalid timeout_ms {timeout_ms} (expected 50..=30000)"
        )));
    }
    if let Some(dir) = &req.out_dir {
        validate_safe_capture_out_dir(dir)?;
    }

    let shared = Arc::clone(&core.esp().shared);
    let available: BTreeMap<String, String> = {
        let state = lock(&shared.state);
        let mut map = BTreeMap::new();
        for (id, handle) in &state.tunnels {
            let st = handle.status();
            if st.running {
                map.insert(format!("tunnel:{id}"), st.url);
            }
        }
        for (id, target) in &state.ui_targets {
            map.insert(format!("direct:{id}"), target.url.clone());
        }
        map
    };

    let selected: Vec<(String, String)> = if req.target_keys.is_empty() {
        available.into_iter().collect()
    } else {
        let mut out = Vec::with_capacity(req.target_keys.len());
        let mut seen = BTreeSet::new();
        for key in &req.target_keys {
            if !seen.insert(key.clone()) {
                continue;
            }
            let url = available.get(key).cloned().ok_or_else(|| {
                CallError(format!("unknown or inactive Device UI target key {key:?}"))
            })?;
            out.push((key.clone(), url));
        }
        out
    };

    if selected.is_empty() {
        return Err(CallError(
            "no active HMCU tunnels or direct IP targets attached for snapshot capture".into(),
        ));
    }

    let camera_id = req.camera_id;
    let out_dir_bg = req.out_dir.clone();
    let results: BTreeMap<String, Value> = tokio::task::spawn_blocking(move || {
        let mut handles = Vec::with_capacity(selected.len());
        for (key, url) in selected {
            let cid = camera_id.clone();
            let out_dir_opt = out_dir_bg.clone();
            handles.push(std::thread::spawn(move || {
                let res = fetch_device_snapshot(&url, cid.as_deref(), timeout_ms).and_then(
                    |bundle| {
                        let exported = match &out_dir_opt {
                            Some(dir) => {
                                let slug = slug_for_device_url(&key);
                                Some(write_device_snapshot_bundle(dir, &slug, &bundle)?)
                            }
                            None => None,
                        };
                        Ok((bundle, exported))
                    },
                );
                (key, url, res)
            }));
        }
        let mut map = BTreeMap::new();
        for h in handles {
            if let Ok((key, url, res)) = h.join() {
                match res {
                    Ok((bundle, exported)) => {
                        let (jpg_path, json_path) = match exported {
                            Some((j, m)) => (Some(j), Some(m)),
                            None => (None, None),
                        };
                        let data_url = bundle.jpeg_data_url();
                        map.insert(
                            key,
                            json!({
                                "url": bundle.url,
                                "ok": true,
                                "camera_id": bundle.camera_id,
                                "jpeg_bytes": bundle.jpeg_bytes,
                                "jpeg_sha256": bundle.jpeg_sha256,
                                "jpeg_data_url": data_url,
                                "rtt_ms": bundle.rtt_ms,
                                "tags_detected": bundle.metrics.tags_detected,
                                "fps": bundle.metrics.fps,
                                "det_max_ms": bundle.metrics.det_max_us.map(|u| ((u as f64 / 1000.0) * 100.0).round() / 100.0),
                                "fault": bundle.metrics.fault,
                                "fault_detail": bundle.metrics.fault_detail,
                                "jpg_path": jpg_path,
                                "json_path": json_path,
                            }),
                        );
                    }
                    Err(err) => {
                        map.insert(
                            key,
                            json!({
                                "url": url,
                                "ok": false,
                                "error": err.to_string(),
                            }),
                        );
                    }
                }
            }
        }
        map
    })
    .await
    .map_err(|err| CallError(err.to_string()))?;

    let total = results.len();
    let succeeded = results
        .values()
        .filter(|v| v["ok"].as_bool() == Some(true))
        .count();
    let failed = total - succeeded;

    Ok(json!({
        "ok": failed == 0,
        "format": DEVICE_SNAPSHOT_FORMAT,
        "version": DEVICE_SNAPSHOT_VERSION,
        "total": total,
        "succeeded": succeeded,
        "failed": failed,
        "out_dir": req.out_dir,
        "results": results,
    }))
}

#[derive(Deserialize)]
struct UiFleetSmokeArgs {
    #[serde(default)]
    target_keys: Vec<String>,
    #[serde(default)]
    timeout_ms: Option<u64>,
}

async fn ui_fleet_smoke(core: &Core, arguments: Value) -> CallResult {
    let req: UiFleetSmokeArgs = args("esp.ui_fleet_smoke", arguments)?;
    let timeout_ms = req.timeout_ms.unwrap_or(DEFAULT_UI_SMOKE_TIMEOUT_MS);
    if !(50..=30_000).contains(&timeout_ms) {
        return Err(CallError(format!(
            "invalid timeout_ms {timeout_ms} (expected 50..=30000)"
        )));
    }

    let shared = Arc::clone(&core.esp().shared);
    let available: BTreeMap<String, String> = {
        let state = lock(&shared.state);
        let mut map = BTreeMap::new();
        for (id, handle) in &state.tunnels {
            let st = handle.status();
            if st.running {
                map.insert(format!("tunnel:{id}"), st.url);
            }
        }
        for (id, target) in &state.ui_targets {
            map.insert(format!("direct:{id}"), target.url.clone());
        }
        map
    };

    let selected: Vec<(String, String)> = if req.target_keys.is_empty() {
        available.into_iter().collect()
    } else {
        let mut out = Vec::with_capacity(req.target_keys.len());
        let mut seen = BTreeSet::new();
        for key in &req.target_keys {
            if !seen.insert(key.clone()) {
                continue;
            }
            let url = available.get(key).cloned().ok_or_else(|| {
                CallError(format!("unknown or inactive Device UI target key {key:?}"))
            })?;
            out.push((key.clone(), url));
        }
        out
    };

    if selected.is_empty() {
        return Err(CallError(
            "no active HMCU tunnels or direct IP targets attached for UI smoke check".into(),
        ));
    }

    let results: BTreeMap<String, DeviceUiSmokeResult> = tokio::task::spawn_blocking(move || {
        let mut handles = Vec::with_capacity(selected.len());
        for (key, url) in selected {
            handles.push(std::thread::spawn(move || {
                let res = run_device_ui_smoke(&url, timeout_ms);
                (key, url, res)
            }));
        }
        let mut map = BTreeMap::new();
        for h in handles {
            if let Ok((key, url, res)) = h.join() {
                match res {
                    Ok(smoke) => {
                        map.insert(key, smoke);
                    }
                    Err(err) => {
                        map.insert(
                            key,
                            DeviceUiSmokeResult {
                                url,
                                passed: false,
                                index_ok: false,
                                index_bytes: 0,
                                index_gzip: false,
                                browser_hdr_bytes: 0,
                                browser_hdr_rtt_ms: 0.0,
                                api_ok_count: 0,
                                api_total: 5,
                                preview_ok: false,
                                preview_jpeg_bytes: None,
                                concurrent_4_ok: false,
                                camera_id: None,
                                fault: None,
                                fault_detail: None,
                                failures: vec![err.to_string()],
                            },
                        );
                    }
                }
            }
        }
        map
    })
    .await
    .map_err(|err| CallError(err.to_string()))?;

    let total = results.len();
    let passed = results.values().filter(|r| r.passed).count();
    let failed = total - passed;

    Ok(json!({
        "ok": failed == 0,
        "format": DEVICE_UI_SMOKE_FORMAT,
        "version": DEVICE_UI_SMOKE_VERSION,
        "total": total,
        "passed": passed,
        "failed": failed,
        "results": results,
    }))
}

#[derive(Deserialize)]
struct UiFleetWatchTickArgs {
    #[serde(default)]
    target_keys: Vec<String>,
    #[serde(default)]
    timeout_ms: Option<u64>,
    #[serde(default)]
    max_frame_ms: Option<f64>,
}

async fn ui_fleet_watch_tick(core: &Core, arguments: Value) -> CallResult {
    let req: UiFleetWatchTickArgs = args("esp.ui_fleet_watch_tick", arguments)?;
    let timeout_ms = req.timeout_ms.unwrap_or(DEFAULT_UI_WATCH_TIMEOUT_MS);
    if !(50..=30_000).contains(&timeout_ms) {
        return Err(CallError(format!(
            "invalid timeout_ms {timeout_ms} (expected 50..=30000)"
        )));
    }
    if let Some(ceil) = req.max_frame_ms
        && (!ceil.is_finite() || ceil <= 0.0)
    {
        return Err(CallError(format!(
            "invalid max_frame_ms {ceil} (expected finite value > 0.0)"
        )));
    }

    let shared = Arc::clone(&core.esp().shared);
    let available: BTreeMap<String, String> = {
        let state = lock(&shared.state);
        let mut map = BTreeMap::new();
        for (id, handle) in &state.tunnels {
            let st = handle.status();
            if st.running {
                map.insert(format!("tunnel:{id}"), st.url);
            }
        }
        for (id, target) in &state.ui_targets {
            map.insert(format!("direct:{id}"), target.url.clone());
        }
        map
    };

    let selected: Vec<(String, String)> = if req.target_keys.is_empty() {
        available.into_iter().collect()
    } else {
        let mut out = Vec::with_capacity(req.target_keys.len());
        let mut seen = BTreeSet::new();
        for key in &req.target_keys {
            if !seen.insert(key.clone()) {
                continue;
            }
            let url = available.get(key).cloned().ok_or_else(|| {
                CallError(format!("unknown or inactive Device UI target key {key:?}"))
            })?;
            out.push((key.clone(), url));
        }
        out
    };

    if selected.is_empty() {
        return Err(CallError(
            "no active HMCU tunnels or direct IP targets attached for watch tick".into(),
        ));
    }

    let max_frame_ms = req.max_frame_ms;
    let ticks: BTreeMap<String, DeviceWatchTick> = tokio::task::spawn_blocking(move || {
        let mut handles = Vec::with_capacity(selected.len());
        for (key, url) in selected {
            handles.push(std::thread::spawn(move || {
                let res = poll_device_watch_tick(&url, timeout_ms, max_frame_ms);
                (key, url, res)
            }));
        }
        let mut map = BTreeMap::new();
        for h in handles {
            if let Ok((key, url, res)) = h.join() {
                match res {
                    Ok(tick) => {
                        map.insert(key, tick);
                    }
                    Err(err) => {
                        map.insert(
                            key,
                            DeviceWatchTick {
                                url,
                                device: None,
                                fps: None,
                                det_p50_ms: None,
                                det_max_ms: None,
                                tags_detected: None,
                                tag_ids: Vec::new(),
                                temp_c: None,
                                fault: None,
                                fault_detail: None,
                                max_breached: false,
                                ok: false,
                                error: Some(err.to_string()),
                            },
                        );
                    }
                }
            }
        }
        map
    })
    .await
    .map_err(|err| CallError(err.to_string()))?;

    let total = ticks.len();
    let fault_count = ticks
        .values()
        .filter(|t| !t.ok || t.fault.is_some())
        .count();
    let max_breach_count = ticks.values().filter(|t| t.max_breached).count();
    let ok_count = total - fault_count;

    Ok(json!({
        "ok": fault_count == 0 && max_breach_count == 0,
        "format": DEVICE_UI_WATCH_FORMAT,
        "version": DEVICE_UI_WATCH_VERSION,
        "total": total,
        "ok_count": ok_count,
        "fault_count": fault_count,
        "max_breach_count": max_breach_count,
        "max_frame_ms": max_frame_ms,
        "ticks": ticks,
    }))
}

#[derive(Deserialize)]
struct UiFleetCalibrationReadArgs {
    #[serde(default)]
    target_keys: Vec<String>,
    #[serde(default)]
    camera_id: Option<String>,
    #[serde(default)]
    timeout_ms: Option<u64>,
}

async fn ui_fleet_calibration_read(core: &Core, arguments: Value) -> CallResult {
    let req: UiFleetCalibrationReadArgs = args("esp.ui_fleet_calibration_read", arguments)?;
    let timeout_ms = req.timeout_ms.unwrap_or(1_500);
    if !(50..=30_000).contains(&timeout_ms) {
        return Err(CallError(format!(
            "invalid timeout_ms {timeout_ms} (expected 50..=30000)"
        )));
    }

    let shared = Arc::clone(&core.esp().shared);
    let available: BTreeMap<String, String> = {
        let state = lock(&shared.state);
        let mut map = BTreeMap::new();
        for (id, handle) in &state.tunnels {
            let st = handle.status();
            if st.running {
                map.insert(format!("tunnel:{id}"), st.url);
            }
        }
        for (id, target) in &state.ui_targets {
            map.insert(format!("direct:{id}"), target.url.clone());
        }
        map
    };

    let selected: Vec<(String, String)> = if req.target_keys.is_empty() {
        available.into_iter().collect()
    } else {
        let mut out = Vec::with_capacity(req.target_keys.len());
        let mut seen = BTreeSet::new();
        for key in &req.target_keys {
            if !seen.insert(key.clone()) {
                continue;
            }
            let url = available.get(key).cloned().ok_or_else(|| {
                CallError(format!("unknown or inactive Device UI target key {key:?}"))
            })?;
            out.push((key.clone(), url));
        }
        out
    };

    if selected.is_empty() {
        return Err(CallError(
            "no active HMCU tunnels or direct IP targets attached for calibration read".into(),
        ));
    }

    let camera_id = req.camera_id;
    let results: BTreeMap<String, DeviceCalibrationRead> = tokio::task::spawn_blocking(move || {
        let mut handles = Vec::with_capacity(selected.len());
        for (key, url) in selected {
            let cid = camera_id.clone();
            handles.push(std::thread::spawn(move || {
                let res = fetch_device_calibration(&url, cid.as_deref(), timeout_ms);
                (key, url, res)
            }));
        }
        let mut map = BTreeMap::new();
        for h in handles {
            if let Ok((key, url, res)) = h.join() {
                match res {
                    Ok(read) => {
                        map.insert(key, read);
                    }
                    Err(err) => {
                        map.insert(
                            key,
                            DeviceCalibrationRead {
                                url,
                                camera_id: None,
                                width: None,
                                height: None,
                                fx: None,
                                fy: None,
                                cx: None,
                                cy: None,
                                hfov_deg: None,
                                ok: false,
                                error: Some(err.to_string()),
                            },
                        );
                    }
                }
            }
        }
        map
    })
    .await
    .map_err(|err| CallError(err.to_string()))?;

    let total = results.len();
    let succeeded = results.values().filter(|r| r.ok).count();
    let failed = total - succeeded;

    Ok(json!({
        "ok": failed == 0,
        "total": total,
        "succeeded": succeeded,
        "failed": failed,
        "results": results,
    }))
}

#[derive(Deserialize)]
struct UiFleetRecordArgs {
    #[serde(default)]
    target_keys: Vec<String>,
    #[serde(default)]
    frames: Option<usize>,
    #[serde(default)]
    interval_ms: Option<u64>,
    #[serde(default)]
    timeout_ms: Option<u64>,
    #[serde(default)]
    max_skew_pct: Option<f64>,
    #[serde(default)]
    max_jitter_px: Option<f64>,
    #[serde(default)]
    max_pose_flips: Option<usize>,
    #[serde(default)]
    out_dir: Option<PathBuf>,
}

async fn ui_fleet_record(core: &Core, arguments: Value) -> CallResult {
    let req: UiFleetRecordArgs = args("esp.ui_fleet_record", arguments)?;
    let config = RecordCaptureConfig {
        frames: req.frames.unwrap_or(DEFAULT_RECORD_FRAMES),
        interval_ms: req.interval_ms.unwrap_or(DEFAULT_RECORD_INTERVAL_MS),
        timeout_ms: req.timeout_ms.unwrap_or(DEFAULT_RECORD_TIMEOUT_MS),
        max_skew_pct: req.max_skew_pct,
        max_jitter_px: req.max_jitter_px,
        max_pose_flips: req.max_pose_flips,
    };
    config
        .validate()
        .map_err(|err| CallError(err.to_string()))?;
    if let Some(dir) = &req.out_dir {
        validate_safe_capture_out_dir(dir)?;
    }

    let shared = Arc::clone(&core.esp().shared);
    let available: BTreeMap<String, String> = {
        let state = lock(&shared.state);
        let mut map = BTreeMap::new();
        for (id, handle) in &state.tunnels {
            let st = handle.status();
            if st.running {
                map.insert(format!("tunnel:{id}"), st.url);
            }
        }
        for (id, target) in &state.ui_targets {
            map.insert(format!("direct:{id}"), target.url.clone());
        }
        map
    };

    let selected: Vec<(String, String)> = if req.target_keys.is_empty() {
        available.into_iter().collect()
    } else {
        let mut out = Vec::with_capacity(req.target_keys.len());
        let mut seen = BTreeSet::new();
        for key in &req.target_keys {
            if !seen.insert(key.clone()) {
                continue;
            }
            let url = available.get(key).cloned().ok_or_else(|| {
                CallError(format!("unknown or inactive Device UI target key {key:?}"))
            })?;
            out.push((key.clone(), url));
        }
        out
    };

    if selected.is_empty() {
        return Err(CallError(
            "no active HMCU tunnels or direct IP targets attached for quad stability audit".into(),
        ));
    }

    let cfg_bg = config.clone();
    let out_dir_bg = req.out_dir.clone();
    let multi = selected.len() > 1;
    let results: BTreeMap<String, RecordedSequenceSummary> =
        tokio::task::spawn_blocking(move || {
            let mut handles = Vec::with_capacity(selected.len());
            for (key, url) in selected {
                let cfg = cfg_bg.clone();
                let out_dir_opt = out_dir_bg.clone();
                handles.push(std::thread::spawn(move || {
                    let res = record_device_sequence(&url, &cfg).and_then(|bundle| {
                        if let Some(root) = &out_dir_opt {
                            let dest = if multi {
                                root.join(slug_for_device_url(&key))
                            } else {
                                root.clone()
                            };
                            write_recorded_sequence_bundle(&dest, &bundle)?;
                        }
                        Ok(bundle.summary)
                    });
                    (key, url, cfg, res)
                }));
            }
            let mut map = BTreeMap::new();
            for h in handles {
                if let Ok((key, url, cfg, res)) = h.join() {
                    match res {
                        Ok(summary) => {
                            map.insert(key, summary);
                        }
                        Err(err) => {
                            map.insert(
                                key,
                                RecordedSequenceSummary {
                                    format: DEVICE_RECORD_FORMAT.into(),
                                    version: DEVICE_RECORD_VERSION,
                                    url,
                                    frames_requested: cfg.frames,
                                    frames_ok: 0,
                                    unique_tag_ids: Vec::new(),
                                    total_detections: 0,
                                    corner_jitter_px: None,
                                    opp_side_skew_pct: None,
                                    pose_flip_count: 0,
                                    pose_pairs_checked: 0,
                                    jpeg_bytes: None,
                                    passed: false,
                                    failures: vec![err.to_string()],
                                },
                            );
                        }
                    }
                }
            }
            map
        })
        .await
        .map_err(|err| CallError(err.to_string()))?;

    let total = results.len();
    let passed = results.values().filter(|r| r.passed).count();
    let failed = total - passed;

    Ok(json!({
        "ok": failed == 0,
        "format": DEVICE_RECORD_FORMAT,
        "version": DEVICE_RECORD_VERSION,
        "config": config,
        "out_dir": req.out_dir,
        "total": total,
        "passed": passed,
        "failed": failed,
        "results": results,
    }))
}

#[derive(Deserialize)]
struct ReleaseVerifyBundleArgs {
    seal: PathBuf,
    #[serde(default)]
    bundle_dir: Option<PathBuf>,
    #[serde(default)]
    expected_root: Option<String>,
}

async fn run_release_verify_bundle(arguments: Value) -> CallResult {
    let req: ReleaseVerifyBundleArgs = args("esp.release_verify_bundle", arguments)?;
    if req.seal.as_os_str().is_empty()
        || req
            .seal
            .components()
            .any(|c| matches!(c, Component::ParentDir))
    {
        return Err(CallError(
            "esp.release_verify_bundle: invalid seal path (empty or contains `..`)".into(),
        ));
    }
    if let Some(dir) = &req.bundle_dir
        && (dir.as_os_str().is_empty()
            || dir.components().any(|c| matches!(c, Component::ParentDir)))
    {
        return Err(CallError(
            "esp.release_verify_bundle: invalid bundle_dir path (empty or contains `..`)".into(),
        ));
    }
    let bundle_dir = match req.bundle_dir {
        Some(dir) => dir,
        None => match req.seal.parent() {
            Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
            _ => PathBuf::from("."),
        },
    };
    let seal_path = req.seal;
    let expected_root = req.expected_root;

    let verification = tokio::task::spawn_blocking(move || {
        verify_release_merkle_seal(&seal_path, &bundle_dir, expected_root.as_deref())
    })
    .await
    .map_err(|err| CallError(err.to_string()))?
    .map_err(CallError)?;

    let table = render_release_seal_table(&verification);
    Ok(json!({
        "ok": verification.verified,
        "format": RELEASE_SEAL_VERIFY_FORMAT,
        "version": RELEASE_SEAL_VERIFY_VERSION,
        "verification": verification,
        "table": table,
    }))
}

async fn run_release_preflight(arguments: Value) -> CallResult {
    let req: ReleaseVerifyBundleArgs = args("esp.release_preflight", arguments)?;
    if req.seal.as_os_str().is_empty()
        || req
            .seal
            .components()
            .any(|c| matches!(c, Component::ParentDir))
    {
        return Err(CallError(
            "esp.release_preflight: invalid seal path (empty or contains `..`)".into(),
        ));
    }
    if let Some(dir) = &req.bundle_dir
        && (dir.as_os_str().is_empty()
            || dir.components().any(|c| matches!(c, Component::ParentDir)))
    {
        return Err(CallError(
            "esp.release_preflight: invalid bundle_dir path (empty or contains `..`)".into(),
        ));
    }
    let bundle_dir = match req.bundle_dir {
        Some(dir) => dir,
        None => match req.seal.parent() {
            Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
            _ => PathBuf::from("."),
        },
    };
    let seal_path = req.seal;
    let expected_root = req.expected_root;

    let preflight = tokio::task::spawn_blocking(move || {
        preflight_release_bundle(&seal_path, &bundle_dir, expected_root.as_deref())
    })
    .await
    .map_err(|err| CallError(err.to_string()))?
    .map_err(CallError)?;

    let table = render_release_preflight_table(&preflight);
    Ok(json!({
        "ok": preflight.pass && preflight.verified,
        "format": RELEASE_PREFLIGHT_FORMAT,
        "version": RELEASE_PREFLIGHT_VERSION,
        "preflight": preflight,
        "table": table,
    }))
}

#[derive(Deserialize)]
struct UiDoctorArgs {
    #[serde(default)]
    target_keys: Vec<String>,
    #[serde(default)]
    urls: Vec<String>,
    #[serde(default)]
    discover: bool,
    #[serde(default)]
    frames: Option<usize>,
    #[serde(default)]
    interval_ms: Option<u64>,
    #[serde(default)]
    timeout_ms: Option<u64>,
    #[serde(default)]
    camera_id: Option<String>,
    #[serde(default)]
    max_jitter_px: Option<f64>,
    #[serde(default)]
    max_skew_pct: Option<f64>,
    #[serde(default)]
    max_pose_flips: Option<usize>,
}

async fn ui_doctor(core: &Core, arguments: Value) -> CallResult {
    let req: UiDoctorArgs = args("esp.ui_doctor", arguments)?;
    let opts = UiDoctorOptions {
        frames: req.frames.unwrap_or(DEFAULT_DOCTOR_FRAMES),
        interval_ms: req.interval_ms.unwrap_or(DEFAULT_DOCTOR_INTERVAL_MS),
        timeout_ms: req.timeout_ms.unwrap_or(DEFAULT_DOCTOR_TIMEOUT_MS),
        camera_id: req.camera_id,
        max_jitter_px: Some(req.max_jitter_px.unwrap_or(DEFAULT_DOCTOR_MAX_JITTER_PX)),
        max_skew_pct: Some(req.max_skew_pct.unwrap_or(DEFAULT_DOCTOR_MAX_SKEW_PCT)),
        max_pose_flips: Some(req.max_pose_flips.unwrap_or(DEFAULT_DOCTOR_MAX_POSE_FLIPS)),
    };
    opts.validate().map_err(|err| CallError(err.to_string()))?;

    let shared = Arc::clone(&core.esp().shared);
    let available: BTreeMap<String, String> = {
        let state = lock(&shared.state);
        let mut map = BTreeMap::new();
        for (id, handle) in &state.tunnels {
            let st = handle.status();
            if st.running {
                map.insert(format!("tunnel:{id}"), st.url);
            }
        }
        for (id, target) in &state.ui_targets {
            map.insert(format!("direct:{id}"), target.url.clone());
        }
        map
    };

    let mut selected: Vec<(String, String)> = Vec::new();
    let mut seen_urls: BTreeSet<String> = BTreeSet::new();

    if !req.target_keys.is_empty() {
        let mut seen_keys = BTreeSet::new();
        for key in &req.target_keys {
            if !seen_keys.insert(key.clone()) {
                continue;
            }
            let url = available.get(key).cloned().ok_or_else(|| {
                CallError(format!("unknown or inactive Device UI target key {key:?}"))
            })?;
            seen_urls.insert(url.clone());
            selected.push((key.clone(), url));
        }
    } else if req.urls.is_empty() && !req.discover {
        for (key, url) in available {
            if seen_urls.insert(url.clone()) {
                selected.push((key, url));
            }
        }
    }

    for raw_url in &req.urls {
        let valid =
            validate_direct_device_http_url(raw_url).map_err(|err| CallError(err.to_string()))?;
        if seen_urls.insert(valid.normalized_url.clone()) {
            selected.push((valid.normalized_url.clone(), valid.normalized_url));
        }
    }

    let discover_flag = req.discover;
    let opts_bg = opts.clone();
    let (results, markdown): (BTreeMap<String, UiDoctorReport>, String) =
        tokio::task::spawn_blocking(move || -> Result<_, CallError> {
            let mut targets = selected;
            if discover_flag {
                let disc_cfg = UiNetDiscoverConfig {
                    timeout: Duration::from_millis(
                        opts_bg
                            .timeout_ms
                            .min(DEFAULT_HTTP_DISCOVER_TIMEOUT.as_millis() as u64),
                    ),
                    ..UiNetDiscoverConfig::default()
                };
                let disc = discover_ui_net_endpoints(&SystemNetInterfaceSource, &disc_cfg)
                    .map_err(|err| CallError(err.to_string()))?;
                for ep in disc.endpoints {
                    if seen_urls.insert(ep.url.clone()) {
                        targets.push((ep.url.clone(), ep.url));
                    }
                }
            }
            if targets.is_empty() {
                return Err(CallError(
                    "no active Device UI targets or discovered endpoints for ui-doctor".into(),
                ));
            }

            let mut handles = Vec::with_capacity(targets.len());
            for (key, url) in targets {
                let o = opts_bg.clone();
                handles.push(std::thread::spawn(move || {
                    let res = run_ui_doctor(&url, &o);
                    (key, url, res)
                }));
            }
            let mut map = BTreeMap::new();
            for h in handles {
                let (key, url, res) = h
                    .join()
                    .map_err(|_| CallError("ui-doctor worker thread panicked".into()))?;
                let report = res.map_err(|err| CallError(format!("{url}: {err}")))?;
                map.insert(key, report);
            }
            let rows: Vec<(String, &UiDoctorReport)> =
                map.iter().map(|(k, r)| (k.clone(), r)).collect();
            let md = render_fleet_doctor_table(&rows);
            Ok((map, md))
        })
        .await
        .map_err(|err| CallError(err.to_string()))??;

    let total = results.len();
    let passed = results.values().filter(|r| r.passed).count();
    let failed = total - passed;

    Ok(json!({
        "ok": failed == 0 && total > 0,
        "format": DEVICE_UI_DOCTOR_FORMAT,
        "version": DEVICE_UI_DOCTOR_VERSION,
        "options": opts,
        "total": total,
        "passed": passed,
        "failed": failed,
        "results": results,
        "markdown": markdown,
    }))
}

#[derive(Deserialize)]
struct UiExportGatesArgs {
    #[serde(default)]
    out_dir: Option<PathBuf>,
    #[serde(default)]
    target_keys: Vec<String>,
    #[serde(default)]
    urls: Vec<String>,
    #[serde(default)]
    discover: bool,
    #[serde(default)]
    transport: Option<String>,
    #[serde(default)]
    frames: Option<usize>,
    #[serde(default)]
    interval_ms: Option<u64>,
    #[serde(default)]
    timeout_ms: Option<u64>,
    #[serde(default)]
    camera_id: Option<String>,
    #[serde(default)]
    max_jitter_px: Option<f64>,
    #[serde(default)]
    max_skew_pct: Option<f64>,
    #[serde(default)]
    max_pose_flips: Option<usize>,
}

async fn ui_export_gates(core: &Core, arguments: Value) -> CallResult {
    let req: UiExportGatesArgs = args("esp.ui_export_gates", arguments)?;
    let out_dir = match req.out_dir {
        Some(dir) => {
            validate_safe_capture_out_dir(&dir)?;
            dir
        }
        None => core
            .dirs()
            .map(|d| {
                d.state
                    .join("esp-gaia-gates")
                    .join(format!("gates-{}", now_ms()))
            })
            .ok_or_else(|| {
                CallError("esp.ui_export_gates: out_dir is required when state dir is unset".into())
            })?,
    };
    let transport = match req.transport.as_deref() {
        Some(raw) => LinkTransportKind::parse(raw).map_err(|err| CallError(err.to_string()))?,
        None => LinkTransportKind::Ethernet,
    };
    let doctor = UiDoctorOptions {
        frames: req.frames.unwrap_or(DEFAULT_DOCTOR_FRAMES),
        interval_ms: req.interval_ms.unwrap_or(DEFAULT_DOCTOR_INTERVAL_MS),
        timeout_ms: req.timeout_ms.unwrap_or(DEFAULT_DOCTOR_TIMEOUT_MS),
        camera_id: req.camera_id,
        max_jitter_px: Some(req.max_jitter_px.unwrap_or(DEFAULT_DOCTOR_MAX_JITTER_PX)),
        max_skew_pct: Some(req.max_skew_pct.unwrap_or(DEFAULT_DOCTOR_MAX_SKEW_PCT)),
        max_pose_flips: Some(req.max_pose_flips.unwrap_or(DEFAULT_DOCTOR_MAX_POSE_FLIPS)),
    };
    doctor
        .validate()
        .map_err(|err| CallError(err.to_string()))?;

    let shared = Arc::clone(&core.esp().shared);
    let available: BTreeMap<String, String> = {
        let state = lock(&shared.state);
        let mut map = BTreeMap::new();
        for (id, handle) in &state.tunnels {
            let st = handle.status();
            if st.running {
                map.insert(format!("tunnel:{id}"), st.url);
            }
        }
        for (id, target) in &state.ui_targets {
            map.insert(format!("direct:{id}"), target.url.clone());
        }
        map
    };

    let mut selected: Vec<(String, String)> = Vec::new();
    let mut seen_urls: BTreeSet<String> = BTreeSet::new();

    if !req.target_keys.is_empty() {
        let mut seen_keys = BTreeSet::new();
        for key in &req.target_keys {
            if !seen_keys.insert(key.clone()) {
                continue;
            }
            let url = available.get(key).cloned().ok_or_else(|| {
                CallError(format!("unknown or inactive Device UI target key {key:?}"))
            })?;
            seen_urls.insert(url.clone());
            selected.push((key.clone(), url));
        }
    } else if req.urls.is_empty() && !req.discover {
        for (key, url) in available {
            if seen_urls.insert(url.clone()) {
                selected.push((key, url));
            }
        }
    }

    for raw_url in &req.urls {
        let valid =
            validate_direct_device_http_url(raw_url).map_err(|err| CallError(err.to_string()))?;
        if seen_urls.insert(valid.normalized_url.clone()) {
            let label = slug_for_device_url(&valid.normalized_url);
            selected.push((label, valid.normalized_url));
        }
    }

    let discover_flag = req.discover;
    let cfg = UiGatesExportConfig { transport, doctor };
    let summary = tokio::task::spawn_blocking(move || -> Result<_, CallError> {
        let mut targets = selected;
        if discover_flag {
            let disc_cfg = UiNetDiscoverConfig {
                timeout: Duration::from_millis(
                    cfg.doctor
                        .timeout_ms
                        .min(DEFAULT_HTTP_DISCOVER_TIMEOUT.as_millis() as u64),
                ),
                ..UiNetDiscoverConfig::default()
            };
            let disc = discover_ui_net_endpoints(&SystemNetInterfaceSource, &disc_cfg)
                .map_err(|err| CallError(err.to_string()))?;
            for ep in disc.endpoints {
                if seen_urls.insert(ep.url.clone()) {
                    let label = slug_for_device_url(&ep.url);
                    targets.push((label, ep.url));
                }
            }
        }
        export_ui_gates(&targets, &out_dir, &cfg).map_err(|err| CallError(err.to_string()))
    })
    .await
    .map_err(|err| CallError(err.to_string()))??;

    let ok = summary.failed == 0 && summary.total > 0;
    let mut doc = serde_json::to_value(&summary).map_err(|err| CallError(err.to_string()))?;
    if let Some(obj) = doc.as_object_mut() {
        obj.insert("ok".into(), Value::Bool(ok));
    }
    Ok(doc)
}

#[derive(Deserialize)]
struct UiBenchDiffArgs {
    #[serde(default)]
    before: Option<PathBuf>,
    #[serde(default)]
    after: Option<PathBuf>,
    #[serde(default)]
    before_json: Option<Value>,
    #[serde(default)]
    after_json: Option<Value>,
    #[serde(default)]
    max_latency_regression_pct: Option<f64>,
    #[serde(default)]
    max_fps_drop_pct: Option<f64>,
    #[serde(default)]
    max_jitter_regression_pct: Option<f64>,
    #[serde(default)]
    max_jitter_regression_px: Option<f64>,
}

async fn ui_bench_diff(arguments: Value) -> CallResult {
    let req: UiBenchDiffArgs = args("esp.ui_bench_diff", arguments)?;
    let cfg = UiBenchDiffConfig {
        max_latency_regression_pct: req
            .max_latency_regression_pct
            .unwrap_or(DEFAULT_MAX_LATENCY_REGRESSION_PCT),
        max_fps_drop_pct: req.max_fps_drop_pct.unwrap_or(DEFAULT_MAX_FPS_DROP_PCT),
        max_jitter_regression_pct: req
            .max_jitter_regression_pct
            .unwrap_or(DEFAULT_MAX_JITTER_REGRESSION_PCT),
        max_jitter_regression_px: req
            .max_jitter_regression_px
            .unwrap_or(DEFAULT_MAX_JITTER_REGRESSION_PX),
    };
    cfg.validate().map_err(|err| CallError(err.to_string()))?;

    let report = match (req.before_json, req.after_json, req.before, req.after) {
        (Some(before_val), Some(after_val), None, None) => tokio::task::spawn_blocking(move || {
            compare_ui_doctor_reports(&before_val, &after_val, &cfg)
        })
        .await
        .map_err(|err| CallError(err.to_string()))?
        .map_err(|err| CallError(err.to_string()))?,
        (None, None, Some(before), Some(after)) => {
            for (label, path) in [("before", &before), ("after", &after)] {
                if path.as_os_str().is_empty()
                    || path.components().any(|c| matches!(c, Component::ParentDir))
                {
                    return Err(CallError(format!(
                        "esp.ui_bench_diff: invalid {label} path (empty or contains `..`)"
                    )));
                }
            }
            tokio::task::spawn_blocking(move || compare_ui_doctor_paths(&before, &after, &cfg))
                .await
                .map_err(|err| CallError(err.to_string()))?
                .map_err(|err| CallError(err.to_string()))?
        }
        _ => {
            return Err(CallError(
                "esp.ui_bench_diff requires either (`before`, `after`) paths or (`before_json`, `after_json`) payloads".into(),
            ));
        }
    };

    let markdown = render_ui_bench_diff_table(&report);
    Ok(json!({
        "ok": report.passed,
        "verdict": report.verdict,
        "report": report,
        "markdown": markdown,
    }))
}

#[derive(Deserialize)]
struct UiSoakArgs {
    #[serde(default)]
    target_keys: Vec<String>,
    #[serde(default)]
    urls: Vec<String>,
    #[serde(default)]
    discover: bool,
    #[serde(default)]
    duration_s: Option<f64>,
    #[serde(default)]
    interval_ms: Option<u64>,
    #[serde(default)]
    timeout_ms: Option<u64>,
    #[serde(default)]
    max_det_ms: Option<f64>,
    #[serde(default)]
    max_temp_c: Option<f64>,
    #[serde(default)]
    max_mem_drop_kb: Option<u64>,
    #[serde(default)]
    max_faults: Option<usize>,
}

async fn ui_soak(core: &Core, arguments: Value) -> CallResult {
    let req: UiSoakArgs = args("esp.ui_soak", arguments)?;
    let cfg = UiSoakConfig {
        duration_s: req.duration_s.unwrap_or(DEFAULT_UI_SOAK_DURATION_S),
        interval_ms: req.interval_ms.unwrap_or(DEFAULT_UI_SOAK_INTERVAL_MS),
        timeout_ms: req.timeout_ms.unwrap_or(DEFAULT_UI_SOAK_TIMEOUT_MS),
        max_det_ms: req.max_det_ms,
        max_temp_c: req.max_temp_c,
        max_mem_drop_kb: req.max_mem_drop_kb,
        max_faults: req.max_faults.unwrap_or(DEFAULT_UI_SOAK_MAX_FAULTS),
    };
    cfg.validate().map_err(|err| CallError(err.to_string()))?;

    let shared = Arc::clone(&core.esp().shared);
    let available: BTreeMap<String, String> = {
        let state = lock(&shared.state);
        let mut map = BTreeMap::new();
        for (id, handle) in &state.tunnels {
            let st = handle.status();
            if st.running {
                map.insert(format!("tunnel:{id}"), st.url);
            }
        }
        for (id, target) in &state.ui_targets {
            map.insert(format!("direct:{id}"), target.url.clone());
        }
        map
    };

    let mut selected: Vec<(String, String)> = Vec::new();
    let mut seen_urls: BTreeSet<String> = BTreeSet::new();

    if !req.target_keys.is_empty() {
        let mut seen_keys = BTreeSet::new();
        for key in &req.target_keys {
            if !seen_keys.insert(key.clone()) {
                continue;
            }
            let url = available.get(key).cloned().ok_or_else(|| {
                CallError(format!("unknown or inactive Device UI target key {key:?}"))
            })?;
            seen_urls.insert(url.clone());
            selected.push((key.clone(), url));
        }
    } else if req.urls.is_empty() && !req.discover {
        for (key, url) in available {
            if seen_urls.insert(url.clone()) {
                selected.push((key, url));
            }
        }
    }

    for raw_url in &req.urls {
        let valid =
            validate_direct_device_http_url(raw_url).map_err(|err| CallError(err.to_string()))?;
        if seen_urls.insert(valid.normalized_url.clone()) {
            let label = slug_for_device_url(&valid.normalized_url);
            selected.push((label, valid.normalized_url));
        }
    }

    let discover_flag = req.discover;
    let report = tokio::task::spawn_blocking(move || -> Result<_, CallError> {
        let mut targets = selected;
        if discover_flag {
            let disc_cfg = UiNetDiscoverConfig {
                timeout: Duration::from_millis(
                    cfg.timeout_ms
                        .min(DEFAULT_HTTP_DISCOVER_TIMEOUT.as_millis() as u64),
                ),
                ..UiNetDiscoverConfig::default()
            };
            let disc = discover_ui_net_endpoints(&SystemNetInterfaceSource, &disc_cfg)
                .map_err(|err| CallError(err.to_string()))?;
            for ep in disc.endpoints {
                if seen_urls.insert(ep.url.clone()) {
                    let label = slug_for_device_url(&ep.url);
                    targets.push((label, ep.url));
                }
            }
        }
        run_fleet_ui_soak(&targets, &cfg).map_err(|err| CallError(err.to_string()))
    })
    .await
    .map_err(|err| CallError(err.to_string()))??;

    let markdown = render_ui_soak_table(&report);
    Ok(json!({
        "ok": report.passed,
        "verdict": report.verdict,
        "report": report,
        "markdown": markdown,
    }))
}

#[derive(Deserialize)]
struct UiAlertsArgs {
    #[serde(default)]
    target_keys: Vec<String>,
    #[serde(default)]
    urls: Vec<String>,
    #[serde(default)]
    discover: bool,
    #[serde(default)]
    timeout_ms: Option<u64>,
}

async fn ui_alerts(core: &Core, arguments: Value) -> CallResult {
    let req: UiAlertsArgs = args("esp.ui_alerts", arguments)?;
    let timeout_ms = req.timeout_ms.unwrap_or(DEFAULT_UI_ALERTS_TIMEOUT_MS);
    if !(50..=30_000).contains(&timeout_ms) {
        return Err(CallError(format!(
            "esp.ui_alerts: invalid timeout_ms {timeout_ms} (expected 50..=30000)"
        )));
    }

    let shared = Arc::clone(&core.esp().shared);
    let available: BTreeMap<String, String> = {
        let state = lock(&shared.state);
        let mut map = BTreeMap::new();
        for (id, handle) in &state.tunnels {
            let st = handle.status();
            if st.running {
                map.insert(format!("tunnel:{id}"), st.url);
            }
        }
        for (id, target) in &state.ui_targets {
            map.insert(format!("direct:{id}"), target.url.clone());
        }
        map
    };

    let mut selected: Vec<(String, String)> = Vec::new();
    let mut seen_urls: BTreeSet<String> = BTreeSet::new();

    if !req.target_keys.is_empty() {
        let mut seen_keys = BTreeSet::new();
        for key in &req.target_keys {
            if !seen_keys.insert(key.clone()) {
                continue;
            }
            let url = available.get(key).cloned().ok_or_else(|| {
                CallError(format!("unknown or inactive Device UI target key {key:?}"))
            })?;
            seen_urls.insert(url.clone());
            selected.push((key.clone(), url));
        }
    } else if req.urls.is_empty() && !req.discover {
        for (key, url) in available {
            if seen_urls.insert(url.clone()) {
                selected.push((key, url));
            }
        }
    }

    for raw_url in &req.urls {
        let valid =
            validate_direct_device_http_url(raw_url).map_err(|err| CallError(err.to_string()))?;
        if seen_urls.insert(valid.normalized_url.clone()) {
            let label = slug_for_device_url(&valid.normalized_url);
            selected.push((label, valid.normalized_url));
        }
    }

    let discover_flag = req.discover;
    let report = tokio::task::spawn_blocking(move || -> Result<_, CallError> {
        let mut targets = selected;
        if discover_flag {
            let disc_cfg = UiNetDiscoverConfig {
                timeout: Duration::from_millis(
                    timeout_ms.min(DEFAULT_HTTP_DISCOVER_TIMEOUT.as_millis() as u64),
                ),
                ..UiNetDiscoverConfig::default()
            };
            let disc = discover_ui_net_endpoints(&SystemNetInterfaceSource, &disc_cfg)
                .map_err(|err| CallError(err.to_string()))?;
            for ep in disc.endpoints {
                if seen_urls.insert(ep.url.clone()) {
                    let label = slug_for_device_url(&ep.url);
                    targets.push((label, ep.url));
                }
            }
        }
        fetch_fleet_ui_alerts(&targets, timeout_ms).map_err(|err| CallError(err.to_string()))
    })
    .await
    .map_err(|err| CallError(err.to_string()))??;

    let markdown = render_ui_alerts_table(&report);
    Ok(json!({
        "ok": report.passed,
        "verdict": report.verdict,
        "report": report,
        "markdown": markdown,
    }))
}

#[derive(Deserialize)]
struct UiCalibSessionArgs {
    #[serde(default)]
    target_key: Option<String>,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    camera_id: Option<String>,
    #[serde(default)]
    action: Option<String>,
    #[serde(default)]
    timeout_ms: Option<u64>,
}

async fn ui_calib_session(core: &Core, arguments: Value) -> CallResult {
    let req: UiCalibSessionArgs = args("esp.ui_calib_session", arguments)?;
    let timeout_ms = req
        .timeout_ms
        .unwrap_or(DEFAULT_UI_CALIB_SESSION_TIMEOUT_MS);
    if !(50..=30_000).contains(&timeout_ms) {
        return Err(CallError(format!(
            "esp.ui_calib_session: invalid timeout_ms {timeout_ms} (expected 50..=30000)"
        )));
    }
    let action = match req.action.as_deref() {
        Some(raw) => UiCalibSessionAction::parse(raw).map_err(|err| CallError(err.to_string()))?,
        None => UiCalibSessionAction::Status,
    };

    let url = if let Some(raw_url) = req.url.as_deref() {
        validate_direct_device_http_url(raw_url)
            .map_err(|err| CallError(err.to_string()))?
            .normalized_url
    } else if let Some(key) = req.target_key.as_deref() {
        let shared = Arc::clone(&core.esp().shared);
        let state = lock(&shared.state);
        if let Some(id) = key.strip_prefix("tunnel:") {
            let handle = state.tunnels.get(id).ok_or_else(|| {
                CallError(format!("unknown or inactive Device UI target key {key:?}"))
            })?;
            let st = handle.status();
            if !st.running {
                return Err(CallError(format!(
                    "Device UI tunnel target {key:?} is not running"
                )));
            }
            st.url
        } else if let Some(id) = key.strip_prefix("direct:") {
            state
                .ui_targets
                .get(id)
                .map(|t| t.url.clone())
                .ok_or_else(|| CallError(format!("unknown Device UI target key {key:?}")))?
        } else {
            return Err(CallError(format!(
                "esp.ui_calib_session: unknown target_key {key:?} (expected tunnel:<id> or direct:<id>)"
            )));
        }
    } else {
        return Err(CallError(
            "esp.ui_calib_session requires url or target_key".into(),
        ));
    };

    let camera_id = req.camera_id;
    let report = tokio::task::spawn_blocking(move || -> Result<_, CallError> {
        fetch_or_control_calib_session(&url, camera_id.as_deref(), action, timeout_ms)
            .map_err(|err| CallError(err.to_string()))
    })
    .await
    .map_err(|err| CallError(err.to_string()))??;

    let markdown = render_ui_calib_session_markdown(&report);
    Ok(json!({
        "ok": true,
        "report": report,
        "markdown": markdown,
    }))
}

#[derive(Deserialize)]
struct UiPowerRailsArgs {
    #[serde(default)]
    target_keys: Vec<String>,
    #[serde(default)]
    urls: Vec<String>,
    #[serde(default)]
    discover: bool,
    #[serde(default)]
    timeout_ms: Option<u64>,
}

async fn ui_power_rails(core: &Core, arguments: Value) -> CallResult {
    let req: UiPowerRailsArgs = args("esp.ui_power_rails", arguments)?;
    let timeout_ms = req.timeout_ms.unwrap_or(DEFAULT_UI_POWER_RAILS_TIMEOUT_MS);
    if !(50..=30_000).contains(&timeout_ms) {
        return Err(CallError(format!(
            "esp.ui_power_rails: invalid timeout_ms {timeout_ms} (expected 50..=30000)"
        )));
    }

    let shared = Arc::clone(&core.esp().shared);
    let available: BTreeMap<String, String> = {
        let state = lock(&shared.state);
        let mut map = BTreeMap::new();
        for (id, handle) in &state.tunnels {
            let st = handle.status();
            if st.running {
                map.insert(format!("tunnel:{id}"), st.url);
            }
        }
        for (id, target) in &state.ui_targets {
            map.insert(format!("direct:{id}"), target.url.clone());
        }
        map
    };

    let mut selected: Vec<(String, String)> = Vec::new();
    let mut seen_urls: BTreeSet<String> = BTreeSet::new();

    if !req.target_keys.is_empty() {
        let mut seen_keys = BTreeSet::new();
        for key in &req.target_keys {
            if !seen_keys.insert(key.clone()) {
                continue;
            }
            let url = available.get(key).cloned().ok_or_else(|| {
                CallError(format!("unknown or inactive Device UI target key {key:?}"))
            })?;
            seen_urls.insert(url.clone());
            selected.push((key.clone(), url));
        }
    } else if req.urls.is_empty() && !req.discover {
        for (key, url) in available {
            if seen_urls.insert(url.clone()) {
                selected.push((key, url));
            }
        }
    }

    for raw_url in &req.urls {
        let valid =
            validate_direct_device_http_url(raw_url).map_err(|err| CallError(err.to_string()))?;
        if seen_urls.insert(valid.normalized_url.clone()) {
            let label = slug_for_device_url(&valid.normalized_url);
            selected.push((label, valid.normalized_url));
        }
    }

    let discover_flag = req.discover;
    let report = tokio::task::spawn_blocking(move || -> Result<_, CallError> {
        let mut targets = selected;
        if discover_flag {
            let disc_cfg = UiNetDiscoverConfig {
                timeout: Duration::from_millis(
                    timeout_ms.min(DEFAULT_HTTP_DISCOVER_TIMEOUT.as_millis() as u64),
                ),
                ..UiNetDiscoverConfig::default()
            };
            let disc = discover_ui_net_endpoints(&SystemNetInterfaceSource, &disc_cfg)
                .map_err(|err| CallError(err.to_string()))?;
            for ep in disc.endpoints {
                if seen_urls.insert(ep.url.clone()) {
                    let label = slug_for_device_url(&ep.url);
                    targets.push((label, ep.url));
                }
            }
        }
        fetch_fleet_ui_power_rails(&targets, timeout_ms).map_err(|err| CallError(err.to_string()))
    })
    .await
    .map_err(|err| CallError(err.to_string()))??;

    let markdown = render_ui_power_rails_table(&report);
    Ok(json!({
        "ok": report.passed,
        "verdict": report.verdict,
        "report": report,
        "markdown": markdown,
    }))
}

#[derive(Deserialize)]
struct UiStageProfilerArgs {
    #[serde(default)]
    target_keys: Vec<String>,
    #[serde(default)]
    urls: Vec<String>,
    #[serde(default)]
    discover: bool,
    #[serde(default)]
    timeout_ms: Option<u64>,
}

async fn ui_stage_profiler(core: &Core, arguments: Value) -> CallResult {
    let req: UiStageProfilerArgs = args("esp.ui_stage_profiler", arguments)?;
    let timeout_ms = req
        .timeout_ms
        .unwrap_or(DEFAULT_UI_STAGE_PROFILER_TIMEOUT_MS);
    if !(50..=30_000).contains(&timeout_ms) {
        return Err(CallError(format!(
            "esp.ui_stage_profiler: invalid timeout_ms {timeout_ms} (expected 50..=30000)"
        )));
    }

    let shared = Arc::clone(&core.esp().shared);
    let available: BTreeMap<String, String> = {
        let state = lock(&shared.state);
        let mut map = BTreeMap::new();
        for (id, handle) in &state.tunnels {
            let st = handle.status();
            if st.running {
                map.insert(format!("tunnel:{id}"), st.url);
            }
        }
        for (id, target) in &state.ui_targets {
            map.insert(format!("direct:{id}"), target.url.clone());
        }
        map
    };

    let mut selected: Vec<(String, String)> = Vec::new();
    let mut seen_urls: BTreeSet<String> = BTreeSet::new();

    if !req.target_keys.is_empty() {
        let mut seen_keys = BTreeSet::new();
        for key in &req.target_keys {
            if !seen_keys.insert(key.clone()) {
                continue;
            }
            let url = available.get(key).cloned().ok_or_else(|| {
                CallError(format!("unknown or inactive Device UI target key {key:?}"))
            })?;
            seen_urls.insert(url.clone());
            selected.push((key.clone(), url));
        }
    } else if req.urls.is_empty() && !req.discover {
        for (key, url) in available {
            if seen_urls.insert(url.clone()) {
                selected.push((key, url));
            }
        }
    }

    for raw_url in &req.urls {
        let valid =
            validate_direct_device_http_url(raw_url).map_err(|err| CallError(err.to_string()))?;
        if seen_urls.insert(valid.normalized_url.clone()) {
            let label = slug_for_device_url(&valid.normalized_url);
            selected.push((label, valid.normalized_url));
        }
    }

    let discover_flag = req.discover;
    let report = tokio::task::spawn_blocking(move || -> Result<_, CallError> {
        let mut targets = selected;
        if discover_flag {
            let disc_cfg = UiNetDiscoverConfig {
                timeout: Duration::from_millis(
                    timeout_ms.min(DEFAULT_HTTP_DISCOVER_TIMEOUT.as_millis() as u64),
                ),
                ..UiNetDiscoverConfig::default()
            };
            let disc = discover_ui_net_endpoints(&SystemNetInterfaceSource, &disc_cfg)
                .map_err(|err| CallError(err.to_string()))?;
            for ep in disc.endpoints {
                if seen_urls.insert(ep.url.clone()) {
                    let label = slug_for_device_url(&ep.url);
                    targets.push((label, ep.url));
                }
            }
        }
        fetch_fleet_ui_stage_profiler(&targets, timeout_ms)
            .map_err(|err| CallError(err.to_string()))
    })
    .await
    .map_err(|err| CallError(err.to_string()))??;

    let markdown = render_ui_stage_profiler_table(&report);
    Ok(json!({
        "ok": report.passed,
        "verdict": report.verdict,
        "report": report,
        "markdown": markdown,
    }))
}

#[derive(Deserialize)]
struct UiFramePacerArgs {
    #[serde(default)]
    target_keys: Vec<String>,
    #[serde(default)]
    urls: Vec<String>,
    #[serde(default)]
    discover: bool,
    #[serde(default)]
    timeout_ms: Option<u64>,
}

async fn ui_frame_pacer(core: &Core, arguments: Value) -> CallResult {
    let req: UiFramePacerArgs = args("esp.ui_frame_pacer", arguments)?;
    let timeout_ms = req.timeout_ms.unwrap_or(DEFAULT_UI_FRAME_PACER_TIMEOUT_MS);
    if !(50..=30_000).contains(&timeout_ms) {
        return Err(CallError(format!(
            "esp.ui_frame_pacer: invalid timeout_ms {timeout_ms} (expected 50..=30000)"
        )));
    }

    let shared = Arc::clone(&core.esp().shared);
    let available: BTreeMap<String, String> = {
        let state = lock(&shared.state);
        let mut map = BTreeMap::new();
        for (id, handle) in &state.tunnels {
            let st = handle.status();
            if st.running {
                map.insert(format!("tunnel:{id}"), st.url);
            }
        }
        for (id, target) in &state.ui_targets {
            map.insert(format!("direct:{id}"), target.url.clone());
        }
        map
    };

    let mut selected: Vec<(String, String)> = Vec::new();
    let mut seen_urls: BTreeSet<String> = BTreeSet::new();

    if !req.target_keys.is_empty() {
        let mut seen_keys = BTreeSet::new();
        for key in &req.target_keys {
            if !seen_keys.insert(key.clone()) {
                continue;
            }
            let url = available.get(key).cloned().ok_or_else(|| {
                CallError(format!("unknown or inactive Device UI target key {key:?}"))
            })?;
            seen_urls.insert(url.clone());
            selected.push((key.clone(), url));
        }
    } else if req.urls.is_empty() && !req.discover {
        for (key, url) in available {
            if seen_urls.insert(url.clone()) {
                selected.push((key, url));
            }
        }
    }

    for raw_url in &req.urls {
        let valid =
            validate_direct_device_http_url(raw_url).map_err(|err| CallError(err.to_string()))?;
        if seen_urls.insert(valid.normalized_url.clone()) {
            let label = slug_for_device_url(&valid.normalized_url);
            selected.push((label, valid.normalized_url));
        }
    }

    let discover_flag = req.discover;
    let report = tokio::task::spawn_blocking(move || -> Result<_, CallError> {
        let mut targets = selected;
        if discover_flag {
            let disc_cfg = UiNetDiscoverConfig {
                timeout: Duration::from_millis(
                    timeout_ms.min(DEFAULT_HTTP_DISCOVER_TIMEOUT.as_millis() as u64),
                ),
                ..UiNetDiscoverConfig::default()
            };
            let disc = discover_ui_net_endpoints(&SystemNetInterfaceSource, &disc_cfg)
                .map_err(|err| CallError(err.to_string()))?;
            for ep in disc.endpoints {
                if seen_urls.insert(ep.url.clone()) {
                    let label = slug_for_device_url(&ep.url);
                    targets.push((label, ep.url));
                }
            }
        }
        fetch_fleet_ui_frame_pacer(&targets, timeout_ms).map_err(|err| CallError(err.to_string()))
    })
    .await
    .map_err(|err| CallError(err.to_string()))??;

    let markdown = render_ui_frame_pacer_table(&report);
    Ok(json!({
        "ok": report.passed,
        "verdict": report.verdict,
        "report": report,
        "markdown": markdown,
    }))
}

#[derive(Deserialize)]
struct UiMemoryHeadroomArgs {
    #[serde(default)]
    target_keys: Vec<String>,
    #[serde(default)]
    urls: Vec<String>,
    #[serde(default)]
    discover: bool,
    #[serde(default)]
    timeout_ms: Option<u64>,
}

async fn ui_memory_headroom(core: &Core, arguments: Value) -> CallResult {
    let req: UiMemoryHeadroomArgs = args("esp.ui_memory_headroom", arguments)?;
    let timeout_ms = req
        .timeout_ms
        .unwrap_or(DEFAULT_UI_MEMORY_HEADROOM_TIMEOUT_MS);
    if !(50..=30_000).contains(&timeout_ms) {
        return Err(CallError(format!(
            "esp.ui_memory_headroom: invalid timeout_ms {timeout_ms} (expected 50..=30000)"
        )));
    }

    let shared = Arc::clone(&core.esp().shared);
    let available: BTreeMap<String, String> = {
        let state = lock(&shared.state);
        let mut map = BTreeMap::new();
        for (id, handle) in &state.tunnels {
            let st = handle.status();
            if st.running {
                map.insert(format!("tunnel:{id}"), st.url);
            }
        }
        for (id, target) in &state.ui_targets {
            map.insert(format!("direct:{id}"), target.url.clone());
        }
        map
    };

    let mut selected: Vec<(String, String)> = Vec::new();
    let mut seen_urls: BTreeSet<String> = BTreeSet::new();

    if !req.target_keys.is_empty() {
        let mut seen_keys = BTreeSet::new();
        for key in &req.target_keys {
            if !seen_keys.insert(key.clone()) {
                continue;
            }
            let url = available.get(key).cloned().ok_or_else(|| {
                CallError(format!("unknown or inactive Device UI target key {key:?}"))
            })?;
            seen_urls.insert(url.clone());
            selected.push((key.clone(), url));
        }
    } else if req.urls.is_empty() && !req.discover {
        for (key, url) in available {
            if seen_urls.insert(url.clone()) {
                selected.push((key, url));
            }
        }
    }

    for raw_url in &req.urls {
        let valid =
            validate_direct_device_http_url(raw_url).map_err(|err| CallError(err.to_string()))?;
        if seen_urls.insert(valid.normalized_url.clone()) {
            let label = slug_for_device_url(&valid.normalized_url);
            selected.push((label, valid.normalized_url));
        }
    }

    let discover_flag = req.discover;
    let report = tokio::task::spawn_blocking(move || -> Result<_, CallError> {
        let mut targets = selected;
        if discover_flag {
            let disc_cfg = UiNetDiscoverConfig {
                timeout: Duration::from_millis(
                    timeout_ms.min(DEFAULT_HTTP_DISCOVER_TIMEOUT.as_millis() as u64),
                ),
                ..UiNetDiscoverConfig::default()
            };
            let disc = discover_ui_net_endpoints(&SystemNetInterfaceSource, &disc_cfg)
                .map_err(|err| CallError(err.to_string()))?;
            for ep in disc.endpoints {
                if seen_urls.insert(ep.url.clone()) {
                    let label = slug_for_device_url(&ep.url);
                    targets.push((label, ep.url));
                }
            }
        }
        fetch_fleet_ui_memory_headroom(&targets, timeout_ms)
            .map_err(|err| CallError(err.to_string()))
    })
    .await
    .map_err(|err| CallError(err.to_string()))??;

    let markdown = render_ui_memory_headroom_table(&report);
    Ok(json!({
        "ok": report.passed,
        "verdict": report.verdict,
        "report": report,
        "markdown": markdown,
    }))
}

#[derive(Deserialize)]
struct UiExposureArgs {
    #[serde(default)]
    target_keys: Vec<String>,
    #[serde(default)]
    urls: Vec<String>,
    #[serde(default)]
    discover: bool,
    #[serde(default)]
    timeout_ms: Option<u64>,
}

async fn ui_exposure(core: &Core, arguments: Value) -> CallResult {
    let req: UiExposureArgs = args("esp.ui_exposure", arguments)?;
    let timeout_ms = req.timeout_ms.unwrap_or(DEFAULT_UI_EXPOSURE_TIMEOUT_MS);
    if !(50..=30_000).contains(&timeout_ms) {
        return Err(CallError(format!(
            "esp.ui_exposure: invalid timeout_ms {timeout_ms} (expected 50..=30000)"
        )));
    }

    let shared = Arc::clone(&core.esp().shared);
    let available: BTreeMap<String, String> = {
        let state = lock(&shared.state);
        let mut map = BTreeMap::new();
        for (id, handle) in &state.tunnels {
            let st = handle.status();
            if st.running {
                map.insert(format!("tunnel:{id}"), st.url);
            }
        }
        for (id, target) in &state.ui_targets {
            map.insert(format!("direct:{id}"), target.url.clone());
        }
        map
    };

    let mut selected: Vec<(String, String)> = Vec::new();
    let mut seen_urls: BTreeSet<String> = BTreeSet::new();

    if !req.target_keys.is_empty() {
        let mut seen_keys = BTreeSet::new();
        for key in &req.target_keys {
            if !seen_keys.insert(key.clone()) {
                continue;
            }
            let url = available.get(key).cloned().ok_or_else(|| {
                CallError(format!("unknown or inactive Device UI target key {key:?}"))
            })?;
            seen_urls.insert(url.clone());
            selected.push((key.clone(), url));
        }
    } else if req.urls.is_empty() && !req.discover {
        for (key, url) in available {
            if seen_urls.insert(url.clone()) {
                selected.push((key, url));
            }
        }
    }

    for raw_url in &req.urls {
        let valid =
            validate_direct_device_http_url(raw_url).map_err(|err| CallError(err.to_string()))?;
        if seen_urls.insert(valid.normalized_url.clone()) {
            let label = slug_for_device_url(&valid.normalized_url);
            selected.push((label, valid.normalized_url));
        }
    }

    let discover_flag = req.discover;
    let report = tokio::task::spawn_blocking(move || -> Result<_, CallError> {
        let mut targets = selected;
        if discover_flag {
            let disc_cfg = UiNetDiscoverConfig {
                timeout: Duration::from_millis(
                    timeout_ms.min(DEFAULT_HTTP_DISCOVER_TIMEOUT.as_millis() as u64),
                ),
                ..UiNetDiscoverConfig::default()
            };
            let disc = discover_ui_net_endpoints(&SystemNetInterfaceSource, &disc_cfg)
                .map_err(|err| CallError(err.to_string()))?;
            for ep in disc.endpoints {
                if seen_urls.insert(ep.url.clone()) {
                    let label = slug_for_device_url(&ep.url);
                    targets.push((label, ep.url));
                }
            }
        }
        fetch_fleet_ui_exposure(&targets, timeout_ms).map_err(|err| CallError(err.to_string()))
    })
    .await
    .map_err(|err| CallError(err.to_string()))??;

    let markdown = render_ui_exposure_table(&report);
    Ok(json!({
        "ok": report.passed,
        "verdict": report.verdict,
        "report": report,
        "markdown": markdown,
    }))
}

#[derive(Deserialize)]
struct UiMaxLatencySlaArgs {
    #[serde(default)]
    target_keys: Vec<String>,
    #[serde(default)]
    urls: Vec<String>,
    #[serde(default)]
    discover: bool,
    #[serde(default)]
    loop_max_budget_us: Option<u64>,
    #[serde(default)]
    timeout_ms: Option<u64>,
}

async fn ui_max_latency_sla(core: &Core, arguments: Value) -> CallResult {
    let req: UiMaxLatencySlaArgs = args("esp.ui_max_latency_sla", arguments)?;
    let timeout_ms = req
        .timeout_ms
        .unwrap_or(DEFAULT_UI_MAX_LATENCY_SLA_TIMEOUT_MS);
    if !(50..=30_000).contains(&timeout_ms) {
        return Err(CallError(format!(
            "esp.ui_max_latency_sla: invalid timeout_ms {timeout_ms} (expected 50..=30000)"
        )));
    }
    if req.loop_max_budget_us == Some(0) {
        return Err(CallError(
            "esp.ui_max_latency_sla: loop_max_budget_us must be > 0".into(),
        ));
    }

    let shared = Arc::clone(&core.esp().shared);
    let available: BTreeMap<String, String> = {
        let state = lock(&shared.state);
        let mut map = BTreeMap::new();
        for (id, handle) in &state.tunnels {
            let st = handle.status();
            if st.running {
                map.insert(format!("tunnel:{id}"), st.url);
            }
        }
        for (id, target) in &state.ui_targets {
            map.insert(format!("direct:{id}"), target.url.clone());
        }
        map
    };

    let mut selected: Vec<(String, String)> = Vec::new();
    let mut seen_urls: BTreeSet<String> = BTreeSet::new();

    if !req.target_keys.is_empty() {
        let mut seen_keys = BTreeSet::new();
        for key in &req.target_keys {
            if !seen_keys.insert(key.clone()) {
                continue;
            }
            let url = available.get(key).cloned().ok_or_else(|| {
                CallError(format!("unknown or inactive Device UI target key {key:?}"))
            })?;
            seen_urls.insert(url.clone());
            selected.push((key.clone(), url));
        }
    } else if req.urls.is_empty() && !req.discover {
        for (key, url) in available {
            if seen_urls.insert(url.clone()) {
                selected.push((key, url));
            }
        }
    }

    for raw_url in &req.urls {
        let valid =
            validate_direct_device_http_url(raw_url).map_err(|err| CallError(err.to_string()))?;
        if seen_urls.insert(valid.normalized_url.clone()) {
            let label = slug_for_device_url(&valid.normalized_url);
            selected.push((label, valid.normalized_url));
        }
    }

    let discover_flag = req.discover;
    let budget_us = req.loop_max_budget_us;
    let report = tokio::task::spawn_blocking(move || -> Result<_, CallError> {
        let mut targets = selected;
        if discover_flag {
            let disc_cfg = UiNetDiscoverConfig {
                timeout: Duration::from_millis(
                    timeout_ms.min(DEFAULT_HTTP_DISCOVER_TIMEOUT.as_millis() as u64),
                ),
                ..UiNetDiscoverConfig::default()
            };
            let disc = discover_ui_net_endpoints(&SystemNetInterfaceSource, &disc_cfg)
                .map_err(|err| CallError(err.to_string()))?;
            for ep in disc.endpoints {
                if seen_urls.insert(ep.url.clone()) {
                    let label = slug_for_device_url(&ep.url);
                    targets.push((label, ep.url));
                }
            }
        }
        fetch_fleet_ui_max_latency_sla(&targets, budget_us, timeout_ms)
            .map_err(|err| CallError(err.to_string()))
    })
    .await
    .map_err(|err| CallError(err.to_string()))??;

    let markdown = render_ui_max_latency_sla_table(&report);
    Ok(json!({
        "ok": report.passed,
        "verdict": report.verdict,
        "report": report,
        "markdown": markdown,
    }))
}

#[derive(Deserialize)]
struct UiCoreBalanceArgs {
    #[serde(default)]
    target_keys: Vec<String>,
    #[serde(default)]
    urls: Vec<String>,
    #[serde(default)]
    discover: bool,
    #[serde(default)]
    timeout_ms: Option<u64>,
}

async fn ui_core_balance(core: &Core, arguments: Value) -> CallResult {
    let req: UiCoreBalanceArgs = args("esp.ui_core_balance", arguments)?;
    let timeout_ms = req.timeout_ms.unwrap_or(DEFAULT_UI_CORE_BALANCE_TIMEOUT_MS);
    if !(50..=30_000).contains(&timeout_ms) {
        return Err(CallError(format!(
            "esp.ui_core_balance: invalid timeout_ms {timeout_ms} (expected 50..=30000)"
        )));
    }

    let shared = Arc::clone(&core.esp().shared);
    let available: BTreeMap<String, String> = {
        let state = lock(&shared.state);
        let mut map = BTreeMap::new();
        for (id, handle) in &state.tunnels {
            let st = handle.status();
            if st.running {
                map.insert(format!("tunnel:{id}"), st.url);
            }
        }
        for (id, target) in &state.ui_targets {
            map.insert(format!("direct:{id}"), target.url.clone());
        }
        map
    };

    let mut selected: Vec<(String, String)> = Vec::new();
    let mut seen_urls: BTreeSet<String> = BTreeSet::new();

    if !req.target_keys.is_empty() {
        let mut seen_keys = BTreeSet::new();
        for key in &req.target_keys {
            if !seen_keys.insert(key.clone()) {
                continue;
            }
            let url = available.get(key).cloned().ok_or_else(|| {
                CallError(format!("unknown or inactive Device UI target key {key:?}"))
            })?;
            seen_urls.insert(url.clone());
            selected.push((key.clone(), url));
        }
    } else if req.urls.is_empty() && !req.discover {
        for (key, url) in available {
            if seen_urls.insert(url.clone()) {
                selected.push((key, url));
            }
        }
    }

    for raw_url in &req.urls {
        let valid =
            validate_direct_device_http_url(raw_url).map_err(|err| CallError(err.to_string()))?;
        if seen_urls.insert(valid.normalized_url.clone()) {
            let label = slug_for_device_url(&valid.normalized_url);
            selected.push((label, valid.normalized_url));
        }
    }

    let discover_flag = req.discover;
    let report = tokio::task::spawn_blocking(move || -> Result<_, CallError> {
        let mut targets = selected;
        if discover_flag {
            let disc_cfg = UiNetDiscoverConfig {
                timeout: Duration::from_millis(
                    timeout_ms.min(DEFAULT_HTTP_DISCOVER_TIMEOUT.as_millis() as u64),
                ),
                ..UiNetDiscoverConfig::default()
            };
            let disc = discover_ui_net_endpoints(&SystemNetInterfaceSource, &disc_cfg)
                .map_err(|err| CallError(err.to_string()))?;
            for ep in disc.endpoints {
                if seen_urls.insert(ep.url.clone()) {
                    let label = slug_for_device_url(&ep.url);
                    targets.push((label, ep.url));
                }
            }
        }
        fetch_fleet_ui_core_balance(&targets, timeout_ms).map_err(|err| CallError(err.to_string()))
    })
    .await
    .map_err(|err| CallError(err.to_string()))??;

    let markdown = render_ui_core_balance_table(&report);
    Ok(json!({
        "ok": report.passed,
        "verdict": report.verdict,
        "report": report,
        "markdown": markdown,
    }))
}

#[derive(Deserialize)]
struct UiHealthRollupArgs {
    #[serde(default)]
    target_keys: Vec<String>,
    #[serde(default)]
    urls: Vec<String>,
    #[serde(default)]
    discover: bool,
    #[serde(default)]
    timeout_ms: Option<u64>,
}

async fn ui_health_rollup(core: &Core, arguments: Value) -> CallResult {
    let req: UiHealthRollupArgs = args("esp.ui_health_rollup", arguments)?;
    let timeout_ms = req
        .timeout_ms
        .unwrap_or(DEFAULT_UI_HEALTH_ROLLUP_TIMEOUT_MS);
    if !(50..=30_000).contains(&timeout_ms) {
        return Err(CallError(format!(
            "esp.ui_health_rollup: invalid timeout_ms {timeout_ms} (expected 50..=30000)"
        )));
    }

    let shared = Arc::clone(&core.esp().shared);
    let available: BTreeMap<String, String> = {
        let state = lock(&shared.state);
        let mut map = BTreeMap::new();
        for (id, handle) in &state.tunnels {
            let st = handle.status();
            if st.running {
                map.insert(format!("tunnel:{id}"), st.url);
            }
        }
        for (id, target) in &state.ui_targets {
            map.insert(format!("direct:{id}"), target.url.clone());
        }
        map
    };

    let mut selected: Vec<(String, String)> = Vec::new();
    let mut seen_urls: BTreeSet<String> = BTreeSet::new();

    if !req.target_keys.is_empty() {
        let mut seen_keys = BTreeSet::new();
        for key in &req.target_keys {
            if !seen_keys.insert(key.clone()) {
                continue;
            }
            let url = available.get(key).cloned().ok_or_else(|| {
                CallError(format!("unknown or inactive Device UI target key {key:?}"))
            })?;
            seen_urls.insert(url.clone());
            selected.push((key.clone(), url));
        }
    } else if req.urls.is_empty() && !req.discover {
        for (key, url) in available {
            if seen_urls.insert(url.clone()) {
                selected.push((key, url));
            }
        }
    }

    for raw_url in &req.urls {
        let valid =
            validate_direct_device_http_url(raw_url).map_err(|err| CallError(err.to_string()))?;
        if seen_urls.insert(valid.normalized_url.clone()) {
            let label = slug_for_device_url(&valid.normalized_url);
            selected.push((label, valid.normalized_url));
        }
    }

    let discover_flag = req.discover;
    let report = tokio::task::spawn_blocking(move || -> Result<_, CallError> {
        let mut targets = selected;
        if discover_flag {
            let disc_cfg = UiNetDiscoverConfig {
                timeout: Duration::from_millis(
                    timeout_ms.min(DEFAULT_HTTP_DISCOVER_TIMEOUT.as_millis() as u64),
                ),
                ..UiNetDiscoverConfig::default()
            };
            let disc = discover_ui_net_endpoints(&SystemNetInterfaceSource, &disc_cfg)
                .map_err(|err| CallError(err.to_string()))?;
            for ep in disc.endpoints {
                if seen_urls.insert(ep.url.clone()) {
                    let label = slug_for_device_url(&ep.url);
                    targets.push((label, ep.url));
                }
            }
        }
        fetch_fleet_ui_health_rollup(&targets, Duration::from_millis(timeout_ms))
            .map_err(|err| CallError(err.to_string()))
    })
    .await
    .map_err(|err| CallError(err.to_string()))??;

    let markdown = render_ui_health_rollup_table(&report);
    Ok(json!({
        "ok": report.passed,
        "verdict": report.verdict,
        "report": report,
        "markdown": markdown,
    }))
}

#[derive(Deserialize)]
struct UiDmaContentionArgs {
    #[serde(default)]
    target_keys: Vec<String>,
    #[serde(default)]
    urls: Vec<String>,
    #[serde(default)]
    discover: bool,
    #[serde(default)]
    timeout_ms: Option<u64>,
}

async fn ui_dma_contention(core: &Core, arguments: Value) -> CallResult {
    let req: UiDmaContentionArgs = args("esp.ui_dma_contention", arguments)?;
    let timeout_ms = req
        .timeout_ms
        .unwrap_or(DEFAULT_UI_DMA_CONTENTION_TIMEOUT_MS);
    if !(50..=30_000).contains(&timeout_ms) {
        return Err(CallError(format!(
            "esp.ui_dma_contention: invalid timeout_ms {timeout_ms} (expected 50..=30000)"
        )));
    }

    let shared = Arc::clone(&core.esp().shared);
    let available: BTreeMap<String, String> = {
        let state = lock(&shared.state);
        let mut map = BTreeMap::new();
        for (id, handle) in &state.tunnels {
            let st = handle.status();
            if st.running {
                map.insert(format!("tunnel:{id}"), st.url);
            }
        }
        for (id, target) in &state.ui_targets {
            map.insert(format!("direct:{id}"), target.url.clone());
        }
        map
    };

    let mut selected: Vec<(String, String)> = Vec::new();
    let mut seen_urls: BTreeSet<String> = BTreeSet::new();

    if !req.target_keys.is_empty() {
        let mut seen_keys = BTreeSet::new();
        for key in &req.target_keys {
            if !seen_keys.insert(key.clone()) {
                continue;
            }
            let url = available.get(key).cloned().ok_or_else(|| {
                CallError(format!("unknown or inactive Device UI target key {key:?}"))
            })?;
            seen_urls.insert(url.clone());
            selected.push((key.clone(), url));
        }
    } else if req.urls.is_empty() && !req.discover {
        for (key, url) in available {
            if seen_urls.insert(url.clone()) {
                selected.push((key, url));
            }
        }
    }

    for raw_url in &req.urls {
        let valid =
            validate_direct_device_http_url(raw_url).map_err(|err| CallError(err.to_string()))?;
        if seen_urls.insert(valid.normalized_url.clone()) {
            let label = slug_for_device_url(&valid.normalized_url);
            selected.push((label, valid.normalized_url));
        }
    }

    let discover_flag = req.discover;
    let report = tokio::task::spawn_blocking(move || -> Result<_, CallError> {
        let mut targets = selected;
        if discover_flag {
            let disc_cfg = UiNetDiscoverConfig {
                timeout: Duration::from_millis(
                    timeout_ms.min(DEFAULT_HTTP_DISCOVER_TIMEOUT.as_millis() as u64),
                ),
                ..UiNetDiscoverConfig::default()
            };
            let disc = discover_ui_net_endpoints(&SystemNetInterfaceSource, &disc_cfg)
                .map_err(|err| CallError(err.to_string()))?;
            for ep in disc.endpoints {
                if seen_urls.insert(ep.url.clone()) {
                    let label = slug_for_device_url(&ep.url);
                    targets.push((label, ep.url));
                }
            }
        }
        fetch_fleet_ui_dma_contention(&targets, Duration::from_millis(timeout_ms))
            .map_err(|err| CallError(err.to_string()))
    })
    .await
    .map_err(|err| CallError(err.to_string()))??;

    let markdown = render_ui_dma_contention_table(&report);
    Ok(json!({
        "ok": report.passed,
        "verdict": report.verdict,
        "report": report,
        "markdown": markdown,
    }))
}

#[derive(Deserialize)]
struct UiWorkSchedulerArgs {
    #[serde(default)]
    target_keys: Vec<String>,
    #[serde(default)]
    urls: Vec<String>,
    #[serde(default)]
    discover: bool,
    #[serde(default)]
    timeout_ms: Option<u64>,
}

async fn ui_work_scheduler(core: &Core, arguments: Value) -> CallResult {
    let req: UiWorkSchedulerArgs = args("esp.ui_work_scheduler", arguments)?;
    let timeout_ms = req
        .timeout_ms
        .unwrap_or(DEFAULT_UI_WORK_SCHEDULER_TIMEOUT_MS);
    if !(50..=30_000).contains(&timeout_ms) {
        return Err(CallError(format!(
            "esp.ui_work_scheduler: invalid timeout_ms {timeout_ms} (expected 50..=30000)"
        )));
    }

    let shared = Arc::clone(&core.esp().shared);
    let available: BTreeMap<String, String> = {
        let state = lock(&shared.state);
        let mut map = BTreeMap::new();
        for (id, handle) in &state.tunnels {
            let st = handle.status();
            if st.running {
                map.insert(format!("tunnel:{id}"), st.url);
            }
        }
        for (id, target) in &state.ui_targets {
            map.insert(format!("direct:{id}"), target.url.clone());
        }
        map
    };

    let mut selected: Vec<(String, String)> = Vec::new();
    let mut seen_urls: BTreeSet<String> = BTreeSet::new();

    if !req.target_keys.is_empty() {
        let mut seen_keys = BTreeSet::new();
        for key in &req.target_keys {
            if !seen_keys.insert(key.clone()) {
                continue;
            }
            let url = available.get(key).cloned().ok_or_else(|| {
                CallError(format!("unknown or inactive Device UI target key {key:?}"))
            })?;
            seen_urls.insert(url.clone());
            selected.push((key.clone(), url));
        }
    } else if req.urls.is_empty() && !req.discover {
        for (key, url) in available {
            if seen_urls.insert(url.clone()) {
                selected.push((key, url));
            }
        }
    }

    for raw_url in &req.urls {
        let valid =
            validate_direct_device_http_url(raw_url).map_err(|err| CallError(err.to_string()))?;
        if seen_urls.insert(valid.normalized_url.clone()) {
            let label = slug_for_device_url(&valid.normalized_url);
            selected.push((label, valid.normalized_url));
        }
    }

    let discover_flag = req.discover;
    let report = tokio::task::spawn_blocking(move || -> Result<_, CallError> {
        let mut targets = selected;
        if discover_flag {
            let disc_cfg = UiNetDiscoverConfig {
                timeout: Duration::from_millis(
                    timeout_ms.min(DEFAULT_HTTP_DISCOVER_TIMEOUT.as_millis() as u64),
                ),
                ..UiNetDiscoverConfig::default()
            };
            let disc = discover_ui_net_endpoints(&SystemNetInterfaceSource, &disc_cfg)
                .map_err(|err| CallError(err.to_string()))?;
            for ep in disc.endpoints {
                if seen_urls.insert(ep.url.clone()) {
                    let label = slug_for_device_url(&ep.url);
                    targets.push((label, ep.url));
                }
            }
        }
        fetch_fleet_ui_work_scheduler(&targets, Duration::from_millis(timeout_ms))
            .map_err(|err| CallError(err.to_string()))
    })
    .await
    .map_err(|err| CallError(err.to_string()))??;

    let markdown = render_ui_work_scheduler_table(&report);
    Ok(json!({
        "ok": report.passed,
        "verdict": report.verdict,
        "report": report,
        "markdown": markdown,
    }))
}

#[derive(Deserialize)]
struct UiFleetBeaconsArgs {
    #[serde(default)]
    target_keys: Vec<String>,
    #[serde(default)]
    urls: Vec<String>,
    #[serde(default)]
    discover: bool,
    #[serde(default)]
    timeout_ms: Option<u64>,
}

async fn ui_fleet_beacons(core: &Core, arguments: Value) -> CallResult {
    let req: UiFleetBeaconsArgs = args("esp.ui_fleet_beacons", arguments)?;
    let timeout_ms = req
        .timeout_ms
        .unwrap_or(DEFAULT_UI_FLEET_BEACONS_TIMEOUT_MS);
    if !(50..=30_000).contains(&timeout_ms) {
        return Err(CallError(format!(
            "esp.ui_fleet_beacons: invalid timeout_ms {timeout_ms} (expected 50..=30000)"
        )));
    }

    let shared = Arc::clone(&core.esp().shared);
    let available: BTreeMap<String, String> = {
        let state = lock(&shared.state);
        let mut map = BTreeMap::new();
        for (id, handle) in &state.tunnels {
            let st = handle.status();
            if st.running {
                map.insert(format!("tunnel:{id}"), st.url);
            }
        }
        for (id, target) in &state.ui_targets {
            map.insert(format!("direct:{id}"), target.url.clone());
        }
        map
    };

    let mut selected: Vec<(String, String)> = Vec::new();
    let mut seen_urls: BTreeSet<String> = BTreeSet::new();

    if !req.target_keys.is_empty() {
        let mut seen_keys = BTreeSet::new();
        for key in &req.target_keys {
            if !seen_keys.insert(key.clone()) {
                continue;
            }
            let url = available.get(key).cloned().ok_or_else(|| {
                CallError(format!("unknown or inactive Device UI target key {key:?}"))
            })?;
            seen_urls.insert(url.clone());
            selected.push((key.clone(), url));
        }
    } else if req.urls.is_empty() && !req.discover {
        for (key, url) in available {
            if seen_urls.insert(url.clone()) {
                selected.push((key, url));
            }
        }
    }

    for raw_url in &req.urls {
        let valid =
            validate_direct_device_http_url(raw_url).map_err(|err| CallError(err.to_string()))?;
        if seen_urls.insert(valid.normalized_url.clone()) {
            let label = slug_for_device_url(&valid.normalized_url);
            selected.push((label, valid.normalized_url));
        }
    }

    let discover_flag = req.discover;
    let report = tokio::task::spawn_blocking(move || -> Result<_, CallError> {
        let mut targets = selected;
        if discover_flag {
            let disc_cfg = UiNetDiscoverConfig {
                timeout: Duration::from_millis(
                    timeout_ms.min(DEFAULT_HTTP_DISCOVER_TIMEOUT.as_millis() as u64),
                ),
                ..UiNetDiscoverConfig::default()
            };
            let disc = discover_ui_net_endpoints(&SystemNetInterfaceSource, &disc_cfg)
                .map_err(|err| CallError(err.to_string()))?;
            for ep in disc.endpoints {
                if seen_urls.insert(ep.url.clone()) {
                    let label = slug_for_device_url(&ep.url);
                    targets.push((label, ep.url));
                }
            }
        }
        fetch_fleet_ui_fleet_beacons(&targets, Duration::from_millis(timeout_ms))
            .map_err(|err| CallError(err.to_string()))
    })
    .await
    .map_err(|err| CallError(err.to_string()))??;

    let markdown = render_ui_fleet_beacons_table(&report);
    Ok(json!({
        "ok": report.passed,
        "verdict": report.verdict,
        "report": report,
        "markdown": markdown,
    }))
}

#[derive(Deserialize)]
struct UiVisionComplianceArgs {
    #[serde(default)]
    target_keys: Vec<String>,
    #[serde(default)]
    urls: Vec<String>,
    #[serde(default)]
    discover: bool,
    #[serde(default)]
    timeout_ms: Option<u64>,
}

async fn ui_vision_compliance(core: &Core, arguments: Value) -> CallResult {
    let req: UiVisionComplianceArgs = args("esp.ui_vision_compliance", arguments)?;
    let timeout_ms = req
        .timeout_ms
        .unwrap_or(DEFAULT_UI_VISION_COMPLIANCE_TIMEOUT_MS);
    if !(50..=30_000).contains(&timeout_ms) {
        return Err(CallError(format!(
            "esp.ui_vision_compliance: invalid timeout_ms {timeout_ms} (expected 50..=30000)"
        )));
    }

    let shared = Arc::clone(&core.esp().shared);
    let available: BTreeMap<String, String> = {
        let state = lock(&shared.state);
        let mut map = BTreeMap::new();
        for (id, handle) in &state.tunnels {
            let st = handle.status();
            if st.running {
                map.insert(format!("tunnel:{id}"), st.url);
            }
        }
        for (id, target) in &state.ui_targets {
            map.insert(format!("direct:{id}"), target.url.clone());
        }
        map
    };

    let mut selected: Vec<(String, String)> = Vec::new();
    let mut seen_urls: BTreeSet<String> = BTreeSet::new();

    if !req.target_keys.is_empty() {
        let mut seen_keys = BTreeSet::new();
        for key in &req.target_keys {
            if !seen_keys.insert(key.clone()) {
                continue;
            }
            let url = available.get(key).cloned().ok_or_else(|| {
                CallError(format!("unknown or inactive Device UI target key {key:?}"))
            })?;
            seen_urls.insert(url.clone());
            selected.push((key.clone(), url));
        }
    } else if req.urls.is_empty() && !req.discover {
        for (key, url) in available {
            if seen_urls.insert(url.clone()) {
                selected.push((key, url));
            }
        }
    }

    for raw_url in &req.urls {
        let valid =
            validate_direct_device_http_url(raw_url).map_err(|err| CallError(err.to_string()))?;
        if seen_urls.insert(valid.normalized_url.clone()) {
            let label = slug_for_device_url(&valid.normalized_url);
            selected.push((label, valid.normalized_url));
        }
    }

    let discover_flag = req.discover;
    let report = tokio::task::spawn_blocking(move || -> Result<_, CallError> {
        let mut targets = selected;
        if discover_flag {
            let disc_cfg = UiNetDiscoverConfig {
                timeout: Duration::from_millis(
                    timeout_ms.min(DEFAULT_HTTP_DISCOVER_TIMEOUT.as_millis() as u64),
                ),
                ..UiNetDiscoverConfig::default()
            };
            let disc = discover_ui_net_endpoints(&SystemNetInterfaceSource, &disc_cfg)
                .map_err(|err| CallError(err.to_string()))?;
            for ep in disc.endpoints {
                if seen_urls.insert(ep.url.clone()) {
                    let label = slug_for_device_url(&ep.url);
                    targets.push((label, ep.url));
                }
            }
        }
        fetch_fleet_ui_vision_compliance(&targets, Duration::from_millis(timeout_ms))
            .map_err(|err| CallError(err.to_string()))
    })
    .await
    .map_err(|err| CallError(err.to_string()))??;

    let markdown = render_ui_vision_compliance_table(&report);
    Ok(json!({
        "ok": report.passed,
        "verdict": report.verdict,
        "report": report,
        "markdown": markdown,
    }))
}

#[derive(Deserialize)]
struct UiVisionBudgetArgs {
    #[serde(default)]
    target_keys: Vec<String>,
    #[serde(default)]
    urls: Vec<String>,
    #[serde(default)]
    discover: bool,
    #[serde(default)]
    timeout_ms: Option<u64>,
}

async fn ui_vision_budget(core: &Core, arguments: Value) -> CallResult {
    let req: UiVisionBudgetArgs = args("esp.ui_vision_budget", arguments)?;
    let timeout_ms = req
        .timeout_ms
        .unwrap_or(DEFAULT_UI_VISION_BUDGET_TIMEOUT_MS);
    if !(50..=30_000).contains(&timeout_ms) {
        return Err(CallError(format!(
            "esp.ui_vision_budget: invalid timeout_ms {timeout_ms} (expected 50..=30000)"
        )));
    }

    let shared = Arc::clone(&core.esp().shared);
    let available: BTreeMap<String, String> = {
        let state = lock(&shared.state);
        let mut map = BTreeMap::new();
        for (id, handle) in &state.tunnels {
            let st = handle.status();
            if st.running {
                map.insert(format!("tunnel:{id}"), st.url);
            }
        }
        for (id, target) in &state.ui_targets {
            map.insert(format!("direct:{id}"), target.url.clone());
        }
        map
    };

    let mut selected: Vec<(String, String)> = Vec::new();
    let mut seen_urls: BTreeSet<String> = BTreeSet::new();

    if !req.target_keys.is_empty() {
        let mut seen_keys = BTreeSet::new();
        for key in &req.target_keys {
            if !seen_keys.insert(key.clone()) {
                continue;
            }
            let url = available.get(key).cloned().ok_or_else(|| {
                CallError(format!("unknown or inactive Device UI target key {key:?}"))
            })?;
            seen_urls.insert(url.clone());
            selected.push((key.clone(), url));
        }
    } else if req.urls.is_empty() && !req.discover {
        for (key, url) in available {
            if seen_urls.insert(url.clone()) {
                selected.push((key, url));
            }
        }
    }

    for raw_url in &req.urls {
        let valid =
            validate_direct_device_http_url(raw_url).map_err(|err| CallError(err.to_string()))?;
        if seen_urls.insert(valid.normalized_url.clone()) {
            let label = slug_for_device_url(&valid.normalized_url);
            selected.push((label, valid.normalized_url));
        }
    }

    let discover_flag = req.discover;
    let report = tokio::task::spawn_blocking(move || -> Result<_, CallError> {
        let mut targets = selected;
        if discover_flag {
            let disc_cfg = UiNetDiscoverConfig {
                timeout: Duration::from_millis(
                    timeout_ms.min(DEFAULT_HTTP_DISCOVER_TIMEOUT.as_millis() as u64),
                ),
                ..UiNetDiscoverConfig::default()
            };
            let disc = discover_ui_net_endpoints(&SystemNetInterfaceSource, &disc_cfg)
                .map_err(|err| CallError(err.to_string()))?;
            for ep in disc.endpoints {
                if seen_urls.insert(ep.url.clone()) {
                    let label = slug_for_device_url(&ep.url);
                    targets.push((label, ep.url));
                }
            }
        }
        fetch_fleet_ui_vision_budget(&targets, Duration::from_millis(timeout_ms))
            .map_err(|err| CallError(err.to_string()))
    })
    .await
    .map_err(|err| CallError(err.to_string()))??;

    let markdown = render_ui_vision_budget_table(&report);
    Ok(json!({
        "ok": report.passed,
        "verdict": report.verdict,
        "report": report,
        "markdown": markdown,
    }))
}

#[derive(Deserialize)]
struct UiCameraIntegrityArgs {
    #[serde(default)]
    target_keys: Vec<String>,
    #[serde(default)]
    urls: Vec<String>,
    #[serde(default)]
    discover: bool,
    #[serde(default)]
    timeout_ms: Option<u64>,
}

async fn ui_camera_integrity(core: &Core, arguments: Value) -> CallResult {
    let req: UiCameraIntegrityArgs = args("esp.ui_camera_integrity", arguments)?;
    let timeout_ms = req
        .timeout_ms
        .unwrap_or(DEFAULT_UI_CAMERA_INTEGRITY_TIMEOUT_MS);
    if !(50..=30_000).contains(&timeout_ms) {
        return Err(CallError(format!(
            "esp.ui_camera_integrity: invalid timeout_ms {timeout_ms} (expected 50..=30000)"
        )));
    }

    let shared = Arc::clone(&core.esp().shared);
    let available: BTreeMap<String, String> = {
        let state = lock(&shared.state);
        let mut map = BTreeMap::new();
        for (id, handle) in &state.tunnels {
            let st = handle.status();
            if st.running {
                map.insert(format!("tunnel:{id}"), st.url);
            }
        }
        for (id, target) in &state.ui_targets {
            map.insert(format!("direct:{id}"), target.url.clone());
        }
        map
    };

    let mut selected: Vec<(String, String)> = Vec::new();
    let mut seen_urls: BTreeSet<String> = BTreeSet::new();

    if !req.target_keys.is_empty() {
        let mut seen_keys = BTreeSet::new();
        for key in &req.target_keys {
            if !seen_keys.insert(key.clone()) {
                continue;
            }
            let url = available.get(key).cloned().ok_or_else(|| {
                CallError(format!("unknown or inactive Device UI target key {key:?}"))
            })?;
            seen_urls.insert(url.clone());
            selected.push((key.clone(), url));
        }
    } else if req.urls.is_empty() && !req.discover {
        for (key, url) in available {
            if seen_urls.insert(url.clone()) {
                selected.push((key, url));
            }
        }
    }

    for raw_url in &req.urls {
        let valid =
            validate_direct_device_http_url(raw_url).map_err(|err| CallError(err.to_string()))?;
        if seen_urls.insert(valid.normalized_url.clone()) {
            let label = slug_for_device_url(&valid.normalized_url);
            selected.push((label, valid.normalized_url));
        }
    }

    let discover_flag = req.discover;
    let report = tokio::task::spawn_blocking(move || -> Result<_, CallError> {
        let mut targets = selected;
        if discover_flag {
            let disc_cfg = UiNetDiscoverConfig {
                timeout: Duration::from_millis(
                    timeout_ms.min(DEFAULT_HTTP_DISCOVER_TIMEOUT.as_millis() as u64),
                ),
                ..UiNetDiscoverConfig::default()
            };
            let disc = discover_ui_net_endpoints(&SystemNetInterfaceSource, &disc_cfg)
                .map_err(|err| CallError(err.to_string()))?;
            for ep in disc.endpoints {
                if seen_urls.insert(ep.url.clone()) {
                    let label = slug_for_device_url(&ep.url);
                    targets.push((label, ep.url));
                }
            }
        }
        fetch_fleet_ui_camera_integrity(&targets, Duration::from_millis(timeout_ms))
            .map_err(|err| CallError(err.to_string()))
    })
    .await
    .map_err(|err| CallError(err.to_string()))??;

    let markdown = render_ui_camera_integrity_table(&report);
    Ok(json!({
        "ok": report.passed,
        "verdict": report.verdict,
        "report": report,
        "markdown": markdown,
    }))
}

#[derive(Deserialize)]
struct UiRelayLinkArgs {
    #[serde(default)]
    target_keys: Vec<String>,
    #[serde(default)]
    urls: Vec<String>,
    #[serde(default)]
    discover: bool,
    #[serde(default)]
    timeout_ms: Option<u64>,
}

async fn ui_relay_link(core: &Core, arguments: Value) -> CallResult {
    let req: UiRelayLinkArgs = args("esp.ui_relay_link", arguments)?;
    let timeout_ms = req.timeout_ms.unwrap_or(DEFAULT_UI_RELAY_LINK_TIMEOUT_MS);
    if !(50..=30_000).contains(&timeout_ms) {
        return Err(CallError(format!(
            "esp.ui_relay_link: invalid timeout_ms {timeout_ms} (expected 50..=30000)"
        )));
    }

    let shared = Arc::clone(&core.esp().shared);
    let available: BTreeMap<String, String> = {
        let state = lock(&shared.state);
        let mut map = BTreeMap::new();
        for (id, handle) in &state.tunnels {
            let st = handle.status();
            if st.running {
                map.insert(format!("tunnel:{id}"), st.url);
            }
        }
        for (id, target) in &state.ui_targets {
            map.insert(format!("direct:{id}"), target.url.clone());
        }
        map
    };

    let mut selected: Vec<(String, String)> = Vec::new();
    let mut seen_urls: BTreeSet<String> = BTreeSet::new();

    if !req.target_keys.is_empty() {
        let mut seen_keys = BTreeSet::new();
        for key in &req.target_keys {
            if !seen_keys.insert(key.clone()) {
                continue;
            }
            let url = available.get(key).cloned().ok_or_else(|| {
                CallError(format!("unknown or inactive Device UI target key {key:?}"))
            })?;
            seen_urls.insert(url.clone());
            selected.push((key.clone(), url));
        }
    } else if req.urls.is_empty() && !req.discover {
        for (key, url) in available {
            if seen_urls.insert(url.clone()) {
                selected.push((key, url));
            }
        }
    }

    for raw_url in &req.urls {
        let valid =
            validate_direct_device_http_url(raw_url).map_err(|err| CallError(err.to_string()))?;
        if seen_urls.insert(valid.normalized_url.clone()) {
            let label = slug_for_device_url(&valid.normalized_url);
            selected.push((label, valid.normalized_url));
        }
    }

    let discover_flag = req.discover;
    let report = tokio::task::spawn_blocking(move || -> Result<_, CallError> {
        let mut targets = selected;
        if discover_flag {
            let disc_cfg = UiNetDiscoverConfig {
                timeout: Duration::from_millis(
                    timeout_ms.min(DEFAULT_HTTP_DISCOVER_TIMEOUT.as_millis() as u64),
                ),
                ..UiNetDiscoverConfig::default()
            };
            let disc = discover_ui_net_endpoints(&SystemNetInterfaceSource, &disc_cfg)
                .map_err(|err| CallError(err.to_string()))?;
            for ep in disc.endpoints {
                if seen_urls.insert(ep.url.clone()) {
                    let label = slug_for_device_url(&ep.url);
                    targets.push((label, ep.url));
                }
            }
        }
        fetch_fleet_ui_relay_link(&targets, Duration::from_millis(timeout_ms))
            .map_err(|err| CallError(err.to_string()))
    })
    .await
    .map_err(|err| CallError(err.to_string()))??;

    let markdown = render_ui_relay_link_table(&report);
    Ok(json!({
        "ok": report.passed,
        "verdict": report.verdict,
        "report": report,
        "markdown": markdown,
    }))
}

#[derive(Deserialize)]
struct UiDisplayHealthArgs {
    #[serde(default)]
    target_keys: Vec<String>,
    #[serde(default)]
    urls: Vec<String>,
    #[serde(default)]
    discover: bool,
    #[serde(default)]
    timeout_ms: Option<u64>,
}

async fn ui_display_health(core: &Core, arguments: Value) -> CallResult {
    let req: UiDisplayHealthArgs = args("esp.ui_display_health", arguments)?;
    let timeout_ms = req
        .timeout_ms
        .unwrap_or(DEFAULT_UI_DISPLAY_HEALTH_TIMEOUT_MS);
    if !(50..=30_000).contains(&timeout_ms) {
        return Err(CallError(format!(
            "esp.ui_display_health: invalid timeout_ms {timeout_ms} (expected 50..=30000)"
        )));
    }

    let shared = Arc::clone(&core.esp().shared);
    let available: BTreeMap<String, String> = {
        let state = lock(&shared.state);
        let mut map = BTreeMap::new();
        for (id, handle) in &state.tunnels {
            let st = handle.status();
            if st.running {
                map.insert(format!("tunnel:{id}"), st.url);
            }
        }
        for (id, target) in &state.ui_targets {
            map.insert(format!("direct:{id}"), target.url.clone());
        }
        map
    };

    let mut selected: Vec<(String, String)> = Vec::new();
    let mut seen_urls: BTreeSet<String> = BTreeSet::new();

    if !req.target_keys.is_empty() {
        let mut seen_keys = BTreeSet::new();
        for key in &req.target_keys {
            if !seen_keys.insert(key.clone()) {
                continue;
            }
            let url = available.get(key).cloned().ok_or_else(|| {
                CallError(format!("unknown or inactive Device UI target key {key:?}"))
            })?;
            seen_urls.insert(url.clone());
            selected.push((key.clone(), url));
        }
    } else if req.urls.is_empty() && !req.discover {
        for (key, url) in available {
            if seen_urls.insert(url.clone()) {
                selected.push((key, url));
            }
        }
    }

    for raw_url in &req.urls {
        let valid =
            validate_direct_device_http_url(raw_url).map_err(|err| CallError(err.to_string()))?;
        if seen_urls.insert(valid.normalized_url.clone()) {
            let label = slug_for_device_url(&valid.normalized_url);
            selected.push((label, valid.normalized_url));
        }
    }

    let discover_flag = req.discover;
    let report = tokio::task::spawn_blocking(move || -> Result<_, CallError> {
        let mut targets = selected;
        if discover_flag {
            let disc_cfg = UiNetDiscoverConfig {
                timeout: Duration::from_millis(
                    timeout_ms.min(DEFAULT_HTTP_DISCOVER_TIMEOUT.as_millis() as u64),
                ),
                ..UiNetDiscoverConfig::default()
            };
            let disc = discover_ui_net_endpoints(&SystemNetInterfaceSource, &disc_cfg)
                .map_err(|err| CallError(err.to_string()))?;
            for ep in disc.endpoints {
                if seen_urls.insert(ep.url.clone()) {
                    let label = slug_for_device_url(&ep.url);
                    targets.push((label, ep.url));
                }
            }
        }
        fetch_fleet_ui_display_health(&targets, Duration::from_millis(timeout_ms))
            .map_err(|err| CallError(err.to_string()))
    })
    .await
    .map_err(|err| CallError(err.to_string()))??;

    let markdown = render_ui_display_health_markdown(&report);
    Ok(json!({
        "ok": report.ok,
        "verdict": report.worst_verdict,
        "report": report,
        "markdown": markdown,
    }))
}

#[derive(Deserialize)]
struct UiMediaReceiptArgs {
    #[serde(default)]
    target_keys: Vec<String>,
    #[serde(default)]
    urls: Vec<String>,
    #[serde(default)]
    discover: bool,
    #[serde(default)]
    timeout_ms: Option<u64>,
}

async fn ui_media_receipt(core: &Core, arguments: Value) -> CallResult {
    let req: UiMediaReceiptArgs = args("esp.ui_media_receipt", arguments)?;
    let timeout_ms = req
        .timeout_ms
        .unwrap_or(DEFAULT_UI_MEDIA_RECEIPT_TIMEOUT_MS);
    if !(50..=30_000).contains(&timeout_ms) {
        return Err(CallError(format!(
            "esp.ui_media_receipt: invalid timeout_ms {timeout_ms} (expected 50..=30000)"
        )));
    }

    let shared = Arc::clone(&core.esp().shared);
    let available: BTreeMap<String, String> = {
        let state = lock(&shared.state);
        let mut map = BTreeMap::new();
        for (id, handle) in &state.tunnels {
            let st = handle.status();
            if st.running {
                map.insert(format!("tunnel:{id}"), st.url);
            }
        }
        for (id, target) in &state.ui_targets {
            map.insert(format!("direct:{id}"), target.url.clone());
        }
        map
    };

    let mut selected: Vec<(String, String)> = Vec::new();
    let mut seen_urls: BTreeSet<String> = BTreeSet::new();

    if !req.target_keys.is_empty() {
        let mut seen_keys = BTreeSet::new();
        for key in &req.target_keys {
            if !seen_keys.insert(key.clone()) {
                continue;
            }
            let url = available.get(key).cloned().ok_or_else(|| {
                CallError(format!("unknown or inactive Device UI target key {key:?}"))
            })?;
            seen_urls.insert(url.clone());
            selected.push((key.clone(), url));
        }
    } else if req.urls.is_empty() && !req.discover {
        for (key, url) in available {
            if seen_urls.insert(url.clone()) {
                selected.push((key, url));
            }
        }
    }

    for raw_url in &req.urls {
        let valid =
            validate_direct_device_http_url(raw_url).map_err(|err| CallError(err.to_string()))?;
        if seen_urls.insert(valid.normalized_url.clone()) {
            let label = slug_for_device_url(&valid.normalized_url);
            selected.push((label, valid.normalized_url));
        }
    }

    let discover_flag = req.discover;
    let report = tokio::task::spawn_blocking(move || -> Result<_, CallError> {
        let mut targets = selected;
        if discover_flag {
            let disc_cfg = UiNetDiscoverConfig {
                timeout: Duration::from_millis(
                    timeout_ms.min(DEFAULT_HTTP_DISCOVER_TIMEOUT.as_millis() as u64),
                ),
                ..UiNetDiscoverConfig::default()
            };
            let disc = discover_ui_net_endpoints(&SystemNetInterfaceSource, &disc_cfg)
                .map_err(|err| CallError(err.to_string()))?;
            for ep in disc.endpoints {
                if seen_urls.insert(ep.url.clone()) {
                    let label = slug_for_device_url(&ep.url);
                    targets.push((label, ep.url));
                }
            }
        }
        fetch_fleet_ui_media_receipt(&targets, Duration::from_millis(timeout_ms))
            .map_err(|err| CallError(err.to_string()))
    })
    .await
    .map_err(|err| CallError(err.to_string()))??;

    let markdown = render_ui_media_receipt_markdown(&report);
    Ok(json!({
        "ok": report.ok,
        "verdict": report.worst_overall,
        "report": report,
        "markdown": markdown,
    }))
}

#[derive(Debug, Deserialize)]
struct UiNodeExecutiveArgs {
    #[serde(default)]
    target_keys: Vec<String>,
    #[serde(default)]
    urls: Vec<String>,
    #[serde(default)]
    discover: bool,
    #[serde(default)]
    timeout_ms: Option<u64>,
}

async fn ui_node_executive(core: &Core, arguments: Value) -> CallResult {
    let req: UiNodeExecutiveArgs = args("esp.ui_node_executive", arguments)?;
    let timeout_ms = req
        .timeout_ms
        .unwrap_or(DEFAULT_UI_NODE_EXECUTIVE_TIMEOUT_MS);
    if !(50..=30_000).contains(&timeout_ms) {
        return Err(CallError(format!(
            "esp.ui_node_executive: invalid timeout_ms {timeout_ms} (expected 50..=30000)"
        )));
    }

    let shared = Arc::clone(&core.esp().shared);
    let available: BTreeMap<String, String> = {
        let state = lock(&shared.state);
        let mut map = BTreeMap::new();
        for (id, handle) in &state.tunnels {
            let st = handle.status();
            if st.running {
                map.insert(format!("tunnel:{id}"), st.url);
            }
        }
        for (id, target) in &state.ui_targets {
            map.insert(format!("direct:{id}"), target.url.clone());
        }
        map
    };

    let mut selected: Vec<(String, String)> = Vec::new();
    let mut seen_urls: BTreeSet<String> = BTreeSet::new();

    if !req.target_keys.is_empty() {
        let mut seen_keys = BTreeSet::new();
        for key in &req.target_keys {
            if !seen_keys.insert(key.clone()) {
                continue;
            }
            let url = available.get(key).cloned().ok_or_else(|| {
                CallError(format!("unknown or inactive Device UI target key {key:?}"))
            })?;
            seen_urls.insert(url.clone());
            selected.push((key.clone(), url));
        }
    } else if req.urls.is_empty() && !req.discover {
        for (key, url) in available {
            if seen_urls.insert(url.clone()) {
                selected.push((key, url));
            }
        }
    }

    for raw_url in &req.urls {
        let valid =
            validate_direct_device_http_url(raw_url).map_err(|err| CallError(err.to_string()))?;
        if seen_urls.insert(valid.normalized_url.clone()) {
            let label = slug_for_device_url(&valid.normalized_url);
            selected.push((label, valid.normalized_url));
        }
    }

    let discover_flag = req.discover;
    let report = tokio::task::spawn_blocking(move || -> Result<_, CallError> {
        let mut targets = selected;
        if discover_flag {
            let disc_cfg = UiNetDiscoverConfig {
                timeout: Duration::from_millis(
                    timeout_ms.min(DEFAULT_HTTP_DISCOVER_TIMEOUT.as_millis() as u64),
                ),
                ..UiNetDiscoverConfig::default()
            };
            let disc = discover_ui_net_endpoints(&SystemNetInterfaceSource, &disc_cfg)
                .map_err(|err| CallError(err.to_string()))?;
            for ep in disc.endpoints {
                if seen_urls.insert(ep.url.clone()) {
                    let label = slug_for_device_url(&ep.url);
                    targets.push((label, ep.url));
                }
            }
        }
        fetch_fleet_ui_node_executive(&targets, Duration::from_millis(timeout_ms))
            .map_err(|err| CallError(err.to_string()))
    })
    .await
    .map_err(|err| CallError(err.to_string()))??;

    let markdown = render_ui_node_executive_markdown(&report);
    Ok(json!({
        "ok": report.ok,
        "verdict": report.worst_overall,
        "report": report,
        "markdown": markdown,
    }))
}

#[derive(Debug, Deserialize)]
struct UiFleetExecutiveArgs {
    #[serde(default)]
    target_keys: Vec<String>,
    #[serde(default)]
    urls: Vec<String>,
    #[serde(default)]
    discover: bool,
    #[serde(default)]
    timeout_ms: Option<u64>,
}

async fn ui_fleet_executive(core: &Core, arguments: Value) -> CallResult {
    let req: UiFleetExecutiveArgs = args("esp.ui_fleet_executive", arguments)?;
    let timeout_ms = req
        .timeout_ms
        .unwrap_or(DEFAULT_UI_FLEET_EXECUTIVE_TIMEOUT_MS);
    if !(50..=30_000).contains(&timeout_ms) {
        return Err(CallError(format!(
            "esp.ui_fleet_executive: invalid timeout_ms {timeout_ms} (expected 50..=30000)"
        )));
    }

    let shared = Arc::clone(&core.esp().shared);
    let available: BTreeMap<String, String> = {
        let state = lock(&shared.state);
        let mut map = BTreeMap::new();
        for (id, handle) in &state.tunnels {
            let st = handle.status();
            if st.running {
                map.insert(format!("tunnel:{id}"), st.url);
            }
        }
        for (id, target) in &state.ui_targets {
            map.insert(format!("direct:{id}"), target.url.clone());
        }
        map
    };

    let mut selected: Vec<(String, String)> = Vec::new();
    let mut seen_urls: BTreeSet<String> = BTreeSet::new();

    if !req.target_keys.is_empty() {
        let mut seen_keys = BTreeSet::new();
        for key in &req.target_keys {
            if !seen_keys.insert(key.clone()) {
                continue;
            }
            let url = available.get(key).cloned().ok_or_else(|| {
                CallError(format!("unknown or inactive Device UI target key {key:?}"))
            })?;
            seen_urls.insert(url.clone());
            selected.push((key.clone(), url));
        }
    } else if req.urls.is_empty() && !req.discover {
        for (key, url) in available {
            if seen_urls.insert(url.clone()) {
                selected.push((key, url));
            }
        }
    }

    for raw_url in &req.urls {
        let valid =
            validate_direct_device_http_url(raw_url).map_err(|err| CallError(err.to_string()))?;
        if seen_urls.insert(valid.normalized_url.clone()) {
            let label = slug_for_device_url(&valid.normalized_url);
            selected.push((label, valid.normalized_url));
        }
    }

    let discover_flag = req.discover;
    let report = tokio::task::spawn_blocking(move || -> Result<_, CallError> {
        let mut targets = selected;
        if discover_flag {
            let disc_cfg = UiNetDiscoverConfig {
                timeout: Duration::from_millis(
                    timeout_ms.min(DEFAULT_HTTP_DISCOVER_TIMEOUT.as_millis() as u64),
                ),
                ..UiNetDiscoverConfig::default()
            };
            let disc = discover_ui_net_endpoints(&SystemNetInterfaceSource, &disc_cfg)
                .map_err(|err| CallError(err.to_string()))?;
            for ep in disc.endpoints {
                if seen_urls.insert(ep.url.clone()) {
                    let label = slug_for_device_url(&ep.url);
                    targets.push((label, ep.url));
                }
            }
        }
        fetch_fleet_ui_fleet_executive(&targets, Duration::from_millis(timeout_ms))
            .map_err(|err| CallError(err.to_string()))
    })
    .await
    .map_err(|err| CallError(err.to_string()))??;

    let markdown = render_ui_fleet_executive_markdown(&report);
    Ok(json!({
        "ok": report.ok,
        "verdict": report.worst_verdict,
        "report": report,
        "markdown": markdown,
    }))
}

#[derive(Debug, Deserialize)]
struct UiOpsHealthArgs {
    #[serde(default)]
    target_keys: Vec<String>,
    #[serde(default)]
    urls: Vec<String>,
    #[serde(default)]
    discover: bool,
    #[serde(default)]
    timeout_ms: Option<u64>,
}

async fn ui_ops_health(core: &Core, arguments: Value) -> CallResult {
    let req: UiOpsHealthArgs = args("esp.ui_ops_health", arguments)?;
    let timeout_ms = req.timeout_ms.unwrap_or(DEFAULT_UI_OPS_HEALTH_TIMEOUT_MS);
    if !(50..=30_000).contains(&timeout_ms) {
        return Err(CallError(format!(
            "esp.ui_ops_health: invalid timeout_ms {timeout_ms} (expected 50..=30000)"
        )));
    }

    let shared = Arc::clone(&core.esp().shared);
    let available: BTreeMap<String, String> = {
        let state = lock(&shared.state);
        let mut map = BTreeMap::new();
        for (id, handle) in &state.tunnels {
            let st = handle.status();
            if st.running {
                map.insert(format!("tunnel:{id}"), st.url);
            }
        }
        for (id, target) in &state.ui_targets {
            map.insert(format!("direct:{id}"), target.url.clone());
        }
        map
    };

    let mut selected: Vec<(String, String)> = Vec::new();
    let mut seen_urls: BTreeSet<String> = BTreeSet::new();

    if !req.target_keys.is_empty() {
        let mut seen_keys = BTreeSet::new();
        for key in &req.target_keys {
            if !seen_keys.insert(key.clone()) {
                continue;
            }
            let url = available.get(key).cloned().ok_or_else(|| {
                CallError(format!("unknown or inactive Device UI target key {key:?}"))
            })?;
            seen_urls.insert(url.clone());
            selected.push((key.clone(), url));
        }
    } else if req.urls.is_empty() && !req.discover {
        for (key, url) in available {
            if seen_urls.insert(url.clone()) {
                selected.push((key, url));
            }
        }
    }

    for raw_url in &req.urls {
        let valid =
            validate_direct_device_http_url(raw_url).map_err(|err| CallError(err.to_string()))?;
        if seen_urls.insert(valid.normalized_url.clone()) {
            let label = slug_for_device_url(&valid.normalized_url);
            selected.push((label, valid.normalized_url));
        }
    }

    let discover_flag = req.discover;
    let report = tokio::task::spawn_blocking(move || -> Result<_, CallError> {
        let mut targets = selected;
        if discover_flag {
            let disc_cfg = UiNetDiscoverConfig {
                timeout: Duration::from_millis(
                    timeout_ms.min(DEFAULT_HTTP_DISCOVER_TIMEOUT.as_millis() as u64),
                ),
                ..UiNetDiscoverConfig::default()
            };
            let disc = discover_ui_net_endpoints(&SystemNetInterfaceSource, &disc_cfg)
                .map_err(|err| CallError(err.to_string()))?;
            for ep in disc.endpoints {
                if seen_urls.insert(ep.url.clone()) {
                    let label = slug_for_device_url(&ep.url);
                    targets.push((label, ep.url));
                }
            }
        }
        fetch_fleet_ui_ops_health(&targets, Duration::from_millis(timeout_ms))
            .map_err(|err| CallError(err.to_string()))
    })
    .await
    .map_err(|err| CallError(err.to_string()))??;

    let markdown = render_ui_ops_health_markdown(&report);
    Ok(json!({
        "ok": report.ok,
        "verdict": report.worst_overall,
        "report": report,
        "markdown": markdown,
    }))
}

#[derive(Debug, Deserialize)]
struct UiReliabilityArgs {
    #[serde(default)]
    target_keys: Vec<String>,
    #[serde(default)]
    urls: Vec<String>,
    #[serde(default)]
    discover: bool,
    #[serde(default)]
    timeout_ms: Option<u64>,
}

async fn ui_reliability(core: &Core, arguments: Value) -> CallResult {
    let req: UiReliabilityArgs = args("esp.ui_reliability", arguments)?;
    let timeout_ms = req.timeout_ms.unwrap_or(DEFAULT_UI_RELIABILITY_TIMEOUT_MS);
    if !(50..=30_000).contains(&timeout_ms) {
        return Err(CallError(format!(
            "esp.ui_reliability: invalid timeout_ms {timeout_ms} (expected 50..=30000)"
        )));
    }

    let shared = Arc::clone(&core.esp().shared);
    let available: BTreeMap<String, String> = {
        let state = lock(&shared.state);
        let mut map = BTreeMap::new();
        for (id, handle) in &state.tunnels {
            let st = handle.status();
            if st.running {
                map.insert(format!("tunnel:{id}"), st.url);
            }
        }
        for (id, target) in &state.ui_targets {
            map.insert(format!("direct:{id}"), target.url.clone());
        }
        map
    };

    let mut selected: Vec<(String, String)> = Vec::new();
    let mut seen_urls: BTreeSet<String> = BTreeSet::new();

    if !req.target_keys.is_empty() {
        let mut seen_keys = BTreeSet::new();
        for key in &req.target_keys {
            if !seen_keys.insert(key.clone()) {
                continue;
            }
            let url = available.get(key).cloned().ok_or_else(|| {
                CallError(format!("unknown or inactive Device UI target key {key:?}"))
            })?;
            seen_urls.insert(url.clone());
            selected.push((key.clone(), url));
        }
    } else if req.urls.is_empty() && !req.discover {
        for (key, url) in available {
            if seen_urls.insert(url.clone()) {
                selected.push((key, url));
            }
        }
    }

    for raw_url in &req.urls {
        let valid =
            validate_direct_device_http_url(raw_url).map_err(|err| CallError(err.to_string()))?;
        if seen_urls.insert(valid.normalized_url.clone()) {
            let label = slug_for_device_url(&valid.normalized_url);
            selected.push((label, valid.normalized_url));
        }
    }

    let discover_flag = req.discover;
    let report = tokio::task::spawn_blocking(move || -> Result<_, CallError> {
        let mut targets = selected;
        if discover_flag {
            let disc_cfg = UiNetDiscoverConfig {
                timeout: Duration::from_millis(
                    timeout_ms.min(DEFAULT_HTTP_DISCOVER_TIMEOUT.as_millis() as u64),
                ),
                ..UiNetDiscoverConfig::default()
            };
            let disc = discover_ui_net_endpoints(&SystemNetInterfaceSource, &disc_cfg)
                .map_err(|err| CallError(err.to_string()))?;
            for ep in disc.endpoints {
                if seen_urls.insert(ep.url.clone()) {
                    let label = slug_for_device_url(&ep.url);
                    targets.push((label, ep.url));
                }
            }
        }
        fetch_fleet_ui_reliability(&targets, Duration::from_millis(timeout_ms))
            .map_err(|err| CallError(err.to_string()))
    })
    .await
    .map_err(|err| CallError(err.to_string()))??;

    let markdown = render_ui_reliability_markdown(&report);
    Ok(json!({
        "ok": report.ok,
        "verdict": report.worst_overall,
        "report": report,
        "markdown": markdown,
    }))
}

#[derive(Debug, Deserialize)]
struct UiPeripheralsHealthArgs {
    #[serde(default)]
    target_keys: Vec<String>,
    #[serde(default)]
    urls: Vec<String>,
    #[serde(default)]
    discover: bool,
    #[serde(default)]
    timeout_ms: Option<u64>,
}

async fn ui_peripherals_health(core: &Core, arguments: Value) -> CallResult {
    let req: UiPeripheralsHealthArgs = args("esp.ui_peripherals_health", arguments)?;
    let timeout_ms = req
        .timeout_ms
        .unwrap_or(DEFAULT_UI_PERIPHERALS_HEALTH_TIMEOUT_MS);
    if !(50..=30_000).contains(&timeout_ms) {
        return Err(CallError(format!(
            "esp.ui_peripherals_health: invalid timeout_ms {timeout_ms} (expected 50..=30000)"
        )));
    }

    let shared = Arc::clone(&core.esp().shared);
    let available: BTreeMap<String, String> = {
        let state = lock(&shared.state);
        let mut map = BTreeMap::new();
        for (id, handle) in &state.tunnels {
            let st = handle.status();
            if st.running {
                map.insert(format!("tunnel:{id}"), st.url);
            }
        }
        for (id, target) in &state.ui_targets {
            map.insert(format!("direct:{id}"), target.url.clone());
        }
        map
    };

    let mut selected: Vec<(String, String)> = Vec::new();
    let mut seen_urls: BTreeSet<String> = BTreeSet::new();

    if !req.target_keys.is_empty() {
        let mut seen_keys = BTreeSet::new();
        for key in &req.target_keys {
            if !seen_keys.insert(key.clone()) {
                continue;
            }
            let url = available.get(key).cloned().ok_or_else(|| {
                CallError(format!("unknown or inactive Device UI target key {key:?}"))
            })?;
            seen_urls.insert(url.clone());
            selected.push((key.clone(), url));
        }
    } else if req.urls.is_empty() && !req.discover {
        for (key, url) in available {
            if seen_urls.insert(url.clone()) {
                selected.push((key, url));
            }
        }
    }

    for raw_url in &req.urls {
        let valid =
            validate_direct_device_http_url(raw_url).map_err(|err| CallError(err.to_string()))?;
        if seen_urls.insert(valid.normalized_url.clone()) {
            let label = slug_for_device_url(&valid.normalized_url);
            selected.push((label, valid.normalized_url));
        }
    }

    let discover_flag = req.discover;
    let report = tokio::task::spawn_blocking(move || -> Result<_, CallError> {
        let mut targets = selected;
        if discover_flag {
            let disc_cfg = UiNetDiscoverConfig {
                timeout: Duration::from_millis(
                    timeout_ms.min(DEFAULT_HTTP_DISCOVER_TIMEOUT.as_millis() as u64),
                ),
                ..UiNetDiscoverConfig::default()
            };
            let disc = discover_ui_net_endpoints(&SystemNetInterfaceSource, &disc_cfg)
                .map_err(|err| CallError(err.to_string()))?;
            for ep in disc.endpoints {
                if seen_urls.insert(ep.url.clone()) {
                    let label = slug_for_device_url(&ep.url);
                    targets.push((label, ep.url));
                }
            }
        }
        fetch_fleet_ui_peripherals_health(&targets, Duration::from_millis(timeout_ms))
            .map_err(|err| CallError(err.to_string()))
    })
    .await
    .map_err(|err| CallError(err.to_string()))??;

    let markdown = render_ui_peripherals_health_markdown(&report);
    Ok(json!({
        "ok": report.ok,
        "verdict": report.worst_overall,
        "report": report,
        "markdown": markdown,
    }))
}

#[derive(Debug, Deserialize)]
struct UiFullNodeHealthArgs {
    #[serde(default)]
    target_keys: Vec<String>,
    #[serde(default)]
    urls: Vec<String>,
    #[serde(default)]
    discover: bool,
    #[serde(default)]
    timeout_ms: Option<u64>,
}

async fn ui_full_node_health(core: &Core, arguments: Value) -> CallResult {
    let req: UiFullNodeHealthArgs = args("esp.ui_full_node_health", arguments)?;
    let timeout_ms = req
        .timeout_ms
        .unwrap_or(DEFAULT_UI_FULL_NODE_HEALTH_TIMEOUT_MS);
    if !(50..=30_000).contains(&timeout_ms) {
        return Err(CallError(format!(
            "esp.ui_full_node_health: invalid timeout_ms {timeout_ms} (expected 50..=30000)"
        )));
    }

    let shared = Arc::clone(&core.esp().shared);
    let available: BTreeMap<String, String> = {
        let state = lock(&shared.state);
        let mut map = BTreeMap::new();
        for (id, handle) in &state.tunnels {
            let st = handle.status();
            if st.running {
                map.insert(format!("tunnel:{id}"), st.url);
            }
        }
        for (id, target) in &state.ui_targets {
            map.insert(format!("direct:{id}"), target.url.clone());
        }
        map
    };

    let mut selected: Vec<(String, String)> = Vec::new();
    let mut seen_urls: BTreeSet<String> = BTreeSet::new();

    if !req.target_keys.is_empty() {
        let mut seen_keys = BTreeSet::new();
        for key in &req.target_keys {
            if !seen_keys.insert(key.clone()) {
                continue;
            }
            let url = available.get(key).cloned().ok_or_else(|| {
                CallError(format!("unknown or inactive Device UI target key {key:?}"))
            })?;
            seen_urls.insert(url.clone());
            selected.push((key.clone(), url));
        }
    } else if req.urls.is_empty() && !req.discover {
        for (key, url) in available {
            if seen_urls.insert(url.clone()) {
                selected.push((key, url));
            }
        }
    }

    for raw_url in &req.urls {
        let valid =
            validate_direct_device_http_url(raw_url).map_err(|err| CallError(err.to_string()))?;
        if seen_urls.insert(valid.normalized_url.clone()) {
            let label = slug_for_device_url(&valid.normalized_url);
            selected.push((label, valid.normalized_url));
        }
    }

    let discover_flag = req.discover;
    let report = tokio::task::spawn_blocking(move || -> Result<_, CallError> {
        let mut targets = selected;
        if discover_flag {
            let disc_cfg = UiNetDiscoverConfig {
                timeout: Duration::from_millis(
                    timeout_ms.min(DEFAULT_HTTP_DISCOVER_TIMEOUT.as_millis() as u64),
                ),
                ..UiNetDiscoverConfig::default()
            };
            let disc = discover_ui_net_endpoints(&SystemNetInterfaceSource, &disc_cfg)
                .map_err(|err| CallError(err.to_string()))?;
            for ep in disc.endpoints {
                if seen_urls.insert(ep.url.clone()) {
                    let label = slug_for_device_url(&ep.url);
                    targets.push((label, ep.url));
                }
            }
        }
        fetch_fleet_ui_full_node_health(&targets, Duration::from_millis(timeout_ms))
            .map_err(|err| CallError(err.to_string()))
    })
    .await
    .map_err(|err| CallError(err.to_string()))??;

    let markdown = render_ui_full_node_health_markdown(&report);
    Ok(json!({
        "ok": report.ok,
        "verdict": report.worst_overall,
        "report": report,
        "markdown": markdown,
    }))
}

#[derive(Debug, Deserialize)]
struct UiFullFleetHealthArgs {
    #[serde(default)]
    target_keys: Vec<String>,
    #[serde(default)]
    urls: Vec<String>,
    #[serde(default)]
    discover: bool,
    #[serde(default)]
    timeout_ms: Option<u64>,
}

async fn ui_full_fleet_health(core: &Core, arguments: Value) -> CallResult {
    let req: UiFullFleetHealthArgs = args("esp.ui_full_fleet_health", arguments)?;
    let timeout_ms = req
        .timeout_ms
        .unwrap_or(DEFAULT_UI_FULL_FLEET_HEALTH_TIMEOUT_MS);
    if !(50..=30_000).contains(&timeout_ms) {
        return Err(CallError(format!(
            "esp.ui_full_fleet_health: invalid timeout_ms {timeout_ms} (expected 50..=30000)"
        )));
    }

    let shared = Arc::clone(&core.esp().shared);
    let available: BTreeMap<String, String> = {
        let state = lock(&shared.state);
        let mut map = BTreeMap::new();
        for (id, handle) in &state.tunnels {
            let st = handle.status();
            if st.running {
                map.insert(format!("tunnel:{id}"), st.url);
            }
        }
        for (id, target) in &state.ui_targets {
            map.insert(format!("direct:{id}"), target.url.clone());
        }
        map
    };

    let mut selected: Vec<(String, String)> = Vec::new();
    let mut seen_urls: BTreeSet<String> = BTreeSet::new();

    if !req.target_keys.is_empty() {
        let mut seen_keys = BTreeSet::new();
        for key in &req.target_keys {
            if !seen_keys.insert(key.clone()) {
                continue;
            }
            let url = available.get(key).cloned().ok_or_else(|| {
                CallError(format!("unknown or inactive Device UI target key {key:?}"))
            })?;
            seen_urls.insert(url.clone());
            selected.push((key.clone(), url));
        }
    } else if req.urls.is_empty() && !req.discover {
        for (key, url) in available {
            if seen_urls.insert(url.clone()) {
                selected.push((key, url));
            }
        }
    }

    for raw_url in &req.urls {
        let valid =
            validate_direct_device_http_url(raw_url).map_err(|err| CallError(err.to_string()))?;
        if seen_urls.insert(valid.normalized_url.clone()) {
            let label = slug_for_device_url(&valid.normalized_url);
            selected.push((label, valid.normalized_url));
        }
    }

    let discover_flag = req.discover;
    let report = tokio::task::spawn_blocking(move || -> Result<_, CallError> {
        let mut targets = selected;
        if discover_flag {
            let disc_cfg = UiNetDiscoverConfig {
                timeout: Duration::from_millis(
                    timeout_ms.min(DEFAULT_HTTP_DISCOVER_TIMEOUT.as_millis() as u64),
                ),
                ..UiNetDiscoverConfig::default()
            };
            let disc = discover_ui_net_endpoints(&SystemNetInterfaceSource, &disc_cfg)
                .map_err(|err| CallError(err.to_string()))?;
            for ep in disc.endpoints {
                if seen_urls.insert(ep.url.clone()) {
                    let label = slug_for_device_url(&ep.url);
                    targets.push((label, ep.url));
                }
            }
        }
        fetch_fleet_ui_full_fleet_health(&targets, Duration::from_millis(timeout_ms))
            .map_err(|err| CallError(err.to_string()))
    })
    .await
    .map_err(|err| CallError(err.to_string()))??;

    let markdown = render_ui_full_fleet_health_markdown(&report);
    Ok(json!({
        "ok": report.ok,
        "verdict": report.worst_overall,
        "report": report,
        "markdown": markdown,
    }))
}

#[derive(Debug, Deserialize)]
struct UiVisionPacingArgs {
    #[serde(default)]
    target_keys: Vec<String>,
    #[serde(default)]
    urls: Vec<String>,
    #[serde(default)]
    discover: bool,
    #[serde(default)]
    timeout_ms: Option<u64>,
}

async fn ui_vision_pacing(core: &Core, arguments: Value) -> CallResult {
    let req: UiVisionPacingArgs = args("esp.ui_vision_pacing", arguments)?;
    let timeout_ms = req
        .timeout_ms
        .unwrap_or(DEFAULT_UI_VISION_PACING_TIMEOUT_MS);
    if !(50..=30_000).contains(&timeout_ms) {
        return Err(CallError(format!(
            "esp.ui_vision_pacing: invalid timeout_ms {timeout_ms} (expected 50..=30000)"
        )));
    }

    let shared = Arc::clone(&core.esp().shared);
    let available: BTreeMap<String, String> = {
        let state = lock(&shared.state);
        let mut map = BTreeMap::new();
        for (id, handle) in &state.tunnels {
            let st = handle.status();
            if st.running {
                map.insert(format!("tunnel:{id}"), st.url);
            }
        }
        for (id, target) in &state.ui_targets {
            map.insert(format!("direct:{id}"), target.url.clone());
        }
        map
    };

    let mut selected: Vec<(String, String)> = Vec::new();
    let mut seen_urls: BTreeSet<String> = BTreeSet::new();

    if !req.target_keys.is_empty() {
        let mut seen_keys = BTreeSet::new();
        for key in &req.target_keys {
            if !seen_keys.insert(key.clone()) {
                continue;
            }
            let url = available.get(key).cloned().ok_or_else(|| {
                CallError(format!("unknown or inactive Device UI target key {key:?}"))
            })?;
            seen_urls.insert(url.clone());
            selected.push((key.clone(), url));
        }
    } else if req.urls.is_empty() && !req.discover {
        for (key, url) in available {
            if seen_urls.insert(url.clone()) {
                selected.push((key, url));
            }
        }
    }

    for raw_url in &req.urls {
        let valid =
            validate_direct_device_http_url(raw_url).map_err(|err| CallError(err.to_string()))?;
        if seen_urls.insert(valid.normalized_url.clone()) {
            let label = slug_for_device_url(&valid.normalized_url);
            selected.push((label, valid.normalized_url));
        }
    }

    let discover_flag = req.discover;
    let report = tokio::task::spawn_blocking(move || -> Result<_, CallError> {
        let mut targets = selected;
        if discover_flag {
            let disc_cfg = UiNetDiscoverConfig {
                timeout: Duration::from_millis(
                    timeout_ms.min(DEFAULT_HTTP_DISCOVER_TIMEOUT.as_millis() as u64),
                ),
                ..UiNetDiscoverConfig::default()
            };
            let disc = discover_ui_net_endpoints(&SystemNetInterfaceSource, &disc_cfg)
                .map_err(|err| CallError(err.to_string()))?;
            for ep in disc.endpoints {
                if seen_urls.insert(ep.url.clone()) {
                    let label = slug_for_device_url(&ep.url);
                    targets.push((label, ep.url));
                }
            }
        }
        fetch_fleet_ui_vision_pacing(&targets, Duration::from_millis(timeout_ms))
            .map_err(|err| CallError(err.to_string()))
    })
    .await
    .map_err(|err| CallError(err.to_string()))??;

    let markdown = render_ui_vision_pacing_markdown(&report);
    Ok(json!({
        "ok": report.ok,
        "verdict": report.worst_overall,
        "report": report,
        "markdown": markdown,
    }))
}

#[derive(Debug, Deserialize)]
struct UiComputeEfficiencyArgs {
    #[serde(default)]
    target_keys: Vec<String>,
    #[serde(default)]
    urls: Vec<String>,
    #[serde(default)]
    discover: bool,
    #[serde(default)]
    timeout_ms: Option<u64>,
}

async fn ui_compute_efficiency(core: &Core, arguments: Value) -> CallResult {
    let req: UiComputeEfficiencyArgs = args("esp.ui_compute_efficiency", arguments)?;
    let timeout_ms = req
        .timeout_ms
        .unwrap_or(DEFAULT_UI_COMPUTE_EFFICIENCY_TIMEOUT_MS);
    if !(50..=30_000).contains(&timeout_ms) {
        return Err(CallError(format!(
            "esp.ui_compute_efficiency: invalid timeout_ms {timeout_ms} (expected 50..=30000)"
        )));
    }

    let shared = Arc::clone(&core.esp().shared);
    let available: BTreeMap<String, String> = {
        let state = lock(&shared.state);
        let mut map = BTreeMap::new();
        for (id, handle) in &state.tunnels {
            let st = handle.status();
            if st.running {
                map.insert(format!("tunnel:{id}"), st.url);
            }
        }
        for (id, target) in &state.ui_targets {
            map.insert(format!("direct:{id}"), target.url.clone());
        }
        map
    };

    let mut selected: Vec<(String, String)> = Vec::new();
    let mut seen_urls: BTreeSet<String> = BTreeSet::new();

    if !req.target_keys.is_empty() {
        let mut seen_keys = BTreeSet::new();
        for key in &req.target_keys {
            if !seen_keys.insert(key.clone()) {
                continue;
            }
            let url = available.get(key).cloned().ok_or_else(|| {
                CallError(format!("unknown or inactive Device UI target key {key:?}"))
            })?;
            seen_urls.insert(url.clone());
            selected.push((key.clone(), url));
        }
    } else if req.urls.is_empty() && !req.discover {
        for (key, url) in available {
            if seen_urls.insert(url.clone()) {
                selected.push((key, url));
            }
        }
    }

    for raw_url in &req.urls {
        let valid =
            validate_direct_device_http_url(raw_url).map_err(|err| CallError(err.to_string()))?;
        if seen_urls.insert(valid.normalized_url.clone()) {
            let label = slug_for_device_url(&valid.normalized_url);
            selected.push((label, valid.normalized_url));
        }
    }

    let discover_flag = req.discover;
    let report = tokio::task::spawn_blocking(move || -> Result<_, CallError> {
        let mut targets = selected;
        if discover_flag {
            let disc_cfg = UiNetDiscoverConfig {
                timeout: Duration::from_millis(
                    timeout_ms.min(DEFAULT_HTTP_DISCOVER_TIMEOUT.as_millis() as u64),
                ),
                ..UiNetDiscoverConfig::default()
            };
            let disc = discover_ui_net_endpoints(&SystemNetInterfaceSource, &disc_cfg)
                .map_err(|err| CallError(err.to_string()))?;
            for ep in disc.endpoints {
                if seen_urls.insert(ep.url.clone()) {
                    let label = slug_for_device_url(&ep.url);
                    targets.push((label, ep.url));
                }
            }
        }
        fetch_fleet_ui_compute_efficiency(&targets, Duration::from_millis(timeout_ms))
            .map_err(|err| CallError(err.to_string()))
    })
    .await
    .map_err(|err| CallError(err.to_string()))??;

    let markdown = render_ui_compute_efficiency_markdown(&report);
    Ok(json!({
        "ok": report.ok,
        "verdict": report.worst_overall,
        "report": report,
        "markdown": markdown,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_cfg_and_frame_handles_full_v2_json_and_r8_frame() {
        let records = [
            CaptureRecord {
                ts_ms: 100,
                seq: 1,
                port: "/dev/ttyACM0".into(),
                serial: None,
                line: r#"[CFG] {"board":"esp32p4","camera":"ov5647","family":"16h5","mode":"tag","threshold":128,"decimate":2,"led":[0,180,220],"fps_cap":0}"#.into(),
            },
            CaptureRecord {
                ts_ms: 200,
                seq: 2,
                port: "/dev/ttyACM0".into(),
                serial: None,
                line: "[FRAME] w=80 h=60 fmt=r8 b64=AAAA".into(),
            },
        ];
        let (cfg, frame) = parse_cfg_and_frame(records.iter());
        let cfg = cfg.expect("cfg parsed");
        assert_eq!(cfg.get("board").map(String::as_str), Some("esp32p4"));
        assert_eq!(cfg.get("camera").map(String::as_str), Some("ov5647"));
        assert_eq!(cfg.get("family").map(String::as_str), Some("16h5"));
        assert_eq!(cfg.get("mode").map(String::as_str), Some("tag"));
        assert_eq!(cfg.get("threshold").map(String::as_str), Some("128"));
        assert_eq!(cfg.get("decimate").map(String::as_str), Some("2"));
        assert_eq!(cfg.get("led").map(String::as_str), Some("0,180,220"));
        assert_eq!(cfg.get("fps_cap").map(String::as_str), Some("0"));
        let frame = frame.expect("frame parsed");
        assert_eq!(frame["w"].as_f64(), Some(80.0));
        assert_eq!(frame["h"].as_f64(), Some(60.0));
        assert_eq!(frame["fmt"].as_str(), Some("r8"));
        assert_eq!(frame["b64"].as_str(), Some("AAAA"));
    }
}
