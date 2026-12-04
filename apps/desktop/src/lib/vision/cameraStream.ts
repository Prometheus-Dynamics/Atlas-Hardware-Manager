// Shared flicker-free live camera frame fetcher & Pop-out Stream Window launcher.
// Uses a sequential async loop (no overlapping setInterval races!) and routes BOTH Orion
// preview topics (`styx.cam0.preview`) AND board HTTP MJPEG streams (`http://<ip>:1181/stream.mjpg`)
// cleanly through Rust `board.camera.frame` so there are zero CSP/CORS/taint issues.
import { call } from "../api/client";
import { IS_WEB_MODE } from "../api/mode";
import type { BoardCamera } from "../board/types";

export type FrameUpdate = {
  src: string;
  fps: number;
  bytes: number;
  status: "live" | "waiting" | "error";
};

export function startCameraStream(
  boardId: string,
  cam: BoardCamera,
  onFrame: (u: FrameUpdate) => void,
  opts?: { intervalMs?: number },
): () => void {
  let alive = true;
  let lastFrameAt = 0;
  let smoothFps = 0;
  let consecutiveErrs = 0;
  const minGapMs = opts?.intervalMs ?? 45;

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
          if (lastFrameAt > 0) {
            const dt = now - lastFrameAt;
            if (dt > 8) {
              const inst = 1000 / dt;
              smoothFps = smoothFps === 0 ? inst : smoothFps * 0.7 + inst * 0.3;
            }
          }
          lastFrameAt = now;
          onFrame({
            src: `data:${res!.mime};base64,${b64}`,
            fps: Math.round(smoothFps),
            bytes: res?.bytes ?? Math.round((b64.length * 3) / 4),
            status: "live",
          });
        }
      } catch {
        if (!alive) break;
        consecutiveErrs++;
        if (consecutiveErrs >= 3) {
          onFrame({ src: "", fps: 0, bytes: 0, status: "error" });
        }
      }
      const elapsed = performance.now() - t0;
      const wait = consecutiveErrs > 0 ? Math.min(1200, 250 * consecutiveErrs) : Math.max(4, minGapMs - elapsed);
      await new Promise((r) => setTimeout(r, wait));
    }
  })();

  return () => {
    alive = false;
  };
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
  if (!boardId || !actionNames.has("styx.list")) return stem;
  try {
    const raw = await call<string>("board.action", {
      id: boardId,
      action: "styx.list",
    });
    const parsed = JSON.parse(raw);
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

    // 1. Exact match
    const exact = ids.find((id) => {
      const lo = id.toLowerCase();
      return lo === stemLo || lo === camIdLo || lo === camNameLo;
    });
    if (exact) return exact;

    // 2. Token / prefix match (e.g. "cam0" inside "lemnos:cam0-sensor")
    const token = ids.find((id) => {
      const lo = id.toLowerCase();
      return lo.includes(stemLo) || (camIdLo.length > 0 && lo.includes(camIdLo));
    });
    if (token) return token;

    // 3. Single camera on board: use the only registered Styx camera id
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
