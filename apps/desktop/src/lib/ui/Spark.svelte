<script lang="ts">
  // Precision gradient-filled SVG sparkline with glowing terminal sample point.
  let { values, series = 1, height = 34 }: { values: number[]; series?: number | "offline"; height?: number } = $props();

  const W = 160;
  const uid = `sp-${Math.random().toString(36).slice(2, 8)}`;
  const colour = $derived(series === "offline" ? "var(--offline)" : `var(--series-${((series - 1) % 7) + 1})`);
  const geom = $derived.by(() => {
    if (values.length < 2) return { line: "", lastX: 0, lastY: height / 2 };
    const low = Math.min(...values);
    const high = Math.max(...values);
    const span = high - low || 1;
    const top = 3;
    const bottom = height - 3;
    let lastX = 0;
    let lastY = (top + bottom) / 2;
    const parts = values.map((value, i) => {
      const x = (i * W) / (values.length - 1);
      const y = high === low ? (top + bottom) / 2 : bottom - ((value - low) / span) * (bottom - top);
      lastX = x;
      lastY = y;
      return `${i === 0 ? "M" : "L"}${x.toFixed(1)},${y.toFixed(1)}`;
    });
    return { line: parts.join(""), lastX, lastY };
  });
</script>

<svg class="spark" viewBox="0 0 {W} {height}" preserveAspectRatio="none" aria-hidden="true">
  <defs>
    <linearGradient id={uid} x1="0" y1="0" x2="0" y2="1">
      <stop offset="0%" stop-color={colour} stop-opacity="0.28" />
      <stop offset="100%" stop-color={colour} stop-opacity="0.0" />
    </linearGradient>
  </defs>
  {#if geom.line}
    <path d="{geom.line}L{W},{height}L0,{height}Z" fill="url(#{uid})" />
    <path d={geom.line} fill="none" stroke={colour} stroke-width="1.6" vector-effect="non-scaling-stroke" stroke-linejoin="round" stroke-linecap="round" />
    <circle cx={geom.lastX} cy={geom.lastY} r="2.2" fill={colour} />
  {/if}
</svg>
