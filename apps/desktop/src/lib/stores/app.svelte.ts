// The app's state: the latest value of every topic the core publishes. A page reads a topic
// with `topic(name)`; it is `undefined` until the core has said it once.

import { call, follow, type Snapshot, type Update } from "../api/client";
import { type LinkLoss, holdLeft, shownLoss } from "../api/linkHold";
import { tagCamera } from "../vision/cameraResults";
import type { Inventory, Job, Scan, Settings } from "../api/types";

export const app = $state({
  /** The first snapshot has arrived. Until then pages show what they show with no data. */
  ready: false,
  version: "",
  mode: "real" as "real" | "sim",
  /** The core could not be reached at all (a browser with no bridge). */
  unreachable: "" as string,
  /** Milliseconds since the epoch, moved once a second: what "now" and "5 s ago" are read against. */
  now: Date.now(),
});

const topics = $state<Record<string, unknown>>({});

export type FastTelemetry = {
  ts_ms: number;
  live: boolean;
  /** When the IMU's newest sample was taken (the board's own clock, µs), where Atlas follows the board's samples:
   * the same time again means the last sample sent again, not a new one. */
  imu_sample_us?: number;
  imu: {
    quat: [number, number, number, number] | null;
    accel: [number, number, number] | null;
    gyro: [number, number, number] | null;
    mag: [number, number, number] | null;
    euler: [number, number, number] | null;
    euler_fused?: boolean;
  };
  scalars: Record<string, number>;
  /** Real-time LED ring RGBW pixels (`[[r,g,b,w], ...]`), when reported by the board. */
  ring_pixels?: [number, number, number, number][] | null;
  pipeline?: Record<string, unknown> | null;
};

/** Topics read sample by sample, outside Svelte's reactivity: a board's 20 Hz hardware/IMU frames, and each tag
 * result, calibration message, 3D map, and stereo depth frame as the board makes it. */
const LIVE = ["board_fast:", "detections:", "calibration:", "map:", "depth:"];
const isLive = (name: string) => LIVE.some((prefix) => name.startsWith(prefix));
const liveLatest = new Map<string, unknown>();
const liveSubs = new Map<string, Set<(sample: unknown) => void>>();

/** Each sample of live topic `name` as it comes (the newest one at once, when there is one). */
export function subscribeLive<T>(name: string, fn: (sample: T) => void): () => void {
  let set = liveSubs.get(name);
  if (!set) {
    set = new Set();
    liveSubs.set(name, set);
  }
  const each = fn as (sample: unknown) => void;
  set.add(each);
  const existing = liveLatest.get(name);
  if (existing !== undefined) each(existing);
  return () => {
    set?.delete(each);
    if (set && set.size === 0) liveSubs.delete(name);
  };
}

/** Heavy visualization live topics coalesced to max 1 flush per vsync (drop-oldest latest-wins).
 *  `board_fast:` (IMU rate/integration) and `calibration:` remain per-sample so no IMU timestamps drop. */
const COALESCED_LIVE = ["detections:", "depth:", "map:"];
const isCoalescedLive = (name: string) => COALESCED_LIVE.some((prefix) => name.startsWith(prefix));
/** A detections sample waits beside the other cameras': each names one, and one's does not stand for another's. */
const pendingLive = new Map<string, { name: string; data: unknown }>();
const pendingKey = (name: string, data: unknown) =>
  name.startsWith("detections:") ? `${name} ${tagCamera(data as Record<string, unknown>)}` : name;
let liveFlushScheduled = false;

function scheduleLiveFlush() {
  if (liveFlushScheduled) return;
  liveFlushScheduled = true;
  const run = () => {
    liveFlushScheduled = false;
    if (pendingLive.size === 0) return;
    const batch = Array.from(pendingLive.values());
    pendingLive.clear();
    for (const { name, data } of batch) liveSubs.get(name)?.forEach((fn) => fn(data));
  };
  if (typeof requestAnimationFrame === "function" && !document.hidden) {
    requestAnimationFrame(run);
  } else {
    setTimeout(run, 16);
  }
}

function takeLive(name: string, data: unknown) {
  if (data === null || data === undefined) {
    liveLatest.delete(name);
    for (const [key, waiting] of pendingLive) if (waiting.name === name) pendingLive.delete(key);
    return;
  }
  if (typeof data !== "object") return;
  liveLatest.set(name, data);
  if (!liveSubs.has(name)) return;
  if (isCoalescedLive(name)) {
    // The newest goes last.
    const key = pendingKey(name, data);
    pendingLive.delete(key);
    pendingLive.set(key, { name, data });
    scheduleLiveFlush();
  } else {
    liveSubs.get(name)?.forEach((fn) => fn(data));
  }
}

/** Subscribe to 20 Hz non-reactive hardware/IMU frames (zero Svelte DOM churn). */
export function subscribeFast(boardId: string, fn: (frame: FastTelemetry) => void): () => void {
  return subscribeLive<FastTelemetry>(`board_fast:${boardId}`, fn);
}

export function topic<T>(name: string): T | undefined {
  return topics[name] as T | undefined;
}

const EMPTY_INVENTORY: Inventory = { devices: [], robots: [], activity: [] };

export const inventory = () => topic<Inventory>("inventory") ?? EMPTY_INVENTORY;
export const scan = () => topic<Scan>("scan");
export const jobs = () => topic<Job[]>("jobs") ?? [];
export const settings = () => topic<Settings>("settings");

function applyTheme() {
  const theme = settings()?.theme ?? "system";
  if (theme === "system") delete document.documentElement.dataset.theme;
  else document.documentElement.dataset.theme = theme;
}

// Coalesce reactive topic writes (`inventory`, `scan`, `board:<id>`, `jobs`) to at most 1 Svelte flush per vsync.
const pendingTopics = new Map<string, unknown>();
let topicFlushScheduled = false;

function flushPendingTopics() {
  topicFlushScheduled = false;
  if (pendingTopics.size === 0) return;
  let themeDirty = false;
  for (const [name, data] of pendingTopics) {
    if (data === null) delete topics[name];
    else topics[name] = data;
    if (name === "settings") themeDirty = true;
  }
  pendingTopics.clear();
  if (themeDirty) applyTheme();
}

function scheduleTopicFlush() {
  if (topicFlushScheduled) return;
  topicFlushScheduled = true;
  if (typeof requestAnimationFrame === "function" && !document.hidden) {
    requestAnimationFrame(flushPendingTopics);
  } else {
    setTimeout(flushPendingTopics, 0);
  }
}

/** The core link as last reported (null while it is up), and the timer that shows a held loss when its hold ends. */
let linkLoss: LinkLoss | null = null;
let linkTimer: ReturnType<typeof setTimeout> | undefined;

function showLink() {
  app.unreachable = shownLoss(linkLoss, Date.now(), app.ready);
  clearTimeout(linkTimer);
  const left = holdLeft(linkLoss, Date.now(), app.ready);
  if (left > 0) linkTimer = setTimeout(showLink, left);
}

/** The link was lost (why), or is back (""). A loss is shown once it has lasted past the hold (see linkHold.ts). */
function reportLink(lost: string) {
  if (lost === "") {
    linkLoss = null;
  } else if (linkLoss) {
    linkLoss.reason = lost;
  } else {
    linkLoss = { reason: lost, since: Date.now() };
  }
  showLink();
}

function onSnapshot(snapshot: Snapshot) {
  pendingTopics.clear();
  app.version = snapshot.version;
  app.mode = snapshot.mode;
  for (const name of Object.keys(topics)) if (!(name in snapshot.topics)) delete topics[name];
  for (const [name, data] of Object.entries(snapshot.topics)) {
    if (isLive(name)) {
      takeLive(name, data);
    } else {
      topics[name] = data;
    }
  }
  app.ready = true;
  reportLink("");
  applyTheme();
}

function onUpdate(update: Update) {
  if (isLive(update.topic)) {
    takeLive(update.topic, update.data);
    return;
  }
  pendingTopics.set(update.topic, update.data);
  scheduleTopicFlush();
}

/** Says a UI error to the app's log. Never throws. */
export function logUiError(place: string, error: unknown) {
  const message = error instanceof Error ? `${error.message}${error.stack ? ` | ${error.stack.split("\n").slice(0, 4).join(" < ")}` : ""}` : String(error);
  call("log.ui_error", { place, message }).catch(() => {});
}

/** A breadcrumb: what the person did just before. Never throws. */
export function breadcrumb(message: string) {
  call("log.breadcrumb", { message }).catch(() => {});
}

let reportingConsoleError = false;

export async function start() {
  setInterval(() => {
    if (!document.hidden) app.now = Date.now();
  }, 1000);
  document.addEventListener("visibilitychange", () => {
    if (!document.hidden) app.now = Date.now();
  });
  window.addEventListener("error", (event) => logUiError("window", event.error ?? event.message));
  window.addEventListener("unhandledrejection", (event) => logUiError("promise", event.reason));
  const origConsoleError = console.error.bind(console);
  console.error = (...args: unknown[]) => {
    origConsoleError(...args);
    if (!reportingConsoleError) {
      reportingConsoleError = true;
      try {
        const text = args
          .map((a) => (a instanceof Error ? a.message : typeof a === "string" ? a : JSON.stringify(a)))
          .join(" ")
          .slice(0, 600);
        if (text) logUiError("console.error", text);
      } catch {
        // Ignore serialization failures.
      } finally {
        reportingConsoleError = false;
      }
    }
  };
  // Failure rule: keep trying, at most five seconds apart.
  let wait = 250;
  for (;;) {
    try {
      await follow(onSnapshot, onUpdate, reportLink);
      return;
    } catch (error) {
      reportLink(error instanceof Error ? error.message : String(error));
      await new Promise((done) => setTimeout(done, wait));
      wait = Math.min(wait * 2, 5000);
    }
  }
}
