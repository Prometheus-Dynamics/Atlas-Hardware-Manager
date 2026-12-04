<script lang="ts">
  // Zero-DOM-churn 60 FPS HTML5 Canvas multi-axis strip-chart (e.g., Accelerometer X/Y/Z,
  // Gyroscope X/Y/Z, Magnetometer X/Y/Z on ONE unified chart with live per-axis readouts).
  import { onMount } from "svelte";
  import { subscribeFast } from "../stores/app.svelte";

  export type AxisSeries = {
    label: string;
    scalarKey: string;
    color: string;
    seed?: number[];
  };

  let {
    boardId = "",
    title,
    unit = "",
    series = [],
  }: {
    boardId?: string;
    title: string;
    unit?: string;
    series: AxisSeries[];
  } = $props();

  let canvas = $state<HTMLCanvasElement | null>(null);
  let readoutEl = $state<HTMLElement | null>(null);

  const MAX_POINTS = 160;
  let buffers = new Map<string, number[]>();
  let dirty = true;

  $effect(() => {
    for (const s of series) {
      let buf = buffers.get(s.scalarKey);
      if (!buf) {
        buf = (s.seed ?? []).slice(-MAX_POINTS);
        buffers.set(s.scalarKey, buf);
        dirty = true;
      } else if (s.seed && s.seed.length > 0) {
        const last = s.seed[s.seed.length - 1];
        if (last !== undefined && buf[buf.length - 1] !== last) {
          buf.push(last);
          if (buf.length > MAX_POINTS) buf.shift();
          dirty = true;
        }
      }
    }
  });

  $effect(() => {
    if (!boardId || series.length === 0) return;
    return subscribeFast(boardId, (frame) => {
      let updated = false;
      for (const s of series) {
        const v = frame.scalars[s.scalarKey];
        if (v !== undefined && Number.isFinite(v)) {
          let buf = buffers.get(s.scalarKey);
          if (!buf) {
            buf = [];
            buffers.set(s.scalarKey, buf);
          }
          buf.push(v);
          if (buf.length > MAX_POINTS) buf.shift();
          updated = true;
        }
      }
      if (updated) dirty = true;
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
        const cssW = Math.max(180, canvas.clientWidth || 320);
        const cssH = Math.max(66, canvas.clientHeight || 74);
        if (canvas.width !== Math.round(cssW * dpr) || canvas.height !== Math.round(cssH * dpr)) {
          canvas.width = Math.round(cssW * dpr);
          canvas.height = Math.round(cssH * dpr);
        }
        const ctx = canvas.getContext("2d");
        if (ctx) {
          ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
          ctx.clearRect(0, 0, cssW, cssH);

          // Reference horizontal lines.
          ctx.strokeStyle = "rgba(244, 224, 226, 0.11)";
          ctx.lineWidth = 1;
          for (const frac of [0.25, 0.5, 0.75]) {
            const y = Math.round(cssH * frac) + 0.5;
            ctx.beginPath();
            ctx.moveTo(0, y);
            ctx.lineTo(cssW, y);
            ctx.stroke();
          }

          let min = Infinity;
          let max = -Infinity;
          let maxLen = 0;
          for (const s of series) {
            const pts = buffers.get(s.scalarKey) ?? [];
            if (pts.length > maxLen) maxLen = pts.length;
            for (const p of pts) {
              if (p < min) min = p;
              if (p > max) max = p;
            }
          }

          if (maxLen >= 2 && Number.isFinite(min) && Number.isFinite(max)) {
            const span = Math.max(0.05, max - min);
            const pad = span * 0.15;
            const lo = min - pad;
            const hi = max + pad;
            const yOf = (v: number) => cssH - 4 - ((v - lo) / (hi - lo)) * (cssH - 8);

            for (const s of series) {
              const pts = buffers.get(s.scalarKey) ?? [];
              if (pts.length < 2) continue;
              ctx.beginPath();
              pts.forEach((v, i) => {
                const x = (i / (pts.length - 1)) * cssW;
                const y = yOf(v);
                if (i === 0) ctx.moveTo(x, y);
                else ctx.lineTo(x, y);
              });
              ctx.strokeStyle = s.color;
              ctx.lineWidth = 1.65;
              ctx.lineJoin = "round";
              ctx.stroke();
            }
          }

          if (readoutEl) {
            const parts = series.map((s) => {
              const pts = buffers.get(s.scalarKey) ?? [];
              const last = pts[pts.length - 1];
              return `${s.label} ${last !== undefined ? fmt(last) : "—"}`;
            });
            readoutEl.textContent = `${parts.join("  ·  ")}${unit ? ` ${unit}` : ""}`;
          }
        }
      }
      raf = requestAnimationFrame(render);
    };
    raf = requestAnimationFrame(render);
    return () => cancelAnimationFrame(raf);
  });
</script>

<div class="mchart-card" data-chart={title}>
  <div class="mchart-head">
    <b>{title}</b>
    <span class="sp"></span>
    <div class="mchart-leg">
      {#each series as s (s.scalarKey)}
        <span class="leg-item"><i style="background:{s.color}"></i>{s.label}</span>
      {/each}
    </div>
  </div>
  <canvas bind:this={canvas} class="mchart-canvas"></canvas>
  <div class="mchart-foot mono faint" bind:this={readoutEl}>waiting for samples…</div>
</div>

<style>
  .mchart-card {
    border: 1px solid var(--glass-border);
    border-radius: 6px;
    background: var(--inset);
    padding: 7px 10px 6px;
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }
  .mchart-head {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 11px;
  }
  .mchart-leg {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    font-size: 10px;
    color: var(--fg-muted);
  }
  .leg-item {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }
  .leg-item i {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    display: inline-block;
  }
  .mchart-canvas {
    width: 100%;
    height: 74px;
    display: block;
  }
  .mchart-foot {
    font-size: 10px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>
