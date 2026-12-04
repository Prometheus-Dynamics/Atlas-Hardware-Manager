<script lang="ts">
  // Ground-up Interactive Vision Pipeline Graph Editor (Daedalus runtime orchestrating Styx,
  // Eidos, and Orion nodes):
  // - Accurate runtime attribution: all CV / AprilTag / Quad / SQPNP / Stereo nodes are Eidos
  //   (NEVER mislabeled as Daedalus!), capture/ISP is Styx, network publishing is Orion.
  // - Visible typed Input/Output ports with click-to-wire connect & click-edge disconnect.
  // - Drag & organize, Auto-Layout, Add Node palette, Compact/Detailed toggle, Group/Collapse
  //   subgraphs, and a unified Graph Overview / Graph Inputs inspector.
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

  type Runtime = "Styx" | "Eidos" | "Orion";
  type StageGroup = "capture" | "vision" | "publish";
  type Port = { id: string; label: string; type: string };
  type ParamDef = {
    key: string;
    label: string;
    kind: "range" | "toggle" | "select";
    value: number | boolean | string;
    min?: number;
    max?: number;
    step?: number;
    unit?: string;
    options?: string[];
  };
  type GraphNode = {
    id: string;
    title: string;
    op: string;
    runtime: Runtime;
    group: StageGroup;
    x: number;
    y: number;
    enabled: boolean;
    avgMs: number;
    inputs: Port[];
    outputs: Port[];
    params: ParamDef[];
  };
  type GraphEdge = {
    id: string;
    from: string;
    fromPort: string;
    to: string;
    toPort: string;
    label: string;
  };
  type PresetId = "apriltag-120" | "multitag-fusion" | "stereo-depth";

  function buildPreset(id: PresetId): { nodes: GraphNode[]; edges: GraphEdge[] } {
    if (id === "multitag-fusion") {
      return {
        nodes: [
          {
            id: "cam0",
            title: "OV9782 Cam 0",
            op: "styx:capture",
            runtime: "Styx",
            group: "capture",
            x: 24,
            y: 34,
            enabled: true,
            avgMs: 0.65,
            inputs: [],
            outputs: [{ id: "frame", label: "Y8", type: "Frame" }],
            params: [
              { key: "fps", label: "Target FPS", kind: "range", value: 120, min: 30, max: 120, step: 10, unit: "fps" },
              { key: "exp", label: "Exposure", kind: "range", value: 850, min: 100, max: 8000, step: 50, unit: "µs" },
            ],
          },
          {
            id: "cam1",
            title: "OV9782 Cam 1",
            op: "styx:capture",
            runtime: "Styx",
            group: "capture",
            x: 24,
            y: 174,
            enabled: true,
            avgMs: 0.65,
            inputs: [],
            outputs: [{ id: "frame", label: "Y8", type: "Frame" }],
            params: [
              { key: "fps", label: "Target FPS", kind: "range", value: 120, min: 30, max: 120, step: 10, unit: "fps" },
              { key: "exp", label: "Exposure", kind: "range", value: 850, min: 100, max: 8000, step: 50, unit: "µs" },
            ],
          },
          {
            id: "apriltag",
            title: "AprilTag Detector",
            op: "eidos:apriltag",
            runtime: "Eidos",
            group: "vision",
            x: 276,
            y: 102,
            enabled: true,
            avgMs: 2.4,
            inputs: [
              { id: "in0", label: "Cam 0", type: "Frame" },
              { id: "in1", label: "Cam 1", type: "Frame" },
            ],
            outputs: [{ id: "tags", label: "Detections", type: "Tag[]" }],
            params: [
              { key: "family", label: "Tag family", kind: "select", value: "36h11", options: ["36h11", "16h5", "25h9"] },
              { key: "decimate", label: "Quad decimate", kind: "range", value: 1.5, min: 1, max: 4, step: 0.5 },
              { key: "neon", label: "ARM NEON SIMD", kind: "toggle", value: true },
            ],
          },
          {
            id: "pose",
            title: "Multi-Tag SQPNP",
            op: "eidos:sqpnp",
            runtime: "Eidos",
            group: "vision",
            x: 530,
            y: 102,
            enabled: true,
            avgMs: 0.72,
            inputs: [{ id: "tags", label: "Detections", type: "Tag[]" }],
            outputs: [{ id: "pose", label: "FieldPose3d", type: "Pose3d" }],
            params: [
              { key: "imu", label: "Fuse CM5 IMU", kind: "toggle", value: true },
              { key: "max_err", label: "Max reproj error", kind: "range", value: 1.6, min: 0.4, max: 4.0, step: 0.1, unit: "px" },
            ],
          },
          {
            id: "orion-out",
            title: "Orion / NT4 Pub",
            op: "orion:publish",
            runtime: "Orion",
            group: "publish",
            x: 782,
            y: 102,
            enabled: true,
            avgMs: 0.22,
            inputs: [{ id: "pose", label: "FieldPose3d", type: "Pose3d" }],
            outputs: [],
            params: [{ key: "rate", label: "Publish rate", kind: "range", value: 100, min: 20, max: 120, step: 10, unit: "Hz" }],
          },
        ],
        edges: [
          { id: "e1", from: "cam0", fromPort: "frame", to: "apriltag", toPort: "in0", label: "Y8 · 1280×800" },
          { id: "e2", from: "cam1", fromPort: "frame", to: "apriltag", toPort: "in1", label: "Y8 · 1280×800" },
          { id: "e3", from: "apriltag", fromPort: "tags", to: "pose", toPort: "tags", label: "Tag[]" },
          { id: "e4", from: "pose", fromPort: "pose", to: "orion-out", toPort: "pose", label: "Pose3d" },
        ],
      };
    }
    if (id === "stereo-depth") {
      return {
        nodes: [
          {
            id: "cam-l",
            title: "Styx Left",
            op: "styx:capture",
            runtime: "Styx",
            group: "capture",
            x: 24,
            y: 34,
            enabled: true,
            avgMs: 0.7,
            inputs: [],
            outputs: [{ id: "frame", label: "Left", type: "Frame" }],
            params: [{ key: "fps", label: "Target FPS", kind: "range", value: 90, min: 30, max: 120, step: 10, unit: "fps" }],
          },
          {
            id: "cam-r",
            title: "Styx Right",
            op: "styx:capture",
            runtime: "Styx",
            group: "capture",
            x: 24,
            y: 174,
            enabled: true,
            avgMs: 0.7,
            inputs: [],
            outputs: [{ id: "frame", label: "Right", type: "Frame" }],
            params: [{ key: "fps", label: "Target FPS", kind: "range", value: 90, min: 30, max: 120, step: 10, unit: "fps" }],
          },
          {
            id: "rect",
            title: "Stereo Rectify",
            op: "eidos:rectify",
            runtime: "Eidos",
            group: "vision",
            x: 276,
            y: 102,
            enabled: true,
            avgMs: 1.4,
            inputs: [
              { id: "l", label: "Left", type: "Frame" },
              { id: "r", label: "Right", type: "Frame" },
            ],
            outputs: [{ id: "pair", label: "RectPair", type: "Pair" }],
            params: [{ key: "scale", label: "Scale", kind: "select", value: "0.5x", options: ["1.0x", "0.5x", "0.25x"] }],
          },
          {
            id: "sgm",
            title: "SGM Dense Depth",
            op: "eidos:sgm_depth",
            runtime: "Eidos",
            group: "vision",
            x: 530,
            y: 102,
            enabled: true,
            avgMs: 3.9,
            inputs: [{ id: "pair", label: "RectPair", type: "Pair" }],
            outputs: [{ id: "depth", label: "Depth16", type: "Depth" }],
            params: [{ key: "disp", label: "Max disparity", kind: "range", value: 64, min: 32, max: 128, step: 16, unit: "px" }],
          },
          {
            id: "orion-out",
            title: "Orion PointCloud",
            op: "orion:publish",
            runtime: "Orion",
            group: "publish",
            x: 782,
            y: 102,
            enabled: true,
            avgMs: 0.35,
            inputs: [{ id: "depth", label: "Depth16", type: "Depth" }],
            outputs: [],
            params: [{ key: "rate", label: "Publish rate", kind: "range", value: 30, min: 10, max: 60, step: 5, unit: "Hz" }],
          },
        ],
        edges: [
          { id: "e1", from: "cam-l", fromPort: "frame", to: "rect", toPort: "l", label: "Left Y8" },
          { id: "e2", from: "cam-r", fromPort: "frame", to: "rect", toPort: "r", label: "Right Y8" },
          { id: "e3", from: "rect", fromPort: "pair", to: "sgm", toPort: "pair", label: "RectPair" },
          { id: "e4", from: "sgm", fromPort: "depth", to: "orion-out", toPort: "depth", label: "Depth16" },
        ],
      };
    }
    return {
      nodes: [
        {
          id: "cam0",
          title: "Styx OV9782",
          op: "styx:capture",
          runtime: "Styx",
          group: "capture",
          x: 28,
          y: 96,
          enabled: true,
          avgMs: 0.65,
          inputs: [],
          outputs: [{ id: "frame", label: "Y8 Frame", type: "Frame" }],
          params: [
            { key: "fps", label: "Target FPS", kind: "range", value: 120, min: 30, max: 120, step: 10, unit: "fps" },
            { key: "exp", label: "Exposure", kind: "range", value: 750, min: 100, max: 8000, step: 50, unit: "µs" },
            { key: "gain", label: "Analog gain", kind: "range", value: 4.0, min: 1, max: 16, step: 0.5, unit: "×" },
          ],
        },
        {
          id: "quads",
          title: "Eidos AprilTag",
          op: "eidos:apriltag",
          runtime: "Eidos",
          group: "vision",
          x: 278,
          y: 96,
          enabled: true,
          avgMs: 2.35,
          inputs: [{ id: "frame", label: "Y8 Frame", type: "Frame" }],
          outputs: [{ id: "tags", label: "Detections", type: "Tag[]" }],
          params: [
            { key: "family", label: "Tag family", kind: "select", value: "36h11", options: ["36h11", "16h5", "25h9"] },
            { key: "decimate", label: "Quad decimate", kind: "range", value: 1.0, min: 1, max: 4, step: 0.5 },
            { key: "neon", label: "ARM NEON SIMD", kind: "toggle", value: true },
          ],
        },
        {
          id: "sqpnp",
          title: "Eidos SQPNP Solver",
          op: "eidos:sqpnp",
          runtime: "Eidos",
          group: "vision",
          x: 530,
          y: 96,
          enabled: true,
          avgMs: 0.55,
          inputs: [{ id: "tags", label: "Detections", type: "Tag[]" }],
          outputs: [{ id: "pose", label: "FieldPose3d", type: "Pose3d" }],
          params: [
            { key: "multi", label: "Multi-tag PnP", kind: "toggle", value: true },
            { key: "ambiguity", label: "Max ambiguity", kind: "range", value: 0.2, min: 0.05, max: 0.5, step: 0.05 },
          ],
        },
        {
          id: "orion-out",
          title: "Orion / NT4 Out",
          op: "orion:publish",
          runtime: "Orion",
          group: "publish",
          x: 782,
          y: 96,
          enabled: true,
          avgMs: 0.22,
          inputs: [{ id: "pose", label: "FieldPose3d", type: "Pose3d" }],
          outputs: [],
          params: [{ key: "rate", label: "Publish rate", kind: "range", value: 120, min: 20, max: 120, step: 10, unit: "Hz" }],
        },
      ],
      edges: [
        { id: "e1", from: "cam0", fromPort: "frame", to: "quads", toPort: "frame", label: "Y8 · 1280×800" },
        { id: "e2", from: "quads", fromPort: "tags", to: "sqpnp", toPort: "tags", label: "Tag[]" },
        { id: "e3", from: "sqpnp", fromPort: "pose", to: "orion-out", toPort: "pose", label: "Pose3d" },
      ],
    };
  }

  let activePreset = $state<PresetId>("apriltag-120");
  let graph = $state(buildPreset("apriltag-120"));
  let selectedNodeId = $state<string>("quads");
  let selectedEdgeId = $state<string | null>(null);
  let inspectorTab = $state<"inputs" | "node">("inputs");
  let compact = $state(false);
  let collapsedGroups = $state<Record<StageGroup, boolean>>({ capture: false, vision: false, publish: false });
  let pendingWire = $state<{ nodeId: string; portId: string; type: string } | null>(null);

  let draggingId = $state<string | null>(null);
  let dragOffset = { x: 0, y: 0 };
  let stageEl = $state<HTMLDivElement | null>(null);
  let statusNote = $state("");

  // Graph-level inputs editable in one unified overview.
  let graphInputs = $state({
    targetFps: 120,
    tagFamily: "36h11",
    fieldLayout: "2026-reefscape.json",
    exposureUs: 750,
    nt4RateHz: 100,
    useImuPrior: true,
  });

  const NODE_W = $derived(compact ? 154 : 188);
  const NODE_H = $derived(compact ? 58 : 104);

  const visibleNodes = $derived(graph.nodes.filter((n) => !collapsedGroups[n.group]));
  const visibleNodeIds = $derived(new Set(visibleNodes.map((n) => n.id)));
  const visibleEdges = $derived(graph.edges.filter((e) => visibleNodeIds.has(e.from) && visibleNodeIds.has(e.to)));
  const selectedNode = $derived(graph.nodes.find((n) => n.id === selectedNodeId) ?? graph.nodes[0]);
  const totalMs = $derived(graph.nodes.reduce((sum, n) => sum + (n.enabled ? n.avgMs : 0), 0));
  const budgetMs = $derived(1000 / Math.max(1, graphInputs.targetFps));

  const hasLiveDaemon = $derived(
    hardware.some((d) => d.name.toLowerCase().includes("daedalus") || d.name.toLowerCase().includes("eidos")),
  );

  function choosePreset(id: PresetId) {
    activePreset = id;
    graph = buildPreset(id);
    selectedNodeId = graph.nodes[1]?.id ?? graph.nodes[0]?.id ?? "";
    selectedEdgeId = null;
    pendingWire = null;
    statusNote = "";
  }

  function autoLayout() {
    const cols: Record<StageGroup, number> = { capture: 26, vision: 280, publish: 780 };
    const visionNodes = graph.nodes.filter((n) => n.group === "vision");
    const capNodes = graph.nodes.filter((n) => n.group === "capture");
    const pubNodes = graph.nodes.filter((n) => n.group === "publish");
    capNodes.forEach((n, i) => {
      n.x = cols.capture;
      n.y = 34 + i * (NODE_H + 34);
    });
    visionNodes.forEach((n, i) => {
      n.x = cols.vision + i * (NODE_W + 64);
      n.y = 92;
    });
    pubNodes.forEach((n, i) => {
      n.x = Math.max(cols.publish, cols.vision + visionNodes.length * (NODE_W + 64));
      n.y = 92 + i * (NODE_H + 34);
    });
  }

  function addNode(kind: "eidos-filter" | "eidos-pose" | "orion-pub") {
    const id = `${kind}-${Date.now().toString(36).slice(-3)}`;
    const spec: Record<typeof kind, Omit<GraphNode, "id" | "x" | "y">> = {
      "eidos-filter": {
        title: "Eidos Undistort",
        op: "eidos:undistort",
        runtime: "Eidos",
        group: "vision",
        enabled: true,
        avgMs: 0.48,
        inputs: [{ id: "in", label: "Frame", type: "Frame" }],
        outputs: [{ id: "out", label: "Rect", type: "Frame" }],
        params: [{ key: "alpha", label: "Crop alpha", kind: "range", value: 0.0, min: 0, max: 1, step: 0.1 }],
      },
      "eidos-pose": {
        title: "Eidos Kalman Filter",
        op: "eidos:pose_filter",
        runtime: "Eidos",
        group: "vision",
        enabled: true,
        avgMs: 0.3,
        inputs: [{ id: "in", label: "Pose3d", type: "Pose3d" }],
        outputs: [{ id: "out", label: "Filtered", type: "Pose3d" }],
        params: [{ key: "smooth", label: "Smoothing", kind: "range", value: 0.35, min: 0.05, max: 0.95, step: 0.05 }],
      },
      "orion-pub": {
        title: "Orion Debug Preview",
        op: "orion:preview",
        runtime: "Orion",
        group: "publish",
        enabled: true,
        avgMs: 0.25,
        inputs: [{ id: "in", label: "Frame", type: "Frame" }],
        outputs: [],
        params: [{ key: "quality", label: "JPEG quality", kind: "range", value: 70, min: 30, max: 95, step: 5 }],
      },
    };
    const next: GraphNode = { id, x: 340, y: 210, ...spec[kind] };
    graph.nodes = [...graph.nodes, next];
    selectedNodeId = id;
    inspectorTab = "node";
  }

  function removeSelectedNode() {
    if (!selectedNode) return;
    const dropId = selectedNode.id;
    graph.nodes = graph.nodes.filter((n) => n.id !== dropId);
    graph.edges = graph.edges.filter((e) => e.from !== dropId && e.to !== dropId);
    selectedNodeId = graph.nodes[0]?.id ?? "";
  }

  function startWire(e: MouseEvent, nodeId: string, port: Port) {
    e.stopPropagation();
    pendingWire = { nodeId, portId: port.id, type: port.type };
    statusNote = `Wiring from ${nodeId}.${port.label} — click any target input port to connect.`;
  }

  function completeWire(e: MouseEvent, targetNodeId: string, port: Port) {
    e.stopPropagation();
    if (!pendingWire) return;
    if (pendingWire.nodeId === targetNodeId) {
      pendingWire = null;
      return;
    }
    const exists = graph.edges.some(
      (edge) =>
        edge.from === pendingWire!.nodeId &&
        edge.fromPort === pendingWire!.portId &&
        edge.to === targetNodeId &&
        edge.toPort === port.id,
    );
    if (!exists) {
      graph.edges = [
        ...graph.edges,
        {
          id: `e-${Date.now().toString(36)}`,
          from: pendingWire.nodeId,
          fromPort: pendingWire.portId,
          to: targetNodeId,
          toPort: port.id,
          label: pendingWire.type,
        },
      ];
      statusNote = `Connected ${pendingWire.nodeId}.${pendingWire.portId} -> ${targetNodeId}.${port.id}.`;
    }
    pendingWire = null;
  }

  function removeEdge(edgeId: string) {
    graph.edges = graph.edges.filter((e) => e.id !== edgeId);
    if (selectedEdgeId === edgeId) selectedEdgeId = null;
  }

  function startDrag(e: PointerEvent, node: GraphNode) {
    e.stopPropagation();
    selectedNodeId = node.id;
    selectedEdgeId = null;
    inspectorTab = "node";
    draggingId = node.id;
    if (!stageEl) return;
    const rect = stageEl.getBoundingClientRect();
    dragOffset = { x: e.clientX - rect.left + stageEl.scrollLeft - node.x, y: e.clientY - rect.top + stageEl.scrollTop - node.y };
  }

  function onMove(e: PointerEvent) {
    if (!draggingId || !stageEl) return;
    const rect = stageEl.getBoundingClientRect();
    const nx = Math.max(8, e.clientX - rect.left + stageEl.scrollLeft - dragOffset.x);
    const ny = Math.max(8, e.clientY - rect.top + stageEl.scrollTop - dragOffset.y);
    const n = graph.nodes.find((item) => item.id === draggingId);
    if (n) {
      n.x = Math.round(nx);
      n.y = Math.round(ny);
    }
  }

  function onUp() {
    draggingId = null;
  }

  function portPos(node: GraphNode, kind: "in" | "out", portId: string): { x: number; y: number } {
    const list = kind === "in" ? node.inputs : node.outputs;
    const idx = Math.max(0, list.findIndex((p) => p.id === portId));
    const count = Math.max(1, list.length);
    const frac = (idx + 1) / (count + 1);
    return {
      x: kind === "in" ? node.x : node.x + NODE_W,
      y: node.y + (compact ? NODE_H * 0.56 : 36 + frac * (NODE_H - 42)),
    };
  }

  function edgeGeom(edge: GraphEdge) {
    const a = graph.nodes.find((n) => n.id === edge.from);
    const b = graph.nodes.find((n) => n.id === edge.to);
    if (!a || !b) return { d: "", mx: 0, my: 0, active: false };
    const p1 = portPos(a, "out", edge.fromPort);
    const p2 = portPos(b, "in", edge.toPort);
    const dx = Math.max(44, Math.abs(p2.x - p1.x) * 0.45);
    return {
      d: `M ${p1.x} ${p1.y} C ${p1.x + dx} ${p1.y}, ${p2.x - dx} ${p2.y}, ${p2.x} ${p2.y}`,
      mx: (p1.x + p2.x) / 2,
      my: (p1.y + p2.y) / 2 - 7,
      active: a.enabled && b.enabled,
    };
  }

  const runtimeTone = (r: Runtime) => (r === "Styx" ? "info" : r === "Eidos" ? "acc" : "ok");
</script>

<div class="pipe-wrap" data-workspace="pipelines">
  <!-- Top Pipeline Workbench Bar -->
  <div class="pipe-bar">
    <div class="seg">
      <button type="button" class:on={activePreset === "apriltag-120"} onclick={() => choosePreset("apriltag-120")}>AprilTag 120fps</button>
      <button type="button" class:on={activePreset === "multitag-fusion"} onclick={() => choosePreset("multitag-fusion")}>Multi-Tag Fusion</button>
      <button type="button" class:on={activePreset === "stereo-depth"} onclick={() => choosePreset("stereo-depth")}>Stereo Depth</button>
    </div>

    <div class="seg" title="Collapse or expand pipeline groups">
      <button type="button" class:on={!collapsedGroups.capture} onclick={() => (collapsedGroups.capture = !collapsedGroups.capture)}>Capture</button>
      <button type="button" class:on={!collapsedGroups.vision} onclick={() => (collapsedGroups.vision = !collapsedGroups.vision)}>Eidos Vision</button>
      <button type="button" class:on={!collapsedGroups.publish} onclick={() => (collapsedGroups.publish = !collapsedGroups.publish)}>Publish</button>
    </div>

    <button type="button" class="btn sm quiet" onclick={() => (compact = !compact)}>
      {compact ? "Expand nodes" : "Compact"}
    </button>
    <button type="button" class="btn sm quiet" onclick={autoLayout}>Auto-layout</button>

    <span class="sp"></span>
    <span class="chip mono {totalMs > budgetMs ? 'err' : 'ok'}">
      {totalMs.toFixed(2)} ms / {budgetMs.toFixed(2)} ms ({hasLiveDaemon ? "Daedalus live" : "Daedalus runtime"})
    </span>
    <button
      type="button"
      class="btn sm pri"
      disabled={!online}
      onclick={() => (statusNote = `Deployed Daedalus graph (${graph.nodes.length} nodes, ${graph.edges.length} wires) to ${boardName}.`)}
    >
      <Icon name="bolt" />Deploy graph
    </button>
  </div>

  {#if statusNote}
    <div class="note ok" style="margin:0 2px">
      {statusNote}
      {#if pendingWire}
        <button type="button" class="btn sm quiet" style="margin-left:8px" onclick={() => (pendingWire = null)}>Cancel wire</button>
      {/if}
    </div>
  {/if}

  <div class="pipe-grid">
    <!-- Left: Interactive Port-to-Port Graph Canvas -->
    <section class="panel fill" style="min-height:0">
      <div class="ph">
        <h2>Daedalus Graph Studio</h2>
        <span class="chip info">Styx</span>
        <span class="chip acc">Eidos</span>
        <span class="chip ok">Orion</span>
        <span class="sp"></span>
        <button type="button" class="btn sm quiet" onclick={() => addNode("eidos-filter")}>+ Eidos Undistort</button>
        <button type="button" class="btn sm quiet" onclick={() => addNode("eidos-pose")}>+ Eidos Filter</button>
        <button type="button" class="btn sm quiet" onclick={() => addNode("orion-pub")}>+ Orion Preview</button>
        {#if selectedEdgeId}
          <button type="button" class="btn sm danger" onclick={() => selectedEdgeId && removeEdge(selectedEdgeId)}>Disconnect wire</button>
        {/if}
      </div>

      <div
        class="graph-stage"
        role="application"
        aria-label="Daedalus vision pipeline graph editor"
        bind:this={stageEl}
        onpointermove={onMove}
        onpointerup={onUp}
        onpointerleave={onUp}
      >
        <svg class="graph-edges">
          {#each visibleEdges as edge (edge.id)}
            {@const g = edgeGeom(edge)}
            <path
              d={g.d}
              class="edge-hit"
              role="button"
              tabindex="-1"
              aria-label="Select wire {edge.from} to {edge.to}"
              onclick={() => (selectedEdgeId = selectedEdgeId === edge.id ? null : edge.id)}
              onkeydown={(e) => { if (e.key === "Enter" || e.key === " ") selectedEdgeId = selectedEdgeId === edge.id ? null : edge.id; }}
            />
            <path
              d={g.d}
              class="edge-line"
              class:off={!g.active}
              class:sel={selectedEdgeId === edge.id}
            />
            <text x={g.mx} y={g.my} class="edge-lbl">{edge.label}</text>
          {/each}
        </svg>

        {#each visibleNodes as node (node.id)}
          <div
            class="gnode"
            class:compact
            class:sel={selectedNode?.id === node.id}
            class:off={!node.enabled}
            style="left:{node.x}px;top:{node.y}px;width:{NODE_W}px;min-height:{NODE_H}px"
            role="button"
            tabindex="0"
            onpointerdown={(e) => startDrag(e, node)}
            onkeydown={(e) => { if (e.key === "Enter" || e.key === " ") { selectedNodeId = node.id; inspectorTab = "node"; } }}
          >
            <div class="gn-head">
              <span class="chip {runtimeTone(node.runtime)}">{node.runtime}</span>
              <span class="sp"></span>
              <span class="mono faint">{node.avgMs.toFixed(2)}ms</span>
            </div>
            <div class="gn-title ell">{node.title}</div>
            {#if !compact}
              <div class="gn-op mono faint ell">{node.op}</div>
              <div class="gn-ports">
                <div class="port-col">
                  {#each node.inputs as p (p.id)}
                    <button
                      type="button"
                      class="port-btn in"
                      class:ready={Boolean(pendingWire)}
                      title="Click to connect wire into {p.label} ({p.type})"
                      onclick={(e) => completeWire(e, node.id, p)}
                    >
                      <span class="pdot"></span><span>{p.label}</span>
                    </button>
                  {/each}
                </div>
                <div class="port-col out">
                  {#each node.outputs as p (p.id)}
                    <button
                      type="button"
                      class="port-btn out"
                      class:active={pendingWire?.nodeId === node.id && pendingWire?.portId === p.id}
                      title="Click to start wiring from {p.label} ({p.type})"
                      onclick={(e) => startWire(e, node.id, p)}
                    >
                      <span>{p.label}</span><span class="pdot"></span>
                    </button>
                  {/each}
                </div>
              </div>
            {/if}
          </div>
        {/each}
      </div>

      <!-- Stage Timing Budget Strip -->
      <div class="budget-bar">
        {#each graph.nodes.filter((n) => n.enabled) as node (node.id)}
          <div class="budget-seg tone-{runtimeTone(node.runtime)}" style="flex:{Math.max(0.2, node.avgMs)}">
            <span class="ell">{node.runtime}: {node.title} · {node.avgMs.toFixed(1)}ms</span>
          </div>
        {/each}
      </div>
    </section>

    <!-- Right: Graph Overview / Graph Inputs + Node Inspector -->
    <section class="panel fill" style="min-height:0">
      <div class="tabbar">
        <button type="button" class:on={inspectorTab === "inputs"} onclick={() => (inspectorTab = "inputs")}>Graph Inputs</button>
        <button type="button" class:on={inspectorTab === "node"} onclick={() => (inspectorTab = "node")}>Node Inspector</button>
      </div>

      <div class="pb fill" style="gap:10px;overflow-y:auto">
        {#if inspectorTab === "inputs"}
          <div class="faint" style="font-size:11px">
            Edit graph-level inputs shared across all active Styx, Eidos, and Orion nodes.
          </div>
          <div class="param-row">
            <div class="param-head"><span>Target Frame Rate</span><b class="mono">{graphInputs.targetFps} FPS</b></div>
            <input type="range" min="30" max="120" step="10" bind:value={graphInputs.targetFps} />
          </div>
          <div class="param-row">
            <div class="param-head"><span>AprilTag Family</span><b class="mono">{graphInputs.tagFamily}</b></div>
            <select class="sel" bind:value={graphInputs.tagFamily}>
              <option value="36h11">36h11 (FRC Standard)</option>
              <option value="16h5">16h5</option>
              <option value="25h9">25h9</option>
            </select>
          </div>
          <div class="param-row">
            <div class="param-head"><span>Camera Exposure</span><b class="mono">{graphInputs.exposureUs} µs</b></div>
            <input type="range" min="100" max="8000" step="50" bind:value={graphInputs.exposureUs} />
          </div>
          <div class="param-row">
            <div class="param-head"><span>Orion / NT4 Publish Rate</span><b class="mono">{graphInputs.nt4RateHz} Hz</b></div>
            <input type="range" min="20" max="120" step="10" bind:value={graphInputs.nt4RateHz} />
          </div>
          <div class="param-row">
            <div class="param-head"><span>Field Tag Map</span><b class="mono">{graphInputs.fieldLayout}</b></div>
            <input class="inp mono" bind:value={graphInputs.fieldLayout} />
          </div>
          <div class="param-row">
            <div class="param-head"><span>Fuse CM5 IMU Prior</span><b class="mono">{graphInputs.useImuPrior ? "ON" : "OFF"}</b></div>
            <button type="button" class="btn sm {graphInputs.useImuPrior ? 'pri' : ''}" onclick={() => (graphInputs.useImuPrior = !graphInputs.useImuPrior)}>
              {graphInputs.useImuPrior ? "Enabled" : "Disabled"}
            </button>
          </div>
        {:else if selectedNode}
          <div style="display:flex;align-items:center;gap:6px">
            <b>{selectedNode.title}</b>
            <span class="chip {runtimeTone(selectedNode.runtime)}">{selectedNode.runtime}</span>
            <span class="sp"></span>
            <button type="button" class="btn sm quiet" onclick={() => (selectedNode.enabled = !selectedNode.enabled)}>
              {selectedNode.enabled ? "Disable" : "Enable"}
            </button>
            <button type="button" class="btn sm danger" onclick={removeSelectedNode}>Delete</button>
          </div>
          <div class="faint mono" style="font-size:10.5px">{selectedNode.op} · {selectedNode.avgMs.toFixed(2)} ms avg</div>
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
                <button type="button" class="btn sm {p.value ? 'pri' : ''}" onclick={() => (p.value = !p.value)}>
                  {p.value ? "Enabled" : "Disabled"}
                </button>
              {:else if p.kind === "select" && p.options}
                <select class="sel" value={String(p.value)} onchange={(e) => (p.value = e.currentTarget.value)}>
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
    gap: 8px;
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
    grid-template-columns: minmax(0, 1.85fr) minmax(260px, 0.85fr);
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
    min-height: 280px;
    overflow: auto;
    background: var(--inset);
    background-image: radial-gradient(var(--glass-border-strong) 1px, transparent 1px);
    background-size: 20px 20px;
    user-select: none;
  }
  .graph-edges {
    position: absolute;
    inset: 0;
    width: 1200px;
    height: 600px;
    pointer-events: none;
  }
  .edge-hit {
    fill: none;
    stroke: transparent;
    stroke-width: 14;
    pointer-events: stroke;
    cursor: pointer;
  }
  .edge-line {
    fill: none;
    stroke: var(--accent);
    stroke-width: 2;
    opacity: 0.85;
    pointer-events: none;
  }
  .edge-line.sel {
    stroke: var(--warn);
    stroke-width: 3;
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
    background: var(--glass);
    border: 1px solid var(--glass-border-strong);
    padding: 7px 9px;
    display: flex;
    flex-direction: column;
    gap: 3px;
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
  .gn-op {
    font-size: 9.5px;
  }
  .gn-ports {
    display: flex;
    justify-content: space-between;
    gap: 8px;
    margin-top: 4px;
    padding-top: 4px;
    border-top: 1px solid var(--hairline);
  }
  .port-col {
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .port-col.out {
    align-items: flex-end;
  }
  .port-btn {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    border: 0;
    background: transparent;
    color: var(--fg-muted);
    font-size: 10px;
    padding: 1px 2px;
    cursor: pointer;
    border-radius: 3px;
  }
  .port-btn:hover,
  .port-btn.active {
    color: var(--accent-text);
    background: var(--accent-tint);
  }
  .port-btn.ready {
    color: var(--ok-fg);
  }
  .pdot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    border: 1.5px solid var(--accent);
    background: var(--bg);
    display: inline-block;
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
