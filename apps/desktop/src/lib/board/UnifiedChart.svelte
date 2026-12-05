<script lang="ts">
  // ONE unified interactive Canvas telemetry chart used everywhere in Atlas Hardware:
  // - Single area-fade line aesthetic across both single-sensor and multi-axis (X/Y/Z) charts
  // - Clickable per-series toggle pills + Combined vs Split view toggle on multi-series charts
  // - Interactive hover crosshair + exact numeric tooltip & relative timestamp
  // - Subscribes directly to 30 Hz `board_fast:<id>` outside Svelte reactivity (zero DOM churn)
  import { onMount } from "svelte";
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

  const MAX_SAMPLES = 220;

  type LayoutMode = "combined" | "rows" | "cols";

  let canvasEl = $state<HTMLCanvasElement | null>(null);
  let layoutMode = $state<LayoutMode>("combined");
  let hidden = $state<Record<string, boolean>>({});
  let latestVals = $state<Record<string, number | null>>({});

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
  // Tracks `hoverFrac` so hovering steady over a live chart continuously refreshes values & timestamps!
  let hoverIdx = $state<number | null>(null);
  let hoverFrac = $state<number | null>(null);
  let hoverX = $state(0);
  let hoverClientX = $state(0);
  let hoverClientY = $state(0);
  let hoverSnap = $state<{ relSec: number; values: { label: string; color: string; val: number }[] } | null>(null);

  function recomputeHoverFromFrac(frac: number) {
    const visible = series.filter((s) => !hidden[s.scalarKey]);
    let maxLen = 0;
    for (const s of visible) {
      maxLen = Math.max(maxLen, buffers.get(s.scalarKey)?.vals.length ?? 0);
    }
    if (maxLen < 2) {
      hoverIdx = null;
      hoverSnap = null;
      return;
    }
    const idx = Math.round(frac * (maxLen - 1));
    hoverIdx = idx;
    const now = Date.now();
    let sampleTs = now;
    const vals: { label: string; color: string; val: number }[] = [];
    for (const s of visible) {
      const b = buffers.get(s.scalarKey);
      if (!b || b.vals.length === 0) continue;
      const localIdx = Math.min(b.vals.length - 1, Math.max(0, idx - (maxLen - b.vals.length)));
      const val = b.vals[localIdx];
      if (val !== undefined) {
        vals.push({ label: s.label, color: s.color, val });
        sampleTs = b.times[localIdx] ?? sampleTs;
      }
    }
    hoverSnap = { relSec: Math.max(0, (now - sampleTs) / 1000), values: vals };
  }

  // Mutable ring buffers kept outside Svelte reactivity for 60 FPS Canvas drawing.
  type Buf = { vals: number[]; times: number[] };
  const buffers = new Map<string, Buf>();

  function ensureBuffers() {
    const now = Date.now();
    for (const s of series) {
      let b = buffers.get(s.scalarKey);
      if (!b) {
        const seed = s.seed && s.seed.length > 0 ? s.seed.slice(-MAX_SAMPLES) : [];
        const times = seed.map((_, i) => now - (seed.length - 1 - i) * 1000);
        b = { vals: [...seed], times };
        buffers.set(s.scalarKey, b);
      } else if (b.vals.length === 0 && s.seed && s.seed.length > 0) {
        const seed = s.seed.slice(-MAX_SAMPLES);
        b.vals = [...seed];
        b.times = seed.map((_, i) => now - (seed.length - 1 - i) * 1000);
      }
    }
  }

  $effect(() => {
    ensureBuffers();
    const next: Record<string, number | null> = {};
    for (const s of series) {
      const b = buffers.get(s.scalarKey);
      next[s.scalarKey] = b && b.vals.length > 0 ? (b.vals[b.vals.length - 1] ?? null) : null;
    }
    latestVals = next;
  });

  $effect(() => {
    if (!boardId) return;
    ensureBuffers();
    let lastHud = 0;
    return subscribeFast(boardId, (frame) => {
      let updated = false;
      for (const s of series) {
        const v = frame.scalars[s.scalarKey];
        if (typeof v === "number" && Number.isFinite(v)) {
          let b = buffers.get(s.scalarKey);
          if (!b) {
            b = { vals: [], times: [] };
            buffers.set(s.scalarKey, b);
          }
          b.vals.push(v);
          b.times.push(frame.ts_ms || Date.now());
          if (b.vals.length > MAX_SAMPLES) {
            b.vals.shift();
            b.times.shift();
          }
          updated = true;
        }
      }
      if (updated) {
        const now = performance.now();
        if (now - lastHud > 120) {
          lastHud = now;
          const next: Record<string, number | null> = {};
          for (const s of series) {
            const b = buffers.get(s.scalarKey);
            next[s.scalarKey] = b && b.vals.length > 0 ? (b.vals[b.vals.length - 1] ?? null) : null;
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
  }

  function hexAlpha(hex: string, alpha: number): string {
    const m = /^#([0-9a-f]{6})$/i.exec(hex.trim());
    if (!m) return `rgba(229, 72, 77, ${alpha})`;
    const n = Number.parseInt(m[1]!, 16);
    const r = (n >> 16) & 255;
    const g = (n >> 8) & 255;
    const b = n & 255;
    return `rgba(${r}, ${g}, ${b}, ${alpha})`;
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
    const y = event.clientY - rect.top;
    const padL = 38;
    const padR = 8;
    const visible = series.filter((s) => !hidden[s.scalarKey]);
    let frac = 0;
    if (layoutMode === "cols" && visible.length > 1) {
      const colGap = 10;
      const colW = Math.max(40, (rect.width - padR - colGap * (visible.length - 1)) / visible.length);
      const colIdx = Math.min(visible.length - 1, Math.max(0, Math.floor(x / (colW + colGap))));
      const colStart = colIdx * (colW + colGap) + 32;
      const innerW = Math.max(1, colW - 36);
      frac = Math.max(0, Math.min(1, (x - colStart) / innerW));
    } else {
      const plotW = Math.max(1, rect.width - padL - padR);
      frac = Math.max(0, Math.min(1, (x - padL) / plotW));
    }

    hoverFrac = frac;
    hoverX = Math.max(padL, Math.min(rect.width - padR, x));
    hoverClientX = event.clientX;
    hoverClientY = event.clientY;
    recomputeHoverFromFrac(frac);
  }

  function clearHover() {
    hoverIdx = null;
    hoverFrac = null;
    hoverSnap = null;
  }

  onMount(() => {
    let raf = 0;
    let alive = true;

    const drawLane = (
      ctx: CanvasRenderingContext2D,
      laneSeries: ChartSeries[],
      x0: number,
      y0: number,
      w: number,
      h: number,
      drawAxisLabels: boolean,
    ) => {
      let lo = Infinity;
      let hi = -Infinity;
      let maxLen = 0;
      for (const s of laneSeries) {
        const b = buffers.get(s.scalarKey);
        if (!b) continue;
        maxLen = Math.max(maxLen, b.vals.length);
        for (const v of b.vals) {
          if (v < lo) lo = v;
          if (v > hi) hi = v;
        }
      }
      if (!Number.isFinite(lo) || !Number.isFinite(hi)) {
        lo = minFloor !== null ? minFloor : -1;
        hi = minFloor !== null ? minFloor + (minSpan ?? 1) : 1;
      }
      if (warnHigh !== null && warnHigh > hi) hi = warnHigh;
      const baseSpan = Math.max(minSpan ?? 1e-3, hi - lo);
      const pad = baseSpan * 0.14;
      lo = minFloor !== null ? Math.max(minFloor, lo - pad) : lo - pad;
      hi = Math.max(lo + (minSpan ?? 1e-3), hi + pad);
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

      if (maxLen < 2) return;

      for (const s of laneSeries) {
        const b = buffers.get(s.scalarKey);
        if (!b || b.vals.length < 2) continue;
        const offset = maxLen - b.vals.length;
        ctx.beginPath();
        for (let i = 0; i < b.vals.length; i++) {
          const px = x0 + ((i + offset) / (maxLen - 1)) * w;
          const py = y0 + h - ((b.vals[i]! - lo) / range) * h;
          if (i === 0) ctx.moveTo(px, py);
          else ctx.lineTo(px, py);
        }
        ctx.strokeStyle = s.color;
        ctx.lineWidth = 1.65;
        ctx.stroke();

        // Unified area-fade fill under every curve (soft when multi-series so curves stay legible)
        const fillAlpha = laneSeries.length === 1 ? 0.24 : 0.11;
        ctx.lineTo(x0 + w, y0 + h);
        ctx.lineTo(x0 + (offset / (maxLen - 1)) * w, y0 + h);
        ctx.closePath();
        const grad = ctx.createLinearGradient(0, y0, 0, y0 + h);
        grad.addColorStop(0, hexAlpha(s.color, fillAlpha));
        grad.addColorStop(1, hexAlpha(s.color, 0.0));
        ctx.fillStyle = grad;
        ctx.fill();

        // Highlight dot at interactive hover point
        if (hoverIdx !== null) {
          const localIdx = Math.min(b.vals.length - 1, Math.max(0, hoverIdx - offset));
          const val = b.vals[localIdx];
          if (val !== undefined) {
            const hx = x0 + ((localIdx + offset) / (maxLen - 1)) * w;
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
    };

    const draw = () => {
      if (!alive) return;
      const canvas = canvasEl;
      if (canvas) {
        const dpr = Math.min(2, window.devicePixelRatio || 1);
        const cssW = Math.max(120, canvas.clientWidth);
        const visible = series.filter((s) => !hidden[s.scalarKey]);
        const mode = visible.length > 1 ? layoutMode : "combined";
        // Keep constant canvas height across Combined <-> Split so toggling never jumps layout.
        const cssH = height;
        if (canvas.width !== Math.round(cssW * dpr) || canvas.height !== Math.round(cssH * dpr)) {
          canvas.width = Math.round(cssW * dpr);
          canvas.height = Math.round(cssH * dpr);
        }
        const ctx = canvas.getContext("2d");
        if (ctx) {
          ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
          ctx.clearRect(0, 0, cssW, cssH);
          const padL = 38;
          const padR = 8;
          const padT = 6;
          const padB = 6;
          const plotW = Math.max(1, cssW - padL - padR);

          if (mode === "rows") {
            const laneGap = 4;
            const laneH = Math.max(18, (cssH - padT - padB - laneGap * (visible.length - 1)) / visible.length);
            visible.forEach((s, idx) => {
              const ly = padT + idx * (laneH + laneGap);
              drawLane(ctx, [s], padL, ly, plotW, laneH, laneH >= 28);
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
              drawLane(ctx, [s], cx, padT, cw, laneH, true);
              ctx.fillStyle = s.color;
              ctx.font = "600 9px ui-monospace, SFMono-Regular, Menlo, monospace";
              ctx.textAlign = "left";
              ctx.textBaseline = "top";
              ctx.fillText(s.label, cx + 4, padT + 1);
            });
          } else {
            drawLane(ctx, visible, padL, padT, plotW, Math.max(10, cssH - padT - padB), true);
          }

          // Vertical interactive hover crosshair (drawn on combined/rows; dots drawn in all modes!)
          if (hoverIdx !== null && mode !== "cols") {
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
      raf = requestAnimationFrame(draw);
    };

    raf = requestAnimationFrame(draw);
    return () => {
      alive = false;
      cancelAnimationFrame(raf);
    };
  });

  const canvasHeight = $derived(height);
</script>

<div class="uchart" data-chart data-unified-chart={title}>
  <div class="uc-head">
    <b class="ell">{title}</b>
    {#if unit}<span class="faint mono" style="font-size:10px">{unit}</span>{/if}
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
          <b>{fmtVal(latestVals[s.scalarKey] ?? null)}</b>
        </button>
      {/each}
    </div>
    {#if series.length > 1}
      <div class="seg uc-seg">
        <button type="button" class:on={layoutMode === "combined"} onclick={() => { layoutMode = "combined"; saveChartPref(); }}>Combined</button>
        <button type="button" class:on={layoutMode === "rows"} onclick={() => { layoutMode = "rows"; saveChartPref(); }}>Split Rows</button>
        <button type="button" class:on={layoutMode === "cols"} onclick={() => { layoutMode = "cols"; saveChartPref(); }}>Split Cols</button>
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
