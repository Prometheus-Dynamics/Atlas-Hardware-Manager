<script lang="ts">
  // Reusable Live AI / ML Overlay (`MlOverlay.svelte`):
  // - Renders crisp color-coded 2D bounding boxes (`label 92%` pills) from `detections.ml.detections`
  // - Renders a sleek Top-K Classification HUD card (live probability bars + accelerator badge + FPS)
  //   from `detections.ml.classes`
  // - Accepts either a direct `ml` payload OR a `boardId` to subscribe to `detections` automatically.
  import { followBoardTopic } from "../api/live";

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

  export type MlPayload = {
    accelerator?: string;
    fps?: number;
    width?: number;
    height?: number;
    detections?: MlDetection[];
    classes?: MlClassScore[];
  };

  let {
    boardId = "",
    ml = null,
    compact = false,
  }: {
    boardId?: string;
    ml?: MlPayload | null;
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
  let liveFps = $state<number>(0);

  $effect(() => {
    if (ml !== null || !boardId) {
      liveMl = null;
      return;
    }
    let lastAt = 0;
    const stamps: number[] = [];
    const off = followBoardTopic<unknown>(boardId, "detections", (sample) => {
      if (!sample || typeof sample !== "object") return;
      const s = sample as Record<string, unknown>;
      const raw = (s.ml ?? s.ml_detections ?? null) as MlPayload | null;
      if (!raw || typeof raw !== "object") return;
      const dets = Array.isArray(raw.detections) ? raw.detections : [];
      const cls = Array.isArray(raw.classes) ? raw.classes : [];
      if (dets.length === 0 && cls.length === 0 && !raw.accelerator) return;
      const now = performance.now();
      lastAt = now;
      stamps.push(now);
      while (stamps.length > 2 && now - stamps[0]! > 1500) stamps.shift();
      if (stamps.length >= 2) {
        const dt = (stamps[stamps.length - 1]! - stamps[0]!) / 1000;
        if (dt > 0.05) liveFps = Math.round(((stamps.length - 1) / dt) * 10) / 10;
      }
      liveMl = raw;
    });
    const staleTimer = setInterval(() => {
      if (lastAt > 0 && performance.now() - lastAt > 2500) {
        liveMl = null;
        liveFps = 0;
        lastAt = 0;
      }
    }, 600);
    return () => {
      clearInterval(staleTimer);
      off();
    };
  });

  const activeMl = $derived(ml ?? liveMl);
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
        // Support both normalized [0..1] and pixel coordinates cleanly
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

  const accelLabel = $derived((activeMl?.accelerator || "").toUpperCase());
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
          {#if accelLabel}
            <span class="ml-accel">{accelLabel}</span>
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
      </div>
    {:else if accelLabel || displayFps > 0}
      <div class="ml-det-badge mono" data-ml-badge>
        <span>AI · {boxes.length}</span>
        {#if accelLabel}<span class="ml-accel">{accelLabel}</span>{/if}
        {#if displayFps > 0}<span>{displayFps.toFixed(0)} fps</span>{/if}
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
    width: 210px;
    max-width: calc(100% - 16px);
    padding: 7px 9px;
    border-radius: var(--r);
    border: 1px solid var(--glass-border-strong);
    background: rgba(12, 15, 22, 0.84);
    backdrop-filter: blur(8px);
    color: #f8fafc;
    display: flex;
    flex-direction: column;
    gap: 5px;
  }
  .ml-ov.compact .ml-cls-hud {
    width: 168px;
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
    background: rgba(139, 92, 246, 0.3);
    border: 1px solid rgba(167, 139, 250, 0.65);
    color: #ddd6fe;
    font-size: 9.5px;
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
  .ml-det-badge {
    position: absolute;
    right: 8px;
    top: 8px;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 3px 8px;
    border-radius: var(--r);
    background: rgba(12, 15, 22, 0.82);
    border: 1px solid rgba(255, 255, 255, 0.16);
    color: #f8fafc;
    font-size: 10.5px;
  }
  .sp {
    flex: 1;
  }
</style>
