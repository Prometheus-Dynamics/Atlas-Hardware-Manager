<script lang="ts">
  // Unified Active Pipelines & Live Results Strip (`ActivePipelinesBar.svelte`):
  // - Displays every concurrently running Daedalus pipeline (`active_runs`, backward-compatible
  //   with single-`active` HeliOS builds) with live Hz, 1-click result view jump, and per-pipeline Stop.
  // - Lets users add concurrent pipelines (`additive: true`) in 1 click so AprilTag + Stereo Depth
  //   + AI ML can all run simultaneously without stopping each other.
  import Icon from "../ui/Icon.svelte";
  import { call } from "../api/client";
  import { followBoardTopic } from "../api/live";

  export type ActiveRunChip = {
    graph: string;
    runId?: number;
    camera?: string;
    rateHz?: number;
    accelerator?: string;
  };

  export type ResultTab = "pipelines" | "cameras" | "results" | "field" | "depth3d" | "calibration";

  let {
    boardId,
    currentTab,
    onNavigate,
    onSelectGraph,
  }: {
    boardId: string;
    currentTab: ResultTab;
    onNavigate?: (ws: ResultTab) => void;
    onSelectGraph?: (graph: string) => void;
  } = $props();

  const QUICK_ADD_PIPELINES: { id: string; label: string; desc: string }[] = [
    { id: "apriltag-live", label: "AprilTag", desc: "Pure AprilTag detection, refined corners & single-tag 3D poses over Orion" },
    { id: "localization-live", label: "Localization", desc: "Multi-source 6-DOF robot pose fusion subscribing over Orion" },
    { id: "depth-live", label: "Depth", desc: "Unified mono, dual-cam stereo, SBS, or adaptive depth" },
    { id: "mapping-3d-live", label: "3D Mapping", desc: "Visual-inertial 3D map subscribing to AprilTag & feature feeds over Orion" },
    { id: "features-live", label: "Features", desc: "Live optical-flow keypoint detection and tracking" },
    { id: "ml-live", label: "AI / ML", desc: "Generic ML inference (object detection, classification, or mono depth)" },
  ];

  let runs = $state<ActiveRunChip[]>([]);
  let busyGraph = $state<string | null>(null);
  let menuOpen = $state(false);
  let errText = $state("");
  // False until the board answers pipeline.list (and again after a failed list): "—" is shown.
  let known = $state(false);
  // Set by the detections topic; false after 2.5 s of silence, which stops the pulse and clears Hz.
  let detFresh = $state(false);

  function friendlyName(graph: string): string {
    const lo = graph.toLowerCase();
    if (lo === "localization-live" || lo.includes("localization")) return "Localization";
    if (lo === "apriltag-live" || lo.includes("apriltag")) return "AprilTag";
    if (lo === "depth-live" || lo.includes("depth")) return "Depth";
    if (lo === "mapping-3d-live" || lo.includes("mapping")) return "3D Mapping";
    if (lo === "features-live") return "Features";
    if (lo === "ml-live") return "AI / ML";
    if (lo === "ml-detect-live" || lo.includes("yolo")) return "AI Detect";
    if (lo === "ml-classify-live" || lo.includes("classify")) return "AI Classify";
    return graph;
  }

  function resultTargetOf(graph: string): { tab: ResultTab; label: string } {
    const lo = graph.toLowerCase();
    if (lo.includes("ml-") || lo.includes("yolo") || lo.includes("classify") || lo.includes("tflite")) {
      return { tab: "cameras", label: "View AI Feed" };
    }
    return { tab: "field", label: "View 3D" };
  }

  function parseRunsPayload(raw: unknown): ActiveRunChip[] {
    if (!raw || typeof raw !== "object") return [];
    const obj = raw as Record<string, unknown>;
    const list = Array.isArray(obj.active_runs)
      ? obj.active_runs
      : Array.isArray(obj.runs) && obj.runs.length > 0
        ? obj.runs
        : obj.active && typeof obj.active === "object"
          ? [obj.active]
          : [];
    const out: ActiveRunChip[] = [];
    const seen = new Set<string>();
    for (const item of list) {
      if (!item || typeof item !== "object") continue;
      const r = item as Record<string, unknown>;
      const graph = typeof r.graph === "string" ? r.graph.trim() : typeof r.name === "string" ? r.name.trim() : "";
      if (!graph || seen.has(graph)) continue;
      seen.add(graph);
      out.push({
        graph,
        runId: typeof r.run_id === "number" ? r.run_id : undefined,
        camera: typeof r.camera === "string" ? r.camera : undefined,
        rateHz: typeof r.rate_hz === "number" && r.rate_hz > 0 ? r.rate_hz : undefined,
        accelerator: typeof r.accelerator === "string" ? r.accelerator : undefined,
      });
    }
    return out;
  }

  async function refreshRuns() {
    if (!boardId) return;
    try {
      const raw = await call<unknown>("board.pipeline.list", { id: boardId });
      runs = parseRunsPayload(raw);
      known = true;
    } catch {
      // Board may not expose daedalusd yet; keep quiet, but show no run list.
      runs = [];
      known = false;
    }
  }

  function broadcastChanged() {
    window.dispatchEvent(new CustomEvent("atlas:pipelines-changed", { detail: { boardId } }));
  }

  async function addConcurrentPipeline(graphId: string) {
    if (!boardId || busyGraph) return;
    busyGraph = graphId;
    menuOpen = false;
    errText = "";
    try {
      const res = await call<unknown>("board.pipeline.activate", {
        id: boardId,
        name: graphId,
        additive: true,
      });
      const next = parseRunsPayload(res);
      if (next.length > 0) {
        runs = next;
        known = true;
      } else await refreshRuns();
      broadcastChanged();
    } catch (e) {
      errText = e instanceof Error ? e.message : String(e);
    } finally {
      busyGraph = null;
    }
  }

  async function stopSingleRun(graphId: string) {
    if (!boardId || busyGraph) return;
    busyGraph = graphId;
    errText = "";
    try {
      const res = await call<unknown>("board.pipeline.stop", {
        id: boardId,
        name: graphId,
      });
      const resObj = res && typeof res === "object" ? (res as Record<string, unknown>) : null;
      if (resObj && Array.isArray(resObj.active_runs)) {
        runs = parseRunsPayload(resObj);
        known = true;
      } else {
        runs = runs.filter((r) => r.graph !== graphId);
        await refreshRuns();
      }
      broadcastChanged();
    } catch (e) {
      errText = e instanceof Error ? e.message : String(e);
    } finally {
      busyGraph = null;
    }
  }

  $effect(() => {
    const bid = boardId;
    if (!bid) {
      runs = [];
      known = false;
      return;
    }
    void refreshRuns();

    const onChanged = (e: Event) => {
      const ce = e as CustomEvent<{ boardId?: string }>;
      if (!ce.detail?.boardId || ce.detail.boardId === bid) {
        void refreshRuns();
      }
    };
    window.addEventListener("atlas:pipelines-changed", onChanged);

    // Live Hz + run list updates straight from `detections`
    let lastDetAt = 0;
    const staleTimer = setInterval(() => {
      if (document.hidden || lastDetAt === 0 || performance.now() - lastDetAt <= 2500) return;
      lastDetAt = 0;
      detFresh = false;
      if (runs.some((r) => r.rateHz !== undefined)) {
        runs = runs.map((r) => (r.rateHz !== undefined ? { ...r, rateHz: undefined } : r));
      }
    }, 500);
    const off = followBoardTopic<unknown>(bid, "detections", (sample) => {
      if (!sample || typeof sample !== "object") return;
      const s = sample as Record<string, unknown>;
      if (s.active === false) {
        lastDetAt = 0;
        detFresh = false;
        if (runs.length > 0) runs = [];
        return;
      }
      lastDetAt = performance.now();
      detFresh = true;
      if (Array.isArray(s.runs) && s.runs.length > 0) {
        const mapped: ActiveRunChip[] = [];
        const seen = new Set<string>();
        for (const item of s.runs) {
          if (!item || typeof item !== "object") continue;
          const r = item as Record<string, unknown>;
          const graph = typeof r.graph === "string" ? r.graph.trim() : "";
          if (!graph || seen.has(graph)) continue;
          seen.add(graph);
          mapped.push({
            graph,
            runId: typeof r.run_id === "number" ? r.run_id : undefined,
            camera: typeof r.camera === "string" ? r.camera : undefined,
            rateHz: typeof r.rate_hz === "number" && r.rate_hz > 0 ? r.rate_hz : undefined,
          });
        }
        if (mapped.length > 0) runs = mapped;
      } else if (typeof s.graph === "string" && s.graph.trim()) {
        const g = s.graph.trim();
        const hz = typeof s.rate_hz === "number" && s.rate_hz > 0 ? s.rate_hz : undefined;
        const existing = runs.find((r) => r.graph === g);
        if (existing) {
          if (hz !== undefined && existing.rateHz !== hz) {
            runs = runs.map((r) => (r.graph === g ? { ...r, rateHz: hz } : r));
          }
        } else if (runs.length === 0) {
          runs = [{ graph: g, rateHz: hz }];
        }
      }
    });

    return () => {
      window.removeEventListener("atlas:pipelines-changed", onChanged);
      clearInterval(staleTimer);
      off();
    };
  });
</script>

<div class="ap-bar" data-active-pipelines-bar>
  <span class="ap-lbl mono">LIVE RUNS</span>

  {#if !known}
    <span class="ap-empty">—</span>
  {:else if runs.length === 0}
    <span class="ap-empty">No pipelines running</span>
  {:else}
    <div class="ap-chips">
      {#each runs as run (run.graph)}
        {@const target = resultTargetOf(run.graph)}
        <div class="ap-chip" data-active-run={run.graph}>
          <button
            type="button"
            class="ap-chip-main"
            title={`Pipeline ${run.graph}${run.camera ? ` on ${run.camera}` : ""}`}
            onclick={() => onSelectGraph?.(run.graph)}
          >
            <span class="dot ok" class:pulse={detFresh}></span>
            <span class="ap-name">{friendlyName(run.graph)}</span>
            {#if run.rateHz}
              <span class="ap-hz mono">{Math.round(run.rateHz)} Hz</span>
            {/if}
          </button>

          {#if onNavigate && target.tab !== currentTab}
            <button
              type="button"
              class="ap-jump mono"
              data-jump-result={run.graph}
              title={`${target.label} for ${run.graph}`}
              onclick={() => onNavigate(target.tab)}
            >
              {target.label} →
            </button>
          {/if}

          <button
            type="button"
            class="ap-stop"
            data-stop-run={run.graph}
            disabled={busyGraph !== null}
            title={`Stop ${run.graph} (keeps other pipelines running)`}
            aria-label={`Stop ${run.graph}`}
            onclick={() => void stopSingleRun(run.graph)}
          >
            ×
          </button>
        </div>
      {/each}
    </div>
  {/if}

  <div class="ap-add-wrap">
    <button
      type="button"
      class="btn sm quiet ap-add-btn"
      data-add-pipeline-btn
      disabled={busyGraph !== null}
      aria-expanded={menuOpen}
      onclick={() => (menuOpen = !menuOpen)}
    >
      <Icon name="plus" />Add Pipeline
    </button>

    {#if menuOpen}
      <div class="ap-menu" data-add-pipeline-menu>
        <div class="ap-menu-hdr mono">RUN CONCURRENTLY (ADDITIVE)</div>
        {#each QUICK_ADD_PIPELINES as p (p.id)}
          {@const already = runs.some((r) => r.graph === p.id)}
          <button
            type="button"
            class="ap-menu-item"
            data-add-pipeline={p.id}
            onclick={() => void addConcurrentPipeline(p.id)}
          >
            <span class="ap-mi-top">
              <b>{p.label}</b>
              {#if already}<span class="chip ok mono" style="font-size:9px;padding:0 4px">Running</span>{/if}
            </span>
            <span class="ap-mi-sub">{p.desc}</span>
          </button>
        {/each}
      </div>
    {/if}
  </div>

  {#if errText}
    <span class="ap-err ell" title={errText}>{errText}</span>
  {/if}
</div>

<style>
  .ap-bar {
    display: flex;
    align-items: center;
    flex-wrap: nowrap;
    gap: 6px;
    padding: 0 10px;
    height: 30px;
    min-height: 30px;
    border-bottom: 1px solid var(--hairline);
    background: transparent;
    font-size: 11px;
    position: relative;
    z-index: 12;
    min-width: 0;
  }
  .ap-lbl {
    font-size: 9.5px;
    font-weight: 700;
    letter-spacing: 0.08em;
    color: var(--fg-faint);
    margin-right: 2px;
    white-space: nowrap;
    flex-shrink: 0;
  }
  .ap-empty {
    color: var(--fg-faint);
    font-size: 11px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .ap-chips {
    display: flex;
    align-items: center;
    flex-wrap: nowrap;
    gap: 5px;
    min-width: 0;
    flex: 1;
    overflow-x: auto;
    scrollbar-width: none;
  }
  .ap-chips::-webkit-scrollbar {
    display: none;
  }
  .ap-chip {
    display: inline-flex;
    align-items: center;
    flex-shrink: 0;
    height: 22px;
    border-radius: 99px;
    border: 1px solid var(--glass-border-strong);
    background: var(--glass);
    overflow: hidden;
  }
  .ap-chip-main {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 100%;
    padding: 0 7px 0 8px;
    border: 0;
    background: transparent;
    color: var(--fg);
    font: inherit;
    font-size: 11px;
    cursor: pointer;
    white-space: nowrap;
  }
  .ap-chip-main:hover {
    background: var(--glass-hover);
  }
  .ap-name {
    font-weight: 600;
    white-space: nowrap;
  }
  .ap-hz {
    font-size: 10px;
    color: var(--ok);
    white-space: nowrap;
  }
  .ap-jump {
    height: 100%;
    padding: 0 7px;
    border: 0;
    border-left: 1px solid var(--hairline);
    background: transparent;
    color: var(--accent-text);
    font-size: 10px;
    font-weight: 600;
    cursor: pointer;
    white-space: nowrap;
  }
  .ap-jump:hover {
    background: var(--accent-tint);
  }
  .ap-stop {
    width: 22px;
    height: 100%;
    border: 0;
    border-left: 1px solid var(--hairline);
    background: transparent;
    color: var(--fg-muted);
    font-size: 13px;
    line-height: 1;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }
  .ap-stop:hover {
    background: color-mix(in srgb, var(--err) 18%, transparent);
    color: var(--err);
  }
  .ap-add-wrap {
    position: relative;
    margin-left: auto;
    flex-shrink: 0;
  }
  .ap-add-btn {
    height: 22px;
    padding: 0 8px;
    font-size: 11px;
    white-space: nowrap;
  }
  .ap-menu {
    position: absolute;
    right: 0;
    top: calc(100% + 4px);
    width: 236px;
    padding: 5px;
    border-radius: var(--r);
    border: 1px solid var(--glass-border-strong);
    background: var(--glass-strong);
    backdrop-filter: blur(12px);
    box-shadow: 0 12px 28px rgba(0, 0, 0, 0.36);
    display: flex;
    flex-direction: column;
    gap: 2px;
    z-index: 40;
  }
  .ap-menu-hdr {
    padding: 3px 6px 4px;
    font-size: 9.5px;
    font-weight: 700;
    letter-spacing: 0.06em;
    color: var(--fg-faint);
  }
  .ap-menu-item {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 1px;
    padding: 6px 8px;
    border: 0;
    border-radius: var(--r);
    background: transparent;
    color: var(--fg);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .ap-menu-item:hover {
    background: var(--glass-hover);
  }
  .ap-mi-top {
    width: 100%;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    font-size: 11.5px;
  }
  .ap-mi-sub {
    font-size: 10px;
    color: var(--fg-muted);
  }
  .ap-err {
    color: var(--err);
    font-size: 10.5px;
    max-width: 240px;
  }
</style>
