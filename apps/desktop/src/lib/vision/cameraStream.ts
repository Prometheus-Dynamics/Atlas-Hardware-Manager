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
};

/**
 * Resolves a zero-base64 native browser MJPEG `<img src>` URL:
 * - HTTP cameras: direct camera URL
 * - Web Mode (`:5800`): same-origin `/stream?topic=...`
 * - Atlas Desktop: local loopback MJPEG proxy (`http://127.0.0.1:<port>/mjpeg?...`) fed directly
 *   from the board's Orion preview subscription with zero base64/JSON/IPC overhead.
 */
export async function resolveMjpegUrl(boardId: string, cam: BoardCamera | null): Promise<string | null> {
  if (!cam) return null;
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
 * The Styx camera a preview belongs to, as Styx's listing (`styx.cameras`) names it: the id for `styx.*` calls. Empty
 * for a camera Styx does not list (a PhotonVision stream, a device's own frames). Never formed from a topic or a name.
 */
export function styxCameraId(cam: BoardCamera | null): string {
  return cam?.kind === "topic" ? (cam.styx?.camera ?? "") : "";
}

/** The `styx.list` entry of a Styx camera, by its id. */
export function styxEntryFor(entries: StyxEntry[], camera: string): StyxEntry | null {
  if (!camera) return null;
  return entries.find((entry) => entry.id === camera) ?? null;
}

export {
  cameraIdentifiers,
  cameraMatchesTarget,
  camerasMatch,
  filterRealCameras,
  findMatchingCamera,
  isRealCamera,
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
