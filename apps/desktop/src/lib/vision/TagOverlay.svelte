<script lang="ts">
  // The AprilTag boxes on a camera's picture (`tagOverlay.ts`): each tag's box or corners, and a pill above it with its
  // label and distance. Only subtle geometric marks on the video, never a card.
  import { placeTagLabels, type LabelSpot, type LiveDetection } from "./tagOverlay";

  let {
    detections,
    frame,
    compact = false,
  }: { detections: LiveDetection[]; frame: { w: number; h: number }; compact?: boolean } = $props();

  const vw = $derived(frame.w);
  const vh = $derived(frame.h);
  const k = $derived(vw / (compact ? 380 : 640));
  const textOf = (det: LiveDetection) =>
    det.distM !== null && det.distM > 0 ? `${det.label} · ${det.distM.toFixed(2)}m` : det.label;
  // Each label clear of the others: two tags side by side never hide each other's label. Each keeps its row from the
  // frame before unless a new layout is clearly better, so labels hold still while the corners jitter.
  let lastPills: ReadonlyMap<number, LabelSpot> | undefined;
  const pills = $derived.by(() => {
    lastPills = placeTagLabels(
      detections.flatMap((det) => (det.box ? [{ id: det.id, box: det.box, text: textOf(det) }] : [])),
      vw,
      vh,
      k,
      lastPills,
    );
    return lastPills;
  });
</script>

<svg class="annot-svg" viewBox="0 0 {vw} {vh}" preserveAspectRatio="xMidYMid meet" aria-hidden="true">
  {#each detections as det (det.id)}
    {#if det.box}
      {@const box = det.box}
      {@const col = det.family ? "#10b981" : "#f59e0b"}
      {@const tagText = textOf(det)}
      {@const pill = pills.get(det.id)!}
      {@const pillW = pill.w}
      {@const pillH = pill.h}
      {@const pillY = pill.y}
      {@const pillX = pill.x}
      {@const line = (compact ? 3.2 : 2.4) * k}
      <g data-detection={det.family ? "tag" : "other"}>
        {#if det.corners && det.corners.length >= 4}
          <polygon
            points={det.corners.map((pt) => `${pt[0].toFixed(1)},${pt[1].toFixed(1)}`).join(" ")}
            fill={det.family ? "rgba(16, 185, 129, 0.10)" : "rgba(245, 158, 11, 0.12)"}
            stroke={col}
            stroke-width={line}
          />
          {#each det.corners as pt, ci (`c-${ci}`)}
            <circle cx={pt[0]} cy={pt[1]} r={3.6 * k} fill={col} />
          {/each}
        {:else}
          <rect
            x={box.x}
            y={box.y}
            width={box.w}
            height={box.h}
            rx={(det.family ? 4 : 20) * k}
            fill={det.family ? "rgba(16, 185, 129, 0.10)" : "rgba(245, 158, 11, 0.12)"}
            stroke={col}
            stroke-width={line}
          />
        {/if}

        <rect
          data-tag-label={det.id}
          x={pillX}
          y={pillY}
          width={pillW}
          height={pillH}
          rx={4 * k}
          fill="rgba(9, 12, 18, 0.80)"
          stroke={col}
          stroke-width={1.3 * k}
        />
        <text
          x={pillX + 8 * k}
          y={pillY + 15.2 * k}
          fill="#f8fafc"
          font-size={(compact ? 13 : 12.5) * k}
          font-weight="600"
          font-family="IBM Plex Mono, ui-monospace, monospace"
        >
          {tagText}
        </text>
      </g>
    {/if}
  {/each}
</svg>

<style>
.annot-svg {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  pointer-events: none;
  z-index: 3;
}
</style>
