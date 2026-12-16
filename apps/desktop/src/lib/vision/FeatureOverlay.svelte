<script lang="ts">
  // High-FPS <canvas> Feature Tracking Overlay (replaces ~720 per-frame SVG DOM nodes that choked WebKitGTK):
  // - Single HiDPI canvas drawn inside a coalesced requestAnimationFrame callback
  // - Exact `object-fit: contain` aspect-ratio projection matching the underlying camera frame (`frame.w x frame.h`)
  // - Zero DOM churn per frame, crisp cyan motion trails and emerald/cyan feature dots.
  import { onMount } from "svelte";
  import type { FeatureTrack } from "./featureTracks";

  let {
    tracks,
    frame,
    compact = false,
  }: { tracks: FeatureTrack[]; frame: { w: number; h: number }; compact?: boolean } = $props();

  let canvasEl = $state<HTMLCanvasElement | null>(null);
  let cssW = 0;
  let cssH = 0;
  let rafId = 0;

  function draw() {
    rafId = 0;
    const canvas = canvasEl;
    if (!canvas) return;
    const w = cssW || canvas.clientWidth;
    const h = cssH || canvas.clientHeight;
    if (w <= 0 || h <= 0) return;

    const dpr = Math.min(2, window.devicePixelRatio || 1);
    const pw = Math.max(1, Math.round(w * dpr));
    const ph = Math.max(1, Math.round(h * dpr));
    if (canvas.width !== pw || canvas.height !== ph) {
      canvas.width = pw;
      canvas.height = ph;
    }

    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, w, h);

    const list = tracks;
    const fw = Math.max(1, frame.w);
    const fh = Math.max(1, frame.h);
    if (!list || list.length === 0) return;

    // Match `<img style="object-fit: contain">` letterbox/pillarbox transform
    const scale = Math.min(w / fw, h / fh);
    const drawW = fw * scale;
    const drawH = fh * scale;
    const ox = (w - drawW) * 0.5;
    const oy = (h - drawH) * 0.5;
    const k = (compact ? 0.85 : 1.0) * Math.max(0.75, Math.min(1.4, drawW / 640));

    // Pass 1: batched polyline trails (single stroke call -> 1 GPU path flush!)
    ctx.beginPath();
    for (let i = 0; i < list.length; i++) {
      const trail = list[i]!.trail;
      if (trail.length < 2) continue;
      const p0 = trail[0]!;
      ctx.moveTo(ox + p0[0] * scale, oy + p0[1] * scale);
      for (let j = 1; j < trail.length; j++) {
        const pt = trail[j]!;
        ctx.lineTo(ox + pt[0] * scale, oy + pt[1] * scale);
      }
    }
    ctx.strokeStyle = "rgba(34, 211, 238, 0.78)";
    ctx.lineWidth = 1.7 * k;
    ctx.lineJoin = "round";
    ctx.lineCap = "round";
    ctx.stroke();

    // Pass 2: tracked dots (emerald) and fresh dots (cyan) in two batched fill calls
    const r = 2.8 * k;
    const twoPi = Math.PI * 2;
    ctx.lineWidth = 0.9 * k;
    ctx.strokeStyle = "#042f2e";

    ctx.beginPath();
    for (let i = 0; i < list.length; i++) {
      const t = list[i]!;
      if (t.trail.length <= 1) continue;
      const px = ox + t.x * scale;
      const py = oy + t.y * scale;
      ctx.moveTo(px + r, py);
      ctx.arc(px, py, r, 0, twoPi);
    }
    ctx.fillStyle = "#10b981";
    ctx.fill();
    ctx.stroke();

    ctx.beginPath();
    for (let i = 0; i < list.length; i++) {
      const t = list[i]!;
      if (t.trail.length > 1) continue;
      const px = ox + t.x * scale;
      const py = oy + t.y * scale;
      ctx.moveTo(px + r, py);
      ctx.arc(px, py, r, 0, twoPi);
    }
    ctx.fillStyle = "#22d3ee";
    ctx.fill();
    ctx.stroke();
  }

  function scheduleDraw() {
    if (rafId || document.hidden || typeof requestAnimationFrame === "undefined") return;
    rafId = requestAnimationFrame(draw);
  }

  $effect(() => {
    void tracks;
    void frame.w;
    void frame.h;
    void compact;
    scheduleDraw();
  });

  onMount(() => {
    const el = canvasEl;
    if (!el) return;
    cssW = el.clientWidth;
    cssH = el.clientHeight;
    scheduleDraw();
    const ro = new ResizeObserver((entries) => {
      const rect = entries[0]?.contentRect;
      if (rect) {
        cssW = rect.width;
        cssH = rect.height;
        scheduleDraw();
      }
    });
    ro.observe(el);
    return () => {
      ro.disconnect();
      if (rafId) {
        cancelAnimationFrame(rafId);
        rafId = 0;
      }
    };
  });
  const maxTrail = $derived.by(() => {
    let m = 0;
    for (let i = 0; i < tracks.length; i++) {
      const len = tracks[i]!.trail.length;
      if (len > m) m = len;
    }
    return m;
  });
  const firstFeaturePos = $derived(
    tracks.length > 0 ? `${tracks[0]!.x.toFixed(1)},${tracks[0]!.y.toFixed(1)}` : "",
  );
</script>

<canvas
  bind:this={canvasEl}
  class="feat-canvas"
  aria-hidden="true"
  data-feature-overlay={tracks.length}
  data-max-trail={maxTrail}
  data-first-feature={firstFeaturePos}
></canvas>

<style>
  .feat-canvas {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    pointer-events: none;
    z-index: 4;
    display: block;
  }
</style>
