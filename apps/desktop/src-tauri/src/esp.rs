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
    BenchTableFormat, BoardInfo, CaptureConfig, CaptureOpener, CaptureRecord, DEFAULT_BAUD,
    DefaultCaptureOpener, DiagnosticsConfig, DiagnosticsReport, DiagnosticsSeverity, EspError,
    EspflashRunner, FlashOptions, FlashOutcome, FleetCaptureSummary, FleetFlashReport,
    FleetMatchStatus, FleetPlan, PROOF_LIST_FORMAT, PROOF_LIST_VERSION, PROOF_REPORT_HTML_FILE,
    PortSelector, PortSource, ProofArchiveConfig, ProofBundleConfig, ProofBundleListReport,
    ProofBundleSummary, ProofDiffConfig, ProofDiffFormat, RELEASE_PREFLIGHT_FORMAT,
    RELEASE_PREFLIGHT_VERSION, RELEASE_SEAL_VERIFY_FORMAT, RELEASE_SEAL_VERIFY_VERSION,
    RecoverOutcome, ResetAfter, ResetBefore, SerialFault, SerialImageBinding, SerialPortInfo,
    SoakGateConfig, SoakGateReport, SoakTelemetrySummary, SubprocessRunner, SysfsPortSource,
    UsbFilter, analyze_capture_diagnostics, archive_proof_bundle, build_bench_table,
    build_proof_bundle, capture_serial, check_fleet_health, default_fail_patterns,
    diff_proof_bundles, discover_ports, evaluate_soak_gate, execute_fleet_flash,
    export_gaia_hardware_proof, extract_proof_archive, flash_bin, fleet_capture,
    init_bindings_template, list_proof_bundles, load_bindings_file, plan_fleet_flash,
    preflight_release_bundle, probe_board, recover_board, render_bench_table, render_proof_diff,
    render_release_preflight_table, render_release_seal_table, select_port,
    summarize_serial_faults, summarize_telemetry_lines, verify_manifest, verify_proof_archive,
    verify_proof_bundle, verify_release_merkle_seal, write_proof_bundle_report,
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

#[derive(Default)]
struct State {
    next_op: u64,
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
    dirty_watches: BTreeSet<String>,
}

struct Shared {
    backend: EspBackend,
    state: Mutex<State>,
    dirty: Notify,
    /// The in-process local server's ports: a port is let go before espflash opens it and taken back after.
    device_ports: Arc<crate::mcu::DevicePorts>,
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
    pub fn new(backend: EspBackend, device_ports: Arc<crate::mcu::DevicePorts>) -> Self {
        Self {
            shared: Arc::new(Shared {
                backend,
                state: Mutex::new(State::default()),
                dirty: Notify::new(),
                device_ports,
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
        json!({
            "devices": devices,
            "fleet": state.last_fleet,
            "capture": state.last_capture,
            "soak_gate": state.last_soak_gate,
            "proof_bundle": state.last_proof_bundle,
            "diagnostics": state.last_diagnostics,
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
                let state = lock(&self.0.state);
                for slot in state.watches.values() {
                    slot.stop.store(true, Ordering::Relaxed);
                }
                if let Some(stop) = &state.capture_stop {
                    stop.store(true, Ordering::Relaxed);
                }
            }
        }
        let _guard = StopWatchesOnDrop(Arc::clone(&self.shared));
        core.publish(TOPIC, self.overview());
        let mut events = core.events().subscribe();
        loop {
            tokio::select! {
                () = self.shared.dirty.notified() => {
                    self.publish_dirty(&core);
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

        // Pause every active serial watch across all claimed devices so serial FDs are closed
        // before espflash opens them.
        let mut paused_watches = Vec::new();
        for dev in &devices {
            if pause_watch_for_claim(&self.0, dev).await {
                paused_watches.push(dev.clone());
            }
        }
        // The local server lets the claimed ports go, so espflash can open them (Orion opens no port another
        // program has open, and gives up one it holds only when asked).
        let released = release_claimed_ports(&self.0, &devices);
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
        listen_again_after_claim(&self.0, &released);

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

/// A port the local server let go for a claim: its path, and its USB serial number where it says one.
struct Released {
    path: String,
    usb_serial: Option<String>,
}

/// Asks the local server to let go of each claimed device's port. A port it does not list is not held.
fn release_claimed_ports(shared: &Arc<Shared>, devices: &[String]) -> Vec<Released> {
    let paths: Vec<String> = {
        let state = lock(&shared.state);
        devices
            .iter()
            .filter_map(|dev| state.ports_by_device.get(dev).cloned())
            .collect()
    };
    let listed = shared.device_ports.ports();
    paths
        .into_iter()
        .filter(|path| shared.device_ports.release(path))
        .map(|path| Released {
            usb_serial: listed
                .iter()
                .find(|port| port.path == path)
                .and_then(|port| port.usb.as_ref()?.serial.clone()),
            path,
        })
        .collect()
}

/// Gives the claimed ports back to the local server. A chip whose USB serial port came back under another
/// path after the flash (a USB-JTAG re-enumeration) is taken back there too, by its USB serial number.
fn listen_again_after_claim(shared: &Arc<Shared>, released: &[Released]) {
    if released.is_empty() {
        return;
    }
    for port in released {
        shared.device_ports.listen_again(&port.path);
    }
    for listed in shared.device_ports.ports() {
        let same_chip = listed
            .usb
            .as_ref()
            .and_then(|usb| usb.serial.as_deref())
            .is_some_and(|serial| {
                released
                    .iter()
                    .any(|port| port.usb_serial.as_deref() == Some(serial))
            });
        if same_chip && listed.state == "released" {
            shared.device_ports.listen_again(&listed.path);
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A claim lets the local server's port go before espflash opens it and gives it back after: the board on
    /// it is served again.
    #[cfg(feature = "sim")]
    #[test]
    fn a_claim_lets_the_local_servers_port_go_and_takes_it_back() {
        use atlas_sim_node::mcu::{McuIdentity, SimMcu};
        use orion::local_server::{Candidate, PortSource};

        let mcu = SimMcu::start(McuIdentity {
            board: "sim-board".into(),
            shown: "Simulated board".into(),
            chip: "esp32-sim".into(),
            chip_id: 1,
        })
        .expect("the board's port");
        let path = mcu.path().to_owned();
        let ports = Arc::new(crate::mcu::DevicePorts::start(PortSource::Listed(
            Arc::new(move || {
                vec![Candidate {
                    path: path.clone(),
                    usb: None,
                }]
            }),
        )));
        let path = mcu.path().display().to_string();
        let state_of = |ports: &crate::mcu::DevicePorts| {
            ports
                .ports()
                .into_iter()
                .find(|port| port.path == path)
                .map(|port| port.state)
        };
        let wait_for = |want: &str| {
            let deadline = std::time::Instant::now() + Duration::from_secs(20);
            while state_of(&ports) != Some(want) {
                assert!(
                    std::time::Instant::now() < deadline,
                    "never {want}: {:?}",
                    ports.ports()
                );
                std::thread::sleep(Duration::from_millis(50));
            }
        };
        wait_for("serving");
        let shared = Arc::new(Shared {
            backend: EspBackend::disabled(),
            state: Mutex::new(State::default()),
            dirty: Notify::new(),
            device_ports: Arc::clone(&ports),
        });
        lock(&shared.state)
            .ports_by_device
            .insert("espressif:board".into(), path.clone());
        let released = release_claimed_ports(&shared, &["espressif:board".to_owned()]);
        assert_eq!(released.len(), 1);
        wait_for("released");
        listen_again_after_claim(&shared, &released);
        wait_for("serving");
    }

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
