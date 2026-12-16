// Shared flicker-free live camera frame fetcher, direct MJPEG URL resolver & Pop-out Stream Window launcher.
// Supports native direct HTTP MJPEG streams (PhotonVision `:1181`/`:1182` and HeliOS `:5800/stream?topic=...`)
// with automatic fallback to low-latency sequential `board.camera.frame` polling and live bandwidth tracking.
import { call } from "../api/client";
import { IS_WEB_MODE } from "../api/mode";
import type { BoardCamera } from "../board/types";

export type FrameUpdate = {
  src: string;
  fps: number;
  bytes: number;
  bytesPerSec: number;
  status: "live" | "waiting" | "error";
  /** Capture to now, from a Styx preview's capture time and the board's clock compared over Orion; null when unknown. */
  latencyMs: number | null;
  /** A Styx preview's source frame: its capture time (`CLOCK_MONOTONIC` ns of the board, SPV1 bytes 16..24) and the
   * preview's size; null for a frame with no Styx header. A reader of the same frames (the calibration session)
   * names them by that time, so its overlay is drawn on its own frame. */
  source?: { timestampNs: number; width: number; height: number } | null;
};

/**
 * A direct browser-native MJPEG `<img>` URL, where there is one:
 * - an HTTP MJPEG camera (PhotonVision's `http://<ip>:1181/stream.mjpg`) streams directly;
 * - in Web Mode (Atlas served by the board's own app) a preview topic streams from that same origin's
 *   `/stream?topic=<topic>`.
 * A board's preview topic is otherwise read over Orion (`board.camera.frame`), the one way to a board: never from an
 * HTTP port guessed beside it. That read also carries the preview's capture time, for its latency.
 */
export function directMjpegUrl(cam: BoardCamera | null, _appUrl?: string | null): string | null {
  if (!cam) return null;
  if (cam.kind === "http" && cam.url) {
    return cam.url;
  }
  if (cam.kind === "topic" && cam.topic && IS_WEB_MODE) {
    return `/stream?topic=${encodeURIComponent(cam.topic)}`;
  }
  return null;
}

export type LoopbackStreamStats = {
  fps: number;
  bytes: number;
  bytes_per_sec: number;
  width: number;
  height: number;
  latency_ms: number | null;
  active: boolean;
  frame_seq?: number;
};

/**
 * Append a `view=<name>` slot tag (when given) and a cache-busting `_v=<nonce>` parameter (when `nonce > 0`)
 * to an HTTP/MJPEG URL so every viewer gets its own superseding server slot and WebKitGTK cleanly tears down
 * any stale EOF connection on reconnect. Never mutates `data:` URIs.
 */
export function withStreamNonce(url: string, nonce: number, view?: string): string {
  if (!url || url.startsWith("data:")) return url;
  const params: string[] = [];
  if (view) params.push(`view=${encodeURIComponent(view)}`);
  if (nonce > 0) params.push(`_v=${nonce}`);
  if (params.length === 0) return url;
  const sep = url.includes("?") ? "&" : "?";
  return `${url}${sep}${params.join("&")}`;
}

/**
 * Svelte action for native MJPEG `<img>` elements: explicitly clears `src` on destroy so WebKitGTK / libsoup3
 * immediately aborts the HTTP/1.1 multipart request instead of leaking a socket slot on unmount or `{#key}` swap.
 */
export function releaseMjpegImg(node: HTMLImageElement) {
  return {
    destroy() {
      node.removeAttribute("src");
      node.src = "";
    },
  };
}

/**
 * Liveness watchdog for native loopback MJPEG `<img>` streams:
 * - Polls `board.camera.stream_stats` (`active` / `frame_seq`) in Desktop mode.
 * - If the stream stops advancing (`frame_seq` frozen >= `stallMs` or `!active` for `stallMs` after `graceMs`),
 *   invokes `onStall()` (throttled to `cooldownMs`), resetting `lastSeq` and granting a fresh grace window.
 * - Also triggers recovery when returning to a hidden tab/window after a stall.
 */
export function watchMjpegLiveness(
  boardId: string,
  cam: BoardCamera,
  onStall: () => void,
  opts?: { pollMs?: number; graceMs?: number; stallMs?: number; cooldownMs?: number },
): () => void {
  const pollMs = opts?.pollMs ?? 1500;
  const graceMs = opts?.graceMs ?? 3500;
  const stallMs = opts?.stallMs ?? 4000;
  const cooldownMs = opts?.cooldownMs ?? 4500;

  let alive = true;
  let graceUntil = performance.now() + graceMs;
  let lastSeq = -1;
  let lastAdvanceAt = performance.now();
  let lastStallFire = 0;
  let hiddenAt: number | null = null;

  const fireStall = (now: number) => {
    if (!alive || now - lastStallFire < cooldownMs) return;
    lastStallFire = now;
    lastSeq = -1;
    lastAdvanceAt = now;
    graceUntil = now + graceMs;
    onStall();
  };

  let timer: number | null = null;
  if (!IS_WEB_MODE && boardId && cam.kind === "topic" && cam.topic) {
    timer = window.setInterval(() => {
      if (!alive || document.visibilityState === "hidden") return;
      void fetchLoopbackStreamStats(boardId, cam).then((st) => {
        if (!alive) return;
        const now = performance.now();
        const seq = typeof st?.frame_seq === "number" ? st.frame_seq : -1;
        if (st?.active && (seq > lastSeq || (seq < 0 && st.fps > 0))) {
          if (seq > lastSeq) lastSeq = seq;
          lastAdvanceAt = now;
          return;
        }
        if (now < graceUntil) return;
        if (now - lastAdvanceAt >= stallMs) {
          fireStall(now);
        }
      });
    }, pollMs);
  }

  const onVisibility = () => {
    const now = performance.now();
    if (document.visibilityState === "hidden") {
      hiddenAt = now;
      return;
    }
    const wasHiddenLong = hiddenAt !== null && now - hiddenAt >= stallMs;
    hiddenAt = null;
    if (wasHiddenLong || (now >= graceUntil && now - lastAdvanceAt >= stallMs)) {
      fireStall(now);
    }
  };

  const onFocus = () => {
    const now = performance.now();
    if (now >= graceUntil && now - lastAdvanceAt >= stallMs) {
      fireStall(now);
    }
  };

  document.addEventListener("visibilitychange", onVisibility);
  window.addEventListener("focus", onFocus);

  return () => {
    alive = false;
    if (timer !== null) window.clearInterval(timer);
    document.removeEventListener("visibilitychange", onVisibility);
    window.removeEventListener("focus", onFocus);
  };
}

/**
 * Resolves a zero-base64 native browser MJPEG `<img src>` URL:
 * - HTTP cameras: direct camera URL
 * - Web Mode (`:5800`): same-origin `/stream?topic=...`
 * - Atlas Desktop: local loopback MJPEG proxy (`http://127.0.0.1:<port>/mjpeg?...`) fed directly
 *   from the board's Orion preview subscription with zero base64/JSON/IPC overhead.
 */
export async function resolveMjpegUrl(boardId: string, cam: BoardCamera | null): Promise<string | null> {
  if (!cam) return null;
  if (boardId === "virtual:studio" || cam.id === "virtual:cam0") return null;
  const direct = directMjpegUrl(cam);
  if (direct) return direct;
  if (!boardId || cam.kind !== "topic" || !cam.topic) return null;
  try {
    const res = await call<{ url?: string | null } | null>("board.camera.stream_url", {
      id: boardId,
      topic: cam.topic,
      field: cam.field || "frame",
    });
    return typeof res?.url === "string" && res.url.length > 0 ? res.url : null;
  } catch {
    return null;
  }
}

export async function fetchLoopbackStreamStats(
  boardId: string,
  cam: BoardCamera,
): Promise<LoopbackStreamStats | null> {
  if (!boardId || cam.kind !== "topic" || !cam.topic) return null;
  try {
    const res = await call<LoopbackStreamStats | null>("board.camera.stream_stats", {
      id: boardId,
      topic: cam.topic,
      field: cam.field || "frame",
    });
    return res && typeof res === "object" ? res : null;
  } catch {
    return null;
  }
}

export function startCameraStream(
  boardId: string,
  cam: BoardCamera,
  onFrame: (u: FrameUpdate) => void,
  opts?: { intervalMs?: number },
): () => void {
  if (boardId === "virtual:studio" || cam.id === "virtual:cam0") {
    let alive = true;
    let stopVirtual: (() => void) | null = null;
    void import("./virtualCamera.svelte").then((mod) => {
      if (!alive) return;
      stopVirtual = mod.subscribeVirtualCameraStream(onFrame);
    });
    return () => {
      alive = false;
      stopVirtual?.();
    };
  }
  let alive = true;
  let lastFrameAt = 0;
  let smoothFps = 0;
  let smoothBps = 0;
  let consecutiveErrs = 0;
  /** The capture time of the last frame handed on: a read that gives the same frame again is not a new frame, so it
   *  is neither shown again nor counted in the rate (a preview that names its frames; one that does not counts every
   *  read, as before). */
  let lastTs: number | null = null;
  /** The frames of about the last second: (arrival ms, capture ms or null). The rate is counted over them, from their
   *  capture times when the preview names them (the camera's own spacing, not the transport's jitter), else from when
   *  they arrived. */
  const recent: [number, number | null][] = [];
  // 0 = uncapped (zero artificial sleep floor so live feeds run toward full sensor FPS)
  const minGapMs = opts?.intervalMs ?? 0;

  const args =
    cam.kind === "http"
      ? { id: boardId, url: cam.url }
      : { id: boardId, topic: cam.topic, field: cam.field };

  void (async () => {
    let repeatCount = 0;
    while (alive) {
      const t0 = performance.now();
      let wasRepeat = false;
      try {
        const res = await call<{
          mime: string;
          data_base64?: string;
          data?: string;
          bytes?: number;
          preview?: { latency_ms?: number | null; timestamp_ns?: number; width?: number; height?: number } | null;
        } | null>("board.camera.frame", args);
        if (!alive) break;
        const b64 = res?.data_base64 ?? res?.data;
        const ts = typeof res?.preview?.timestamp_ns === "number" ? res.preview.timestamp_ns : null;
        const repeat = ts !== null && ts === lastTs;
        wasRepeat = repeat;
        if (repeat) {
          consecutiveErrs = 0;
          repeatCount = Math.min(repeatCount + 1, 8);
        }
        if (b64 && !repeat) {
          repeatCount = 0;
          lastTs = ts;
          consecutiveErrs = 0;
          const now = performance.now();
          const frameSize = res?.bytes ?? Math.round((b64.length * 3) / 4);
          if (lastFrameAt > 0) {
            const dt = now - lastFrameAt;
            if (dt > 2) {
              const instBps = (frameSize * 1000) / dt;
              smoothBps = smoothBps === 0 ? instBps : smoothBps * 0.65 + instBps * 0.35;
            }
          }
          lastFrameAt = now;
          recent.push([now, ts === null ? null : ts / 1e6]);
          while (recent.length > 2 && now - recent[0]![0] > 1000) recent.shift();
          const first = recent[0]!;
          const span = ts !== null && first[1] !== null ? ts / 1e6 - first[1] : now - first[0];
          if (recent.length > 1 && span > 0) smoothFps = ((recent.length - 1) * 1000) / span;
          onFrame({
            src: `data:${res!.mime};base64,${b64}`,
            fps: Math.round(smoothFps),
            bytes: frameSize,
            bytesPerSec: smoothBps,
            status: "live",
            latencyMs: typeof res?.preview?.latency_ms === "number" ? res.preview.latency_ms : null,
            source:
              typeof res?.preview?.timestamp_ns === "number"
                ? {
                    timestampNs: res.preview.timestamp_ns,
                    width: res.preview.width ?? 0,
                    height: res.preview.height ?? 0,
                  }
                : null,
          });
        }
      } catch {
        if (!alive) break;
        consecutiveErrs++;
        if (consecutiveErrs >= 3) {
          onFrame({ src: "", fps: 0, bytes: 0, bytesPerSec: 0, status: "error", latencyMs: null });
        }
      }
      const elapsed = performance.now() - t0;
      if (consecutiveErrs > 0) {
        const wait = Math.min(1200, 250 * consecutiveErrs);
        await new Promise((r) => setTimeout(r, wait));
      } else if (minGapMs > 0) {
        const wait = Math.max(0, minGapMs - elapsed);
        if (wait > 1) {
          await new Promise((r) => setTimeout(r, wait));
        } else {
          await new Promise((r) => setTimeout(r, 0));
        }
      } else if (wasRepeat) {
        // Gentle backoff when polling faster than camera capture rate (avoids tight IPC spin).
        await new Promise((r) => setTimeout(r, Math.min(8, 2 + repeatCount)));
      } else {
        // Yield cleanly to macrotask queue without imposing a 16.6 ms rAF ceiling on >60 FPS cameras.
        await new Promise((r) => setTimeout(r, 0));
      }
    }
  })();

  return () => {
    alive = false;
  };
}

export type StyxEntry = Record<string, unknown>;

/** The cameras of a `styx.list` reply (`{"cameras":[...]}`; older replies were a bare list or `devices`). */
export function styxListEntries(reply: unknown): StyxEntry[] {
  const doc = reply as { cameras?: unknown; devices?: unknown } | null;
  const items: unknown[] = Array.isArray(reply)
    ? reply
    : Array.isArray(doc?.cameras)
      ? doc.cameras
      : Array.isArray(doc?.devices)
        ? doc.devices
        : [];
  return items.filter((item): item is StyxEntry => item !== null && typeof item === "object");
}

/** The preview topic an entry names, or null when its camera has no preview. */
export function styxPreviewTopic(entry: StyxEntry): string | null {
  return typeof entry.preview_topic === "string" && entry.preview_topic.length > 0 ? entry.preview_topic : null;
}

/**
 * Normalizes a Styx camera identifier by stripping any Orion preview topic prefix/suffix:
 * - `"styx.lemnos:cam0-sensor.preview"` -> `"lemnos:cam0-sensor"`
 * - `"styx.usb:xhci-hcd.1-1.preview"` -> `"usb:xhci-hcd.1-1"`
 * - `"lemnos:cam0-sensor"` -> `"lemnos:cam0-sensor"`
 * Leaves raw `"topic:..."` identifiers untouched so callers can still skip non-Styx topics.
 */
export function normalizeStyxCameraId(raw: string): string {
  const s = raw.trim();
  if (!s) return "";
  if (s.startsWith("topic:")) return s;
  return s.replace(/^styx\./i, "").replace(/\.preview$/i, "");
}

/**
 * Resolves the canonical Styx camera ID for calibration, mount, and pipeline lookups.
 * Prefers `cam.styx?.camera` whenever populated, else normalizes `styx.<cam>.preview` / `cam.id`.
 */
export function resolveStyxCameraId(cam: BoardCamera | null | undefined): string {
  if (!cam) return "";
  if (cam.kind === "topic" && cam.styx?.camera?.trim()) {
    return normalizeStyxCameraId(cam.styx.camera);
  }
  if (cam.kind === "topic" && /^styx\./i.test(cam.topic)) {
    return normalizeStyxCameraId(cam.topic);
  }
  return normalizeStyxCameraId(cam.id);
}

/**
 * The Styx camera a preview belongs to, as Styx's listing (`styx.cameras`) names it: the id for `styx.*` calls. Empty
 * for a camera Styx does not list (a PhotonVision stream, a device's own frames).
 */
export function styxCameraId(cam: BoardCamera | null): string {
  if (!cam) return "";
  if (cam.kind === "topic" && cam.styx?.camera?.trim()) {
    return normalizeStyxCameraId(cam.styx.camera);
  }
  if (cam.kind === "topic" && /^styx\./i.test(cam.topic)) {
    return normalizeStyxCameraId(cam.topic);
  }
  if (/^styx\./i.test(cam.id)) {
    return normalizeStyxCameraId(cam.id);
  }
  return "";
}

/** The `styx.list` entry of a Styx camera, by its id. */
export function styxEntryFor(entries: StyxEntry[], camera: string): StyxEntry | null {
  if (!camera) return null;
  return entries.find((entry) => entry.id === camera) ?? null;
}

export type SyncedFrame = {
  bitmap: ImageBitmap;
  timestampNs: number | null;
  captureNs: number | null;
  seq: number | null;
  width: number;
  height: number;
  bytes: number;
  receivedAtMs: number;
  fps: number;
};

/** Tight 4-frame ImageBitmap match ring for timestamp-locked detection overlays with zero GPU leak. */
export class SyncedFrameRing {
  #frames: SyncedFrame[] = [];
  readonly #cap: number;

  constructor(capacity = 4) {
    this.#cap = Math.max(2, Math.min(8, capacity));
  }

  push(frame: SyncedFrame): void {
    this.#frames.push(frame);
    while (this.#frames.length > this.#cap) {
      const evicted = this.#frames.shift();
      try {
        evicted?.bitmap.close();
      } catch {
        // Ignore already-closed bitmaps.
      }
    }
  }

  latest(): SyncedFrame | null {
    return this.#frames.length > 0 ? this.#frames[this.#frames.length - 1]! : null;
  }

  /** Finds the frame matching `targetNs` (`X-Timestamp-Ns` or `X-Capture-Ns`) within `toleranceNs`, else latest. */
  match(targetNs: number | null, toleranceNs = 45_000_000): SyncedFrame | null {
    if (this.#frames.length === 0) return null;
    if (targetNs === null || !Number.isFinite(targetNs) || targetNs <= 0) {
      return this.latest();
    }
    let best: SyncedFrame | null = null;
    let bestDiff = Infinity;
    for (const f of this.#frames) {
      for (const candidate of [f.timestampNs, f.captureNs]) {
        if (candidate === null || candidate <= 0) continue;
        const diff = Math.abs(candidate - targetNs);
        if (diff < bestDiff) {
          bestDiff = diff;
          best = f;
        }
      }
    }
    return best && bestDiff <= toleranceNs ? best : this.latest();
  }

  clear(): void {
    for (const f of this.#frames) {
      try {
        f.bitmap.close();
      } catch {
        // Ignore
      }
    }
    this.#frames = [];
  }
}

function findSequence(hay: Uint8Array, needle: Uint8Array, from = 0): number {
  const limit = hay.length - needle.length;
  for (let i = Math.max(0, from); i <= limit; i++) {
    let ok = true;
    for (let j = 0; j < needle.length; j++) {
      if (hay[i + j] !== needle[j]) {
        ok = false;
        break;
      }
    }
    if (ok) return i;
  }
  return -1;
}

const CRLF2 = new Uint8Array([13, 10, 13, 10]);

/**
 * Streams a `multipart/x-mixed-replace` MJPEG endpoint via `fetch()` + `ReadableStream`,
 * parsing per-frame `X-Timestamp-Ns`, `X-Capture-Ns`, and `X-Frame-Seq` headers and decoding
 * directly to `ImageBitmap` with zero backlog. Calls `onFallback()` immediately if `fetch()`
 * cannot read multipart headers (e.g. CORS or opaque response) so the caller can fall back to `<img>`.
 */
export function startSyncedMjpegStream(
  url: string,
  onFrame: (frame: SyncedFrame) => void,
  onFallback: () => void,
): () => void {
  if (typeof fetch !== "function" || typeof createImageBitmap !== "function") {
    onFallback();
    return () => {};
  }
  const ac = new AbortController();
  let alive = true;
  let decoding = false;
  let pending: { bytes: Uint8Array; mime: string; tsNs: number | null; capNs: number | null; seq: number | null } | null = null;
  const recentMs: number[] = [];

  async function pumpDecode() {
    if (decoding || !alive) return;
    decoding = true;
    try {
      while (alive && pending) {
        const job = pending;
        pending = null;
        try {
          const blob = new Blob([job.bytes as BlobPart], { type: job.mime || "image/jpeg" });
          const bitmap = await createImageBitmap(blob);
          if (!alive) {
            bitmap.close();
            break;
          }
          const now = performance.now();
          recentMs.push(now);
          while (recentMs.length > 2 && now - recentMs[0]! > 1000) recentMs.shift();
          const span = recentMs.length >= 2 ? now - recentMs[0]! : 0;
          const fps = span > 40 ? Math.round(((recentMs.length - 1) * 1000) / span) : 0;
          onFrame({
            bitmap,
            timestampNs: job.tsNs,
            captureNs: job.capNs,
            seq: job.seq,
            width: bitmap.width,
            height: bitmap.height,
            bytes: job.bytes.byteLength,
            receivedAtMs: now,
            fps,
          });
        } catch {
          // Drop malformed JPEG frame cleanly and move to the latest frame.
        }
      }
    } finally {
      decoding = false;
    }
  }

  void (async () => {
    try {
      const resp = await fetch(url, { signal: ac.signal, cache: "no-store" });
      if (!alive) return;
      const ct = resp.headers.get("content-type") ?? "";
      const boundaryMatch = /boundary=([^;\s]+)/i.exec(ct);
      if (!resp.ok || !resp.body || !boundaryMatch) {
        onFallback();
        return;
      }
      const rawBoundary = boundaryMatch[1]!.replace(/^["']|["']$/g, "");
      const markerStr = rawBoundary.startsWith("--") ? rawBoundary : `--${rawBoundary}`;
      const marker = new TextEncoder().encode(markerStr);
      const reader = resp.body.getReader();
      let buf = new Uint8Array(0);
      const decoder = new TextDecoder();

      while (alive) {
        const { done, value } = await reader.read();
        if (done || !alive) break;
        if (!value || value.byteLength === 0) continue;
        // Append chunk cleanly, bounding buffer to 2 MiB so a stalled decoder never bloats memory.
        const merged = new Uint8Array(buf.length + value.length);
        merged.set(buf, 0);
        merged.set(value, buf.length);
        buf = merged.length > 2 * 1024 * 1024 ? merged.subarray(merged.length - 1024 * 1024) : merged;

        while (alive) {
          const bIdx = findSequence(buf, marker, 0);
          if (bIdx < 0) break;
          const hdrStart = bIdx + marker.length;
          const hdrEnd = findSequence(buf, CRLF2, hdrStart);
          if (hdrEnd < 0) {
            if (bIdx > 0) buf = buf.subarray(bIdx);
            break;
          }
          const hdrText = decoder.decode(buf.subarray(hdrStart, hdrEnd));
          let contentLength = -1;
          let mime = "image/jpeg";
          let tsNs: number | null = null;
          let capNs: number | null = null;
          let seq: number | null = null;
          for (const line of hdrText.split(/\r?\n/)) {
            const colon = line.indexOf(":");
            if (colon < 0) continue;
            const k = line.slice(0, colon).trim().toLowerCase();
            const v = line.slice(colon + 1).trim();
            if (k === "content-length") {
              const n = Number.parseInt(v, 10);
              if (Number.isFinite(n) && n > 0) contentLength = n;
            } else if (k === "content-type" && v) {
              mime = v;
            } else if (k === "x-timestamp-ns") {
              const n = Number(v);
              if (Number.isFinite(n) && n > 0) tsNs = n;
            } else if (k === "x-capture-ns") {
              const n = Number(v);
              if (Number.isFinite(n) && n > 0) capNs = n;
            } else if (k === "x-frame-seq") {
              const n = Number.parseInt(v, 10);
              if (Number.isFinite(n) && n >= 0) seq = n;
            }
          }
          const bodyStart = hdrEnd + 4;
          let bodyEnd = -1;
          let nextOffset = -1;
          if (contentLength > 0) {
            if (buf.length < bodyStart + contentLength) {
              if (bIdx > 0) buf = buf.subarray(bIdx);
              break;
            }
            bodyEnd = bodyStart + contentLength;
            nextOffset = bodyEnd;
          } else {
            const nextBoundary = findSequence(buf, marker, bodyStart);
            if (nextBoundary < 0) {
              if (bIdx > 0) buf = buf.subarray(bIdx);
              break;
            }
            bodyEnd = nextBoundary >= 2 && buf[nextBoundary - 2] === 13 && buf[nextBoundary - 1] === 10
              ? nextBoundary - 2
              : nextBoundary;
            nextOffset = nextBoundary;
          }
          if (bodyEnd > bodyStart) {
            // Overwrite pending so we always decode the freshest frame with zero backlog!
            pending = { bytes: buf.slice(bodyStart, bodyEnd), mime, tsNs, capNs, seq };
            void pumpDecode();
          }
          buf = buf.subarray(nextOffset);
        }
      }
    } catch {
      if (alive) onFallback();
    }
  })();

  return () => {
    alive = false;
    pending = null;
    ac.abort();
  };
}

/** True hardware sensor capture FPS reported by `styx.list` (`measured_milli / 1000` or `measured_fps`), or null if unknown. */
export function sensorFpsFromStyxEntry(entry: StyxEntry | null | undefined): number | null {
  if (!entry) return null;
  const milli = typeof entry.measured_milli === "number" ? entry.measured_milli : null;
  if (milli !== null && Number.isFinite(milli) && milli > 0) {
    return Math.round((milli / 1000) * 10) / 10;
  }
  const direct = typeof entry.measured_fps === "number" ? entry.measured_fps : null;
  if (direct !== null && Number.isFinite(direct) && direct > 0) {
    return Math.round(direct * 10) / 10;
  }
  return null;
}

export {
  cameraIdentifiers,
  cameraMatchesTarget,
  camerasMatch,
  filterLiveCameras,
  filterRealCameras,
  findMatchingCamera,
  isRealCamera,
  isReplayCamera,
  isStereoCameraCandidate,
} from "./cameraMatch";

export async function openPopoutStream(boardId: string, camId: string, title?: string) {
  const hash = `#/stream/${encodeURIComponent(boardId)}/${encodeURIComponent(camId)}`;
  if (IS_WEB_MODE) {
    const w = window.open(
      `${location.origin}${location.pathname}${hash}`,
      `atlas-stream-${boardId}-${camId}`,
      "width=960,height=640",
    );
    if (!w) location.hash = hash.slice(1);
    return;
  }
  try {
    const res = await call<{ opened?: boolean; fallback?: boolean; hash?: string }>("window.open_stream", {
      id: boardId,
      cam: camId,
      title,
    });
    if (res && (!res.opened || res.fallback)) {
      const targetHash = res.hash ?? hash;
      const w = window.open(
        `${location.origin}${location.pathname}${targetHash}`,
        `atlas-stream-${boardId}-${camId}`,
        "width=960,height=640",
      );
      if (!w) location.hash = targetHash.slice(1);
    }
  } catch {
    const w = window.open(
      `${location.origin}${location.pathname}${hash}`,
      `atlas-stream-${boardId}-${camId}`,
      "width=960,height=640",
    );
    if (!w) location.hash = hash.slice(1);
  }
}
