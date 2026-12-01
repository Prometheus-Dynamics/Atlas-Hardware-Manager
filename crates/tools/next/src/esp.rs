//! `atlas-next esp`: discover, inspect, flash (from a Gaia `gaia.flash-manifest` v1 or raw
//! binary), watch serial logs, and recover Espressif USB-serial boards.

use std::io::Write;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use atlas_espressif::{
    BenchTableFormat, CameraCalibrationPayload, CameraSettingsPatch, CaptureConfig, CaptureOpener,
    DEFAULT_BAUD, DEFAULT_BENCH_INTERVAL_MS, DEFAULT_BENCH_SAMPLES, DEFAULT_BENCH_TIMEOUT_MS,
    DEFAULT_DOCTOR_FRAMES, DEFAULT_DOCTOR_INTERVAL_MS, DEFAULT_DOCTOR_MAX_JITTER_PX,
    DEFAULT_DOCTOR_MAX_POSE_FLIPS, DEFAULT_DOCTOR_MAX_SKEW_PCT, DEFAULT_DOCTOR_TIMEOUT_MS,
    DEFAULT_HTTP_DISCOVER_TIMEOUT, DEFAULT_MAX_FPS_DROP_PCT, DEFAULT_MAX_LATENCY_REGRESSION_PCT,
    DEFAULT_PROBE_TIMEOUT, DEFAULT_RECORD_FRAMES, DEFAULT_RECORD_INTERVAL_MS,
    DEFAULT_RECORD_TIMEOUT_MS, DEFAULT_SNAPSHOT_TIMEOUT_MS, DEFAULT_TUNNEL_PORT,
    DEFAULT_UI_ALERTS_TIMEOUT_MS, DEFAULT_UI_CALIB_SESSION_TIMEOUT_MS,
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
    DEFAULT_UI_WATCH_INTERVAL_MS, DEFAULT_UI_WATCH_TIMEOUT_MS,
    DEFAULT_UI_WORK_SCHEDULER_TIMEOUT_MS, DEVICE_BENCH_FORMAT, DEVICE_BENCH_VERSION,
    DEVICE_RECORD_FORMAT, DEVICE_RECORD_VERSION, DEVICE_SNAPSHOT_FORMAT, DEVICE_SNAPSHOT_VERSION,
    DEVICE_UI_DOCTOR_FORMAT, DEVICE_UI_DOCTOR_VERSION, DEVICE_UI_SMOKE_FORMAT,
    DEVICE_UI_SMOKE_VERSION, DEVICE_UI_WATCH_FORMAT, DEVICE_UI_WATCH_VERSION, DefaultCaptureOpener,
    DeviceBenchConfig, DiagnosticsConfig, DiagnosticsSeverity, EspError, EspflashRunner,
    FlashOptions, FleetMatchStatus, FleetReportBoard, LinkTransportKind, PROOF_REPORT_HTML_FILE,
    PipelinePatch, PortSelector, PortSource, ProofArchiveConfig, ProofBundleConfig,
    ProofDiffConfig, ProofDiffFormat, RELEASE_PREFLIGHT_FORMAT, RELEASE_PREFLIGHT_VERSION,
    RELEASE_SEAL_VERIFY_FORMAT, RELEASE_SEAL_VERIFY_VERSION, RecordCaptureConfig, ResetAfter,
    ResetBefore, SerialImageBinding, SerialPortInfo, SoakGateConfig, SubprocessRunner,
    SysfsPortSource, SystemNetInterfaceSource, TunnelConfig, TunnelTransport, UiBenchDiffConfig,
    UiCalibSessionAction, UiDoctorOptions, UiGatesExportConfig, UiNetDiscoverConfig, UiSoakConfig,
    UsbFilter, WatchConfig, analyze_capture_diagnostics, apply_device_control,
    archive_proof_bundle, build_bench_table, build_fleet_report, build_proof_bundle,
    capture_serial, check_fleet_health, compare_ui_doctor_paths, default_fail_patterns,
    diff_proof_bundles, discover_ports, discover_ui_net_endpoints, evaluate_soak_gate,
    execute_fleet_flash, export_gaia_hardware_proof, export_ui_gates, extract_proof_archive,
    fetch_device_calibration, fetch_device_metrics, fetch_device_snapshot, fetch_fleet_ui_alerts,
    fetch_fleet_ui_camera_integrity, fetch_fleet_ui_compute_efficiency,
    fetch_fleet_ui_core_balance, fetch_fleet_ui_display_health, fetch_fleet_ui_dma_contention,
    fetch_fleet_ui_exposure, fetch_fleet_ui_fleet_beacons, fetch_fleet_ui_fleet_executive,
    fetch_fleet_ui_frame_pacer, fetch_fleet_ui_full_fleet_health, fetch_fleet_ui_full_node_health,
    fetch_fleet_ui_health_rollup, fetch_fleet_ui_max_latency_sla, fetch_fleet_ui_media_receipt,
    fetch_fleet_ui_memory_headroom, fetch_fleet_ui_node_executive, fetch_fleet_ui_ops_health,
    fetch_fleet_ui_peripherals_health, fetch_fleet_ui_power_rails, fetch_fleet_ui_relay_link,
    fetch_fleet_ui_reliability, fetch_fleet_ui_stage_profiler, fetch_fleet_ui_vision_budget,
    fetch_fleet_ui_vision_compliance, fetch_fleet_ui_vision_pacing, fetch_fleet_ui_work_scheduler,
    fetch_or_control_calib_session, flash_bin, fleet_capture, format_watch_tick_line,
    init_bindings_template, list_proof_bundles, load_bindings_file, load_manifest,
    parse_dmca_calibration_blob, parse_flash_offset_hex, plan_fleet_flash, poll_device_watch_tick,
    preflight_release_bundle, probe_board, probe_tunnel, put_device_calibration,
    record_device_sequence, recover_board, render_bench_table, render_fleet_bench_table,
    render_fleet_calibration_table, render_fleet_doctor_table, render_fleet_record_table,
    render_fleet_report_markdown, render_fleet_smoke_table, render_proof_archive_summary_md,
    render_proof_diff, render_release_preflight_table, render_release_seal_table,
    render_ui_alerts_table, render_ui_bench_diff_table, render_ui_calib_session_markdown,
    render_ui_camera_integrity_table, render_ui_compute_efficiency_markdown,
    render_ui_core_balance_table, render_ui_display_health_markdown,
    render_ui_dma_contention_table, render_ui_exposure_table, render_ui_fleet_beacons_table,
    render_ui_fleet_executive_markdown, render_ui_frame_pacer_table,
    render_ui_full_fleet_health_markdown, render_ui_full_node_health_markdown,
    render_ui_health_rollup_table, render_ui_max_latency_sla_table,
    render_ui_media_receipt_markdown, render_ui_memory_headroom_table,
    render_ui_node_executive_markdown, render_ui_ops_health_markdown,
    render_ui_peripherals_health_markdown, render_ui_power_rails_table, render_ui_relay_link_table,
    render_ui_reliability_markdown, render_ui_soak_table, render_ui_stage_profiler_table,
    render_ui_vision_budget_table, render_ui_vision_compliance_table,
    render_ui_vision_pacing_markdown, render_ui_work_scheduler_table, run_device_ui_smoke,
    run_fleet_ui_soak, run_ui_doctor, sample_device_bench, select_port, slug_for_device_url,
    start_tunnel, validate_direct_device_http_url, validate_unix_socket_path, verify_image_entry,
    verify_manifest, verify_proof_archive, verify_proof_bundle, verify_release_merkle_seal,
    watch_port, write_device_snapshot_bundle, write_proof_bundle_report,
    write_recorded_sequence_bundle,
};
use serde_json::json;

use crate::Env;

/// Subcommand of `atlas-next esp`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EspVerb {
    Ls,
    Info,
    Verify,
    Flash,
    FleetFlash,
    Watch,
    Capture,
    FleetCapture,
    FleetHealth,
    SoakGate,
    BenchTable,
    BindingsInit,
    ProofBundle,
    ProofVerify,
    ProofDiff,
    ProofList,
    ProofExportGaia,
    ProofReport,
    ProofArchive,
    ProofArchiveVerify,
    ProofExtract,
    ProofSummaryMd,
    Diagnostics,
    UiProxy,
    UiProbe,
    UiDiscover,
    UiMetrics,
    UiReport,
    UiControl,
    UiCalib,
    UiBench,
    UiSnapshot,
    UiSmoke,
    UiWatch,
    UiRecord,
    UiDoctor,
    UiExportGates,
    UiBenchDiff,
    UiSoak,
    UiAlerts,
    UiCalibSession,
    UiPowerRails,
    UiStageProfiler,
    UiFramePacer,
    UiMemoryHeadroom,
    UiExposure,
    UiMaxLatencySla,
    UiCoreBalance,
    UiHealthRollup,
    UiDmaContention,
    UiWorkScheduler,
    UiFleetBeacons,
    UiVisionCompliance,
    UiVisionBudget,
    UiCameraIntegrity,
    UiRelayLink,
    UiDisplayHealth,
    UiMediaReceipt,
    UiNodeExecutive,
    UiFleetExecutive,
    UiOpsHealth,
    UiReliability,
    UiPeripheralsHealth,
    UiFullNodeHealth,
    UiFullFleetHealth,
    UiVisionPacing,
    UiComputeEfficiency,
    ReleaseVerify,
    ReleasePreflight,
    Recover,
}

/// Parsed options for `atlas-next esp <verb>`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EspArgs {
    pub verb: EspVerb,
    pub port: Option<PathBuf>,
    pub serials: Vec<String>,
    pub allow_usb: Vec<String>,
    pub bindings_file: Option<PathBuf>,
    pub bind: Vec<String>,
    pub require_sha256sums: bool,
    pub manifest: Option<PathBuf>,
    pub image: Option<String>,
    pub bin: Option<PathBuf>,
    pub chip: Option<String>,
    pub offset: Option<String>,
    pub baud: Option<u32>,
    pub before: Option<String>,
    pub after: Option<String>,
    pub lines: Option<usize>,
    pub timeout_s: Option<u64>,
    pub watch_secs: Option<u64>,
    pub out_file: Option<PathBuf>,
    pub out_dir: Option<PathBuf>,
    pub gaia_out: Option<PathBuf>,
    pub capture_dir: Option<PathBuf>,
    pub bundle_dir: Option<PathBuf>,
    pub bundles_dir: Option<PathBuf>,
    pub archive: Option<PathBuf>,
    pub baseline: Option<PathBuf>,
    pub candidate: Option<PathBuf>,
    pub format: Option<String>,
    pub min_duration_secs: Option<u64>,
    pub max_gap_ms: Option<u64>,
    pub max_resets: Option<u32>,
    pub min_fps: Option<String>,
    pub max_fps_drop_pct: Option<String>,
    pub max_p99_growth_pct: Option<String>,
    pub max_die_c: Option<String>,
    pub max_heap_drop_bytes: Option<u64>,
    pub max_p99_ms: Option<String>,
    pub unix_socket: Option<String>,
    pub bind_addr: Option<String>,
    pub timeout_ms: Option<u64>,
    pub ips: Vec<String>,
    pub cidrs: Vec<String>,
    pub no_host_scan: bool,
    pub urls: Vec<String>,
    pub camera_id: Option<String>,
    pub pipeline_id: Option<String>,
    pub ae: Option<bool>,
    pub exposure_us: Option<u32>,
    pub gain: Option<String>,
    pub target_fps: Option<u16>,
    pub dictionary: Option<String>,
    pub tag_size_mm: Option<u16>,
    pub pipeline_enabled: Option<bool>,
    pub calib_width: Option<u16>,
    pub calib_height: Option<u16>,
    pub calib_fx: Option<String>,
    pub calib_fy: Option<String>,
    pub calib_cx: Option<String>,
    pub calib_cy: Option<String>,
    pub calib_read: bool,
    pub calib_from_dmca: Option<PathBuf>,
    pub calib_action: Option<String>,
    pub bench_samples: Option<usize>,
    pub bench_interval_ms: Option<u64>,
    pub bench_max_ms: Option<String>,
    pub watch_ticks: Option<usize>,
    pub fail_on_fault: bool,
    pub fail_on_max: bool,
    pub record_frames: Option<usize>,
    pub max_skew_pct: Option<String>,
    pub max_jitter_px: Option<String>,
    pub max_pose_flips: Option<usize>,
    pub seal_file: Option<PathBuf>,
    pub expected_root: Option<String>,
    pub discover: bool,
    pub markdown: bool,
    pub transport: Option<String>,
    pub max_latency_regression_pct: Option<String>,
    pub soak_duration_s: Option<String>,
    pub max_det_ms: Option<String>,
    pub max_temp_c: Option<String>,
    pub max_mem_drop_kb: Option<u64>,
    pub max_faults: Option<usize>,
    pub loop_max_budget_us: Option<u64>,
    pub fail_on_pattern: Vec<String>,
    pub include_report: bool,
    pub include_gaia: bool,
    pub reattach: bool,
    pub dry_run: bool,
    pub json: bool,
}

struct FlashInput {
    path: PathBuf,
    chip: String,
    offset: u32,
    offset_hex: String,
    manifest_name: Option<String>,
    image_format: Option<String>,
    size_bytes: Option<u64>,
    sha256: Option<String>,
    crc32c: Option<String>,
    manifest_baud: Option<u32>,
}

/// Executes an `atlas-next esp` subcommand and returns the process exit code.
pub async fn run<W: Write>(args: &EspArgs, env: &Env, out: &mut W) -> i32 {
    let default_ports: Arc<dyn PortSource> = Arc::new(SysfsPortSource::new());
    let default_runner: Arc<dyn EspflashRunner> = Arc::new(SubprocessRunner::new());
    let ports = env.esp_ports.as_deref().unwrap_or(default_ports.as_ref());
    let runner = env.esp_runner.as_deref().unwrap_or(default_runner.as_ref());

    match run_inner(args, ports, runner, env, out).await {
        Ok(code) => code,
        Err(err) => {
            write_error(&err, args.json, out);
            1
        }
    }
}

async fn run_inner<W: Write>(
    args: &EspArgs,
    ports: &dyn PortSource,
    runner: &dyn EspflashRunner,
    env: &Env,
    out: &mut W,
) -> Result<i32, EspError> {
    let mut filter = UsbFilter::with_allow_specs(&args.allow_usb)?;
    let mut bindings = Vec::new();
    if let Some(path) = &args.bindings_file {
        let loaded = load_bindings_file(path)?;
        for entry in loaded.allow_usb {
            filter.allow_exact(entry);
        }
        bindings.extend(loaded.bindings);
    }
    for spec in &args.bind {
        bindings.push(SerialImageBinding::parse(spec)?);
    }

    match args.verb {
        EspVerb::Ls => run_ls(ports, &filter, args.json, out),
        EspVerb::Info => run_info(args, ports, runner, &filter, out),
        EspVerb::Verify => run_verify(args, ports, &filter, &bindings, out),
        EspVerb::Flash => run_flash_or_recover(args, ports, runner, &filter, false, out),
        EspVerb::FleetFlash => {
            run_fleet_flash(args, ports, runner, &filter, &bindings, env, out).await
        }
        EspVerb::Recover => run_flash_or_recover(args, ports, runner, &filter, true, out),
        EspVerb::Watch => run_watch(args, ports, &filter, env, out).await,
        EspVerb::Capture => run_capture(args, ports, &filter, env, out).await,
        EspVerb::FleetCapture => run_fleet_capture(args, ports, &filter, &bindings, env, out).await,
        EspVerb::FleetHealth => run_fleet_health(args, ports, runner, &filter, &bindings, out),
        EspVerb::SoakGate => run_soak_gate(args, out),
        EspVerb::BenchTable => run_bench_table(args, out),
        EspVerb::BindingsInit => run_bindings_init(args, ports, &filter, out),
        EspVerb::ProofBundle => run_proof_bundle(args, out),
        EspVerb::ProofVerify => run_proof_verify(args, out),
        EspVerb::ProofDiff => run_proof_diff(args, out),
        EspVerb::ProofList => run_proof_list(args, out),
        EspVerb::ProofExportGaia => run_proof_export_gaia(args, out),
        EspVerb::ProofReport => run_proof_report(args, out),
        EspVerb::ProofArchive => run_proof_archive(args, out),
        EspVerb::ProofArchiveVerify => run_proof_archive_verify(args, out),
        EspVerb::ProofExtract => run_proof_extract(args, out),
        EspVerb::ProofSummaryMd => run_proof_summary_md(args, out),
        EspVerb::Diagnostics => run_diagnostics(args, out),
        EspVerb::UiProxy => run_ui_proxy(args, ports, &filter, env, out).await,
        EspVerb::UiProbe => run_ui_probe(args, ports, &filter, out),
        EspVerb::UiDiscover => run_ui_discover(args, out),
        EspVerb::UiMetrics => run_ui_metrics(args, out),
        EspVerb::UiReport => run_ui_report(args, out),
        EspVerb::UiControl => run_ui_control(args, out),
        EspVerb::UiCalib => run_ui_calib(args, out),
        EspVerb::UiBench => run_ui_bench(args, out),
        EspVerb::UiSnapshot => run_ui_snapshot(args, out),
        EspVerb::UiSmoke => run_ui_smoke(args, out),
        EspVerb::UiWatch => run_ui_watch(args, env, out).await,
        EspVerb::UiRecord => run_ui_record(args, out),
        EspVerb::UiDoctor => run_ui_doctor_cmd(args, out),
        EspVerb::UiExportGates => run_ui_export_gates(args, out),
        EspVerb::UiBenchDiff => run_ui_bench_diff(args, out),
        EspVerb::UiSoak => run_ui_soak_cmd(args, out),
        EspVerb::UiAlerts => run_ui_alerts_cmd(args, out),
        EspVerb::UiCalibSession => run_ui_calib_session_cmd(args, out),
        EspVerb::UiPowerRails => run_ui_power_rails_cmd(args, out),
        EspVerb::UiStageProfiler => run_ui_stage_profiler_cmd(args, out),
        EspVerb::UiFramePacer => run_ui_frame_pacer_cmd(args, out),
        EspVerb::UiMemoryHeadroom => run_ui_memory_headroom_cmd(args, out),
        EspVerb::UiExposure => run_ui_exposure_cmd(args, out),
        EspVerb::UiMaxLatencySla => run_ui_max_latency_sla_cmd(args, out),
        EspVerb::UiCoreBalance => run_ui_core_balance_cmd(args, out),
        EspVerb::UiHealthRollup => run_ui_health_rollup_cmd(args, out),
        EspVerb::UiDmaContention => run_ui_dma_contention_cmd(args, out),
        EspVerb::UiWorkScheduler => run_ui_work_scheduler_cmd(args, out),
        EspVerb::UiFleetBeacons => run_ui_fleet_beacons_cmd(args, out),
        EspVerb::UiVisionCompliance => run_ui_vision_compliance_cmd(args, out),
        EspVerb::UiVisionBudget => run_ui_vision_budget_cmd(args, out),
        EspVerb::UiCameraIntegrity => run_ui_camera_integrity_cmd(args, out),
        EspVerb::UiRelayLink => run_ui_relay_link_cmd(args, out),
        EspVerb::UiDisplayHealth => run_ui_display_health_cmd(args, out),
        EspVerb::UiMediaReceipt => run_ui_media_receipt_cmd(args, out),
        EspVerb::UiNodeExecutive => run_ui_node_executive_cmd(args, out),
        EspVerb::UiFleetExecutive => run_ui_fleet_executive_cmd(args, out),
        EspVerb::UiOpsHealth => run_ui_ops_health_cmd(args, out),
        EspVerb::UiReliability => run_ui_reliability_cmd(args, out),
        EspVerb::UiPeripheralsHealth => run_ui_peripherals_health_cmd(args, out),
        EspVerb::UiFullNodeHealth => run_ui_full_node_health_cmd(args, out),
        EspVerb::UiFullFleetHealth => run_ui_full_fleet_health_cmd(args, out),
        EspVerb::UiVisionPacing => run_ui_vision_pacing_cmd(args, out),
        EspVerb::UiComputeEfficiency => run_ui_compute_efficiency_cmd(args, out),
        EspVerb::ReleaseVerify => run_release_verify(args, out),
        EspVerb::ReleasePreflight => run_release_preflight(args, out),
    }
}

fn selector_from(args: &EspArgs) -> Result<PortSelector, EspError> {
    match (&args.port, args.serials.as_slice()) {
        (Some(_), [_, ..]) => Err(EspError::InvalidArg(
            "pass either --port or --serial, not both".into(),
        )),
        (Some(path), []) => Ok(PortSelector::Path(path.clone())),
        (None, [only]) => Ok(PortSelector::Serial(only.clone())),
        (None, []) => Ok(PortSelector::Auto),
        (None, _) => Err(EspError::InvalidArg(
            "only one --serial is allowed for this subcommand".into(),
        )),
    }
}

fn flash_options_from(
    args: &EspArgs,
    fallback_baud: Option<u32>,
) -> Result<FlashOptions, EspError> {
    let before = match args.before.as_deref() {
        Some(text) => ResetBefore::parse(text)?,
        None => ResetBefore::DefaultReset,
    };
    let after = match args.after.as_deref() {
        Some(text) => ResetAfter::parse(text)?,
        None => ResetAfter::HardReset,
    };
    Ok(FlashOptions {
        baud: args.baud.or(fallback_baud),
        before,
        after,
    })
}

fn resolve_flash_input(args: &EspArgs) -> Result<FlashInput, EspError> {
    match (&args.manifest, &args.bin) {
        (Some(manifest_path), None) => {
            if args.offset.is_some() {
                return Err(EspError::InvalidArg(
                    "--offset cannot be used with --manifest; the manifest owns flash_offset_hex"
                        .into(),
                ));
            }
            if args.require_sha256sums {
                let _ = verify_manifest(manifest_path, true)?;
            }
            let manifest = load_manifest(manifest_path)?;
            let entry = manifest.select_image(args.image.as_deref())?;
            let root = manifest_path.parent().unwrap_or_else(|| Path::new("."));
            let verified = verify_image_entry(root, entry, args.chip.as_deref())?;
            let chip = verified
                .chip
                .clone()
                .or_else(|| args.chip.clone())
                .ok_or_else(|| {
                    EspError::Manifest(format!(
                        "image {:?} declares no chip; pass --chip <chip>",
                        verified.name
                    ))
                })?;
            Ok(FlashInput {
                path: verified.path,
                chip,
                offset: verified.flash_offset,
                offset_hex: verified.flash_offset_hex,
                manifest_name: Some(verified.name),
                image_format: Some(verified.image_format),
                size_bytes: Some(verified.size_bytes),
                sha256: Some(verified.sha256),
                crc32c: Some(verified.crc32c),
                manifest_baud: verified.baud,
            })
        }
        (None, Some(bin_path)) => {
            if args.image.is_some() {
                return Err(EspError::InvalidArg(
                    "--image is only valid with --manifest".into(),
                ));
            }
            let chip = args.chip.clone().ok_or_else(|| {
                EspError::InvalidArg("--bin requires --chip <chip> (for example esp32c5)".into())
            })?;
            let offset_hex = args.offset.clone().unwrap_or_else(|| "0x0".to_owned());
            let offset = parse_flash_offset_hex(&offset_hex)?;
            if !bin_path.is_file() {
                return Err(EspError::Io(format!(
                    "image file {} does not exist or is not a regular file",
                    bin_path.display()
                )));
            }
            Ok(FlashInput {
                path: bin_path.clone(),
                chip,
                offset,
                offset_hex,
                manifest_name: None,
                image_format: None,
                size_bytes: std::fs::metadata(bin_path).ok().map(|m| m.len()),
                sha256: None,
                crc32c: None,
                manifest_baud: None,
            })
        }
        (Some(_), Some(_)) => Err(EspError::InvalidArg(
            "pass either --manifest or --bin, not both".into(),
        )),
        (None, None) => Err(EspError::InvalidArg(
            "pass either --manifest <flash-manifest.json> or --bin <file> --chip <chip>".into(),
        )),
    }
}

fn run_ls<W: Write>(
    ports: &dyn PortSource,
    filter: &UsbFilter,
    as_json: bool,
    out: &mut W,
) -> Result<i32, EspError> {
    let found = discover_ports(ports, filter)?;
    if as_json {
        let doc = json!({
            "ok": true,
            "count": found.len(),
            "devices": found,
        });
        let _ = writeln!(out, "{doc}");
        return Ok(0);
    }
    if found.is_empty() {
        let _ = writeln!(out, "no allowed Espressif USB-serial devices found");
        return Ok(0);
    }
    for port in &found {
        let serial = port.serial.as_deref().unwrap_or("-");
        let usb_port = port.usb_port.as_deref().unwrap_or("-");
        let product = port.product.as_deref().unwrap_or("-");
        let _ = writeln!(
            out,
            "{}\t{}\t{}\tusb:{}\t{}",
            port.path.display(),
            port.usb_id(),
            serial,
            usb_port,
            product
        );
    }
    Ok(0)
}

fn run_info<W: Write>(
    args: &EspArgs,
    ports: &dyn PortSource,
    runner: &dyn EspflashRunner,
    filter: &UsbFilter,
    out: &mut W,
) -> Result<i32, EspError> {
    let port = select_port(ports, filter, &selector_from(args)?)?;
    let opts = flash_options_from(args, None)?;
    let info = probe_board(runner, &port, args.chip.as_deref(), &opts)?;
    if args.json {
        let doc = json!({
            "ok": true,
            "port": port,
            "board_info": info,
        });
        let _ = writeln!(out, "{doc}");
        return Ok(0);
    }
    let _ = writeln!(
        out,
        "port:       {} ({})",
        port.path.display(),
        port.usb_id()
    );
    let _ = writeln!(
        out,
        "chip:       {}{}",
        info.chip,
        info.revision
            .as_deref()
            .map(|r| format!(" (revision {r})"))
            .unwrap_or_default()
    );
    if let Some(xtal) = &info.crystal_freq {
        let _ = writeln!(out, "crystal:    {xtal}");
    }
    if let Some(flash) = &info.flash_size {
        let _ = writeln!(out, "flash:      {flash}");
    }
    if let Some(mac) = &info.mac {
        let _ = writeln!(out, "mac:        {mac}");
    }
    if let Some(features) = &info.features {
        let _ = writeln!(out, "features:   {features}");
    }
    Ok(0)
}

fn run_verify<W: Write>(
    args: &EspArgs,
    ports: &dyn PortSource,
    filter: &UsbFilter,
    bindings: &[SerialImageBinding],
    out: &mut W,
) -> Result<i32, EspError> {
    let manifest_path = args.manifest.as_deref().ok_or_else(|| {
        EspError::InvalidArg("esp verify requires --manifest <flash-manifest.json>".into())
    })?;
    let verified = verify_manifest(manifest_path, args.require_sha256sums)?;
    let discovered = discover_ports(ports, filter)?;
    let opts = flash_options_from(args, None)?;
    let plan = plan_fleet_flash(&verified, &discovered, bindings, &opts)?;

    if args.json {
        let doc = json!({
            "ok": true,
            "verified": verified,
            "plan": plan,
        });
        let _ = writeln!(out, "{doc}");
        return Ok(0);
    }

    let _ = writeln!(
        out,
        "verified manifest: {} (product {}, {} images, {} bytes, sha256sums: {})",
        plan.manifest_path.display(),
        plan.product,
        plan.image_count,
        plan.total_bytes,
        if plan.sha256sums_verified {
            "verified"
        } else {
            "absent"
        }
    );
    for entry in &plan.entries {
        let status = match entry.status {
            FleetMatchStatus::Matched => "matched",
            FleetMatchStatus::Ambiguous => "ambiguous",
            FleetMatchStatus::Unmatched => "unmatched",
            FleetMatchStatus::NoUsbMatch => "no-usb-match",
        };
        let target = entry
            .port
            .as_ref()
            .map(|p| {
                format!(
                    "{} ({} {})",
                    p.path.display(),
                    p.usb_id(),
                    p.serial.as_deref().unwrap_or("-")
                )
            })
            .unwrap_or_else(|| "-".to_owned());
        let _ = writeln!(
            out,
            "  {}\tchip:{}\t{}\t{} B\t{}\t{}\t{}",
            entry.image,
            entry.chip.as_deref().unwrap_or("-"),
            entry.flash_offset_hex,
            entry.size_bytes,
            status,
            target,
            entry.reason
        );
    }
    if !plan.unassigned_ports.is_empty() {
        let _ = writeln!(out, "unassigned allowed ports:");
        for port in &plan.unassigned_ports {
            let _ = writeln!(
                out,
                "  {}\t{}\t{}",
                port.path.display(),
                port.usb_id(),
                port.serial.as_deref().unwrap_or("-")
            );
        }
    }
    let _ = writeln!(
        out,
        "fleet plan: matched={}/{} ambiguous={} unmatched={} ready={}",
        plan.matched_count,
        plan.image_count,
        plan.ambiguous_count,
        plan.unmatched_count,
        plan.ready
    );
    Ok(0)
}

async fn run_fleet_flash<W: Write>(
    args: &EspArgs,
    ports: &dyn PortSource,
    runner: &dyn EspflashRunner,
    filter: &UsbFilter,
    bindings: &[SerialImageBinding],
    env: &Env,
    out: &mut W,
) -> Result<i32, EspError> {
    let manifest_path = args.manifest.as_deref().ok_or_else(|| {
        EspError::InvalidArg("esp fleet-flash requires --manifest <flash-manifest.json>".into())
    })?;
    let verified = verify_manifest(manifest_path, args.require_sha256sums)?;
    let discovered = discover_ports(ports, filter)?;
    let opts = flash_options_from(args, None)?;
    let plan = plan_fleet_flash(&verified, &discovered, bindings, &opts)?;
    if !plan.ready {
        return Err(EspError::Manifest(format!(
            "refusing fleet-flash: plan is not ready (matched={}/{}, ambiguous={}, unmatched={}); run `esp verify` or supply --bindings/--bind",
            plan.matched_count, plan.image_count, plan.ambiguous_count, plan.unmatched_count
        )));
    }

    if args.dry_run {
        if args.json {
            let doc = json!({
                "ok": true,
                "dry_run": true,
                "action": "fleet-flash",
                "plan": plan,
            });
            let _ = writeln!(out, "{doc}");
        } else {
            let _ = writeln!(
                out,
                "dry-run (fleet-flash): ready {}/{} images ({} bytes, sha256sums: {})",
                plan.matched_count,
                plan.image_count,
                plan.total_bytes,
                if plan.sha256sums_verified {
                    "verified"
                } else {
                    "absent"
                }
            );
            for (idx, entry) in plan.entries.iter().enumerate() {
                let cmd = entry
                    .espflash_args
                    .as_ref()
                    .map(|a| a.join(" "))
                    .unwrap_or_default();
                let _ = writeln!(out, "  step {}: [{}] espflash {cmd}", idx + 1, entry.image);
            }
        }
        return Ok(0);
    }

    let report = execute_fleet_flash(runner, &plan, &opts)?;
    let mut watched_lines = Vec::<serde_json::Value>::new();
    if let Some(secs) = args.watch_secs
        && secs > 0
        && report.succeeded > 0
    {
        let stop = Arc::new(AtomicBool::new(false));
        let cancel_task = env.stop.as_ref().map(|notify| {
            let notify = Arc::clone(notify);
            let flag = Arc::clone(&stop);
            tokio::spawn(async move {
                notify.notified().await;
                flag.store(true, Ordering::Relaxed);
            })
        });
        let watch_cfg = WatchConfig {
            baud: args.baud.unwrap_or(DEFAULT_BAUD),
            max_lines: None,
            timeout: Some(Duration::from_secs(secs)),
        };
        for entry in &plan.entries {
            let Some(port) = &entry.port else { continue };
            let was_ok = report
                .results
                .iter()
                .any(|r| r.image == entry.image && r.ok);
            if !was_ok || stop.load(Ordering::Relaxed) {
                continue;
            }
            let mut lines = Vec::new();
            let _ = watch_port(port, &watch_cfg, &stop, |line| {
                lines.push(line.to_owned());
            });
            if args.json {
                watched_lines.push(json!({
                    "image": entry.image,
                    "port": port.path,
                    "lines": lines,
                }));
            } else {
                let _ = writeln!(
                    out,
                    "--- watch {} ({}, {}s) ---",
                    entry.image,
                    port.path.display(),
                    secs
                );
                for line in lines {
                    let _ = writeln!(out, "  {line}");
                }
            }
        }
        if let Some(handle) = cancel_task {
            handle.abort();
        }
    }

    let ok = report.failed == 0;
    if args.json {
        let mut doc = json!({
            "ok": ok,
            "action": "fleet-flash",
            "report": report,
        });
        if !watched_lines.is_empty() {
            doc["watch"] = serde_json::Value::Array(watched_lines);
        }
        let _ = writeln!(out, "{doc}");
    } else {
        for r in &report.results {
            if r.ok {
                let _ = writeln!(
                    out,
                    "  ok   {}\t{}\t{}\t{}",
                    r.image,
                    r.chip,
                    r.port.display(),
                    r.offset_hex
                );
            } else {
                let _ = writeln!(
                    out,
                    "  FAIL {}\t{}\t{}\t{}",
                    r.image,
                    r.chip,
                    r.port.display(),
                    r.error.as_deref().unwrap_or("unknown error")
                );
            }
        }
        let _ = writeln!(
            out,
            "fleet-flash: succeeded={}/{} failed={}",
            report.succeeded, report.total, report.failed
        );
    }
    Ok(if ok { 0 } else { 1 })
}

fn run_flash_or_recover<W: Write>(
    args: &EspArgs,
    ports: &dyn PortSource,
    runner: &dyn EspflashRunner,
    filter: &UsbFilter,
    recover: bool,
    out: &mut W,
) -> Result<i32, EspError> {
    // Verify the image and manifest fail-closed BEFORE touching any serial port.
    let input = resolve_flash_input(args)?;
    let port = select_port(ports, filter, &selector_from(args)?)?;
    let opts = flash_options_from(args, input.manifest_baud)?;
    let action = if recover { "recover" } else { "flash" };

    if args.dry_run {
        let write_args = atlas_espressif::runner::build_write_bin_args(
            &port,
            &input.path,
            &input.chip,
            input.offset,
            &opts,
        )?;
        if args.json {
            let doc = json!({
                "ok": true,
                "dry_run": true,
                "action": action,
                "port": port,
                "chip": input.chip,
                "offset": input.offset_hex,
                "image": input.path,
                "manifest_image": input.manifest_name,
                "image_format": input.image_format,
                "size_bytes": input.size_bytes,
                "sha256": input.sha256,
                "crc32c": input.crc32c,
                "espflash_args": write_args,
            });
            let _ = writeln!(out, "{doc}");
        } else {
            let _ = writeln!(
                out,
                "dry-run ({action}): verified {} (chip {}, offset {}, {} bytes) -> {} ({})",
                input.path.display(),
                input.chip,
                input.offset_hex,
                input.size_bytes.unwrap_or(0),
                port.path.display(),
                port.usb_id()
            );
            if recover {
                let _ = writeln!(
                    out,
                    "step 1: espflash erase-flash --port {} --chip {} --after no-reset",
                    port.path.display(),
                    input.chip
                );
            }
            let _ = writeln!(
                out,
                "step {}: espflash {}",
                if recover { 2 } else { 1 },
                write_args.join(" ")
            );
        }
        return Ok(0);
    }

    if recover {
        let outcome = recover_board(runner, &port, &input.path, &input.chip, input.offset, &opts)?;
        if args.json {
            let doc = json!({
                "ok": true,
                "action": "recover",
                "port": port,
                "outcome": outcome,
            });
            let _ = writeln!(out, "{doc}");
        } else {
            let _ = writeln!(
                out,
                "recovered {} (chip {}) at {} from {}",
                outcome.port.display(),
                outcome.chip,
                outcome.offset_hex,
                outcome.image.display()
            );
        }
    } else {
        let outcome = flash_bin(runner, &port, &input.path, &input.chip, input.offset, &opts)?;
        if args.json {
            let doc = json!({
                "ok": true,
                "action": "flash",
                "port": port,
                "outcome": outcome,
            });
            let _ = writeln!(out, "{doc}");
        } else {
            let _ = writeln!(
                out,
                "flashed {} (chip {}) at {} from {}",
                outcome.port.display(),
                outcome.chip,
                outcome.offset_hex,
                outcome.image.display()
            );
        }
    }
    Ok(0)
}

async fn run_watch<W: Write>(
    args: &EspArgs,
    ports: &dyn PortSource,
    filter: &UsbFilter,
    env: &Env,
    out: &mut W,
) -> Result<i32, EspError> {
    let port: SerialPortInfo = select_port(ports, filter, &selector_from(args)?)?;
    let config = WatchConfig {
        baud: args.baud.unwrap_or(DEFAULT_BAUD),
        max_lines: args.lines,
        timeout: args.timeout_s.map(Duration::from_secs),
    };
    let stop = Arc::new(AtomicBool::new(false));
    let cancel_task = env.stop.as_ref().map(|notify| {
        let notify = Arc::clone(notify);
        let flag = Arc::clone(&stop);
        tokio::spawn(async move {
            notify.notified().await;
            flag.store(true, Ordering::Relaxed);
        })
    });

    let as_json = args.json;
    let port_display = port.path.display().to_string();
    let result = watch_port(&port, &config, &stop, |line| {
        if as_json {
            let _ = writeln!(out, "{}", json!({ "port": port_display, "line": line }));
        } else {
            let _ = writeln!(out, "{line}");
        }
        let _ = out.flush();
    });
    if let Some(handle) = cancel_task {
        handle.abort();
    }
    result?;
    Ok(0)
}

async fn run_capture<W: Write>(
    args: &EspArgs,
    ports: &dyn PortSource,
    filter: &UsbFilter,
    env: &Env,
    out: &mut W,
) -> Result<i32, EspError> {
    let default_opener: Arc<dyn CaptureOpener> = Arc::new(DefaultCaptureOpener);
    let opener = env.esp_opener.as_deref().unwrap_or(default_opener.as_ref());
    let selector = selector_from(args)?;
    let config = CaptureConfig {
        baud: args.baud.unwrap_or(DEFAULT_BAUD),
        max_lines: args.lines.map(|n| n as u64),
        timeout: args.timeout_s.map(Duration::from_secs),
        reattach: args.reattach,
        ..CaptureConfig::default()
    };
    let stop = Arc::new(AtomicBool::new(false));
    let cancel_task = env.stop.as_ref().map(|notify| {
        let notify = Arc::clone(notify);
        let flag = Arc::clone(&stop);
        tokio::spawn(async move {
            notify.notified().await;
            flag.store(true, Ordering::Relaxed);
        })
    });

    let report_res = if let Some(out_path) = &args.out_file {
        if let Some(parent) = out_path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)
                .map_err(|err| EspError::Io(format!("creating {}: {err}", parent.display())))?;
        }
        let mut file = std::fs::File::create(out_path)
            .map_err(|err| EspError::Io(format!("creating {}: {err}", out_path.display())))?;
        let mut report =
            capture_serial(ports, opener, filter, &selector, &config, &stop, &mut file)?;
        report.out_path = Some(out_path.clone());
        Ok(report)
    } else {
        capture_serial(ports, opener, filter, &selector, &config, &stop, out)
    };

    if let Some(handle) = cancel_task {
        handle.abort();
    }

    let report = report_res?;
    if args.out_file.is_some() {
        if args.json {
            let doc = json!({
                "ok": true,
                "action": "capture",
                "report": report,
            });
            let _ = writeln!(out, "{doc}");
        } else {
            let _ = writeln!(
                out,
                "captured {} line(s) ({} reconnect(s)) to {}",
                report.lines_captured,
                report.reconnects,
                report
                    .out_path
                    .as_deref()
                    .map(|p| p.display().to_string())
                    .unwrap_or_default()
            );
        }
    }
    Ok(0)
}

async fn run_fleet_capture<W: Write>(
    args: &EspArgs,
    ports: &dyn PortSource,
    filter: &UsbFilter,
    bindings: &[SerialImageBinding],
    env: &Env,
    out: &mut W,
) -> Result<i32, EspError> {
    let out_dir = args
        .out_dir
        .as_deref()
        .ok_or_else(|| EspError::InvalidArg("esp fleet-capture requires --out-dir <dir>".into()))?;
    let default_opener: Arc<dyn CaptureOpener> = Arc::new(DefaultCaptureOpener);
    let opener = env.esp_opener.as_deref().unwrap_or(default_opener.as_ref());
    let config = CaptureConfig {
        baud: args.baud.unwrap_or(DEFAULT_BAUD),
        max_lines: args.lines.map(|n| n as u64),
        timeout: args.timeout_s.map(Duration::from_secs),
        reattach: args.reattach,
        ..CaptureConfig::default()
    };
    let stop = Arc::new(AtomicBool::new(false));
    let cancel_task = env.stop.as_ref().map(|notify| {
        let notify = Arc::clone(notify);
        let flag = Arc::clone(&stop);
        tokio::spawn(async move {
            notify.notified().await;
            flag.store(true, Ordering::Relaxed);
        })
    });

    let summary_res = fleet_capture(
        ports,
        opener,
        filter,
        &args.serials,
        bindings,
        out_dir,
        &config,
        &stop,
    );
    if let Some(handle) = cancel_task {
        handle.abort();
    }

    let summary = summary_res?;
    if args.json {
        let doc = json!({
            "ok": summary.ok,
            "action": "fleet-capture",
            "summary": summary,
        });
        let _ = writeln!(out, "{doc}");
    } else {
        let _ = writeln!(
            out,
            "fleet-capture: {} board(s), {} total line(s), {} reconnect(s) -> {}",
            summary.boards.len(),
            summary.total_lines,
            summary.total_reconnects,
            summary.out_dir.display()
        );
        for b in &summary.boards {
            let _ = writeln!(
                out,
                "  {}\t{}\t{}\t{} lines\t{} reconnects\t{}ms\t{}",
                if b.ok { "ok" } else { "FAIL" },
                b.port,
                b.serial,
                b.lines,
                b.reconnects,
                b.duration_ms,
                b.path
            );
        }
    }
    Ok(if summary.ok { 0 } else { 1 })
}

fn run_fleet_health<W: Write>(
    args: &EspArgs,
    ports: &dyn PortSource,
    runner: &dyn EspflashRunner,
    filter: &UsbFilter,
    bindings: &[SerialImageBinding],
    out: &mut W,
) -> Result<i32, EspError> {
    let report = check_fleet_health(ports, runner, filter, bindings)?;
    let healthy = report.espflash_ok && report.all_accessible && report.missing_bindings.is_empty();
    if args.json {
        let doc = json!({
            "ok": healthy,
            "action": "fleet-health",
            "health": report,
        });
        let _ = writeln!(out, "{doc}");
        return Ok(if healthy { 0 } else { 1 });
    }
    let _ = writeln!(
        out,
        "espflash: {} ({})",
        if report.espflash_ok { "ok" } else { "MISSING" },
        report
            .espflash_version
            .as_deref()
            .or(report.espflash_error.as_deref())
            .unwrap_or("-")
    );
    if report.boards.is_empty() {
        let _ = writeln!(out, "devices:  none found");
    } else {
        for b in &report.boards {
            let perms = format!(
                "{}{}",
                if b.readable { "r" } else { "-" },
                if b.writable { "w" } else { "-" }
            );
            let _ = writeln!(
                out,
                "  {}\t{}\t{}\tperms:{}\tbound:{}\t{}",
                b.port.display(),
                b.usb_id,
                b.serial.as_deref().unwrap_or("-"),
                perms,
                b.bound_image.as_deref().unwrap_or("-"),
                b.status
            );
        }
    }
    if !report.missing_bindings.is_empty() {
        let _ = writeln!(out, "missing bindings:");
        for m in &report.missing_bindings {
            let _ = writeln!(out, "  {} -> {}", m.serial, m.image);
        }
    }
    Ok(if healthy { 0 } else { 1 })
}

fn run_soak_gate<W: Write>(args: &EspArgs, out: &mut W) -> Result<i32, EspError> {
    let capture_dir = args
        .capture_dir
        .as_deref()
        .ok_or_else(|| EspError::InvalidArg("esp soak-gate requires --capture-dir <dir>".into()))?;
    let mut fail_patterns = default_fail_patterns();
    fail_patterns.extend(args.fail_on_pattern.iter().cloned());
    let config = SoakGateConfig {
        min_duration_secs: args.min_duration_secs,
        max_gap_ms: args.max_gap_ms,
        fail_patterns,
        ..SoakGateConfig::default()
    };
    let report = evaluate_soak_gate(capture_dir, &config)?;
    if args.json {
        let doc = json!({
            "ok": report.pass,
            "action": "soak-gate",
            "report": report,
        });
        let _ = writeln!(out, "{doc}");
        return Ok(if report.pass { 0 } else { 1 });
    }
    let _ = writeln!(
        out,
        "soak-gate: {} ({} board(s), {} total line(s)) -- {}",
        if report.pass { "PASS" } else { "FAIL" },
        report.board_count,
        report.total_lines,
        report.capture_dir.display()
    );
    for msg in &report.summary_failures {
        let _ = writeln!(out, "  summary failure: {msg}");
    }
    for b in &report.boards {
        let _ = writeln!(
            out,
            "  {}\t{}\t{}\t{} lines\t{} reconnects\t{}ms\tmax_gap={}ms\t{}",
            if b.pass { "PASS" } else { "FAIL" },
            b.serial,
            b.port,
            b.lines,
            b.reconnects,
            b.duration_ms,
            b.max_gap_ms,
            b.path
        );
        if let Some(t) = &b.telemetry {
            let mut parts = vec![format!("samples={}", t.samples)];
            if let Some(v) = t.fps_avg {
                parts.push(format!("fps={v:.2}"));
            }
            if let Some(v) = t.avg_ms {
                parts.push(format!("avg={v:.2}ms"));
            }
            if let Some(v) = t.p50_ms {
                parts.push(format!("p50={v:.2}ms"));
            }
            if let Some(v) = t.p90_ms {
                parts.push(format!("p90={v:.2}ms"));
            }
            if let Some(v) = t.p99_ms {
                parts.push(format!("p99={v:.2}ms"));
            }
            if let Some(v) = t.max_ms {
                parts.push(format!("max={v:.2}ms"));
            }
            let _ = writeln!(out, "    perf: {}", parts.join(" "));
        }
        for msg in &b.failures {
            let _ = writeln!(out, "    - {msg}");
        }
    }
    Ok(if report.pass { 0 } else { 1 })
}

fn write_safe_output_file(path: &Path, content: &str) -> Result<(), EspError> {
    if path.as_os_str().is_empty() || path.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err(EspError::InvalidArg(format!(
            "refusing unsafe output path {}",
            path.display()
        )));
    }
    if let Ok(meta) = std::fs::symlink_metadata(path)
        && meta.file_type().is_symlink()
    {
        return Err(EspError::InvalidArg(format!(
            "refusing to write through symlink {}",
            path.display()
        )));
    }
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        if let Ok(meta) = std::fs::symlink_metadata(parent)
            && meta.file_type().is_symlink()
        {
            return Err(EspError::InvalidArg(format!(
                "refusing to write under symlink parent {}",
                parent.display()
            )));
        }
        std::fs::create_dir_all(parent)
            .map_err(|err| EspError::Io(format!("creating {}: {err}", parent.display())))?;
    }
    std::fs::write(path, content)
        .map_err(|err| EspError::Io(format!("writing {}: {err}", path.display())))
}

fn run_bench_table<W: Write>(args: &EspArgs, out: &mut W) -> Result<i32, EspError> {
    let capture_dir = args.capture_dir.as_deref().ok_or_else(|| {
        EspError::InvalidArg("esp bench-table requires --capture-dir <dir>".into())
    })?;
    let format = match args.format.as_deref() {
        Some(raw) => BenchTableFormat::parse(raw)?,
        None if args.json => BenchTableFormat::Json,
        None => BenchTableFormat::Markdown,
    };
    let report = build_bench_table(capture_dir)?;
    let rendered = render_bench_table(&report, format)?;

    if let Some(out_path) = &args.out_file {
        write_safe_output_file(out_path, &rendered)?;
        if args.json {
            let doc = json!({
                "ok": true,
                "action": "bench-table",
                "out": out_path,
                "table": report,
            });
            let _ = writeln!(out, "{doc}");
        } else {
            let _ = writeln!(
                out,
                "bench-table: wrote {} board row(s) ({} total line(s)) to {}",
                report.board_count,
                report.total_lines,
                out_path.display()
            );
        }
    } else if args.json && args.format.is_none() {
        let doc = json!({
            "ok": true,
            "action": "bench-table",
            "table": report,
        });
        let _ = writeln!(out, "{doc}");
    } else {
        let _ = write!(out, "{rendered}");
        if !rendered.ends_with('\n') {
            let _ = writeln!(out);
        }
    }
    Ok(0)
}

fn run_bindings_init<W: Write>(
    args: &EspArgs,
    ports: &dyn PortSource,
    filter: &UsbFilter,
    out: &mut W,
) -> Result<i32, EspError> {
    let manifest_path = args.manifest.as_deref().ok_or_else(|| {
        EspError::InvalidArg("esp bindings-init requires --manifest <flash-manifest.json>".into())
    })?;
    // Strictly passive discovery (zero serial opens, zero resets).
    let discovered = discover_ports(ports, filter)?;
    let report = init_bindings_template(manifest_path, &discovered, &filter.exact)?;
    let template_json = serde_json::to_string_pretty(&report.template)
        .map_err(|err| EspError::Io(format!("serializing bindings JSON: {err}")))?;

    if let Some(out_path) = &args.out_file {
        write_safe_output_file(out_path, &format!("{template_json}\n"))?;
        if args.json {
            let doc = json!({
                "ok": true,
                "action": "bindings-init",
                "out": out_path,
                "report": report,
            });
            let _ = writeln!(out, "{doc}");
        } else {
            let _ = writeln!(
                out,
                "bindings-init: wrote {} (auto-bound={}, ambiguous={}, unmatched_images={})",
                out_path.display(),
                report.auto_bound_count,
                report.ambiguous_count,
                report.unmatched_images.len()
            );
            for amb in &report.ambiguous {
                let _ = writeln!(
                    out,
                    "  AMBIGUOUS\t{}\t{}\t{}\tcandidates: [{}]",
                    amb.serial,
                    amb.port.display(),
                    amb.usb_id,
                    amb.candidate_images.join(", ")
                );
            }
        }
    } else if args.json {
        let doc = json!({
            "ok": true,
            "action": "bindings-init",
            "report": report,
        });
        let _ = writeln!(out, "{doc}");
    } else {
        let _ = writeln!(out, "{template_json}");
    }
    Ok(0)
}

fn run_proof_bundle<W: Write>(args: &EspArgs, out: &mut W) -> Result<i32, EspError> {
    let capture_dir = args.capture_dir.as_deref().ok_or_else(|| {
        EspError::InvalidArg("esp proof-bundle requires --capture-dir <dir>".into())
    })?;
    let out_dir = args
        .out_dir
        .as_deref()
        .ok_or_else(|| EspError::InvalidArg("esp proof-bundle requires --out-dir <dir>".into()))?;
    let min_fps = match args.min_fps.as_deref() {
        Some(raw) => {
            let v: f64 = raw
                .parse()
                .map_err(|_| EspError::InvalidArg(format!("invalid --min-fps value {raw:?}")))?;
            Some(v)
        }
        None => None,
    };
    let mut fail_patterns = default_fail_patterns();
    fail_patterns.extend(args.fail_on_pattern.iter().cloned());
    let config = ProofBundleConfig {
        min_duration_secs: args.min_duration_secs,
        max_gap_ms: args.max_gap_ms,
        max_resets: args.max_resets,
        min_fps,
        fail_patterns,
        manifest_path: args.manifest.clone(),
    };
    let _ = build_proof_bundle(capture_dir, out_dir, &config)?;
    // Immediately self-verify every SHA-256 in the newly written bundle fail-closed.
    let verified = verify_proof_bundle(out_dir)?;
    let gaia_proof = if let Some(gaia_out) = args.gaia_out.as_deref() {
        Some(export_gaia_hardware_proof(out_dir, Some(gaia_out))?)
    } else {
        None
    };

    if args.json {
        let mut doc = json!({
            "ok": verified.pass,
            "action": "proof-bundle",
            "out_dir": out_dir,
            "verified": true,
            "summary": verified,
        });
        if let Some(gaia_out) = &args.gaia_out {
            doc["gaia_out"] = json!(gaia_out);
        }
        if let Some(proof) = gaia_proof {
            doc["gaia_proof"] = json!(proof);
        }
        let _ = writeln!(out, "{doc}");
        return Ok(if verified.pass { 0 } else { 1 });
    }
    let _ = writeln!(
        out,
        "proof-bundle: {} ({} board(s), {} line(s), {} reset(s), {} file(s) SHA-256 verified) -> {}",
        if verified.pass { "PASS" } else { "FAIL" },
        verified.board_count,
        verified.total_lines,
        verified.total_resets,
        verified.files.len(),
        out_dir.display()
    );
    if let Some(gaia_out) = &args.gaia_out {
        let _ = writeln!(out, "  gaia-hardware-proof -> {}", gaia_out.display());
    }
    for msg in &verified.failures {
        let _ = writeln!(out, "  - {msg}");
    }
    Ok(if verified.pass { 0 } else { 1 })
}

fn run_proof_verify<W: Write>(args: &EspArgs, out: &mut W) -> Result<i32, EspError> {
    let bundle_dir = args.bundle_dir.as_deref().ok_or_else(|| {
        EspError::InvalidArg("esp proof-verify requires --bundle-dir <dir>".into())
    })?;
    let verified = verify_proof_bundle(bundle_dir)?;
    if args.json {
        let doc = json!({
            "ok": verified.pass,
            "action": "proof-verify",
            "bundle_dir": bundle_dir,
            "verified": true,
            "summary": verified,
        });
        let _ = writeln!(out, "{doc}");
        return Ok(if verified.pass { 0 } else { 1 });
    }
    let _ = writeln!(
        out,
        "proof-verify: {} ({} board(s), {} line(s), {} reset(s), {} file(s) SHA-256 verified) -- {}",
        if verified.pass { "PASS" } else { "FAIL" },
        verified.board_count,
        verified.total_lines,
        verified.total_resets,
        verified.files.len(),
        bundle_dir.display()
    );
    for msg in &verified.failures {
        let _ = writeln!(out, "  - {msg}");
    }
    Ok(if verified.pass { 0 } else { 1 })
}

fn parse_opt_pct(raw: Option<&str>, flag: &str) -> Result<Option<f64>, EspError> {
    match raw {
        Some(text) => {
            let v: f64 = text
                .parse()
                .map_err(|_| EspError::InvalidArg(format!("invalid {flag} value {text:?}")))?;
            Ok(Some(v))
        }
        None => Ok(None),
    }
}

fn run_proof_diff<W: Write>(args: &EspArgs, out: &mut W) -> Result<i32, EspError> {
    let baseline = args
        .baseline
        .as_deref()
        .ok_or_else(|| EspError::InvalidArg("esp proof-diff requires --baseline <dir>".into()))?;
    let candidate = args
        .candidate
        .as_deref()
        .ok_or_else(|| EspError::InvalidArg("esp proof-diff requires --candidate <dir>".into()))?;
    let format = match args.format.as_deref() {
        Some(raw) => ProofDiffFormat::parse(raw)?,
        None if args.json => ProofDiffFormat::Json,
        None => ProofDiffFormat::Markdown,
    };
    let config = ProofDiffConfig {
        max_fps_drop_pct: parse_opt_pct(args.max_fps_drop_pct.as_deref(), "--max-fps-drop-pct")?,
        max_p99_growth_pct: parse_opt_pct(
            args.max_p99_growth_pct.as_deref(),
            "--max-p99-growth-pct",
        )?,
    };
    let report = diff_proof_bundles(baseline, candidate, &config)?;
    let rendered = render_proof_diff(&report, format)?;

    if let Some(out_path) = &args.out_file {
        write_safe_output_file(out_path, &rendered)?;
        if args.json {
            let doc = json!({
                "ok": report.pass,
                "action": "proof-diff",
                "out": out_path,
                "diff": report,
            });
            let _ = writeln!(out, "{doc}");
        } else {
            let _ = writeln!(
                out,
                "proof-diff: {} (matched={}, baseline_only={}, candidate_only={}) -> {}",
                if report.pass { "PASS" } else { "REGRESSION" },
                report.matched_count,
                report.baseline_only_count,
                report.candidate_only_count,
                out_path.display()
            );
            for msg in &report.regressions {
                let _ = writeln!(out, "  - {msg}");
            }
            for row in &report.rows {
                for msg in &row.regressions {
                    let _ = writeln!(out, "  - {msg}");
                }
            }
        }
    } else if args.json && args.format.is_none() {
        let doc = json!({
            "ok": report.pass,
            "action": "proof-diff",
            "diff": report,
        });
        let _ = writeln!(out, "{doc}");
    } else {
        let _ = write!(out, "{rendered}");
        if !rendered.ends_with('\n') {
            let _ = writeln!(out);
        }
    }
    Ok(if report.pass { 0 } else { 1 })
}

fn run_proof_list<W: Write>(args: &EspArgs, out: &mut W) -> Result<i32, EspError> {
    let dir = args
        .bundles_dir
        .as_deref()
        .ok_or_else(|| EspError::InvalidArg("esp proof-list requires --dir <dir>".into()))?;
    let report = list_proof_bundles(dir)?;
    if args.json {
        let doc = json!({
            "ok": true,
            "action": "proof-list",
            "list": report,
        });
        let _ = writeln!(out, "{doc}");
        return Ok(0);
    }
    if report.bundles.is_empty() {
        let _ = writeln!(out, "no proof bundles found in {}", dir.display());
        return Ok(0);
    }
    for b in &report.bundles {
        let verdict = if !b.verified {
            "UNVERIFIED"
        } else if b.pass {
            "PASS"
        } else {
            "FAIL"
        };
        let fps = b
            .aggregate_fps
            .map_or_else(|| "-".into(), |v| format!("{v:.2}fps"));
        let _ = writeln!(
            out,
            "{}\t{}\t{} device(s)\t{}\t{}",
            b.name,
            verdict,
            b.device_count,
            fps,
            b.error.as_deref().unwrap_or("")
        );
    }
    Ok(0)
}

fn run_proof_export_gaia<W: Write>(args: &EspArgs, out: &mut W) -> Result<i32, EspError> {
    let bundle_dir = args.bundle_dir.as_deref().ok_or_else(|| {
        EspError::InvalidArg("esp proof-export-gaia requires --bundle-dir <dir>".into())
    })?;
    let proof = export_gaia_hardware_proof(bundle_dir, args.out_file.as_deref())?;
    if args.json {
        let mut doc = json!({
            "ok": proof.pass,
            "action": "proof-export-gaia",
            "gaia_proof": proof,
        });
        if let Some(out_path) = &args.out_file {
            doc["out"] = json!(out_path);
        }
        let _ = writeln!(out, "{doc}");
        return Ok(if proof.pass { 0 } else { 1 });
    }
    if let Some(out_path) = &args.out_file {
        let _ = writeln!(
            out,
            "proof-export-gaia: {} ({} device(s), {} checksum(s)) -> {}",
            if proof.pass { "PASS" } else { "FAIL" },
            proof.device_count,
            proof.sha256_checksums.len(),
            out_path.display()
        );
    } else {
        let pretty = serde_json::to_string_pretty(&proof)
            .map_err(|err| EspError::Io(format!("serializing gaia hardware proof JSON: {err}")))?;
        let _ = writeln!(out, "{pretty}");
    }
    Ok(if proof.pass { 0 } else { 1 })
}

fn run_proof_report<W: Write>(args: &EspArgs, out: &mut W) -> Result<i32, EspError> {
    let bundle_dir = args.bundle_dir.as_deref().ok_or_else(|| {
        EspError::InvalidArg("esp proof-report requires --bundle-dir <dir>".into())
    })?;
    let out_file = args
        .out_file
        .clone()
        .unwrap_or_else(|| bundle_dir.join(PROOF_REPORT_HTML_FILE));
    let meta = write_proof_bundle_report(bundle_dir, &out_file)?;
    if args.json {
        let doc = json!({
            "ok": meta.pass,
            "action": "proof-report",
            "out": meta.out_file,
            "report": meta,
        });
        let _ = writeln!(out, "{doc}");
        return Ok(if meta.pass { 0 } else { 1 });
    }
    let _ = writeln!(
        out,
        "proof-report: {} ({} board(s), {} file(s) verified, {} bytes) -> {}",
        if meta.pass { "PASS" } else { "FAIL" },
        meta.board_count,
        meta.file_count,
        meta.size_bytes,
        meta.out_file.display()
    );
    Ok(if meta.pass { 0 } else { 1 })
}

fn default_archive_out_path(bundle_dir: &Path) -> PathBuf {
    let mut os = bundle_dir.as_os_str().to_os_string();
    os.push(".tar");
    PathBuf::from(os)
}

fn run_proof_archive<W: Write>(args: &EspArgs, out: &mut W) -> Result<i32, EspError> {
    let bundle_dir = args.bundle_dir.as_deref().ok_or_else(|| {
        EspError::InvalidArg("esp proof-archive requires --bundle-dir <dir>".into())
    })?;
    let out_file = args
        .out_file
        .clone()
        .unwrap_or_else(|| default_archive_out_path(bundle_dir));
    let config = ProofArchiveConfig {
        include_report: args.include_report,
        include_gaia: args.include_gaia,
    };
    let archive = archive_proof_bundle(bundle_dir, &out_file, &config)?;
    // Immediately self-verify the written POSIX ustar archive fail-closed.
    let _ = verify_proof_archive(&out_file)?;
    if args.json {
        let doc = json!({
            "ok": archive.pass,
            "action": "proof-archive",
            "out": archive.out_file,
            "archive": archive,
        });
        let _ = writeln!(out, "{doc}");
        return Ok(if archive.pass { 0 } else { 1 });
    }
    let _ = writeln!(
        out,
        "proof-archive: {} ({} entries, {} bytes, sha256:{}) -> {}",
        if archive.pass { "PASS" } else { "FAIL" },
        archive.entry_count,
        archive.size_bytes,
        &archive.sha256[..16.min(archive.sha256.len())],
        archive.out_file.display()
    );
    Ok(if archive.pass { 0 } else { 1 })
}

fn run_proof_archive_verify<W: Write>(args: &EspArgs, out: &mut W) -> Result<i32, EspError> {
    let archive_path = args.archive.as_deref().ok_or_else(|| {
        EspError::InvalidArg("esp proof-archive-verify requires --archive <bundle.tar>".into())
    })?;
    let verified = verify_proof_archive(archive_path)?;
    if args.json {
        let doc = json!({
            "ok": verified.pass,
            "action": "proof-archive-verify",
            "archive": verified,
        });
        let _ = writeln!(out, "{doc}");
        return Ok(if verified.pass { 0 } else { 1 });
    }
    let _ = writeln!(
        out,
        "proof-archive-verify: {} ({} entries, {} bytes, sha256:{}) -- {}",
        if verified.pass { "PASS" } else { "FAIL" },
        verified.entry_count,
        verified.size_bytes,
        &verified.sha256[..16.min(verified.sha256.len())],
        archive_path.display()
    );
    Ok(if verified.pass { 0 } else { 1 })
}

fn run_proof_extract<W: Write>(args: &EspArgs, out: &mut W) -> Result<i32, EspError> {
    let archive_path = args.archive.as_deref().ok_or_else(|| {
        EspError::InvalidArg("esp proof-extract requires --archive <bundle.tar>".into())
    })?;
    let out_dir = args
        .out_dir
        .as_deref()
        .ok_or_else(|| EspError::InvalidArg("esp proof-extract requires --out-dir <dir>".into()))?;
    let extracted = extract_proof_archive(archive_path, out_dir)?;
    if args.json {
        let doc = json!({
            "ok": extracted.pass,
            "action": "proof-extract",
            "extraction": extracted,
        });
        let _ = writeln!(out, "{doc}");
        return Ok(if extracted.pass { 0 } else { 1 });
    }
    let _ = writeln!(
        out,
        "proof-extract: {} ({} files extracted & SHA-256 verified) -> {}",
        if extracted.pass { "PASS" } else { "FAIL" },
        extracted.extracted_count,
        out_dir.display()
    );
    Ok(if extracted.pass { 0 } else { 1 })
}

fn run_proof_summary_md<W: Write>(args: &EspArgs, out: &mut W) -> Result<i32, EspError> {
    let archive_path = args.archive.as_deref().ok_or_else(|| {
        EspError::InvalidArg("esp proof-summary-md requires --archive <bundle.tar>".into())
    })?;
    let card = render_proof_archive_summary_md(archive_path)?;
    if let Some(out_path) = &args.out_file {
        write_safe_output_file(out_path, &card.markdown)?;
        if args.json {
            let doc = json!({
                "ok": card.pass,
                "action": "proof-summary-md",
                "out": out_path,
                "summary": card,
            });
            let _ = writeln!(out, "{doc}");
        } else {
            let _ = writeln!(
                out,
                "proof-summary-md: {} ({} board(s), sha256:{}) -> {}",
                if card.pass { "PASS" } else { "FAIL" },
                card.board_count,
                &card.archive_sha256[..16.min(card.archive_sha256.len())],
                out_path.display()
            );
        }
    } else if args.json {
        let doc = json!({
            "ok": card.pass,
            "action": "proof-summary-md",
            "summary": card,
        });
        let _ = writeln!(out, "{doc}");
    } else {
        let _ = write!(out, "{}", card.markdown);
        if !card.markdown.ends_with('\n') {
            let _ = writeln!(out);
        }
    }
    Ok(if card.pass { 0 } else { 1 })
}

fn run_diagnostics<W: Write>(args: &EspArgs, out: &mut W) -> Result<i32, EspError> {
    let capture_dir = args.capture_dir.as_deref().ok_or_else(|| {
        EspError::InvalidArg("esp diagnostics requires --capture-dir <dir>".into())
    })?;
    let mut config = DiagnosticsConfig::default();
    if let Some(raw) = args.max_die_c.as_deref() {
        config.max_die_c = parse_opt_pct(Some(raw), "--max-die-c")?;
    }
    if let Some(bytes) = args.max_heap_drop_bytes {
        config.max_heap_drop_bytes = Some(bytes);
    }
    if let Some(raw) = args.max_p99_ms.as_deref() {
        config.max_p99_ms = parse_opt_pct(Some(raw), "--max-p99-ms")?;
    }

    let report = analyze_capture_diagnostics(capture_dir, &config)?;
    let ok = report.severity != DiagnosticsSeverity::Fail;
    if args.json {
        let doc = json!({
            "ok": ok,
            "action": "diagnostics",
            "report": report,
        });
        let _ = writeln!(out, "{doc}");
        return Ok(if ok { 0 } else { 1 });
    }
    let _ = writeln!(
        out,
        "diagnostics: {} ({} board(s), {} warn, {} fail) -- {}",
        report.severity.as_str().to_ascii_uppercase(),
        report.board_count,
        report.warn_count,
        report.fail_count,
        report.capture_dir.display()
    );
    for b in &report.boards {
        let _ = writeln!(
            out,
            "  {}\t{}\t{}\tresets={}\tur={}\tdrp={}\tpeak_die={}\tp99={}\tmax={}",
            b.severity.as_str().to_ascii_uppercase(),
            b.serial,
            b.port,
            b.reset_count,
            b.underrun_events,
            b.drop_events,
            b.peak_die_c
                .map_or_else(|| "-".into(), |v| format!("{v:.1}C")),
            b.p99_ms.map_or_else(|| "-".into(), |v| format!("{v:.2}ms")),
            b.max_ms.map_or_else(|| "-".into(), |v| format!("{v:.2}ms")),
        );
        for f in &b.findings {
            let _ = writeln!(
                out,
                "    [{}] {}: {}",
                f.severity.as_str().to_ascii_uppercase(),
                f.category,
                f.message
            );
        }
    }
    Ok(if ok { 0 } else { 1 })
}

fn parse_bind_addr(raw: Option<&str>) -> Result<SocketAddr, EspError> {
    let Some(text) = raw else {
        return Ok(SocketAddr::new(
            IpAddr::V4(Ipv4Addr::LOCALHOST),
            DEFAULT_TUNNEL_PORT,
        ));
    };
    let trimmed = text.trim();
    if let Ok(port) = trimmed.parse::<u16>() {
        return Ok(SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port));
    }
    let addr: SocketAddr = trimmed.parse().map_err(|_| {
        EspError::InvalidArg(format!(
            "invalid --bind address {trimmed:?} (expected 127.0.0.1:<port> or <port>)"
        ))
    })?;
    if !addr.ip().is_loopback() {
        return Err(EspError::InvalidArg(format!(
            "refused non-loopback --bind address {addr}; only loopback (127.0.0.1 / ::1) is allowed"
        )));
    }
    Ok(addr)
}

async fn run_ui_proxy<W: Write>(
    args: &EspArgs,
    ports: &dyn PortSource,
    filter: &UsbFilter,
    env: &Env,
    out: &mut W,
) -> Result<i32, EspError> {
    let bind_addr = parse_bind_addr(args.bind_addr.as_deref())?;
    let (id, label, transport) = if let Some(raw_unix) = args.unix_socket.as_deref() {
        if args.port.is_some() || !args.serials.is_empty() {
            return Err(EspError::InvalidArg(
                "pass either --unix or --port/--serial, not both".into(),
            ));
        }
        let path = validate_unix_socket_path(raw_unix)?;
        let label = path.display().to_string();
        (
            "unix".to_owned(),
            label,
            TunnelTransport::UnixSocket { path },
        )
    } else {
        let port = select_port(ports, filter, &selector_from(args)?)?;
        let baud = args.baud.unwrap_or(DEFAULT_BAUD);
        let id = port
            .serial
            .clone()
            .unwrap_or_else(|| port.path.display().to_string());
        let label = format!("{} @ {} baud", port.path.display(), baud);
        (id, label, TunnelTransport::from_serial_port(&port, baud))
    };

    let config = TunnelConfig {
        id,
        label,
        bind_addr,
        ping_interval: atlas_espressif::DEFAULT_PING_INTERVAL,
        transport,
    };

    let mut handle = start_tunnel(config)?;
    let ready = handle.status();
    if args.json {
        let doc = json!({
            "ok": true,
            "action": "ui-proxy",
            "event": "ready",
            "tunnel": ready,
        });
        let _ = writeln!(out, "{doc}");
    } else {
        let _ = writeln!(
            out,
            "ui-proxy listening on {} -> {} (Ctrl-C to stop)",
            ready.url, ready.label
        );
    }
    let _ = out.flush();

    let mut tick = tokio::time::interval(Duration::from_millis(100));
    tick.tick().await;

    if let Some(stop_notify) = env.stop.as_ref() {
        let notified = stop_notify.notified();
        tokio::pin!(notified);
        loop {
            tokio::select! {
                () = &mut notified => break,
                _ = tick.tick() => {
                    if !handle.status().running {
                        break;
                    }
                }
            }
        }
    } else {
        let ctrl_c = tokio::signal::ctrl_c();
        tokio::pin!(ctrl_c);
        loop {
            tokio::select! {
                _ = &mut ctrl_c => break,
                _ = tick.tick() => {
                    if !handle.status().running {
                        break;
                    }
                }
            }
        }
    }

    let final_status = handle.status();
    handle.stop();
    let had_error = final_status.last_error.is_some() && !final_status.running;

    if args.json {
        let doc = json!({
            "ok": !had_error,
            "action": "ui-proxy",
            "event": "stopped",
            "tunnel": final_status,
        });
        let _ = writeln!(out, "{doc}");
    } else if let Some(err) = &final_status.last_error {
        let _ = writeln!(out, "ui-proxy stopped with transport error: {err}");
    } else {
        let _ = writeln!(
            out,
            "ui-proxy stopped (frames_ok={}, crc_errors={}, tx={}B, rx={}B, streams={})",
            final_status.frames_ok,
            final_status.crc_errors,
            final_status.bytes_tx,
            final_status.bytes_rx,
            final_status.total_streams
        );
    }
    let _ = out.flush();

    Ok(if had_error { 1 } else { 0 })
}

fn run_ui_probe<W: Write>(
    args: &EspArgs,
    ports: &dyn PortSource,
    filter: &UsbFilter,
    out: &mut W,
) -> Result<i32, EspError> {
    let timeout = match args.timeout_ms {
        Some(ms) => Duration::from_millis(ms.clamp(50, 5_000)),
        None => DEFAULT_PROBE_TIMEOUT,
    };
    let (label, transport) = if let Some(raw_unix) = args.unix_socket.as_deref() {
        if args.port.is_some() || !args.serials.is_empty() {
            return Err(EspError::InvalidArg(
                "pass either --unix or --port/--serial, not both".into(),
            ));
        }
        let path = validate_unix_socket_path(raw_unix)?;
        (
            path.display().to_string(),
            TunnelTransport::UnixSocket { path },
        )
    } else {
        let port = select_port(ports, filter, &selector_from(args)?)?;
        let baud = args.baud.unwrap_or(DEFAULT_BAUD);
        (
            format!("{} @ {} baud", port.path.display(), baud),
            TunnelTransport::from_serial_port(&port, baud),
        )
    };

    let result = probe_tunnel(&transport, timeout)?;
    if args.json {
        let doc = json!({
            "ok": result.responsive,
            "action": "ui-probe",
            "label": label,
            "transport": transport,
            "probe": result,
        });
        let _ = writeln!(out, "{doc}");
    } else if result.responsive {
        let rtt = result
            .rtt_ms
            .map_or_else(|| "-".into(), |v| format!("{v:.2}ms"));
        let _ = writeln!(out, "ui-probe: RESPONSIVE ({rtt}) -- {label}");
    } else {
        let why = result.detail.as_deref().unwrap_or("no HMCU PONG");
        let _ = writeln!(out, "ui-probe: UNRESPONSIVE ({why}) -- {label}");
    }
    let _ = out.flush();
    Ok(if result.responsive { 0 } else { 1 })
}

fn run_ui_discover<W: Write>(args: &EspArgs, out: &mut W) -> Result<i32, EspError> {
    let timeout = match args.timeout_ms {
        Some(ms) => Duration::from_millis(ms.clamp(50, 5_000)),
        None => DEFAULT_HTTP_DISCOVER_TIMEOUT,
    };
    let config = UiNetDiscoverConfig {
        scan_host_interfaces: !args.no_host_scan,
        explicit_ips: args.ips.clone(),
        explicit_cidrs: args.cidrs.clone(),
        timeout,
    };
    let report = discover_ui_net_endpoints(&SystemNetInterfaceSource, &config)?;
    if args.json {
        let doc = json!({
            "ok": true,
            "action": "ui-discover",
            "report": report,
        });
        let _ = writeln!(out, "{doc}");
        let _ = out.flush();
        return Ok(0);
    }
    let _ = writeln!(
        out,
        "ui-discover: found {} endpoint(s) ({} probed across {} host interface(s))",
        report.endpoints.len(),
        report.candidates_probed,
        report.interfaces_scanned
    );
    for ep in &report.endpoints {
        let kind = if ep.is_mcu_runtime { "MCU" } else { "HOST" };
        let svc = ep.service.as_deref().unwrap_or("-");
        let ver = ep.version.as_deref().unwrap_or("-");
        let rt = ep.runtime.as_deref().unwrap_or("-");
        let fault_suffix = match (&ep.fault, &ep.health_status) {
            (Some(code), _) => match &ep.fault_detail {
                Some(detail) => format!("\tFAULT={code} ({detail})"),
                None => format!("\tFAULT={code}"),
            },
            (None, Some(st)) if st.eq_ignore_ascii_case("degraded") => {
                "\tFAULT=degraded".to_owned()
            }
            _ => String::new(),
        };
        let _ = writeln!(
            out,
            "  [{kind}]\t{}\t{}\t{}\t{}\t{:.1}ms\t({}){fault_suffix}",
            ep.url, svc, ver, rt, ep.rtt_ms, ep.source
        );
    }
    let _ = out.flush();
    Ok(0)
}

fn run_ui_metrics<W: Write>(args: &EspArgs, out: &mut W) -> Result<i32, EspError> {
    let url = match args.urls.as_slice() {
        [only] => only.as_str(),
        [] => {
            return Err(EspError::InvalidArg(
                "esp ui-metrics requires --url <http://local-ip[:port]/>".into(),
            ));
        }
        _ => {
            return Err(EspError::InvalidArg(
                "esp ui-metrics takes one --url (use esp ui-report for multiple boards)".into(),
            ));
        }
    };
    let timeout = match args.timeout_ms {
        Some(ms) => Duration::from_millis(ms.clamp(50, 5_000)),
        None => DEFAULT_HTTP_DISCOVER_TIMEOUT,
    };
    let snap = fetch_device_metrics(url, timeout)?;
    let faulted = snap.is_faulted();
    if args.json {
        let doc = json!({
            "ok": snap.ok,
            "faulted": faulted,
            "action": "ui-metrics",
            "metrics": snap,
        });
        let _ = writeln!(out, "{doc}");
        let _ = out.flush();
        return Ok(if snap.ok { 0 } else { 1 });
    }
    if !snap.ok {
        let _ = writeln!(
            out,
            "ui-metrics: FAIL -- {} ({})",
            snap.url,
            snap.error.as_deref().unwrap_or("unreachable")
        );
        let _ = out.flush();
        return Ok(1);
    }
    let fmt_us =
        |v: Option<u64>| v.map_or_else(|| "-".into(), |u| format!("{:.2}ms", u as f64 / 1000.0));
    let fault_banner = if faulted {
        let code = snap
            .fault
            .as_deref()
            .or(snap.health_status.as_deref())
            .unwrap_or("degraded");
        match &snap.fault_detail {
            Some(detail) => format!("  FAULT={code} ({detail})"),
            None => format!("  FAULT={code}"),
        }
    } else {
        String::new()
    };
    let loop_banner =
        if snap.loop_p50_us.is_some() || snap.loop_p99_us.is_some() || snap.loop_max_us.is_some() {
            format!(
                "  loop(P50={} P99={} MAX={})",
                fmt_us(snap.loop_p50_us),
                fmt_us(snap.loop_p99_us),
                fmt_us(snap.loop_max_us),
            )
        } else {
            String::new()
        };
    let _ = writeln!(
        out,
        "ui-metrics: {} ({})  FPS={}  AVG={}  P50={}  P90={}  P99={}  MAX={}{loop_banner}  tags={}  CPU={}  temp={}{fault_banner}",
        snap.url,
        snap.runtime.as_deref().unwrap_or("-"),
        snap.fps.map_or_else(|| "-".into(), |v| format!("{v:.1}")),
        fmt_us(snap.det_avg_us),
        fmt_us(snap.det_p50_us),
        fmt_us(snap.det_p90_us),
        fmt_us(snap.det_p99_us),
        fmt_us(snap.det_max_us),
        snap.tags_detected
            .map_or_else(|| "-".into(), |v| v.to_string()),
        snap.cpu_percent
            .map_or_else(|| "-".into(), |v| format!("{v:.1}%")),
        snap.temp_c
            .map_or_else(|| "-".into(), |v| format!("{v:.1}C")),
    );
    let _ = out.flush();
    Ok(0)
}

fn run_ui_report<W: Write>(args: &EspArgs, out: &mut W) -> Result<i32, EspError> {
    if args.urls.is_empty() {
        return Err(EspError::InvalidArg(
            "esp ui-report requires at least one --url <http://local-ip[:port]/>".into(),
        ));
    }
    if let Some(out_path) = &args.out_file {
        for component in out_path.components() {
            if matches!(component, Component::ParentDir) {
                return Err(EspError::InvalidArg(format!(
                    "refused --out path with '..': {}",
                    out_path.display()
                )));
            }
        }
    }
    let timeout = match args.timeout_ms {
        Some(ms) => Duration::from_millis(ms.clamp(50, 5_000)),
        None => DEFAULT_HTTP_DISCOVER_TIMEOUT,
    };

    let mut boards = Vec::with_capacity(args.urls.len());
    for (idx, raw_url) in args.urls.iter().enumerate() {
        let snap = fetch_device_metrics(raw_url, timeout)?;
        let link_kind =
            if snap.url.starts_with("http://127.0.0.1:") || snap.url.starts_with("http://[::1]:") {
                "hmcu"
            } else {
                "direct_ip"
            };
        let label = snap
            .url
            .trim_start_matches("http://")
            .trim_end_matches('/')
            .to_owned();
        boards.push(FleetReportBoard {
            key: format!("board-{idx:02}:{label}"),
            label,
            link_kind: link_kind.into(),
            url: Some(snap.url.clone()),
            tunnel: None,
            metrics: Some(snap),
            serial_faults: None,
            faulted: false,
            active_fault: None,
            active_fault_detail: None,
        });
    }

    let report = build_fleet_report(boards);
    let markdown = render_fleet_report_markdown(&report);

    if let Some(out_path) = &args.out_file {
        if let Some(parent) = out_path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent).map_err(|err| {
                EspError::Io(format!(
                    "creating output directory {}: {err}",
                    parent.display()
                ))
            })?;
        }
        std::fs::write(out_path, &markdown).map_err(|err| {
            EspError::Io(format!(
                "writing fleet report {}: {err}",
                out_path.display()
            ))
        })?;
    }

    if args.json {
        let doc = json!({
            "ok": report.pass,
            "action": "ui-report",
            "out_file": args.out_file,
            "report": report,
            "markdown": markdown,
        });
        let _ = writeln!(out, "{doc}");
    } else {
        let _ = write!(out, "{markdown}");
    }
    let _ = out.flush();
    Ok(if report.pass { 0 } else { 1 })
}

fn run_ui_control<W: Write>(args: &EspArgs, out: &mut W) -> Result<i32, EspError> {
    if args.urls.is_empty() {
        return Err(EspError::InvalidArg(
            "esp ui-control requires at least one --url <http://local-ip[:port]/>".into(),
        ));
    }
    let gain = match args.gain.as_deref() {
        Some(raw) => Some(raw.parse::<f64>().map_err(|_| {
            EspError::InvalidArg(format!(
                "invalid --gain {raw:?} (expected finite number >= 0)"
            ))
        })?),
        None => None,
    };
    let cam_patch = CameraSettingsPatch {
        ae_enable: args.ae,
        exposure_us: args.exposure_us,
        gain,
        frame_rate: args.target_fps,
    };
    let pipe_patch = PipelinePatch {
        dictionary: args.dictionary.clone(),
        tag_size_mm: args.tag_size_mm,
        enabled: args.pipeline_enabled,
    };
    if cam_patch.is_empty() && pipe_patch.is_empty() {
        return Err(EspError::InvalidArg(
            "esp ui-control requires at least one control flag (--ae, --exposure-us, --gain, --fps, --dictionary, --tag-size-mm, --enabled)"
                .into(),
        ));
    }

    let timeout = match args.timeout_ms {
        Some(ms) => Duration::from_millis(ms.clamp(50, 5_000)),
        None => DEFAULT_HTTP_DISCOVER_TIMEOUT,
    };

    let mut results = Vec::with_capacity(args.urls.len());
    for raw_url in &args.urls {
        let res = apply_device_control(
            raw_url,
            args.camera_id.as_deref(),
            (!cam_patch.is_empty()).then_some(&cam_patch),
            args.pipeline_id.as_deref(),
            (!pipe_patch.is_empty()).then_some(&pipe_patch),
            timeout,
        )?;
        results.push(res);
    }

    let total = results.len();
    let succeeded = results.iter().filter(|r| r.ok).count();
    let failed = total - succeeded;
    let all_ok = failed == 0;

    if args.json {
        let doc = json!({
            "ok": all_ok,
            "action": "ui-control",
            "total": total,
            "succeeded": succeeded,
            "failed": failed,
            "results": results,
        });
        let _ = writeln!(out, "{doc}");
    } else {
        let _ = writeln!(
            out,
            "ui-control: {succeeded}/{total} board(s) updated ({failed} failed)"
        );
        for r in &results {
            let verdict = if r.ok { "OK" } else { "FAIL" };
            let err_note = r
                .error
                .as_deref()
                .map_or_else(String::new, |e| format!(" -- {e}"));
            let _ = writeln!(
                out,
                "  {verdict}\t{}\tcam={:?}({:?})\tpipe={:?}({:?})\t{:.1}ms{err_note}",
                r.url, r.camera_id, r.camera_status, r.pipeline_id, r.pipeline_status, r.rtt_ms
            );
        }
    }
    let _ = out.flush();
    Ok(if all_ok { 0 } else { 1 })
}

fn run_ui_calib<W: Write>(args: &EspArgs, out: &mut W) -> Result<i32, EspError> {
    if args.urls.is_empty() {
        return Err(EspError::InvalidArg(
            "esp ui-calib requires at least one --url <http://local-ip[:port]/>".into(),
        ));
    }
    for raw_url in &args.urls {
        validate_direct_device_http_url(raw_url)?;
    }

    if args.calib_read {
        if args.calib_from_dmca.is_some()
            || args.calib_width.is_some()
            || args.calib_height.is_some()
            || args.calib_fx.is_some()
            || args.calib_fy.is_some()
            || args.calib_cx.is_some()
            || args.calib_cy.is_some()
        {
            return Err(EspError::InvalidArg(
                "esp ui-calib --read cannot be combined with --from-dmca or manual intrinsics flags"
                    .into(),
            ));
        }
        let timeout_ms = args.timeout_ms.unwrap_or(1_500).clamp(50, 30_000);
        let camera_id = args.camera_id.as_deref();
        let reads: Result<Vec<_>, EspError> = std::thread::scope(|s| {
            let handles: Vec<_> = args
                .urls
                .iter()
                .map(|url| s.spawn(move || fetch_device_calibration(url, camera_id, timeout_ms)))
                .collect();
            let mut out_vec = Vec::with_capacity(handles.len());
            for h in handles {
                let res = h
                    .join()
                    .map_err(|_| EspError::Io("calibration read worker panicked".into()))??;
                out_vec.push(res);
            }
            Ok(out_vec)
        });
        let reads = reads?;
        let total = reads.len();
        let succeeded = reads.iter().filter(|r| r.ok).count();
        let failed = total - succeeded;
        let all_ok = failed == 0 && total > 0;
        if args.json {
            let doc = json!({
                "ok": all_ok,
                "action": "ui-calib-read",
                "total": total,
                "succeeded": succeeded,
                "failed": failed,
                "boards": reads,
            });
            let _ = writeln!(out, "{doc}");
        } else {
            let rows: Vec<(String, _)> = reads.iter().map(|r| (r.url.clone(), r)).collect();
            let table = render_fleet_calibration_table(&rows);
            let _ = write!(out, "{table}");
            for r in &reads {
                if let Some(err) = &r.error {
                    let _ = writeln!(out, "FAIL\t{}\t{err}", r.url);
                }
            }
        }
        let _ = out.flush();
        return Ok(if all_ok { 0 } else { 1 });
    }

    let payload = if let Some(dmca_path) = &args.calib_from_dmca {
        if dmca_path.as_os_str().is_empty()
            || dmca_path
                .components()
                .any(|c| matches!(c, Component::ParentDir))
        {
            return Err(EspError::InvalidArg(format!(
                "refusing unsafe --from-dmca path {}",
                dmca_path.display()
            )));
        }
        let meta = std::fs::symlink_metadata(dmca_path)
            .map_err(|err| EspError::Io(format!("stat {}: {err}", dmca_path.display())))?;
        if meta.file_type().is_symlink() {
            return Err(EspError::InvalidArg(format!(
                "refusing symlink --from-dmca {}",
                dmca_path.display()
            )));
        }
        let bytes = std::fs::read(dmca_path)
            .map_err(|err| EspError::Io(format!("reading {}: {err}", dmca_path.display())))?;
        parse_dmca_calibration_blob(&bytes).map_err(EspError::ParseOutput)?
    } else {
        let width = args.calib_width.ok_or_else(|| {
            EspError::InvalidArg("esp ui-calib requires --width <px> (16..=16384)".into())
        })?;
        let height = args.calib_height.ok_or_else(|| {
            EspError::InvalidArg("esp ui-calib requires --height <px> (16..=16384)".into())
        })?;
        let parse_f = |opt: Option<&str>, flag: &str| -> Result<f64, EspError> {
            let raw = opt.ok_or_else(|| {
                EspError::InvalidArg(format!("esp ui-calib requires {flag} <value>"))
            })?;
            raw.parse::<f64>().map_err(|_| {
                EspError::InvalidArg(format!("invalid {flag} {raw:?} (expected finite number)"))
            })
        };
        let p = CameraCalibrationPayload {
            width,
            height,
            fx: parse_f(args.calib_fx.as_deref(), "--fx")?,
            fy: parse_f(args.calib_fy.as_deref(), "--fy")?,
            cx: parse_f(args.calib_cx.as_deref(), "--cx")?,
            cy: parse_f(args.calib_cy.as_deref(), "--cy")?,
        };
        p.validate()?;
        p
    };

    let timeout = match args.timeout_ms {
        Some(ms) => Duration::from_millis(ms.clamp(50, 5_000)),
        None => DEFAULT_HTTP_DISCOVER_TIMEOUT,
    };

    let camera_id = args.camera_id.as_deref();
    let results: Result<Vec<_>, EspError> = std::thread::scope(|s| {
        let handles: Vec<_> = args
            .urls
            .iter()
            .map(|url| {
                let payload_ref = &payload;
                s.spawn(move || put_device_calibration(url, camera_id, payload_ref, timeout))
            })
            .collect();
        let mut out_vec = Vec::with_capacity(handles.len());
        for h in handles {
            let res = h
                .join()
                .map_err(|_| EspError::Io("calibration worker thread panicked".into()))??;
            out_vec.push(res);
        }
        Ok(out_vec)
    });
    let results = results?;

    let total = results.len();
    let succeeded = results.iter().filter(|r| r.ok).count();
    let failed = total - succeeded;
    let all_ok = failed == 0;

    if args.json {
        let doc = json!({
            "ok": all_ok,
            "action": "ui-calib",
            "calibration": payload,
            "total": total,
            "succeeded": succeeded,
            "failed": failed,
            "results": results,
        });
        let _ = writeln!(out, "{doc}");
    } else {
        let _ = writeln!(
            out,
            "ui-calib: {succeeded}/{total} board(s) calibrated ({}x{}, fx={:.1}, fy={:.1}, cx={:.1}, cy={:.1})",
            payload.width, payload.height, payload.fx, payload.fy, payload.cx, payload.cy
        );
        for r in &results {
            let verdict = if r.ok { "OK" } else { "FAIL" };
            let err_note = r
                .error
                .as_deref()
                .map_or_else(String::new, |e| format!(" -- {e}"));
            let _ = writeln!(
                out,
                "  {verdict}\t{}\tcam={:?}({:?})\t{:.1}ms{err_note}",
                r.url, r.camera_id, r.status, r.rtt_ms
            );
        }
    }
    let _ = out.flush();
    Ok(if all_ok { 0 } else { 1 })
}

fn run_ui_bench<W: Write>(args: &EspArgs, out: &mut W) -> Result<i32, EspError> {
    if args.urls.is_empty() {
        return Err(EspError::InvalidArg(
            "esp ui-bench requires at least one --url <http://local-ip[:port]/>".into(),
        ));
    }
    let max_frame_ms = match args.bench_max_ms.as_deref() {
        Some(raw) => Some(raw.parse::<f64>().map_err(|_| {
            EspError::InvalidArg(format!(
                "invalid --max-ms {raw:?} (expected finite number > 0)"
            ))
        })?),
        None => None,
    };
    let config = DeviceBenchConfig {
        samples: args.bench_samples.unwrap_or(DEFAULT_BENCH_SAMPLES),
        interval_ms: args.bench_interval_ms.unwrap_or(DEFAULT_BENCH_INTERVAL_MS),
        timeout_ms: args.timeout_ms.unwrap_or(DEFAULT_BENCH_TIMEOUT_MS),
        max_frame_ms,
    };
    config.validate()?;

    // Validate every URL and optional output path fail-closed before touching any socket.
    for raw_url in &args.urls {
        validate_direct_device_http_url(raw_url)?;
    }
    if let Some(out_path) = &args.out_file {
        validate_safe_out_path(out_path)?;
    }

    let results: Result<Vec<_>, EspError> = std::thread::scope(|s| {
        let handles: Vec<_> = args
            .urls
            .iter()
            .map(|url| {
                let cfg_ref = &config;
                s.spawn(move || sample_device_bench(url, cfg_ref))
            })
            .collect();
        let mut out_vec = Vec::with_capacity(handles.len());
        for h in handles {
            let res = h
                .join()
                .map_err(|_| EspError::Io("bench worker thread panicked".into()))??;
            out_vec.push(res);
        }
        Ok(out_vec)
    });
    let results = results?;

    let total = results.len();
    let passed_count = results.iter().filter(|r| r.passed).count();
    let failed_count = total - passed_count;
    let all_passed = failed_count == 0;

    let doc = json!({
        "ok": all_passed,
        "format": DEVICE_BENCH_FORMAT,
        "version": DEVICE_BENCH_VERSION,
        "action": "ui-bench",
        "config": config,
        "total": total,
        "passed": passed_count,
        "failed": failed_count,
        "out_file": args.out_file,
        "boards": results,
    });

    if let Some(out_path) = &args.out_file {
        let pretty = serde_json::to_string_pretty(&doc)
            .map_err(|err| EspError::Io(format!("serializing ui-bench JSON: {err}")))?;
        write_safe_output_file(out_path, &format!("{pretty}\n"))?;
    }

    if args.json {
        let _ = writeln!(out, "{doc}");
    } else {
        let rows: Vec<(String, _)> = results.iter().map(|r| (r.url.clone(), r)).collect();
        let table = render_fleet_bench_table(&rows);
        let _ = write!(out, "{table}");
        for r in &results {
            if let Some(reason) = &r.failure_reason {
                let _ = writeln!(out, "FAIL\t{}\t{reason}", r.url);
            }
        }
    }
    let _ = out.flush();
    Ok(if all_passed { 0 } else { 1 })
}

fn validate_safe_out_path(path: &Path) -> Result<(), EspError> {
    if path.as_os_str().is_empty() || path.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err(EspError::InvalidArg(format!(
            "refusing unsafe output path {}",
            path.display()
        )));
    }
    if let Ok(meta) = std::fs::symlink_metadata(path)
        && meta.file_type().is_symlink()
    {
        return Err(EspError::InvalidArg(format!(
            "refusing to overwrite symlink {}",
            path.display()
        )));
    }
    Ok(())
}

fn run_ui_snapshot<W: Write>(args: &EspArgs, out: &mut W) -> Result<i32, EspError> {
    if args.urls.is_empty() {
        return Err(EspError::InvalidArg(
            "esp ui-snapshot requires at least one --url <http://local-ip[:port]/>".into(),
        ));
    }
    let out_dir = args
        .out_dir
        .as_deref()
        .ok_or_else(|| EspError::InvalidArg("esp ui-snapshot requires --out-dir <dir>".into()))?;
    validate_safe_out_path(out_dir)?;

    let timeout_ms = args.timeout_ms.unwrap_or(DEFAULT_SNAPSHOT_TIMEOUT_MS);
    if !(50..=30_000).contains(&timeout_ms) {
        return Err(EspError::InvalidArg(format!(
            "invalid --timeout-ms {timeout_ms} (expected 50..=30000)"
        )));
    }

    let mut targets: Vec<(String, String)> = Vec::with_capacity(args.urls.len());
    let mut slug_counts: std::collections::BTreeMap<String, usize> =
        std::collections::BTreeMap::new();
    for raw_url in &args.urls {
        let valid = validate_direct_device_http_url(raw_url)?;
        let base_slug = slug_for_device_url(&valid.normalized_url);
        let n = slug_counts.entry(base_slug.clone()).or_insert(0);
        *n += 1;
        let slug = if *n == 1 {
            base_slug
        } else {
            format!("{base_slug}-{n}")
        };
        targets.push((valid.normalized_url, slug));
    }

    let camera_id = args.camera_id.as_deref();
    let captured: Vec<_> = std::thread::scope(|s| {
        let handles: Vec<_> = targets
            .iter()
            .map(|(url, slug)| {
                s.spawn(move || {
                    let res =
                        fetch_device_snapshot(url, camera_id, timeout_ms).and_then(|bundle| {
                            let (jpg_path, json_path) =
                                write_device_snapshot_bundle(out_dir, slug, &bundle)?;
                            Ok((bundle, jpg_path, json_path))
                        });
                    (url.clone(), slug.clone(), res)
                })
            })
            .collect();
        let mut out_vec = Vec::with_capacity(handles.len());
        for h in handles {
            if let Ok(item) = h.join() {
                out_vec.push(item);
            }
        }
        out_vec
    });

    let mut entries = Vec::with_capacity(captured.len());
    let mut succeeded = 0usize;
    let mut failed = 0usize;

    for (url, slug, res) in captured {
        match res {
            Ok((bundle, jpg_path, json_path)) => {
                succeeded += 1;
                entries.push(json!({
                    "url": url,
                    "slug": slug,
                    "ok": true,
                    "camera_id": bundle.camera_id,
                    "jpeg_bytes": bundle.jpeg_bytes,
                    "jpeg_sha256": bundle.jpeg_sha256,
                    "rtt_ms": bundle.rtt_ms,
                    "tags_detected": bundle.metrics.tags_detected,
                    "fps": bundle.metrics.fps,
                    "det_max_ms": bundle.metrics.det_max_us.map(|u| ((u as f64 / 1000.0) * 100.0).round() / 100.0),
                    "loop_max_ms": bundle.metrics.loop_max_us.map(|u| ((u as f64 / 1000.0) * 100.0).round() / 100.0),
                    "fault": bundle.metrics.fault,
                    "fault_detail": bundle.metrics.fault_detail,
                    "jpg_path": jpg_path,
                    "json_path": json_path,
                }));
            }
            Err(err) => {
                failed += 1;
                entries.push(json!({
                    "url": url,
                    "slug": slug,
                    "ok": false,
                    "error": err.to_string(),
                }));
            }
        }
    }

    let total = succeeded + failed;
    let all_ok = failed == 0 && total > 0;
    if args.json {
        let doc = json!({
            "ok": all_ok,
            "format": DEVICE_SNAPSHOT_FORMAT,
            "version": DEVICE_SNAPSHOT_VERSION,
            "action": "ui-snapshot",
            "out_dir": out_dir,
            "total": total,
            "succeeded": succeeded,
            "failed": failed,
            "snapshots": entries,
        });
        let _ = writeln!(out, "{doc}");
    } else {
        let _ = writeln!(
            out,
            "ui-snapshot: {succeeded}/{total} board(s) captured -> {}",
            out_dir.display()
        );
        for e in &entries {
            let url = e["url"].as_str().unwrap_or("-");
            if e["ok"].as_bool() == Some(true) {
                let bytes = e["jpeg_bytes"].as_u64().unwrap_or(0);
                let tags = e["tags_detected"]
                    .as_u64()
                    .map_or_else(|| "-".into(), |t| t.to_string());
                let fps = e["fps"]
                    .as_f64()
                    .map_or_else(|| "-".into(), |f| format!("{f:.1}"));
                let fault = e["fault"].as_str().unwrap_or("ok");
                let jpg = e["jpg_path"].as_str().unwrap_or("-");
                let _ = writeln!(
                    out,
                    "  OK\t{url}\tbytes={bytes}\ttags={tags}\tfps={fps}\tfault={fault}\t{jpg}"
                );
            } else {
                let err = e["error"].as_str().unwrap_or("error");
                let _ = writeln!(out, "  FAIL\t{url}\t{err}");
            }
        }
    }
    let _ = out.flush();
    Ok(if all_ok { 0 } else { 1 })
}

fn run_ui_smoke<W: Write>(args: &EspArgs, out: &mut W) -> Result<i32, EspError> {
    if args.urls.is_empty() {
        return Err(EspError::InvalidArg(
            "esp ui-smoke requires at least one --url <http://local-ip[:port]/>".into(),
        ));
    }
    let timeout_ms = args.timeout_ms.unwrap_or(DEFAULT_UI_SMOKE_TIMEOUT_MS);
    if !(50..=30_000).contains(&timeout_ms) {
        return Err(EspError::InvalidArg(format!(
            "invalid --timeout-ms {timeout_ms} (expected 50..=30000)"
        )));
    }
    for raw_url in &args.urls {
        validate_direct_device_http_url(raw_url)?;
    }

    let results: Result<Vec<_>, EspError> = std::thread::scope(|s| {
        let handles: Vec<_> = args
            .urls
            .iter()
            .map(|url| s.spawn(move || run_device_ui_smoke(url, timeout_ms)))
            .collect();
        let mut out_vec = Vec::with_capacity(handles.len());
        for h in handles {
            let res = h
                .join()
                .map_err(|_| EspError::Io("ui-smoke worker thread panicked".into()))??;
            out_vec.push(res);
        }
        Ok(out_vec)
    });
    let results = results?;

    let total = results.len();
    let passed = results.iter().filter(|r| r.passed).count();
    let failed = total - passed;
    let all_passed = failed == 0 && total > 0;

    if args.json {
        let doc = json!({
            "ok": all_passed,
            "format": DEVICE_UI_SMOKE_FORMAT,
            "version": DEVICE_UI_SMOKE_VERSION,
            "action": "ui-smoke",
            "total": total,
            "passed": passed,
            "failed": failed,
            "boards": results,
        });
        let _ = writeln!(out, "{doc}");
    } else {
        let rows: Vec<(String, _)> = results.iter().map(|r| (r.url.clone(), r)).collect();
        let table = render_fleet_smoke_table(&rows);
        let _ = write!(out, "{table}");
        for r in &results {
            for f in &r.failures {
                let _ = writeln!(out, "FAIL\t{}\t{f}", r.url);
            }
        }
    }
    let _ = out.flush();
    Ok(if all_passed { 0 } else { 1 })
}

async fn run_ui_watch<W: Write>(args: &EspArgs, env: &Env, out: &mut W) -> Result<i32, EspError> {
    if args.urls.is_empty() {
        return Err(EspError::InvalidArg(
            "esp ui-watch requires at least one --url <http://local-ip[:port]/>".into(),
        ));
    }
    let interval_ms = args
        .bench_interval_ms
        .unwrap_or(DEFAULT_UI_WATCH_INTERVAL_MS);
    if interval_ms > 60_000 {
        return Err(EspError::InvalidArg(format!(
            "invalid --interval-ms {interval_ms} (expected 0..=60000)"
        )));
    }
    let timeout_ms = args.timeout_ms.unwrap_or(DEFAULT_UI_WATCH_TIMEOUT_MS);
    if !(50..=30_000).contains(&timeout_ms) {
        return Err(EspError::InvalidArg(format!(
            "invalid --timeout-ms {timeout_ms} (expected 50..=30000)"
        )));
    }
    let max_frame_ms = match args.bench_max_ms.as_deref() {
        Some(raw) => {
            let v = raw.parse::<f64>().map_err(|_| {
                EspError::InvalidArg(format!(
                    "invalid --max-ms {raw:?} (expected finite number > 0)"
                ))
            })?;
            if !v.is_finite() || v <= 0.0 {
                return Err(EspError::InvalidArg(format!(
                    "invalid --max-ms {v} (expected finite number > 0)"
                )));
            }
            Some(v)
        }
        None => None,
    };

    // Validate every URL upfront before polling any board.
    let mut normalized_urls = Vec::with_capacity(args.urls.len());
    for raw_url in &args.urls {
        normalized_urls.push(validate_direct_device_http_url(raw_url)?.normalized_url);
    }

    let max_ticks = args.watch_ticks.unwrap_or(0);
    let mut tick_idx = 0usize;
    let mut saw_fault = false;
    let mut saw_max_breach = false;

    loop {
        tick_idx += 1;
        let urls_batch = normalized_urls.clone();
        let batch = tokio::task::spawn_blocking(move || {
            std::thread::scope(|s| {
                let handles: Vec<_> = urls_batch
                    .iter()
                    .map(|url| {
                        s.spawn(move || poll_device_watch_tick(url, timeout_ms, max_frame_ms))
                    })
                    .collect();
                let mut results = Vec::with_capacity(handles.len());
                for h in handles {
                    if let Ok(Ok(tick)) = h.join() {
                        results.push(tick);
                    }
                }
                results
            })
        })
        .await
        .map_err(|err| EspError::Io(format!("ui-watch worker join: {err}")))?;

        for t in &batch {
            if !t.ok || t.fault.is_some() {
                saw_fault = true;
            }
            if t.max_breached {
                saw_max_breach = true;
            }
            if args.json {
                let doc = json!({
                    "format": DEVICE_UI_WATCH_FORMAT,
                    "version": DEVICE_UI_WATCH_VERSION,
                    "tick": tick_idx,
                    "max_frame_ms": max_frame_ms,
                    "board": t,
                });
                let _ = writeln!(out, "{doc}");
            } else {
                let _ = writeln!(out, "tick={tick_idx} {}", format_watch_tick_line(t));
            }
        }
        let _ = out.flush();

        if max_ticks > 0 && tick_idx >= max_ticks {
            break;
        }
        if interval_ms > 0 {
            let sleep_dur = Duration::from_millis(interval_ms);
            if let Some(stop) = &env.stop {
                tokio::select! {
                    () = stop.notified() => break,
                    () = tokio::time::sleep(sleep_dur) => {}
                }
            } else {
                tokio::time::sleep(sleep_dur).await;
            }
        }
    }

    let failed = (args.fail_on_fault && saw_fault) || (args.fail_on_max && saw_max_breach);
    Ok(if failed { 1 } else { 0 })
}

fn run_ui_record<W: Write>(args: &EspArgs, out: &mut W) -> Result<i32, EspError> {
    if args.urls.is_empty() {
        return Err(EspError::InvalidArg(
            "esp ui-record requires at least one --url <http://local-ip[:port]/>".into(),
        ));
    }
    let parse_opt_f = |opt: Option<&str>, flag: &str| -> Result<Option<f64>, EspError> {
        match opt {
            Some(raw) => Ok(Some(raw.parse::<f64>().map_err(|_| {
                EspError::InvalidArg(format!(
                    "invalid {flag} {raw:?} (expected finite number >= 0)"
                ))
            })?)),
            None => Ok(None),
        }
    };
    let config = RecordCaptureConfig {
        frames: args.record_frames.unwrap_or(DEFAULT_RECORD_FRAMES),
        interval_ms: args.bench_interval_ms.unwrap_or(DEFAULT_RECORD_INTERVAL_MS),
        timeout_ms: args.timeout_ms.unwrap_or(DEFAULT_RECORD_TIMEOUT_MS),
        max_skew_pct: parse_opt_f(args.max_skew_pct.as_deref(), "--max-skew-pct")?,
        max_jitter_px: parse_opt_f(args.max_jitter_px.as_deref(), "--max-jitter-px")?,
        max_pose_flips: args.max_pose_flips,
    };
    config.validate()?;

    if let Some(dir) = args.out_dir.as_deref() {
        validate_safe_out_path(dir)?;
    }

    let mut targets: Vec<(String, String)> = Vec::with_capacity(args.urls.len());
    let mut slug_counts: std::collections::BTreeMap<String, usize> =
        std::collections::BTreeMap::new();
    for raw_url in &args.urls {
        let valid = validate_direct_device_http_url(raw_url)?;
        let base_slug = slug_for_device_url(&valid.normalized_url);
        let n = slug_counts.entry(base_slug.clone()).or_insert(0);
        *n += 1;
        let slug = if *n == 1 {
            base_slug
        } else {
            format!("{base_slug}-{n}")
        };
        targets.push((valid.normalized_url, slug));
    }

    let multi = targets.len() > 1;
    let out_dir_opt = args.out_dir.as_deref();
    let captured: Result<Vec<_>, EspError> = std::thread::scope(|s| {
        let handles: Vec<_> = targets
            .iter()
            .map(|(url, slug)| {
                let cfg_ref = &config;
                s.spawn(move || {
                    let bundle = record_device_sequence(url, cfg_ref)?;
                    if let Some(root) = out_dir_opt {
                        let dest = if multi {
                            root.join(slug)
                        } else {
                            root.to_path_buf()
                        };
                        write_recorded_sequence_bundle(&dest, &bundle)?;
                    }
                    Ok::<_, EspError>(bundle.summary)
                })
            })
            .collect();
        let mut out_vec = Vec::with_capacity(handles.len());
        for h in handles {
            let res = h
                .join()
                .map_err(|_| EspError::Io("ui-record worker thread panicked".into()))??;
            out_vec.push(res);
        }
        Ok(out_vec)
    });
    let summaries = captured?;

    let total = summaries.len();
    let passed = summaries.iter().filter(|s| s.passed).count();
    let failed = total - passed;
    let all_passed = failed == 0 && total > 0;

    if args.json {
        let doc = json!({
            "ok": all_passed,
            "format": DEVICE_RECORD_FORMAT,
            "version": DEVICE_RECORD_VERSION,
            "action": "ui-record",
            "config": config,
            "out_dir": args.out_dir,
            "total": total,
            "passed": passed,
            "failed": failed,
            "boards": summaries,
        });
        let _ = writeln!(out, "{doc}");
    } else {
        let rows: Vec<(String, _)> = summaries.iter().map(|s| (s.url.clone(), s)).collect();
        let table = render_fleet_record_table(&rows);
        let _ = write!(out, "{table}");
        for s in &summaries {
            for f in &s.failures {
                let _ = writeln!(out, "FAIL\t{}\t{f}", s.url);
            }
        }
    }
    let _ = out.flush();
    Ok(if all_passed { 0 } else { 1 })
}

fn run_release_verify<W: Write>(args: &EspArgs, out: &mut W) -> Result<i32, EspError> {
    let seal_path = args.seal_file.as_deref().ok_or_else(|| {
        EspError::Manifest("esp release-verify requires --seal <release-merkle-seal.json>".into())
    })?;
    let default_bundle_dir = match seal_path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    let bundle_dir = args.bundle_dir.as_deref().unwrap_or(default_bundle_dir);

    let verification =
        verify_release_merkle_seal(seal_path, bundle_dir, args.expected_root.as_deref())
            .map_err(EspError::Manifest)?;

    if args.json {
        let doc = json!({
            "ok": verification.verified,
            "format": RELEASE_SEAL_VERIFY_FORMAT,
            "version": RELEASE_SEAL_VERIFY_VERSION,
            "action": "release-verify",
            "verification": verification,
        });
        let _ = writeln!(out, "{doc}");
    } else {
        let table = render_release_seal_table(&verification);
        let _ = write!(out, "{table}");
    }
    let _ = out.flush();
    Ok(if verification.verified { 0 } else { 1 })
}

fn run_release_preflight<W: Write>(args: &EspArgs, out: &mut W) -> Result<i32, EspError> {
    let seal_path = args.seal_file.as_deref().ok_or_else(|| {
        EspError::Manifest(
            "esp release-preflight requires --seal <release-merkle-seal.json>".into(),
        )
    })?;
    let default_bundle_dir = match seal_path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    let bundle_dir = args.bundle_dir.as_deref().unwrap_or(default_bundle_dir);

    let preflight = preflight_release_bundle(seal_path, bundle_dir, args.expected_root.as_deref())
        .map_err(EspError::Manifest)?;

    if args.json {
        let doc = json!({
            "ok": preflight.pass && preflight.verified,
            "format": RELEASE_PREFLIGHT_FORMAT,
            "version": RELEASE_PREFLIGHT_VERSION,
            "action": "release-preflight",
            "preflight": preflight,
        });
        let _ = writeln!(out, "{doc}");
    } else {
        let table = render_release_preflight_table(&preflight);
        let _ = write!(out, "{table}");
    }
    let _ = out.flush();
    Ok(if preflight.pass && preflight.verified {
        0
    } else {
        1
    })
}

fn run_ui_doctor_cmd<W: Write>(args: &EspArgs, out: &mut W) -> Result<i32, EspError> {
    if args.urls.is_empty() && !args.discover {
        return Err(EspError::InvalidArg(
            "esp ui-doctor requires at least one --url <http://local-ip[:port]/> or --discover"
                .into(),
        ));
    }

    let parse_opt_f = |raw: Option<&str>, flag: &str| -> Result<Option<f64>, EspError> {
        match raw {
            None => Ok(None),
            Some(s) => {
                let v = s
                    .parse::<f64>()
                    .map_err(|_| EspError::InvalidArg(format!("invalid {flag} value {s:?}")))?;
                if !v.is_finite() || v < 0.0 {
                    return Err(EspError::InvalidArg(format!(
                        "{flag} must be finite and >= 0.0 (got {s:?})"
                    )));
                }
                Ok(Some(v))
            }
        }
    };

    let timeout_ms = args.timeout_ms.unwrap_or(DEFAULT_DOCTOR_TIMEOUT_MS);
    let opts = UiDoctorOptions {
        frames: args.record_frames.unwrap_or(DEFAULT_DOCTOR_FRAMES),
        interval_ms: args.bench_interval_ms.unwrap_or(DEFAULT_DOCTOR_INTERVAL_MS),
        timeout_ms,
        camera_id: args.camera_id.clone(),
        max_jitter_px: match parse_opt_f(args.max_jitter_px.as_deref(), "--max-jitter-px")? {
            Some(v) => Some(v),
            None => Some(DEFAULT_DOCTOR_MAX_JITTER_PX),
        },
        max_skew_pct: match parse_opt_f(args.max_skew_pct.as_deref(), "--max-skew-pct")? {
            Some(v) => Some(v),
            None => Some(DEFAULT_DOCTOR_MAX_SKEW_PCT),
        },
        max_pose_flips: Some(args.max_pose_flips.unwrap_or(DEFAULT_DOCTOR_MAX_POSE_FLIPS)),
    };
    opts.validate()?;

    let mut targets: Vec<String> = Vec::new();
    let mut seen: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for raw_url in &args.urls {
        let valid = validate_direct_device_http_url(raw_url)?;
        if seen.insert(valid.normalized_url.clone()) {
            targets.push(valid.normalized_url);
        }
    }
    if args.discover {
        let disc_cfg = UiNetDiscoverConfig {
            timeout: Duration::from_millis(
                timeout_ms.min(DEFAULT_HTTP_DISCOVER_TIMEOUT.as_millis() as u64),
            ),
            ..UiNetDiscoverConfig::default()
        };
        let disc = discover_ui_net_endpoints(&SystemNetInterfaceSource, &disc_cfg)?;
        for ep in disc.endpoints {
            if seen.insert(ep.url.clone()) {
                targets.push(ep.url);
            }
        }
    }
    if targets.is_empty() {
        return Err(EspError::InvalidArg(
            "esp ui-doctor found 0 target boards (pass --url or check local USB-NCM / LAN endpoints)"
                .into(),
        ));
    }

    let reports: Result<Vec<_>, EspError> = std::thread::scope(|s| {
        let handles: Vec<_> = targets
            .iter()
            .map(|url| {
                let opts_ref = &opts;
                s.spawn(move || run_ui_doctor(url, opts_ref))
            })
            .collect();
        let mut collected = Vec::with_capacity(handles.len());
        for h in handles {
            let rep = h
                .join()
                .map_err(|_| EspError::Io("ui-doctor worker thread panicked".into()))??;
            collected.push(rep);
        }
        Ok(collected)
    });
    let reports = reports?;

    let total = reports.len();
    let passed = reports.iter().filter(|r| r.passed).count();
    let failed = total - passed;
    let all_passed = failed == 0 && total > 0;

    let rows: Vec<(String, _)> = reports.iter().map(|r| (r.url.clone(), r)).collect();
    let markdown = render_fleet_doctor_table(&rows);

    if args.json {
        let doc = json!({
            "ok": all_passed,
            "format": DEVICE_UI_DOCTOR_FORMAT,
            "version": DEVICE_UI_DOCTOR_VERSION,
            "action": "ui-doctor",
            "options": opts,
            "total": total,
            "passed": passed,
            "failed": failed,
            "boards": reports,
            "markdown": if args.markdown { Some(&markdown) } else { None },
        });
        let _ = writeln!(out, "{doc}");
    } else {
        let _ = write!(out, "{markdown}");
    }
    let _ = out.flush();
    Ok(if all_passed { 0 } else { 1 })
}

fn run_ui_export_gates<W: Write>(args: &EspArgs, out: &mut W) -> Result<i32, EspError> {
    if args.urls.is_empty() && !args.discover {
        return Err(EspError::InvalidArg(
            "esp ui-export-gates requires at least one --url <http://local-ip[:port]/> or --discover"
                .into(),
        ));
    }
    let out_dir = args.out_dir.as_deref().ok_or_else(|| {
        EspError::InvalidArg("esp ui-export-gates requires --out-dir <dir>".into())
    })?;
    let transport = match args.transport.as_deref() {
        Some(raw) => LinkTransportKind::parse(raw)?,
        None => LinkTransportKind::Ethernet,
    };

    let parse_opt_f = |raw: Option<&str>, flag: &str| -> Result<Option<f64>, EspError> {
        match raw {
            None => Ok(None),
            Some(s) => {
                let v = s
                    .parse::<f64>()
                    .map_err(|_| EspError::InvalidArg(format!("invalid {flag} value {s:?}")))?;
                if !v.is_finite() || v < 0.0 {
                    return Err(EspError::InvalidArg(format!(
                        "{flag} must be finite and >= 0.0 (got {s:?})"
                    )));
                }
                Ok(Some(v))
            }
        }
    };

    let timeout_ms = args.timeout_ms.unwrap_or(DEFAULT_DOCTOR_TIMEOUT_MS);
    let doctor = UiDoctorOptions {
        frames: args.record_frames.unwrap_or(DEFAULT_DOCTOR_FRAMES),
        interval_ms: args.bench_interval_ms.unwrap_or(DEFAULT_DOCTOR_INTERVAL_MS),
        timeout_ms,
        camera_id: args.camera_id.clone(),
        max_jitter_px: match parse_opt_f(args.max_jitter_px.as_deref(), "--max-jitter-px")? {
            Some(v) => Some(v),
            None => Some(DEFAULT_DOCTOR_MAX_JITTER_PX),
        },
        max_skew_pct: match parse_opt_f(args.max_skew_pct.as_deref(), "--max-skew-pct")? {
            Some(v) => Some(v),
            None => Some(DEFAULT_DOCTOR_MAX_SKEW_PCT),
        },
        max_pose_flips: Some(args.max_pose_flips.unwrap_or(DEFAULT_DOCTOR_MAX_POSE_FLIPS)),
    };
    doctor.validate()?;

    let mut targets: Vec<(String, String)> = Vec::new();
    let mut seen: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for raw_url in &args.urls {
        let valid = validate_direct_device_http_url(raw_url)?;
        if seen.insert(valid.normalized_url.clone()) {
            let label = slug_for_device_url(&valid.normalized_url);
            targets.push((label, valid.normalized_url));
        }
    }
    if args.discover {
        let disc_cfg = UiNetDiscoverConfig {
            timeout: Duration::from_millis(
                timeout_ms.min(DEFAULT_HTTP_DISCOVER_TIMEOUT.as_millis() as u64),
            ),
            ..UiNetDiscoverConfig::default()
        };
        let disc = discover_ui_net_endpoints(&SystemNetInterfaceSource, &disc_cfg)?;
        for ep in disc.endpoints {
            if seen.insert(ep.url.clone()) {
                let label = slug_for_device_url(&ep.url);
                targets.push((label, ep.url));
            }
        }
    }
    if targets.is_empty() {
        return Err(EspError::InvalidArg(
            "esp ui-export-gates found 0 target boards (pass --url or check local endpoints)"
                .into(),
        ));
    }

    let summary = export_ui_gates(
        &targets,
        out_dir,
        &UiGatesExportConfig { transport, doctor },
    )?;
    let all_passed = summary.failed == 0 && summary.total > 0;

    if args.json {
        let doc = json!({
            "ok": all_passed,
            "action": "ui-export-gates",
            "export": summary,
        });
        let _ = writeln!(out, "{doc}");
    } else {
        let rows: Vec<(String, _)> = summary.boards.iter().map(|r| (r.url.clone(), r)).collect();
        let table = render_fleet_doctor_table(&rows);
        let _ = write!(out, "{table}");
        let _ = writeln!(
            out,
            "exported: {} ({} target(s), transport={})",
            summary.link_health_path,
            summary.link_health.targets.len(),
            summary.transport.as_str()
        );
        let _ = writeln!(
            out,
            "exported: {} ({} target(s))",
            summary.quad_stability_path,
            summary.quad_stability.targets.len()
        );
        let _ = writeln!(
            out,
            "exported: {} ({} target(s))",
            summary.frame_budget_path,
            summary.frame_budget.targets.len()
        );
        let _ = writeln!(
            out,
            "exported: {} ({} target(s))",
            summary.optics_path,
            summary.optics.targets.len()
        );
        let _ = writeln!(
            out,
            "exported: {} ({} target(s))",
            summary.clock_sync_path,
            summary.clock_sync.targets.len()
        );
        let _ = writeln!(
            out,
            "exported: {} ({} target(s))",
            summary.ota_rollout_path,
            summary.ota_rollout.targets.len()
        );
        let _ = writeln!(
            out,
            "exported: {} ({} target(s))",
            summary.watchdog_path,
            summary.watchdog.targets.len()
        );
        let _ = writeln!(
            out,
            "exported: {} ({} target(s))",
            summary.thermal_power_path,
            summary.thermal_power.targets.len()
        );
        let _ = writeln!(
            out,
            "exported: {} ({} target(s))",
            summary.nvram_health_path,
            summary.nvram_health.targets.len()
        );
        let _ = writeln!(
            out,
            "exported: {} ({} target(s))",
            summary.alert_gate_path,
            summary.alert_gate.targets.len()
        );
        let _ = writeln!(
            out,
            "exported: {} ({} target(s))",
            summary.calib_session_path,
            summary.calib_session.targets.len()
        );
        let _ = writeln!(
            out,
            "exported: {} ({} target(s))",
            summary.power_rails_path,
            summary.power_rails.targets.len()
        );
        let _ = writeln!(
            out,
            "exported: {} ({} target(s))",
            summary.fleet_peers_path,
            summary.fleet_peers.targets.len()
        );
        let _ = writeln!(
            out,
            "exported: {} ({} target(s))",
            summary.stage_profiler_path,
            summary.stage_profiler.targets.len()
        );
        let _ = writeln!(
            out,
            "exported: {} ({} target(s))",
            summary.frame_pacer_path,
            summary.frame_pacer.targets.len()
        );
        let _ = writeln!(
            out,
            "exported: {} ({} target(s))",
            summary.memory_headroom_path,
            summary.memory_headroom.targets.len()
        );
        let _ = writeln!(
            out,
            "exported: {} ({} target(s))",
            summary.exposure_path,
            summary.exposure.targets.len()
        );
        let _ = writeln!(
            out,
            "exported: {} ({} target(s))",
            summary.max_latency_sla_path,
            summary.max_latency_sla.targets.len()
        );
        let _ = writeln!(
            out,
            "exported: {} ({} target(s))",
            summary.core_balance_path,
            summary.core_balance.targets.len()
        );
        let _ = writeln!(
            out,
            "exported: {} ({} target(s))",
            summary.health_rollup_path,
            summary.health_rollup.targets.len()
        );
        let _ = writeln!(
            out,
            "exported: {} ({} target(s))",
            summary.dma_contention_path,
            summary.dma_contention.targets.len()
        );
        let _ = writeln!(
            out,
            "exported: {} ({} target(s))",
            summary.work_scheduler_path,
            summary.work_scheduler.targets.len()
        );
        let _ = writeln!(
            out,
            "exported: {} ({} target(s))",
            summary.fleet_beacons_path,
            summary.fleet_beacons.targets.len()
        );
        let _ = writeln!(
            out,
            "exported: {} ({} target(s))",
            summary.vision_compliance_path,
            summary.vision_compliance.targets.len()
        );
        let _ = writeln!(
            out,
            "exported: {} ({} target(s))",
            summary.vision_budget_path,
            summary.vision_budget.targets.len()
        );
        let _ = writeln!(
            out,
            "exported: {} ({} target(s))",
            summary.camera_integrity_path,
            summary.camera_integrity.targets.len()
        );
        let _ = writeln!(
            out,
            "exported: {} ({} target(s))",
            summary.relay_link_path,
            summary.relay_link.targets.len()
        );
        let _ = writeln!(
            out,
            "exported: {} ({} target(s))",
            summary.display_health_path,
            summary.display_health.targets.len()
        );
        let _ = writeln!(
            out,
            "exported: {} ({} target(s))",
            summary.media_receipt_path,
            summary.media_receipt.targets.len()
        );
        let _ = writeln!(
            out,
            "exported: {} ({} target(s))",
            summary.node_executive_path,
            summary.node_executive.targets.len()
        );
        let _ = writeln!(
            out,
            "exported: {} ({} target(s))",
            summary.fleet_executive_path,
            summary.fleet_executive.targets.len()
        );
        let _ = writeln!(
            out,
            "exported: {} ({} target(s))",
            summary.ops_health_path,
            summary.ops_health.targets.len()
        );
        let _ = writeln!(
            out,
            "exported: {} ({} target(s))",
            summary.reliability_path,
            summary.reliability.targets.len()
        );
        let _ = writeln!(
            out,
            "exported: {} ({} target(s))",
            summary.peripherals_health_path,
            summary.peripherals_health.targets.len()
        );
        let _ = writeln!(
            out,
            "exported: {} ({} target(s))",
            summary.full_node_health_path,
            summary.full_node_health.targets.len()
        );
        let _ = writeln!(
            out,
            "exported: {} ({} target(s))",
            summary.full_fleet_health_path,
            summary.full_fleet_health.targets.len()
        );
        let _ = writeln!(
            out,
            "exported: {} ({} target(s))",
            summary.vision_pacing_path,
            summary.vision_pacing.targets.len()
        );
        let _ = writeln!(
            out,
            "exported: {} ({} target(s))",
            summary.compute_efficiency_path,
            summary.compute_efficiency.targets.len()
        );
    }
    let _ = out.flush();
    Ok(if all_passed { 0 } else { 1 })
}

fn run_ui_bench_diff<W: Write>(args: &EspArgs, out: &mut W) -> Result<i32, EspError> {
    let before = args
        .before
        .as_deref()
        .ok_or_else(|| EspError::InvalidArg("esp ui-bench-diff requires --before <path>".into()))?;
    let after = args
        .after
        .as_deref()
        .ok_or_else(|| EspError::InvalidArg("esp ui-bench-diff requires --after <path>".into()))?;

    let max_latency_regression_pct = match args.max_latency_regression_pct.as_deref() {
        Some(s) => s.parse::<f64>().map_err(|_| {
            EspError::InvalidArg(format!("invalid --max-latency-regression-pct value {s:?}"))
        })?,
        None => DEFAULT_MAX_LATENCY_REGRESSION_PCT,
    };
    let max_fps_drop_pct = match args.max_fps_drop_pct.as_deref() {
        Some(s) => s
            .parse::<f64>()
            .map_err(|_| EspError::InvalidArg(format!("invalid --max-fps-drop-pct value {s:?}")))?,
        None => DEFAULT_MAX_FPS_DROP_PCT,
    };
    let cfg = UiBenchDiffConfig {
        max_latency_regression_pct,
        max_fps_drop_pct,
        ..UiBenchDiffConfig::default()
    };
    cfg.validate()?;

    let report = compare_ui_doctor_paths(Path::new(before), Path::new(after), &cfg)?;
    let markdown = render_ui_bench_diff_table(&report);

    if args.json {
        let doc = json!({
            "ok": report.passed,
            "action": "ui-bench-diff",
            "verdict": report.verdict,
            "report": report,
            "markdown": if args.markdown { Some(&markdown) } else { None },
        });
        let _ = writeln!(out, "{doc}");
    } else {
        let _ = write!(out, "{markdown}");
    }
    let _ = out.flush();
    Ok(if report.passed { 0 } else { 1 })
}

fn run_ui_soak_cmd<W: Write>(args: &EspArgs, out: &mut W) -> Result<i32, EspError> {
    if args.urls.is_empty() && !args.discover {
        return Err(EspError::InvalidArg(
            "esp ui-soak requires at least one --url <http://local-ip[:port]/> or --discover"
                .into(),
        ));
    }
    let duration_s = match args.soak_duration_s.as_deref() {
        Some(s) => s
            .parse::<f64>()
            .map_err(|_| EspError::InvalidArg(format!("invalid --duration-s value {s:?}")))?,
        None => DEFAULT_UI_SOAK_DURATION_S,
    };
    let max_det_ms = match args.max_det_ms.as_deref() {
        Some(s) => Some(
            s.parse::<f64>()
                .map_err(|_| EspError::InvalidArg(format!("invalid --max-det-ms value {s:?}")))?,
        ),
        None => None,
    };
    let max_temp_c = match args.max_temp_c.as_deref() {
        Some(s) => Some(
            s.parse::<f64>()
                .map_err(|_| EspError::InvalidArg(format!("invalid --max-temp-c value {s:?}")))?,
        ),
        None => None,
    };
    let timeout_ms = args.timeout_ms.unwrap_or(DEFAULT_UI_SOAK_TIMEOUT_MS);
    let cfg = UiSoakConfig {
        duration_s,
        interval_ms: args
            .bench_interval_ms
            .unwrap_or(DEFAULT_UI_SOAK_INTERVAL_MS),
        timeout_ms,
        max_det_ms,
        max_temp_c,
        max_mem_drop_kb: args.max_mem_drop_kb,
        max_faults: args.max_faults.unwrap_or(DEFAULT_UI_SOAK_MAX_FAULTS),
    };
    cfg.validate()?;

    let mut targets: Vec<(String, String)> = Vec::new();
    let mut seen: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for raw_url in &args.urls {
        let valid = validate_direct_device_http_url(raw_url)?;
        if seen.insert(valid.normalized_url.clone()) {
            let label = slug_for_device_url(&valid.normalized_url);
            targets.push((label, valid.normalized_url));
        }
    }
    if args.discover {
        let disc_cfg = UiNetDiscoverConfig {
            timeout: Duration::from_millis(
                timeout_ms.min(DEFAULT_HTTP_DISCOVER_TIMEOUT.as_millis() as u64),
            ),
            ..UiNetDiscoverConfig::default()
        };
        let disc = discover_ui_net_endpoints(&SystemNetInterfaceSource, &disc_cfg)?;
        for ep in disc.endpoints {
            if seen.insert(ep.url.clone()) {
                let label = slug_for_device_url(&ep.url);
                targets.push((label, ep.url));
            }
        }
    }
    if targets.is_empty() {
        return Err(EspError::InvalidArg(
            "esp ui-soak found 0 target boards (pass --url or check local endpoints)".into(),
        ));
    }

    let report = run_fleet_ui_soak(&targets, &cfg)?;
    let markdown = render_ui_soak_table(&report);

    if args.json {
        let doc = json!({
            "ok": report.passed,
            "action": "ui-soak",
            "verdict": report.verdict,
            "report": report,
            "markdown": if args.markdown { Some(&markdown) } else { None },
        });
        let _ = writeln!(out, "{doc}");
    } else {
        let _ = write!(out, "{markdown}");
    }
    let _ = out.flush();
    Ok(if report.passed { 0 } else { 1 })
}

fn run_ui_alerts_cmd<W: Write>(args: &EspArgs, out: &mut W) -> Result<i32, EspError> {
    if args.urls.is_empty() && !args.discover {
        return Err(EspError::InvalidArg(
            "esp ui-alerts requires at least one --url <http://local-ip[:port]/> or --discover"
                .into(),
        ));
    }
    let timeout_ms = args.timeout_ms.unwrap_or(DEFAULT_UI_ALERTS_TIMEOUT_MS);

    let mut targets: Vec<(String, String)> = Vec::new();
    let mut seen: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for raw_url in &args.urls {
        let valid = validate_direct_device_http_url(raw_url)?;
        if seen.insert(valid.normalized_url.clone()) {
            let label = slug_for_device_url(&valid.normalized_url);
            targets.push((label, valid.normalized_url));
        }
    }
    if args.discover {
        let disc_cfg = UiNetDiscoverConfig {
            timeout: Duration::from_millis(
                timeout_ms.min(DEFAULT_HTTP_DISCOVER_TIMEOUT.as_millis() as u64),
            ),
            ..UiNetDiscoverConfig::default()
        };
        let disc = discover_ui_net_endpoints(&SystemNetInterfaceSource, &disc_cfg)?;
        for ep in disc.endpoints {
            if seen.insert(ep.url.clone()) {
                let label = slug_for_device_url(&ep.url);
                targets.push((label, ep.url));
            }
        }
    }
    if targets.is_empty() {
        return Err(EspError::InvalidArg(
            "esp ui-alerts found 0 target boards (pass --url or check local endpoints)".into(),
        ));
    }

    let report = fetch_fleet_ui_alerts(&targets, timeout_ms)?;
    let markdown = render_ui_alerts_table(&report);

    if args.json {
        let doc = json!({
            "ok": report.passed,
            "action": "ui-alerts",
            "verdict": report.verdict,
            "report": report,
            "markdown": if args.markdown { Some(&markdown) } else { None },
        });
        let _ = writeln!(out, "{doc}");
    } else {
        let _ = write!(out, "{markdown}");
    }
    let _ = out.flush();
    Ok(if report.passed { 0 } else { 1 })
}

fn run_ui_calib_session_cmd<W: Write>(args: &EspArgs, out: &mut W) -> Result<i32, EspError> {
    let url = match args.urls.as_slice() {
        [single] => single.as_str(),
        [] => {
            return Err(EspError::InvalidArg(
                "esp ui-calib-session requires --url <http://local-ip[:port]/>".into(),
            ));
        }
        _ => {
            return Err(EspError::InvalidArg(
                "esp ui-calib-session accepts a single --url <http://local-ip[:port]/>".into(),
            ));
        }
    };
    let action = match args.calib_action.as_deref() {
        Some(raw) => UiCalibSessionAction::parse(raw)?,
        None => UiCalibSessionAction::Status,
    };
    let timeout_ms = args
        .timeout_ms
        .unwrap_or(DEFAULT_UI_CALIB_SESSION_TIMEOUT_MS);

    let report =
        fetch_or_control_calib_session(url, args.camera_id.as_deref(), action, timeout_ms)?;
    let markdown = render_ui_calib_session_markdown(&report);

    if args.json {
        let doc = json!({
            "ok": true,
            "action": "ui-calib-session",
            "report": report,
            "markdown": if args.markdown { Some(&markdown) } else { None },
        });
        let _ = writeln!(out, "{doc}");
    } else {
        let _ = write!(out, "{markdown}");
    }
    let _ = out.flush();
    Ok(0)
}

fn run_ui_power_rails_cmd<W: Write>(args: &EspArgs, out: &mut W) -> Result<i32, EspError> {
    if args.urls.is_empty() && !args.discover {
        return Err(EspError::InvalidArg(
            "esp ui-power-rails requires at least one --url <http://local-ip[:port]/> or --discover"
                .into(),
        ));
    }
    let timeout_ms = args.timeout_ms.unwrap_or(DEFAULT_UI_POWER_RAILS_TIMEOUT_MS);

    let mut targets: Vec<(String, String)> = Vec::new();
    let mut seen: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for raw_url in &args.urls {
        let valid = validate_direct_device_http_url(raw_url)?;
        if seen.insert(valid.normalized_url.clone()) {
            let label = slug_for_device_url(&valid.normalized_url);
            targets.push((label, valid.normalized_url));
        }
    }
    if args.discover {
        let disc_cfg = UiNetDiscoverConfig {
            timeout: Duration::from_millis(
                timeout_ms.min(DEFAULT_HTTP_DISCOVER_TIMEOUT.as_millis() as u64),
            ),
            ..UiNetDiscoverConfig::default()
        };
        let disc = discover_ui_net_endpoints(&SystemNetInterfaceSource, &disc_cfg)?;
        for ep in disc.endpoints {
            if seen.insert(ep.url.clone()) {
                let label = slug_for_device_url(&ep.url);
                targets.push((label, ep.url));
            }
        }
    }
    if targets.is_empty() {
        return Err(EspError::InvalidArg(
            "esp ui-power-rails found 0 target boards (pass --url or check local endpoints)".into(),
        ));
    }

    let report = fetch_fleet_ui_power_rails(&targets, timeout_ms)?;
    let markdown = render_ui_power_rails_table(&report);

    if args.json {
        let doc = json!({
            "ok": report.passed,
            "action": "ui-power-rails",
            "verdict": report.verdict,
            "report": report,
            "markdown": if args.markdown { Some(&markdown) } else { None },
        });
        let _ = writeln!(out, "{doc}");
    } else {
        let _ = write!(out, "{markdown}");
    }
    let _ = out.flush();
    Ok(if report.passed { 0 } else { 1 })
}

fn run_ui_stage_profiler_cmd<W: Write>(args: &EspArgs, out: &mut W) -> Result<i32, EspError> {
    if args.urls.is_empty() && !args.discover {
        return Err(EspError::InvalidArg(
            "esp ui-stage-profiler requires at least one --url <http://local-ip[:port]/> or --discover"
                .into(),
        ));
    }
    let timeout_ms = args
        .timeout_ms
        .unwrap_or(DEFAULT_UI_STAGE_PROFILER_TIMEOUT_MS);

    let mut targets: Vec<(String, String)> = Vec::new();
    let mut seen: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for raw_url in &args.urls {
        let valid = validate_direct_device_http_url(raw_url)?;
        if seen.insert(valid.normalized_url.clone()) {
            let label = slug_for_device_url(&valid.normalized_url);
            targets.push((label, valid.normalized_url));
        }
    }
    if args.discover {
        let disc_cfg = UiNetDiscoverConfig {
            timeout: Duration::from_millis(
                timeout_ms.min(DEFAULT_HTTP_DISCOVER_TIMEOUT.as_millis() as u64),
            ),
            ..UiNetDiscoverConfig::default()
        };
        let disc = discover_ui_net_endpoints(&SystemNetInterfaceSource, &disc_cfg)?;
        for ep in disc.endpoints {
            if seen.insert(ep.url.clone()) {
                let label = slug_for_device_url(&ep.url);
                targets.push((label, ep.url));
            }
        }
    }
    if targets.is_empty() {
        return Err(EspError::InvalidArg(
            "esp ui-stage-profiler found 0 target boards (pass --url or check local endpoints)"
                .into(),
        ));
    }

    let report = fetch_fleet_ui_stage_profiler(&targets, timeout_ms)?;
    let markdown = render_ui_stage_profiler_table(&report);

    if args.json {
        let doc = json!({
            "ok": report.passed,
            "action": "ui-stage-profiler",
            "verdict": report.verdict,
            "report": report,
            "markdown": if args.markdown { Some(&markdown) } else { None },
        });
        let _ = writeln!(out, "{doc}");
    } else {
        let _ = write!(out, "{markdown}");
    }
    let _ = out.flush();
    Ok(if report.passed { 0 } else { 1 })
}

fn run_ui_frame_pacer_cmd<W: Write>(args: &EspArgs, out: &mut W) -> Result<i32, EspError> {
    if args.urls.is_empty() && !args.discover {
        return Err(EspError::InvalidArg(
            "esp ui-frame-pacer requires at least one --url <http://local-ip[:port]/> or --discover"
                .into(),
        ));
    }
    let timeout_ms = args.timeout_ms.unwrap_or(DEFAULT_UI_FRAME_PACER_TIMEOUT_MS);

    let mut targets: Vec<(String, String)> = Vec::new();
    let mut seen: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for raw_url in &args.urls {
        let valid = validate_direct_device_http_url(raw_url)?;
        if seen.insert(valid.normalized_url.clone()) {
            let label = slug_for_device_url(&valid.normalized_url);
            targets.push((label, valid.normalized_url));
        }
    }
    if args.discover {
        let disc_cfg = UiNetDiscoverConfig {
            timeout: Duration::from_millis(
                timeout_ms.min(DEFAULT_HTTP_DISCOVER_TIMEOUT.as_millis() as u64),
            ),
            ..UiNetDiscoverConfig::default()
        };
        let disc = discover_ui_net_endpoints(&SystemNetInterfaceSource, &disc_cfg)?;
        for ep in disc.endpoints {
            if seen.insert(ep.url.clone()) {
                let label = slug_for_device_url(&ep.url);
                targets.push((label, ep.url));
            }
        }
    }
    if targets.is_empty() {
        return Err(EspError::InvalidArg(
            "esp ui-frame-pacer found 0 target boards (pass --url or check local endpoints)".into(),
        ));
    }

    let report = fetch_fleet_ui_frame_pacer(&targets, timeout_ms)?;
    let markdown = render_ui_frame_pacer_table(&report);

    if args.json {
        let doc = json!({
            "ok": report.passed,
            "action": "ui-frame-pacer",
            "verdict": report.verdict,
            "report": report,
            "markdown": if args.markdown { Some(&markdown) } else { None },
        });
        let _ = writeln!(out, "{doc}");
    } else {
        let _ = write!(out, "{markdown}");
    }
    let _ = out.flush();
    Ok(if report.passed { 0 } else { 1 })
}

fn run_ui_memory_headroom_cmd<W: Write>(args: &EspArgs, out: &mut W) -> Result<i32, EspError> {
    if args.urls.is_empty() && !args.discover {
        return Err(EspError::InvalidArg(
            "esp ui-memory-headroom requires at least one --url <http://local-ip[:port]/> or --discover"
                .into(),
        ));
    }
    let timeout_ms = args
        .timeout_ms
        .unwrap_or(DEFAULT_UI_MEMORY_HEADROOM_TIMEOUT_MS);

    let mut targets: Vec<(String, String)> = Vec::new();
    let mut seen: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for raw_url in &args.urls {
        let valid = validate_direct_device_http_url(raw_url)?;
        if seen.insert(valid.normalized_url.clone()) {
            let label = slug_for_device_url(&valid.normalized_url);
            targets.push((label, valid.normalized_url));
        }
    }
    if args.discover {
        let disc_cfg = UiNetDiscoverConfig {
            timeout: Duration::from_millis(
                timeout_ms.min(DEFAULT_HTTP_DISCOVER_TIMEOUT.as_millis() as u64),
            ),
            ..UiNetDiscoverConfig::default()
        };
        let disc = discover_ui_net_endpoints(&SystemNetInterfaceSource, &disc_cfg)?;
        for ep in disc.endpoints {
            if seen.insert(ep.url.clone()) {
                let label = slug_for_device_url(&ep.url);
                targets.push((label, ep.url));
            }
        }
    }
    if targets.is_empty() {
        return Err(EspError::InvalidArg(
            "esp ui-memory-headroom found 0 target boards (pass --url or check local endpoints)"
                .into(),
        ));
    }

    let report = fetch_fleet_ui_memory_headroom(&targets, timeout_ms)?;
    let markdown = render_ui_memory_headroom_table(&report);

    if args.json {
        let doc = json!({
            "ok": report.passed,
            "action": "ui-memory-headroom",
            "verdict": report.verdict,
            "report": report,
            "markdown": if args.markdown { Some(&markdown) } else { None },
        });
        let _ = writeln!(out, "{doc}");
    } else {
        let _ = write!(out, "{markdown}");
    }
    let _ = out.flush();
    Ok(if report.passed { 0 } else { 1 })
}

fn run_ui_exposure_cmd<W: Write>(args: &EspArgs, out: &mut W) -> Result<i32, EspError> {
    if args.urls.is_empty() && !args.discover {
        return Err(EspError::InvalidArg(
            "esp ui-exposure requires at least one --url <http://local-ip[:port]/> or --discover"
                .into(),
        ));
    }
    let timeout_ms = args.timeout_ms.unwrap_or(DEFAULT_UI_EXPOSURE_TIMEOUT_MS);

    let mut targets: Vec<(String, String)> = Vec::new();
    let mut seen: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for raw_url in &args.urls {
        let valid = validate_direct_device_http_url(raw_url)?;
        if seen.insert(valid.normalized_url.clone()) {
            let label = slug_for_device_url(&valid.normalized_url);
            targets.push((label, valid.normalized_url));
        }
    }
    if args.discover {
        let disc_cfg = UiNetDiscoverConfig {
            timeout: Duration::from_millis(
                timeout_ms.min(DEFAULT_HTTP_DISCOVER_TIMEOUT.as_millis() as u64),
            ),
            ..UiNetDiscoverConfig::default()
        };
        let disc = discover_ui_net_endpoints(&SystemNetInterfaceSource, &disc_cfg)?;
        for ep in disc.endpoints {
            if seen.insert(ep.url.clone()) {
                let label = slug_for_device_url(&ep.url);
                targets.push((label, ep.url));
            }
        }
    }
    if targets.is_empty() {
        return Err(EspError::InvalidArg(
            "esp ui-exposure found 0 target boards (pass --url or check local endpoints)".into(),
        ));
    }

    let report = fetch_fleet_ui_exposure(&targets, timeout_ms)?;
    let markdown = render_ui_exposure_table(&report);

    if args.json {
        let doc = json!({
            "ok": report.passed,
            "action": "ui-exposure",
            "verdict": report.verdict,
            "report": report,
            "markdown": if args.markdown { Some(&markdown) } else { None },
        });
        let _ = writeln!(out, "{doc}");
    } else {
        let _ = write!(out, "{markdown}");
    }
    let _ = out.flush();
    Ok(if report.passed { 0 } else { 1 })
}

fn run_ui_max_latency_sla_cmd<W: Write>(args: &EspArgs, out: &mut W) -> Result<i32, EspError> {
    if args.urls.is_empty() && !args.discover {
        return Err(EspError::InvalidArg(
            "esp ui-max-latency-sla requires at least one --url <http://local-ip[:port]/> or --discover"
                .into(),
        ));
    }
    let timeout_ms = args
        .timeout_ms
        .unwrap_or(DEFAULT_UI_MAX_LATENCY_SLA_TIMEOUT_MS);

    let mut targets: Vec<(String, String)> = Vec::new();
    let mut seen: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for raw_url in &args.urls {
        let valid = validate_direct_device_http_url(raw_url)?;
        if seen.insert(valid.normalized_url.clone()) {
            let label = slug_for_device_url(&valid.normalized_url);
            targets.push((label, valid.normalized_url));
        }
    }
    if args.discover {
        let disc_cfg = UiNetDiscoverConfig {
            timeout: Duration::from_millis(
                timeout_ms.min(DEFAULT_HTTP_DISCOVER_TIMEOUT.as_millis() as u64),
            ),
            ..UiNetDiscoverConfig::default()
        };
        let disc = discover_ui_net_endpoints(&SystemNetInterfaceSource, &disc_cfg)?;
        for ep in disc.endpoints {
            if seen.insert(ep.url.clone()) {
                let label = slug_for_device_url(&ep.url);
                targets.push((label, ep.url));
            }
        }
    }
    if targets.is_empty() {
        return Err(EspError::InvalidArg(
            "esp ui-max-latency-sla found 0 target boards (pass --url or check local endpoints)"
                .into(),
        ));
    }

    let report = fetch_fleet_ui_max_latency_sla(&targets, args.loop_max_budget_us, timeout_ms)?;
    let markdown = render_ui_max_latency_sla_table(&report);

    if args.json {
        let doc = json!({
            "ok": report.passed,
            "action": "ui-max-latency-sla",
            "verdict": report.verdict,
            "report": report,
            "markdown": if args.markdown { Some(&markdown) } else { None },
        });
        let _ = writeln!(out, "{doc}");
    } else {
        let _ = write!(out, "{markdown}");
    }
    let _ = out.flush();
    Ok(if report.passed { 0 } else { 1 })
}

fn run_ui_core_balance_cmd<W: Write>(args: &EspArgs, out: &mut W) -> Result<i32, EspError> {
    if args.urls.is_empty() && !args.discover {
        return Err(EspError::InvalidArg(
            "esp ui-core-balance requires at least one --url <http://local-ip[:port]/> or --discover"
                .into(),
        ));
    }
    let timeout_ms = args
        .timeout_ms
        .unwrap_or(DEFAULT_UI_CORE_BALANCE_TIMEOUT_MS);

    let mut targets: Vec<(String, String)> = Vec::new();
    let mut seen: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for raw_url in &args.urls {
        let valid = validate_direct_device_http_url(raw_url)?;
        if seen.insert(valid.normalized_url.clone()) {
            let label = slug_for_device_url(&valid.normalized_url);
            targets.push((label, valid.normalized_url));
        }
    }
    if args.discover {
        let disc_cfg = UiNetDiscoverConfig {
            timeout: Duration::from_millis(
                timeout_ms.min(DEFAULT_HTTP_DISCOVER_TIMEOUT.as_millis() as u64),
            ),
            ..UiNetDiscoverConfig::default()
        };
        let disc = discover_ui_net_endpoints(&SystemNetInterfaceSource, &disc_cfg)?;
        for ep in disc.endpoints {
            if seen.insert(ep.url.clone()) {
                let label = slug_for_device_url(&ep.url);
                targets.push((label, ep.url));
            }
        }
    }
    if targets.is_empty() {
        return Err(EspError::InvalidArg(
            "esp ui-core-balance found 0 target boards (pass --url or check local endpoints)"
                .into(),
        ));
    }

    let report = fetch_fleet_ui_core_balance(&targets, timeout_ms)?;
    let markdown = render_ui_core_balance_table(&report);

    if args.json {
        let doc = json!({
            "ok": report.passed,
            "action": "ui-core-balance",
            "verdict": report.verdict,
            "report": report,
            "markdown": if args.markdown { Some(&markdown) } else { None },
        });
        let _ = writeln!(out, "{doc}");
    } else {
        let _ = write!(out, "{markdown}");
    }
    let _ = out.flush();
    Ok(if report.passed { 0 } else { 1 })
}

fn run_ui_health_rollup_cmd<W: Write>(args: &EspArgs, out: &mut W) -> Result<i32, EspError> {
    if args.urls.is_empty() && !args.discover {
        return Err(EspError::InvalidArg(
            "esp ui-health-rollup requires at least one --url <http://local-ip[:port]/> or --discover"
                .into(),
        ));
    }
    let timeout_ms = args
        .timeout_ms
        .unwrap_or(DEFAULT_UI_HEALTH_ROLLUP_TIMEOUT_MS);

    let mut targets: Vec<(String, String)> = Vec::new();
    let mut seen: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for raw_url in &args.urls {
        let valid = validate_direct_device_http_url(raw_url)?;
        if seen.insert(valid.normalized_url.clone()) {
            let label = slug_for_device_url(&valid.normalized_url);
            targets.push((label, valid.normalized_url));
        }
    }
    if args.discover {
        let disc_cfg = UiNetDiscoverConfig {
            timeout: Duration::from_millis(
                timeout_ms.min(DEFAULT_HTTP_DISCOVER_TIMEOUT.as_millis() as u64),
            ),
            ..UiNetDiscoverConfig::default()
        };
        let disc = discover_ui_net_endpoints(&SystemNetInterfaceSource, &disc_cfg)?;
        for ep in disc.endpoints {
            if seen.insert(ep.url.clone()) {
                let label = slug_for_device_url(&ep.url);
                targets.push((label, ep.url));
            }
        }
    }
    if targets.is_empty() {
        return Err(EspError::InvalidArg(
            "esp ui-health-rollup found 0 target boards (pass --url or check local endpoints)"
                .into(),
        ));
    }

    let report = fetch_fleet_ui_health_rollup(&targets, Duration::from_millis(timeout_ms))?;
    let markdown = render_ui_health_rollup_table(&report);

    if args.json {
        let doc = json!({
            "ok": report.passed,
            "action": "ui-health-rollup",
            "verdict": report.verdict,
            "report": report,
            "markdown": if args.markdown { Some(&markdown) } else { None },
        });
        let _ = writeln!(out, "{doc}");
    } else {
        let _ = write!(out, "{markdown}");
    }
    let _ = out.flush();
    Ok(if report.passed { 0 } else { 1 })
}

fn run_ui_dma_contention_cmd<W: Write>(args: &EspArgs, out: &mut W) -> Result<i32, EspError> {
    if args.urls.is_empty() && !args.discover {
        return Err(EspError::InvalidArg(
            "esp ui-dma-contention requires at least one --url <http://local-ip[:port]/> or --discover"
                .into(),
        ));
    }
    let timeout_ms = args
        .timeout_ms
        .unwrap_or(DEFAULT_UI_DMA_CONTENTION_TIMEOUT_MS);

    let mut targets: Vec<(String, String)> = Vec::new();
    let mut seen: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for raw_url in &args.urls {
        let valid = validate_direct_device_http_url(raw_url)?;
        if seen.insert(valid.normalized_url.clone()) {
            let label = slug_for_device_url(&valid.normalized_url);
            targets.push((label, valid.normalized_url));
        }
    }
    if args.discover {
        let disc_cfg = UiNetDiscoverConfig {
            timeout: Duration::from_millis(
                timeout_ms.min(DEFAULT_HTTP_DISCOVER_TIMEOUT.as_millis() as u64),
            ),
            ..UiNetDiscoverConfig::default()
        };
        let disc = discover_ui_net_endpoints(&SystemNetInterfaceSource, &disc_cfg)?;
        for ep in disc.endpoints {
            if seen.insert(ep.url.clone()) {
                let label = slug_for_device_url(&ep.url);
                targets.push((label, ep.url));
            }
        }
    }
    if targets.is_empty() {
        return Err(EspError::InvalidArg(
            "esp ui-dma-contention found 0 target boards (pass --url or check local endpoints)"
                .into(),
        ));
    }

    let report = fetch_fleet_ui_dma_contention(&targets, Duration::from_millis(timeout_ms))?;
    let markdown = render_ui_dma_contention_table(&report);

    if args.json {
        let doc = json!({
            "ok": report.passed,
            "action": "ui-dma-contention",
            "verdict": report.verdict,
            "report": report,
            "markdown": if args.markdown { Some(&markdown) } else { None },
        });
        let _ = writeln!(out, "{doc}");
    } else {
        let _ = write!(out, "{markdown}");
    }
    let _ = out.flush();
    Ok(if report.passed { 0 } else { 1 })
}

fn run_ui_work_scheduler_cmd<W: Write>(args: &EspArgs, out: &mut W) -> Result<i32, EspError> {
    if args.urls.is_empty() && !args.discover {
        return Err(EspError::InvalidArg(
            "esp ui-work-scheduler requires at least one --url <http://local-ip[:port]/> or --discover"
                .into(),
        ));
    }
    let timeout_ms = args
        .timeout_ms
        .unwrap_or(DEFAULT_UI_WORK_SCHEDULER_TIMEOUT_MS);

    let mut targets: Vec<(String, String)> = Vec::new();
    let mut seen: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for raw_url in &args.urls {
        let valid = validate_direct_device_http_url(raw_url)?;
        if seen.insert(valid.normalized_url.clone()) {
            let label = slug_for_device_url(&valid.normalized_url);
            targets.push((label, valid.normalized_url));
        }
    }
    if args.discover {
        let disc_cfg = UiNetDiscoverConfig {
            timeout: Duration::from_millis(
                timeout_ms.min(DEFAULT_HTTP_DISCOVER_TIMEOUT.as_millis() as u64),
            ),
            ..UiNetDiscoverConfig::default()
        };
        let disc = discover_ui_net_endpoints(&SystemNetInterfaceSource, &disc_cfg)?;
        for ep in disc.endpoints {
            if seen.insert(ep.url.clone()) {
                let label = slug_for_device_url(&ep.url);
                targets.push((label, ep.url));
            }
        }
    }
    if targets.is_empty() {
        return Err(EspError::InvalidArg(
            "esp ui-work-scheduler found 0 target boards (pass --url or check local endpoints)"
                .into(),
        ));
    }

    let report = fetch_fleet_ui_work_scheduler(&targets, Duration::from_millis(timeout_ms))?;
    let markdown = render_ui_work_scheduler_table(&report);

    if args.json {
        let doc = json!({
            "ok": report.passed,
            "action": "ui-work-scheduler",
            "verdict": report.verdict,
            "report": report,
            "markdown": if args.markdown { Some(&markdown) } else { None },
        });
        let _ = writeln!(out, "{doc}");
    } else {
        let _ = write!(out, "{markdown}");
    }
    let _ = out.flush();
    Ok(if report.passed { 0 } else { 1 })
}

fn run_ui_fleet_beacons_cmd<W: Write>(args: &EspArgs, out: &mut W) -> Result<i32, EspError> {
    if args.urls.is_empty() && !args.discover {
        return Err(EspError::InvalidArg(
            "esp ui-fleet-beacons requires at least one --url <http://local-ip[:port]/> or --discover"
                .into(),
        ));
    }
    let timeout_ms = args
        .timeout_ms
        .unwrap_or(DEFAULT_UI_FLEET_BEACONS_TIMEOUT_MS);

    let mut targets: Vec<(String, String)> = Vec::new();
    let mut seen: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for raw_url in &args.urls {
        let valid = validate_direct_device_http_url(raw_url)?;
        if seen.insert(valid.normalized_url.clone()) {
            let label = slug_for_device_url(&valid.normalized_url);
            targets.push((label, valid.normalized_url));
        }
    }
    if args.discover {
        let disc_cfg = UiNetDiscoverConfig {
            timeout: Duration::from_millis(
                timeout_ms.min(DEFAULT_HTTP_DISCOVER_TIMEOUT.as_millis() as u64),
            ),
            ..UiNetDiscoverConfig::default()
        };
        let disc = discover_ui_net_endpoints(&SystemNetInterfaceSource, &disc_cfg)?;
        for ep in disc.endpoints {
            if seen.insert(ep.url.clone()) {
                let label = slug_for_device_url(&ep.url);
                targets.push((label, ep.url));
            }
        }
    }
    if targets.is_empty() {
        return Err(EspError::InvalidArg(
            "esp ui-fleet-beacons found 0 target boards (pass --url or check local endpoints)"
                .into(),
        ));
    }

    let report = fetch_fleet_ui_fleet_beacons(&targets, Duration::from_millis(timeout_ms))?;
    let markdown = render_ui_fleet_beacons_table(&report);

    if args.json {
        let doc = json!({
            "ok": report.passed,
            "action": "ui-fleet-beacons",
            "verdict": report.verdict,
            "report": report,
            "markdown": if args.markdown { Some(&markdown) } else { None },
        });
        let _ = writeln!(out, "{doc}");
    } else {
        let _ = write!(out, "{markdown}");
    }
    let _ = out.flush();
    Ok(if report.passed { 0 } else { 1 })
}

fn run_ui_vision_compliance_cmd<W: Write>(args: &EspArgs, out: &mut W) -> Result<i32, EspError> {
    if args.urls.is_empty() && !args.discover {
        return Err(EspError::InvalidArg(
            "esp ui-vision-compliance requires at least one --url <http://local-ip[:port]/> or --discover"
                .into(),
        ));
    }
    let timeout_ms = args
        .timeout_ms
        .unwrap_or(DEFAULT_UI_VISION_COMPLIANCE_TIMEOUT_MS);

    let mut targets: Vec<(String, String)> = Vec::new();
    let mut seen: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for raw_url in &args.urls {
        let valid = validate_direct_device_http_url(raw_url)?;
        if seen.insert(valid.normalized_url.clone()) {
            let label = slug_for_device_url(&valid.normalized_url);
            targets.push((label, valid.normalized_url));
        }
    }
    if args.discover {
        let disc_cfg = UiNetDiscoverConfig {
            timeout: Duration::from_millis(
                timeout_ms.min(DEFAULT_HTTP_DISCOVER_TIMEOUT.as_millis() as u64),
            ),
            ..UiNetDiscoverConfig::default()
        };
        let disc = discover_ui_net_endpoints(&SystemNetInterfaceSource, &disc_cfg)?;
        for ep in disc.endpoints {
            if seen.insert(ep.url.clone()) {
                let label = slug_for_device_url(&ep.url);
                targets.push((label, ep.url));
            }
        }
    }
    if targets.is_empty() {
        return Err(EspError::InvalidArg(
            "esp ui-vision-compliance found 0 target boards (pass --url or check local endpoints)"
                .into(),
        ));
    }

    let report = fetch_fleet_ui_vision_compliance(&targets, Duration::from_millis(timeout_ms))?;
    let markdown = render_ui_vision_compliance_table(&report);

    if args.json {
        let doc = json!({
            "ok": report.passed,
            "action": "ui-vision-compliance",
            "verdict": report.verdict,
            "report": report,
            "markdown": if args.markdown { Some(&markdown) } else { None },
        });
        let _ = writeln!(out, "{doc}");
    } else {
        let _ = write!(out, "{markdown}");
    }
    let _ = out.flush();
    Ok(if report.passed { 0 } else { 1 })
}

fn run_ui_vision_budget_cmd<W: Write>(args: &EspArgs, out: &mut W) -> Result<i32, EspError> {
    if args.urls.is_empty() && !args.discover {
        return Err(EspError::InvalidArg(
            "esp ui-vision-budget requires at least one --url <http://local-ip[:port]/> or --discover"
                .into(),
        ));
    }
    let timeout_ms = args
        .timeout_ms
        .unwrap_or(DEFAULT_UI_VISION_BUDGET_TIMEOUT_MS);

    let mut targets: Vec<(String, String)> = Vec::new();
    let mut seen: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for raw_url in &args.urls {
        let valid = validate_direct_device_http_url(raw_url)?;
        if seen.insert(valid.normalized_url.clone()) {
            let label = slug_for_device_url(&valid.normalized_url);
            targets.push((label, valid.normalized_url));
        }
    }
    if args.discover {
        let disc_cfg = UiNetDiscoverConfig {
            timeout: Duration::from_millis(
                timeout_ms.min(DEFAULT_HTTP_DISCOVER_TIMEOUT.as_millis() as u64),
            ),
            ..UiNetDiscoverConfig::default()
        };
        let disc = discover_ui_net_endpoints(&SystemNetInterfaceSource, &disc_cfg)?;
        for ep in disc.endpoints {
            if seen.insert(ep.url.clone()) {
                let label = slug_for_device_url(&ep.url);
                targets.push((label, ep.url));
            }
        }
    }
    if targets.is_empty() {
        return Err(EspError::InvalidArg(
            "esp ui-vision-budget found 0 target boards (pass --url or check local endpoints)"
                .into(),
        ));
    }

    let report = fetch_fleet_ui_vision_budget(&targets, Duration::from_millis(timeout_ms))?;
    let markdown = render_ui_vision_budget_table(&report);

    if args.json {
        let doc = json!({
            "ok": report.passed,
            "action": "ui-vision-budget",
            "verdict": report.verdict,
            "report": report,
            "markdown": if args.markdown { Some(&markdown) } else { None },
        });
        let _ = writeln!(out, "{doc}");
    } else {
        let _ = write!(out, "{markdown}");
    }
    let _ = out.flush();
    Ok(if report.passed { 0 } else { 1 })
}

fn run_ui_camera_integrity_cmd<W: Write>(args: &EspArgs, out: &mut W) -> Result<i32, EspError> {
    if args.urls.is_empty() && !args.discover {
        return Err(EspError::InvalidArg(
            "esp ui-camera-integrity requires at least one --url <http://local-ip[:port]/> or --discover"
                .into(),
        ));
    }
    let timeout_ms = args
        .timeout_ms
        .unwrap_or(DEFAULT_UI_CAMERA_INTEGRITY_TIMEOUT_MS);

    let mut targets: Vec<(String, String)> = Vec::new();
    let mut seen: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for raw_url in &args.urls {
        let valid = validate_direct_device_http_url(raw_url)?;
        if seen.insert(valid.normalized_url.clone()) {
            let label = slug_for_device_url(&valid.normalized_url);
            targets.push((label, valid.normalized_url));
        }
    }
    if args.discover {
        let disc_cfg = UiNetDiscoverConfig {
            timeout: Duration::from_millis(
                timeout_ms.min(DEFAULT_HTTP_DISCOVER_TIMEOUT.as_millis() as u64),
            ),
            ..UiNetDiscoverConfig::default()
        };
        let disc = discover_ui_net_endpoints(&SystemNetInterfaceSource, &disc_cfg)?;
        for ep in disc.endpoints {
            if seen.insert(ep.url.clone()) {
                let label = slug_for_device_url(&ep.url);
                targets.push((label, ep.url));
            }
        }
    }
    if targets.is_empty() {
        return Err(EspError::InvalidArg(
            "esp ui-camera-integrity found 0 target boards (pass --url or check local endpoints)"
                .into(),
        ));
    }

    let report = fetch_fleet_ui_camera_integrity(&targets, Duration::from_millis(timeout_ms))?;
    let markdown = render_ui_camera_integrity_table(&report);

    if args.json {
        let doc = json!({
            "ok": report.passed,
            "action": "ui-camera-integrity",
            "verdict": report.verdict,
            "report": report,
            "markdown": if args.markdown { Some(&markdown) } else { None },
        });
        let _ = writeln!(out, "{doc}");
    } else {
        let _ = write!(out, "{markdown}");
    }
    let _ = out.flush();
    Ok(if report.passed { 0 } else { 1 })
}

fn run_ui_relay_link_cmd<W: Write>(args: &EspArgs, out: &mut W) -> Result<i32, EspError> {
    if args.urls.is_empty() && !args.discover {
        return Err(EspError::InvalidArg(
            "esp ui-relay-link requires at least one --url <http://local-ip[:port]/> or --discover"
                .into(),
        ));
    }
    let timeout_ms = args.timeout_ms.unwrap_or(DEFAULT_UI_RELAY_LINK_TIMEOUT_MS);

    let mut targets: Vec<(String, String)> = Vec::new();
    let mut seen: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for raw_url in &args.urls {
        let valid = validate_direct_device_http_url(raw_url)?;
        if seen.insert(valid.normalized_url.clone()) {
            let label = slug_for_device_url(&valid.normalized_url);
            targets.push((label, valid.normalized_url));
        }
    }
    if args.discover {
        let disc_cfg = UiNetDiscoverConfig {
            timeout: Duration::from_millis(
                timeout_ms.min(DEFAULT_HTTP_DISCOVER_TIMEOUT.as_millis() as u64),
            ),
            ..UiNetDiscoverConfig::default()
        };
        let disc = discover_ui_net_endpoints(&SystemNetInterfaceSource, &disc_cfg)?;
        for ep in disc.endpoints {
            if seen.insert(ep.url.clone()) {
                let label = slug_for_device_url(&ep.url);
                targets.push((label, ep.url));
            }
        }
    }
    if targets.is_empty() {
        return Err(EspError::InvalidArg(
            "esp ui-relay-link found 0 target boards (pass --url or check local endpoints)".into(),
        ));
    }

    let report = fetch_fleet_ui_relay_link(&targets, Duration::from_millis(timeout_ms))?;
    let markdown = render_ui_relay_link_table(&report);

    if args.json {
        let doc = json!({
            "ok": report.passed,
            "action": "ui-relay-link",
            "verdict": report.verdict,
            "report": report,
            "markdown": if args.markdown { Some(&markdown) } else { None },
        });
        let _ = writeln!(out, "{doc}");
    } else {
        let _ = write!(out, "{markdown}");
    }
    let _ = out.flush();
    Ok(if report.passed { 0 } else { 1 })
}

fn run_ui_display_health_cmd<W: Write>(args: &EspArgs, out: &mut W) -> Result<i32, EspError> {
    if args.urls.is_empty() && !args.discover {
        return Err(EspError::InvalidArg(
            "esp ui-display-health requires at least one --url <http://local-ip[:port]/> or --discover"
                .into(),
        ));
    }
    let timeout_ms = args
        .timeout_ms
        .unwrap_or(DEFAULT_UI_DISPLAY_HEALTH_TIMEOUT_MS);

    let mut targets: Vec<(String, String)> = Vec::new();
    let mut seen: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for raw_url in &args.urls {
        let valid = validate_direct_device_http_url(raw_url)?;
        if seen.insert(valid.normalized_url.clone()) {
            let label = slug_for_device_url(&valid.normalized_url);
            targets.push((label, valid.normalized_url));
        }
    }
    if args.discover {
        let disc_cfg = UiNetDiscoverConfig {
            timeout: Duration::from_millis(
                timeout_ms.min(DEFAULT_HTTP_DISCOVER_TIMEOUT.as_millis() as u64),
            ),
            ..UiNetDiscoverConfig::default()
        };
        let disc = discover_ui_net_endpoints(&SystemNetInterfaceSource, &disc_cfg)?;
        for ep in disc.endpoints {
            if seen.insert(ep.url.clone()) {
                let label = slug_for_device_url(&ep.url);
                targets.push((label, ep.url));
            }
        }
    }
    if targets.is_empty() {
        return Err(EspError::InvalidArg(
            "esp ui-display-health found 0 target boards (pass --url or check local endpoints)"
                .into(),
        ));
    }

    let report = fetch_fleet_ui_display_health(&targets, Duration::from_millis(timeout_ms))?;
    let markdown = render_ui_display_health_markdown(&report);

    if args.json {
        let doc = json!({
            "ok": report.ok,
            "action": "ui-display-health",
            "verdict": report.worst_verdict,
            "report": report,
            "markdown": if args.markdown { Some(&markdown) } else { None },
        });
        let _ = writeln!(out, "{doc}");
    } else {
        let _ = write!(out, "{markdown}");
    }
    let _ = out.flush();
    Ok(if report.ok { 0 } else { 1 })
}

fn run_ui_media_receipt_cmd<W: Write>(args: &EspArgs, out: &mut W) -> Result<i32, EspError> {
    if args.urls.is_empty() && !args.discover {
        return Err(EspError::InvalidArg(
            "esp ui-media-receipt requires at least one --url <http://local-ip[:port]/> or --discover"
                .into(),
        ));
    }
    let timeout_ms = args
        .timeout_ms
        .unwrap_or(DEFAULT_UI_MEDIA_RECEIPT_TIMEOUT_MS);

    let mut targets: Vec<(String, String)> = Vec::new();
    let mut seen: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for raw_url in &args.urls {
        let valid = validate_direct_device_http_url(raw_url)?;
        if seen.insert(valid.normalized_url.clone()) {
            let label = slug_for_device_url(&valid.normalized_url);
            targets.push((label, valid.normalized_url));
        }
    }
    if args.discover {
        let disc_cfg = UiNetDiscoverConfig {
            timeout: Duration::from_millis(
                timeout_ms.min(DEFAULT_HTTP_DISCOVER_TIMEOUT.as_millis() as u64),
            ),
            ..UiNetDiscoverConfig::default()
        };
        let disc = discover_ui_net_endpoints(&SystemNetInterfaceSource, &disc_cfg)?;
        for ep in disc.endpoints {
            if seen.insert(ep.url.clone()) {
                let label = slug_for_device_url(&ep.url);
                targets.push((label, ep.url));
            }
        }
    }
    if targets.is_empty() {
        return Err(EspError::InvalidArg(
            "esp ui-media-receipt found 0 target boards (pass --url or check local endpoints)"
                .into(),
        ));
    }

    let report = fetch_fleet_ui_media_receipt(&targets, Duration::from_millis(timeout_ms))?;
    let markdown = render_ui_media_receipt_markdown(&report);

    if args.json {
        let doc = json!({
            "ok": report.ok,
            "action": "ui-media-receipt",
            "verdict": report.worst_overall,
            "report": report,
            "markdown": if args.markdown { Some(&markdown) } else { None },
        });
        let _ = writeln!(out, "{doc}");
    } else {
        let _ = write!(out, "{markdown}");
    }
    let _ = out.flush();
    Ok(if report.ok { 0 } else { 1 })
}

fn run_ui_node_executive_cmd<W: Write>(args: &EspArgs, out: &mut W) -> Result<i32, EspError> {
    if args.urls.is_empty() && !args.discover {
        return Err(EspError::InvalidArg(
            "esp ui-node-executive requires at least one --url <http://local-ip[:port]/> or --discover"
                .into(),
        ));
    }
    let timeout_ms = args
        .timeout_ms
        .unwrap_or(DEFAULT_UI_NODE_EXECUTIVE_TIMEOUT_MS);

    let mut targets: Vec<(String, String)> = Vec::new();
    let mut seen: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for raw_url in &args.urls {
        let valid = validate_direct_device_http_url(raw_url)?;
        if seen.insert(valid.normalized_url.clone()) {
            let label = slug_for_device_url(&valid.normalized_url);
            targets.push((label, valid.normalized_url));
        }
    }
    if args.discover {
        let disc_cfg = UiNetDiscoverConfig {
            timeout: Duration::from_millis(
                timeout_ms.min(DEFAULT_HTTP_DISCOVER_TIMEOUT.as_millis() as u64),
            ),
            ..UiNetDiscoverConfig::default()
        };
        let disc = discover_ui_net_endpoints(&SystemNetInterfaceSource, &disc_cfg)?;
        for ep in disc.endpoints {
            if seen.insert(ep.url.clone()) {
                let label = slug_for_device_url(&ep.url);
                targets.push((label, ep.url));
            }
        }
    }
    if targets.is_empty() {
        return Err(EspError::InvalidArg(
            "esp ui-node-executive found 0 target boards (pass --url or check local endpoints)"
                .into(),
        ));
    }

    let report = fetch_fleet_ui_node_executive(&targets, Duration::from_millis(timeout_ms))?;
    let markdown = render_ui_node_executive_markdown(&report);

    if args.json {
        let doc = json!({
            "ok": report.ok,
            "action": "ui-node-executive",
            "verdict": report.worst_overall,
            "report": report,
            "markdown": if args.markdown { Some(&markdown) } else { None },
        });
        let _ = writeln!(out, "{doc}");
    } else {
        let _ = write!(out, "{markdown}");
    }
    let _ = out.flush();
    Ok(if report.ok { 0 } else { 1 })
}

fn run_ui_fleet_executive_cmd<W: Write>(args: &EspArgs, out: &mut W) -> Result<i32, EspError> {
    if args.urls.is_empty() && !args.discover {
        return Err(EspError::InvalidArg(
            "esp ui-fleet-executive requires at least one --url <http://local-ip[:port]/> or --discover"
                .into(),
        ));
    }
    let timeout_ms = args
        .timeout_ms
        .unwrap_or(DEFAULT_UI_FLEET_EXECUTIVE_TIMEOUT_MS);

    let mut targets: Vec<(String, String)> = Vec::new();
    let mut seen: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for raw_url in &args.urls {
        let valid = validate_direct_device_http_url(raw_url)?;
        if seen.insert(valid.normalized_url.clone()) {
            let label = slug_for_device_url(&valid.normalized_url);
            targets.push((label, valid.normalized_url));
        }
    }
    if args.discover {
        let disc_cfg = UiNetDiscoverConfig {
            timeout: Duration::from_millis(
                timeout_ms.min(DEFAULT_HTTP_DISCOVER_TIMEOUT.as_millis() as u64),
            ),
            ..UiNetDiscoverConfig::default()
        };
        let disc = discover_ui_net_endpoints(&SystemNetInterfaceSource, &disc_cfg)?;
        for ep in disc.endpoints {
            if seen.insert(ep.url.clone()) {
                let label = slug_for_device_url(&ep.url);
                targets.push((label, ep.url));
            }
        }
    }
    if targets.is_empty() {
        return Err(EspError::InvalidArg(
            "esp ui-fleet-executive found 0 target boards (pass --url or check local endpoints)"
                .into(),
        ));
    }

    let report = fetch_fleet_ui_fleet_executive(&targets, Duration::from_millis(timeout_ms))?;
    let markdown = render_ui_fleet_executive_markdown(&report);

    if args.json {
        let doc = json!({
            "ok": report.ok,
            "action": "ui-fleet-executive",
            "verdict": report.worst_verdict,
            "report": report,
            "markdown": if args.markdown { Some(&markdown) } else { None },
        });
        let _ = writeln!(out, "{doc}");
    } else {
        let _ = write!(out, "{markdown}");
    }
    let _ = out.flush();
    Ok(if report.ok { 0 } else { 1 })
}

fn run_ui_ops_health_cmd<W: Write>(args: &EspArgs, out: &mut W) -> Result<i32, EspError> {
    if args.urls.is_empty() && !args.discover {
        return Err(EspError::InvalidArg(
            "esp ui-ops-health requires at least one --url <http://local-ip[:port]/> or --discover"
                .into(),
        ));
    }
    let timeout_ms = args.timeout_ms.unwrap_or(DEFAULT_UI_OPS_HEALTH_TIMEOUT_MS);

    let mut targets: Vec<(String, String)> = Vec::new();
    let mut seen: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for raw_url in &args.urls {
        let valid = validate_direct_device_http_url(raw_url)?;
        if seen.insert(valid.normalized_url.clone()) {
            let label = slug_for_device_url(&valid.normalized_url);
            targets.push((label, valid.normalized_url));
        }
    }
    if args.discover {
        let disc_cfg = UiNetDiscoverConfig {
            timeout: Duration::from_millis(
                timeout_ms.min(DEFAULT_HTTP_DISCOVER_TIMEOUT.as_millis() as u64),
            ),
            ..UiNetDiscoverConfig::default()
        };
        let disc = discover_ui_net_endpoints(&SystemNetInterfaceSource, &disc_cfg)?;
        for ep in disc.endpoints {
            if seen.insert(ep.url.clone()) {
                let label = slug_for_device_url(&ep.url);
                targets.push((label, ep.url));
            }
        }
    }
    if targets.is_empty() {
        return Err(EspError::InvalidArg(
            "esp ui-ops-health found 0 target boards (pass --url or check local endpoints)".into(),
        ));
    }

    let report = fetch_fleet_ui_ops_health(&targets, Duration::from_millis(timeout_ms))?;
    let markdown = render_ui_ops_health_markdown(&report);

    if args.json {
        let doc = json!({
            "ok": report.ok,
            "action": "ui-ops-health",
            "verdict": report.worst_overall,
            "report": report,
            "markdown": if args.markdown { Some(&markdown) } else { None },
        });
        let _ = writeln!(out, "{doc}");
    } else {
        let _ = write!(out, "{markdown}");
    }
    let _ = out.flush();
    Ok(if report.ok { 0 } else { 1 })
}

fn run_ui_reliability_cmd<W: Write>(args: &EspArgs, out: &mut W) -> Result<i32, EspError> {
    if args.urls.is_empty() && !args.discover {
        return Err(EspError::InvalidArg(
            "esp ui-reliability requires at least one --url <http://local-ip[:port]/> or --discover"
                .into(),
        ));
    }
    let timeout_ms = args.timeout_ms.unwrap_or(DEFAULT_UI_RELIABILITY_TIMEOUT_MS);

    let mut targets: Vec<(String, String)> = Vec::new();
    let mut seen: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for raw_url in &args.urls {
        let valid = validate_direct_device_http_url(raw_url)?;
        if seen.insert(valid.normalized_url.clone()) {
            let label = slug_for_device_url(&valid.normalized_url);
            targets.push((label, valid.normalized_url));
        }
    }
    if args.discover {
        let disc_cfg = UiNetDiscoverConfig {
            timeout: Duration::from_millis(
                timeout_ms.min(DEFAULT_HTTP_DISCOVER_TIMEOUT.as_millis() as u64),
            ),
            ..UiNetDiscoverConfig::default()
        };
        let disc = discover_ui_net_endpoints(&SystemNetInterfaceSource, &disc_cfg)?;
        for ep in disc.endpoints {
            if seen.insert(ep.url.clone()) {
                let label = slug_for_device_url(&ep.url);
                targets.push((label, ep.url));
            }
        }
    }
    if targets.is_empty() {
        return Err(EspError::InvalidArg(
            "esp ui-reliability found 0 target boards (pass --url or check local endpoints)".into(),
        ));
    }

    let report = fetch_fleet_ui_reliability(&targets, Duration::from_millis(timeout_ms))?;
    let markdown = render_ui_reliability_markdown(&report);

    if args.json {
        let doc = json!({
            "ok": report.ok,
            "action": "ui-reliability",
            "verdict": report.worst_overall,
            "report": report,
            "markdown": if args.markdown { Some(&markdown) } else { None },
        });
        let _ = writeln!(out, "{doc}");
    } else {
        let _ = write!(out, "{markdown}");
    }
    let _ = out.flush();
    Ok(if report.ok { 0 } else { 1 })
}

fn run_ui_peripherals_health_cmd<W: Write>(args: &EspArgs, out: &mut W) -> Result<i32, EspError> {
    if args.urls.is_empty() && !args.discover {
        return Err(EspError::InvalidArg(
            "esp ui-peripherals-health requires at least one --url <http://local-ip[:port]/> or --discover"
                .into(),
        ));
    }
    let timeout_ms = args
        .timeout_ms
        .unwrap_or(DEFAULT_UI_PERIPHERALS_HEALTH_TIMEOUT_MS);

    let mut targets: Vec<(String, String)> = Vec::new();
    let mut seen: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for raw_url in &args.urls {
        let valid = validate_direct_device_http_url(raw_url)?;
        if seen.insert(valid.normalized_url.clone()) {
            let label = slug_for_device_url(&valid.normalized_url);
            targets.push((label, valid.normalized_url));
        }
    }
    if args.discover {
        let disc_cfg = UiNetDiscoverConfig {
            timeout: Duration::from_millis(
                timeout_ms.min(DEFAULT_HTTP_DISCOVER_TIMEOUT.as_millis() as u64),
            ),
            ..UiNetDiscoverConfig::default()
        };
        let disc = discover_ui_net_endpoints(&SystemNetInterfaceSource, &disc_cfg)?;
        for ep in disc.endpoints {
            if seen.insert(ep.url.clone()) {
                let label = slug_for_device_url(&ep.url);
                targets.push((label, ep.url));
            }
        }
    }
    if targets.is_empty() {
        return Err(EspError::InvalidArg(
            "esp ui-peripherals-health found 0 target boards (pass --url or check local endpoints)"
                .into(),
        ));
    }

    let report = fetch_fleet_ui_peripherals_health(&targets, Duration::from_millis(timeout_ms))?;
    let markdown = render_ui_peripherals_health_markdown(&report);

    if args.json {
        let doc = json!({
            "ok": report.ok,
            "action": "ui-peripherals-health",
            "verdict": report.worst_overall,
            "report": report,
            "markdown": if args.markdown { Some(&markdown) } else { None },
        });
        let _ = writeln!(out, "{doc}");
    } else {
        let _ = write!(out, "{markdown}");
    }
    let _ = out.flush();
    Ok(if report.ok { 0 } else { 1 })
}

fn run_ui_full_node_health_cmd<W: Write>(args: &EspArgs, out: &mut W) -> Result<i32, EspError> {
    if args.urls.is_empty() && !args.discover {
        return Err(EspError::InvalidArg(
            "esp ui-full-node-health requires at least one --url <http://local-ip[:port]/> or --discover"
                .into(),
        ));
    }
    let timeout_ms = args
        .timeout_ms
        .unwrap_or(DEFAULT_UI_FULL_NODE_HEALTH_TIMEOUT_MS);

    let mut targets: Vec<(String, String)> = Vec::new();
    let mut seen: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for raw_url in &args.urls {
        let valid = validate_direct_device_http_url(raw_url)?;
        if seen.insert(valid.normalized_url.clone()) {
            let label = slug_for_device_url(&valid.normalized_url);
            targets.push((label, valid.normalized_url));
        }
    }
    if args.discover {
        let disc_cfg = UiNetDiscoverConfig {
            timeout: Duration::from_millis(
                timeout_ms.min(DEFAULT_HTTP_DISCOVER_TIMEOUT.as_millis() as u64),
            ),
            ..UiNetDiscoverConfig::default()
        };
        let disc = discover_ui_net_endpoints(&SystemNetInterfaceSource, &disc_cfg)?;
        for ep in disc.endpoints {
            if seen.insert(ep.url.clone()) {
                let label = slug_for_device_url(&ep.url);
                targets.push((label, ep.url));
            }
        }
    }
    if targets.is_empty() {
        return Err(EspError::InvalidArg(
            "esp ui-full-node-health found 0 target boards (pass --url or check local endpoints)"
                .into(),
        ));
    }

    let report = fetch_fleet_ui_full_node_health(&targets, Duration::from_millis(timeout_ms))?;
    let markdown = render_ui_full_node_health_markdown(&report);

    if args.json {
        let doc = json!({
            "ok": report.ok,
            "action": "ui-full-node-health",
            "verdict": report.worst_overall,
            "report": report,
            "markdown": if args.markdown { Some(&markdown) } else { None },
        });
        let _ = writeln!(out, "{doc}");
    } else {
        let _ = write!(out, "{markdown}");
    }
    let _ = out.flush();
    Ok(if report.ok { 0 } else { 1 })
}

fn run_ui_full_fleet_health_cmd<W: Write>(args: &EspArgs, out: &mut W) -> Result<i32, EspError> {
    if args.urls.is_empty() && !args.discover {
        return Err(EspError::InvalidArg(
            "esp ui-full-fleet-health requires at least one --url <http://local-ip[:port]/> or --discover"
                .into(),
        ));
    }
    let timeout_ms = args
        .timeout_ms
        .unwrap_or(DEFAULT_UI_FULL_FLEET_HEALTH_TIMEOUT_MS);

    let mut targets: Vec<(String, String)> = Vec::new();
    let mut seen: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for raw_url in &args.urls {
        let valid = validate_direct_device_http_url(raw_url)?;
        if seen.insert(valid.normalized_url.clone()) {
            let label = slug_for_device_url(&valid.normalized_url);
            targets.push((label, valid.normalized_url));
        }
    }
    if args.discover {
        let disc_cfg = UiNetDiscoverConfig {
            timeout: Duration::from_millis(
                timeout_ms.min(DEFAULT_HTTP_DISCOVER_TIMEOUT.as_millis() as u64),
            ),
            ..UiNetDiscoverConfig::default()
        };
        let disc = discover_ui_net_endpoints(&SystemNetInterfaceSource, &disc_cfg)?;
        for ep in disc.endpoints {
            if seen.insert(ep.url.clone()) {
                let label = slug_for_device_url(&ep.url);
                targets.push((label, ep.url));
            }
        }
    }
    if targets.is_empty() {
        return Err(EspError::InvalidArg(
            "esp ui-full-fleet-health found 0 target boards (pass --url or check local endpoints)"
                .into(),
        ));
    }

    let report = fetch_fleet_ui_full_fleet_health(&targets, Duration::from_millis(timeout_ms))?;
    let markdown = render_ui_full_fleet_health_markdown(&report);

    if args.json {
        let doc = json!({
            "ok": report.ok,
            "action": "ui-full-fleet-health",
            "verdict": report.worst_overall,
            "report": report,
            "markdown": if args.markdown { Some(&markdown) } else { None },
        });
        let _ = writeln!(out, "{doc}");
    } else {
        let _ = write!(out, "{markdown}");
    }
    let _ = out.flush();
    Ok(if report.ok { 0 } else { 1 })
}

fn run_ui_vision_pacing_cmd<W: Write>(args: &EspArgs, out: &mut W) -> Result<i32, EspError> {
    if args.urls.is_empty() && !args.discover {
        return Err(EspError::InvalidArg(
            "esp ui-vision-pacing requires at least one --url <http://local-ip[:port]/> or --discover"
                .into(),
        ));
    }
    let timeout_ms = args
        .timeout_ms
        .unwrap_or(DEFAULT_UI_VISION_PACING_TIMEOUT_MS);

    let mut targets: Vec<(String, String)> = Vec::new();
    let mut seen: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for raw_url in &args.urls {
        let valid = validate_direct_device_http_url(raw_url)?;
        if seen.insert(valid.normalized_url.clone()) {
            let label = slug_for_device_url(&valid.normalized_url);
            targets.push((label, valid.normalized_url));
        }
    }
    if args.discover {
        let disc_cfg = UiNetDiscoverConfig {
            timeout: Duration::from_millis(
                timeout_ms.min(DEFAULT_HTTP_DISCOVER_TIMEOUT.as_millis() as u64),
            ),
            ..UiNetDiscoverConfig::default()
        };
        let disc = discover_ui_net_endpoints(&SystemNetInterfaceSource, &disc_cfg)?;
        for ep in disc.endpoints {
            if seen.insert(ep.url.clone()) {
                let label = slug_for_device_url(&ep.url);
                targets.push((label, ep.url));
            }
        }
    }
    if targets.is_empty() {
        return Err(EspError::InvalidArg(
            "esp ui-vision-pacing found 0 target boards (pass --url or check local endpoints)"
                .into(),
        ));
    }

    let report = fetch_fleet_ui_vision_pacing(&targets, Duration::from_millis(timeout_ms))?;
    let markdown = render_ui_vision_pacing_markdown(&report);

    if args.json {
        let doc = json!({
            "ok": report.ok,
            "action": "ui-vision-pacing",
            "verdict": report.worst_overall,
            "report": report,
            "markdown": if args.markdown { Some(&markdown) } else { None },
        });
        let _ = writeln!(out, "{doc}");
    } else {
        let _ = write!(out, "{markdown}");
    }
    let _ = out.flush();
    Ok(if report.ok { 0 } else { 1 })
}

fn run_ui_compute_efficiency_cmd<W: Write>(args: &EspArgs, out: &mut W) -> Result<i32, EspError> {
    if args.urls.is_empty() && !args.discover {
        return Err(EspError::InvalidArg(
            "esp ui-compute-efficiency requires at least one --url <http://local-ip[:port]/> or --discover"
                .into(),
        ));
    }
    let timeout_ms = args
        .timeout_ms
        .unwrap_or(DEFAULT_UI_COMPUTE_EFFICIENCY_TIMEOUT_MS);

    let mut targets: Vec<(String, String)> = Vec::new();
    let mut seen: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for raw_url in &args.urls {
        let valid = validate_direct_device_http_url(raw_url)?;
        if seen.insert(valid.normalized_url.clone()) {
            let label = slug_for_device_url(&valid.normalized_url);
            targets.push((label, valid.normalized_url));
        }
    }
    if args.discover {
        let disc_cfg = UiNetDiscoverConfig {
            timeout: Duration::from_millis(
                timeout_ms.min(DEFAULT_HTTP_DISCOVER_TIMEOUT.as_millis() as u64),
            ),
            ..UiNetDiscoverConfig::default()
        };
        let disc = discover_ui_net_endpoints(&SystemNetInterfaceSource, &disc_cfg)?;
        for ep in disc.endpoints {
            if seen.insert(ep.url.clone()) {
                let label = slug_for_device_url(&ep.url);
                targets.push((label, ep.url));
            }
        }
    }
    if targets.is_empty() {
        return Err(EspError::InvalidArg(
            "esp ui-compute-efficiency found 0 target boards (pass --url or check local endpoints)"
                .into(),
        ));
    }

    let report = fetch_fleet_ui_compute_efficiency(&targets, Duration::from_millis(timeout_ms))?;
    let markdown = render_ui_compute_efficiency_markdown(&report);

    if args.json {
        let doc = json!({
            "ok": report.ok,
            "action": "ui-compute-efficiency",
            "verdict": report.worst_overall,
            "report": report,
            "markdown": if args.markdown { Some(&markdown) } else { None },
        });
        let _ = writeln!(out, "{doc}");
    } else {
        let _ = write!(out, "{markdown}");
    }
    let _ = out.flush();
    Ok(if report.ok { 0 } else { 1 })
}

fn write_error<W: Write>(err: &EspError, as_json: bool, out: &mut W) {
    if as_json {
        let doc = json!({
            "ok": false,
            "error": err.to_string(),
            "retryable": err.is_retryable(),
            "needs_manual_boot": err.needs_manual_boot(),
        });
        let _ = writeln!(out, "{doc}");
    } else {
        let _ = writeln!(out, "atlas-next esp: {err}");
    }
}
