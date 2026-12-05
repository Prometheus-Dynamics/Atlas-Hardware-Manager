// Board-agnostic types for `esp.*` RPC calls and whole-snapshot topics (`esp`, `esp-watch:<id>`).
// Strictly omits `min` latency: only FPS and AVG/P50/P90/P99/MAX latency are surfaced.

export type EspPort = {
  path: string;
  vid: number;
  pid: number;
  serial: string | null;
  product: string | null;
  usb_port: string | null;
};

export type EspHealthBoard = {
  port: string;
  usb_id: string;
  serial: string | null;
  product: string | null;
  usb_port: string | null;
  bound_image: string | null;
  readable: boolean;
  writable: boolean;
  status: string;
};

export type EspHealthReport = {
  espflash_ok: boolean;
  espflash_version: string | null;
  espflash_error: string | null;
  device_count: number;
  all_accessible: boolean;
  boards: EspHealthBoard[];
};

export type EspTelemetrySummary = {
  samples: number;
  fps_latest?: number;
  fps_avg?: number;
  avg_ms?: number;
  p50_ms?: number;
  p90_ms?: number;
  p99_ms?: number;
  max_ms?: number;
  tags_latest?: number;
  heap_used_bytes?: number;
  heap_free_bytes?: number;
  temp_c?: number;
  board?: string;
  chip?: string;
  fw?: string;
};

export type EspFirmwareProfile = {
  name: string;
  path: string;
  kind: "manifest" | "bin";
  chip: string | null;
  size: number;
  source: string;
};

export type EspCaptureRecord = {
  ts_ms: number;
  seq: number;
  port: string;
  serial: string | null;
  line: string;
};

export type EspSerialFault = {
  code: string;
  detail?: string;
  raw_line: string;
};

export type EspWatchSnapshot = {
  device: string;
  port: string;
  status: "watching" | "paused" | "stopped" | "error";
  paused_by_claim: boolean;
  reconnects: number;
  lines: EspCaptureRecord[];
  telemetry: EspTelemetrySummary | null;
  cfg?: Record<string, string> | null;
  frame?: Record<string, unknown> | null;
  fault_count?: number;
  latest_fault?: EspSerialFault | null;
  error: string | null;
};

export type EspBoardInfo = {
  chip: string;
  revision: string | null;
  crystal_freq?: string | null;
  crystal_frequency?: string | null;
  flash_size: string | null;
  features: string | null;
  mac: string | null;
  raw_output?: string;
};

export type EspFlashOutcome = {
  port: string;
  chip: string;
  offset_hex: string;
  image: string;
  output: string;
};

export type EspRecoverOutcome = {
  port: string;
  chip: string;
  offset_hex: string;
  image: string;
  erase_output: string;
  flash_output: string;
};

export type EspOpStatus = {
  op: string;
  kind: "probe" | "flash" | "recover";
  job: number;
  status: string;
  board?: EspBoardInfo;
  flash?: EspFlashOutcome;
  recover?: EspRecoverOutcome;
  error?: string;
  needs_manual_boot: boolean;
  retryable: boolean;
  updated_ms: number;
};

export type EspWatchSummary = {
  status: "watching" | "paused" | "stopped" | "error";
  paused_by_claim: boolean;
  lines: number;
  reconnects: number;
  fault_count?: number;
  latest_fault?: EspSerialFault | null;
};

export type EspDeviceView = {
  device: string;
  port: string;
  last_op?: EspOpStatus;
  watch?: EspWatchSummary;
};

export type EspFleetEntryResult = {
  image: string;
  chip: string;
  port: string;
  offset_hex: string;
  sha256: string;
  crc32c: string;
  ok: boolean;
  error: string | null;
  retryable: boolean;
  needs_manual_boot: boolean;
};

export type EspFleetReport = {
  product: string;
  manifest_path: string;
  manifest_sha256: string;
  sha256sums_verified: boolean;
  total: number;
  succeeded: number;
  failed: number;
  results: EspFleetEntryResult[];
};

export type EspFleetStatus = {
  op: string;
  job: number;
  status: string;
  devices: string[];
  report?: EspFleetReport;
  error?: string;
  needs_manual_boot: boolean;
  retryable: boolean;
  updated_ms: number;
};

export type EspFleetCaptureBoardSummary = {
  serial: string;
  bound_image: string | null;
  port: string;
  path: string;
  lines: number;
  reconnects: number;
  duration_ms: number;
  ok: boolean;
  error: string | null;
};

export type EspFleetCaptureSummary = {
  out_dir: string;
  boards: EspFleetCaptureBoardSummary[];
  total_lines: number;
  total_reconnects: number;
  ok: boolean;
};

export type EspCaptureStatus = {
  op: string;
  job: number;
  status: string;
  devices: string[];
  out_dir: string;
  summary?: EspFleetCaptureSummary;
  error?: string;
  updated_ms: number;
};

export type EspSoakBoardVerdict = {
  serial: string;
  port: string;
  path: string;
  lines: number;
  reconnects: number;
  duration_ms: number;
  observed_span_ms: number;
  max_gap_ms: number;
  pass: boolean;
  telemetry?: EspTelemetrySummary | null;
  failures?: string[];
};

export type EspSoakGateReport = {
  capture_dir: string;
  board_count: number;
  total_lines: number;
  pass: boolean;
  summary_failures?: string[];
  boards: EspSoakBoardVerdict[];
};

export type EspBenchTableRow = {
  serial: string;
  bound_image?: string | null;
  port: string;
  source: string;
  bench_samples: number;
  heartbeat_samples: number;
  lines: number;
  duration_ms: number;
  fps_avg?: number;
  fps_latest?: number;
  avg_ms?: number;
  p50_ms?: number;
  p90_ms?: number;
  p99_ms?: number;
  max_ms?: number;
  tags_latest?: number;
  tags_max?: number;
  heap_bytes?: number;
};

export type EspBenchTableReport = {
  format: string;
  version: number;
  capture_dir: string;
  board_count: number;
  total_lines: number;
  rows: EspBenchTableRow[];
};

export type EspBenchTableResult = {
  ok: boolean;
  format: string;
  table: EspBenchTableReport;
  rendered: string;
};

export type EspProofBundleFileEntry = {
  path: string;
  role: string;
  size_bytes: number;
  sha256: string;
};

export type EspProofBundleSummary = {
  format: string;
  version: number;
  pass: boolean;
  board_count: number;
  total_lines: number;
  total_resets: number;
  max_resets_limit?: number;
  min_fps_limit?: number;
  manifest_sha256?: string;
  failures?: string[];
  files: EspProofBundleFileEntry[];
};

export type EspProofBundleStatus = {
  out_dir: string;
  verified: boolean;
  summary: EspProofBundleSummary;
  updated_ms: number;
};

export type EspProofBundleListEntry = {
  name: string;
  path: string;
  modified_ms: number;
  verified: boolean;
  pass: boolean;
  device_count: number;
  total_lines: number;
  total_resets: number;
  file_count: number;
  aggregate_fps?: number;
  manifest_sha256?: string;
  error?: string;
};

export type EspProofBundleListReport = {
  format: string;
  version: number;
  dir: string;
  count: number;
  verified_pass_count: number;
  bundles: EspProofBundleListEntry[];
};

export type EspProofListResult = {
  ok: boolean;
  dir: string;
  list: EspProofBundleListReport;
};

export type EspProofVerifyResult = {
  ok: boolean;
  bundle_dir: string;
  verified: boolean;
  summary: EspProofBundleSummary;
};

export type EspFloatDelta = {
  baseline?: number;
  candidate?: number;
  delta?: number;
  delta_pct?: number;
};

export type EspIntDelta = {
  baseline?: number;
  candidate?: number;
  delta?: number;
};

export type EspProofDiffRow = {
  serial: string;
  bound_image?: string | null;
  baseline_port?: string | null;
  candidate_port?: string | null;
  status: string;
  pass: boolean;
  fps: EspFloatDelta;
  avg_ms: EspFloatDelta;
  p50_ms: EspFloatDelta;
  p90_ms: EspFloatDelta;
  p99_ms: EspFloatDelta;
  max_ms: EspFloatDelta;
  tags: EspIntDelta;
  heap_bytes: EspIntDelta;
  regressions?: string[];
};

export type EspProofDiffReport = {
  format: string;
  version: number;
  pass: boolean;
  baseline_dir: string;
  candidate_dir: string;
  baseline_verified: boolean;
  candidate_verified: boolean;
  baseline_pass: boolean;
  candidate_pass: boolean;
  baseline_resets: number;
  candidate_resets: number;
  baseline_manifest_sha256?: string;
  candidate_manifest_sha256?: string;
  max_fps_drop_pct?: number;
  max_p99_growth_pct?: number;
  matched_count: number;
  baseline_only_count: number;
  candidate_only_count: number;
  regressions?: string[];
  rows: EspProofDiffRow[];
};

export type EspProofDiffResult = {
  ok: boolean;
  format: string;
  diff: EspProofDiffReport;
  rendered: string;
};

export type EspGaiaHardwareProof = {
  format: string;
  version: number;
  pass: boolean;
  verified: boolean;
  bundle_dir: string;
  proof_summary_sha256: string;
  manifest_sha256?: string;
  device_count: number;
  passed_device_count: number;
  total_lines: number;
  total_resets: number;
  aggregate_fps?: number;
  sha256_checksums: Record<string, string>;
  failures?: string[];
};

export type EspGaiaExportResult = {
  ok: boolean;
  out_file: string;
  gaia_proof: EspGaiaHardwareProof;
};

export type EspProofHtmlReportMeta = {
  bundle_dir: string;
  out_file: string;
  pass: boolean;
  verified: boolean;
  diagnostics_severity?: EspDiagnosticsSeverity;
  board_count: number;
  file_count: number;
  size_bytes: number;
  sha256: string;
};

export type EspProofHtmlReportResult = {
  ok: boolean;
  out_file: string;
  report: EspProofHtmlReportMeta;
};

export type EspProofArchiveReport = {
  bundle_dir: string;
  out_file: string;
  pass: boolean;
  verified: boolean;
  include_report: boolean;
  include_gaia: boolean;
  entry_count: number;
  size_bytes: number;
  sha256: string;
  entries: string[];
};

export type EspProofArchiveResult = {
  ok: boolean;
  out_file: string;
  archive: EspProofArchiveReport;
};

export type EspProofArchiveVerification = {
  archive_path: string;
  verified: boolean;
  pass: boolean;
  entry_count: number;
  size_bytes: number;
  sha256: string;
  has_report: boolean;
  has_gaia: boolean;
  summary: EspProofBundleSummary;
};

export type EspProofArchiveVerifyResult = {
  ok: boolean;
  archive: EspProofArchiveVerification;
};

export type EspProofArchiveExtraction = {
  archive_path: string;
  out_dir: string;
  verified: boolean;
  pass: boolean;
  extracted_count: number;
  archive_sha256: string;
  has_report: boolean;
  has_gaia: boolean;
  summary: EspProofBundleSummary;
};

export type EspProofArchiveExtractResult = {
  ok: boolean;
  extraction: EspProofArchiveExtraction;
};

export type EspDiagnosticsSeverity = "ok" | "warn" | "fail";

export type EspDiagnosticsFinding = {
  severity: EspDiagnosticsSeverity;
  category: string;
  message: string;
  line_seq?: number;
};

export type EspDiagnosticsBoardReport = {
  serial: string;
  bound_image?: string | null;
  port: string;
  path: string;
  severity: EspDiagnosticsSeverity;
  lines: number;
  reconnects: number;
  reset_count: number;
  underrun_events: number;
  drop_events: number;
  peak_die_c?: number;
  heap_samples: number;
  first_heap_bytes?: number;
  last_heap_bytes?: number;
  heap_drop_bytes?: number;
  heap_sustained_drop: boolean;
  fps_avg?: number;
  avg_ms?: number;
  p50_ms?: number;
  p90_ms?: number;
  p99_ms?: number;
  max_ms?: number;
  findings?: EspDiagnosticsFinding[];
};

export type EspDiagnosticsReport = {
  format: string;
  version: number;
  severity: EspDiagnosticsSeverity;
  capture_dir: string;
  board_count: number;
  total_lines: number;
  warn_count: number;
  fail_count: number;
  max_die_c?: number;
  max_heap_drop_bytes?: number;
  max_p99_ms?: number;
  boards: EspDiagnosticsBoardReport[];
};

export type EspDiagnosticsResult = {
  ok: boolean;
  report: EspDiagnosticsReport;
};

export type EspUiTunnelTransport =
  | {
      kind: "serial";
      path: string;
      baud: number;
      serial?: string | null;
      vid_pid?: string | null;
    }
  | {
      kind: "unix_socket";
      path: string;
    };

export type EspUiTunnelStatus = {
  id: string;
  label: string;
  transport: EspUiTunnelTransport;
  listen_addr: string;
  url: string;
  running: boolean;
  frames_ok: number;
  crc_errors: number;
  bytes_tx: number;
  bytes_rx: number;
  active_streams: number;
  total_streams: number;
  rtt_ms: number | null;
  pings_sent: number;
  pongs_received: number;
  last_error: string | null;
};

export type EspUiTunnelStartResult = {
  ok: boolean;
  tunnel: EspUiTunnelStatus;
};

export type EspUiTunnelStopResult = {
  ok: boolean;
  id: string;
  stopped: boolean;
  tunnel: EspUiTunnelStatus | null;
};

export type EspUiTunnelListResult = {
  ok: boolean;
  tunnels: EspUiTunnelStatus[];
};

export type EspUiProbeStatus = {
  id: string;
  transport: EspUiTunnelTransport;
  responsive: boolean;
  rtt_ms: number | null;
  frames_ok: number;
  crc_errors: number;
  detail?: string;
  updated_ms: number;
};

export type EspUiProbeResult = {
  ok: boolean;
  responsive: boolean;
  rtt_ms: number | null;
  frames_ok: number;
  crc_errors: number;
  detail?: string;
  probe: EspUiProbeStatus;
};

export type EspDirectUiTarget = {
  id: string;
  label: string;
  url: string;
  host: string;
  port: number;
  added_ms: number;
};

export type EspDirectUiTargetResult = {
  ok: boolean;
  target: EspDirectUiTarget;
};

export type EspDirectUiTargetRemoveResult = {
  ok: boolean;
  id: string;
  removed: boolean;
};

export type EspDiscoveredUiEndpoint = {
  url: string;
  host: string;
  port: number;
  source: string;
  interface?: string | null;
  driver?: string | null;
  rtt_ms: number;
  http_status: number;
  service?: string | null;
  version?: string | null;
  runtime?: string | null;
  is_mcu_runtime: boolean;
  health_status?: string | null;
  fault?: string | null;
  fault_detail?: string | null;
};

export type EspUiNetDiscoverReport = {
  interfaces_scanned: number;
  candidates_probed: number;
  endpoints: EspDiscoveredUiEndpoint[];
};

export type EspUiNetDiscoverResult = {
  ok: boolean;
  report: EspUiNetDiscoverReport;
};

export type EspUiProbeAllResult = {
  ok: boolean;
  probed: number;
  responsive_count: number;
  skipped_busy: number;
  results: EspUiProbeStatus[];
};

export type EspDeviceMetricsSnapshot = {
  url: string;
  ok: boolean;
  rtt_ms: number;
  fps?: number;
  det_avg_us?: number;
  det_p50_us?: number;
  det_p90_us?: number;
  det_p99_us?: number;
  det_max_us?: number;
  loop_avg_us?: number;
  loop_p50_us?: number;
  loop_p90_us?: number;
  loop_p99_us?: number;
  loop_max_us?: number;
  cpu_percent?: number;
  temp_c?: number;
  tags_detected?: number;
  uptime_s?: number;
  runtime?: string;
  is_mcu_runtime: boolean;
  health_status?: string;
  fault?: string;
  fault_detail?: string;
  error?: string;
};

export type EspUiFleetSnapshotResult = {
  ok: boolean;
  count: number;
  metrics: Record<string, EspDeviceMetricsSnapshot>;
};

export type EspUiFleetReportBoard = {
  key: string;
  label: string;
  link_kind: string;
  url?: string;
  tunnel?: EspUiTunnelStatus;
  metrics?: EspDeviceMetricsSnapshot;
  serial_faults?: {
    count: number;
    latest?: EspSerialFault;
  };
  faulted: boolean;
  active_fault?: string;
  active_fault_detail?: string;
};

export type EspUiFleetReport = {
  format: string;
  version: number;
  board_count: number;
  healthy_count: number;
  faulted_count: number;
  pass: boolean;
  boards: EspUiFleetReportBoard[];
};

export type EspUiFleetReportResult = {
  ok: boolean;
  report: EspUiFleetReport;
  markdown: string;
  out_file?: string | null;
};

export type EspDeviceControlResult = {
  url: string;
  ok: boolean;
  rtt_ms: number;
  camera_id?: string;
  camera_status?: number;
  pipeline_id?: string;
  pipeline_status?: number;
  error?: string;
};

export type EspUiFleetControlResult = {
  ok: boolean;
  total: number;
  succeeded: number;
  failed: number;
  results: Record<string, EspDeviceControlResult>;
};

export type EspCameraCalibrationPayload = {
  width: number;
  height: number;
  fx: number;
  fy: number;
  cx: number;
  cy: number;
};

export type EspDeviceCalibrationResult = {
  url: string;
  ok: boolean;
  rtt_ms: number;
  camera_id?: string;
  status?: number;
  error?: string;
};

export type EspUiFleetCalibrationResult = {
  ok: boolean;
  calibration: EspCameraCalibrationPayload;
  total: number;
  succeeded: number;
  failed: number;
  results: Record<string, EspDeviceCalibrationResult>;
};

export type EspDeviceCalibrationRead = {
  url: string;
  camera_id?: string;
  width?: number;
  height?: number;
  fx?: number;
  fy?: number;
  cx?: number;
  cy?: number;
  hfov_deg?: number;
  ok: boolean;
  error?: string;
};

export type EspUiFleetCalibrationReadResult = {
  ok: boolean;
  total: number;
  succeeded: number;
  failed: number;
  results: Record<string, EspDeviceCalibrationRead>;
};

export type EspDeviceBenchConfig = {
  samples: number;
  interval_ms: number;
  timeout_ms: number;
  max_frame_ms?: number;
};

export type EspDeviceBenchSummary = {
  url: string;
  samples_requested: number;
  samples_ok: number;
  faulted_samples: number;
  passed: boolean;
  max_frame_ms_ceiling?: number;
  det_avg_us?: number;
  det_p50_us?: number;
  det_p90_us?: number;
  det_p99_us?: number;
  det_max_us?: number;
  det_avg_ms?: number;
  det_p50_ms?: number;
  det_p90_ms?: number;
  det_p99_ms?: number;
  det_max_ms?: number;
  spike_ratio?: number;
  floor_fps?: number;
  avg_fps?: number;
  max_tags?: number;
  max_temp_c?: number;
  runtime?: string;
  last_fault?: string;
  failure_reason?: string;
};

export type EspUiFleetBenchResult = {
  ok: boolean;
  format: string;
  version: number;
  config: EspDeviceBenchConfig;
  total: number;
  passed: number;
  failed: number;
  results: Record<string, EspDeviceBenchSummary>;
};

export type EspDeviceSnapshotEntry = {
  url: string;
  ok: boolean;
  camera_id?: string;
  jpeg_bytes?: number;
  jpeg_sha256?: string;
  jpeg_data_url?: string;
  rtt_ms?: number;
  tags_detected?: number;
  fps?: number;
  det_max_ms?: number;
  fault?: string | null;
  fault_detail?: string | null;
  jpg_path?: string | null;
  json_path?: string | null;
  error?: string;
};

export type EspUiFleetCaptureSnapshotResult = {
  ok: boolean;
  format: string;
  version: number;
  total: number;
  succeeded: number;
  failed: number;
  out_dir?: string | null;
  results: Record<string, EspDeviceSnapshotEntry>;
};

export type EspDeviceUiSmokeResult = {
  url: string;
  passed: boolean;
  index_ok: boolean;
  index_bytes: number;
  index_gzip: boolean;
  browser_hdr_bytes: number;
  browser_hdr_rtt_ms: number;
  api_ok_count: number;
  api_total: number;
  preview_ok: boolean;
  preview_jpeg_bytes?: number;
  concurrent_4_ok: boolean;
  camera_id?: string;
  fault?: string | null;
  fault_detail?: string | null;
  failures?: string[];
};

export type EspUiFleetSmokeResult = {
  ok: boolean;
  format: string;
  version: number;
  total: number;
  passed: number;
  failed: number;
  results: Record<string, EspDeviceUiSmokeResult>;
};

export type EspDeviceWatchTick = {
  url: string;
  device?: string;
  fps?: number;
  det_p50_ms?: number;
  det_max_ms?: number;
  tags_detected?: number;
  tag_ids?: number[];
  temp_c?: number;
  fault?: string | null;
  fault_detail?: string | null;
  max_breached: boolean;
  ok: boolean;
  error?: string;
};

export type EspUiFleetWatchTickResult = {
  ok: boolean;
  format: string;
  version: number;
  total: number;
  ok_count: number;
  fault_count: number;
  max_breach_count: number;
  max_frame_ms?: number | null;
  ticks: Record<string, EspDeviceWatchTick>;
};

export type EspRecordCaptureConfig = {
  frames: number;
  interval_ms: number;
  timeout_ms: number;
  max_skew_pct?: number;
  max_jitter_px?: number;
  max_pose_flips?: number;
};

export type EspCornerJitterStats = {
  samples: number;
  avg_px: number;
  p50_px: number;
  p90_px: number;
  p99_px: number;
  max_px: number;
};

export type EspOppSideSkewStats = {
  samples: number;
  avg_pct: number;
  p90_pct: number;
  max_pct: number;
};

export type EspRecordedSequenceSummary = {
  format: string;
  version: number;
  url: string;
  frames_requested: number;
  frames_ok: number;
  unique_tag_ids: number[];
  total_detections: number;
  corner_jitter_px?: EspCornerJitterStats;
  opp_side_skew_pct?: EspOppSideSkewStats;
  pose_flip_count: number;
  pose_pairs_checked: number;
  jpeg_bytes?: number;
  passed: boolean;
  failures?: string[];
};

export type EspUiFleetRecordResult = {
  ok: boolean;
  format: string;
  version: number;
  config: EspRecordCaptureConfig;
  out_dir?: string | null;
  total: number;
  passed: number;
  failed: number;
  results: Record<string, EspRecordedSequenceSummary>;
};

export type EspTopic = {
  devices: Record<string, EspDeviceView>;
  fleet: EspFleetStatus | null;
  capture: EspCaptureStatus | null;
  soak_gate: EspSoakGateReport | null;
  proof_bundle: EspProofBundleStatus | null;
  diagnostics: EspDiagnosticsReport | null;
  tunnels?: EspUiTunnelStatus[];
  ui_probes?: Record<string, EspUiProbeStatus>;
  ui_targets?: EspDirectUiTarget[];
  ui_metrics?: Record<string, EspDeviceMetricsSnapshot>;
  ui_net_discover?: EspUiNetDiscoverReport | null;
};

export type EspFleetPlanEntry = {
  image: string;
  chip: string | null;
  status: "matched" | "ambiguous" | "unmatched";
  reason: string;
  port: EspPort | null;
};

export type EspFleetPlan = {
  product: string;
  image_count: number;
  matched_count: number;
  ambiguous_count: number;
  unmatched_count: number;
  ready: boolean;
  sha256sums_verified: boolean;
  entries: EspFleetPlanEntry[];
};

export type EspFleetVerifyResult = {
  ready: boolean;
  plan: EspFleetPlan;
};

export type EspReleaseSealLeafStatus = {
  leaf_index: number;
  logical_name: string;
  byte_len: number;
  sha256: string;
  leaf_hash_sha256: string;
  proof_depth: number;
  ok: boolean;
};

export type EspReleaseSealVerification = {
  format: string;
  version: number;
  pass: boolean;
  verified: boolean;
  all_proofs_verified: boolean;
  release_version: string;
  git_rev: string;
  leaf_count: number;
  tree_depth: number;
  total_bytes: number;
  merkle_root_sha256: string;
  seal_sha256: string;
  leaves: EspReleaseSealLeafStatus[];
};

export type EspDmcaPreflightInfo = {
  artifact: string;
  width: number;
  height: number;
  fx: number;
  fy: number;
  cx: number;
  cy: number;
  hfov_deg: number;
  crc32c: string;
};

export type EspDmbhPreflightInfo = {
  artifact: string;
  seq: number;
  active_slot: string;
  state: string;
  boot_attempts: number;
  max_boot_attempts: number;
  last_reset_reason: string;
  rollback_count: number;
  confirmed_image_crc32c: string;
  pending_image_crc32c: string;
  stable_frames_required: number;
  blob_crc32c: string;
};

export type EspGspdPreflightInfo = {
  artifact: string;
  wire_version: number;
  sector_size: number;
  total_sectors: number;
  base_size_bytes: number;
  target_size_bytes: number;
  base_sha256: string;
  target_sha256: string;
  base_crc32c: string;
  target_crc32c: string;
  modified_sectors: number;
  unchanged_sectors: number;
  erased_sectors: number;
  header_crc32c: string;
  payload_crc32c: string;
  patch_size_bytes: number;
};

export type EspReleasePreflightReport = {
  format: string;
  version: number;
  pass: boolean;
  verified: boolean;
  seal: EspReleaseSealVerification;
  dmca?: EspDmcaPreflightInfo;
  dmbh?: EspDmbhPreflightInfo;
  gspd?: EspGspdPreflightInfo;
};

export type EspReleasePreflightResult = {
  ok: boolean;
  format: string;
  version: number;
  preflight: EspReleasePreflightReport;
  table: string;
};

export type EspUiDoctorCheck = {
  name: string;
  passed: boolean;
  summary: string;
  reasons?: string[];
};

export type EspUiDoctorTelemetry = {
  fps?: number;
  det_avg_ms?: number;
  det_p50_ms?: number;
  det_p90_ms?: number;
  det_p99_ms?: number;
  det_max_ms?: number;
  loop_avg_ms?: number;
  loop_p50_ms?: number;
  loop_p90_ms?: number;
  loop_p99_ms?: number;
  loop_max_ms?: number;
  temp_c?: number;
  runtime?: string;
  fault?: string;
};

export type EspUiDoctorReport = {
  format: string;
  version: number;
  url: string;
  passed: boolean;
  checks: EspUiDoctorCheck[];
  telemetry?: EspUiDoctorTelemetry;
  smoke: EspDeviceUiSmokeResult;
  calibration: EspDeviceCalibrationRead;
  distortion?: number[];
  record: EspRecordedSequenceSummary;
  failures?: string[];
};

export type EspUiDoctorResult = {
  ok: boolean;
  format: string;
  version: number;
  total: number;
  passed: number;
  failed: number;
  results: Record<string, EspUiDoctorReport>;
  markdown: string;
};

export type EspUiExportGatesResult = {
  ok: boolean;
  format: string;
  version: number;
  out_dir: string;
  link_health_path: string;
  quad_stability_path: string;
  frame_budget_path: string;
  optics_path: string;
  clock_sync_path: string;
  ota_rollout_path: string;
  watchdog_path: string;
  thermal_power_path: string;
  nvram_health_path: string;
  alert_gate_path: string;
  calib_session_path: string;
  power_rails_path: string;
  fleet_peers_path: string;
  stage_profiler_path: string;
  frame_pacer_path: string;
  memory_headroom_path: string;
  exposure_path: string;
  max_latency_sla_path: string;
  core_balance_path: string;
  health_rollup_path: string;
  dma_contention_path: string;
  work_scheduler_path: string;
  fleet_beacons_path: string;
  vision_compliance_path: string;
  vision_budget_path: string;
  camera_integrity_path: string;
  relay_link_path: string;
  display_health_path: string;
  media_receipt_path: string;
  node_executive_path: string;
  fleet_executive_path: string;
  ops_health_path: string;
  reliability_path: string;
  peripherals_health_path: string;
  full_node_health_path: string;
  full_fleet_health_path: string;
  vision_pacing_path: string;
  compute_efficiency_path: string;
  exported_files: string[];
  transport: string;
  total: number;
  passed: number;
  failed: number;
};

export type EspUiMetricDelta = {
  before: number;
  after: number;
  delta: number;
  delta_pct?: number;
};

export type EspUiIntDelta = {
  before: number;
  after: number;
  delta: number;
};

export type EspUiBenchDiffRow = {
  board: string;
  verdict: string;
  passed: boolean;
  fps?: EspUiMetricDelta;
  det_avg_ms?: EspUiMetricDelta;
  det_p50_ms?: EspUiMetricDelta;
  det_p90_ms?: EspUiMetricDelta;
  det_p99_ms?: EspUiMetricDelta;
  det_max_ms?: EspUiMetricDelta;
  loop_avg_ms?: EspUiMetricDelta;
  loop_p50_ms?: EspUiMetricDelta;
  loop_p90_ms?: EspUiMetricDelta;
  loop_p99_ms?: EspUiMetricDelta;
  loop_max_ms?: EspUiMetricDelta;
  jitter_p50_px?: EspUiMetricDelta;
  jitter_max_px?: EspUiMetricDelta;
  skew_max_pct?: EspUiMetricDelta;
  pose_flips?: EspUiIntDelta;
  browser_hdr_rtt_ms?: EspUiMetricDelta;
  regressions?: string[];
};

export type EspUiBenchDiffReport = {
  format: string;
  version: number;
  verdict: string;
  passed: boolean;
  total_boards: number;
  passed_boards: number;
  regressed_boards: number;
  rows: EspUiBenchDiffRow[];
  regressions?: string[];
};

export type EspUiBenchDiffResult = {
  ok: boolean;
  verdict: string;
  report: EspUiBenchDiffReport;
  markdown: string;
};

export type EspUiSoakQuantiles = {
  avg: number;
  p50: number;
  p90: number;
  p99: number;
  max: number;
};

export type EspUiSoakBoardReport = {
  label: string;
  url: string;
  passed: boolean;
  verdict: string;
  samples_total: number;
  samples_ok: number;
  samples_error: number;
  fault_ticks: number;
  elapsed_ms: number;
  fps?: EspUiSoakQuantiles;
  det_ms?: EspUiSoakQuantiles;
  loop_ms?: EspUiSoakQuantiles;
  temp_c?: EspUiSoakQuantiles;
  mem_start_kb?: number;
  mem_end_kb?: number;
  mem_floor_kb?: number;
  mem_drop_kb?: number;
  last_fault?: string;
  failures?: string[];
};

export type EspUiSoakReport = {
  format: string;
  version: number;
  passed: boolean;
  verdict: string;
  total: number;
  passed_boards: number;
  failed_boards: number;
  boards: EspUiSoakBoardReport[];
  failures?: string[];
};

export type EspUiSoakResult = {
  ok: boolean;
  verdict: string;
  report: EspUiSoakReport;
  markdown: string;
};

export type EspUiAlertSeverity = "fatal" | "critical" | "warning" | "info";

export type EspUiAlertItem = {
  board: string;
  url: string;
  severity: EspUiAlertSeverity;
  subsystem: string;
  code: string;
  message: string;
};

export type EspUiAlertsBoardSummary = {
  board: string;
  url: string;
  reachable: boolean;
  passed: boolean;
  verdict: string;
  fatal_count: number;
  critical_count: number;
  warning_count: number;
  info_count: number;
  alerts?: EspUiAlertItem[];
};

export type EspUiAlertsReport = {
  format: string;
  version: number;
  passed: boolean;
  verdict: string;
  total_boards: number;
  passed_boards: number;
  failed_boards: number;
  fatal_count: number;
  critical_count: number;
  warning_count: number;
  info_count: number;
  boards: EspUiAlertsBoardSummary[];
  alerts: EspUiAlertItem[];
};

export type EspUiAlertsResult = {
  ok: boolean;
  verdict: string;
  report: EspUiAlertsReport;
  markdown: string;
};

export type EspUiCalibSolvedSummary = {
  width: number;
  height: number;
  fx: number;
  fy: number;
  cx: number;
  cy: number;
  k1: number;
  k2: number;
  p1: number;
  p2: number;
  k3: number;
  reprojection_rms_px?: number;
  reprojection_max_px?: number;
};

export type EspUiCalibSessionReport = {
  format: string;
  version: number;
  url: string;
  camera_id: string;
  action: "status" | "start" | "reset";
  session_supported: boolean;
  state: string;
  grid_cols: number;
  grid_rows: number;
  grid_mask: number;
  cells_covered: number;
  cells_total: number;
  accepted_shots: number;
  target_shots: number;
  rejected_shots: number;
  progress_pct: number;
  scale_mask: number;
  tilt_mask: number;
  scale_diversity_ok: boolean;
  tilt_diversity_ok: boolean;
  ready_to_solve: boolean;
  converged: boolean;
  solved?: EspUiCalibSolvedSummary;
};

export type EspUiCalibSessionResult = {
  ok: boolean;
  report: EspUiCalibSessionReport;
  markdown: string;
};

export type EspUiPowerRailHealth =
  | "nominal"
  | "undervolt_warn"
  | "overcurrent"
  | "overvolt"
  | "brownout";

export type EspUiPowerRailsSource = "measured" | "synthesized";

export type EspUiPowerRailWindowMw = {
  avg: number;
  p50: number;
  p90: number;
  p99: number;
  max: number;
};

export type EspUiPowerRailEntry = {
  name: string;
  critical: boolean;
  nominal_mv: number;
  lowest_mv: number;
  peak_mv: number;
  undervolt_floor_mv: number;
  overvolt_ceiling_mv: number;
  power_mw: EspUiPowerRailWindowMw;
  health: EspUiPowerRailHealth;
};

export type EspUiPowerRailsBoardSummary = {
  board: string;
  url: string;
  reachable: boolean;
  source: EspUiPowerRailsSource;
  measured: boolean;
  passed: boolean;
  verdict: string;
  total_power_mw: number;
  poe_class_budget_mw: number;
  poe_utilization_permille: number;
  poe_utilization_pct: number;
  faulted_rail_mask: number;
  brownout_imminent: boolean;
  brownout_events: number;
  worst_health: EspUiPowerRailHealth;
  rail_count: number;
  faulted_rail_count: number;
  rails: EspUiPowerRailEntry[];
};

export type EspUiPowerRailsReport = {
  format: string;
  version: number;
  passed: boolean;
  verdict: string;
  total_boards: number;
  passed_boards: number;
  failed_boards: number;
  measured_boards: number;
  synthesized_boards: number;
  total_rails: number;
  total_faulted_rails: number;
  total_brownout_events: number;
  worst_poe_utilization_permille: number;
  worst_poe_utilization_pct: number;
  worst_health: EspUiPowerRailHealth;
  boards: EspUiPowerRailsBoardSummary[];
};

export type EspUiPowerRailsResult = {
  ok: boolean;
  verdict: string;
  report: EspUiPowerRailsReport;
  markdown: string;
};

export type EspUiStageProfilerSource = "measured" | "spike_logs" | "synthesized";

export type EspUiStageWindowUs = {
  avg_us: number;
  p50_us: number;
  p90_us: number;
  p99_us: number;
  max_us: number;
  lifetime_max_us: number;
};

export type EspUiStageProfileEntry = {
  tag: string;
  avg_us: number;
  p50_us: number;
  p90_us: number;
  p99_us: number;
  max_us: number;
  lifetime_max_us: number;
};

export type EspUiWorstFrameStageSample = {
  tag: string;
  us: number;
};

export type EspUiWorstFrameProfile = {
  frame_idx: number;
  total_us: number;
  dominant_stage: string;
  dominant_stage_us: number;
  dominant_share_permille: number;
  unaccounted_us: number;
  stage_us: EspUiWorstFrameStageSample[];
};

export type EspUiStageProfilerBoardSummary = {
  board: string;
  url: string;
  reachable: boolean;
  source: EspUiStageProfilerSource;
  measured: boolean;
  passed: boolean;
  verdict: string;
  total: EspUiStageWindowUs;
  spike_threshold_us: number;
  spike_count: number;
  stage_count: number;
  stages: EspUiStageProfileEntry[];
  worst_frame: EspUiWorstFrameProfile;
  spike_log_lines_parsed: number;
};

export type EspUiStageProfilerReport = {
  format: string;
  version: number;
  passed: boolean;
  verdict: string;
  total_boards: number;
  passed_boards: number;
  failed_boards: number;
  measured_boards: number;
  spike_log_boards: number;
  synthesized_boards: number;
  total_spike_count: number;
  worst_total_p99_us: number;
  worst_total_max_us: number;
  worst_lifetime_max_us: number;
  worst_unaccounted_us: number;
  worst_dominant_stage: string;
  worst_dominant_stage_us: number;
  worst_dominant_share_permille: number;
  boards: EspUiStageProfilerBoardSummary[];
};

export type EspUiStageProfilerResult = {
  ok: boolean;
  verdict: string;
  report: EspUiStageProfilerReport;
  markdown: string;
};

export type EspUiFramePacerSource = "measured" | "derived";

export type EspUiFramePacingVerdict = "locked" | "jittery" | "slipping" | "stalled";

export type EspUiFramePacerBoardSummary = {
  board: string;
  url: string;
  reachable: boolean;
  source: EspUiFramePacerSource;
  measured: boolean;
  passed: boolean;
  verdict: string;
  nominal_period_us: number;
  frames: number;
  on_time_frames: number;
  jitter_frames: number;
  single_slip_frames: number;
  double_slip_frames: number;
  severe_slip_frames: number;
  vsync_timeout_count: number;
  underrun_count: number;
  on_time_permille: number;
  pacing_verdict: EspUiFramePacingVerdict;
  frame_period_us: EspUiStageWindowUs;
  capture_wait_us: EspUiStageWindowUs;
  display_vsync_us: EspUiStageWindowUs;
};

export type EspUiFramePacerReport = {
  format: string;
  version: number;
  passed: boolean;
  verdict: string;
  total_boards: number;
  passed_boards: number;
  failed_boards: number;
  measured_boards: number;
  derived_boards: number;
  worst_pacing_verdict: EspUiFramePacingVerdict;
  floor_on_time_permille: number;
  total_single_slip_frames: number;
  total_double_slip_frames: number;
  total_severe_slip_frames: number;
  total_vsync_timeout_count: number;
  total_underrun_count: number;
  worst_frame_period_p99_us: number;
  worst_frame_period_max_us: number;
  boards: EspUiFramePacerBoardSummary[];
};

export type EspUiFramePacerResult = {
  ok: boolean;
  verdict: string;
  report: EspUiFramePacerReport;
  markdown: string;
};

export type EspUiMemoryHeadroomSource = "measured" | "derived";

export type EspUiMemoryHealth = "nominal" | "tight" | "critical" | "exhausted";

export type EspUiMemoryUsageWindow = {
  avg: number;
  p50: number;
  p90: number;
  p99: number;
  max: number;
  lifetime_max: number;
};

export type EspUiMemoryHeapRegion = {
  present: boolean;
  total_bytes: number;
  used_bytes: number;
  free_bytes: number;
  largest_free_bytes: number;
  util_permille: number;
  window_max_util_permille: number;
  frag_permille: number;
  window_max_frag_permille: number;
  used_kb: EspUiMemoryUsageWindow;
};

export type EspUiMemoryCoreStack = {
  core: number;
  total_bytes: number;
  used_bytes: number;
  util_permille: number;
  lifetime_peak_bytes: number;
};

export type EspUiMemoryStackSummary = {
  util_permille: number;
  window_max_util_permille: number;
  cores: EspUiMemoryCoreStack[];
  peak_bytes: EspUiMemoryUsageWindow;
};

export type EspUiMemoryHeadroomBoardSummary = {
  board: string;
  url: string;
  reachable: boolean;
  source: EspUiMemoryHeadroomSource;
  measured: boolean;
  passed: boolean;
  verdict: string;
  health: EspUiMemoryHealth;
  samples: number;
  oom_events: number;
  lifetime_oom_events: number;
  sram: EspUiMemoryHeapRegion;
  psram: EspUiMemoryHeapRegion;
  stack: EspUiMemoryStackSummary;
};

export type EspUiMemoryHeadroomReport = {
  format: string;
  version: number;
  passed: boolean;
  verdict: string;
  total_boards: number;
  passed_boards: number;
  failed_boards: number;
  measured_boards: number;
  derived_boards: number;
  psram_present_boards: number;
  zero_psram_boards: number;
  worst_health: EspUiMemoryHealth;
  worst_sram_util_permille: number;
  worst_psram_util_permille: number;
  worst_stack_util_permille: number;
  worst_heap_frag_permille: number;
  total_oom_events: number;
  total_lifetime_oom_events: number;
  boards: EspUiMemoryHeadroomBoardSummary[];
};

export type EspUiMemoryHeadroomResult = {
  ok: boolean;
  verdict: string;
  report: EspUiMemoryHeadroomReport;
  markdown: string;
};

export type EspUiExposureSource = "measured" | "derived";

export type EspUiExposureHealth =
  | "nominal"
  | "dim_high_gain"
  | "clipped"
  | "budget_limited"
  | "faulted";

export type EspUiExposureDistWindow = {
  samples: number;
  avg: number;
  p50: number;
  p90: number;
  p99: number;
  max: number;
  lifetime_max: number;
};

export type EspUiExposureLastSample = {
  exposure_us: number;
  gain_q8: number;
  mean_luma: number;
  dark_permille: number;
  bright_permille: number;
  frame_budget_us: number;
};

export type EspUiExposureCounts = {
  frames: number;
  budget_exceeded_frames: number;
  clipped_frames: number;
  saturated_gain_frames: number;
  underexposed_frames: number;
  fault_frames: number;
  budget_exceeded_permille: number;
  clipped_permille: number;
  saturated_gain_permille: number;
};

export type EspUiExposureBoardSummary = {
  board: string;
  url: string;
  camera_id: string;
  reachable: boolean;
  source: EspUiExposureSource;
  measured: boolean;
  passed: boolean;
  verdict: string;
  ae_state: string;
  health: EspUiExposureHealth;
  driver_fault: boolean;
  window_samples: number;
  windows_completed: number;
  last: EspUiExposureLastSample;
  window: EspUiExposureCounts;
  lifetime: EspUiExposureCounts;
  exposure_us: EspUiExposureDistWindow;
  gain_q8: EspUiExposureDistWindow;
  mean_luma: EspUiExposureDistWindow;
};

export type EspUiExposureReport = {
  format: string;
  version: number;
  passed: boolean;
  verdict: string;
  total_boards: number;
  passed_boards: number;
  failed_boards: number;
  measured_boards: number;
  derived_boards: number;
  worst_health: EspUiExposureHealth;
  any_driver_fault: boolean;
  total_frames: number;
  total_budget_exceeded_frames: number;
  total_clipped_frames: number;
  total_saturated_gain_frames: number;
  total_underexposed_frames: number;
  total_fault_frames: number;
  worst_exposure_p99_us: number;
  worst_exposure_max_us: number;
  worst_gain_q8_max: number;
  worst_mean_luma_max: number;
  boards: EspUiExposureBoardSummary[];
};

export type EspUiExposureResult = {
  ok: boolean;
  verdict: string;
  report: EspUiExposureReport;
  markdown: string;
};

export type EspUiMaxLatencySlaSource = "measured" | "derived";

export type EspUiLatencySlaVerdict =
  | "compliant"
  | "margin_tight"
  | "breached"
  | "chronic_breach";

export type EspUiLatencySlaAction =
  | "none"
  | "defer_telemetry"
  | "skip_preview"
  | "shed_auxiliary"
  | "step_down_mode";

export type EspUiLatencySlaStage = {
  idx: number;
  tag: string;
  max_budget_us: number;
  window_max_us: number;
  lifetime_max_us: number;
  breach_count: number;
  lifetime_breach_count: number;
  consecutive_breach_streak: number;
  worst_breach_excess_us: number;
};

export type EspUiMaxLatencySlaBoardSummary = {
  board: string;
  url: string;
  reachable: boolean;
  source: EspUiMaxLatencySlaSource;
  measured: boolean;
  passed: boolean;
  verdict: string;
  sla_verdict: EspUiLatencySlaVerdict;
  recommended_action: EspUiLatencySlaAction;
  loop_max_budget_us: number;
  window_samples: number;
  windows_completed: number;
  compliance_permille: number;
  lifetime_compliance_permille: number;
  frames: number;
  breach_frames: number;
  lifetime_frames: number;
  lifetime_breach_frames: number;
  loop_window_max_us: number;
  loop_lifetime_max_us: number;
  loop_worst_excess_us: number;
  max_breach_streak: number;
  clean_streak: number;
  worst_offender_idx?: number;
  worst_offender_stage: string;
  stages: EspUiLatencySlaStage[];
};

export type EspUiMaxLatencySlaReport = {
  format: string;
  version: number;
  passed: boolean;
  verdict: string;
  loop_max_budget_us: number;
  total_boards: number;
  passed_boards: number;
  failed_boards: number;
  measured_boards: number;
  derived_boards: number;
  worst_sla_verdict: EspUiLatencySlaVerdict;
  worst_recommended_action: EspUiLatencySlaAction;
  floor_compliance_permille: number;
  floor_lifetime_compliance_permille: number;
  total_frames: number;
  total_breach_frames: number;
  total_stage_breach_count: number;
  worst_consecutive_breach_streak: number;
  worst_loop_window_max_us: number;
  worst_loop_excess_us: number;
  worst_stage_excess_us: number;
  boards: EspUiMaxLatencySlaBoardSummary[];
};

export type EspUiMaxLatencySlaResult = {
  ok: boolean;
  verdict: string;
  report: EspUiMaxLatencySlaReport;
  markdown: string;
};

export type EspUiCoreBalanceSource = "measured" | "derived";

export type EspUiCoreBalanceHealth =
  | "balanced"
  | "skewed"
  | "starved"
  | "saturated";

export type EspUiCoreBalanceDistWindow = {
  samples: number;
  avg: number;
  p50: number;
  p90: number;
  p99: number;
  max: number;
  lifetime_max: number;
};

export type EspUiCoreBalanceCounts = {
  frames: number;
  saturated_core0_frames: number;
  saturated_core1_frames: number;
  starved_peer_frames: number;
  skewed_frames: number;
};

export type EspUiCoreBalanceBoardSummary = {
  board: string;
  url: string;
  reachable: boolean;
  source: EspUiCoreBalanceSource;
  measured: boolean;
  core_count: number;
  dual_core: boolean;
  passed: boolean;
  verdict: string;
  health: EspUiCoreBalanceHealth;
  window_samples: number;
  windows_completed: number;
  parallel_efficiency_permille: number;
  lifetime_parallel_efficiency_permille: number;
  last_core0_permille: number;
  last_core1_permille: number;
  last_imbalance_permille: number;
  last_parallel_efficiency_permille: number;
  window: EspUiCoreBalanceCounts;
  lifetime: EspUiCoreBalanceCounts;
  core0_permille: EspUiCoreBalanceDistWindow;
  core1_permille: EspUiCoreBalanceDistWindow;
  imbalance_permille: EspUiCoreBalanceDistWindow;
};

export type EspUiCoreBalanceReport = {
  format: string;
  version: number;
  passed: boolean;
  verdict: string;
  total_boards: number;
  passed_boards: number;
  failed_boards: number;
  measured_boards: number;
  derived_boards: number;
  dual_core_boards: number;
  single_core_boards: number;
  worst_health: EspUiCoreBalanceHealth;
  floor_parallel_efficiency_permille: number;
  floor_lifetime_parallel_efficiency_permille: number;
  worst_core0_p99_permille: number;
  worst_core0_max_permille: number;
  worst_core1_p99_permille: number;
  worst_core1_max_permille: number;
  worst_imbalance_p99_permille: number;
  worst_imbalance_max_permille: number;
  total_frames: number;
  total_saturated_core0_frames: number;
  total_saturated_core1_frames: number;
  total_saturated_frames: number;
  total_starved_peer_frames: number;
  total_skewed_frames: number;
  boards: EspUiCoreBalanceBoardSummary[];
};

export type EspUiCoreBalanceResult = {
  ok: boolean;
  verdict: string;
  report: EspUiCoreBalanceReport;
  markdown: string;
};

export const CANONICAL_ROLLUP_SUBSYSTEMS = [
  "power",
  "peers",
  "stages",
  "net",
  "pacer",
  "memory",
  "exposure",
  "calib",
  "serial",
  "vision",
  "latency",
  "cores",
  "dma",
  "boot",
  "optics",
  "mode",
] as const;

export type EspUiHealthRollupSource = "measured" | "derived";

export type EspUiRollupVerdict = "ok" | "warn" | "degraded" | "critical";

export type EspUiRollupSubsystemRow = {
  id: number;
  name: string;
  verdict: EspUiRollupVerdict;
  detail: number;
};

export type EspUiHealthRollupBoardSummary = {
  board: string;
  url: string;
  reachable: boolean;
  source: EspUiHealthRollupSource;
  measured: boolean;
  passed: boolean;
  verdict: string;
  overall: EspUiRollupVerdict;
  health_score_permille: number;
  active_count: number;
  ok_count: number;
  warn_count: number;
  degraded_count: number;
  critical_count: number;
  active_subsystem_mask: number;
  active_subsystem_mask_hex: string;
  worst_subsystem: string;
  worst_subsystem_tag: string;
  subsystems: EspUiRollupSubsystemRow[];
};

export type EspUiHealthRollupReport = {
  format: string;
  version: number;
  passed: boolean;
  verdict: string;
  total_boards: number;
  passed_boards: number;
  failed_boards: number;
  measured_boards: number;
  derived_boards: number;
  worst_overall: EspUiRollupVerdict;
  floor_health_score_permille: number;
  floor_active_subsystems: number;
  common_active_subsystem_mask: number;
  common_active_subsystem_mask_hex: string;
  total_ok_count: number;
  total_warn_count: number;
  total_degraded_count: number;
  total_critical_count: number;
  worst_subsystem: string;
  worst_subsystem_tag: string;
  boards: EspUiHealthRollupBoardSummary[];
};

export type EspUiHealthRollupResult = {
  ok: boolean;
  verdict: string;
  report: EspUiHealthRollupReport;
  markdown: string;
};

export type EspUiDmaContentionSource = "measured" | "derived";

export type EspUiDmaBusHealth = "clear" | "contended" | "saturated" | "underrun";

export type EspUiDmaDistWindow = {
  samples: number;
  avg: number;
  p50: number;
  p90: number;
  p99: number;
  max: number;
  lifetime_max: number;
};

export type EspUiDmaChannelEntry = {
  idx: number;
  name: string;
  bytes: number;
  window_kib: number;
  stall_us: number;
  window_peak_stall_us: number;
  lifetime_peak_stall_us: number;
  underruns: number;
  timeouts: number;
  lifetime_underruns: number;
  lifetime_timeouts: number;
};

export type EspUiDmaContentionBoardSummary = {
  board: string;
  url: string;
  reachable: boolean;
  source: EspUiDmaContentionSource;
  measured: boolean;
  passed: boolean;
  verdict: string;
  health: EspUiDmaBusHealth;
  bus_budget_kib_per_s: number;
  window_samples: number;
  windows_completed: number;
  frames: number;
  last_kib_per_s: number;
  peak_kib_per_s: number;
  lifetime_peak_kib_per_s: number;
  last_util_permille: number;
  peak_util_permille: number;
  underruns: number;
  timeouts: number;
  lifetime_underruns: number;
  lifetime_timeouts: number;
  dominant_channel_idx?: number;
  dominant_channel: string;
  stall_us: EspUiDmaDistWindow;
  bus_util_permille: EspUiDmaDistWindow;
  channels: EspUiDmaChannelEntry[];
};

export type EspUiDmaContentionReport = {
  format: string;
  version: number;
  passed: boolean;
  verdict: string;
  total_boards: number;
  passed_boards: number;
  failed_boards: number;
  measured_boards: number;
  derived_boards: number;
  worst_health: EspUiDmaBusHealth;
  worst_bus_util_p99_permille: number;
  worst_bus_util_max_permille: number;
  worst_stall_p99_us: number;
  worst_stall_max_us: number;
  worst_peak_kib_per_s: number;
  total_frames: number;
  total_underruns: number;
  total_timeouts: number;
  total_lifetime_underruns: number;
  total_lifetime_timeouts: number;
  boards: EspUiDmaContentionBoardSummary[];
};

export type EspUiDmaContentionResult = {
  ok: boolean;
  verdict: string;
  report: EspUiDmaContentionReport;
  markdown: string;
};

export type EspUiWorkSchedulerSource = "measured" | "derived";

export type EspUiWorkSchedulerHealth =
  | "balanced"
  | "deferred"
  | "starvation_override"
  | "overloaded";

export type EspUiWorkDistWindow = {
  samples: number;
  avg: number;
  p50: number;
  p90: number;
  p99: number;
  max: number;
  lifetime_max: number;
};

export type EspUiWorkJobEntry = {
  id: number;
  tag: string;
  cadence_frames: number;
  max_defer_frames: number;
  priority: number;
  ewma_cost_us: number;
  last_actual_us: number;
  max_actual_us: number;
  grants: number;
  deferrals: number;
  deadline_overrides: number;
  max_defer_age: number;
};

export type EspUiWorkSchedulerBoardSummary = {
  board: string;
  url: string;
  reachable: boolean;
  source: EspUiWorkSchedulerSource;
  measured: boolean;
  passed: boolean;
  verdict: string;
  health: EspUiWorkSchedulerHealth;
  job_count: number;
  frames_planned: number;
  windows_completed: number;
  last_grant_mask: number;
  last_remaining_headroom_us: number;
  total_grants: number;
  total_deferrals: number;
  total_deadline_overrides: number;
  heavy_collisions_avoided: number;
  window_deferrals: number;
  window_deadline_overrides: number;
  headroom_us: EspUiWorkDistWindow;
  defer_age_frames: EspUiWorkDistWindow;
  worst_job_ewma_cost_us: number;
  jobs: EspUiWorkJobEntry[];
};

export type EspUiWorkSchedulerReport = {
  format: string;
  version: number;
  passed: boolean;
  verdict: string;
  total_boards: number;
  passed_boards: number;
  failed_boards: number;
  measured_boards: number;
  derived_boards: number;
  worst_health: EspUiWorkSchedulerHealth;
  total_frames_planned: number;
  total_grants: number;
  total_deferrals: number;
  total_deadline_overrides: number;
  total_heavy_collisions_avoided: number;
  worst_deferral_p99_frames: number;
  worst_deferral_max_frames: number;
  worst_job_ewma_cost_us: number;
  floor_headroom_p50_us: number;
  boards: EspUiWorkSchedulerBoardSummary[];
};

export type EspUiWorkSchedulerResult = {
  ok: boolean;
  verdict: string;
  report: EspUiWorkSchedulerReport;
  markdown: string;
};

export type EspUiFleetBeaconsSource = "measured" | "derived";

export type EspUiFleetBeaconU64Dist = {
  samples: number;
  avg: number;
  p50: number;
  p90: number;
  p99: number;
  max: number;
};

export type EspUiFleetBeaconTempDist = {
  samples: number;
  avg: number;
  p50: number;
  p90: number;
  p99: number;
  max: number;
};

export type EspUiFleetBeaconNodeEntry = {
  node_id_hash: number;
  node_id_hash_hex: string;
  stale: boolean;
  age_ms: number;
  seq: number;
  beacons_received: number;
  seq_gaps: number;
  out_of_order: number;
  overall_verdict: EspUiRollupVerdict;
  health_score_permille: number;
  active_subsystem_mask: number;
  active_subsystem_mask_hex: string;
  verdict_packed: number;
  fps_x10: number;
  det_p50_us: number;
  det_max_us: number;
  loop_p50_us: number;
  loop_p99_us: number;
  loop_max_us: number;
  temp_c_x10: number;
  sram_util_permille: number;
  active_tags: number;
};

export type EspUiFleetBeaconsBoardSummary = {
  board: string;
  url: string;
  reachable: boolean;
  source: EspUiFleetBeaconsSource;
  measured: boolean;
  passed: boolean;
  verdict: string;
  online_nodes: number;
  stale_nodes: number;
  ok_nodes: number;
  warn_nodes: number;
  degraded_nodes: number;
  critical_nodes: number;
  worst_overall: EspUiRollupVerdict;
  worst_node_hash: number;
  worst_node_hash_hex: string;
  worst_loop_max_us: number;
  worst_det_max_us: number;
  fleet_health_score_permille: number;
  total_beacons_ingested: number;
  total_seq_gaps: number;
  total_out_of_order: number;
  decode_errors: number;
  stale_evictions: number;
  loop_max_us: EspUiFleetBeaconU64Dist;
  temp_c_x10: EspUiFleetBeaconTempDist;
  nodes: EspUiFleetBeaconNodeEntry[];
};

export type EspUiFleetBeaconsReport = {
  format: string;
  version: number;
  passed: boolean;
  verdict: string;
  total_boards: number;
  passed_boards: number;
  failed_boards: number;
  measured_boards: number;
  derived_boards: number;
  worst_overall: EspUiRollupVerdict;
  floor_online_nodes: number;
  total_online_nodes: number;
  total_stale_nodes: number;
  total_ok_nodes: number;
  total_warn_nodes: number;
  total_degraded_nodes: number;
  total_critical_nodes: number;
  floor_fleet_health_score_permille: number;
  worst_loop_max_us: number;
  worst_det_max_us: number;
  worst_temp_max_c_x10: number;
  total_seq_gaps: number;
  total_out_of_order: number;
  total_decode_errors: number;
  boards: EspUiFleetBeaconsBoardSummary[];
};

export type EspUiFleetBeaconsResult = {
  ok: boolean;
  verdict: string;
  report: EspUiFleetBeaconsReport;
  markdown: string;
};

export type EspUiVisionComplianceSource = "measured" | "derived";

export type EspUiVisionComplianceVerdict = "pass" | "warn" | "fail";

export type EspUiVisionComplianceCheckEntry = {
  id: number;
  name: string;
  verdict: EspUiVisionComplianceVerdict;
  detail: number;
};

export type EspUiVisionComplianceBoardSummary = {
  board: string;
  url: string;
  reachable: boolean;
  source: EspUiVisionComplianceSource;
  measured: boolean;
  passed: boolean;
  verdict: string;
  overall: EspUiVisionComplianceVerdict;
  vision_score_permille: number;
  active_count: number;
  pass_count: number;
  warn_count: number;
  fail_count: number;
  active_check_mask: number;
  active_check_mask_hex: string;
  worst_check: string;
  checks: EspUiVisionComplianceCheckEntry[];
};

export type EspUiVisionComplianceReport = {
  format: string;
  version: number;
  passed: boolean;
  verdict: string;
  total_boards: number;
  passed_boards: number;
  failed_boards: number;
  measured_boards: number;
  derived_boards: number;
  worst_overall: EspUiVisionComplianceVerdict;
  floor_vision_score_permille: number;
  floor_active_count: number;
  common_active_mask: number;
  common_active_mask_hex: string;
  total_pass_count: number;
  total_warn_count: number;
  total_fail_count: number;
  worst_check: string;
  boards: EspUiVisionComplianceBoardSummary[];
};

export type EspUiVisionComplianceResult = {
  ok: boolean;
  verdict: string;
  report: EspUiVisionComplianceReport;
  markdown: string;
};

export type EspUiVisionBudgetSource = "measured" | "derived";

export type EspUiVisionBudgetStage = "detect" | "pose" | "overlay" | "encode" | "comms";

export type EspUiVisionBudgetVerdict = "on_budget" | "tight" | "overrun";

export type EspUiVisionBudgetDistWindow = {
  samples: number;
  avg: number;
  p50: number;
  p90: number;
  p99: number;
  max: number;
  lifetime_max: number;
};

export type EspUiVisionBudgetCounters = {
  frames: number;
  overrun_frames: number;
  overrun_rate_permille: number;
  max_overrun_us: number;
};

export type EspUiVisionBudgetLastFrame = {
  detect_us: number;
  pose_us: number;
  overlay_us: number;
  encode_us: number;
  comms_us: number;
  total_us: number;
  headroom_us: number;
  overrun_us: number;
  utilization_permille: number;
  headroom_signed_us: number;
  overrun: boolean;
  dominant_stage: EspUiVisionBudgetStage;
};

export type EspUiVisionBudgetStages = {
  detect: EspUiVisionBudgetDistWindow;
  pose: EspUiVisionBudgetDistWindow;
  overlay: EspUiVisionBudgetDistWindow;
  encode: EspUiVisionBudgetDistWindow;
  comms: EspUiVisionBudgetDistWindow;
};

export type EspUiVisionBudgetBoardSummary = {
  board: string;
  url: string;
  reachable: boolean;
  source: EspUiVisionBudgetSource;
  measured: boolean;
  passed: boolean;
  verdict: string;
  budget_verdict: EspUiVisionBudgetVerdict;
  dominant_stage: EspUiVisionBudgetStage;
  target_period_us: number;
  window_samples: number;
  windows_completed: number;
  overrun_frames: number;
  overrun_rate_permille: number;
  loop_utilization_permille: number;
  avg_utilization_permille: number;
  max_utilization_permille: number;
  last: EspUiVisionBudgetLastFrame;
  window: EspUiVisionBudgetCounters;
  lifetime: EspUiVisionBudgetCounters;
  total_us: EspUiVisionBudgetDistWindow;
  headroom_us: EspUiVisionBudgetDistWindow;
  stages: EspUiVisionBudgetStages;
  spike_log_lines_parsed: number;
};

export type EspUiVisionBudgetReport = {
  format: string;
  version: number;
  passed: boolean;
  verdict: string;
  total_boards: number;
  passed_boards: number;
  failed_boards: number;
  measured_boards: number;
  derived_boards: number;
  worst_verdict: EspUiVisionBudgetVerdict;
  dominant_stage: EspUiVisionBudgetStage;
  worst_overrun_rate_permille: number;
  total_overrun_frames: number;
  total_window_frames: number;
  total_lifetime_frames: number;
  total_lifetime_overrun_frames: number;
  worst_loop_utilization_permille: number;
  worst_total_p99_us: number;
  worst_total_max_us: number;
  worst_total_lifetime_max_us: number;
  worst_max_overrun_us: number;
  boards: EspUiVisionBudgetBoardSummary[];
};

export type EspUiVisionBudgetResult = {
  ok: boolean;
  verdict: string;
  report: EspUiVisionBudgetReport;
  markdown: string;
};

export type EspUiCameraIntegritySource = "measured" | "derived";

export type EspUiCameraIntegrityVerdict = "clean" | "degraded" | "faulted";

export type EspUiCameraJitterDist = {
  samples: number;
  avg: number;
  p50: number;
  p90: number;
  p99: number;
  max: number;
  lifetime_max: number;
};

export type EspUiCameraIntegrityCounts = {
  total_frames: number;
  sof_skip_count: number;
  frame_drop_count: number;
  crc_err_count: number;
  dma_underrun_count: number;
  stale_frame_count: number;
  drop_rate_permille: number;
  crc_err_rate_permille: number;
};

export type EspUiCameraIntegrityLastFrame = {
  period_us: number;
  jitter_us: number;
  clean: boolean;
  sof_skip: boolean;
  frame_drop: boolean;
  crc_err: boolean;
  dma_underrun: boolean;
  stale_frame: boolean;
};

export type EspUiCameraIntegrityBoardSummary = {
  board: string;
  url: string;
  reachable: boolean;
  source: EspUiCameraIntegritySource;
  measured: boolean;
  passed: boolean;
  verdict: string;
  integrity_verdict: EspUiCameraIntegrityVerdict;
  target_period_us: number;
  window_samples: number;
  windows_completed: number;
  total_frames: number;
  sof_skip_count: number;
  frame_drop_count: number;
  crc_err_count: number;
  dma_underrun_count: number;
  stale_frame_count: number;
  drop_rate_permille: number;
  crc_err_rate_permille: number;
  clean_streak: number;
  max_clean_streak: number;
  last: EspUiCameraIntegrityLastFrame;
  window: EspUiCameraIntegrityCounts;
  lifetime: EspUiCameraIntegrityCounts;
  jitter_us: EspUiCameraJitterDist;
  log_anomalies_parsed: number;
};

export type EspUiCameraIntegrityReport = {
  format: string;
  version: number;
  passed: boolean;
  verdict: string;
  total_boards: number;
  passed_boards: number;
  failed_boards: number;
  measured_boards: number;
  derived_boards: number;
  worst_verdict: EspUiCameraIntegrityVerdict;
  worst_drop_rate_permille: number;
  worst_crc_err_rate_permille: number;
  worst_sof_skip_count: number;
  worst_dma_underrun_count: number;
  worst_stale_frame_count: number;
  worst_jitter_p99_us: number;
  worst_jitter_max_us: number;
  worst_jitter_lifetime_max_us: number;
  total_window_frames: number;
  total_lifetime_frames: number;
  boards: EspUiCameraIntegrityBoardSummary[];
};

export type EspUiCameraIntegrityResult = {
  ok: boolean;
  verdict: string;
  report: EspUiCameraIntegrityReport;
  markdown: string;
};

export type EspUiRelayLinkSource = "measured" | "derived";

export type EspUiRelayLinkVerdict = "healthy" | "lossy" | "stalled";

export type EspUiRelayLinkLifetimeCounts = {
  total_frames: number;
  total_acked: number;
  total_crc_errors: number;
  total_drops: number;
  total_bytes_sent: number;
  crc_err_rate_permille: number;
  drop_rate_permille: number;
};

export type EspUiRelayLinkLatencyDist = {
  samples: number;
  avg: number;
  p50: number;
  p90: number;
  p99: number;
  max: number;
  lifetime_max: number;
};

export type EspUiRelayLinkSinkRow = {
  index: number;
  tag: string;
  frames_sent: number;
  frames_acked: number;
  crc_err_count: number;
  drop_count: number;
  bytes_sent: number;
  crc_err_rate_permille: number;
  drop_rate_permille: number;
  last_seen_ms: number;
  stale: boolean;
};

export type EspUiRelayLinkBoardSummary = {
  board: string;
  url: string;
  reachable: boolean;
  source: EspUiRelayLinkSource;
  measured: boolean;
  passed: boolean;
  verdict: string;
  relay_verdict: EspUiRelayLinkVerdict;
  window_samples: number;
  windows_completed: number;
  now_ms: number;
  stale_timeout_ms: number;
  enabled_sinks: number;
  stale_sinks: number;
  total_frames: number;
  total_acked: number;
  total_crc_errors: number;
  total_drops: number;
  total_bytes_sent: number;
  crc_err_rate_permille: number;
  drop_rate_permille: number;
  tx_throughput_kbps: number;
  lifetime: EspUiRelayLinkLifetimeCounts;
  latency_us: EspUiRelayLinkLatencyDist;
  sinks: EspUiRelayLinkSinkRow[];
  log_anomalies_parsed: number;
};

export type EspUiRelayLinkReport = {
  format: string;
  version: number;
  passed: boolean;
  verdict: string;
  total_boards: number;
  passed_boards: number;
  failed_boards: number;
  measured_boards: number;
  derived_boards: number;
  worst_verdict: EspUiRelayLinkVerdict;
  total_enabled_sinks: number;
  total_stale_sinks: number;
  worst_stale_sinks: number;
  worst_crc_err_rate_permille: number;
  worst_drop_rate_permille: number;
  worst_tx_p99_us: number;
  worst_tx_max_us: number;
  worst_tx_lifetime_max_us: number;
  total_tx_throughput_kbps: number;
  total_window_frames: number;
  total_lifetime_frames: number;
  boards: EspUiRelayLinkBoardSummary[];
};

export type EspUiRelayLinkResult = {
  ok: boolean;
  verdict: string;
  report: EspUiRelayLinkReport;
  markdown: string;
};

export type EspUiDisplayHealthSource = "measured" | "derived";

export type EspUiDisplayHealthVerdict = "smooth" | "tearing_risk" | "underrun";

export type EspUiDisplayHealthLastCommit = {
  vsync_wait_us: number;
  redraw_us: number;
  dirty_area_permille: number;
  committed: boolean;
  underrun: boolean;
  vsync_timeout: boolean;
  skipped: boolean;
};

export type EspUiDisplayHealthCounts = {
  events: number;
  frames_committed: number;
  underrun_count: number;
  vsync_timeout_count: number;
  skipped_commits: number;
  dirty_area_permille: number;
};

export type EspUiDisplayHealthDist = {
  samples: number;
  avg: number;
  p50: number;
  p90: number;
  p99: number;
  max: number;
  lifetime_max: number;
};

export type EspUiDisplayHealthBoardSummary = {
  url: string;
  target: string;
  source: EspUiDisplayHealthSource;
  ok: boolean;
  verdict: EspUiDisplayHealthVerdict;
  target_period_us: number;
  fb_pixels: number;
  window_samples: number;
  windows_completed: number;
  frames_committed: number;
  underrun_count: number;
  vsync_timeout_count: number;
  skipped_commits: number;
  refresh_fps_x10: number;
  dirty_area_permille: number;
  last: EspUiDisplayHealthLastCommit;
  window: EspUiDisplayHealthCounts;
  lifetime: EspUiDisplayHealthCounts;
  vsync_wait_us: EspUiDisplayHealthDist;
  redraw_us: EspUiDisplayHealthDist;
  note: string | null;
  issues: string[];
};

export type EspUiDisplayHealthReport = {
  format: string;
  version: number;
  ok: boolean;
  board_count: number;
  passing_boards: number;
  failing_boards: number;
  worst_verdict: EspUiDisplayHealthVerdict;
  total_frames_committed: number;
  total_underrun_count: number;
  total_vsync_timeout_count: number;
  total_skipped_commits: number;
  worst_underrun_count: number;
  worst_vsync_timeout_count: number;
  worst_skipped_commits: number;
  floor_refresh_fps_x10: number;
  worst_dirty_area_permille: number;
  worst_vsync_wait_p99_us: number;
  worst_vsync_wait_max_us: number;
  worst_vsync_wait_lifetime_max_us: number;
  worst_redraw_p99_us: number;
  worst_redraw_max_us: number;
  worst_redraw_lifetime_max_us: number;
  boards: EspUiDisplayHealthBoardSummary[];
};

export type EspUiDisplayHealthResult = {
  ok: boolean;
  verdict: EspUiDisplayHealthVerdict;
  report: EspUiDisplayHealthReport;
  markdown: string;
};

export type EspUiMediaReceiptSource = "measured" | "derived";

export type EspUiMediaReceiptVerdict = "nominal" | "degraded" | "critical";

export type EspUiMediaStageEntry = {
  present: boolean;
  verdict: EspUiMediaReceiptVerdict;
  detail: number;
};

export type EspUiMediaStages = {
  vision: EspUiMediaStageEntry;
  camera: EspUiMediaStageEntry;
  relay: EspUiMediaStageEntry;
  display: EspUiMediaStageEntry;
};

export type EspUiMediaReceiptBoardSummary = {
  url: string;
  target: string;
  source: EspUiMediaReceiptSource;
  ok: boolean;
  overall: EspUiMediaReceiptVerdict;
  worst_stage: string;
  active_stage_mask: number;
  active_stages: number;
  nominal_count: number;
  degraded_count: number;
  critical_count: number;
  media_score_permille: number;
  worst_total_max_us: number;
  total_crc_errors: number;
  total_underruns: number;
  stages: EspUiMediaStages;
  note: string | null;
  issues: string[];
};

export type EspUiMediaReceiptReport = {
  format: string;
  version: number;
  ok: boolean;
  board_count: number;
  passing_boards: number;
  failing_boards: number;
  worst_overall: EspUiMediaReceiptVerdict;
  worst_stage: string;
  floor_media_score_permille: number;
  floor_active_stages: number;
  common_active_stage_mask: number;
  total_nominal_count: number;
  total_degraded_count: number;
  total_critical_count: number;
  worst_degraded_count: number;
  worst_critical_count: number;
  worst_total_max_us: number;
  total_crc_errors: number;
  worst_crc_errors: number;
  total_underruns: number;
  worst_underruns: number;
  boards: EspUiMediaReceiptBoardSummary[];
};

export type EspUiMediaReceiptResult = {
  ok: boolean;
  verdict: EspUiMediaReceiptVerdict;
  report: EspUiMediaReceiptReport;
  markdown: string;
};

export type EspUiNodeExecutiveSource = "measured" | "derived";

export type EspUiNodeExecutiveVerdict = "ready" | "degraded" | "blocked";

export type EspUiNodeExecutiveDomainEntry = {
  present: boolean;
  verdict: EspUiNodeExecutiveVerdict;
  score_permille: number;
  worst_sub: string;
};

export type EspUiNodeExecutiveDomains = {
  vision: EspUiNodeExecutiveDomainEntry;
  media: EspUiNodeExecutiveDomainEntry;
  runtime: EspUiNodeExecutiveDomainEntry;
  platform: EspUiNodeExecutiveDomainEntry;
};

export type EspUiNodeExecutiveBoardSummary = {
  url: string;
  target: string;
  source: EspUiNodeExecutiveSource;
  ok: boolean;
  overall: EspUiNodeExecutiveVerdict;
  worst_domain: string;
  worst_sub: string;
  active_domain_mask: number;
  active_domains: number;
  ready_count: number;
  degraded_count: number;
  blocked_count: number;
  executive_score_permille: number;
  worst_latency_us: number;
  total_fault_events: number;
  domains: EspUiNodeExecutiveDomains;
  note: string | null;
  issues: string[];
};

export type EspUiNodeExecutiveReport = {
  format: string;
  version: number;
  ok: boolean;
  board_count: number;
  passing_boards: number;
  failing_boards: number;
  worst_overall: EspUiNodeExecutiveVerdict;
  worst_domain: string;
  worst_sub: string;
  floor_executive_score_permille: number;
  floor_active_domains: number;
  common_active_domain_mask: number;
  total_ready_count: number;
  total_degraded_count: number;
  total_blocked_count: number;
  worst_degraded_count: number;
  worst_blocked_count: number;
  worst_latency_us: number;
  total_fault_events: number;
  worst_fault_events: number;
  boards: EspUiNodeExecutiveBoardSummary[];
};

export type EspUiNodeExecutiveResult = {
  ok: boolean;
  verdict: EspUiNodeExecutiveVerdict;
  report: EspUiNodeExecutiveReport;
  markdown: string;
};

export type EspUiFleetExecutiveSource = "measured" | "derived";

export type EspUiFleetExecutiveVerdict = "ready" | "degraded" | "blocked";

export type EspUiFleetExecutiveLatencyDist = {
  samples: number;
  avg: number;
  p50: number;
  p90: number;
  p99: number;
  max: number;
  lifetime_max: number;
};

export type EspUiFleetExecutiveNodeEntry = {
  node_id: string;
  overall: EspUiFleetExecutiveVerdict;
  worst_domain: string;
  worst_sub: string;
  stale: boolean;
  seq: number;
  uptime_ms: number;
  score_permille: number;
  active_domain_mask: number;
  worst_latency_us: number;
  total_fault_events: number;
  rx_count: number;
};

export type EspUiFleetExecutiveBoardSummary = {
  url: string;
  target: string;
  source: EspUiFleetExecutiveSource;
  ok: boolean;
  verdict: EspUiFleetExecutiveVerdict;
  worst_node_id: string;
  now_ms: number;
  stale_timeout_ms: number;
  active_nodes: number;
  ready_nodes: number;
  degraded_nodes: number;
  blocked_nodes: number;
  stale_nodes: number;
  fleet_score_permille: number;
  worst_latency_us: number;
  total_fault_events: number;
  ingested_beacons: number;
  rejected_out_of_order: number;
  rejected_bad_beacons: number;
  rejected_table_full: number;
  latency_us: EspUiFleetExecutiveLatencyDist;
  nodes: EspUiFleetExecutiveNodeEntry[];
  note: string | null;
  issues: string[];
};

export type EspUiFleetExecutiveReport = {
  format: string;
  version: number;
  ok: boolean;
  board_count: number;
  passing_boards: number;
  failing_boards: number;
  worst_verdict: EspUiFleetExecutiveVerdict;
  worst_node_id: string;
  floor_ready_nodes: number;
  floor_fleet_score_permille: number;
  total_active_nodes: number;
  total_ready_nodes: number;
  total_degraded_nodes: number;
  total_blocked_nodes: number;
  total_stale_nodes: number;
  worst_degraded_nodes: number;
  worst_blocked_nodes: number;
  worst_stale_nodes: number;
  worst_latency_us: number;
  worst_window_max_us: number;
  worst_lifetime_max_us: number;
  worst_latency_dist: EspUiFleetExecutiveLatencyDist;
  total_fault_events: number;
  total_ingested_beacons: number;
  total_rejected_out_of_order: number;
  total_rejected_bad_beacons: number;
  total_rejected_table_full: number;
  boards: EspUiFleetExecutiveBoardSummary[];
};

export type EspUiFleetExecutiveResult = {
  ok: boolean;
  verdict: EspUiFleetExecutiveVerdict;
  report: EspUiFleetExecutiveReport;
  markdown: string;
};

export type EspUiOpsHealthSource = "measured" | "derived";

export type EspUiOpsHealthVerdict = "ready" | "degraded" | "critical";

export type EspUiOpsHealthMonitorEntry = {
  name: string;
  present: boolean;
  verdict: EspUiOpsHealthVerdict;
  detail: number;
};

export type EspUiOpsHealthBoardSummary = {
  url: string;
  target: string;
  source: EspUiOpsHealthSource;
  ok: boolean;
  overall: EspUiOpsHealthVerdict;
  worst_monitor: string;
  active_monitor_mask: number;
  active_monitor_count: number;
  ready_count: number;
  degraded_count: number;
  critical_count: number;
  ops_score_permille: number;
  max_throttle_level: number;
  total_brownouts: number;
  total_net_conflicts: number;
  monitors: EspUiOpsHealthMonitorEntry[];
  note: string | null;
  issues: string[];
};

export type EspUiOpsHealthReport = {
  format: string;
  version: number;
  ok: boolean;
  board_count: number;
  passing_boards: number;
  failing_boards: number;
  worst_overall: EspUiOpsHealthVerdict;
  worst_monitor: string;
  floor_ops_score_permille: number;
  floor_active_monitors: number;
  common_active_monitor_mask: number;
  total_active_monitors: number;
  total_ready_monitors: number;
  total_degraded_monitors: number;
  total_critical_monitors: number;
  worst_degraded_count: number;
  worst_critical_count: number;
  worst_throttle_level: number;
  total_brownouts: number;
  total_net_conflicts: number;
  boards: EspUiOpsHealthBoardSummary[];
};

export type EspUiOpsHealthResult = {
  ok: boolean;
  verdict: EspUiOpsHealthVerdict;
  report: EspUiOpsHealthReport;
  markdown: string;
};

export type EspUiReliabilitySource = "measured" | "derived";

export type EspUiReliabilityVerdict = "healthy" | "degraded" | "faulted";

export type EspUiReliabilityMonitorEntry = {
  name: string;
  present: boolean;
  verdict: EspUiReliabilityVerdict;
  detail: number;
};

export type EspUiReliabilityBoardSummary = {
  url: string;
  target: string;
  source: EspUiReliabilitySource;
  ok: boolean;
  overall: EspUiReliabilityVerdict;
  worst_monitor: string;
  active_monitor_mask: number;
  active_monitor_count: number;
  healthy_count: number;
  degraded_count: number;
  faulted_count: number;
  reliability_score_permille: number;
  max_wear_permille: number;
  total_rollbacks: number;
  total_unexpected_resets: number;
  monitors: EspUiReliabilityMonitorEntry[];
  note: string | null;
  issues: string[];
};

export type EspUiReliabilityReport = {
  format: string;
  version: number;
  ok: boolean;
  board_count: number;
  passing_boards: number;
  failing_boards: number;
  worst_overall: EspUiReliabilityVerdict;
  worst_monitor: string;
  floor_reliability_score_permille: number;
  floor_active_monitors: number;
  common_active_monitor_mask: number;
  total_active_monitors: number;
  total_healthy_monitors: number;
  total_degraded_monitors: number;
  total_faulted_monitors: number;
  worst_degraded_count: number;
  worst_faulted_count: number;
  worst_wear_permille: number;
  total_rollbacks: number;
  total_unexpected_resets: number;
  boards: EspUiReliabilityBoardSummary[];
};

export type EspUiReliabilityResult = {
  ok: boolean;
  verdict: EspUiReliabilityVerdict;
  report: EspUiReliabilityReport;
  markdown: string;
};

export type EspUiPeripheralsHealthSource = "measured" | "derived";

export type EspUiPeripheralsHealthVerdict = "nominal" | "degraded" | "faulted";

export type EspUiPeripheralsMonitorEntry = {
  name: string;
  present: boolean;
  verdict: EspUiPeripheralsHealthVerdict;
  detail: number;
};

export type EspUiPeripheralsHealthBoardSummary = {
  url: string;
  target: string;
  source: EspUiPeripheralsHealthSource;
  ok: boolean;
  overall: EspUiPeripheralsHealthVerdict;
  worst_monitor: string;
  active_monitor_mask: number;
  active_monitor_count: number;
  nominal_count: number;
  degraded_count: number;
  faulted_count: number;
  peripherals_score_permille: number;
  motion_blur_risk_permille: number;
  total_i2c_errors: number;
  worst_touch_p99_us: number;
  monitors: EspUiPeripheralsMonitorEntry[];
  note: string | null;
  issues: string[];
};

export type EspUiPeripheralsHealthReport = {
  format: string;
  version: number;
  ok: boolean;
  board_count: number;
  passing_boards: number;
  failing_boards: number;
  worst_overall: EspUiPeripheralsHealthVerdict;
  worst_monitor: string;
  floor_peripherals_score_permille: number;
  floor_active_monitors: number;
  common_active_monitor_mask: number;
  total_active_monitors: number;
  total_nominal_monitors: number;
  total_degraded_monitors: number;
  total_faulted_monitors: number;
  worst_degraded_count: number;
  worst_faulted_count: number;
  worst_motion_blur_risk_permille: number;
  total_i2c_errors: number;
  worst_touch_p99_us: number;
  boards: EspUiPeripheralsHealthBoardSummary[];
};

export type EspUiPeripheralsHealthResult = {
  ok: boolean;
  verdict: EspUiPeripheralsHealthVerdict;
  report: EspUiPeripheralsHealthReport;
  markdown: string;
};

export type EspUiFullNodeHealthSource = "measured" | "derived";

export type EspUiFullNodeHealthVerdict = "nominal" | "degraded" | "faulted";

export type EspUiFullNodeDomainEntry = {
  name: string;
  present: boolean;
  verdict: EspUiFullNodeHealthVerdict;
  score_permille: number;
};

export type EspUiFullNodeHealthBoardSummary = {
  url: string;
  target: string;
  source: EspUiFullNodeHealthSource;
  ok: boolean;
  overall: EspUiFullNodeHealthVerdict;
  worst_domain: string;
  active_domain_mask: number;
  active_domain_count: number;
  nominal_count: number;
  degraded_count: number;
  faulted_count: number;
  full_score_permille: number;
  floor_domain_score_permille: number;
  total_faults: number;
  domains: EspUiFullNodeDomainEntry[];
  note: string | null;
  issues: string[];
};

export type EspUiFullNodeHealthReport = {
  format: string;
  version: number;
  ok: boolean;
  board_count: number;
  passing_boards: number;
  failing_boards: number;
  worst_overall: EspUiFullNodeHealthVerdict;
  worst_domain: string;
  floor_full_score_permille: number;
  floor_domain_score_permille: number;
  floor_active_domains: number;
  common_active_domain_mask: number;
  total_active_domains: number;
  total_nominal_domains: number;
  total_degraded_domains: number;
  total_faulted_domains: number;
  worst_degraded_count: number;
  worst_faulted_count: number;
  total_faults: number;
  worst_board_faults: number;
  boards: EspUiFullNodeHealthBoardSummary[];
};

export type EspUiFullNodeHealthResult = {
  ok: boolean;
  verdict: EspUiFullNodeHealthVerdict;
  report: EspUiFullNodeHealthReport;
  markdown: string;
};

export type EspUiFullFleetHealthSource = "measured" | "derived";

export type EspUiFullFleetHealthVerdict = "nominal" | "degraded" | "faulted";

export type EspUiFullFleetHealthBoardSummary = {
  url: string;
  target: string;
  source: EspUiFullFleetHealthSource;
  ok: boolean;
  overall: EspUiFullFleetHealthVerdict;
  worst_node_id: string;
  worst_domain: string;
  now_ms: number;
  total_nodes: number;
  active_nodes: number;
  nominal_nodes: number;
  degraded_nodes: number;
  faulted_nodes: number;
  stale_nodes: number;
  fleet_full_score_permille: number;
  total_fleet_faults: number;
  union_active_domain_mask: number;
  union_active_domains: number;
  domain_capacity: number;
  note: string | null;
  issues: string[];
};

export type EspUiFullFleetHealthReport = {
  format: string;
  version: number;
  ok: boolean;
  board_count: number;
  passing_boards: number;
  failing_boards: number;
  worst_overall: EspUiFullFleetHealthVerdict;
  worst_node_id: string;
  worst_domain: string;
  floor_fleet_full_score_permille: number;
  floor_total_nodes: number;
  floor_union_active_domains: number;
  total_nodes: number;
  total_active_nodes: number;
  total_nominal_nodes: number;
  total_degraded_nodes: number;
  total_faulted_nodes: number;
  total_stale_nodes: number;
  worst_degraded_nodes: number;
  worst_faulted_nodes: number;
  worst_stale_nodes: number;
  total_fleet_faults: number;
  worst_board_fleet_faults: number;
  boards: EspUiFullFleetHealthBoardSummary[];
};

export type EspUiFullFleetHealthResult = {
  ok: boolean;
  verdict: EspUiFullFleetHealthVerdict;
  report: EspUiFullFleetHealthReport;
  markdown: string;
};

export type EspUiVisionPacingSource = "measured" | "derived";

export type EspUiVisionPacingVerdict = "locked" | "headroom_tight" | "slipping";

export type EspUiVisionPacingAction = "hold" | "speed_up" | "back_off";

export type EspUiVisionPacingBoardSummary = {
  url: string;
  target: string;
  source: EspUiVisionPacingSource;
  ok: boolean;
  overall: EspUiVisionPacingVerdict;
  active_mask: number;
  active_monitors: number;
  current_vts: number;
  current_period_us: number;
  recommended_action: EspUiVisionPacingAction;
  recommended_vts: number;
  dominant_stage_tag: string;
  worst_spike_stage_tag: string;
  loop_p99_us: number;
  loop_max_us: number;
  det_p99_us: number;
  det_max_us: number;
  headroom_us: number;
  spike_frame_count: number;
  note: string | null;
  issues: string[];
};

export type EspUiVisionPacingReport = {
  format: string;
  version: number;
  ok: boolean;
  board_count: number;
  passing_boards: number;
  failing_boards: number;
  worst_overall: EspUiVisionPacingVerdict;
  worst_action: EspUiVisionPacingAction;
  floor_active_monitors: number;
  floor_headroom_us: number;
  worst_loop_p99_us: number;
  worst_loop_max_us: number;
  worst_det_p99_us: number;
  worst_det_max_us: number;
  total_spike_frames: number;
  worst_board_spike_frames: number;
  boards: EspUiVisionPacingBoardSummary[];
};

export type EspUiVisionPacingResult = {
  ok: boolean;
  verdict: EspUiVisionPacingVerdict;
  report: EspUiVisionPacingReport;
  markdown: string;
};

export type EspUiComputeEfficiencySource = "measured" | "derived";

export type EspUiComputeEfficiencyVerdict = "optimal" | "bottlenecked" | "saturated";

export type EspUiComputeBusMode = "spi" | "dual" | "quad" | "octal";

export type EspUiComputeBottleneckTag =
  | "none"
  | "core_imb"
  | "barrier"
  | "xip_bw"
  | "xip_bus"
  | "core_sat";

export type EspUiComputeEfficiencyBoardSummary = {
  url: string;
  target: string;
  source: EspUiComputeEfficiencySource;
  ok: boolean;
  overall: EspUiComputeEfficiencyVerdict;
  active_mask: number;
  active_monitors: number;
  compute_efficiency_score_permille: number;
  actual_bus_mode: EspUiComputeBusMode;
  actual_bus_width_bits: number;
  actual_flash_mhz: number;
  theoretical_xip_peak_kb_s: number;
  xip_stall_p99_us: number;
  xip_stall_max_us: number;
  core0_util_p99_permille: number;
  core1_util_p99_permille: number;
  imbalance_max_permille: number;
  barrier_wait_p99_us: number;
  primary_bottleneck_tag: EspUiComputeBottleneckTag;
  note: string | null;
  issues: string[];
};

export type EspUiComputeEfficiencyReport = {
  format: string;
  version: number;
  ok: boolean;
  board_count: number;
  passing_boards: number;
  failing_boards: number;
  worst_overall: EspUiComputeEfficiencyVerdict;
  floor_active_monitors: number;
  floor_score_permille: number;
  floor_bus_mode: EspUiComputeBusMode;
  floor_bus_width_bits: number;
  floor_flash_mhz: number;
  worst_xip_stall_p99_us: number;
  worst_xip_stall_max_us: number;
  worst_core_util_p99_permille: number;
  worst_imbalance_max_permille: number;
  worst_barrier_wait_p99_us: number;
  primary_bottleneck_tag: EspUiComputeBottleneckTag;
  boards: EspUiComputeEfficiencyBoardSummary[];
};

export type EspUiComputeEfficiencyResult = {
  ok: boolean;
  verdict: EspUiComputeEfficiencyVerdict;
  report: EspUiComputeEfficiencyReport;
  markdown: string;
};

export type EspCommandResult = {
  ok?: boolean;
  command?: string;
  output?: string;
  response?: string;
  echo?: string;
  lines?: string[];
  error?: string;
};

export type EspParsedConfig = {
  board?: string;
  camera?: string;
  mode?: string;
  tag_family?: string;
  threshold?: number;
  decimate?: number;
  fps_cap?: number;
  blur?: number;
  led?: string;
  stream?: boolean;
  seq?: number;
  raw: Record<string, string>;
};

export type EspParsedFrame = {
  seq: number;
  ts_ms: number;
  width?: number;
  height?: number;
  tags?: number;
  fps?: number;
  format?: string;
  bytes?: number;
  dataUrl?: string;
  r8B64?: string;
  rawLine: string;
};

export function espDeviceIdForPort(port: EspPort): string {
  const stem = port.serial && port.serial.trim().length > 0 ? port.serial.trim().toLowerCase() : port.path.toLowerCase();
  return `espressif:${stem}`;
}

export function formatUsbId(vid: number, pid: number): string {
  return `${vid.toString(16).padStart(4, "0")}:${pid.toString(16).padStart(4, "0")}`;
}
