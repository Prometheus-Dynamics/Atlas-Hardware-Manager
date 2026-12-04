// The app's state: the latest value of every topic the core publishes. A page reads a topic
// with `topic(name)`; it is `undefined` until the core has said it once.

import { call, follow, type Snapshot, type Update } from "../api/client";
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
  imu: {
    quat: [number, number, number, number] | null;
    accel: [number, number, number] | null;
    gyro: [number, number, number] | null;
    mag: [number, number, number] | null;
    euler: [number, number, number] | null;
    euler_fused?: boolean;
  };
  scalars: Record<string, number>;
};

const fastLatest = new Map<string, FastTelemetry>();
const fastSubs = new Map<string, Set<(frame: FastTelemetry) => void>>();

/** Subscribe to 20 Hz non-reactive hardware/IMU frames (zero Svelte DOM churn). */
export function subscribeFast(boardId: string, fn: (frame: FastTelemetry) => void): () => void {
  const key = `board_fast:${boardId}`;
  let set = fastSubs.get(key);
  if (!set) {
    set = new Set();
    fastSubs.set(key, set);
  }
  set.add(fn);
  const existing = fastLatest.get(key);
  if (existing) fn(existing);
  return () => {
    set?.delete(fn);
    if (set && set.size === 0) fastSubs.delete(key);
  };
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

function onSnapshot(snapshot: Snapshot) {
  app.version = snapshot.version;
  app.mode = snapshot.mode;
  for (const name of Object.keys(topics)) if (!(name in snapshot.topics)) delete topics[name];
  for (const [name, data] of Object.entries(snapshot.topics)) {
    if (name.startsWith("board_fast:")) {
      if (data && typeof data === "object") {
        const frame = data as FastTelemetry;
        fastLatest.set(name, frame);
        fastSubs.get(name)?.forEach((fn) => fn(frame));
      }
    } else {
      topics[name] = data;
    }
  }
  app.ready = true;
  app.unreachable = "";
  applyTheme();
}

function onUpdate(update: Update) {
  if (update.topic.startsWith("board_fast:")) {
    if (update.data === null) {
      fastLatest.delete(update.topic);
    } else {
      const frame = update.data as FastTelemetry;
      fastLatest.set(update.topic, frame);
      fastSubs.get(update.topic)?.forEach((fn) => fn(frame));
    }
    return;
  }
  if (update.data === null) delete topics[update.topic];
  else topics[update.topic] = update.data;
  if (update.topic === "settings") applyTheme();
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
  setInterval(() => (app.now = Date.now()), 1000);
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
      await follow(onSnapshot, onUpdate);
      return;
    } catch (error) {
      app.unreachable = error instanceof Error ? error.message : String(error);
      await new Promise((done) => setTimeout(done, wait));
      wait = Math.min(wait * 2, 5000);
    }
  }
}
