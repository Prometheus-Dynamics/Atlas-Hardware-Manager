// Shared flicker-free live camera frame fetcher & Pop-out Stream Window launcher.
// Uses a sequential async loop (no overlapping setInterval races!) and routes BOTH Orion
// preview topics (`styx.cam0.preview`) AND board HTTP MJPEG streams (`http://<ip>:1181/stream.mjpg`)
// cleanly through Rust `board.camera.frame` so there are zero CSP/CORS/taint issues.
import { call } from "../api/client";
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
      const wait = consecutiveErrs > 0 ? Math.min(1200, 250 * consecutiveErrs) : Math.max(12, minGapMs - elapsed);
      await new Promise((r) => setTimeout(r, wait));
    }
  })();

  return () => {
    alive = false;
  };
}

export async function openPopoutStream(boardId: string, camId: string, title?: string) {
  try {
    const res = await call<{ opened?: boolean; hash?: string }>("window.open_stream", {
      id: boardId,
      cam: camId,
      title,
    });
    if (res && !res.opened && res.hash) {
      location.hash = res.hash.slice(1);
    }
  } catch {
    location.hash = `/stream/${encodeURIComponent(boardId)}/${encodeURIComponent(camId)}`;
  }
}
