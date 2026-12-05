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
};

/**
 * Returns a direct browser-native MJPEG `<img>` URL when available:
 * - HTTP MJPEG cameras (e.g. PhotonVision `http://<ip>:1181/stream.mjpg`) stream directly at full FPS.
 * - Orion preview topics (a Styx camera's `preview_topic`) stream directly via `helios-api`'s `/stream?topic=<topic>`
 *   endpoint in Web Mode or when a board `appUrl` (`http://<ip>:5800`) is known.
 * Consumers attach an `onerror` fallback to `startCameraStream` when direct MJPEG isn't served.
 */
export function directMjpegUrl(cam: BoardCamera | null, appUrl?: string | null): string | null {
  if (!cam) return null;
  if (cam.kind === "http" && cam.url) {
    return cam.url;
  }
  if (cam.kind === "topic" && cam.topic) {
    if (IS_WEB_MODE) {
      return `/stream?topic=${encodeURIComponent(cam.topic)}`;
    }
    if (appUrl && (appUrl.startsWith("http://") || appUrl.startsWith("https://"))) {
      return `${appUrl.replace(/\/+$/, "")}/stream?topic=${encodeURIComponent(cam.topic)}`;
    }
  }
  return null;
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
  // 0 = uncapped (zero artificial sleep floor so live feeds run toward full sensor FPS)
  const minGapMs = opts?.intervalMs ?? 0;

  const args =
    cam.kind === "http"
      ? { id: boardId, url: cam.url }
      : { id: boardId, topic: cam.topic, field: cam.field };

  void (async () => {
    while (alive) {
      const t0 = performance.now();
      try {
        const res = await call<{
          mime: string;
          data_base64?: string;
          data?: string;
          bytes?: number;
        } | null>("board.camera.frame", args);
        if (!alive) break;
        const b64 = res?.data_base64 ?? res?.data;
        if (b64) {
          consecutiveErrs = 0;
          const now = performance.now();
          const frameSize = res?.bytes ?? Math.round((b64.length * 3) / 4);
          if (lastFrameAt > 0) {
            const dt = now - lastFrameAt;
            if (dt > 4) {
              const instFps = 1000 / dt;
              const instBps = (frameSize * 1000) / dt;
              smoothFps = smoothFps === 0 ? instFps : smoothFps * 0.65 + instFps * 0.35;
              smoothBps = smoothBps === 0 ? instBps : smoothBps * 0.65 + instBps * 0.35;
            }
          }
          lastFrameAt = now;
          onFrame({
            src: `data:${res!.mime};base64,${b64}`,
            fps: Math.round(smoothFps),
            bytes: frameSize,
            bytesPerSec: smoothBps,
            status: "live",
          });
        }
      } catch {
        if (!alive) break;
        consecutiveErrs++;
        if (consecutiveErrs >= 3) {
          onFrame({ src: "", fps: 0, bytes: 0, bytesPerSec: 0, status: "error" });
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
          await new Promise((r) => requestAnimationFrame(r));
        }
      } else {
        // Yield cleanly to browser paint without imposing an artificial frame delay.
        await new Promise((r) => requestAnimationFrame(r));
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

function styxEntryId(entry: StyxEntry): string {
  const v = entry.id ?? entry.camera ?? entry.name ?? entry.sensor_id;
  return typeof v === "string" ? v.trim() : "";
}

/** The preview topic an entry names, or null when its camera has no preview. */
export function styxPreviewTopic(entry: StyxEntry): string | null {
  return typeof entry.preview_topic === "string" && entry.preview_topic.length > 0 ? entry.preview_topic : null;
}

/**
 * The `styx.list` entry of the camera shown. Each entry carries `preview_topic`, the topic's real name (Styx
 * b6296888): the image's service config sets it, so it is read from the entry and never formed from the camera's id
 * (on a Raze the camera `lemnos:cam0-sensor` previews on `styx.cam0.preview`). When the entries name their preview
 * topics, the shown topic decides, and a camera that is none of them has no entry. Only a reply without
 * `preview_topic` (an older Styx) is matched by `target` (an id, or the topic's stem) as before.
 */
export function styxEntryFor(entries: StyxEntry[], cam: BoardCamera | null, target?: string): StyxEntry | null {
  if (cam?.kind === "topic") {
    const byTopic = entries.find((entry) => styxPreviewTopic(entry) === cam.topic);
    if (byTopic) return byTopic;
    if (entries.some((entry) => "preview_topic" in entry)) return null;
  }
  const want = (target ?? fallbackStyxCameraName(cam)).toLowerCase();
  return (
    entries.find((entry) => {
      const id = styxEntryId(entry).toLowerCase();
      return id.length > 0 && (id === want || id.includes(want) || want.includes(id));
    }) ?? (entries.length === 1 ? entries[0]! : null)
  );
}

export function fallbackStyxCameraName(cam: BoardCamera | null): string {
  if (!cam) return "cam0";
  if (cam.kind === "topic") {
    const m = /^styx\.([^.]+)\./.exec(cam.topic);
    if (m?.[1]) return m[1];
  }
  return cam.name.replace(/\s+/g, "").toLowerCase() || "cam0";
}

/**
 * Resolve the exact Styx camera identifier via `styx.list` (e.g. `"lemnos:cam0-sensor"` on Raze
 * where the preview topic stem is `"cam0"`). Falls back cleanly to `fallbackStyxCameraName`.
 */
export async function resolveStyxCameraId(
  boardId: string,
  cam: BoardCamera | null,
  actionNames: Set<string>,
): Promise<string> {
  const stem = fallbackStyxCameraName(cam);
  if (!boardId) return stem;
  // Note: `styx.list` may be a node-level Orion action not listed in Lemnos `catalog`; try it
  // whenever `styx.*` preview topics exist or `styx.list` is advertised.
  const mayHaveStyx =
    actionNames.has("styx.list") ||
    (cam?.kind === "topic" && cam.topic.startsWith("styx."));
  if (!mayHaveStyx) return stem;
  try {
    const raw = await call<string>("board.action", {
      id: boardId,
      action: "styx.list",
    });
    const parsed = JSON.parse(raw);
    // The entry that names the shown topic as its preview is the camera, whatever its id looks like.
    if (cam?.kind === "topic") {
      const entries = styxListEntries(parsed);
      const byTopic = entries.find((entry) => styxPreviewTopic(entry) === cam.topic);
      const id = byTopic ? styxEntryId(byTopic) : "";
      if (id) return id;
    }
    const items: unknown[] = Array.isArray(parsed)
      ? parsed
      : Array.isArray(parsed?.cameras)
        ? parsed.cameras
        : Array.isArray(parsed?.devices)
          ? parsed.devices
          : [];
    const ids = items
      .map((item) => {
        if (typeof item === "string") return item.trim();
        if (item && typeof item === "object") {
          const o = item as Record<string, unknown>;
          const v = o.id ?? o.camera ?? o.name ?? o.sensor_id;
          return typeof v === "string" ? v.trim() : "";
        }
        return "";
      })
      .filter((s) => s.length > 0);
    if (ids.length === 0) return stem;

    const stemLo = stem.toLowerCase();
    const camIdLo = (cam?.id ?? "").toLowerCase();
    const camNameLo = (cam?.name ?? "").toLowerCase();

    const exact = ids.find((id) => {
      const lo = id.toLowerCase();
      return lo === stemLo || lo === camIdLo || lo === camNameLo;
    });
    if (exact) return exact;

    const token = ids.find((id) => {
      const lo = id.toLowerCase();
      return lo.includes(stemLo) || (camIdLo.length > 0 && lo.includes(camIdLo));
    });
    if (token) return token;

    if (ids.length === 1) return ids[0]!;
  } catch {
    // Fall back to topic stem if styx.list is unavailable or returns non-JSON.
  }
  return stem;
}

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
