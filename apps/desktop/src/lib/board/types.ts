// The topic `board:<id>` (apps/desktop/src-tauri/src/board.rs): one board as its page reads it.

export type BoardReading = {
  name: string;
  number: number | null;
  text: string | null;
  unit: string | null;
  kind: string | null;
  /** The described item: `value`, `control` or `action`; null when the board did not describe it. */
  item: "value" | "control" | "action" | null;
  low: number | null;
  high: number | null;
  warn_low: number | null;
  warn_high: number | null;
  settable: boolean | null;
  history: number[];
};

export type BoardDevice = {
  name: string;
  shown: string;
  bus: string | null;
  kind: string | null;
  state: "running" | "retrying" | "off" | null;
  reason: string | null;
  health: string | null;
  health_reason: string | null;
  contracts: string[];
  listed: boolean;
  /** How long the board has not answered this device's description, in plain words ("12 s"); null when it answers. */
  not_answering_for: string | null;
  readings: BoardReading[];
};

export type BoardHealthIssue = {
  device: string;
  health: string;
  reason: string | null;
};

export type BoardHealth = {
  status: "ok" | "held" | "degraded" | "faulted" | "unknown";
  ok_count: number;
  total_count: number;
  issues: BoardHealthIssue[];
  /** Devices whose stream is held by its consumer (Lemnos `held`): not a fault, its own state, with the reason. */
  held?: { device: string; reason: string | null }[];
};

/** A camera as Styx lists it (`styx.cameras`): its id for `styx.*` calls, whether it has a processed stream, and
 *  what it is in Styx's own words (`label`, a replay camera's "replay: ..."), when its config gives one. */
export type StyxCamera = { camera: string; processed: boolean; state: string | null; label?: string | null; replay?: boolean };

/** `live` is absent when the board did not say whether the camera streams. */
export type BoardCamera =
  | { id: string; name: string; kind: "topic"; topic: string; field: string; live?: boolean; styx?: StyxCamera | null }
  | { id: string; name: string; kind: "http"; url: string; live?: boolean };

/** How a camera is named on a page: what Styx says it is (its `label`) when it says, else its name. */
export function cameraTitle(c: BoardCamera): string {
  return (c.kind === "topic" ? c.styx?.label : null) || c.name || c.id;
}

/** Whether a camera plays back recorded frames (a Styx replay) rather than showing what a sensor sees now. */
export function isReplay(c: BoardCamera | null | undefined): boolean {
  return c?.kind === "topic" && c.styx?.replay === true;
}

export type BoardAction = { name: string; label: string | null; description: string | null; direct: boolean; args: number | null };

export type Slot = {
  id: string;
  product: string;
  board: string;
  version: string;
  display_name: string;
  good: string;
  signed: string;
  size: number;
  pinned: boolean;
  failed: boolean;
  failures: number;
  running: boolean;
  default: boolean;
  previous: boolean;
  trial: boolean;
};

export type SlotList = {
  running: string;
  default: string;
  previous: string;
  trial_slot: string;
  state: string;
  error: string;
  free_bytes: number;
  keep: number;
  slots: Slot[];
  trial: {
    slot: string;
    attempts_left: number | null;
    attempts: { n: number; time: string }[];
    last: string | null;
    last_time: string;
    reason: string;
    record_error: string | null;
    auto_confirm?: boolean | null;
    confirm_in_s?: number | null;
    deadline_in_s?: number | null;
  } | null;
  resolved: { slot: string; outcome: string; by: string; caller: string; reason: string; time: string } | null;
};

/** One line of the board's boot history (Lemnos `system.slots.boots`), oldest first as the board keeps it. */
export type BootEntry = {
  n: number;
  /** `YYYY-MM-DDTHH:MM:SSZ` by the board's clock; a year before 2000 means its clock was not set. */
  utc: string;
  slot: string;
  outcome: "on-trial" | "confirmed" | "fell-back" | "unknown" | string;
  reset: string;
  /** `by:<caller>` when someone asked for the restart, `-` otherwise. */
  requested: string;
};

export type Slots =
  | { state: "ok"; list: SlotList; boots?: BootEntry[]; boots_error?: string }
  | { state: "none" }
  | { state: "not-reported" }
  | { state: "error"; error: string };

export type Install = {
  stage: "preparing" | "waiting" | "sending" | "installing" | "unknown" | "done" | "failed" | "cancelled";
  percent: number | null;
  detail: string;
  /** Set while the install waits out a busy board, or one that takes no more of the file: the line to show in
   *  place of the stage's own. */
  busy?: string;
  final: boolean;
  /** The row's title: the image's own version, or "New slot" until the check has read it. */
  title: string;
  file: string;
  sent: number | null;
  total: number | null;
  /** Installed slot id when `stage === "done"`. */
  slot?: string;
  /** Refused for an image of another product than the board runs (a slot keeps the board's /data): the two
   *  products. The person may send it again keeping the data. */
  other_product?: { image: string; running: string };
};

export type BoardRing = {
  resource: string;
  contract: string;
  /** The LED count the board reports; null when it reports none. */
  pixel_count: number | null;
  pixels?: [number, number, number, number][] | null;
  brightness?: number | null;
  locating?: boolean | null;
  layer?: string | null;
  state?: string | null;
  pattern?: string | null;
  look?: string | null;
  state_source?: "lemnos" | "synced" | "not_reported";
};

export type BoardView = {
  id: string;
  reach: "orion" | "none";
  read_ms: number;
  said: { what: string; ok: boolean; words: string; at_ms: number } | null;
  /** A call the board keeps answering busy is being sent again: for how long, and until when it is a refusal. */
  busy?: { for_s: number };
  connection?: { live: true } | { live: false; reason: string; stale_ms: number };
  hardware?: BoardDevice[];
  health?: BoardHealth;
  cameras?: BoardCamera[];
  /** The board's unit names; empty when it lists none. */
  units?: string[];
  ring?: BoardRing | null;
  can_locate?: boolean;
  /** The board's own UI settings, as its `settings` topic last said them (HeliOS api/board.toml `shape.settings`);
   *  null until it has. `brightness` is its LEDs' and backlight's, in percent. */
  board_settings?: { brightness?: number } | null;
  /** A line's wall time when the board's clock is set (`wall_ms`), and always its time since the board started. */
  logs?: { wall_ms: number | null; boot_ms: number; text: string }[];
  logs_missed?: number;
  actions?: BoardAction[] | null;
  actions_error?: string;
  slots?: Slots | null;
  install?: Install;
  /** A microcontroller the app's local server serves on a USB serial port (atlas-board `hosted`). */
  hosted?: {
    resource: string;
    offers: string[];
    port: string | null;
    /** What the board said outside any frame as its last session ended, as Orion kept it: its own bytes, shown as
     *  plain text. `kind` names the fault the words say, null when they say none (then they are only last words).
     *  `current` while the board has not come back since. */
    last_fault: { text: string; kind: "panic" | "watchdog" | "brownout" | null; at_ms: number; current: boolean } | null;
    /** The panic that ended the board's boot before, as the board kept it across its restart (the message, where, and
     *  the backtrace's addresses): its own text, shown plain. Null when the board said none. */
    last_panic: string | null;
    /** The newest `board_fast` sample: the board's milliseconds since it started, and its numbers by name. Null
     *  when the board's sample says it is not live. */
    fast: { ts_ms: number; scalars: Record<string, number> } | null;
  };
};
