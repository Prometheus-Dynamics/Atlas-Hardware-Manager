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
};

export type EspCaptureRecord = {
  ts_ms: number;
  seq: number;
  port: string;
  serial: string | null;
  line: string;
};

export type EspWatchSnapshot = {
  device: string;
  port: string;
  status: "watching" | "paused" | "stopped" | "error";
  paused_by_claim: boolean;
  reconnects: number;
  lines: EspCaptureRecord[];
  telemetry: EspTelemetrySummary | null;
  error: string | null;
};

export type EspBoardInfo = {
  chip: string;
  revision: string | null;
  crystal_frequency: string | null;
  flash_size: string | null;
  features: string | null;
  mac: string | null;
  raw_output: string;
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

export type EspTopic = {
  devices: Record<string, EspDeviceView>;
  fleet: EspFleetStatus | null;
  capture: EspCaptureStatus | null;
  soak_gate: EspSoakGateReport | null;
  proof_bundle: EspProofBundleStatus | null;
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

export function espDeviceIdForPort(port: EspPort): string {
  const stem = port.serial && port.serial.trim().length > 0 ? port.serial.trim().toLowerCase() : port.path.toLowerCase();
  return `espressif:${stem}`;
}

export function formatUsbId(vid: number, pid: number): string {
  return `${vid.toString(16).padStart(4, "0")}:${pid.toString(16).padStart(4, "0")}`;
}
