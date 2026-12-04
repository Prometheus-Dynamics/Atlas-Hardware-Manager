<script lang="ts">
  // Interactive Daedalus / Eidos Vision Pipeline Graph Editor: preset switcher, draggable DAG
  // nodes with cubic Bezier links, per-stage timing budget bar, and live parameter inspector.
  import Icon from "../ui/Icon.svelte";
  import type { BoardDevice } from "../board/types";

  let {
    boardName,
    online = true,
    hardware = [],
  }: {
    boardName: string;
    online?: boolean;
    hardware?: BoardDevice[];
  } = $props();

  type Crate = "Styx" | "Eidos" | "Daedalus" | "Orion";
  type ParamDef = { key: string; label: string; kind: "range" | "toggle" | "select"; value: number | boolean | string; min?: number; max?: number; step?: number; unit?: string; options?: string[] };
  type NodeDef = {
    id: string;
    title: string;
    crate: Crate;
    x: number;
    y: number;
    enabled: boolean;
    avgMs: number;
    params: ParamDef[];
  };
  type EdgeDef = { from: string; to: string; label: string };
  type PresetId = "apriltag-120" | "multitag-map" | "stereo-depth";

  const NODE_W = 166;
  const NODE_H = 72;

  function presetGraph(id: PresetId): { nodes: NodeDef[]; edges: EdgeDef[] } {
    if (id === "multitag-map") {
      return {
        nodes: [
          { id: "cam-l", title: "Styx Cam 0", crate: "Styx", x: 24, y: 28, enabled: true, avgMs: 0.7, params: [{ key: "fps", label: "Target FPS", kind: "range", value: 120, min: 30, max: 120, step: 10, unit: "fps" }, { key: "exp", label: "Exposure", kind: "range", value: 900, min: 100, max: 8000, step: 100, unit: "µs" }] },
          { id: "cam-r", title: "Styx Cam 1", crate: "Styx", x: 24, y: 136, enabled: true, avgMs: 0.7, params: [{ key: "fps", label: "Target FPS", kind: "range", value: 120, min: 30, max: 120, step: 10, unit: "fps" }, { key: "exp", label: "Exposure", kind: "range", value: 900, min: 100, max: 8000, step: 100, unit: "µs" }] },
          { id: "detect", title: "Eidos AprilTag", crate: "Eidos", x: 240, y: 80, enabled: true, avgMs: 2.8, params: [{ key: "family", label: "Tag family", kind: "select", value: "36h11", options: ["36h11", "16h5", "25h9"] }, { key: "decimate", label: "Quad decimate", kind: "range", value: 1.5, min: 1, max: 4, step: 0.5 }, { key: "neon", label: "NEON SIMD", kind: "toggle", value: true }] },
          { id: "fusion", title: "Factor Graph Fusion", crate: "Daedalus", x: 460, y: 80, enabled: true, avgMs: 1.4, params: [{ key: "imu", label: "Fuse CM5 IMU", kind: "toggle", value: true }, { key: "reject", label: "Max reproj err", kind: "range", value: 1.8, min: 0.5, max: 5, step: 0.1, unit: "px" }] },
          { id: "orion-pub", title: "Orion / NT4 Pub", crate: "Orion", x: 676, y: 80, enabled: true, avgMs: 0.3, params: [{ key: "rate", label: "Publish rate", kind: "range", value: 100, min: 20, max: 120, step: 10, unit: "Hz" }] },
        ],
        edges: [
          { from: "cam-l", to: "detect", label: "Y8 · 1280×800" },
          { from: "cam-r", to: "detect", label: "Y8 · 1280×800" },
          { from: "detect", to: "fusion", label: "TagDetections[]" },
          { from: "fusion", to: "orion-pub", label: "Pose3d + Cov" },
        ],
      };
    }
    if (id === "stereo-depth") {
      return {
        nodes: [
          { id: "cam-l", title: "Styx Left", crate: "Styx", x: 24, y: 28, enabled: true, avgMs: 0.8, params: [{ key: "fps", label: "Target FPS", kind: "range", value: 90, min: 30, max: 120, step: 10, unit: "fps" }] },
          { id: "cam-r", title: "Styx Right", crate: "Styx", x: 24, y: 136, enabled: true, avgMs: 0.8, params: [{ key: "fps", label: "Target FPS", kind: "range", value: 90, min: 30, max: 120, step: 10, unit: "fps" }] },
          { id: "rect", title: "Stereo Rectify", crate: "Eidos", x: 240, y: 80, enabled: true, avgMs: 1.6, params: [{ key: "scale", label: "Downscale", kind: "select", value: "0.5x", options: ["1.0x", "0.5x", "0.25x"] }] },
          { id: "sgm", title: "SGM Dense Depth", crate: "Eidos", x: 456, y: 80, enabled: true, avgMs: 4.1, params: [{ key: "disp", label: "Max disparity", kind: "range", value: 64, min: 32, max: 128, step: 16, unit: "px" }] },
          { id: "orion-pub", title: "Orion PointCloud", crate: "Orion", x: 672, y: 80, enabled: true, avgMs: 0.4, params: [{ key: "rate", label: "Publish rate", kind: "range", value: 30, min: 10, max: 60, step: 5, unit: "Hz" }] },
        ],
        edges: [
          { from: "cam-l", to: "rect", label: "Sync frame L" },
          { from: "cam-r", to: "rect", label: "Sync frame R" },
          { from: "rect", to: "sgm", label: "Rectified pair" },
          { from: "sgm", to: "orion-pub", label: "DepthMap16" },
        ],
      };
    }
    return {
      nodes: [
        { id: "cam-0", title: "Styx OV9782", crate: "Styx", x: 28, y: 76, enabled: true, avgMs: 0.65, params: [{ key: "fps", label: "Target FPS", kind: "range", value: 120, min: 30, max: 120, step: 10, unit: "fps" }, { key: "exp", label: "Exposure", kind: "range", value: 750, min: 100, max: 8000, step: 50, unit: "µs" }, { key: "gain", label: "Analog gain", kind: "range", value: 4.0, min: 1, max: 16, step: 0.5, unit: "x" }] },
        { id: "quads", title: "Eidos Quad + Tag", crate: "Eidos", x: 244, y: 76, enabled: true, avgMs: 2.35, params: [{ key: "family", label: "Tag family", kind: "select", value: "36h11", options: ["36h11", "16h5", "25h9"] }, { key: "decimate", label: "Quad decimate", kind: "range", value: 1.0, min: 1, max: 4, step: 0.5 }, { key: "neon", label: "NEON SIMD", kind: "toggle", value: true }] },
        { id: "sqpnp", title: "SQPNP Pose Solver", crate: "Daedalus", x: 460, y: 76, enabled: true, avgMs: 0.55, params: [{ key: "multi", label: "Multi-tag PnP", kind: "toggle", value: true }, { key: "ambiguity", label: "Max ambiguity", kind: "range", value: 0.2, min: 0.05, max: 0.5, step: 0.05 }] },
        { id: "orion-pub", title: "Orion / NT4 Out", crate: "Orion", x: 676, y: 76, enabled: true, avgMs: 0.22, params: [{ key: "rate", label: "Publish rate", kind: "range", value: 120, min: 20, max: 120, step: 10, unit: "Hz" }] },
      ],
      edges: [
        { from: "cam-0", to: "quads", label: "Y8 · 1280×800" },
        { from: "quads", to: "sqpnp", label: "Corners[]" },
        { from: "sqpnp", to: "orion-pub", label: "FieldPose3d" },
      ],
    };
  }

  let activePreset = $state<PresetId>("apriltag-120");
  let graph = $state(presetGraph("apriltag-120"));
  let selectedId = $state("quads");
  let draggingId = $state<string | null>(null);
  let dragOffset = { x: 0, y: 0 };
  let stageEl = $state<HTMLDivElement | null>(null);
  let statusNote = $state("");

  const hasDaedalus = $derived(
    hardware.some((d) => d.name.toLowerCase().includes("daedalus") || d.name.toLowerCase().includes("eidos") || d.contracts.some((c) => c.includes("pipeline") || c.includes("vision"))),
  );

  const selectedNode = $derived(graph.nodes.find((n) => n.id === selectedId) ?? graph.nodes[0]);
  const totalMs = $derived(graph.nodes.reduce((sum, n) => sum + (n.enabled ? n.avgMs : 0), 0));
  const budgetMs = 8.33;

  function choosePreset(id: PresetId) {
    activePreset = id;
    graph = presetGraph(id);
    selectedId = graph.nodes[1]?.id ?? graph.nodes[0]?.id ?? "";
    statusNote = "";
  }

  function startDrag(e: PointerEvent, node: NodeDef) {
    e.stopPropagation();
    selectedId = node.id;
    draggingId = node.id;
    if (!stageEl) return;
    const rect = stageEl.getBoundingClientRect();
    dragOffset = { x: e.clientX - rect.left - node.x, y: e.clientY - rect.top - node.y };
  }

  function onMove(e: PointerEvent) {
    if (!draggingId || !stageEl) return;
    const rect = stageEl.getBoundingClientRect();
    const nx = Math.max(8, Math.min(rect.width - NODE_W - 8, e.clientX - rect.left - dragOffset.x));
    const ny = Math.max(8, Math.min(rect.height - NODE_H - 8, e.clientY - rect.top - dragOffset.y));
    const n = graph.nodes.find((item) => item.id === draggingId);
    if (n) {
      n.x = Math.round(nx);
      n.y = Math.round(ny);
    }
  }

  function onUp() {
    draggingId = null;
  }

  function edgeGeom(edge: EdgeDef) {
    const a = graph.nodes.find((n) => n.id === edge.from);
    const b = graph.nodes.find((n) => n.id === edge.to);
    if (!a || !b) return { d: "", mx: 0, my: 0, active: false };
    const x1 = a.x + NODE_W;
    const y1 = a.y + NODE_H / 2;
    const x2 = b.x;
    const y2 = b.y + NODE_H / 2;
    const dx = Math.max(42, Math.abs(x2 - x1) * 0.45);
    return {
      d: `M ${x1} ${y1} C ${x1 + dx} ${y1}, ${x2 - dx} ${y2}, ${x2} ${y2}`,
      mx: (x1 + x2) / 2,
      my: (y1 + y2) / 2 - 7,
      active: a.enabled && b.enabled,
    };
  }

  const crateTone = (c: Crate) => (c === "Styx" ? "info" : c === "Eidos" ? "acc" : c === "Orion" ? "warn" : "ok");
</script>

<div class="pipe-wrap" data-workspace="pipelines">
  <div class="pipe-bar">
    <div class="seg">
      <button type="button" class:on={activePreset === "apriltag-120"} onclick={() => choosePreset("apriltag-120")}>AprilTag 120fps</button>
      <button type="button" class:on={activePreset === "multitag-map"} onclick={() => choosePreset("multitag-map")}>Multi-Tag + Fusion</button>
      <button type="button" class:on={activePreset === "stereo-depth"} onclick={() => choosePreset("stereo-depth")}>Stereo Depth</button>
    </div>
    <span class="chip {hasDaedalus ? 'ok' : 'neu'}">
      {hasDaedalus ? "Live Daedalus graph" : "Graph studio preview"}
    </span>
    <span class="sp"></span>
    <span class="chip mono {totalMs > budgetMs ? 'err' : 'ok'}">
      {totalMs.toFixed(2)} ms / {budgetMs.toFixed(2)} ms ({Math.round(1000 / Math.max(1, totalMs))} FPS cap)
    </span>
    <button
      type="button"
      class="btn sm pri"
      disabled={!online}
      onclick={() => (statusNote = `Pipeline graph "${activePreset}" staged for ${boardName} (${totalMs.toFixed(2)} ms/frame).`)}
    >
      <Icon name="bolt" />Deploy to board
    </button>
  </div>

  {#if statusNote}
    <div class="note ok" style="margin:0 12px">{statusNote}</div>
  {/if}

  <div class="pipe-grid">
    <!-- Interactive DAG Stage -->
    <section class="panel fill" style="min-height:0">
      <div class="ph">
        <h2>Daedalus · Eidos Graph</h2>
        <span class="kicker">Drag nodes · Click to tune</span>
      </div>
      <div
        class="graph-stage"
        role="application"
        aria-label="Daedalus pipeline graph canvas"
        bind:this={stageEl}
        onpointermove={onMove}
        onpointerup={onUp}
        onpointerleave={onUp}
      >
        <svg class="graph-edges" aria-hidden="true">
          {#each graph.edges as edge (`${edge.from}-${edge.to}`)}
            {@const g = edgeGeom(edge)}
            <path d={g.d} class="edge-line" class:off={!g.active} />
            <text x={g.mx} y={g.my} class="edge-lbl">{edge.label}</text>
          {/each}
        </svg>

        {#each graph.nodes as node (node.id)}
          <div
            class="gnode"
            class:sel={selectedNode?.id === node.id}
            class:off={!node.enabled}
            style="left:{node.x}px;top:{node.y}px;width:{NODE_W}px;height:{NODE_H}px"
            role="button"
            tabindex="0"
            onpointerdown={(e) => startDrag(e, node)}
            onkeydown={(e) => { if (e.key === "Enter" || e.key === " ") selectedId = node.id; }}
          >
            <div class="gn-head">
              <span class="chip {crateTone(node.crate)}">{node.crate}</span>
              <span class="sp"></span>
              <span class="mono faint">{node.avgMs.toFixed(2)} ms</span>
            </div>
            <div class="gn-title ell">{node.title}</div>
          </div>
        {/each}
      </div>

      <!-- Stage Timing Budget Strip -->
      <div class="budget-bar">
        {#each graph.nodes.filter((n) => n.enabled) as node (node.id)}
          <div
            class="budget-seg tone-{crateTone(node.crate)}"
            style="flex:{Math.max(0.2, node.avgMs)}"
            title="{node.title}: {node.avgMs.toFixed(2)} ms"
          >
            <span class="ell">{node.title} · {node.avgMs.toFixed(1)}ms</span>
          </div>
        {/each}
      </div>
    </section>

    <!-- Node Parameter Inspector -->
    <section class="panel fill" style="min-height:0">
      <div class="ph">
        <h2>{selectedNode ? selectedNode.title : "Inspector"}</h2>
        {#if selectedNode}
          <span class="chip {crateTone(selectedNode.crate)}">{selectedNode.crate}</span>
          <span class="sp"></span>
          <button
            type="button"
            class="btn sm {selectedNode.enabled ? 'quiet' : 'pri'}"
            onclick={() => (selectedNode.enabled = !selectedNode.enabled)}
          >
            {selectedNode.enabled ? "Disable" : "Enable"}
          </button>
        {/if}
      </div>
      <div class="pb fill" style="gap:10px;overflow-y:auto">
        {#if selectedNode}
          {#each selectedNode.params as p (p.key)}
            <div class="param-row">
              <div class="param-head">
                <span>{p.label}</span>
                <b class="mono">{typeof p.value === "boolean" ? (p.value ? "ON" : "OFF") : `${p.value}${p.unit ? ` ${p.unit}` : ""}`}</b>
              </div>
              {#if p.kind === "range"}
                <input
                  type="range"
                  min={p.min ?? 0}
                  max={p.max ?? 100}
                  step={p.step ?? 1}
                  value={Number(p.value)}
                  oninput={(e) => (p.value = Number(e.currentTarget.value))}
                />
              {:else if p.kind === "toggle"}
                <button
                  type="button"
                  class="btn sm {p.value ? 'pri' : ''}"
                  onclick={() => (p.value = !p.value)}
                >
                  {p.value ? "Enabled" : "Disabled"}
                </button>
              {:else if p.kind === "select" && p.options}
                <select
                  class="sel"
                  value={String(p.value)}
                  onchange={(e) => (p.value = e.currentTarget.value)}
                >
                  {#each p.options as opt (opt)}<option value={opt}>{opt}</option>{/each}
                </select>
              {/if}
            </div>
          {/each}
        {/if}
      </div>
    </section>
  </div>
</div>

<style>
  .pipe-wrap {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 0 2px;
  }
  .pipe-bar {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
    flex: none;
  }
  .pipe-grid {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(0, 1.85fr) minmax(240px, 0.85fr);
    gap: 10px;
  }
  @media (max-width: 900px) {
    .pipe-grid {
      grid-template-columns: 1fr;
    }
  }
  .graph-stage {
    position: relative;
    flex: 1;
    min-height: 260px;
    overflow: auto;
    background: var(--inset);
    background-image: radial-gradient(var(--glass-border-strong) 1px, transparent 1px);
    background-size: 20px 20px;
    user-select: none;
  }
  .graph-edges {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    pointer-events: none;
  }
  .edge-line {
    fill: none;
    stroke: var(--accent);
    stroke-width: 2;
    opacity: 0.78;
  }
  .edge-line.off {
    stroke: var(--fg-faint);
    stroke-dasharray: 4 4;
    opacity: 0.4;
  }
  .edge-lbl {
    fill: var(--fg-faint);
    font-size: 9.5px;
    font-family: var(--mono);
    text-anchor: middle;
  }
  .gnode {
    position: absolute;
    border-radius: 6px;
    background: var(--glass-strong);
    border: 1px solid var(--glass-border-strong);
    padding: 8px 9px;
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    cursor: grab;
    box-shadow: var(--shadow-lift);
  }
  .gnode.sel {
    border-color: var(--accent);
    background: var(--accent-tint);
  }
  .gnode.off {
    opacity: 0.5;
  }
  .gn-head {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 10px;
  }
  .gn-title {
    font-weight: 600;
    font-size: 12px;
  }
  .budget-bar {
    display: flex;
    gap: 2px;
    padding: 6px 10px;
    border-top: 1px solid var(--hairline);
    background: var(--glass);
    flex: none;
  }
  .budget-seg {
    height: 22px;
    border-radius: 3px;
    padding: 0 7px;
    display: flex;
    align-items: center;
    font-size: 10px;
    font-family: var(--mono);
    min-width: 0;
    overflow: hidden;
  }
  .tone-info { background: var(--info-bg); color: var(--info-fg); }
  .tone-acc { background: var(--accent-tint); color: var(--accent-text); }
  .tone-ok { background: var(--ok-bg); color: var(--ok-fg); }
  .tone-warn { background: var(--warn-bg); color: var(--warn-fg); }
  .param-row {
    display: flex;
    flex-direction: column;
    gap: 5px;
    padding-bottom: 8px;
    border-bottom: 1px solid var(--hairline);
  }
  .param-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 11px;
  }
</style>
