<script lang="ts">
  // Zero-DOM-churn 60 FPS Canvas rolling strip-chart fed directly from 20 Hz `subscribeFast`
  // telemetry + initial `history` seed. Avoids Svelte SVG re-renders completely!
  import { onMount } from "svelte";
  import { subscribeFast } from "../stores/app.svelte";

  let {
    boardId = "",
    scalarKey,
    seed = [],
    color = "#22d3ee",
    unit = "",
    label = "",
    warnHigh = null,
  }: {
    boardId?: string;
    scalarKey: string;
    seed?: number[];
    color?: string;
    unit?: string;
    label?: string;
    warnHigh?: number | null;
  } = $props();

  let canvas = $state<HTMLCanvasElement | null>(null);
  let valEl = $state<HTMLElement | null>(null);
  let rangeEl = $state<HTMLElement | null>(null);

  const MAX_POINTS = 180;
  let points: number[] = [];
  let dirty = true;

  $effect(() => {
    if (seed.length > 0 && points.length === 0) {
      points = seed.slice(-MAX_POINTS);
      dirty = true;
    } else if (seed.length > 0) {
      const last = seed[seed.length - 1];
      if (last !== undefined && points[points.length - 1] !== last) {
        points.push(last);
        if (points.length > MAX_POINTS) points.shift();
        dirty = true;
      }
    }
  });

  $effect(() => {
    if (!boardId || !scalarKey) return;
    return subscribeFast(boardId, (frame) => {
      const v = frame.scalars[scalarKey];
      if (v !== undefined && Number.isFinite(v)) {
        points.push(v);
        if (points.length > MAX_POINTS) points.shift();
        dirty = true;
      }
    });
  });

  function fmt(v: number): string {
    const abs = Math.abs(v);
    if (abs >= 100) return v.toFixed(0);
    if (abs >= 10) return v.toFixed(1);
    return v.toFixed(2);
  }

  onMount(() => {
    let raf = 0;
    const render = () => {
      if (dirty && canvas) {
        dirty = false;
        const dpr = Math.min(2, window.devicePixelRatio || 1);
        const cssW = Math.max(160, canvas.clientWidth || 260);
        const cssH = Math.max(58, canvas.clientHeight || 66);
        if (canvas.width !== Math.round(cssW * dpr) || canvas.height !== Math.round(cssH * dpr)) {
          canvas.width = Math.round(cssW * dpr);
          canvas.height = Math.round(cssH * dpr);
        }
        const ctx = canvas.getContext("2d");
        if (ctx) {
          ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
          ctx.clearRect(0, 0, cssW, cssH);

          // Horizontal reference grid lines.
          ctx.strokeStyle = "rgba(148, 163, 184, 0.14)";
          ctx.lineWidth = 1;
          for (const frac of [0.25, 0.5, 0.75]) {
            const y = Math.round(cssH * frac) + 0.5;
            ctx.beginPath();
            ctx.moveTo(0, y);
            ctx.lineTo(cssW, y);
            ctx.stroke();
          }

          if (points.length >= 2) {
            let min = Infinity;
            let max = -Infinity;
            for (const p of points) {
              if (p < min) min = p;
              if (p > max) max = p;
            }
            const span = Math.max(0.01, max - min);
            const pad = span * 0.14;
            const lo = min - pad;
            const hi = max + pad;
            const yOf = (v: number) => cssH - 4 - ((v - lo) / (hi - lo)) * (cssH - 8);

            // Area gradient fill.
            const grad = ctx.createLinearGradient(0, 0, 0, cssH);
            grad.addColorStop(0, `${color}44`);
            grad.addColorStop(1, `${color}00`);
            ctx.beginPath();
            points.forEach((v, i) => {
              const x = (i / (points.length - 1)) * cssW;
              const y = yOf(v);
              if (i === 0) ctx.moveTo(x, y);
              else ctx.lineTo(x, y);
            });
            ctx.lineTo(cssW, cssH);
            ctx.lineTo(0, cssH);
            ctx.closePath();
            ctx.fillStyle = grad;
            ctx.fill();

            // Crisp live line.
            ctx.beginPath();
            points.forEach((v, i) => {
              const x = (i / (points.length - 1)) * cssW;
              const y = yOf(v);
              if (i === 0) ctx.moveTo(x, y);
              else ctx.lineTo(x, y);
            });
            ctx.strokeStyle = color;
            ctx.lineWidth = 1.7;
            ctx.lineJoin = "round";
            ctx.stroke();

            const last = points[points.length - 1] ?? 0;
            if (valEl) valEl.textContent = `${fmt(last)}${unit ? ` ${unit}` : ""}`;
            if (rangeEl) rangeEl.textContent = `min ${fmt(min)} · max ${fmt(max)}${warnHigh !== null ? ` · lim ${fmt(warnHigh)}` : ""}`;
          } else if (points.length === 1) {
            const v = points[0] ?? 0;
            if (valEl) valEl.textContent = `${fmt(v)}${unit ? ` ${unit}` : ""}`;
            if (rangeEl) rangeEl.textContent = "streaming…";
          }
        }
      }
      raf = requestAnimationFrame(render);
    };
    raf = requestAnimationFrame(render);
    return () => cancelAnimationFrame(raf);
  });
</script>

<div class="chart-card" data-chart={scalarKey}>
  <div class="chart-head">
    <span class="chart-dot" style="background:{color}"></span>
    <span class="ell">{label}</span>
    <span class="sp"></span>
    <b class="mono" bind:this={valEl}>—</b>
  </div>
  <canvas bind:this={canvas} class="chart-canvas"></canvas>
  <div class="chart-foot mono faint" bind:this={rangeEl}>waiting for samples…</div>
</div>

<style>
  .chart-card {
    border: 1px solid var(--glass-border);
    border-radius: 6px;
    background: var(--inset);
    padding: 7px 9px 5px;
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }
  .chart-head {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 11px;
    min-width: 0;
  }
  .chart-dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    flex: none;
  }
  .chart-canvas {
    width: 100%;
    height: 66px;
    display: block;
  }
  .chart-foot {
    font-size: 9.5px;
    display: flex;
    justify-content: space-between;
  }
</style>
