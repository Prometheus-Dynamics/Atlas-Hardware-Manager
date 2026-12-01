//! Espressif MCU flashing, discovery, log watching, and recovery without Atlas core types.
//!
//! This crate keeps every board and product name out of code:
//! - [`port`] discovers USB-serial devices strictly matching a configured [`UsbFilter`]
//!   (defaulting to Espressif vendor `0x303a`, plus optional explicit data-only
//!   `vid:pid:serial` allowlist entries) without ever opening non-matching ports.
//! - [`manifest`] parses and fail-closed verifies Gaia's `gaia.flash-manifest` v1
//!   (`flash-manifest.json`), checking format, version, path safety (no traversal or
//!   symlinks), exact size, SHA-256, Castagnoli CRC-32C, and optional chip match.
//! - [`runner`] drives the external `espflash` CLI behind [`EspflashRunner`] so unit
//!   tests run deterministically with fakes while production runs use pinned `espflash`.
//! - [`watch`] reads plain UTF-8 serial log lines without toggling DTR/RTS reset lines.

pub mod bench;
pub mod capture;
pub mod diagnostics;
pub mod error;
pub mod fleet;
pub mod fleet_ops;
pub mod image_check;
pub mod manifest;
pub mod port;
pub mod proof;
pub mod proof_archive;
pub mod proof_diff;
pub mod proof_ops;
pub mod proof_report;
pub mod release_seal;
pub mod runner;
pub mod soak;
pub mod tunnel;
pub mod ui_alerts;
pub mod ui_calib_session;
pub mod ui_camera_integrity;
pub mod ui_compute_efficiency;
pub mod ui_core_balance;
pub mod ui_diff;
pub mod ui_display_health;
pub mod ui_dma_contention;
pub mod ui_exposure;
pub mod ui_fleet_beacons;
pub mod ui_fleet_executive;
pub mod ui_frame_pacer;
pub mod ui_full_fleet_health;
pub mod ui_full_node_health;
pub mod ui_health_rollup;
pub mod ui_max_latency_sla;
pub mod ui_media_receipt;
pub mod ui_memory_headroom;
pub mod ui_net;
pub mod ui_node_executive;
pub mod ui_ops_health;
pub mod ui_peripherals_health;
pub mod ui_power_rails;
pub mod ui_relay_link;
pub mod ui_reliability;
pub mod ui_soak;
pub mod ui_stage_profiler;
pub mod ui_vision_budget;
pub mod ui_vision_compliance;
pub mod ui_vision_pacing;
pub mod ui_work_scheduler;
pub mod watch;

pub use bench::{
    BENCH_TABLE_FORMAT, BENCH_TABLE_VERSION, BenchTableFormat, BenchTableReport, BenchTableRow,
    build_bench_table, render_bench_table,
};
pub use capture::{
    CaptureConfig, CaptureOpener, CaptureRecord, CaptureReport, DEFAULT_REATTACH_CAP,
    DEFAULT_REATTACH_POLL, DefaultCaptureOpener, capture_serial,
};
pub use diagnostics::{
    DEFAULT_MAX_DIE_C, DEFAULT_MAX_HEAP_DROP_BYTES, DIAGNOSTICS_FORMAT, DIAGNOSTICS_VERSION,
    DiagnosticsBoardReport, DiagnosticsConfig, DiagnosticsFinding, DiagnosticsReport,
    DiagnosticsSeverity, analyze_capture_diagnostics,
};
pub use error::EspError;
pub use fleet::{
    BINDINGS_FORMAT, BINDINGS_VERSION, BindingsFile, BindingsInitAmbiguous, BindingsInitReport,
    FleetFlashEntryResult, FleetFlashReport, FleetMatchStatus, FleetPlan, FleetPlanEntry,
    LoadedBindings, SerialImageBinding, UNRESOLVED_BINDING_PREFIX, execute_fleet_flash,
    init_bindings_template, load_bindings_file, plan_fleet_flash,
};
pub use fleet_ops::{
    FLEET_CAPTURE_SUMMARY_FILE, FleetCaptureBoardSummary, FleetCaptureSummary, FleetHealthBoard,
    FleetHealthReport, PortPermissions, check_fleet_health, check_port_permissions, fleet_capture,
    sanitize_serial_stem,
};
pub use image_check::{
    ESP_IMAGE_MAGIC, EspMergedSummary, MIN_MERGED_IMAGE_BYTES, PARTITION_TABLE_MAGIC,
    PARTITION_TABLE_OFFSET, bootloader_offset_for_chip, chip_id_for_chip, synthetic_esp_merged,
    validate_esp_app_file, validate_esp_merged_bytes, validate_esp_merged_file,
};
pub use manifest::{
    ALLOWED_IMAGE_FORMATS, FLASH_MANIFEST_FILE, FLASH_MANIFEST_FORMAT, FLASH_MANIFEST_VERSION,
    FlashImageEntry, FlashManifest, SHA256SUMS_FILE, Sha256SumsReport, UsbMatch, VerifiedImage,
    VerifiedManifest, crc32c, load_manifest, parse_flash_offset_hex, sha256_hex,
    verify_image_entry, verify_manifest, verify_sha256sums,
};
pub use port::{
    AllowUsbEntry, ESPRESSIF_VID, PortSelector, PortSource, SerialPortInfo, SysfsPortSource,
    UsbFilter, discover_ports, select_port,
};
pub use proof::{
    BENCH_TABLE_JSON_FILE, BENCH_TABLE_MD_FILE, PROOF_BUNDLE_FORMAT, PROOF_BUNDLE_VERSION,
    PROOF_MANIFEST_FILE, PROOF_SUMMARY_FILE, ProofBundleConfig, ProofBundleFileEntry,
    ProofBundleSummary, SOAK_GATE_FILE, build_proof_bundle, verify_proof_bundle,
};
pub use proof_archive::{
    ARCHIVE_GAIA_PROOF_FILE, ProofArchiveConfig, ProofArchiveExtraction, ProofArchiveReport,
    ProofArchiveSummaryMd, ProofArchiveVerification, archive_proof_bundle, extract_proof_archive,
    render_proof_archive_summary_md, verify_proof_archive,
};
pub use proof_diff::{
    FloatDelta, IntDelta, PROOF_DIFF_FORMAT, PROOF_DIFF_VERSION, ProofDiffConfig, ProofDiffFormat,
    ProofDiffReport, ProofDiffRow, diff_proof_bundles, render_proof_diff,
};
pub use proof_ops::{
    GAIA_HARDWARE_PROOF_FORMAT, GAIA_HARDWARE_PROOF_VERSION, GaiaHardwareProof,
    GaiaHardwareProofDevice, PROOF_LIST_FORMAT, PROOF_LIST_VERSION, ProofBundleListEntry,
    ProofBundleListReport, export_gaia_hardware_proof, list_proof_bundles,
};
pub use proof_report::{
    PROOF_REPORT_HTML_FILE, ProofHtmlReportMeta, RenderedProofHtml, render_proof_bundle_html,
    write_proof_bundle_report,
};
pub use release_seal::{
    DMBH_BLOB_LEN, DMBH_BLOB_MAGIC, DMBH_BLOB_PAYLOAD_LEN, DMBH_BLOB_VERSION, DmbhPreflightInfo,
    DmcaPreflightInfo, GSPD_PATCH_HEADER_LEN, GSPD_PATCH_MAGIC, GSPD_PATCH_VERSION,
    GspdPreflightInfo, MERKLE_LEAF_DOMAIN, MERKLE_NODE_DOMAIN, RELEASE_MERKLE_SEAL_FORMAT,
    RELEASE_MERKLE_SEAL_VERSION, RELEASE_PREFLIGHT_FORMAT, RELEASE_PREFLIGHT_VERSION,
    RELEASE_SEAL_VERIFY_FORMAT, RELEASE_SEAL_VERIFY_VERSION, ReleaseMerkleLeaf, ReleaseMerkleSeal,
    ReleasePreflightReport, ReleaseSealLeafStatus, ReleaseSealVerification,
    build_release_merkle_seal, encode_dmbh_boot_health_blob, encode_gspd_delta_patch,
    merkle_leaf_hash, merkle_node_hash, merkle_proof_depth, parse_dmbh_boot_health_blob,
    parse_gspd_delta_patch, preflight_release_bundle, render_release_preflight_table,
    render_release_seal_table, verify_merkle_inclusion_proof, verify_release_merkle_seal,
};
pub use runner::{
    BoardInfo, CommandOutput, EspflashRunner, FlashOptions, FlashOutcome, RecoverOutcome,
    ResetAfter, ResetBefore, SubprocessRunner, check_espflash_version, detect_manual_boot_needed,
    flash_bin, parse_board_info, probe_board, recover_board,
};
pub use soak::{
    DEFAULT_FAIL_PATTERNS, SoakBoardVerdict, SoakGateConfig, SoakGateReport, SoakTelemetrySummary,
    default_fail_patterns, evaluate_soak_gate, summarize_telemetry_lines,
};
pub use tunnel::{
    DEFAULT_PING_INTERVAL, DEFAULT_PROBE_TIMEOUT, DEFAULT_TUNNEL_PORT, DirectDeviceUrl, FLAG_FIN,
    FRAME_HEADER_LEN, FRAME_MAGIC, FRAME_TRAILER_LEN, Frame, FrameDecoder, KIND_CLOSE, KIND_DATA,
    KIND_OPEN, KIND_PING, KIND_PONG, MAX_FRAME_PAYLOAD, MAX_WIRE_FRAME_LEN, TunnelConfig,
    TunnelHandle, TunnelProbeResult, TunnelStatus, TunnelTransport, crc16_ccitt, encode_frame,
    encode_frame_into, is_allowed_local_device_ip, probe_tunnel, probe_tunnel_over_streams,
    start_tunnel, start_tunnel_over_streams, validate_direct_device_http_url,
    validate_unix_socket_path,
};
pub use ui_alerts::{
    DEFAULT_UI_ALERTS_TIMEOUT_MS, UI_ALERTS_FORMAT, UI_ALERTS_VERSION, UiAlertItem,
    UiAlertSeverity, UiAlertsBoardSummary, UiAlertsReport, fetch_fleet_ui_alerts, fetch_ui_alerts,
    render_ui_alerts_table,
};
pub use ui_calib_session::{
    CALIB_GRID_COLS, CALIB_GRID_ROWS, CALIB_GRID_TOTAL, DEFAULT_UI_CALIB_SESSION_TIMEOUT_MS,
    UI_CALIB_SESSION_FORMAT, UI_CALIB_SESSION_VERSION, UiCalibSessionAction, UiCalibSessionReport,
    UiCalibSolvedSummary, fetch_or_control_calib_session, render_ui_calib_session_markdown,
};
pub use ui_camera_integrity::{
    DEFAULT_CAMERA_INTEGRITY_WINDOW_SAMPLES, DEFAULT_CAMERA_TARGET_PERIOD_US,
    DEFAULT_DEGRADED_CRC_RATE_PERMILLE, DEFAULT_DEGRADED_DMA_UNDERRUNS,
    DEFAULT_DEGRADED_DROP_RATE_PERMILLE, DEFAULT_DEGRADED_JITTER_P99_US,
    DEFAULT_DEGRADED_SOF_SKIPS, DEFAULT_DEGRADED_STALE_FRAMES, DEFAULT_FAULTED_CRC_RATE_PERMILLE,
    DEFAULT_FAULTED_DMA_UNDERRUNS, DEFAULT_FAULTED_DROP_RATE_PERMILLE,
    DEFAULT_FAULTED_JITTER_P99_US, DEFAULT_FAULTED_SOF_SKIPS, DEFAULT_FAULTED_STALE_FRAMES,
    DEFAULT_UI_CAMERA_INTEGRITY_TIMEOUT_MS, UI_CAMERA_INTEGRITY_FORMAT,
    UI_CAMERA_INTEGRITY_VERSION, UiCameraIntegrityBoardSummary, UiCameraIntegrityCounts,
    UiCameraIntegrityLastFrame, UiCameraIntegrityReport, UiCameraIntegritySource,
    UiCameraIntegrityVerdict, UiCameraJitterDist, fetch_fleet_ui_camera_integrity,
    fetch_ui_camera_integrity, fmt_camera_integrity_permille_pct, permille_u32,
    render_ui_camera_integrity_table,
};
pub use ui_compute_efficiency::{
    COMPUTE_EFF_MASK_ALL, COMPUTE_EFFICIENCY_ENDPOINT, DEFAULT_COMPUTE_EFF_MAX_BARRIER_WAIT_P99_US,
    DEFAULT_COMPUTE_EFF_MAX_CORE_UTIL_P99_PERMILLE, DEFAULT_COMPUTE_EFF_MAX_IMBALANCE_PERMILLE,
    DEFAULT_COMPUTE_EFF_MAX_XIP_STALL_US, DEFAULT_COMPUTE_EFF_REQUIRED_ACTIVE_MONITORS,
    DEFAULT_COMPUTE_EFF_REQUIRED_BUS_MODE, DEFAULT_COMPUTE_EFF_REQUIRED_FLASH_MHZ,
    DEFAULT_COMPUTE_EFF_REQUIRED_SCORE_PERMILLE, DEFAULT_UI_COMPUTE_EFFICIENCY_TIMEOUT_MS,
    UI_COMPUTE_EFFICIENCY_FORMAT, UI_COMPUTE_EFFICIENCY_VERSION, UiComputeBottleneckTag,
    UiComputeBusMode, UiComputeEfficiencyBoardSummary, UiComputeEfficiencyReport,
    UiComputeEfficiencySource, UiComputeEfficiencyVerdict, fetch_fleet_ui_compute_efficiency,
    fetch_ui_compute_efficiency, render_ui_compute_efficiency_markdown,
    summarize_compute_efficiency_report,
};
pub use ui_core_balance::{
    DEFAULT_CORE_SATURATED_PERMILLE, DEFAULT_CORE_SKEWED_IMBALANCE_PERMILLE,
    DEFAULT_CORE_STARVE_BUSY_PERMILLE, DEFAULT_CORE_STARVE_IDLE_PERMILLE,
    DEFAULT_UI_CORE_BALANCE_TIMEOUT_MS, UI_CORE_BALANCE_FORMAT, UI_CORE_BALANCE_VERSION,
    UiCoreBalanceBoardSummary, UiCoreBalanceCounts, UiCoreBalanceDistWindow, UiCoreBalanceHealth,
    UiCoreBalanceReport, UiCoreBalanceSource, compute_imbalance_permille,
    compute_parallel_efficiency_permille, fetch_fleet_ui_core_balance, fetch_ui_core_balance,
    render_ui_core_balance_table,
};
pub use ui_diff::{
    DEFAULT_MAX_FPS_DROP_PCT, DEFAULT_MAX_JITTER_REGRESSION_PCT, DEFAULT_MAX_JITTER_REGRESSION_PX,
    DEFAULT_MAX_LATENCY_REGRESSION_PCT, UI_BENCH_DIFF_FORMAT, UI_BENCH_DIFF_VERSION,
    UiBenchDiffConfig, UiBenchDiffReport, UiBenchDiffRow, UiIntDelta, UiMetricDelta,
    compare_ui_doctor_paths, compare_ui_doctor_reports, render_ui_bench_diff_table,
};
pub use ui_display_health::{
    DEFAULT_DISPLAY_FB_PIXELS, DEFAULT_DISPLAY_TARGET_PERIOD_US, DEFAULT_DISPLAY_WINDOW,
    DEFAULT_TEARING_REDRAW_P99_PERMILLE, DEFAULT_TEARING_SKIPPED_COMMITS,
    DEFAULT_TEARING_VSYNC_TIMEOUTS, DEFAULT_UI_DISPLAY_HEALTH_TIMEOUT_MS,
    DEFAULT_UNDERRUN_COUNT_THRESHOLD, DEFAULT_UNDERRUN_SKIP_RATE_PERMILLE,
    DEFAULT_UNDERRUN_VSYNC_TIMEOUTS, UI_DISPLAY_HEALTH_FORMAT, UI_DISPLAY_HEALTH_VERSION,
    UiDisplayHealthBoardSummary, UiDisplayHealthCounts, UiDisplayHealthDist,
    UiDisplayHealthLastCommit, UiDisplayHealthReport, UiDisplayHealthSource,
    UiDisplayHealthVerdict, build_gaia_display_health_payload, classify_display_verdict,
    fetch_fleet_ui_display_health, fetch_ui_display_health, inspect_ui_display_health,
    render_ui_display_health_markdown,
};
pub use ui_dma_contention::{
    DEFAULT_DMA_BUS_BUDGET_KIB_PER_S, DEFAULT_DMA_CONTENDED_STALL_US,
    DEFAULT_DMA_CONTENDED_UTIL_PERMILLE, DEFAULT_DMA_SATURATED_STALL_US,
    DEFAULT_DMA_SATURATED_UTIL_PERMILLE, DEFAULT_UI_DMA_CONTENTION_TIMEOUT_MS,
    ParsedDmaSpikeStalls, UI_DMA_CONTENTION_FORMAT, UI_DMA_CONTENTION_VERSION, UiDmaBusHealth,
    UiDmaChannelEntry, UiDmaContentionBoardSummary, UiDmaContentionReport, UiDmaContentionSource,
    UiDmaDistWindow, classify_dma_health, fetch_fleet_ui_dma_contention, fetch_ui_dma_contention,
    parse_dma_spike_stalls, render_ui_dma_contention_table,
};
pub use ui_exposure::{
    DEFAULT_EXPOSURE_FRAME_BUDGET_US, DEFAULT_UI_EXPOSURE_TIMEOUT_MS, UI_EXPOSURE_FORMAT,
    UI_EXPOSURE_VERSION, UiExposureBoardSummary, UiExposureCounts, UiExposureDistWindow,
    UiExposureHealth, UiExposureLastSample, UiExposureReport, UiExposureSource,
    fetch_fleet_ui_exposure, fetch_ui_exposure, render_ui_exposure_table,
};
pub use ui_fleet_beacons::{
    BEACON_TEMP_NA, DEFAULT_UI_FLEET_BEACONS_TIMEOUT_MS, UI_FLEET_BEACONS_FORMAT,
    UI_FLEET_BEACONS_VERSION, UiFleetBeaconNodeEntry, UiFleetBeaconTempDist, UiFleetBeaconU64Dist,
    UiFleetBeaconsBoardSummary, UiFleetBeaconsReport, UiFleetBeaconsSource,
    fetch_fleet_ui_fleet_beacons, fetch_ui_fleet_beacons, fmt_beacon_node_hash_hex,
    fmt_beacon_temp_c_x10, fnv1a_32_node_hash, render_ui_fleet_beacons_table,
};
pub use ui_fleet_executive::{
    DEFAULT_FLEET_EXECUTIVE_MAX_WORST_LATENCY_US, DEFAULT_FLEET_EXECUTIVE_REQUIRED_READY_NODES,
    DEFAULT_FLEET_EXECUTIVE_REQUIRED_SCORE_PERMILLE, DEFAULT_FLEET_EXECUTIVE_STALE_TIMEOUT_MS,
    DEFAULT_UI_FLEET_EXECUTIVE_TIMEOUT_MS, UI_FLEET_EXECUTIVE_FORMAT, UI_FLEET_EXECUTIVE_VERSION,
    UiFleetExecutiveBoardSummary, UiFleetExecutiveLatencyDist, UiFleetExecutiveNodeEntry,
    UiFleetExecutiveReport, UiFleetExecutiveSource, UiFleetExecutiveVerdict,
    fetch_fleet_ui_fleet_executive, fetch_ui_fleet_executive, render_ui_fleet_executive_markdown,
    summarize_fleet_executive_report,
};
pub use ui_frame_pacer::{
    DEFAULT_NOMINAL_FRAME_PERIOD_US, DEFAULT_UI_FRAME_PACER_TIMEOUT_MS, UI_FRAME_PACER_FORMAT,
    UI_FRAME_PACER_VERSION, UiFramePacerBoardSummary, UiFramePacerReport, UiFramePacerSource,
    UiFramePacingVerdict, fetch_fleet_ui_frame_pacer, fetch_ui_frame_pacer,
    render_ui_frame_pacer_table,
};
pub use ui_full_fleet_health::{
    DEFAULT_FULL_FLEET_REQUIRED_SCORE_PERMILLE, DEFAULT_FULL_FLEET_REQUIRED_TOTAL_NODES,
    DEFAULT_FULL_FLEET_REQUIRED_UNION_ACTIVE_DOMAINS, DEFAULT_UI_FULL_FLEET_HEALTH_TIMEOUT_MS,
    FULL_FLEET_DOMAIN_COUNT, FULL_FLEET_DOMAIN_MASK_ALL, FULL_FLEET_DOMAIN_NAMES,
    FULL_FLEET_NODE_ID_LEN, UI_FULL_FLEET_HEALTH_FORMAT, UI_FULL_FLEET_HEALTH_VERSION,
    UiFullFleetHealthBoardSummary, UiFullFleetHealthReport, UiFullFleetHealthSource,
    UiFullFleetHealthVerdict, fetch_fleet_ui_full_fleet_health, fetch_ui_full_fleet_health,
    render_ui_full_fleet_health_markdown, summarize_full_fleet_health_report,
};
pub use ui_full_node_health::{
    DEFAULT_FULL_NODE_DEGRADED_PENALTY, DEFAULT_FULL_NODE_FAULTED_PENALTY,
    DEFAULT_FULL_NODE_REQUIRED_ACTIVE_DOMAINS, DEFAULT_FULL_NODE_REQUIRED_DOMAIN_SCORE_PERMILLE,
    DEFAULT_FULL_NODE_REQUIRED_SCORE_PERMILLE, DEFAULT_UI_FULL_NODE_HEALTH_TIMEOUT_MS,
    FULL_NODE_DOMAIN_NAMES, FULL_NODE_HEALTH_DOMAIN_COUNT, FULL_NODE_HEALTH_FULL_MASK,
    UI_FULL_NODE_HEALTH_FORMAT, UI_FULL_NODE_HEALTH_VERSION, UiFullNodeDomainEntry,
    UiFullNodeHealthBoardSummary, UiFullNodeHealthReport, UiFullNodeHealthSource,
    UiFullNodeHealthVerdict, fetch_fleet_ui_full_node_health, fetch_ui_full_node_health,
    render_ui_full_node_health_markdown, summarize_full_node_health_report,
};
pub use ui_health_rollup::{
    CANONICAL_ROLLUP_SUBSYSTEMS, DEFAULT_UI_HEALTH_ROLLUP_TIMEOUT_MS,
    ROLLUP_CRITICAL_PENALTY_PERMILLE, ROLLUP_DEGRADED_PENALTY_PERMILLE, ROLLUP_SUBSYSTEM_COUNT,
    ROLLUP_WARN_PENALTY_PERMILLE, UI_HEALTH_ROLLUP_FORMAT, UI_HEALTH_ROLLUP_VERSION,
    UiHealthRollupBoardSummary, UiHealthRollupReport, UiHealthRollupSource, UiRollupSubsystemRow,
    UiRollupVerdict, canonical_rollup_id, canonical_rollup_name, compute_health_score_permille,
    fetch_fleet_ui_health_rollup, fetch_ui_health_rollup, format_rollup_mask_hex,
    render_ui_health_rollup_table,
};
pub use ui_max_latency_sla::{
    DEFAULT_CHRONIC_BREACH_COUNT, DEFAULT_CHRONIC_BREACH_STREAK, DEFAULT_LOOP_MAX_BUDGET_US,
    DEFAULT_MARGIN_TIGHT_PERMILLE, DEFAULT_UI_MAX_LATENCY_SLA_TIMEOUT_MS,
    UI_MAX_LATENCY_SLA_FORMAT, UI_MAX_LATENCY_SLA_VERSION, UiLatencySlaAction, UiLatencySlaStage,
    UiLatencySlaVerdict, UiMaxLatencySlaBoardSummary, UiMaxLatencySlaReport, UiMaxLatencySlaSource,
    fetch_fleet_ui_max_latency_sla, fetch_ui_max_latency_sla, render_ui_max_latency_sla_table,
};
pub use ui_media_receipt::{
    DEFAULT_MEDIA_CRITICAL_PENALTY, DEFAULT_MEDIA_DEGRADED_PENALTY,
    DEFAULT_UI_MEDIA_RECEIPT_TIMEOUT_MS, MEDIA_PIPELINE_STAGE_COUNT, MEDIA_STAGE_BIT_CAMERA,
    MEDIA_STAGE_BIT_DISPLAY, MEDIA_STAGE_BIT_RELAY, MEDIA_STAGE_BIT_VISION, MEDIA_STAGE_FULL_MASK,
    UI_MEDIA_RECEIPT_FORMAT, UI_MEDIA_RECEIPT_VERSION, UiMediaReceiptBoardSummary,
    UiMediaReceiptReport, UiMediaReceiptSource, UiMediaReceiptVerdict, UiMediaStageEntry,
    UiMediaStages, build_gaia_media_receipt_payload, fetch_fleet_ui_media_receipt,
    fetch_ui_media_receipt, inspect_ui_media_receipt, render_ui_media_receipt_markdown,
};
pub use ui_memory_headroom::{
    DEFAULT_UI_MEMORY_HEADROOM_TIMEOUT_MS, UI_MEMORY_HEADROOM_FORMAT, UI_MEMORY_HEADROOM_VERSION,
    UiMemoryCoreStack, UiMemoryHeadroomBoardSummary, UiMemoryHeadroomReport,
    UiMemoryHeadroomSource, UiMemoryHealth, UiMemoryHeapRegion, UiMemoryStackSummary,
    UiMemoryUsageWindow, fetch_fleet_ui_memory_headroom, fetch_ui_memory_headroom,
    render_ui_memory_headroom_table,
};
pub use ui_net::{
    ALERT_GATE_FILE, CALIB_SESSION_GATE_FILE, CAMERA_INTEGRITY_GATE_FILE, CLOCK_SYNC_GATE_FILE,
    COMPUTE_EFFICIENCY_GATE_FILE, CORE_BALANCE_GATE_FILE, CameraCalibrationPayload,
    CameraSettingsPatch, CandidateTarget, CornerJitterStats, DEFAULT_BENCH_INTERVAL_MS,
    DEFAULT_BENCH_SAMPLES, DEFAULT_BENCH_TIMEOUT_MS, DEFAULT_DOCTOR_FRAMES,
    DEFAULT_DOCTOR_INTERVAL_MS, DEFAULT_DOCTOR_MAX_JITTER_PX, DEFAULT_DOCTOR_MAX_POSE_FLIPS,
    DEFAULT_DOCTOR_MAX_SKEW_PCT, DEFAULT_DOCTOR_TIMEOUT_MS, DEFAULT_HTTP_DISCOVER_TIMEOUT,
    DEFAULT_RECORD_FRAMES, DEFAULT_RECORD_INTERVAL_MS, DEFAULT_RECORD_TIMEOUT_MS,
    DEFAULT_SNAPSHOT_TIMEOUT_MS, DEFAULT_UI_SMOKE_TIMEOUT_MS, DEFAULT_UI_WATCH_INTERVAL_MS,
    DEFAULT_UI_WATCH_TIMEOUT_MS, DEVICE_BENCH_FORMAT, DEVICE_BENCH_VERSION, DEVICE_RECORD_FORMAT,
    DEVICE_RECORD_VERSION, DEVICE_SNAPSHOT_FORMAT, DEVICE_SNAPSHOT_VERSION,
    DEVICE_UI_DOCTOR_FORMAT, DEVICE_UI_DOCTOR_VERSION, DEVICE_UI_SMOKE_FORMAT,
    DEVICE_UI_SMOKE_VERSION, DEVICE_UI_WATCH_FORMAT, DEVICE_UI_WATCH_VERSION,
    DISPLAY_HEALTH_GATE_FILE, DMA_CONTENTION_GATE_FILE, DMCA_CALIB_BLOB_LEN, DMCA_CALIB_BLOB_MAGIC,
    DMCA_CALIB_BLOB_VERSION, DeviceBenchConfig, DeviceBenchSummary, DeviceCalibrationRead,
    DeviceCalibrationResult, DeviceControlResult, DeviceMetricsSnapshot, DeviceSnapshotBundle,
    DeviceUiSmokeResult, DeviceWatchTick, DiscoveredUiEndpoint, EXPOSURE_GATE_FILE,
    FLEET_BEACONS_GATE_FILE, FLEET_EXECUTIVE_GATE_FILE, FLEET_PEERS_GATE_FILE,
    FLEET_UI_REPORT_FORMAT, FLEET_UI_REPORT_VERSION, FRAME_BUDGET_GATE_FILE, FRAME_PACER_GATE_FILE,
    FULL_FLEET_HEALTH_GATE_FILE, FULL_NODE_HEALTH_GATE_FILE, FleetReport, FleetReportBoard,
    HEALTH_ROLLUP_GATE_FILE, LINK_HEALTH_GATE_FILE, LinkTransportKind, LocalNetInterface,
    MAX_BENCH_INTERVAL_MS, MAX_BENCH_SAMPLES, MAX_CALIBRATION_DIM, MAX_DISCOVER_CANDIDATES,
    MAX_LATENCY_SLA_GATE_FILE, MAX_RECORD_FRAMES, MAX_RECORD_INTERVAL_MS, MAX_SMOKE_INDEX_BYTES,
    MAX_SNAPSHOT_JPEG_BYTES, MEDIA_RECEIPT_GATE_FILE, MEMORY_HEADROOM_GATE_FILE,
    MIN_CALIBRATION_DIM, NODE_EXECUTIVE_GATE_FILE, NVRAM_HEALTH_GATE_FILE, NetInterfaceSource,
    OPS_HEALTH_GATE_FILE, OPTICS_GATE_FILE, OTA_ROLLOUT_GATE_FILE, OppSideSkewStats,
    PERIPHERALS_HEALTH_GATE_FILE, POWER_RAILS_GATE_FILE, PipelinePatch, QUAD_STABILITY_GATE_FILE,
    RELAY_LINK_GATE_FILE, RELIABILITY_GATE_FILE, RecordCaptureConfig, RecordedSequenceBundle,
    RecordedSequenceSummary, STAGE_PROFILER_GATE_FILE, SystemNetInterfaceSource,
    THERMAL_POWER_GATE_FILE, UI_GATES_EXPORT_FORMAT, UI_GATES_EXPORT_VERSION, UiDoctorCheck,
    UiDoctorOptions, UiDoctorReport, UiDoctorTelemetry, UiGateAlertDoc, UiGateAlertEntry,
    UiGateAlertTarget, UiGateCalibSessionDoc, UiGateCalibSessionTarget, UiGateCameraIntegrityDoc,
    UiGateCameraIntegrityTarget, UiGateClockSyncDoc, UiGateClockSyncTarget,
    UiGateComputeEfficiencyDoc, UiGateComputeEfficiencyTarget, UiGateCoreBalanceDoc,
    UiGateCoreBalanceTarget, UiGateDisplayHealthDoc, UiGateDisplayHealthTarget,
    UiGateDmaContentionDoc, UiGateDmaContentionTarget, UiGateExposureDoc, UiGateExposureTarget,
    UiGateFleetBeaconsDoc, UiGateFleetBeaconsTarget, UiGateFleetExecutiveDoc,
    UiGateFleetExecutiveTarget, UiGateFleetPeerEntry, UiGateFleetPeersDoc, UiGateFleetPeersTarget,
    UiGateFleetRttUs, UiGateFrameBudgetDoc, UiGateFrameBudgetTarget, UiGateFramePacerDoc,
    UiGateFramePacerTarget, UiGateFullFleetHealthDoc, UiGateFullFleetHealthTarget,
    UiGateFullNodeHealthDoc, UiGateFullNodeHealthTarget, UiGateHealthRollupDoc,
    UiGateHealthRollupTarget, UiGateJitterMpx, UiGateJitterPx, UiGateLinkHealthDoc,
    UiGateLinkHealthTarget, UiGateMaxLatencySlaDoc, UiGateMaxLatencySlaTarget,
    UiGateMediaReceiptDoc, UiGateMediaReceiptTarget, UiGateMemoryHeadroomDoc,
    UiGateMemoryHeadroomTarget, UiGateNodeExecutiveDoc, UiGateNodeExecutiveTarget,
    UiGateNvramHealthDoc, UiGateNvramHealthTarget, UiGateOpsHealthDoc, UiGateOpsHealthTarget,
    UiGateOpticsAe, UiGateOpticsAwb, UiGateOpticsDoc, UiGateOpticsFocus, UiGateOpticsSharpness,
    UiGateOpticsTarget, UiGateOtaRolloutDoc, UiGateOtaRolloutTarget, UiGatePeripheralsHealthDoc,
    UiGatePeripheralsHealthTarget, UiGatePowerMw, UiGatePowerRailEntry, UiGatePowerRailsDoc,
    UiGatePowerRailsTarget, UiGateQuadStabilityDoc, UiGateQuadStabilityTarget, UiGateRelayLinkDoc,
    UiGateRelayLinkTarget, UiGateReliabilityDoc, UiGateReliabilityTarget, UiGateRttUs,
    UiGateSkewPct, UiGateSkewPctX100, UiGateStageProfilerDoc, UiGateStageProfilerTarget,
    UiGateTempCx10, UiGateThermalPowerDoc, UiGateThermalPowerTarget, UiGateVisionBudgetDoc,
    UiGateVisionBudgetTarget, UiGateVisionComplianceDoc, UiGateVisionComplianceTarget,
    UiGateVisionPacingDoc, UiGateVisionPacingTarget, UiGateWatchdogDoc, UiGateWatchdogGapMs,
    UiGateWatchdogTarget, UiGateWatchdogTask, UiGateWorkSchedulerDoc, UiGateWorkSchedulerTarget,
    UiGatesExportConfig, UiGatesExportSummary, UiNetDiscoverConfig, UiNetDiscoverReport,
    VISION_BUDGET_GATE_FILE, VISION_COMPLIANCE_GATE_FILE, VISION_PACING_GATE_FILE,
    WATCHDOG_GATE_FILE, WORK_SCHEDULER_GATE_FILE, analyze_recorded_sequence, apply_device_control,
    build_fleet_report, candidates_from_interfaces, discover_ui_net_endpoints, encode_base64,
    encode_dmca_calibration_blob, expand_local_cidr, export_ui_gates, fetch_device_calibration,
    fetch_device_metrics, fetch_device_snapshot, format_watch_tick_line,
    parse_dmca_calibration_blob, parse_proc_net_route, patch_device_camera_settings,
    patch_device_pipeline, poll_device_watch_tick, probe_health_endpoint, put_device_calibration,
    record_device_sequence, render_fleet_bench_table, render_fleet_calibration_table,
    render_fleet_doctor_table, render_fleet_record_table, render_fleet_report_markdown,
    render_fleet_smoke_table, run_device_ui_smoke, run_ui_doctor, sample_device_bench,
    slug_for_device_url, summarize_device_bench_samples, write_device_snapshot_bundle,
    write_recorded_sequence_bundle,
};
pub use ui_node_executive::{
    DEFAULT_EXECUTIVE_BLOCKED_PENALTY, DEFAULT_EXECUTIVE_DEGRADED_PENALTY,
    DEFAULT_UI_NODE_EXECUTIVE_TIMEOUT_MS, EXECUTIVE_DOMAIN_BIT_MEDIA,
    EXECUTIVE_DOMAIN_BIT_PLATFORM, EXECUTIVE_DOMAIN_BIT_RUNTIME, EXECUTIVE_DOMAIN_BIT_VISION,
    EXECUTIVE_DOMAIN_FULL_MASK, NODE_EXECUTIVE_DOMAIN_COUNT, UI_NODE_EXECUTIVE_FORMAT,
    UI_NODE_EXECUTIVE_VERSION, UiNodeExecutiveBoardSummary, UiNodeExecutiveDomainEntry,
    UiNodeExecutiveDomains, UiNodeExecutiveReport, UiNodeExecutiveSource, UiNodeExecutiveVerdict,
    build_gaia_node_executive_payload, fetch_fleet_ui_node_executive, fetch_ui_node_executive,
    inspect_ui_node_executive, render_ui_node_executive_markdown,
};
pub use ui_ops_health::{
    DEFAULT_OPS_CRITICAL_PENALTY, DEFAULT_OPS_DEGRADED_PENALTY,
    DEFAULT_OPS_REQUIRED_ACTIVE_MONITORS, DEFAULT_OPS_REQUIRED_SCORE_PERMILLE,
    DEFAULT_UI_OPS_HEALTH_TIMEOUT_MS, OPS_HEALTH_FULL_MASK, OPS_HEALTH_MONITOR_COUNT,
    OPS_HEALTH_MONITOR_NAMES, UI_OPS_HEALTH_FORMAT, UI_OPS_HEALTH_VERSION, UiOpsHealthBoardSummary,
    UiOpsHealthMonitorEntry, UiOpsHealthReport, UiOpsHealthSource, UiOpsHealthVerdict,
    fetch_fleet_ui_ops_health, fetch_ui_ops_health, render_ui_ops_health_markdown,
    summarize_ops_health_report,
};
pub use ui_peripherals_health::{
    DEFAULT_PERIPHERALS_DEGRADED_PENALTY, DEFAULT_PERIPHERALS_FAULTED_PENALTY,
    DEFAULT_PERIPHERALS_MAX_MOTION_BLUR_RISK_PERMILLE, DEFAULT_PERIPHERALS_MAX_WORST_TOUCH_P99_US,
    DEFAULT_PERIPHERALS_REQUIRED_ACTIVE_MONITORS, DEFAULT_PERIPHERALS_REQUIRED_SCORE_PERMILLE,
    DEFAULT_UI_PERIPHERALS_HEALTH_TIMEOUT_MS, PERIPHERALS_HEALTH_FULL_MASK,
    PERIPHERALS_HEALTH_MONITOR_COUNT, PERIPHERALS_MONITOR_NAMES, UI_PERIPHERALS_HEALTH_FORMAT,
    UI_PERIPHERALS_HEALTH_VERSION, UiPeripheralsHealthBoardSummary, UiPeripheralsHealthReport,
    UiPeripheralsHealthSource, UiPeripheralsHealthVerdict, UiPeripheralsMonitorEntry,
    fetch_fleet_ui_peripherals_health, fetch_ui_peripherals_health,
    render_ui_peripherals_health_markdown, summarize_peripherals_health_report,
};
pub use ui_power_rails::{
    DEFAULT_POE_CLASS_BUDGET_MW, DEFAULT_UI_POWER_RAILS_TIMEOUT_MS, UI_POWER_RAILS_FORMAT,
    UI_POWER_RAILS_VERSION, UiPowerRailEntry, UiPowerRailHealth, UiPowerRailWindowMw,
    UiPowerRailsBoardSummary, UiPowerRailsReport, UiPowerRailsSource, fetch_fleet_ui_power_rails,
    fetch_ui_power_rails, render_ui_power_rails_table,
};
pub use ui_relay_link::{
    DEFAULT_RELAY_LOSSY_CRC_PERMILLE, DEFAULT_RELAY_LOSSY_DROP_PERMILLE,
    DEFAULT_RELAY_LOSSY_LATENCY_P99_US, DEFAULT_RELAY_SINKS, DEFAULT_RELAY_STALE_TIMEOUT_MS,
    DEFAULT_RELAY_STALLED_CRC_PERMILLE, DEFAULT_RELAY_STALLED_DROP_PERMILLE,
    DEFAULT_RELAY_STALLED_LATENCY_P99_US, DEFAULT_RELAY_WINDOW, DEFAULT_UI_RELAY_LINK_TIMEOUT_MS,
    RELAY_SINK_TAG_MAX_LEN, UI_RELAY_LINK_FORMAT, UI_RELAY_LINK_VERSION, UiRelayLinkBoardSummary,
    UiRelayLinkLatencyDist, UiRelayLinkLifetimeCounts, UiRelayLinkReport, UiRelayLinkSinkRow,
    UiRelayLinkSource, UiRelayLinkVerdict, fetch_fleet_ui_relay_link, fetch_ui_relay_link,
    fmt_relay_link_permille_pct, relay_elapsed_ms_since, relay_permille_u32,
    relay_throughput_kbps_u32, render_ui_relay_link_table,
};
pub use ui_reliability::{
    DEFAULT_RELIABILITY_DEGRADED_PENALTY, DEFAULT_RELIABILITY_FAULTED_PENALTY,
    DEFAULT_RELIABILITY_MAX_WEAR_PERMILLE, DEFAULT_RELIABILITY_REQUIRED_ACTIVE_MONITORS,
    DEFAULT_RELIABILITY_REQUIRED_SCORE_PERMILLE, DEFAULT_UI_RELIABILITY_TIMEOUT_MS,
    RELIABILITY_FULL_MASK, RELIABILITY_MONITOR_COUNT, RELIABILITY_MONITOR_NAMES,
    UI_RELIABILITY_FORMAT, UI_RELIABILITY_VERSION, UiReliabilityBoardSummary,
    UiReliabilityMonitorEntry, UiReliabilityReport, UiReliabilitySource, UiReliabilityVerdict,
    fetch_fleet_ui_reliability, fetch_ui_reliability, render_ui_reliability_markdown,
    summarize_reliability_report,
};
pub use ui_soak::{
    DEFAULT_UI_SOAK_DURATION_S, DEFAULT_UI_SOAK_INTERVAL_MS, DEFAULT_UI_SOAK_MAX_FAULTS,
    DEFAULT_UI_SOAK_TIMEOUT_MS, MAX_UI_SOAK_DURATION_S, MAX_UI_SOAK_INTERVAL_MS, UI_SOAK_FORMAT,
    UI_SOAK_VERSION, UiSoakBoardReport, UiSoakConfig, UiSoakQuantiles, UiSoakReport,
    render_ui_soak_table, run_fleet_ui_soak, run_ui_soak,
};
pub use ui_stage_profiler::{
    DEFAULT_STAGE_SPIKE_THRESHOLD_US, DEFAULT_UI_STAGE_PROFILER_TIMEOUT_MS, ParsedLoopSpike,
    UI_STAGE_PROFILER_FORMAT, UI_STAGE_PROFILER_VERSION, UiStageProfileEntry,
    UiStageProfilerBoardSummary, UiStageProfilerReport, UiStageProfilerSource, UiStageWindowUs,
    UiWorstFrameProfile, UiWorstFrameStageSample, fetch_fleet_ui_stage_profiler,
    fetch_ui_stage_profiler, parse_loop_spike_line, render_ui_stage_profiler_table,
};
pub use ui_vision_budget::{
    CANONICAL_VISION_BUDGET_STAGES, DEFAULT_UI_VISION_BUDGET_TIMEOUT_MS,
    DEFAULT_VISION_BUDGET_WINDOW_SAMPLES, DEFAULT_VISION_OVERRUN_RATE_PERMILLE,
    DEFAULT_VISION_TARGET_PERIOD_US, DEFAULT_VISION_TIGHT_UTIL_PERMILLE, UI_VISION_BUDGET_FORMAT,
    UI_VISION_BUDGET_VERSION, UiVisionBudgetBoardSummary, UiVisionBudgetCounters,
    UiVisionBudgetDistWindow, UiVisionBudgetLastFrame, UiVisionBudgetReport, UiVisionBudgetSource,
    UiVisionBudgetStage, UiVisionBudgetStages, UiVisionBudgetVerdict, VISION_BUDGET_STAGE_COUNT,
    fetch_fleet_ui_vision_budget, fetch_ui_vision_budget, fmt_vision_budget_permille_pct,
    permille_clamped_u64, render_ui_vision_budget_table, util_permille_u64,
};
pub use ui_vision_compliance::{
    CANONICAL_VISION_CHECK_NAMES, DEFAULT_COMPLIANCE_FAIL_PENALTY, DEFAULT_COMPLIANCE_WARN_PENALTY,
    DEFAULT_UI_VISION_COMPLIANCE_TIMEOUT_MS, UI_VISION_COMPLIANCE_FORMAT,
    UI_VISION_COMPLIANCE_VERSION, UiVisionComplianceBoardSummary, UiVisionComplianceCheckEntry,
    UiVisionComplianceReport, UiVisionComplianceSource, UiVisionComplianceVerdict,
    VISION_COMPLIANCE_CHECK_COUNT, VISION_COMPLIANCE_FULL_MASK, fetch_fleet_ui_vision_compliance,
    fetch_ui_vision_compliance, fmt_vision_mask_hex, fmt_vision_permille_pct,
    render_ui_vision_compliance_table,
};
pub use ui_vision_pacing::{
    DEFAULT_UI_VISION_PACING_TIMEOUT_MS, DEFAULT_VISION_PACING_MAX_DET_US,
    DEFAULT_VISION_PACING_MAX_LOOP_US, DEFAULT_VISION_PACING_REQUIRED_ACTIVE_MONITORS,
    DEFAULT_VISION_PACING_REQUIRED_HEADROOM_US, UI_VISION_PACING_FORMAT, UI_VISION_PACING_VERSION,
    UiVisionPacingAction, UiVisionPacingBoardSummary, UiVisionPacingReport, UiVisionPacingSource,
    UiVisionPacingVerdict, VISION_PACING_DVP1_MAX_US, VISION_PACING_ENDPOINT,
    VISION_PACING_MASK_ALL, VISION_PACING_TAG_LEN, fetch_fleet_ui_vision_pacing,
    fetch_ui_vision_pacing, render_ui_vision_pacing_markdown, summarize_vision_pacing_report,
};
pub use ui_work_scheduler::{
    DEFAULT_UI_WORK_SCHEDULER_TIMEOUT_MS, DEFAULT_WORK_SCHEDULER_HEAVY_THRESHOLD_US,
    ParsedWorkSchedulerLogs, UI_WORK_SCHEDULER_FORMAT, UI_WORK_SCHEDULER_VERSION, UiWorkDistWindow,
    UiWorkJobEntry, UiWorkSchedulerBoardSummary, UiWorkSchedulerHealth, UiWorkSchedulerReport,
    UiWorkSchedulerSource, classify_work_scheduler_health, fetch_fleet_ui_work_scheduler,
    fetch_ui_work_scheduler, parse_work_scheduler_logs, render_ui_work_scheduler_table,
};
pub use watch::{
    DEFAULT_BAUD, SerialFault, SerialFaultSummary, WatchConfig, parse_serial_fault_line,
    summarize_serial_faults, watch_port, watch_reader, watch_reader_with_timeout,
};
