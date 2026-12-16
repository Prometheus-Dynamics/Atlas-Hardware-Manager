//! Espressif chips on this computer's USB serial ports, flashed with `espflash` (the Flash page's Espressif rows).
//!
//! - **The ports** (topic [`TOPIC`], `ports`): every USB serial port the [`UsbFilter`] lets through (`0x303a`, plus
//!   the exact `vid:pid:serial` entries of `ATLAS_ESP_ALLOW_USB`), read from sysfs without opening one. Each says
//!   its chip's key (`espressif:<USB serial>`) and, when the local server serves a HeliOS device on it, that
//!   device's id (`hosted`), so the Flash page names it as the device. A port with no device is a plain port, by
//!   its path and USB serial.
//! - **The calls**: `esp.ports` (the same list, once), `esp.probe` (the ROM loader's board info), `esp.flash` (a
//!   Gaia `flash-manifest.json`, verified before the port is touched), `esp.flash_bin` (a `.bin` written at an
//!   offset, 0 by default; a Gaia `.image` is checked against the `gaia.firmware-manifest` beside it first, and
//!   written for its chip), `esp.recover` (erase, then write; a manifest), `esp.pick_firmware` (the file dialog).
//!   Each runs as an `atlas-jobs` job ([`KIND`]) under a quiet [`DeviceClaim`] on the chip; its state is in the
//!   topic's `devices`.
//! - **The local server lets the port go first.** It holds a port exclusively while it serves it, so the job asks
//!   it to release the port before `espflash` opens it, and to listen again after. A chip whose port came back under
//!   another path after the flash (a USB-JTAG re-enumeration) is taken back there, by its USB serial number.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use async_trait::async_trait;
use atlas_driver::DriverError;
use atlas_espressif::{
    BoardInfo, EspError, EspflashRunner, FIRMWARE_MANIFEST_FORMAT, FlashOptions, FlashOutcome,
    PortSelector, PortSource, RecoverOutcome, ResetAfter, ResetBefore, SerialPortInfo,
    SubprocessRunner, SysfsPortSource, UsbFilter, discover_ports, firmware_beside, flash_bin,
    probe_board, recover_board, select_port, verify_manifest,
};
use atlas_jobs::{DeviceClaim, Event, JobKind, JobRecord, JobStatus};
use atlas_types::DeviceKey;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::Notify;

use crate::call::{CallError, CallResult, args};
use crate::core::{Core, now_ms};

/// Whole-snapshot topic: the ports and each chip's last operation.
pub const TOPIC: &str = "esp";
/// `atlas-jobs` job kind for Espressif probe, flash, and recover operations.
pub const KIND: &str = "esp-op";
/// How often the ports are read for the topic.
const READ_EVERY: Duration = Duration::from_secs(1);

/// The chips espflash knows, by the name a firmware file carries (longest first, so `esp32s3` is not `esp32`).
const CHIPS: [&str; 6] = [
    "esp32p4", "esp32s3", "esp32c6", "esp32c5", "esp32c3", "esp32",
];

/// Where the ports are read and how espflash is run.
pub struct EspBackend {
    pub ports: Arc<dyn PortSource>,
    pub runner: Arc<dyn EspflashRunner>,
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
            "the microcontroller runner is disabled in this mode".into(),
        ))
    }
}

impl EspBackend {
    /// This computer's ports from sysfs and the system's `espflash`, through `filter`.
    #[must_use]
    pub fn real(filter: UsbFilter) -> Self {
        Self {
            ports: Arc::new(SysfsPortSource::new()),
            runner: Arc::new(SubprocessRunner::new()),
            filter,
        }
    }

    /// No ports and no espflash: a build with no Espressif backend touches nothing on the computer.
    #[must_use]
    pub fn disabled() -> Self {
        Self {
            ports: Arc::new(EmptyPorts),
            runner: Arc::new(DisabledRunner),
            filter: UsbFilter::espressif_only(),
        }
    }
}

#[derive(Clone, Debug)]
enum OpSpec {
    Probe {
        port: SerialPortInfo,
        chip: Option<String>,
        opts: FlashOptions,
    },
    Write {
        port: SerialPortInfo,
        image_path: PathBuf,
        /// `None`: read from the chip's ROM loader first.
        chip: Option<String>,
        offset: u32,
        opts: FlashOptions,
        /// Erase the whole flash before writing.
        erase: bool,
    },
}

impl OpSpec {
    fn port(&self) -> &SerialPortInfo {
        match self {
            Self::Probe { port, .. } | Self::Write { port, .. } => port,
        }
    }

    fn kind_label(&self) -> &'static str {
        match self {
            Self::Probe { .. } => "probe",
            Self::Write { erase: false, .. } => "flash",
            Self::Write { erase: true, .. } => "recover",
        }
    }
}

/// One chip's last operation, in topic [`TOPIC`].
#[derive(Clone, Debug, Serialize)]
pub struct EspOpStatus {
    pub op: String,
    pub kind: &'static str,
    pub job: u64,
    pub status: &'static str,
    /// The firmware file written.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub board: Option<BoardInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flash: Option<FlashOutcome>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recover: Option<RecoverOutcome>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// The chip did not enter its ROM loader by itself: hold BOOT while it resets.
    pub needs_manual_boot: bool,
    pub updated_ms: u64,
}

/// One port the filter lets through, as the Flash page lists it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct EspPort {
    pub path: String,
    /// The chip's key, what the `esp.*` calls and topic's `devices` name it by.
    pub device: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub serial: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub product: Option<String>,
    /// The HeliOS device the local server serves on it: its id in the inventory.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hosted: Option<String>,
}

#[derive(Default)]
struct State {
    next_op: u64,
    pending: BTreeMap<String, OpSpec>,
    ops_by_device: BTreeMap<String, EspOpStatus>,
    ports_by_device: BTreeMap<String, String>,
    ports: Vec<EspPort>,
}

struct Shared {
    backend: EspBackend,
    state: Mutex<State>,
    dirty: Notify,
    /// The in-process local server's ports: a port is let go before espflash opens it and taken back after.
    device_ports: Arc<crate::mcu::DevicePorts>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|error| error.into_inner())
}

/// The Espressif ports and their jobs, held by [`Core`].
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

    /// The `atlas-jobs` [`JobKind`] that runs probe, flash and recover jobs under a quiet [`DeviceClaim`].
    #[must_use]
    pub fn kind(&self) -> Arc<dyn JobKind> {
        Arc::new(EspOpKind(Arc::clone(&self.shared)))
    }

    fn overview(&self) -> Value {
        let state = lock(&self.shared.state);
        let devices: BTreeMap<&String, Value> = state
            .ops_by_device
            .iter()
            .map(|(device, op)| {
                let port = state
                    .ports_by_device
                    .get(device)
                    .cloned()
                    .unwrap_or_default();
                (
                    device,
                    json!({ "device": device, "port": port, "last_op": op }),
                )
            })
            .collect();
        json!({ "ports": state.ports, "devices": devices })
    }

    fn job_changed(&self, job: &JobRecord) {
        let step_op = job.steps.first().map(String::as_str);
        let mut state = lock(&self.shared.state);
        if let Some(entry) = state
            .ops_by_device
            .values_mut()
            .find(|op| op.job == job.id.0 || step_op == Some(op.op.as_str()))
        {
            entry.job = job.id.0;
            apply_job_status(&job.status, entry);
            drop(state);
            self.shared.dirty.notify_one();
        }
    }

    /// Reads the ports again: through the filter, each named by the HeliOS device served on it.
    async fn read_ports(&self, core: &Core) -> bool {
        let shared = Arc::clone(&self.shared);
        let Ok(Ok(found)) = tokio::task::spawn_blocking(move || {
            discover_ports(shared.backend.ports.as_ref(), &shared.backend.filter)
        })
        .await
        else {
            return false;
        };
        let served = self.shared.device_ports.ports();
        let ports: Vec<EspPort> = found
            .iter()
            .filter_map(|port| {
                let path = port.path.display().to_string();
                let device = device_key_for_port(port).ok()?.to_string();
                let resource = served
                    .iter()
                    .find(|listed| listed.path == path)
                    .and_then(|listed| listed.device.clone());
                let hosted = resource.and_then(|resource| hosted_device(core, &resource));
                Some(EspPort {
                    path,
                    device,
                    // As the USB device reports it, for the person reading it; the key above is normalized.
                    serial: port
                        .serial
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned),
                    product: port.product.clone(),
                    hosted,
                })
            })
            .collect();
        let mut state = lock(&self.shared.state);
        if state.ports == ports {
            return false;
        }
        state.ports = ports;
        true
    }

    /// Background loop (spawned once by [`Core`]): keeps topic [`TOPIC`] current.
    pub async fn follow(self, core: Core) {
        self.read_ports(&core).await;
        core.publish(TOPIC, self.overview());
        let mut events = core.events().subscribe();
        let mut tick = tokio::time::interval(READ_EVERY);
        loop {
            tokio::select! {
                () = self.shared.dirty.notified() => core.publish(TOPIC, self.overview()),
                _ = tick.tick() => {
                    if self.read_ports(&core).await {
                        core.publish(TOPIC, self.overview());
                    }
                }
                event = events.recv() => match event {
                    Ok(Event::Job { job }) if job.kind == KIND => self.job_changed(&job),
                    Ok(_) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => return,
                }
            }
        }
    }
}

/// The inventory id of the device served as `resource`, when the inventory has it.
fn hosted_device(core: &Core, resource: &str) -> Option<String> {
    core.with_inventory(|inventory| {
        inventory
            .all()
            .into_iter()
            .find(|record| {
                record
                    .identity
                    .attributes
                    .get(atlas_board::hosted::RESOURCE)
                    .is_some_and(|named| named == resource)
            })
            .map(|record| record.key.to_string())
    })
}

fn apply_job_status(job_status: &JobStatus, entry: &mut EspOpStatus) {
    let keep_first = |error: &mut Option<String>, msg: &str| {
        if error.is_none() {
            *error = Some(msg.to_owned());
        }
    };
    entry.status = match job_status {
        JobStatus::Queued => "queued",
        JobStatus::Running => "running",
        JobStatus::Retrying { error, .. } => {
            keep_first(&mut entry.error, error);
            "retrying"
        }
        JobStatus::Paused => "paused",
        JobStatus::Done => "done",
        JobStatus::Failed { reason } => {
            keep_first(&mut entry.error, reason);
            "failed"
        }
        JobStatus::Unknown { reason, .. } => {
            keep_first(&mut entry.error, reason);
            "unknown"
        }
        JobStatus::Cancelled => "cancelled",
        JobStatus::Interrupted { .. } => "interrupted",
    };
    entry.updated_ms = now_ms();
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

    async fn run_step(&self, claim: &DeviceClaim, step: &str) -> Result<(), DriverError> {
        let spec = lock(&self.0.state)
            .pending
            .get(step)
            .cloned()
            .ok_or_else(|| {
                DriverError::Incompatible(format!(
                    "microcontroller operation {step} is no longer queued"
                ))
            })?;
        let device = claim
            .devices
            .first()
            .map(ToString::to_string)
            .unwrap_or_default();
        // The local server lets the port go, so espflash can open it (Orion opens no port another program has
        // open, and gives up one it holds only when asked).
        let released = release_claimed_ports(&self.0, std::slice::from_ref(&device));
        let shared = Arc::clone(&self.0);
        let run_spec = spec.clone();
        let outcome = tokio::task::spawn_blocking(move || execute_op(&shared.backend, &run_spec))
            .await
            .map_err(|err| DriverError::Other(format!("microcontroller task panicked: {err}")));
        listen_again_after_claim(&self.0, &released);

        let mut state = lock(&self.0.state);
        let retryable = matches!(&outcome, Ok(Err(err)) if err.is_retryable());
        if !retryable {
            state.pending.remove(step);
        }
        let entry = state.ops_by_device.get_mut(&device);
        let result = match outcome {
            Ok(Ok(result)) => {
                if let Some(entry) = entry {
                    entry.error = None;
                    entry.needs_manual_boot = false;
                    match result {
                        OpResult::Probe(info) => entry.board = Some(info),
                        OpResult::Flash(f) => entry.flash = Some(f),
                        OpResult::Recover(r) => entry.recover = Some(r),
                    }
                }
                // `job_changed` sets `done` once `atlas-jobs` lets the claim go and says so.
                Ok(())
            }
            Ok(Err(err)) => {
                if let Some(entry) = entry {
                    entry.error = Some(err.to_string());
                    entry.needs_manual_boot = err.needs_manual_boot();
                }
                Err(map_esp_error(err))
            }
            Err(err) => {
                if let Some(entry) = entry {
                    entry.error = Some(err.to_string());
                }
                Err(err)
            }
        };
        if let Some(entry) = state.ops_by_device.get_mut(&device) {
            entry.updated_ms = now_ms();
        }
        drop(state);
        self.0.dirty.notify_one();
        result
    }
}

enum OpResult {
    Probe(BoardInfo),
    Flash(FlashOutcome),
    Recover(RecoverOutcome),
}

fn execute_op(backend: &EspBackend, spec: &OpSpec) -> Result<OpResult, EspError> {
    // The port is checked against the filter again right before it is opened.
    let port = select_port(
        backend.ports.as_ref(),
        &backend.filter,
        &PortSelector::Path(spec.port().path.clone()),
    )?;
    match spec {
        OpSpec::Probe { chip, opts, .. } => Ok(OpResult::Probe(probe_board(
            backend.runner.as_ref(),
            &port,
            chip.as_deref(),
            opts,
        )?)),
        OpSpec::Write {
            image_path,
            chip,
            offset,
            opts,
            erase,
            ..
        } => {
            let chip = match chip {
                Some(chip) => chip.clone(),
                None => probe_board(backend.runner.as_ref(), &port, None, opts)?.chip,
            };
            // A board behind a USB-to-UART bridge is written at its faster baud, the default again if its loader
            // refuses it (atlas_espressif::BRIDGE_BAUD).
            let opts = &opts.clone().for_port(&port);
            if *erase {
                recover_board(
                    backend.runner.as_ref(),
                    &port,
                    image_path,
                    &chip,
                    *offset,
                    opts,
                )
                .map(OpResult::Recover)
            } else {
                flash_bin(
                    backend.runner.as_ref(),
                    &port,
                    image_path,
                    &chip,
                    *offset,
                    opts,
                )
                .map(OpResult::Flash)
            }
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
        .map_err(|err| CallError(format!("invalid microcontroller device key: {err}")))
}

/// The port a call names: by chip key (`device`), path (`port`) or USB serial (`serial`), else the only one.
fn resolve_approved_port(
    backend: &EspBackend,
    device: Option<&str>,
    serial: Option<&str>,
    port: Option<&str>,
) -> Result<(DeviceKey, SerialPortInfo), CallError> {
    fn given(value: Option<&str>) -> Option<&str> {
        value.map(str::trim).filter(|s| !s.is_empty())
    }
    let (device, serial, port) = (given(device), given(serial), given(port));
    let chosen = if let Some(dev_str) = device {
        let wanted = DeviceKey::parse(dev_str)
            .ok_or_else(|| CallError(format!("invalid device key {dev_str:?}")))?;
        let found = discover_ports(backend.ports.as_ref(), &backend.filter)
            .map_err(|err| CallError(err.to_string()))?
            .into_iter()
            .find(|p| device_key_for_port(p).ok().as_ref() == Some(&wanted))
            .ok_or_else(|| {
                CallError(format!(
                    "no approved microcontroller USB-serial port matches device {dev_str:?}"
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
        found
    } else {
        let selector = match (port, serial) {
            (Some(p_str), _) => PortSelector::Path(PathBuf::from(p_str)),
            (None, Some(s_str)) => PortSelector::Serial(s_str.to_owned()),
            (None, None) => PortSelector::Auto,
        };
        select_port(backend.ports.as_ref(), &backend.filter, &selector)
            .map_err(|err| CallError(err.to_string()))?
    };
    Ok((device_key_for_port(&chosen)?, chosen))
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

fn parse_reset_before(raw: Option<&str>) -> Result<ResetBefore, CallError> {
    raw.map_or(Ok(ResetBefore::DefaultReset), |s| {
        ResetBefore::parse(s).map_err(|err| CallError(err.to_string()))
    })
}

fn parse_reset_after(raw: Option<&str>) -> Result<ResetAfter, CallError> {
    raw.map_or(Ok(ResetAfter::HardReset), |s| {
        ResetAfter::parse(s).map_err(|err| CallError(err.to_string()))
    })
}

/// Dispatches `esp.*` calls from [`crate::call::call`].
///
/// # Errors
///
/// An unknown call, arguments that are not its own, or why the operation could not be queued.
pub async fn call(core: &Core, name: &str, arguments: Value) -> CallResult {
    match name {
        "esp.ports" => list_ports(core).await,
        "esp.probe" => start_probe(core, arguments).await,
        "esp.flash" => start_manifest_write(core, arguments, false).await,
        "esp.recover" => start_manifest_write(core, arguments, true).await,
        "esp.flash_bin" => start_flash_bin(core, arguments).await,
        "esp.pick_firmware" => pick_firmware(core).await,
        "esp.drop_firmware" => firmware_info(&core.take_drop()?),
        _ => Err(CallError(format!("no call named `{name}` in this build"))),
    }
}

async fn list_ports(core: &Core) -> CallResult {
    let esp = core.esp();
    esp.read_ports(core).await;
    Ok(json!({ "ports": lock(&esp.shared.state).ports }))
}

/// Which port a call is for, and how espflash resets the chip.
#[derive(Deserialize)]
struct Target {
    #[serde(default)]
    device: Option<String>,
    #[serde(default)]
    serial: Option<String>,
    #[serde(default)]
    port: Option<String>,
    #[serde(default)]
    baud: Option<u32>,
    #[serde(default)]
    before: Option<String>,
    #[serde(default)]
    after: Option<String>,
}

impl Target {
    fn opts(&self, baud: Option<u32>) -> Result<FlashOptions, CallError> {
        Ok(FlashOptions {
            baud: self.baud.or(baud),
            before: parse_reset_before(self.before.as_deref())?,
            after: parse_reset_after(self.after.as_deref())?,
        })
    }

    async fn resolve(&self, core: &Core) -> Result<(DeviceKey, SerialPortInfo), CallError> {
        let shared = Arc::clone(&core.esp().shared);
        let (device, serial, port) = (self.device.clone(), self.serial.clone(), self.port.clone());
        tokio::task::spawn_blocking(move || {
            resolve_approved_port(
                &shared.backend,
                device.as_deref(),
                serial.as_deref(),
                port.as_deref(),
            )
        })
        .await
        .map_err(|err| CallError(err.to_string()))?
    }
}

#[derive(Deserialize)]
struct ProbeArgs {
    #[serde(flatten)]
    target: Target,
    #[serde(default)]
    chip: Option<String>,
}

async fn start_probe(core: &Core, arguments: Value) -> CallResult {
    let req: ProbeArgs = args("esp.probe", arguments)?;
    let opts = req.target.opts(None)?;
    let (key, port) = req.target.resolve(core).await?;
    let spec = OpSpec::Probe {
        port: port.clone(),
        chip: req.chip,
        opts,
    };
    submit_esp_op(core, key, port, spec, None).await
}

#[derive(Deserialize)]
struct ManifestArgs {
    #[serde(flatten)]
    target: Target,
    manifest: PathBuf,
    #[serde(default)]
    image: Option<String>,
    #[serde(default)]
    require_sha256sums: bool,
}

/// `esp.flash` / `esp.recover`: the manifest and its image are verified (SHA-256, CRC-32C, the merged image's
/// header, and `SHA256SUMS` when asked) before the port is claimed or touched.
async fn start_manifest_write(core: &Core, arguments: Value, erase: bool) -> CallResult {
    let call_name = if erase { "esp.recover" } else { "esp.flash" };
    let req: ManifestArgs = args(call_name, arguments)?;
    let (manifest, wanted, sums) = (
        req.manifest.clone(),
        req.image.clone(),
        req.require_sha256sums,
    );
    let verified = tokio::task::spawn_blocking(move || {
        let images = verify_manifest(&manifest, sums)
            .map_err(|err| CallError(err.to_string()))?
            .images;
        match wanted.as_deref() {
            Some(wanted) => images
                .into_iter()
                .find(|img| img.name == wanted)
                .ok_or_else(|| {
                    CallError(format!(
                        "manifest {} has no image named {wanted:?}",
                        manifest.display()
                    ))
                }),
            None => {
                let mut images = images.into_iter();
                match (images.next(), images.next()) {
                    (Some(only), None) => Ok(only),
                    (None, _) => Err(CallError("manifest contains no images".into())),
                    (Some(_), Some(_)) => Err(CallError(
                        "manifest has more than one image; pass `image`".into(),
                    )),
                }
            }
        }
    })
    .await
    .map_err(|err| CallError(err.to_string()))??;
    let chip = verified.chip.clone().ok_or_else(|| {
        CallError(format!(
            "manifest image {:?} does not specify a target chip",
            verified.name
        ))
    })?;
    let opts = req.target.opts(verified.baud)?;
    let (key, port) = req.target.resolve(core).await?;
    let verified_json = json!({
        "image": verified.name,
        "chip": chip,
        "offset": verified.flash_offset_hex,
        "format": verified.image_format,
        "size_bytes": verified.size_bytes,
        "sha256": verified.sha256,
        "crc32c": verified.crc32c,
    });
    let spec = OpSpec::Write {
        port: port.clone(),
        image_path: verified.path,
        chip: Some(chip),
        offset: verified.flash_offset,
        opts,
        erase,
    };
    submit_esp_op(core, key, port, spec, Some(verified_json)).await
}

#[derive(Deserialize)]
struct FlashBinArgs {
    #[serde(flatten)]
    target: Target,
    path: PathBuf,
    /// The chip; else the one the file's name says; else the one its ROM loader reports.
    #[serde(default)]
    chip: Option<String>,
    #[serde(default)]
    offset: Option<u32>,
    /// Erase the whole flash before writing.
    #[serde(default)]
    recover: bool,
}

async fn start_flash_bin(core: &Core, arguments: Value) -> CallResult {
    let req: FlashBinArgs = args("esp.flash_bin", arguments)?;
    if !req.path.is_file() {
        return Err(CallError(format!(
            "firmware file {} does not exist",
            req.path.display()
        )));
    }
    // A Gaia `.image` is checked against the manifest beside it before the port is touched.
    let checked = firmware_beside(&req.path).map_err(|err| CallError(err.to_string()))?;
    let asked = req.chip.filter(|chip| !chip.trim().is_empty());
    if let (Some(asked), Some(checked)) = (&asked, &checked)
        && !asked.eq_ignore_ascii_case(&checked.chip)
    {
        return Err(CallError(format!(
            "{} is built for {}, not {asked}",
            req.path.display(),
            checked.chip
        )));
    }
    let opts = req.target.opts(None)?;
    let (key, port) = req.target.resolve(core).await?;
    let chip = asked
        .or_else(|| checked.as_ref().map(|c| c.chip.clone()))
        .or_else(|| chip_named_in(&req.path).map(str::to_owned));
    let offset = req.offset.unwrap_or(0);
    let verified_json = json!({
        "image": req.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        "chip": chip,
        "offset": format!("0x{offset:x}"),
        "format": if checked.is_some() { FIRMWARE_MANIFEST_FORMAT } else { "raw-bin" },
        "sha256": checked.as_ref().map(|c| c.sha256.clone()),
        "size_bytes": std::fs::metadata(&req.path).map(|m| m.len()).unwrap_or(0),
    });
    let spec = OpSpec::Write {
        port: port.clone(),
        image_path: req.path,
        chip,
        offset,
        opts,
        erase: req.recover,
    };
    submit_esp_op(core, key, port, spec, Some(verified_json)).await
}

/// The chip a firmware file's name says (`…-esp32c5-….bin`, Gaia's `helios-esp32-c5-….image`).
fn chip_named_in(path: &Path) -> Option<&'static str> {
    let name: String = path
        .file_name()?
        .to_string_lossy()
        .to_ascii_lowercase()
        .chars()
        .filter(|c| !matches!(c, '-' | '_'))
        .collect();
    CHIPS.into_iter().find(|chip| name.contains(chip))
}

async fn pick_firmware(core: &Core) -> CallResult {
    let picker = core
        .boards()
        .picker()
        .ok_or_else(|| CallError("this build has no file picker for MCU firmware".into()))?;
    let chosen = tokio::task::spawn_blocking(move || {
        picker.pick(
            "Choose MCU firmware (.bin, Gaia .image or flash-manifest.json)",
            &["bin", "image", "json"],
        )
    })
    .await
    .map_err(|err| CallError(err.to_string()))?;
    let Some(path) = chosen else {
        return Ok(Value::Null);
    };
    firmware_info(&path)
}

fn firmware_info(path: &Path) -> CallResult {
    let ext = path.extension().unwrap_or_default();
    let is_manifest = ext.eq_ignore_ascii_case("json");
    if !is_manifest && !ext.eq_ignore_ascii_case("bin") && !ext.eq_ignore_ascii_case("image") {
        return Err(CallError::from(
            "Choose a .bin, .image or flash-manifest.json firmware file.",
        ));
    }
    // A Gaia `.image` says its chip in the manifest beside it, checked here so a bad pair is refused at once.
    let checked = if is_manifest {
        None
    } else {
        firmware_beside(path).map_err(|err| CallError(err.to_string()))?
    };
    let chip = checked
        .map(|c| c.chip)
        .or_else(|| chip_named_in(path).map(str::to_owned));
    Ok(json!({
        "path": path.display().to_string(),
        "name": path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        "size": std::fs::metadata(path).map(|m| m.len()).unwrap_or(0),
        "kind": if is_manifest { "manifest" } else { "bin" },
        "chip": chip,
    }))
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
    let image = verified
        .as_ref()
        .and_then(|v| v["image"].as_str())
        .map(str::to_owned);

    let (op_id, previous) = {
        let mut state = lock(&shared.state);
        state.next_op += 1;
        let op_id = format!("op:{}", state.next_op);
        state.pending.insert(op_id.clone(), spec);
        state
            .ports_by_device
            .insert(device_id.clone(), port_str.clone());
        // In before `jobs().submit()`, so a fast `run_step` or job event finds it.
        let prev = state.ops_by_device.insert(
            device_id.clone(),
            EspOpStatus {
                op: op_id.clone(),
                kind: kind_label,
                job: 0,
                status: "queued",
                image,
                board: None,
                flash: None,
                recover: None,
                error: None,
                needs_manual_boot: false,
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
                        apply_job_status(&record.status, entry);
                    }
                }
            }
            shared.dirty.notify_one();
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
                    Some(prev) => state.ops_by_device.insert(device_id, prev),
                    None => state.ops_by_device.remove(&device_id),
                };
            }
            Err(CallError(err.to_string()))
        }
    }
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
    fn a_firmware_files_name_says_its_chip() {
        assert_eq!(
            chip_named_in(Path::new("/x/fw-esp32s3-merged.bin")),
            Some("esp32s3")
        );
        assert_eq!(
            chip_named_in(Path::new("/x/ESP32C5_app.bin")),
            Some("esp32c5")
        );
        assert_eq!(
            chip_named_in(Path::new("/x/helios-esp32-c5-lcd-147.image")),
            Some("esp32c5")
        );
        assert_eq!(
            chip_named_in(Path::new("/x/helios-esp32-s3-lcd-316.image")),
            Some("esp32s3")
        );
        assert_eq!(chip_named_in(Path::new("/x/esp32.bin")), Some("esp32"));
        assert_eq!(chip_named_in(Path::new("/x/firmware.bin")), None);
    }

    /// A call's refusals say "microcontroller", never a chip or vendor name.
    #[test]
    fn what_a_customer_reads_names_no_chip_or_vendor() {
        let backend = EspBackend::disabled();
        let unmatched = resolve_approved_port(&backend, Some("espressif:aa:bb:cc"), None, None)
            .unwrap_err()
            .0;
        assert!(
            unmatched.starts_with("no approved microcontroller USB-serial port matches device"),
            "{unmatched}"
        );
        let disabled = backend.runner.run(&[]).unwrap_err().to_string();
        assert!(
            disabled.contains("the microcontroller runner is disabled"),
            "{disabled}"
        );
        for said in [&unmatched, &disabled] {
            assert!(
                !said.contains("Espressif") && !said.contains("ESP32"),
                "{said}"
            );
        }
    }
}
