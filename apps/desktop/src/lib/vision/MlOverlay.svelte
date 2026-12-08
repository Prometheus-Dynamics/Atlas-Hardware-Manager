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
  // - Renders ONLY when `detections.ml` is non-null AND carries live `detections` or `classes`
  // - Immediately clears any cached ML state when `detections.ml` is null, empty, or `enabled` is false
  // - Renders color-coded 2D bounding boxes (`label 92%` pills), Top-K Classification HUD,
  //   accelerator badge (`CORAL TPU` / `NEON` / `CPU`), and ML Stage Instrumentation strip
  //   (`Prep / H2D / Infer / D2H / Post` ms) when `timing_us` is present.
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

  function formatAccelBadge(raw?: string): { text: string; kind: "tpu" | "neon" | "cpu" } {
    const lo = (raw ?? "").trim().toLowerCase();
    if (!lo) return { text: "", kind: "cpu" };
    if (lo.includes("coral") || lo.includes("edgetpu") || lo.includes("tpu") || lo === "npu") {
      return { text: "CORAL TPU", kind: "tpu" };
    }
    if (lo.includes("neon") || lo.includes("simd") || lo.includes("xnnpack")) {
      return { text: "NEON", kind: "neon" };
    }
    if (lo.includes("cpu")) return { text: "CPU", kind: "cpu" };
    return { text: lo.toUpperCase(), kind: "cpu" };
  }

  let liveMl = $state<MlPayload | null>(null);
  let liveFps = $state<number>(0);

  $effect(() => {
    // When caller explicitly manages `ml` (even when `ml === null`) OR `enabled` is false,
    // never keep a separate topic subscription or stale state.
    if (!enabled || ml !== undefined || !boardId) {
      liveMl = null;
      liveFps = 0;
      return;
    }
    let lastAt = 0;
    const stamps: number[] = [];
    const off = followBoardTopic<unknown>(boardId, "detections", (sample) => {
      if (!sample || typeof sample !== "object") {
        liveMl = null;
        liveFps = 0;
        lastAt = 0;
        return;
      }
      const s = sample as Record<string, unknown>;
      if (s.active === false) {
        liveMl = null;
        liveFps = 0;
        lastAt = 0;
        return;
      }
      const raw = (s.ml ?? s.ml_detections ?? null) as MlPayload | null;
      if (!hasLiveMlContent(raw)) {
        // Immediately clear stale ML overlay when switching to a non-ML pipeline!
        liveMl = null;
        liveFps = 0;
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
      const now = performance.now();
      lastAt = now;
      stamps.push(now);
      while (stamps.length > 2 && now - stamps[0]! > 1500) stamps.shift();
      if (stamps.length >= 2) {
        const dt = (stamps[stamps.length - 1]! - stamps[0]!) / 1000;
        if (dt > 0.05) liveFps = Math.round(((stamps.length - 1) / dt) * 10) / 10;
      }
      liveMl = mlCam && raw.camera !== mlCam ? { ...raw, camera: mlCam } : raw;
    });
    const staleTimer = setInterval(() => {
      if (lastAt > 0 && performance.now() - lastAt > 2000) {
        liveMl = null;
        liveFps = 0;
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

  const frameW = $derived(activeMl?.width && activeMl.width > 0 ? activeMl.width : 1280);
  const frameH = $derived(activeMl?.height && activeMl.height > 0 ? activeMl.height : 800);

  const boxes = $derived.by(() => {
    const raw = activeMl?.detections;
    if (!Array.isArray(raw) || raw.length === 0) return [];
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
        const label = d.label || `class ${d.class_id ?? idx}`;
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

  const topClasses = $derived.by(() => {
    const raw = activeMl?.classes;
    if (!Array.isArray(raw) || raw.length === 0) return [];
    return raw.slice(0, compact ? 3 : 5).map((c, idx) => ({
      key: `${idx}-${c.class_id ?? c.label}`,
      label: c.label || `class ${c.class_id ?? idx}`,
      pct: Math.max(0, Math.min(100, Math.round((c.confidence ?? 0) * 100))),
      color: classColor(c.class_id, idx),
    }));
  });

  type TimingStage = { key: string; label: string; ms: number; bottleneck: boolean };
  const timingStages = $derived.by((): TimingStage[] => {
    const t = activeMl?.timing_us;
    if (!t || typeof t !== "object") return [];
    const pick = (a?: number, b?: number) =>
      typeof a === "number" && Number.isFinite(a)
        ? a
        : typeof b === "number" && Number.isFinite(b)
          ? b
          : null;
    const raw: { key: string; label: string; us: number | null }[] = [
      { key: "prep", label: "Prep", us: pick(t.prep, t.prep_us) },
      { key: "h2d", label: "H2D", us: pick(t.h2d, t.h2d_us) },
      { key: "infer", label: "Infer", us: pick(t.infer, t.infer_us) },
      { key: "d2h", label: "D2H", us: pick(t.d2h, t.d2h_us) },
      { key: "post", label: "Post", us: pick(t.post, t.post_us) },
    ];
    const valid = raw.filter((s): s is { key: string; label: string; us: number } => s.us !== null && s.us >= 0);
    if (valid.length === 0) return [];
    let maxUs = 0;
    for (const s of valid) if (s.us > maxUs) maxUs = s.us;
    return valid.map((s) => ({
      key: s.key,
      label: s.label,
      ms: s.us / 1000,
      bottleneck: maxUs > 0 && s.us === maxUs,
    }));
  });

  const accel = $derived(formatAccelBadge(activeMl?.accelerator));
  const displayFps = $derived(
    typeof activeMl?.fps === "number" && activeMl.fps > 0 ? activeMl.fps : liveFps,
  );
</script>

{#if activeMl && (boxes.length > 0 || topClasses.length > 0)}
  <div class="ml-ov" class:compact data-ml-overlay>
    {#if boxes.length > 0}
      <svg class="ml-svg" viewBox="0 0 {frameW} {frameH}" preserveAspectRatio="xMidYMid meet">
        {#each boxes as b (b.key)}
          <g data-ml-bbox={b.text}>
            <rect
              x={b.x}
              y={b.y}
              width={b.w}
              height={b.h}
              fill="none"
              stroke={b.color}
              stroke-width={Math.max(2.5, frameW * 0.0032)}
              rx="6"
            />
            <rect
              x={b.x}
              y={Math.max(0, b.y - Math.max(24, frameH * 0.036))}
              width={Math.max(92, b.text.length * Math.max(9.5, frameW * 0.0085) + 16)}
              height={Math.max(24, frameH * 0.036)}
              rx="5"
              fill={b.color}
            />
            <text
              x={b.x + 8}
              y={Math.max(16, b.y - Math.max(7, frameH * 0.011))}
              fill="#ffffff"
              font-size={Math.max(14, frameH * 0.022)}
              font-weight="700"
              font-family="IBM Plex Mono, ui-monospace, monospace"
            >
              {b.text}
            </text>
          </g>
        {/each}
      </svg>
    {/if}

    {#if topClasses.length > 0}
      <div class="ml-cls-hud" data-ml-classes>
        <div class="ml-cls-hdr mono">
          <span>AI CLASSIFY</span>
          <span class="sp"></span>
          {#if accel.text}
            <span class="ml-accel kind-{accel.kind}" data-ml-accel>{accel.text}</span>
          {/if}
          {#if displayFps > 0}
            <span class="ml-fps">{displayFps.toFixed(0)} fps</span>
          {/if}
        </div>
        {#each topClasses as c (c.key)}
          <div class="ml-cls-row">
            <span class="ml-cls-lbl ell">{c.label}</span>
            <div class="ml-cls-bar-bg">
              <div class="ml-cls-bar" style="width:{c.pct}%;background:{c.color}"></div>
            </div>
            <span class="ml-cls-pct mono">{c.pct}%</span>
          </div>
        {/each}
        {#if timingStages.length > 0}
          <div class="ml-timing mono" data-ml-timing>
            {#each timingStages as st (st.key)}
              <span class="ml-st" class:hot={st.bottleneck}>
                <em>{st.label}</em> {st.ms < 10 ? st.ms.toFixed(1) : Math.round(st.ms)}ms
              </span>
            {/each}
          </div>
        {/if}
      </div>
    {:else if accel.text || displayFps > 0 || timingStages.length > 0}
      <div class="ml-det-stack">
        <div class="ml-det-badge mono" data-ml-badge>
          <span>AI · {boxes.length}</span>
          {#if accel.text}<span class="ml-accel kind-{accel.kind}" data-ml-accel>{accel.text}</span>{/if}
          {#if displayFps > 0}<span class="ml-fps">{displayFps.toFixed(0)} fps</span>{/if}
        </div>
        {#if timingStages.length > 0}
          <div class="ml-timing floating mono" data-ml-timing>
            {#each timingStages as st (st.key)}
              <span class="ml-st" class:hot={st.bottleneck}>
                <em>{st.label}</em> {st.ms < 10 ? st.ms.toFixed(1) : Math.round(st.ms)}ms
              </span>
            {/each}
          </div>
        {/if}
      </div>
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
  .ml-cls-hud {
    position: absolute;
    right: 8px;
    top: 8px;
    width: 228px;
    max-width: calc(100% - 16px);
    padding: 7px 9px;
    border-radius: var(--r);
    border: 1px solid var(--glass-border-strong);
    background: rgba(12, 15, 22, 0.86);
    backdrop-filter: blur(8px);
    color: #f8fafc;
    display: flex;
    flex-direction: column;
    gap: 5px;
  }
  .ml-ov.compact .ml-cls-hud {
    width: 184px;
    padding: 5px 7px;
  }
  .ml-cls-hdr {
    display: flex;
    align-items: center;
    gap: 5px;
    font-size: 10px;
    font-weight: 700;
    letter-spacing: 0.05em;
    color: #cbd5e1;
  }
  .ml-accel {
    padding: 1px 5px;
    border-radius: 4px;
    font-size: 9.5px;
    font-weight: 700;
  }
  .ml-accel.kind-tpu {
    background: rgba(16, 185, 129, 0.25);
    border: 1px solid rgba(52, 211, 153, 0.65);
    color: #a7f3d0;
  }
  .ml-accel.kind-neon {
    background: rgba(139, 92, 246, 0.28);
    border: 1px solid rgba(167, 139, 250, 0.65);
    color: #ddd6fe;
  }
  .ml-accel.kind-cpu {
    background: rgba(148, 163, 184, 0.22);
    border: 1px solid rgba(148, 163, 184, 0.5);
    color: #e2e8f0;
  }
  .ml-fps {
    color: #34d399;
    font-size: 10px;
  }
  .ml-cls-row {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 58px 32px;
    align-items: center;
    gap: 6px;
    font-size: 11px;
  }
  .ml-cls-lbl {
    color: #f8fafc;
    font-weight: 500;
  }
  .ml-cls-bar-bg {
    height: 6px;
    border-radius: 99px;
    background: rgba(255, 255, 255, 0.14);
    overflow: hidden;
  }
  .ml-cls-bar {
    height: 100%;
    border-radius: 99px;
  }
  .ml-cls-pct {
    text-align: right;
    font-size: 10.5px;
    color: #cbd5e1;
  }
  .ml-timing {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 6px;
    padding-top: 4px;
    border-top: 1px solid rgba(255, 255, 255, 0.12);
    font-size: 9.5px;
    color: #94a3b8;
  }
  .ml-timing.floating {
    padding: 4px 7px;
    border-top: 0;
    border-radius: var(--r);
    border: 1px solid rgba(255, 255, 255, 0.14);
    background: rgba(12, 15, 22, 0.84);
  }
  .ml-st em {
    font-style: normal;
    opacity: 0.72;
  }
  .ml-st.hot {
    color: #fbbf24;
    font-weight: 700;
  }
  .ml-det-stack {
    position: absolute;
    right: 8px;
    top: 8px;
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: 4px;
    max-width: calc(100% - 16px);
  }
  .ml-det-badge {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 3px 8px;
    border-radius: var(--r);
    background: rgba(12, 15, 22, 0.84);
    border: 1px solid rgba(255, 255, 255, 0.16);
    color: #f8fafc;
    font-size: 10.5px;
  }
  .sp {
    flex: 1;
  }
</style>
