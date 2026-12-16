// The facts the core sends (apps/desktop/src-tauri/src/view.rs). The words and colours a person
// sees for them are decided in the UI, from the mockups.

export type DeviceState = "running" | "recovery" | "boot-rom" | "removable-disk" | "robot-device";

export type LemnosState =
  | { state: "absent" }
  | { state: "answering" }
  | { state: "not-answering"; reason: string }
  | { state: "revision-mismatch"; reason: string };

export type DeviceKey = { family: string; serial: string } | { node: string } | Record<string, unknown>;

export type LinkKind =
  | { kind: "usb-network" }
  | { kind: "ethernet" }
  | { kind: "usb-serial" }
  | { kind: "usb-boot" }
  | { kind: "local-disk" }
  | { kind: "gateway"; via: DeviceKey }
  | { kind: "simulated" };

export type LinkSighting = { link: string; kind: LinkKind; address: string; last_seen_ms: number };

export type Identity = {
  key: DeviceKey;
  model: string | null;
  state: DeviceState;
  lemnos: LemnosState;
  versions: Record<string, string>;
  name: string | null;
  link: string;
  address: string;
  attributes: Record<string, string>;
};

export type Capability =
  | "info" | "update" | "recover" | "config" | "logs" | "telemetry" | "actions" | "gateway" | "open-ui"
  | "self-test" | "status" | "hardware-control" | "slots" | "install" | "files" | "shell" | "flash";

export type Device = {
  id: string;
  key: DeviceKey;
  name: string;
  identity: Identity;
  presence: "online" | "offline";
  health: "ok" | "away" | "fault";
  links: LinkSighting[];
  first_seen_ms: number;
  last_seen_ms: number;
  label: string | null;
  robot: string | null;
  shown: Capability[];
  offers_reported: boolean;
  /** What the catalog calls the model, when it knows it. */
  model_name: string | null;
  /** `controller`: a robot's controller that does not run Orion yet. */
  role: "controller" | null;
  /** Live Orion readiness for controllers, synced automatically on discovery & install/remove. */
  orion_ready?: boolean;
  /** When a controller is also reached as an Orion node under a separate key, its merged Orion id. */
  orion_id?: string | null;
  /** The default slot's version, once a slot list was read for the board (F4 fills it). */
  default_version: string | null;
  /** The board's serial (from its `family:serial` key), when known. */
  serial: string | null;
  /** The board's resolved IP address (from its Orion/network sighting), when known. */
  ip: string | null;
  /** The board's mDNS hostname (`*.local`), when known or derived. */
  mdns_host: string | null;
  /** Clickable web app URL on the board (e.g. `http://<ip>:5800`), when running with an IP. */
  app_url: string | null;
  /** Normalized physical USB port/path (e.g. `1-2`, `1-2.3`) when discovered over USB. */
  usb_port?: string | null;
  /** Offline board id absorbed into an online boot-ROM entry representing the same physical board. */
  merged_offline_id?: string | null;
  /** Live transitional status (e.g. `Bootloader · Updating…`, `Rebooting…`). */
  activity_status?: string | null;
};

export type Robot = { name: string; team: string | null; notes: string | null };

export type HistoryKind = "found" | "returned" | "absent" | "link-changed" | "changed" | "robot" | "power-cycle" | "label" | "folded" | "action" | "action-failed";

export type ActivityLine = { at_ms: number; level: "info" | "warn" | "err"; kind: HistoryKind; device: string; name: string; message: string };

export type Inventory = { devices: Device[]; robots: Robot[]; activity: ActivityLine[] };

export type ScanProblem = { family: string; link: string; error: string; timed_out: boolean; attempt: number; retry_in_ms: number };

export type Link = { id: string; kind: LinkKind; label: string };

export type Scan = { paused: boolean; links: Link[]; first_round_done: boolean; problems: ScanProblem[] };

export type JobStatus =
  | { status: "queued" } | { status: "running" } | { status: "paused" } | { status: "done" } | { status: "cancelled" }
  | { status: "retrying"; attempt: number; error: string; retry_in_ms: number }
  | { status: "unknown"; reason: string; checking: string | null }
  | { status: "failed"; reason: string }
  | { status: "interrupted"; reason: string };

export type Job = { id: number; kind: string; claim: { devices?: DeviceKey[] }; steps: string[]; completed: number; status: JobStatus };

export type CustomChannel = { name: string; url: string; enabled?: boolean };

export type Settings = {
  keep_last: number;
  security: boolean;
  channel: string;
  subscribed_channels?: string[];
  theme: "system" | "light" | "dark";
  custom_channels?: CustomChannel[];
  update_repo?: string;
  gateway_port?: number;
  gateway_lan?: boolean;
};

export type LocalServerStatus = {
  running: boolean;
  bind: string;
  port: number;
  clients: number;
  topics: number;
  started_at_ms: number | null;
  last_error?: string | null;
};

export type UsbGatewayPort = {
  path: string;
  usb?: {
    vid: string;
    pid: string;
    serial?: string | null;
    product?: string | null;
  } | null;
  state: "listening" | "serving" | "left_alone" | "waiting" | "released";
  device?: string | null;
  why?: string | null;
};

export type UsbGatewayStatus = {
  running: boolean;
  bind: string;
  port: number;
  requested_port: number;
  lan: boolean;
  url: string | null;
  lan_urls: string[];
  clients: number;
  serving_devices: number;
  started_at_ms: number | null;
  discovery_path?: string | null;
  note?: string | null;
  last_error?: string | null;
  ports: UsbGatewayPort[];
};
