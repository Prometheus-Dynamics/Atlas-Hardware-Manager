<script lang="ts">
  // The points a mapping run follows, on the camera's picture: each a dot at its newest place with a short trail of
  // where it was in the results before (`featureTracks.ts`).
  import type { FeatureTrack } from "./featureTracks";

  let {
    tracks,
    frame,
    compact = false,
  }: { tracks: FeatureTrack[]; frame: { w: number; h: number }; compact?: boolean } = $props();

  const k = $derived(frame.w / (compact ? 380 : 640));
</script>

<svg
  class="feat-svg"
  viewBox="0 0 {frame.w} {frame.h}"
  preserveAspectRatio="xMidYMid meet"
  aria-hidden="true"
  data-feature-overlay={tracks.length}
>
  {#each tracks as t (t.id)}
    <g data-feature={t.id} data-trail={t.trail.length}>
      {#if t.trail.length > 1}
        <polyline
          points={t.trail.map(([x, y]) => `${x.toFixed(1)},${y.toFixed(1)}`).join(" ")}
          fill="none"
          stroke="#38bdf8"
          stroke-opacity="0.7"
          stroke-width={1.6 * k}
          stroke-linejoin="round"
          stroke-linecap="round"
        />
      {/if}
      <circle cx={t.x} cy={t.y} r={2.6 * k} fill={t.trail.length > 1 ? "#38bdf8" : "#f8fafc"} />
    </g>
  {/each}
</svg>

<style>
  .feat-svg {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    pointer-events: none;
    z-index: 4;
  }
</style>
