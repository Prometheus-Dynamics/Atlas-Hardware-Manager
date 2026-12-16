<script lang="ts">
  // ONE unified interactive Canvas telemetry chart used everywhere in Atlas Hardware:
  // - Single area-fade line aesthetic across both single-sensor and multi-axis (X/Y/Z) charts
  // - Clickable per-series toggle pills + Combined vs Split view toggle on multi-series charts
  // - Interactive hover crosshair + exact numeric tooltip & relative timestamp
  // - Subscribes directly to 30 Hz `board_fast:<id>` outside Svelte reactivity (zero DOM churn)
  import { onMount, untrack } from "svelte";
  import { subscribeFast } from "../stores/app.svelte";

  export type ChartSeries = {
    label: string;
    scalarKey: string;
    color: string;
    seed?: number[];
  };

  let {
    boardId = "",
    title,
    unit = "",
    series,
    warnHigh = null,
    minFloor = null,
    minSpan = null,
    height = 114,
  }: {
    boardId?: string;
    title: string;
    unit?: string;
    series: ChartSeries[];
    warnHigh?: number | null;
    minFloor?: number | null;
    minSpan?: number | null;
    height?: number;
  } = $props();

  // Constant pixels-per-second timebase: wider charts automatically display proportionally more
  // time history at the exact same calm horizontal scroll velocity (~10 px/s) instead of zipping!
  const MAX_SAMPLES = 5400; // Up to 180 s at 30 Hz
  const MAX_WINDOW_MS = 185_000;
  const TARGET_PX_PER_SEC = 10;
  const MIN_WINDOW_SEC = 15;
  const MAX_WINDOW_SEC = 180;

  type LayoutMode = "combined" | "rows" | "cols";

  let canvasEl = $state<HTMLCanvasElement | null>(null);
  let layoutMode = $state<LayoutMode>("combined");
  let hidden = $state<Record<string, boolean>>({});
  let latestVals = $state<Record<string, number | null>>({});
  let displayWindowSec = $state(30);

  function computeWindowSec(plotW: number): number {
    return Math.max(MIN_WINDOW_SEC, Math.min(MAX_WINDOW_SEC, Math.round(plotW / TARGET_PX_PER_SEC)));
  }

  function fmtTimeTick(relSec: number): string {
    const s = Math.round(Math.abs(relSec));
    if (s <= 0) return "now";
    if (s >= 60 && s % 60 === 0) return `-${s / 60}m`;
    if (s >= 90) {
      const m = Math.floor(s / 60);
      const rem = s % 60;
      return rem === 0 ? `-${m}m` : `-${m}m${rem}s`;
    }
    return `-${s}s`;
  }

  function chooseTickStepSec(windowSec: number, plotW: number): number {
    const maxTicks = Math.max(2, Math.floor(plotW / 72));
    const candidates = [5, 10, 15, 20, 30, 45, 60];
    for (const step of candidates) {
      if (windowSec / step <= maxTicks) return step;
    }
    return 60;
  }

  // Pre-allocated TypedArray circular ring buffers outside Svelte reactivity (O(1) zero-alloc push, zero GC!).
  type RingBuf = {
    vals: Float64Array;
    times: Float64Array;
    head: number; // index of oldest element
    len: number; // valid element count (0..MAX_SAMPLES)
  };
  const buffers = new Map<string, RingBuf>();

  function createRing(): RingBuf {
    return {
      vals: new Float64Array(MAX_SAMPLES),
      times: new Float64Array(MAX_SAMPLES),
      head: 0,
      len: 0,
    };
  }

  function ringAt(b: RingBuf, logicalIdx: number): number {
    const idx = b.head + logicalIdx;
    return idx >= MAX_SAMPLES ? idx - MAX_SAMPLES : idx;
  }

  function ringPush(b: RingBuf, val: number, ts: number) {
    if (b.len < MAX_SAMPLES) {
      const slot = ringAt(b, b.len);
      b.vals[slot] = val;
      b.times[slot] = ts;
      b.len++;
    } else {
      b.vals[b.head] = val;
      b.times[b.head] = ts;
      b.head = b.head + 1 >= MAX_SAMPLES ? 0 : b.head + 1;
    }
    const cutoff = ts - MAX_WINDOW_MS;
    while (b.len > 2 && b.times[b.head]! < cutoff) {
      b.head = b.head + 1 >= MAX_SAMPLES ? 0 : b.head + 1;
      b.len--;
    }
  }

  function ringLastVal(b: RingBuf): number | null {
    if (b.len === 0) return null;
    return b.vals[ringAt(b, b.len - 1)] ?? null;
  }

  function ringLastTs(b: RingBuf): number {
    if (b.len === 0) return 0;
    return b.times[ringAt(b, b.len - 1)] ?? 0;
  }

  function findNearestIdx(b: RingBuf, targetTs: number): number {
    let lo = 0;
    let hi = b.len - 1;
    while (lo < hi) {
      const mid = (lo + hi) >> 1;
      if ((b.times[ringAt(b, mid)] ?? 0) < targetTs) lo = mid + 1;
      else hi = mid;
    }
    if (
      lo > 0 &&
      Math.abs((b.times[ringAt(b, lo - 1)] ?? 0) - targetTs) <
        Math.abs((b.times[ringAt(b, lo)] ?? 0) - targetTs)
    ) {
      return lo - 1;
    }
    return lo;
  }

  function latestBufferTs(laneSeries: ChartSeries[]): number {
    let latest = 0;
    for (const s of laneSeries) {
      const b = buffers.get(s.scalarKey);
      if (b && b.len > 0) {
        const t = ringLastTs(b);
        if (t > latest) latest = t;
      }
    }
    return latest;
  }

  // A series with no sample for this long is not live: its pill shows "—" and the time axis runs on from now.
  const STALE_MS = 3000;
  let clock = $state(Date.now());
  $effect(() => {
    const id = setInterval(() => {
      if (!document.hidden) clock = Date.now();
    }, 1000);
    return () => clearInterval(id);
  });
  function seriesStale(key: string, at: number): boolean {
    const b = buffers.get(key);
    return !b || b.len === 0 || at - ringLastTs(b) > STALE_MS;
  }

  function rightEdgeTs(laneSeries: ChartSeries[]): number {
    const latest = latestBufferTs(laneSeries);
    const now = Date.now();
    if (latest <= 0 || now - latest > STALE_MS) return now;
    // Smoothly glide right edge between 30 Hz frames without drifting away when a stream pauses
    return Math.max(latest, Math.min(now, latest + 120));
  }

  // Restore & auto-persist per-chart presentation preferences (Combined / Split Rows / Split Cols & series visibility).
  const prefKey = $derived(`atlas.chart.pref.v1:${title.toLowerCase().replace(/[^a-z0-9]+/g, "_")}`);
  let loadedPrefKey = "";
  $effect(() => {
    const k = prefKey;
    if (k === loadedPrefKey) return;
    loadedPrefKey = k;
    try {
      const raw = localStorage.getItem(k);
      if (raw) {
        const parsed = JSON.parse(raw) as { layoutMode?: LayoutMode; splitMode?: boolean; hidden?: Record<string, boolean> };
        if (parsed.layoutMode === "combined" || parsed.layoutMode === "rows" || parsed.layoutMode === "cols") {
          layoutMode = parsed.layoutMode;
        } else if (typeof parsed.splitMode === "boolean") {
          layoutMode = parsed.splitMode ? "rows" : "combined";
        }
        if (parsed.hidden && typeof parsed.hidden === "object") hidden = parsed.hidden;
      }
    } catch {
      // Ignore storage errors
    }
  });
  function saveChartPref() {
    try {
      localStorage.setItem(prefKey, JSON.stringify({ layoutMode, hidden }));
    } catch {
      // Ignore storage errors
    }
  }

  // Interactive hover state (viewport-fixed tooltip so it is NEVER clipped by overflow:hidden!)
  // Tracks `hoverFrac` + `hoverWindowSec` so hovering steady over a live chart continuously refreshes values & timestamps!
  let hoverFrac = $state<number | null>(null);
  let hoverWindowSec = $state<number>(30);
  let hoverX = $state(0);
  let hoverClientX = $state(0);
  let hoverClientY = $state(0);
  let hoverSnap = $state<{ relSec: number; values: { label: string; color: string; val: number }[] } | null>(null);

  function recomputeHoverFromFrac(frac: number, winSec = hoverWindowSec) {
    const visible = series.filter((s) => !hidden[s.scalarKey]);
    const rTs = rightEdgeTs(visible);
    const winMs = Math.max(MIN_WINDOW_SEC, winSec) * 1000;
    const targetTs = rTs - winMs + frac * winMs;
    const vals: { label: string; color: string; val: number }[] = [];
    let bestTs = targetTs;
    let bestDist = Infinity;
    for (const s of visible) {
      const b = buffers.get(s.scalarKey);
      if (!b || b.len === 0) continue;
      const idx = findNearestIdx(b, targetTs);
      const slot = ringAt(b, idx);
      const t = b.times[slot] ?? 0;
      // Only snap to samples inside a reasonable window of the hovered timestamp
      if (Math.abs(t - targetTs) > Math.max(1500, winMs * 0.08)) continue;
      const val = b.vals[slot];
      if (val !== undefined) {
        vals.push({ label: s.label, color: s.color, val });
        if (Math.abs(t - targetTs) < bestDist) {
          bestDist = Math.abs(t - targetTs);
          bestTs = t;
        }
      }
    }
    if (vals.length === 0) {
      hoverSnap = null;
      return;
    }
    hoverSnap = { relSec: Math.max(0, (rTs - bestTs) / 1000), values: vals };
  }

  let invalidateChartFn: (() => void) | null = null;

  // The newest value of a seed is taken as received now: a board's history has no times of its own.
  // A seed that moved on (a counter the app computes) adds its new value; the same value adds nothing.
  const seedSeen = new Map<string, number>();
  function ensureBuffers() {
    const now = Date.now();
    for (const s of series) {
      let b = buffers.get(s.scalarKey);
      if (!b) {
        b = createRing();
        buffers.set(s.scalarKey, b);
      }
      if (!s.seed || s.seed.length === 0) continue;
      const last = s.seed[s.seed.length - 1]!;
      if (seedSeen.get(s.scalarKey) === last) continue;
      seedSeen.set(s.scalarKey, last);
      ringPush(b, last, now);
    }
  }

  $effect(() => {
    ensureBuffers();
    const next: Record<string, number | null> = {};
    for (const s of series) {
      const b = buffers.get(s.scalarKey);
      next[s.scalarKey] = b ? ringLastVal(b) : null;
    }
    latestVals = next;
    invalidateChartFn?.();
  });

  let chartBoard = "";
  $effect(() => {
    if (!boardId) return;
    if (chartBoard !== boardId) {
      // Another board's trace must not carry over.
      chartBoard = boardId;
      buffers.clear();
      seedSeen.clear();
    }
    untrack(() => ensureBuffers());
    let lastHud = 0;
    return subscribeFast(boardId, (frame) => {
      if (!frame.live) return;
      let updated = false;
      for (const s of series) {
        const v = frame.scalars[s.scalarKey];
        if (typeof v === "number" && Number.isFinite(v)) {
          let b = buffers.get(s.scalarKey);
          if (!b) {
            b = createRing();
            buffers.set(s.scalarKey, b);
          }
          const sampleTs = frame.ts_ms || Date.now();
          ringPush(b, v, sampleTs);
          updated = true;
        }
      }
      if (updated) {
        invalidateChartFn?.();
        const now = performance.now();
        if (now - lastHud > 120) {
          lastHud = now;
          const next: Record<string, number | null> = {};
          for (const s of series) {
            const b = buffers.get(s.scalarKey);
            next[s.scalarKey] = b ? ringLastVal(b) : null;
          }
          latestVals = next;
          // Keep hovered tooltip live-updating while pointer rests over the chart!
          if (hoverFrac !== null) {
            recomputeHoverFromFrac(hoverFrac);
          }
        }
      }
    });
  });

  function toggleSeries(key: string) {
    const visibleCount = series.filter((s) => !hidden[s.scalarKey]).length;
    if (!hidden[key] && visibleCount <= 1) return; // Always keep at least one series visible.
    hidden = { ...hidden, [key]: !hidden[key] };
    saveChartPref();
    invalidateChartFn?.();
  }

  const hexAlphaCache = new Map<string, string>();
  function hexAlpha(hex: string, alpha: number): string {
    const key = `${hex}|${alpha}`;
    const hit = hexAlphaCache.get(key);
    if (hit) return hit;
    const m = /^#([0-9a-f]{6})$/i.exec(hex.trim());
    const out = !m
      ? `rgba(229, 72, 77, ${alpha})`
      : (() => {
          const n = Number.parseInt(m[1]!, 16);
          return `rgba(${(n >> 16) & 255}, ${(n >> 8) & 255}, ${n & 255}, ${alpha})`;
        })();
    hexAlphaCache.set(key, out);
    return out;
  }

  function fmtVal(v: number | null): string {
    if (v === null || !Number.isFinite(v)) return "—";
    if (Math.abs(v) >= 100) return v.toFixed(1);
    return v.toFixed(2);
  }

  function updateHover(event: PointerEvent) {
    if (!canvasEl) return;
    const rect = canvasEl.getBoundingClientRect();
    const x = event.clientX - rect.left;
    const padL = 38;
    const padR = 8;
    const visible = series.filter((s) => !hidden[s.scalarKey]);
    let frac = 0;
    let lanePlotW = Math.max(1, rect.width - padL - padR);
    if (layoutMode === "cols" && visible.length > 1) {
      const colGap = 10;
      const colW = Math.max(40, (rect.width - padR - colGap * (visible.length - 1)) / visible.length);
      const colIdx = Math.min(visible.length - 1, Math.max(0, Math.floor(x / (colW + colGap))));
      const colStart = colIdx * (colW + colGap) + 32;
      lanePlotW = Math.max(1, colW - 36);
      frac = Math.max(0, Math.min(1, (x - colStart) / lanePlotW));
    } else {
      frac = Math.max(0, Math.min(1, (x - padL) / lanePlotW));
    }

    const winSec = computeWindowSec(lanePlotW);
    hoverFrac = frac;
    hoverWindowSec = winSec;
    hoverX = Math.max(padL, Math.min(rect.width - padR, x));
    hoverClientX = event.clientX;
    hoverClientY = event.clientY;
    recomputeHoverFromFrac(frac, winSec);
    invalidateChartFn?.();
  }

  function clearHover() {
    hoverFrac = null;
    hoverSnap = null;
    invalidateChartFn?.();
  }

  onMount(() => {
    let raf = 0;
    let alive = true;
    let inView = true;
    let dirty = true;
    let cachedCssW = canvasEl ? Math.max(120, canvasEl.clientWidth) : 320;
    let cachedCtx: CanvasRenderingContext2D | null = null;
    // Per-lane Y-axis hysteresis cache so tiny sensor noise never shakes chart bounds vertically.
    const laneBounds = new Map<string, { lo: number; hi: number; shrinkFrames: number }>();

    const schedule = () => {
      if (!alive || !inView || document.hidden || raf) return;
      raf = requestAnimationFrame(draw);
    };
    const invalidate = () => {
      dirty = true;
      schedule();
    };
    invalidateChartFn = invalidate;

    const drawLane = (
      ctx: CanvasRenderingContext2D,
      laneSeries: ChartSeries[],
      x0: number,
      y0: number,
      w: number,
      h: number,
      drawAxisLabels: boolean,
      drawTimeAxis: boolean,
    ) => {
      const winSec = computeWindowSec(w);
      const winMs = winSec * 1000;
      const rTs = rightEdgeTs(laneSeries);
      const lTs = rTs - winMs;

      let lo = Infinity;
      let hi = -Infinity;
      let visiblePts = 0;
      for (const s of laneSeries) {
        const b = buffers.get(s.scalarKey);
        if (!b || b.len === 0) continue;
        // Start slightly before lTs so entering line segments connect smoothly at the left edge
        let startIdx = findNearestIdx(b, lTs);
        if (startIdx > 0 && (b.times[ringAt(b, startIdx)] ?? 0) > lTs) startIdx--;
        for (let i = startIdx; i < b.len; i++) {
          const v = b.vals[ringAt(b, i)]!;
          if (v < lo) lo = v;
          if (v > hi) hi = v;
          visiblePts++;
        }
      }
      if (!Number.isFinite(lo) || !Number.isFinite(hi)) {
        lo = minFloor !== null ? minFloor : -1;
        hi = minFloor !== null ? minFloor + (minSpan ?? 1) : 1;
      }
      if (warnHigh !== null && warnHigh > hi) hi = warnHigh;
      const dataLo = lo;
      const dataHi = hi;
      const mid = (dataLo + dataHi) * 0.5;
      const floorSpan = Math.max(minSpan ?? 0, Math.max(1e-3, Math.abs(mid) * 0.05));
      const baseSpan = Math.max(floorSpan, dataHi - dataLo);
      const pad = baseSpan * 0.16;
      let targetLo = minFloor !== null ? Math.max(minFloor, dataLo - pad) : dataLo - pad;
      let targetHi = Math.max(targetLo + floorSpan, dataHi + pad);

      const laneKey = laneSeries.map((s) => s.scalarKey).join("|");
      const prev = laneBounds.get(laneKey);
      if (!prev) {
        laneBounds.set(laneKey, { lo: targetLo, hi: targetHi, shrinkFrames: 0 });
        lo = targetLo;
        hi = targetHi;
      } else if (dataLo < prev.lo || dataHi > prev.hi) {
        prev.lo = Math.min(prev.lo, targetLo);
        prev.hi = Math.max(prev.hi, targetHi);
        prev.shrinkFrames = 0;
        lo = prev.lo;
        hi = prev.hi;
      } else {
        const curSpan = prev.hi - prev.lo;
        const dataSpan = dataHi - dataLo;
        if (curSpan > floorSpan * 1.15 && dataSpan < curSpan * 0.45 && targetHi - targetLo < curSpan * 0.72) {
          prev.shrinkFrames += 1;
          if (prev.shrinkFrames >= 45) {
            prev.lo = prev.lo * 0.92 + targetLo * 0.08;
            prev.hi = prev.hi * 0.92 + targetHi * 0.08;
          }
        } else {
          prev.shrinkFrames = 0;
        }
        lo = prev.lo;
        hi = prev.hi;
      }
      const range = Math.max(1e-6, hi - lo);

      // Subtle horizontal guide lines + min/max axis labels
      ctx.strokeStyle = "rgba(180, 165, 168, 0.14)";
      ctx.lineWidth = 1;
      for (let g = 0; g <= 2; g++) {
        const gy = y0 + (g / 2) * h;
        ctx.beginPath();
        ctx.moveTo(x0, gy);
        ctx.lineTo(x0 + w, gy);
        ctx.stroke();
      }

      // Vertical time gridlines + crisp dynamic time-axis ticks (-2m, -90s, -60s, -30s, now)
      const stepSec = chooseTickStepSec(winSec, w);
      for (let rel = 0; rel <= winSec; rel += stepSec) {
        const tx = x0 + w - (rel / winSec) * w;
        if (rel > 0 && rel < winSec) {
          ctx.strokeStyle = "rgba(180, 165, 168, 0.08)";
          ctx.beginPath();
          ctx.moveTo(tx, y0);
          ctx.lineTo(tx, y0 + h);
          ctx.stroke();
        }
        if (drawTimeAxis) {
          ctx.fillStyle = "rgba(180, 165, 168, 0.68)";
          ctx.font = "9px ui-monospace, SFMono-Regular, Menlo, monospace";
          ctx.textBaseline = "top";
          ctx.textAlign = rel === 0 ? "right" : tx - x0 < 22 ? "left" : "center";
          ctx.fillText(fmtTimeTick(rel), tx, y0 + h + 3);
        }
      }

      if (drawAxisLabels) {
        ctx.fillStyle = "rgba(180, 165, 168, 0.72)";
        ctx.font = "9.5px ui-monospace, SFMono-Regular, Menlo, monospace";
        ctx.textAlign = "right";
        ctx.textBaseline = "middle";
        ctx.fillText(fmtVal(hi), x0 - 4, y0 + 4);
        ctx.fillText(fmtVal(lo), x0 - 4, y0 + h - 4);
      }

      if (warnHigh !== null && warnHigh >= lo && warnHigh <= hi) {
        const wy = y0 + h - ((warnHigh - lo) / range) * h;
        ctx.save();
        ctx.setLineDash([4, 3]);
        ctx.strokeStyle = "rgba(245, 158, 11, 0.65)";
        ctx.beginPath();
        ctx.moveTo(x0, wy);
        ctx.lineTo(x0 + w, wy);
        ctx.stroke();
        ctx.restore();
      }

      if (visiblePts < 2) return;

      ctx.save();
      ctx.beginPath();
      ctx.rect(x0, y0 - 2, w + 1, h + 4);
      ctx.clip();

      for (const s of laneSeries) {
        const b = buffers.get(s.scalarKey);
        if (!b || b.len < 2) continue;
        let startIdx = findNearestIdx(b, lTs);
        if (startIdx > 0 && (b.times[ringAt(b, startIdx)] ?? 0) > lTs) startIdx--;
        const count = b.len - startIdx;
        if (count < 2) continue;

        let firstPx = x0;
        let lastPx = x0 + w;
        ctx.beginPath();
        for (let i = startIdx; i < b.len; i++) {
          const slot = ringAt(b, i);
          const px = x0 + (((b.times[slot] ?? rTs) - lTs) / winMs) * w;
          const py = y0 + h - ((b.vals[slot]! - lo) / range) * h;
          if (i === startIdx) {
            firstPx = px;
            ctx.moveTo(px, py);
          } else {
            ctx.lineTo(px, py);
          }
          lastPx = px;
        }
        ctx.strokeStyle = s.color;
        ctx.lineWidth = 1.65;
        ctx.stroke();

        // Unified area-fade fill under every curve (soft when multi-series so curves stay legible)
        const fillAlpha = laneSeries.length === 1 ? 0.24 : 0.11;
        ctx.lineTo(lastPx, y0 + h);
        ctx.lineTo(firstPx, y0 + h);
        ctx.closePath();
        const grad = ctx.createLinearGradient(0, y0, 0, y0 + h);
        grad.addColorStop(0, hexAlpha(s.color, fillAlpha));
        grad.addColorStop(1, hexAlpha(s.color, 0.0));
        ctx.fillStyle = grad;
        ctx.fill();

        // Highlight dot strictly matched by hovered timestamp
        if (hoverFrac !== null) {
          const targetTs = lTs + hoverFrac * winMs;
          const idx = findNearestIdx(b, targetTs);
          const slot = ringAt(b, idx);
          const t = b.times[slot] ?? 0;
          if (Math.abs(t - targetTs) <= Math.max(1500, winMs * 0.08)) {
            const val = b.vals[slot];
            if (val !== undefined) {
              const hx = x0 + ((t - lTs) / winMs) * w;
              const hy = y0 + h - ((val - lo) / range) * h;
              ctx.beginPath();
              ctx.arc(hx, hy, 3.2, 0, Math.PI * 2);
              ctx.fillStyle = s.color;
              ctx.fill();
              ctx.strokeStyle = "#141112";
              ctx.lineWidth = 1.2;
              ctx.stroke();
            }
          }
        }
      }
      ctx.restore();
    };

    const draw = () => {
      raf = 0;
      if (!alive || !inView || document.hidden || !dirty) return;
      dirty = false;
      const canvas = canvasEl;
      if (canvas) {
        const dpr = Math.min(2, window.devicePixelRatio || 1);
        const cssW = Math.max(120, cachedCssW);
        const visible = series.filter((s) => !hidden[s.scalarKey]);
        const mode = visible.length > 1 ? layoutMode : "combined";
        // Keep constant canvas height across Combined <-> Split so toggling never jumps layout.
        const cssH = height;
        const targetW = Math.round(cssW * dpr);
        const targetH = Math.round(cssH * dpr);
        if (canvas.width !== targetW || canvas.height !== targetH) {
          canvas.width = targetW;
          canvas.height = targetH;
        }
        if (!cachedCtx) cachedCtx = canvas.getContext("2d");
        const ctx = cachedCtx;
        if (ctx) {
          ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
          ctx.clearRect(0, 0, cssW, cssH);
          const padL = 38;
          const padR = 8;
          const padT = 6;
          const padB = 16;
          const plotW = Math.max(1, cssW - padL - padR);
          const nextWinSec =
            mode === "cols" && visible.length > 1
              ? computeWindowSec(Math.max(12, (cssW - padR - 10 * (visible.length - 1)) / visible.length - 36))
              : computeWindowSec(plotW);
          if (nextWinSec !== displayWindowSec) displayWindowSec = nextWinSec;

          if (mode === "rows") {
            const laneGap = 4;
            const laneH = Math.max(16, (cssH - padT - padB - laneGap * (visible.length - 1)) / visible.length);
            visible.forEach((s, idx) => {
              const ly = padT + idx * (laneH + laneGap);
              const isLast = idx === visible.length - 1;
              drawLane(ctx, [s], padL, ly, plotW, laneH, laneH >= 26, isLast);
              ctx.fillStyle = s.color;
              ctx.font = "600 9px ui-monospace, SFMono-Regular, Menlo, monospace";
              ctx.textAlign = "left";
              ctx.textBaseline = "top";
              ctx.fillText(s.label, padL + 4, ly + 1);
            });
          } else if (mode === "cols") {
            const colGap = 10;
            const colW = Math.max(40, (cssW - padR - colGap * (visible.length - 1)) / visible.length);
            const laneH = Math.max(14, cssH - padT - padB);
            visible.forEach((s, idx) => {
              const cx = idx * (colW + colGap) + 32;
              const cw = Math.max(12, colW - 36);
              drawLane(ctx, [s], cx, padT, cw, laneH, true, true);
              ctx.fillStyle = s.color;
              ctx.font = "600 9px ui-monospace, SFMono-Regular, Menlo, monospace";
              ctx.textAlign = "left";
              ctx.textBaseline = "top";
              ctx.fillText(s.label, cx + 4, padT + 1);
            });
          } else {
            drawLane(ctx, visible, padL, padT, plotW, Math.max(10, cssH - padT - padB), true, true);
          }

          // Vertical interactive hover crosshair (drawn on combined/rows; dots drawn in all modes!)
          if (hoverFrac !== null && mode !== "cols") {
            ctx.save();
            ctx.setLineDash([3, 3]);
            ctx.strokeStyle = "rgba(240, 224, 226, 0.52)";
            ctx.lineWidth = 1;
            ctx.beginPath();
            ctx.moveTo(hoverX, padT);
            ctx.lineTo(hoverX, cssH - padB);
            ctx.stroke();
            ctx.restore();
          }
        }
      }
    };

    const ro =
      typeof ResizeObserver !== "undefined" && canvasEl
        ? new ResizeObserver((entries) => {
            const w = entries[0]?.contentRect.width ?? canvasEl?.clientWidth ?? 0;
            if (w > 20 && Math.abs(w - cachedCssW) >= 1) {
              cachedCssW = w;
              invalidate();
            }
          })
        : null;
    if (ro && canvasEl) ro.observe(canvasEl);

    const io =
      typeof IntersectionObserver !== "undefined" && canvasEl
        ? new IntersectionObserver(([entry]) => {
            inView = entry?.isIntersecting ?? true;
            if (inView) invalidate();
          })
        : null;
    if (io && canvasEl) io.observe(canvasEl);

    const onVis = () => {
      if (!document.hidden && inView) invalidate();
    };
    document.addEventListener("visibilitychange", onVis);
    invalidate();

    return () => {
      alive = false;
      invalidateChartFn = null;
      cancelAnimationFrame(raf);
      ro?.disconnect();
      io?.disconnect();
      document.removeEventListener("visibilitychange", onVis);
    };
  });

  const canvasHeight = $derived(height);
</script>

<div class="uchart" data-chart data-unified-chart={title} data-window-sec={displayWindowSec}>
  <div class="uc-head">
    <b class="ell">{title}</b>
    {#if unit}<span class="faint mono" style="font-size:10px">{unit}</span>{/if}
    <span class="faint mono" style="font-size:9.5px;opacity:0.75" title="Visible time window scales with chart width (~10 px/s)">{displayWindowSec >= 60 && displayWindowSec % 60 === 0 ? `${displayWindowSec / 60}m` : `${displayWindowSec}s`}</span>
    <span class="sp"></span>
    <div class="uc-legend">
      {#each series as s (s.scalarKey)}
        {@const off = Boolean(hidden[s.scalarKey])}
        <button
          type="button"
          class="uc-pill mono"
          class:off
          title="Click to toggle {s.label}"
          onclick={() => toggleSeries(s.scalarKey)}
        >
          <span class="uc-sw" style="background:{s.color}"></span>
          <span>{s.label}</span>
          <b>{fmtVal(seriesStale(s.scalarKey, clock) ? null : (latestVals[s.scalarKey] ?? null))}</b>
        </button>
      {/each}
    </div>
    {#if series.length > 1}
      <div class="seg uc-seg">
        <button type="button" class:on={layoutMode === "combined"} onclick={() => { layoutMode = "combined"; saveChartPref(); invalidateChartFn?.(); }}>Combined</button>
        <button type="button" class:on={layoutMode === "rows"} onclick={() => { layoutMode = "rows"; saveChartPref(); invalidateChartFn?.(); }}>Split Rows</button>
        <button type="button" class:on={layoutMode === "cols"} onclick={() => { layoutMode = "cols"; saveChartPref(); invalidateChartFn?.(); }}>Split Cols</button>
      </div>
    {/if}
  </div>

  <div class="uc-body">
    <canvas
      bind:this={canvasEl}
      class="uc-canvas"
      style="height:{canvasHeight}px"
      onpointermove={updateHover}
      onpointerleave={clearHover}
    ></canvas>

    {#if hoverSnap && hoverSnap.values.length > 0}
      {@const vw = typeof window !== "undefined" ? window.innerWidth : 1280}
      {@const vh = typeof window !== "undefined" ? window.innerHeight : 800}
      {@const flipLeft = hoverClientX + 190 > vw}
      {@const flipUp = hoverClientY + 96 > vh}
      <div
        class="uc-tip mono"
        style="left:{flipLeft ? Math.max(8, hoverClientX - 178) : hoverClientX + 14}px; top:{flipUp ? Math.max(8, hoverClientY - 84) : hoverClientY + 12}px"
      >
        <div class="faint" style="font-size:9.5px">-{hoverSnap.relSec.toFixed(1)}s</div>
        {#each hoverSnap.values as item (item.label)}
          <div class="uc-tip-row">
            <span class="uc-sw" style="background:{item.color}"></span>
            <span>{item.label}:</span>
            <b>{fmtVal(item.val)}{unit ? ` ${unit}` : ""}</b>
          </div>
        {/each}
      </div>
    {/if}
  </div>
</div>

<style>
  .uchart {
    border: 1px solid var(--glass-border);
    border-radius: var(--r);
    background: var(--inset);
    overflow: hidden;
    display: flex;
    flex-direction: column;
    min-width: 0;
    contain: layout style paint;
  }
  .uc-head {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 5px 9px;
    border-bottom: 1px solid var(--hairline);
    background: var(--glass);
    font-size: 11px;
    flex-wrap: wrap;
  }
  .uc-legend {
    display: flex;
    align-items: center;
    gap: 4px;
    flex-wrap: wrap;
  }
  .uc-pill {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 2px 6px;
    border-radius: 4px;
    border: 1px solid var(--hairline);
    background: var(--inset);
    color: var(--fg);
    font-size: 10px;
    cursor: pointer;
    transition: opacity 120ms ease, border-color 120ms ease;
  }
  .uc-pill:hover {
    border-color: var(--accent);
  }
  .uc-pill.off {
    opacity: 0.42;
    text-decoration: line-through;
  }
  .uc-sw {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    flex: none;
  }
  .uc-seg {
    transform: scale(0.92);
    transform-origin: right center;
  }
  .uc-body {
    position: relative;
    width: 100%;
  }
  .uc-canvas {
    width: 100%;
    display: block;
    cursor: crosshair;
  }
  .uc-tip {
    position: fixed;
    pointer-events: none;
    z-index: 9999;
    padding: 6px 9px;
    border-radius: var(--r);
    border: 1px solid var(--glass-border-strong, var(--glass-border));
    background: var(--glass-strong, #14171f);
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.48);
    font-size: 10.5px;
    min-width: 148px;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .uc-tip-row {
    display: flex;
    align-items: center;
    gap: 5px;
    white-space: nowrap;
  }
</style>
