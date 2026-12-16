<script lang="ts">
  // Precision gradient-filled SVG sparkline with fixed-window calm timebase and
  // padded Y-axis hysteresis so tiny sensor noise never shakes the curve vertically.
  import { onMount } from "svelte";

  let {
    values,
    series = 1,
    height = 34,
    minSpan = null,
    minFloor = null,
    maxCeil = null,
    windowSize = 60,
  }: {
    values: number[];
    series?: number | "offline";
    height?: number;
    minSpan?: number | null;
    minFloor?: number | null;
    maxCeil?: number | null;
    windowSize?: number;
  } = $props();

  let svgEl = $state<SVGSVGElement | null>(null);
  let widthPx = $state(160);

  // Hysteresis state held outside Svelte reactivity so Y-bounds stay rock-steady across updates.
  let boundLo = Number.NaN;
  let boundHi = Number.NaN;
  let shrinkStreak = 0;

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

  function computeStableBounds(dataLo: number, dataHi: number): [number, number] {
    const mid = (dataLo + dataHi) * 0.5;
    const floorSpan =
      minSpan !== null && minSpan > 0
        ? minSpan
        : Math.max(1, Math.abs(mid) * 0.08);
    const rawSpan = Math.max(floorSpan, dataHi - dataLo);
    const pad = rawSpan * 0.18;
    let targetLo = dataLo - pad;
    let targetHi = dataHi + pad;
    if (targetHi - targetLo < floorSpan) {
      const c = (targetLo + targetHi) * 0.5;
      targetLo = c - floorSpan * 0.5;
      targetHi = c + floorSpan * 0.5;
    }
    if (minFloor !== null && targetLo < minFloor) {
      targetLo = minFloor;
      targetHi = Math.max(targetHi, targetLo + floorSpan);
    }
    if (maxCeil !== null && targetHi > maxCeil) {
      targetHi = maxCeil;
      targetLo = Math.min(targetLo, targetHi - floorSpan);
      if (minFloor !== null && targetLo < minFloor) targetLo = minFloor;
    }

    if (!Number.isFinite(boundLo) || !Number.isFinite(boundHi) || boundHi <= boundLo) {
      boundLo = targetLo;
      boundHi = targetHi;
      shrinkStreak = 0;
      return [boundLo, boundHi];
    }

    // Expand immediately whenever any visible sample breaches the current bounds.
    if (dataLo < boundLo || dataHi > boundHi) {
      boundLo = Math.min(boundLo, targetLo);
      boundHi = Math.max(boundHi, targetHi);
      shrinkStreak = 0;
      return [boundLo, boundHi];
    }

    // Only relax/shrink bounds if visible values remain well inside (< 45% of span)
    // for 8 consecutive updates, preventing vertical jitter on quiet signals.
    const curSpan = boundHi - boundLo;
    const dataSpan = dataHi - dataLo;
    const targetSpan = targetHi - targetLo;
    const wellInside =
      curSpan > floorSpan * 1.15 &&
      dataSpan < curSpan * 0.45 &&
      targetSpan < curSpan * 0.72;
    if (wellInside) {
      shrinkStreak += 1;
      if (shrinkStreak >= 8) {
        boundLo = boundLo * 0.75 + targetLo * 0.25;
        boundHi = boundHi * 0.75 + targetHi * 0.25;
      }
    } else {
      shrinkStreak = 0;
    }

    if (minFloor !== null && boundLo < minFloor) boundLo = minFloor;
    if (maxCeil !== null && boundHi > maxCeil) boundHi = maxCeil;
    return [boundLo, boundHi];
  }

  const geom = $derived.by(() => {
    const W = Math.max(80, widthPx);
    const total = values.length;
    if (total < 2) return { line: "", startX: 0, lastX: W, lastY: height / 2, W, lo: 0, hi: 1 };
    const cap = Math.max(16, windowSize);
    const startIdx = total > cap ? total - cap : 0;
    const count = total - startIdx;
    let dataLo = Infinity;
    let dataHi = -Infinity;
    for (let i = startIdx; i < total; i++) {
      const v = values[i]!;
      if (!Number.isFinite(v)) continue;
      if (v < dataLo) dataLo = v;
      if (v > dataHi) dataHi = v;
    }
    if (!Number.isFinite(dataLo) || !Number.isFinite(dataHi)) {
      return { line: "", startX: 0, lastX: W, lastY: height / 2, W, lo: 0, hi: 1 };
    }
    const [lo, hi] = computeStableBounds(dataLo, dataHi);
    const span = Math.max(1e-6, hi - lo);
    const top = 3;
    const bottom = height - 3;
    // Fixed window spacing: a 60-second buffer always spans the full width calmly without stretching or jumping.
    const stepX = W / Math.max(1, cap - 1);
    const startX = Math.max(0, W - (count - 1) * stepX);
    let lastX = W;
    let lastY = (top + bottom) / 2;
    let line = "";
    for (let j = 0; j < count; j++) {
      const raw = values[startIdx + j]!;
      const v = Number.isFinite(raw) ? raw : lo;
      const x = startX + j * stepX;
      const norm = Math.max(0, Math.min(1, (v - lo) / span));
      const y = bottom - norm * (bottom - top);
      lastX = x;
      lastY = y;
      line += `${j === 0 ? "M" : "L"}${x.toFixed(1)},${y.toFixed(1)}`;
    }
    return { line, startX, lastX, lastY, W, lo, hi };
  });
</script>

<svg
  bind:this={svgEl}
  class="spark"
  viewBox="0 0 {geom.W} {height}"
  preserveAspectRatio="none"
  aria-hidden="true"
  data-spark-range="{geom.lo.toFixed(2)},{geom.hi.toFixed(2)}"
>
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
