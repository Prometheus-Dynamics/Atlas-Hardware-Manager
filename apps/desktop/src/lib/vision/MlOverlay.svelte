<script lang="ts" module>
  export type MlDetection = {
    class_id?: number;
    label?: string;
    confidence?: number;
    bbox?: [number, number, number, number] | number[];
  };

  export type MlClassScore = {
    class_id?: number;
    label?: string;
    confidence?: number;
  };

  export type MlTimingUs = {
    prep?: number;
    prep_us?: number;
    h2d?: number;
    h2d_us?: number;
    infer?: number;
    infer_us?: number;
    d2h?: number;
    d2h_us?: number;
    post?: number;
    post_us?: number;
    total?: number;
    total_us?: number;
  };

  export type MlPayload = {
    camera?: string;
    accelerator?: string;
    model_path?: string;
    labels_path?: string;
    fps?: number;
    width?: number;
    height?: number;
    detections?: MlDetection[];
    classes?: MlClassScore[];
    timing_us?: MlTimingUs | null;
  };

  export function hasLiveMlContent(raw: MlPayload | null | undefined): raw is MlPayload {
    if (!raw || typeof raw !== "object") return false;
    const dets = Array.isArray(raw.detections) ? raw.detections : [];
    const cls = Array.isArray(raw.classes) ? raw.classes : [];
    return dets.length > 0 || cls.length > 0;
  }
</script>

<script lang="ts">
  // Reusable Live AI / ML Overlay (`MlOverlay.svelte`):
  // - Renders ONLY subtle geometric overlays on the video canvas (YOLO 2D bounding boxes + minimal
  //   single-line class/score labels); NEVER renders an opaque floating classification card over video.
  // - Immediately clears any cached ML state when `detections.ml` is null, empty, or `enabled` is false.
  import { followBoardTopic } from "../api/live";
  import type { BoardCamera } from "../board/types";
  import { cameraMatchesTarget, camerasMatch } from "./cameraStream";

  let {
    boardId = "",
    ml = undefined,
    camera = null,
    enabled = true,
    compact = false,
  }: {
    boardId?: string;
    ml?: MlPayload | null;
    camera?: BoardCamera | string | null;
    enabled?: boolean;
    compact?: boolean;
  } = $props();

  const CLASS_PALETTE = [
    "#e5484d",
    "#10b981",
    "#38bdf8",
    "#f59e0b",
    "#a855f7",
    "#ec4899",
    "#14b8a6",
    "#f97316",
  ];

  function classColor(id?: number, idx = 0): string {
    const key = typeof id === "number" && Number.isFinite(id) ? Math.abs(Math.round(id)) : idx;
    return CLASS_PALETTE[key % CLASS_PALETTE.length]!;
  }

  let liveMl = $state<MlPayload | null>(null);

  $effect(() => {
    // When caller explicitly manages `ml` (even when `ml === null`) OR `enabled` is false,
    // never keep a separate topic subscription or stale state.
    if (!enabled || ml !== undefined || !boardId) {
      liveMl = null;
      return;
    }
    let lastAt = 0;
    const off = followBoardTopic<unknown>(boardId, "detections", (sample) => {
      if (!sample || typeof sample !== "object") {
        liveMl = null;
        lastAt = 0;
        return;
      }
      const s = sample as Record<string, unknown>;
      if (s.active === false) {
        liveMl = null;
        lastAt = 0;
        return;
      }
      const raw = (s.ml ?? s.ml_output ?? s.ml_detections ?? null) as MlPayload | null;
      if (!hasLiveMlContent(raw)) {
        // Immediately clear stale ML overlay when switching to a non-ML pipeline!
        liveMl = null;
        lastAt = 0;
        return;
      }
      // Preserve explicit `ml.camera`, or fall back to matching ML run's camera if present on topic
      let mlCam = typeof raw.camera === "string" && raw.camera.trim() ? raw.camera.trim() : undefined;
      if (!mlCam && Array.isArray(s.runs)) {
        const mlRun = (s.runs as Record<string, unknown>[]).find(
          (r) => typeof r?.graph === "string" && /(?:ml|yolo|classify|tflite)/i.test(r.graph),
        );
        if (mlRun && typeof mlRun.camera === "string" && mlRun.camera.trim()) {
          mlCam = mlRun.camera.trim();
        }
      }
      lastAt = performance.now();
      liveMl = mlCam && raw.camera !== mlCam ? { ...raw, camera: mlCam } : raw;
    });
    const staleTimer = setInterval(() => {
      if (!document.hidden && lastAt > 0 && performance.now() - lastAt > 2000) {
        liveMl = null;
        lastAt = 0;
      }
    }, 500);
    return () => {
      clearInterval(staleTimer);
      off();
    };
  });

  const activeMl = $derived.by((): MlPayload | null => {
    if (!enabled) return null;
    const candidate = ml !== undefined ? ml : liveMl;
    if (!hasLiveMlContent(candidate)) return null;
    // Strict per-camera binding: if ML payload stamps a camera and this viewport knows its camera,
    // NEVER render ML results onto a different camera!
    if (candidate.camera && camera) {
      const ok =
        typeof camera === "string"
          ? camerasMatch(camera, candidate.camera)
          : cameraMatchesTarget(camera, candidate.camera);
      if (!ok) return null;
    }
    return candidate;
  });

  // No frame size reported means the boxes have no known place on the video: draw none.
  const frameW = $derived(activeMl?.width && activeMl.width > 0 ? activeMl.width : 0);
  const frameH = $derived(activeMl?.height && activeMl.height > 0 ? activeMl.height : 0);

  const boxes = $derived.by(() => {
    const raw = activeMl?.detections;
    if (!Array.isArray(raw) || raw.length === 0) return [];
    if (frameW <= 0 || frameH <= 0) return [];
    return raw
      .map((d, idx) => {
        const bb = d.bbox;
        if (!Array.isArray(bb) || bb.length < 4) return null;
        let x1 = Number(bb[0]);
        let y1 = Number(bb[1]);
        let x2 = Number(bb[2]);
        let y2 = Number(bb[3]);
        if (![x1, y1, x2, y2].every(Number.isFinite)) return null;
        if (Math.max(Math.abs(x1), Math.abs(y1), Math.abs(x2), Math.abs(y2)) <= 1.05) {
          x1 *= frameW;
          x2 *= frameW;
          y1 *= frameH;
          y2 *= frameH;
        }
        const x = Math.max(0, Math.min(x1, x2));
        const y = Math.max(0, Math.min(y1, y2));
        const w = Math.max(2, Math.abs(x2 - x1));
        const h = Math.max(2, Math.abs(y2 - y1));
        const conf = typeof d.confidence === "number" ? Math.round(d.confidence * 100) : null;
        const label = d.label || (typeof d.class_id === "number" ? `class ${d.class_id}` : "—");
        return {
          key: `${idx}-${d.class_id ?? label}`,
          x,
          y,
          w,
          h,
          color: classColor(d.class_id, idx),
          text: conf !== null ? `${label} ${conf}%` : label,
        };
      })
      .filter((v): v is NonNullable<typeof v> => v !== null);
  });

  const hasClasses = $derived(Array.isArray(activeMl?.classes) && activeMl.classes.length > 0);
</script>

{#if activeMl && (boxes.length > 0 || hasClasses)}
  <div class="ml-ov" class:compact data-ml-overlay>
    {#if boxes.length > 0}
      {@const tagH = Math.max(20, frameH * 0.03)}
      {@const fontSize = Math.max(12, frameH * 0.019)}
      {@const strokeW = Math.max(2, frameW * 0.0024)}
      <svg class="ml-svg" viewBox="0 0 {frameW} {frameH}" preserveAspectRatio="xMidYMid meet">
        {#each boxes as b (b.key)}
          {@const tagW = Math.max(76, b.text.length * Math.max(8, frameW * 0.0074) + 14)}
          {@const tagX = Math.max(2, Math.min(frameW - tagW - 2, b.x))}
          {@const tagY = b.y >= tagH + 4 ? b.y - tagH - 2 : b.y + 4}
          <g data-ml-bbox={b.text}>
            <rect
              x={b.x}
              y={b.y}
              width={b.w}
              height={b.h}
              fill="none"
              stroke={b.color}
              stroke-width={strokeW}
              rx="4"
            />
            <rect
              x={tagX}
              y={tagY}
              width={tagW}
              height={tagH}
              rx="4"
              fill="rgba(9, 12, 18, 0.78)"
              stroke={b.color}
              stroke-width={Math.max(1.2, strokeW * 0.55)}
            />
            <text
              x={tagX + 7}
              y={tagY + tagH * 0.71}
              fill="#f8fafc"
              font-size={fontSize}
              font-weight="600"
              font-family="IBM Plex Mono, ui-monospace, monospace"
            >
              {b.text}
            </text>
          </g>
        {/each}
      </svg>
    {/if}
  </div>
{/if}

<style>
  .ml-ov {
    position: absolute;
    inset: 0;
    pointer-events: none;
    z-index: 6;
    overflow: hidden;
  }
  .ml-svg {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
  }
</style>
