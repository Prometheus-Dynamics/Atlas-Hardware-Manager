// The `flash` topic (apps/desktop/src-tauri/src/flash.rs): the chosen image, the board's flash, the
// disk write, and what was flashed here before.

export type FlashImage =
  | { state: "reading"; path: string; file: string; bytes: number }
  | { state: "ready"; path: string; file: string; bytes: number; raw_bytes: number; board: string; slots: string[]; sha256: string; signed_by: string | null }
  | { state: "refused"; path: string; file: string; bytes: number; words: string };

export type FlashLine = { at_ms: number; level: "info" | "warn" | "err"; text: string };

export type RunStatus = "queued" | "running" | "booted" | "refused" | "failed" | "cancelled" | "interrupted" | "unknown";

/** The flow's six steps, in order (crates/core/flash-flow, `StepKey`). */
export type StepKey = "image" | "board" | "loader" | "flasher" | "write" | "boot";

export type WriteProgress = { phase: "receiving" | "writing" | "verifying"; done: number; total: number };

/** Where one step of the flow is (`StepState`). Retry times count from the flow's start. */
export type StepState =
  | { state: "pending" }
  | { state: "running"; attempt: number; detail: string; progress?: WriteProgress }
  | { state: "retrying"; attempt: number; error: string; retry_in_ms: number; retry_at_ms: number }
  | { state: "refused"; attempt: number; error: string }
  | { state: "stopped"; attempt: number; error: string }
  | { state: "done"; detail: string }
  | { state: "cancelled" };

export type FlowStep = { key: StepKey } & StepState;

/** The flow's whole view (`FlowView`); its times count from `FlashRun.flow_started_ms`. */
export type FlowView = {
  target: { key: string; board: string; family: string; port: string };
  image: { file: string; board: string; slot: string; raw_size: number; sha256: string };
  boot_rom: string;
  steps: FlowStep[];
  loaded?: { words: string; facts: [string, string][] };
  written?: { written: number; verified: number; signature: string };
  log: { at_ms: number; step: StepKey; text: string }[];
  end?: { end: "booted"; slot: string; words: string } | { end: "refused"; step: StepKey; words: string } | { end: "cancelled"; step: StepKey };
};

export type FlashRun = {
  job: number;
  device: string;
  name: string;
  family: string;
  port: string;
  status: RunStatus;
  error: string;
  started_ms: number;
  /** When the flow started, wall clock: the flow's own times count from here. */
  flow_started_ms: number;
  changed_ms: number;
  new_identity?: string | null;
  usb_peers?: string[];
  bootloader_on_port: boolean;
  usb_recovery_after_ms: number | null;
  /** When Retry now last cut a wait between tries short (the next try started from the press). */
  cut_short_ms: number | null;
  ended_ms: number | null;
  retried: boolean;
  flow: FlowView | null;
  /** The lines the app adds beside the flow's. */
  log: FlashLine[];
};

export type Recent = { name: string; at_ms: number; result: string; retried: boolean };

export type DiskRun = {
  device: string;
  name: string;
  file: string;
  status: "writing" | "done" | "failed" | "cancelled";
  phase: "checking" | "preparing" | "writing" | "dropped" | "reattaching" | "resuming";
  input_done: number;
  input_total: number;
  written: number;
  drops: number;
  words: string;
  report: { bytes_written: number; sha256: string; verified: boolean; seconds: number } | null;
  started_ms: number;
};

/** A family this build can flash: what its loader sends, and what writes the image (`null`: nothing in this build). */
export type Rom = { family: string; label: string; loader: string; flasher: string | null; note?: string | null };

export type FlashView = {
  image: FlashImage | null;
  run: FlashRun | null;
  recent: Recent[];
  disk: DiskRun | null;
  roms: Rom[];
  can_write_disks: boolean;
  backoff_cap_ms: number;
};

/** What the Signature line says: what the file carries, and what the security switch makes of it.
 *  Atlas does not check a signing record itself; a board does, when security is on. */
export function signatureWords(image: FlashImage | null, security: boolean): string {
  if (image?.state !== "ready") return "·";
  const key = image.signed_by ? `signed, key ${image.signed_by.slice(0, 8)}…` : "unsigned";
  if (!security) return image.signed_by ? `${key} · not checked (security is off)` : "not checked (security is off)";
  return image.signed_by ? `${key} · the board checks it` : "unsigned: a board with security on refuses it";
}

/** How a finished flash is named under "Recent flashes here". */
export function recentWord(recent: Recent): { tone: "ok" | "warn" | "err" | "off"; word: string } {
  switch (recent.result) {
    case "booted":
      return recent.retried ? { tone: "warn", word: "retried" } : { tone: "ok", word: "flashed" };
    case "loaded":
      return recent.retried ? { tone: "err", word: "retried" } : { tone: "ok", word: "loader ran" };
    case "written":
      return { tone: "ok", word: "written" };
    case "cancelled":
      return { tone: "off", word: "cancelled" };
    case "refused":
      return { tone: "err", word: "refused" };
    default:
      return { tone: "err", word: "failed" };
  }
}

/** One USB serial port the Espressif filter lets through (`esp` topic): its chip's key, and the HeliOS device
 *  served on it, if one is. */
export type EspPort = {
  path: string;
  device: string;
  serial?: string;
  product?: string;
  hosted?: string;
};

/** A chip's last espflash job. */
export type EspOp = {
  op: string;
  kind: "probe" | "flash" | "recover";
  job: number;
  status: "queued" | "running" | "retrying" | "paused" | "done" | "failed" | "unknown" | "cancelled" | "interrupted";
  image?: string;
  board?: { chip: string; revision?: string; crystal_freq?: string; flash_size?: string; features?: string; mac?: string };
  error?: string;
  needs_manual_boot: boolean;
  updated_ms: number;
};

export type EspView = {
  ports: EspPort[];
  devices: Record<string, { device: string; port: string; last_op: EspOp }>;
};

/** The firmware chosen in the file dialog (`esp.pick_firmware`). */
export type EspFirmware = { path: string; name: string; size: number; kind: "bin" | "manifest"; chip: string | null };
