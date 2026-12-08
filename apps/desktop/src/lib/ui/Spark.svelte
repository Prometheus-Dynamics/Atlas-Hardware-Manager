<script lang="ts">
  // Precision gradient-filled SVG sparkline with width-scaled constant-pace timebase:
  // wider overview cards show proportionally more history at the same calm px/sample pace
  // instead of stretching a tiny window across a wide card.
  import { onMount } from "svelte";

  let { values, series = 1, height = 34 }: { values: number[]; series?: number | "offline"; height?: number } = $props();

  const PX_PER_SAMPLE = 3.2;
  let svgEl = $state<SVGSVGElement | null>(null);
  let widthPx = $state(160);

  onMount(() => {
    const el = svgEl;
    if (!el || typeof ResizeObserver === "undefined") return;
    const sync = () => {
      const w = Math.round(el.clientWidth);
      if (w > 20) widthPx = w;
    };
    sync();
    const ro = new ResizeObserver(sync);
    ro.observe(el);
    return () => ro.disconnect();
  });

  const uid = `sp-${Math.random().toString(36).slice(2, 8)}`;
  const colour = $derived(series === "offline" ? "var(--offline)" : `var(--series-${((series - 1) % 7) + 1})`);
  const geom = $derived.by(() => {
    const W = Math.max(80, widthPx);
    if (values.length < 2) return { line: "", startX: 0, lastX: W, lastY: height / 2, W };
    // Scale sample window proportionally to live CSS width (~3.2 px/sample) and right-align so
    // narrow vs wide cards scroll at the exact same calm physical speed.
    const cap = Math.max(16, Math.round(W / PX_PER_SAMPLE));
    const shown = values.length > cap ? values.slice(-cap) : values;
    const low = Math.min(...shown);
    const high = Math.max(...shown);
    const span = high - low || 1;
    const top = 3;
    const bottom = height - 3;
    const stepX = shown.length >= cap ? W / (shown.length - 1) : PX_PER_SAMPLE;
    const startX = Math.max(0, W - (shown.length - 1) * stepX);
    let lastX = W;
    let lastY = (top + bottom) / 2;
    const parts = shown.map((value, i) => {
      const x = startX + i * stepX;
      const y = high === low ? (top + bottom) / 2 : bottom - ((value - low) / span) * (bottom - top);
      lastX = x;
      lastY = y;
      return `${i === 0 ? "M" : "L"}${x.toFixed(1)},${y.toFixed(1)}`;
    });
    return { line: parts.join(""), startX, lastX, lastY, W };
  });
</script>

<svg bind:this={svgEl} class="spark" viewBox="0 0 {geom.W} {height}" preserveAspectRatio="none" aria-hidden="true">
  <defs>
    <linearGradient id={uid} x1="0" y1="0" x2="0" y2="1">
      <stop offset="0%" stop-color={colour} stop-opacity="0.28" />
      <stop offset="100%" stop-color={colour} stop-opacity="0.0" />
    </linearGradient>
  </defs>
  {#if geom.line}
    <path d="{geom.line}L{geom.lastX.toFixed(1)},{height}L{geom.startX.toFixed(1)},{height}Z" fill="url(#{uid})" />
    <path d={geom.line} fill="none" stroke={colour} stroke-width="1.6" vector-effect="non-scaling-stroke" stroke-linejoin="round" stroke-linecap="round" />
    <circle cx={geom.lastX} cy={geom.lastY} r="2.2" fill={colour} />
  {/if}
</svg>
