// Real-time LED ring pixel follower for any connected board.
// Priority:
//   1. `board_fast:<id>.ring_pixels` (20–30 Hz live hardware readback from HeliOS / Lemnos)
//   2. `board.led.status` `pixels` (direct pixel readback on boards that report it)
//   3. `board.led.status` `state` + `board.led.states` look evaluated locally via `drawLook()`
// Never invents data for offline or silent boards (`pixels: null`).
import { call } from "../api/client";
import { subscribeFast } from "../stores/app.svelte";
import type { RgbaPixel } from "./ledEngine";
import { drawLook, MOVES, parseLook, type Look } from "./ledLook";

export type LiveRingSnapshot = {
  pixels: RgbaPixel[] | null;
  source: "fast" | "status_pixels" | "status_look" | "none";
  state: string | null;
  animating: boolean;
};

type LedStatusResp = {
  state?: string | null;
  pixels?: unknown;
  animating?: boolean;
  leds?: number;
};

type LedStateEntry = { name: string; look: string };

function normalizePixels(raw: unknown): RgbaPixel[] | null {
  if (!Array.isArray(raw) || raw.length === 0) return null;
  const out: RgbaPixel[] = [];
  for (let i = 0; i < Math.min(raw.length, 256); i++) {
    const p = raw[i];
    if (!Array.isArray(p) || p.length < 3) return null;
    out.push([
      Math.max(0, Math.min(255, Number(p[0]) || 0)),
      Math.max(0, Math.min(255, Number(p[1]) || 0)),
      Math.max(0, Math.min(255, Number(p[2]) || 0)),
      Math.max(0, Math.min(255, Number(p[3]) || 0)),
    ]);
  }
  return out.length > 0 ? out : null;
}

function samePixels(a: RgbaPixel[] | null, b: RgbaPixel[] | null): boolean {
  if (a === b) return true;
  if (!a || !b || a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) {
    const pa = a[i]!;
    const pb = b[i]!;
    if (pa[0] !== pb[0] || pa[1] !== pb[1] || pa[2] !== pb[2] || pa[3] !== pb[3]) return false;
  }
  return true;
}

export function followBoardRing(
  boardId: string,
  onUpdate: (snap: LiveRingSnapshot) => void,
  opts: { pollMs?: number; animMs?: number; ledCount?: number; animateLook?: boolean; minEmitMs?: number } = {},
): () => void {
  if (!boardId) {
    onUpdate({ pixels: null, source: "none", state: null, animating: false });
    return () => {};
  }

  const minEmitMs = opts.minEmitMs ?? 40; // <= 25 Hz LED-only repaint throttle
  let stopped = false;
  let lastFastAt = 0;
  let lastStatusState: string | null = null;
  let lastStatusAnimating = false;
  let lastStatusPixels: RgbaPixel[] | null = null;
  let fallbackLook: Look | null = null;
  let lookCount = opts.ledCount ?? 16;
  let statesMap: Record<string, string> | null = null;
  let animTimer = 0;
  let pollTimer = 0;
  let throttleTimer = 0;
  let lastEmitAt = 0;
  let hasEmitted = false;
  let lastEmittedPixels: RgbaPixel[] | null = null;
  let lastEmittedSource: LiveRingSnapshot["source"] = "none";
  let lastEmittedState: string | null = null;
  let pendingSnap: LiveRingSnapshot | null = null;
  const startedAt = performance.now();

  const flushSnap = (snap: LiveRingSnapshot) => {
    if (stopped) return;
    if (typeof document !== "undefined" && document.hidden) return;
    if (
      hasEmitted &&
      snap.source === lastEmittedSource &&
      snap.state === lastEmittedState &&
      samePixels(snap.pixels, lastEmittedPixels)
    ) {
      return;
    }
    hasEmitted = true;
    lastEmitAt = performance.now();
    lastEmittedPixels = snap.pixels;
    lastEmittedSource = snap.source;
    lastEmittedState = snap.state;
    onUpdate(snap);
  };

  const emitDedupThrottled = (snap: LiveRingSnapshot) => {
    if (stopped) return;
    if (typeof document !== "undefined" && document.hidden) return;
    if (
      hasEmitted &&
      snap.source === lastEmittedSource &&
      snap.state === lastEmittedState &&
      samePixels(snap.pixels, lastEmittedPixels)
    ) {
      return;
    }
    const elapsed = performance.now() - lastEmitAt;
    if (!hasEmitted || elapsed >= minEmitMs) {
      if (throttleTimer) {
        window.clearTimeout(throttleTimer);
        throttleTimer = 0;
      }
      pendingSnap = null;
      flushSnap(snap);
      return;
    }
    pendingSnap = snap;
    if (!throttleTimer) {
      throttleTimer = window.setTimeout(() => {
        throttleTimer = 0;
        const next = pendingSnap;
        pendingSnap = null;
        if (next) flushSnap(next);
      }, Math.max(4, minEmitMs - elapsed));
    }
  };

  const stopAnimTimer = () => {
    if (animTimer) {
      window.clearInterval(animTimer);
      animTimer = 0;
    }
  };

  const emitFallback = () => {
    if (stopped) return;
    if (typeof document !== "undefined" && document.hidden) return;
    if (performance.now() - lastFastAt < 1400) return;
    if (lastStatusPixels) {
      emitDedupThrottled({
        pixels: lastStatusPixels,
        source: "status_pixels",
        state: lastStatusState,
        animating: lastStatusAnimating,
      });
      return;
    }
    if (fallbackLook) {
      const elapsed = performance.now() - startedAt;
      emitDedupThrottled({
        pixels: drawLook(fallbackLook, lookCount, elapsed),
        source: "status_look",
        state: lastStatusState,
        animating: MOVES.has(fallbackLook.shape),
      });
    }
  };

  const unsubFast = subscribeFast(boardId, (fast) => {
    if (stopped) return;
    if (!fast.live) {
      if (lastFastAt > 0) {
        lastFastAt = 0;
        emitDedupThrottled({ pixels: null, source: "none", state: null, animating: false });
      }
      return;
    }
    const px = normalizePixels(fast.ring_pixels);
    if (px) {
      lastFastAt = performance.now();
      stopAnimTimer();
      emitDedupThrottled({
        pixels: px,
        source: "fast",
        state: lastStatusState,
        animating: lastStatusAnimating,
      });
    }
  });

  const pollStatus = async () => {
    if (stopped) return;
    if (typeof document !== "undefined" && document.hidden) return;
    try {
      const st = await call<LedStatusResp>("board.led.status", { id: boardId });
      if (stopped || !st || typeof st !== "object") return;
      lastStatusState = typeof st.state === "string" ? st.state : null;
      lastStatusAnimating = Boolean(st.animating);
      if (typeof st.leds === "number" && st.leds >= 1 && st.leds <= 256) {
        lookCount = st.leds;
      }
      lastStatusPixels = normalizePixels(st.pixels);

      if (performance.now() - lastFastAt < 1400) return;

      if (lastStatusPixels) {
        stopAnimTimer();
        emitFallback();
        return;
      }

      if (lastStatusState) {
        if (!statesMap || !statesMap[lastStatusState]) {
          try {
            const list = await call<LedStateEntry[]>("board.led.states", { id: boardId });
            if (stopped) return;
            if (Array.isArray(list)) {
              const map: Record<string, string> = {};
              for (const s of list) {
                if (s?.name && typeof s.look === "string") map[s.name] = s.look;
              }
              statesMap = map;
            }
          } catch {
            // Board may not expose led.states; stay silent.
          }
        }
        const lookStr = statesMap?.[lastStatusState];
        const parsed = lookStr ? parseLook(lookStr) : null;
        fallbackLook = parsed;
        if (parsed) {
          emitFallback();
          if (opts.animateLook !== false && MOVES.has(parsed.shape)) {
            if (!animTimer) {
              animTimer = window.setInterval(() => {
                if (!document.hidden) emitFallback();
              }, opts.animMs ?? 66);
            }
          } else {
            stopAnimTimer();
          }
        } else {
          stopAnimTimer();
        }
      }
    } catch {
      // Board offline or does not expose led.status — never invent pixels.
    }
  };

  void pollStatus();
  pollTimer = window.setInterval(() => {
    if (!document.hidden) void pollStatus();
  }, opts.pollMs ?? 2000);

  return () => {
    stopped = true;
    unsubFast();
    stopAnimTimer();
    if (throttleTimer) window.clearTimeout(throttleTimer);
    if (pollTimer) window.clearInterval(pollTimer);
  };
}
