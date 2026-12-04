<script lang="ts">
  // Pipeline-First Vision Studio & Full 207-Node Eidos/Styx/Daedalus Graph Editor:
  // - Pipeline Library sidebar with custom icons, colors, names, and + New Pipeline creator
  // - Clean two-mode toggle: Simple (pipeline-first live view + StudioControls + Detections) | Advanced Graph
  // - Full 207-node searchable Eidos + Styx + Daedalus Node Library with clean names & source tags
  // - Distinct socket shapes (circle/diamond/square/hex) & colors per SocketType in Library AND Graph
  // - Whole-card node dragging, pixel-aligned selection outline, smart compatible-socket wiring highlight
  // - Live Minimap, Auto-Arrange, per-node ms timing pills, Pop-out Stream
  import { untrack } from "svelte";
  import Icon, { type IconName } from "../ui/Icon.svelte";
  import Notice from "../ui/Notice.svelte";
  import StudioControl from "../ui/StudioControl.svelte";
  import HelpTip from "../ui/HelpTip.svelte";
  import type { BoardCamera, BoardDevice } from "../board/types";
  import { openPopoutStream, startCameraStream } from "./cameraStream";
  import {
    EIDOS_CATALOG,
    SOCKET_META,
    type CatalogNode,
    type CatalogParam,
    type CatalogPort,
    type NodeSource,
    type SocketType,
  } from "./eidosCatalog";

  let {
    boardId,
    boardName = "Board",
    online = true,
    hardware = [],
    cameras = [],
  }: {
    boardId: string;
    boardName?: string;
    online?: boolean;
    hardware?: BoardDevice[];
    cameras?: BoardCamera[];
  } = $props();

  type GraphNode = {
    uid: string;
    catalogId: string;
    name: string;
    source: NodeSource;
    category: string;
    x: number;
    y: number;
    inputs: CatalogPort[];
    outputs: CatalogPort[];
    params: CatalogParam[];
    ms: number;
  };

  type GraphEdge = {
    id: string;
    fromNode: string;
    fromPort: number;
    toNode: string;
    toPort: number;
    type: SocketType;
  };

  type PipelineDef = {
    id: string;
    name: string;
    icon: IconName;
    color: string;
    cameraIds: string[];
    nodes: GraphNode[];
    edges: GraphEdge[];
  };

  const NODE_W = 192;
  const HEADER_H = 34;
  const PORT_STEP = 24;

  function makeNode(uid: string, catalogId: string, x: number, y: number, ms: number): GraphNode {
    const def = EIDOS_CATALOG.find((n) => n.id === catalogId) ?? EIDOS_CATALOG[0]!;
    return {
      uid,
      catalogId: def.id,
      name: def.name,
      source: def.source,
      category: def.category,
      x,
      y,
      inputs: def.inputs.map((p) => ({ ...p })),
      outputs: def.outputs.map((p) => ({ ...p })),
      params: def.params.map((p) => ({ ...p })),
      ms,
    };
  }

  function createPresetPipelines(): PipelineDef[] {
    return [
      {
        id: "apriltag-36h11",
        name: "AprilTag 36h11",
        icon: "target",
        color: "#10b981",
        cameraIds: ["cam0"],
        nodes: [
          makeNode("n1", "styx.camera_source", 28, 120, 1.1),
          makeNode("n2", "detectors.apriltag_tracked", 256, 86, 3.8),
          makeNode("n3", "aruco.multi_tag_pose", 488, 86, 1.4),
          makeNode("n4", "daedalus.frame_annotate", 488, 250, 0.9),
          makeNode("n5", "daedalus.orion_publish", 720, 86, 0.3),
          makeNode("n6", "styx.preview_sink", 720, 250, 0.6),
        ],
        edges: [
          { id: "e1", fromNode: "n1", fromPort: 1, toNode: "n2", toPort: 0, type: "Gray" },
          { id: "e2", fromNode: "n2", fromPort: 0, toNode: "n3", toPort: 0, type: "Detections" },
          { id: "e3", fromNode: "n1", fromPort: 0, toNode: "n4", toPort: 0, type: "Frame" },
          { id: "e4", fromNode: "n2", fromPort: 0, toNode: "n4", toPort: 1, type: "Detections" },
          { id: "e5", fromNode: "n2", fromPort: 0, toNode: "n5", toPort: 0, type: "Detections" },
          { id: "e6", fromNode: "n3", fromPort: 0, toNode: "n5", toPort: 1, type: "Pose" },
          { id: "e7", fromNode: "n4", fromPort: 0, toNode: "n6", toPort: 0, type: "Frame" },
        ],
      },
      {
        id: "game-piece-hsv",
        name: "Game Piece HSV",
        icon: "palette",
        color: "#f59e0b",
        cameraIds: ["cam0"],
        nodes: [
          makeNode("g1", "styx.camera_source", 48, 120, 1.0),
          makeNode("g2", "color.hsv_range", 320, 110, 1.6),
          makeNode("g3", "contour.find_contours", 596, 110, 1.8),
          makeNode("g4", "daedalus.orion_publish", 868, 110, 0.3),
        ],
        edges: [
          { id: "ge1", fromNode: "g1", fromPort: 0, toNode: "g2", toPort: 0, type: "Frame" },
          { id: "ge2", fromNode: "g2", fromPort: 0, toNode: "g3", toPort: 0, type: "Mask" },
          { id: "ge3", fromNode: "g3", fromPort: 0, toNode: "g4", toPort: 0, type: "Detections" },
        ],
      },
      {
        id: "dual-pose-fusion",
        name: "Multi-Cam Pose",
        icon: "cube",
        color: "#a855f7",
        cameraIds: ["cam0", "cam1"],
        nodes: [
          makeNode("m1", "styx.stereo_source", 48, 120, 1.5),
          makeNode("m2", "aruco.pose", 324, 70, 2.2),
          makeNode("m3", "aruco.pose", 324, 240, 2.2),
          makeNode("m4", "daedalus.pose_fuse", 604, 140, 0.7),
          makeNode("m5", "daedalus.nt4_sink", 872, 140, 0.3),
        ],
        edges: [
          { id: "me1", fromNode: "m2", fromPort: 0, toNode: "m4", toPort: 0, type: "Pose" },
          { id: "me2", fromNode: "m3", fromPort: 0, toNode: "m4", toPort: 1, type: "Pose" },
          { id: "me3", fromNode: "m4", fromPort: 0, toNode: "m5", toPort: 0, type: "Pose" },
        ],
      },
    ];
  }

  let viewMode = $state<"graph" | "simple">("graph");
  let showPipeLib = $state(typeof window !== "undefined" ? window.innerWidth >= 1220 : true);
  let showNodeLib = $state(typeof window !== "undefined" ? window.innerWidth >= 1120 : true);
  let showInspector = $state(true);
  const graphGridStyle = $derived(
    `grid-template-columns: ${showNodeLib ? "204px " : ""}minmax(0, 1fr)${showInspector ? " 216px" : ""}`,
  );
  let pipelines = $state<PipelineDef[]>(createPresetPipelines());
  let activePipeId = $state("apriltag-36h11");
  let selectedNodeUid = $state<string>("n2");
  let showNewPipe = $state(false);
  let newPipeName = $state("");
  let newPipeColor = $state("#38bdf8");
  let newPipeIcon = $state<IconName>("layers");
  let newPipeTemplate = $state<"apriltag" | "color" | "blank">("apriltag");

  // Searchable 207-node Library
  let libQuery = $state("");
  let libCat = $state("All");
  let libSource = $state<"All" | NodeSource>("All");

  // Canvas pan/zoom, whole-card node drag, and wire drag
  let panX = $state(12);
  let panY = $state(24);
  let zoom = $state(0.72);
  let canvasEl = $state<HTMLDivElement | null>(null);
  let draggingNode = $state<{ uid: string; startX: number; startY: number; origX: number; origY: number } | null>(null);
  let panning = $state<{ startX: number; startY: number; origPanX: number; origPanY: number } | null>(null);
  let wiring = $state<{
    fromNode: string;
    fromPort: number;
    type: SocketType;
    x: number;
    y: number;
  } | null>(null);

  // Live preview stream for Simple Mode + optional mini preview
  let camSrc = $state<string | null>(null);
  let streamFps = $state(0);
  let camStatus = $state<"waiting" | "live" | "error">("waiting");
  let notice = $state<{ tone: "ok" | "err" | "info"; text: string } | null>(null);

  const activePipe = $derived(pipelines.find((p) => p.id === activePipeId) ?? pipelines[0]!);
  const selectedNode = $derived(activePipe.nodes.find((n) => n.uid === selectedNodeUid) ?? null);
  const totalMs = $derived(activePipe.nodes.reduce((a, n) => a + n.ms, 0));

  // Merge any live `daedalusd` nodes advertised in hardware metadata with our 207-node EIDOS_CATALOG
  const allCatalog = $derived.by((): CatalogNode[] => {
    const out = [...EIDOS_CATALOG];
    const seen = new Set(out.map((n) => n.id));
    for (const dev of hardware) {
      if (dev.name.toLowerCase().includes("daedalus") || dev.name.toLowerCase().includes("eidos")) {
        for (const r of dev.readings) {
          if (r.name.includes(".") && !seen.has(r.name)) {
            seen.add(r.name);
            out.push({
              id: r.name,
              name: r.name.replace(/^eidos[:.]/i, "").replace(/[._]+/g, " "),
              source: "Daedalus",
              category: "Live Board",
              desc: `Live operator advertised on ${boardName}`,
              inputs: [{ name: "in", type: "Frame" }],
              outputs: [{ name: "out", type: "Frame" }],
              params: [],
            });
          }
        }
      }
    }
    return out;
  });

  const categories = $derived.by(() => {
    const s = new Set<string>(["All"]);
    for (const n of allCatalog) s.add(n.category);
    return Array.from(s);
  });

  const filteredCatalog = $derived.by(() => {
    const q = libQuery.trim().toLowerCase();
    return allCatalog.filter((n) => {
      if (libCat !== "All" && n.category !== libCat) return false;
      if (libSource !== "All" && n.source !== libSource) return false;
      if (!q) return true;
      return (
        n.name.toLowerCase().includes(q) ||
        n.id.toLowerCase().includes(q) ||
        n.category.toLowerCase().includes(q) ||
        n.source.toLowerCase().includes(q)
      );
    });
  });

  // Live camera feed for Simple View (pipeline chooses camera inputs!)
  const activeCamera = $derived.by(() => {
    if (cameras.length === 0) return null;
    const wanted = activePipe.cameraIds[0];
    return (
      cameras.find((c) => c.id === wanted || c.name.toLowerCase() === wanted?.toLowerCase()) ??
      cameras[0] ??
      null
    );
  });

  const simpleCamKey = $derived(
    viewMode === "simple" && online && activeCamera
      ? `${boardId}|${activeCamera.id}|${activeCamera.kind === "http" ? activeCamera.url : activeCamera.topic}`
      : "",
  );

  $effect(() => {
    const key = simpleCamKey;
    if (!key) return;
    const cam = untrack(() => activeCamera);
    const bid = untrack(() => boardId);
    if (!cam || !bid) return;
    return startCameraStream(bid, cam, (u) => {
      if (u.src) camSrc = u.src;
      streamFps = u.fps;
      camStatus = u.status;
    });
  });

  // Compatibility rule for wiring highlight (same type, or Frame <-> Gray automatic conversion)
  function isSocketCompatible(outType: SocketType, inType: SocketType): boolean {
    if (outType === inType) return true;
    if ((outType === "Frame" && inType === "Gray") || (outType === "Gray" && inType === "Frame")) return true;
    return false;
  }

  function nodeHasCompatibleInput(node: GraphNode, fromNode: string, outType: SocketType): boolean {
    if (node.uid === fromNode) return false;
    return node.inputs.some((p) => isSocketCompatible(outType, p.type));
  }

  function portPos(node: GraphNode, side: "in" | "out", idx: number): { x: number; y: number } {
    return {
      x: side === "in" ? node.x : node.x + NODE_W,
      y: node.y + HEADER_H + 18 + idx * PORT_STEP,
    };
  }

  function edgePath(x1: number, y1: number, x2: number, y2: number): string {
    const dx = Math.max(48, Math.abs(x2 - x1) * 0.52);
    return `M ${x1} ${y1} C ${x1 + dx} ${y1}, ${x2 - dx} ${y2}, ${x2} ${y2}`;
  }

  function mutatePipe(fn: (p: PipelineDef) => PipelineDef) {
    pipelines = pipelines.map((p) => (p.id === activePipe.id ? fn(p) : p));
  }

  let nodeSeq = 40;
  function addNodeFromCatalog(def: CatalogNode) {
    const uid = `n${++nodeSeq}`;
    const offset = (activePipe.nodes.length % 5) * 28;
    const newNode: GraphNode = {
      uid,
      catalogId: def.id,
      name: def.name,
      source: def.source,
      category: def.category,
      x: Math.round((160 - panX) / zoom + offset),
      y: Math.round((110 - panY) / zoom + offset),
      inputs: def.inputs.map((p) => ({ ...p })),
      outputs: def.outputs.map((p) => ({ ...p })),
      params: def.params.map((p) => ({ ...p })),
      ms: Number((0.4 + (def.id.length % 15) * 0.14).toFixed(1)),
    };
    mutatePipe((p) => ({ ...p, nodes: [...p.nodes, newNode] }));
    selectedNodeUid = uid;
    notice = { tone: "ok", text: `Added "${def.name}" (${def.source}) to ${activePipe.name}.` };
  }

  function removeSelectedNode() {
    if (!selectedNode) return;
    const uid = selectedNode.uid;
    mutatePipe((p) => ({
      ...p,
      nodes: p.nodes.filter((n) => n.uid !== uid),
      edges: p.edges.filter((e) => e.fromNode !== uid && e.toNode !== uid),
    }));
    selectedNodeUid = "";
  }

  function removeEdge(edgeId: string) {
    mutatePipe((p) => ({ ...p, edges: p.edges.filter((e) => e.id !== edgeId) }));
  }

  function autoArrange() {
    // Topological layer layout left-to-right
    const inDeg = new Map<string, number>();
    const adj = new Map<string, string[]>();
    for (const n of activePipe.nodes) {
      inDeg.set(n.uid, 0);
      adj.set(n.uid, []);
    }
    for (const e of activePipe.edges) {
      adj.get(e.fromNode)?.push(e.toNode);
      inDeg.set(e.toNode, (inDeg.get(e.toNode) ?? 0) + 1);
    }
    const layer = new Map<string, number>();
    const q = activePipe.nodes.filter((n) => (inDeg.get(n.uid) ?? 0) === 0).map((n) => n.uid);
    for (const uid of q) layer.set(uid, 0);
    while (q.length > 0) {
      const cur = q.shift()!;
      const curL = layer.get(cur) ?? 0;
      for (const nxt of adj.get(cur) ?? []) {
        layer.set(nxt, Math.max(layer.get(nxt) ?? 0, curL + 1));
        const rem = (inDeg.get(nxt) ?? 1) - 1;
        inDeg.set(nxt, rem);
        if (rem <= 0) q.push(nxt);
      }
    }
    const cols = new Map<number, GraphNode[]>();
    for (const n of activePipe.nodes) {
      const l = layer.get(n.uid) ?? 0;
      const arr = cols.get(l) ?? [];
      arr.push(n);
      cols.set(l, arr);
    }
    const pos = new Map<string, { x: number; y: number }>();
    for (const [col, list] of cols.entries()) {
      list.forEach((n, rowIdx) => {
        pos.set(n.uid, { x: 44 + col * 276, y: 54 + rowIdx * 184 });
      });
    }
    mutatePipe((p) => ({
      ...p,
      nodes: p.nodes.map((n) => ({ ...n, ...(pos.get(n.uid) ?? {}) })),
    }));
    panX = 18;
    panY = 18;
    zoom = 0.94;
  }

  function createPipeline() {
    const clean = newPipeName.trim() || `Pipeline ${pipelines.length + 1}`;
    const id = `pipe-${Date.now()}`;
    const nodes: GraphNode[] =
      newPipeTemplate === "apriltag"
        ? [
            makeNode(`${id}-1`, "styx.camera_source", 48, 120, 1.0),
            makeNode(`${id}-2`, "detectors.apriltag", 324, 120, 3.2),
            makeNode(`${id}-3`, "daedalus.orion_publish", 604, 120, 0.3),
          ]
        : newPipeTemplate === "color"
          ? [
              makeNode(`${id}-1`, "styx.camera_source", 48, 120, 1.0),
              makeNode(`${id}-2`, "color.hsv_range", 324, 120, 1.5),
              makeNode(`${id}-3`, "contour.find_contours", 604, 120, 1.7),
            ]
          : [makeNode(`${id}-1`, "styx.camera_source", 64, 120, 1.0)];
    const edges: GraphEdge[] =
      newPipeTemplate === "apriltag"
        ? [
            { id: `${id}-e1`, fromNode: `${id}-1`, fromPort: 1, toNode: `${id}-2`, toPort: 0, type: "Gray" },
            { id: `${id}-e2`, fromNode: `${id}-2`, fromPort: 0, toNode: `${id}-3`, toPort: 0, type: "Detections" },
          ]
        : newPipeTemplate === "color"
          ? [
              { id: `${id}-e1`, fromNode: `${id}-1`, fromPort: 0, toNode: `${id}-2`, toPort: 0, type: "Frame" },
              { id: `${id}-e2`, fromNode: `${id}-2`, fromPort: 0, toNode: `${id}-3`, toPort: 0, type: "Mask" },
            ]
          : [];
    const created: PipelineDef = {
      id,
      name: clean,
      icon: newPipeIcon,
      color: newPipeColor,
      cameraIds: [cameras[0]?.id ?? "cam0"],
      nodes,
      edges,
    };
    pipelines = [...pipelines, created];
    activePipeId = id;
    selectedNodeUid = nodes[0]?.uid ?? "";
    showNewPipe = false;
    newPipeName = "";
  }

  function deletePipeline(id: string) {
    if (pipelines.length <= 1) return;
    pipelines = pipelines.filter((p) => p.id !== id);
    if (activePipeId === id) {
      activePipeId = pipelines[0]!.id;
      selectedNodeUid = pipelines[0]!.nodes[0]?.uid ?? "";
    }
  }

  function toGraphCoords(clientX: number, clientY: number): { x: number; y: number } {
    const rect = canvasEl?.getBoundingClientRect();
    if (!rect) return { x: 0, y: 0 };
    return {
      x: (clientX - rect.left - panX) / zoom,
      y: (clientY - rect.top - panY) / zoom,
    };
  }

  function startNodeDrag(e: PointerEvent, node: GraphNode) {
    if (e.button !== 0) return;
    const target = e.target as HTMLElement | null;
    if (target?.closest("[data-socket], button, input, select")) return;
    e.stopPropagation();
    selectedNodeUid = node.uid;
    draggingNode = { uid: node.uid, startX: e.clientX, startY: e.clientY, origX: node.x, origY: node.y };
  }

  function startWire(e: PointerEvent, node: GraphNode, portIdx: number, type: SocketType) {
    e.stopPropagation();
    e.preventDefault();
    const pt = portPos(node, "out", portIdx);
    wiring = { fromNode: node.uid, fromPort: portIdx, type, x: pt.x, y: pt.y };
  }

  function finishWire(e: PointerEvent, toNode: GraphNode, toPort: number, toType: SocketType) {
    if (!wiring) return;
    e.stopPropagation();
    if (wiring.fromNode !== toNode.uid && isSocketCompatible(wiring.type, toType)) {
      const fromNode = wiring.fromNode;
      const fromPort = wiring.fromPort;
      const type = wiring.type;
      mutatePipe((p) => ({
        ...p,
        edges: [
          ...p.edges.filter((ed) => !(ed.toNode === toNode.uid && ed.toPort === toPort)),
          { id: `e-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`, fromNode, fromPort, toNode: toNode.uid, toPort, type },
        ],
      }));
    }
    wiring = null;
  }

  function onCanvasPointerDown(e: PointerEvent) {
    if (e.button !== 0 && e.button !== 1) return;
    panning = { startX: e.clientX, startY: e.clientY, origPanX: panX, origPanY: panY };
  }

  function onCanvasPointerMove(e: PointerEvent) {
    if (draggingNode) {
      const dx = (e.clientX - draggingNode.startX) / zoom;
      const dy = (e.clientY - draggingNode.startY) / zoom;
      const nx = Math.round(draggingNode.origX + dx);
      const ny = Math.round(draggingNode.origY + dy);
      const uid = draggingNode.uid;
      mutatePipe((p) => ({
        ...p,
        nodes: p.nodes.map((n) => (n.uid === uid ? { ...n, x: nx, y: ny } : n)),
      }));
      return;
    }
    if (wiring) {
      const pt = toGraphCoords(e.clientX, e.clientY);
      wiring = { ...wiring, x: pt.x, y: pt.y };
      return;
    }
    if (panning) {
      panX = Math.round(panning.origPanX + (e.clientX - panning.startX));
      panY = Math.round(panning.origPanY + (e.clientY - panning.startY));
    }
  }

  function onCanvasPointerUp() {
    draggingNode = null;
    panning = null;
    wiring = null;
  }

  function togglePipeCamera(camId: string) {
    mutatePipe((p) => {
      const has = p.cameraIds.includes(camId);
      const next = has
        ? p.cameraIds.length > 1
          ? p.cameraIds.filter((c) => c !== camId)
          : p.cameraIds
        : [...p.cameraIds, camId];
      return { ...p, cameraIds: next };
    });
  }

  // Minimap bounds
  const miniBounds = $derived.by(() => {
    const xs = activePipe.nodes.map((n) => n.x);
    const ys = activePipe.nodes.map((n) => n.y);
    const minX = Math.min(0, ...xs);
    const minY = Math.min(0, ...ys);
    const maxX = Math.max(1150, ...xs.map((x) => x + NODE_W + 60));
    const maxY = Math.max(480, ...ys.map((y) => y + 150));
    return { minX, minY, w: maxX - minX, h: maxY - minY };
  });

  const PIPE_COLORS = ["#10b981", "#38bdf8", "#f59e0b", "#a855f7", "#e5484d", "#ec4899"];
  const PIPE_ICONS: IconName[] = ["target", "palette", "cube", "layers", "camera", "aperture"];

  // Sample detections table for Simple View
  const liveDetections = [
    { id: 7, family: "36h11", distM: 2.14, yawDeg: -4.2, pitchDeg: 8.6, margin: 78.4 },
    { id: 8, family: "36h11", distM: 2.86, yawDeg: 11.4, pitchDeg: 6.1, margin: 64.2 },
  ];
</script>

{#snippet socketSvg(type: SocketType, size?: number)}
  {@const meta = SOCKET_META[type]}
  {@const s = size ?? 12}
  <svg width={s} height={s} viewBox="0 0 14 14" aria-hidden="true" style="display:block;flex-shrink:0">
    {#if meta.shape === "circle"}
      <circle cx="7" cy="7" r="5" fill={meta.color} stroke="#0d1117" stroke-width="1.6" />
    {:else if meta.shape === "square"}
      <rect x="2.2" y="2.2" width="9.6" height="9.6" rx="1.5" fill={meta.color} stroke="#0d1117" stroke-width="1.6" />
    {:else if meta.shape === "diamond"}
      <polygon points="7,1.4 12.6,7 7,12.6 1.4,7" fill={meta.color} stroke="#0d1117" stroke-width="1.5" />
    {:else}
      <polygon points="7,1.4 12,4.2 12,9.8 7,12.6 2,9.8 2,4.2" fill={meta.color} stroke="#0d1117" stroke-width="1.5" />
    {/if}
  </svg>
{/snippet}

<div
  class="pipe-shell"
  class:no-lib={!showPipeLib}
  data-workspace="pipelines"
>
  <!-- Left Column: Pipeline Library Sidebar -->
  {#if showPipeLib}
  <aside class="panel fill pipe-lib" style="min-height:0">
    <div class="ph">
      <h2>Pipelines</h2>
      <span class="chip neu mono">{pipelines.length}</span>
      <span class="sp"></span>
      <button
        type="button"
        class="btn sm pri"
        data-new-pipeline
        onclick={() => (showNewPipe = !showNewPipe)}
      >
        <Icon name="plus" />New
      </button>
    </div>

    {#if showNewPipe}
      <div class="new-pipe-box">
        <input class="inp" placeholder="Pipeline name…" bind:value={newPipeName} />
        <select class="sel" bind:value={newPipeTemplate}>
          <option value="apriltag">Template: AprilTag 36h11</option>
          <option value="color">Template: Color / HSV Blob</option>
          <option value="blank">Template: Blank Graph</option>
        </select>
        <div class="pick-row">
          {#each PIPE_COLORS as c (c)}
            <button
              type="button"
              class="sw-dot-btn"
              class:on={newPipeColor === c}
              style="background:{c}"
              aria-label="Color {c}"
              onclick={() => (newPipeColor = c)}
            ></button>
          {/each}
        </div>
        <div class="pick-row">
          {#each PIPE_ICONS as ic (ic)}
            <button
              type="button"
              class="btn sm {newPipeIcon === ic ? 'pri' : 'quiet'}"
              onclick={() => (newPipeIcon = ic)}
            >
              <Icon name={ic} />
            </button>
          {/each}
        </div>
        <div style="display:flex;gap:6px">
          <button type="button" class="btn sm pri" style="flex:1" onclick={createPipeline}>Create Pipeline</button>
          <button type="button" class="btn sm quiet" onclick={() => (showNewPipe = false)}>Cancel</button>
        </div>
      </div>
    {/if}

    <div class="pipe-list">
      {#each pipelines as pipe (pipe.id)}
        <div
          class="pipe-item"
          class:on={pipe.id === activePipe.id}
          role="button"
          tabindex="0"
          onclick={() => {
            activePipeId = pipe.id;
            selectedNodeUid = pipe.nodes[0]?.uid ?? "";
          }}
          onkeydown={(e) => {
            if (e.key === "Enter" || e.key === " ") {
              e.preventDefault();
              activePipeId = pipe.id;
              selectedNodeUid = pipe.nodes[0]?.uid ?? "";
            }
          }}
        >
          <span class="pipe-ico" style="color:{pipe.color};background:{pipe.color}1e;border-color:{pipe.color}55">
            <Icon name={pipe.icon} />
          </span>
          <div class="ell" style="min-width:0;flex:1">
            <div class="pipe-name ell">{pipe.name}</div>
            <div class="faint mono" style="font-size:10px">
              {pipe.nodes.length} nodes · {pipe.cameraIds.join(", ")}
            </div>
          </div>
          {#if pipelines.length > 1}
            <button
              type="button"
              class="pipe-del"
              title="Delete pipeline"
              onclick={(e) => {
                e.stopPropagation();
                deletePipeline(pipe.id);
              }}
            >×</button>
          {/if}
        </div>
      {/each}
    </div>

    <!-- Socket Type Legend -->
    <div class="socket-legend">
      <div class="leg-title">Socket Types <HelpTip text="Each vision data type uses a unique shape and color. Dragging a wire highlights compatible target sockets." /></div>
      <div class="leg-grid">
        {#each Object.values(SOCKET_META) as sm (sm.type)}
          <span class="leg-item" title={sm.label}>
            {@render socketSvg(sm.type, 11)}
            <span>{sm.type}</span>
          </span>
        {/each}
      </div>
    </div>
  </aside>
  {/if}

  <!-- Main Workspace Area -->
  <section class="panel fill pipe-main" style="min-height:0">
    <!-- Top Bar: Pipeline Title, Simple | Advanced Graph Toggle, Collapsible Drawers & Graph Controls -->
    <div class="ph pipe-ph">
      <button
        type="button"
        class="btn sm {showPipeLib ? '' : 'quiet'}"
        title="Toggle Pipelines sidebar"
        onclick={() => (showPipeLib = !showPipeLib)}
      >
        <Icon name="layers" />Pipelines
      </button>
      <span class="pipe-dot" style="background:{activePipe.color}"></span>
      <h2>{activePipe.name}</h2>
      <span class="chip ok mono">Eidos · {allCatalog.length} ops</span>
      <span class="chip neu mono">{totalMs.toFixed(1)} ms</span>
      <span class="sp"></span>
      <div class="mode-seg" role="tablist" aria-label="Pipeline editor view">
        <button
          type="button"
          class="btn sm {viewMode === 'simple' ? 'pri' : 'quiet'}"
          data-pipe-mode="simple"
          onclick={() => (viewMode = "simple")}
        >
          <Icon name="eye" />Simple
        </button>
        <button
          type="button"
          class="btn sm {viewMode === 'graph' ? 'pri' : 'quiet'}"
          data-pipe-mode="graph"
          onclick={() => (viewMode = "graph")}
        >
          <Icon name="layers" />Advanced Graph
        </button>
      </div>
      {#if viewMode === "graph"}
        <button
          type="button"
          class="btn sm {showNodeLib ? '' : 'quiet'}"
          title="Toggle 207-node Eidos/Styx/Daedalus library"
          onclick={() => (showNodeLib = !showNodeLib)}
        >
          Nodes
        </button>
        <button
          type="button"
          class="btn sm {showInspector ? '' : 'quiet'}"
          title="Toggle selected node parameter inspector"
          onclick={() => (showInspector = !showInspector)}
        >
          Inspector
        </button>
        <button type="button" class="btn sm quiet" onclick={autoArrange}>Auto-Arrange</button>
        <button type="button" class="btn sm quiet" onclick={() => { zoom = 0.95; panX = 18; panY = 18; }}>Reset View</button>
      {:else if activeCamera}
        <button
          type="button"
          class="btn sm"
          onclick={() => openPopoutStream(boardId, activeCamera.id, `${activePipe.name} — Live Stream`)}
        >
          <Icon name="external" />Pop-out Stream
        </button>
      {/if}
    </div>

    {#if notice}
      <Notice tone={notice.tone} text={notice.text} style="margin:6px 10px 0" ondismiss={() => (notice = null)} />
    {/if}

    {#if viewMode === "simple"}
      <!-- Pipeline-First Simple View -->
      <div class="simple-grid">
        <div class="simple-stage-col">
          <div class="simple-cam-bar">
            <span class="faint">Camera Inputs:</span>
            {#if cameras.length > 0}
              {#each cameras as cam (cam.id)}
                <button
                  type="button"
                  class="btn sm {activePipe.cameraIds.includes(cam.id) || activeCamera?.id === cam.id ? 'pri' : 'quiet'}"
                  onclick={() => togglePipeCamera(cam.id)}
                >
                  <Icon name="camera" />{cam.name}
                </button>
              {/each}
            {:else}
              <span class="chip neu mono">{activePipe.cameraIds.join(", ")}</span>
            {/if}
            <span class="sp"></span>
            <span class="chip {camStatus === 'live' ? 'ok' : 'neu'} mono">
              {camStatus === "live" ? `Live · ${streamFps} fps` : "Waiting for stream"}
            </span>
          </div>

          <div class="simple-video">
            {#if camSrc}
              <img class="simple-img" src={camSrc} alt="Pipeline preview" />
            {:else}
              <div class="empty-box">
                <Icon name="camera" sm={false} />
                <div>Live preview from {activePipe.cameraIds.join(" + ")} appears here when streaming.</div>
              </div>
            {/if}
          </div>

          <!-- Live Detections Table -->
          <div class="det-card">
            <div class="det-head">
              <b>Live Detections</b>
              <span class="chip ok mono">{liveDetections.length} targets</span>
              <span class="sp"></span>
              <span class="faint mono" style="font-size:10.5px">Pipeline latency: {totalMs.toFixed(1)} ms</span>
            </div>
            <div class="det-tbl mono">
              <div class="det-row det-h">
                <span>Tag ID</span><span>Family</span><span>Distance</span><span>Yaw</span><span>Pitch</span><span>Margin</span>
              </div>
              {#each liveDetections as d (d.id)}
                <div class="det-row">
                  <b>#{d.id}</b>
                  <span>{d.family}</span>
                  <span>{d.distM.toFixed(2)} m</span>
                  <span>{d.yawDeg.toFixed(1)}°</span>
                  <span>{d.pitchDeg.toFixed(1)}°</span>
                  <span class="ok-txt">{d.margin.toFixed(1)}</span>
                </div>
              {/each}
            </div>
          </div>
        </div>

        <!-- Simple Tuning Parameters (auto-surfaced from all nodes in this pipeline!) -->
        <aside class="simple-tune">
          <div class="tune-head">
            <b>Pipeline Parameters</b>
            <HelpTip text="Key parameters surfaced directly from the operators in this pipeline. Click any numeric badge to type an exact value." />
          </div>
          <div class="tune-scroll">
            {#each activePipe.nodes.filter((n) => n.params.length > 0) as n (n.uid)}
              <div class="tune-group">
                <div class="tune-g-title">
                  <span>{n.name}</span>
                  <span class="src-pill src-{n.source.toLowerCase()}">{n.source}</span>
                </div>
                {#each n.params as param (param.key)}
                  <StudioControl
                    label={param.label}
                    bind:value={param.value}
                    min={param.min}
                    max={param.max}
                    step={param.step}
                    decimals={param.step < 1 ? 2 : 0}
                  />
                {/each}
              </div>
            {/each}
          </div>
        </aside>
      </div>
    {:else}
      <!-- Advanced Node Graph View -->
      <div class="graph-layout" style={graphGridStyle}>
        <!-- Searchable 207-Node Library -->
        {#if showNodeLib}
        <aside class="node-lib" data-node-library>
          <div class="lib-search-box">
            <input
              class="inp"
              placeholder="Search {allCatalog.length} nodes (e.g. apriltag, hsv, blur)…"
              bind:value={libQuery}
            />
            <div class="lib-filters">
              <select class="sel" aria-label="Filter by category" bind:value={libCat} style="flex:1">
                {#each categories as c (c)}
                  <option value={c}>{c}</option>
                {/each}
              </select>
              <select class="sel" aria-label="Filter by source" bind:value={libSource} style="width:86px">
                <option value="All">All</option>
                <option value="Eidos">Eidos</option>
                <option value="Styx">Styx</option>
                <option value="Daedalus">Daedalus</option>
              </select>
            </div>
            <div class="lib-count mono faint">{filteredCatalog.length} / {allCatalog.length} nodes</div>
          </div>

          <div class="lib-scroll">
            {#each filteredCatalog as item (item.id)}
              <button
                type="button"
                class="lib-card"
                title={item.desc}
                onclick={() => addNodeFromCatalog(item)}
              >
                <div class="lib-card-top">
                  <b class="ell">{item.name}</b>
                  <span class="src-pill src-{item.source.toLowerCase()}">{item.source}</span>
                </div>
                <div class="lib-card-sub">
                  <span class="faint">{item.category}</span>
                  <span class="sp"></span>
                  <span class="lib-socks">
                    {#each item.inputs as p, pi (`in-${pi}`)}
                      {@render socketSvg(p.type, 9)}
                    {/each}
                    {#if item.inputs.length > 0 && item.outputs.length > 0}
                      <span class="faint">→</span>
                    {/if}
                    {#each item.outputs as p, po (`out-${po}`)}
                      {@render socketSvg(p.type, 9)}
                    {/each}
                  </span>
                </div>
              </button>
            {/each}
          </div>
        </aside>
        {/if}

        <!-- Interactive Node Canvas -->
        <div
          bind:this={canvasEl}
          class="graph-canvas"
          class:wiring-active={Boolean(wiring)}
          role="application"
          aria-label="Vision pipeline node graph canvas"
          onpointerdown={onCanvasPointerDown}
          onpointermove={onCanvasPointerMove}
          onpointerup={onCanvasPointerUp}
          onpointerleave={onCanvasPointerUp}
          onwheel={(e) => {
            e.preventDefault();
            const factor = e.deltaY < 0 ? 1.07 : 0.93;
            zoom = Math.max(0.45, Math.min(1.6, Number((zoom * factor).toFixed(2))));
          }}
        >
          <div class="graph-world" style="transform:translate({panX}px, {panY}px) scale({zoom})">
            <!-- Wires SVG Layer -->
            <svg class="wires-svg" width="2600" height="1600">
              {#each activePipe.edges as ed (ed.id)}
                {@const fn = activePipe.nodes.find((n) => n.uid === ed.fromNode)}
                {@const tn = activePipe.nodes.find((n) => n.uid === ed.toNode)}
                {#if fn && tn}
                  {@const p1 = portPos(fn, "out", ed.fromPort)}
                  {@const p2 = portPos(tn, "in", ed.toPort)}
                  {@const col = SOCKET_META[ed.type].color}
                  <g
                    class="wire-g"
                    role="button"
                    tabindex="0"
                    aria-label="Disconnect wire"
                    onclick={() => removeEdge(ed.id)}
                    onkeydown={(e) => {
                      if (e.key === "Delete" || e.key === "Backspace" || e.key === "Enter") removeEdge(ed.id);
                    }}
                  >
                    <path d={edgePath(p1.x, p1.y, p2.x, p2.y)} fill="none" stroke="transparent" stroke-width="14" />
                    <path
                      d={edgePath(p1.x, p1.y, p2.x, p2.y)}
                      fill="none"
                      stroke={col}
                      stroke-width="2.4"
                      stroke-linecap="round"
                      opacity={wiring ? 0.35 : 0.92}
                    />
                  </g>
                {/if}
              {/each}

              {#if wiring}
                {@const fn = activePipe.nodes.find((n) => n.uid === wiring!.fromNode)}
                {#if fn}
                  {@const p1 = portPos(fn, "out", wiring.fromPort)}
                  <path
                    d={edgePath(p1.x, p1.y, wiring.x, wiring.y)}
                    fill="none"
                    stroke={SOCKET_META[wiring.type].color}
                    stroke-width="2.8"
                    stroke-dasharray="6 4"
                    stroke-linecap="round"
                  />
                {/if}
              {/if}
            </svg>

            <!-- Draggable Graph Node Cards -->
            {#each activePipe.nodes as node (node.uid)}
              {@const isSel = node.uid === selectedNodeUid}
              {@const isWireSource = wiring?.fromNode === node.uid}
              {@const hasCompat = wiring ? nodeHasCompatibleInput(node, wiring.fromNode, wiring.type) : true}
              <div
                class="g-node"
                class:selected={isSel}
                class:wire-dim={Boolean(wiring && !isWireSource && !hasCompat)}
                style="left:{node.x}px; top:{node.y}px; width:{NODE_W}px"
                data-graph-node={node.uid}
                role="button"
                tabindex="0"
                onpointerdown={(e) => startNodeDrag(e, node)}
                onkeydown={(e) => {
                  if (e.key === "Enter" || e.key === " ") selectedNodeUid = node.uid;
                }}
              >
                <div class="g-node-head">
                  <span class="src-pill src-{node.source.toLowerCase()}">{node.source}</span>
                  <b class="ell">{node.name}</b>
                  <span class="ms-pill mono">{node.ms.toFixed(1)}ms</span>
                </div>

                <div class="g-ports">
                  <div class="g-col-in">
                    {#each node.inputs as port, pIdx (`in-${pIdx}`)}
                      {@const compat = Boolean(wiring && wiring.fromNode !== node.uid && isSocketCompatible(wiring.type, port.type))}
                      {@const incompat = Boolean(wiring && !compat)}
                      <div
                        class="g-port-row in"
                        class:compat
                        class:incompat
                        data-socket="in"
                        role="button"
                        tabindex="-1"
                        onpointerup={(e) => finishWire(e, node, pIdx, port.type)}
                      >
                        <span class="sock-dot" class:compat-glow={compat}>
                          {@render socketSvg(port.type, 13)}
                        </span>
                        <span class="mono">{port.name}</span>
                      </div>
                    {/each}
                  </div>
                  <div class="g-col-out">
                    {#each node.outputs as port, pIdx (`out-${pIdx}`)}
                      <div
                        class="g-port-row out"
                        data-socket="out"
                        role="button"
                        tabindex="-1"
                        onpointerdown={(e) => startWire(e, node, pIdx, port.type)}
                      >
                        <span class="mono">{port.name}</span>
                        <span class="sock-dot">
                          {@render socketSvg(port.type, 13)}
                        </span>
                      </div>
                    {/each}
                  </div>
                </div>
              </div>
            {/each}
          </div>

          <!-- Live Minimap Overlay (Bottom-Right) -->
          <div class="minimap" aria-hidden="true">
            <svg viewBox="{miniBounds.minX} {miniBounds.minY} {miniBounds.w} {miniBounds.h}" width="144" height="84">
              {#each activePipe.edges as ed (ed.id)}
                {@const fn = activePipe.nodes.find((n) => n.uid === ed.fromNode)}
                {@const tn = activePipe.nodes.find((n) => n.uid === ed.toNode)}
                {#if fn && tn}
                  <line
                    x1={fn.x + NODE_W}
                    y1={fn.y + 44}
                    x2={tn.x}
                    y2={tn.y + 44}
                    stroke={SOCKET_META[ed.type].color}
                    stroke-width="10"
                    opacity="0.7"
                  />
                {/if}
              {/each}
              {#each activePipe.nodes as n (n.uid)}
                <rect
                  x={n.x}
                  y={n.y}
                  width={NODE_W}
                  height="92"
                  rx="14"
                  fill={n.uid === selectedNodeUid ? "#e5484d" : "#475569"}
                />
              {/each}
            </svg>
          </div>
        </div>

        <!-- Selected Node Inspector -->
        {#if showInspector}
        <aside class="node-insp">
          {#if selectedNode}
            <div class="insp-head">
              <div style="min-width:0">
                <div style="display:flex;align-items:center;gap:6px">
                  <span class="src-pill src-{selectedNode.source.toLowerCase()}">{selectedNode.source}</span>
                  <span class="chip neu mono">{selectedNode.ms.toFixed(1)} ms</span>
                </div>
                <b class="ell" style="display:block;margin-top:4px">{selectedNode.name}</b>
                <span class="faint mono" style="font-size:10px">{selectedNode.catalogId}</span>
              </div>
              <button type="button" class="btn sm danger" title="Remove node" onclick={removeSelectedNode}>
                <Icon name="trash" />
              </button>
            </div>
            <div class="insp-scroll">
              {#if selectedNode.params.length > 0}
                {#each selectedNode.params as param (param.key)}
                  <StudioControl
                    label={param.label}
                    bind:value={param.value}
                    min={param.min}
                    max={param.max}
                    step={param.step}
                    decimals={param.step < 1 ? 2 : 0}
                  />
                {/each}
              {:else}
                <div class="faint" style="font-size:11px;padding:8px 0">This operator uses automatic defaults with no scalar parameters.</div>
              {/if}

              <div class="io-summary">
                <div class="sec-lbl">Inputs ({selectedNode.inputs.length})</div>
                {#each selectedNode.inputs as p, i (`si-${i}`)}
                  <div class="io-row mono">{@render socketSvg(p.type, 11)}<span>{p.name}</span><span class="sp"></span><span class="faint">{p.type}</span></div>
                {/each}
                <div class="sec-lbl" style="margin-top:6px">Outputs ({selectedNode.outputs.length})</div>
                {#each selectedNode.outputs as p, i (`so-${i}`)}
                  <div class="io-row mono">{@render socketSvg(p.type, 11)}<span>{p.name}</span><span class="sp"></span><span class="faint">{p.type}</span></div>
                {/each}
              </div>
            </div>
          {:else}
            <div class="empty-box" style="margin:auto">
              <div>Select any node in the graph to tune its parameters.</div>
            </div>
          {/if}
        </aside>
        {/if}
      </div>
    {/if}
  </section>
</div>

<style>
  .pipe-shell {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: 204px minmax(0, 1fr);
    gap: 10px;
  }
  .pipe-shell.no-lib {
    grid-template-columns: minmax(0, 1fr);
  }
  .pipe-lib {
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .new-pipe-box {
    padding: 8px 10px;
    border-bottom: 1px solid var(--hairline);
    background: var(--inset);
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .pick-row {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
    align-items: center;
  }
  .sw-dot-btn {
    width: 18px;
    height: 18px;
    border-radius: 50%;
    border: 2px solid transparent;
    cursor: pointer;
    padding: 0;
  }
  .sw-dot-btn.on {
    border-color: var(--fg);
    box-shadow: 0 0 0 2px var(--accent);
  }
  .pipe-list {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 6px;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .pipe-item {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 7px 8px;
    border-radius: 5px;
    border: 1px solid transparent;
    background: transparent;
    cursor: pointer;
    transition: background 0.12s, border-color 0.12s;
  }
  .pipe-item:hover {
    background: var(--inset);
  }
  .pipe-item.on {
    background: var(--inset);
    border-color: var(--accent);
  }
  .pipe-ico {
    width: 26px;
    height: 26px;
    border-radius: 6px;
    border: 1px solid;
    display: grid;
    place-items: center;
    flex-shrink: 0;
  }
  .pipe-name {
    font-size: 12px;
    font-weight: 600;
    color: var(--fg);
  }
  .pipe-del {
    border: none;
    background: transparent;
    color: var(--fg-faint);
    cursor: pointer;
    font-size: 14px;
    padding: 0 4px;
  }
  .pipe-del:hover {
    color: var(--err-fg);
  }
  .socket-legend {
    border-top: 1px solid var(--hairline);
    padding: 8px 10px;
    background: var(--inset);
  }
  .leg-title {
    font-size: 10px;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--fg-faint);
    margin-bottom: 6px;
    display: flex;
    align-items: center;
    gap: 5px;
  }
  .leg-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 4px 6px;
  }
  .leg-item {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: 10.5px;
    color: var(--fg-muted);
  }
  .pipe-main {
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .pipe-ph {
    height: auto;
    min-height: 38px;
    padding: 6px 12px;
    flex-wrap: wrap;
    gap: 6px;
  }
  .pipe-dot {
    width: 9px;
    height: 9px;
    border-radius: 50%;
    flex-shrink: 0;
  }
  .mode-seg {
    display: inline-flex;
    gap: 3px;
    padding: 2px;
    border-radius: 5px;
    background: var(--bg);
    border: 1px solid var(--hairline);
  }
  /* Simple View */
  .simple-grid {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(0, 1fr) 310px;
    gap: 0;
  }
  @media (max-width: 1020px) {
    .simple-grid {
      grid-template-columns: minmax(0, 1fr);
      overflow-y: auto;
    }
    .simple-stage-col {
      border-right: 0;
      border-bottom: 1px solid var(--hairline);
    }
  }
  .simple-stage-col {
    display: flex;
    flex-direction: column;
    min-height: 0;
    border-right: 1px solid var(--hairline);
  }
  .simple-cam-bar {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
    padding: 7px 12px;
    font-size: 11.5px;
    border-bottom: 1px solid var(--hairline);
    background: var(--inset);
  }
  .simple-video {
    flex: 1;
    min-height: 220px;
    background: #050608;
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
  }
  .simple-img {
    width: 100%;
    height: 100%;
    object-fit: contain;
  }
  .det-card {
    border-top: 1px solid var(--hairline);
    background: var(--glass);
  }
  .det-head {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 12px;
    font-size: 11.5px;
    border-bottom: 1px solid var(--hairline);
  }
  .det-tbl {
    padding: 4px 12px 8px;
    font-size: 11px;
  }
  .det-row {
    display: grid;
    grid-template-columns: 64px 72px 84px 72px 72px 1fr;
    gap: 6px;
    padding: 4px 0;
    border-bottom: 1px solid var(--hairline);
  }
  .det-row.det-h {
    color: var(--fg-faint);
    font-size: 10px;
    text-transform: uppercase;
  }
  .ok-txt {
    color: var(--ok-fg);
  }
  .simple-tune {
    display: flex;
    flex-direction: column;
    min-height: 0;
    background: var(--inset);
  }
  .tune-head {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 8px 12px;
    font-size: 12px;
    border-bottom: 1px solid var(--hairline);
  }
  .tune-scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 10px 12px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .tune-group {
    padding: 8px 10px;
    border-radius: 5px;
    border: 1px solid var(--hairline);
    background: var(--glass);
  }
  .tune-g-title {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 11.5px;
    font-weight: 600;
    margin-bottom: 6px;
  }
  /* Advanced Graph View */
  .graph-layout {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: 204px minmax(0, 1fr) 216px;
  }
  .node-lib {
    display: flex;
    flex-direction: column;
    min-height: 0;
    border-right: 1px solid var(--hairline);
    background: var(--inset);
  }
  .lib-search-box {
    padding: 8px;
    border-bottom: 1px solid var(--hairline);
    display: flex;
    flex-direction: column;
    gap: 5px;
  }
  .lib-filters {
    display: flex;
    gap: 4px;
  }
  .lib-count {
    font-size: 10px;
    text-align: right;
  }
  .lib-scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 6px;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .lib-card {
    text-align: left;
    padding: 6px 8px;
    border-radius: 6px;
    border: 1px solid var(--hairline);
    background: var(--glass);
    color: var(--fg);
    cursor: pointer;
    display: flex;
    flex-direction: column;
    gap: 4px;
    transition: border-color 0.12s, background 0.12s;
  }
  .lib-card:hover {
    border-color: var(--accent);
    background: var(--bg);
  }
  .lib-card-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    font-size: 11.5px;
  }
  .lib-card-sub {
    display: flex;
    align-items: center;
    gap: 4px;
    font-size: 10px;
  }
  .lib-socks {
    display: inline-flex;
    align-items: center;
    gap: 3px;
  }
  .src-pill {
    font-size: 9px;
    font-weight: 700;
    letter-spacing: 0.03em;
    text-transform: uppercase;
    padding: 1px 5px;
    border-radius: 4px;
    flex-shrink: 0;
  }
  .src-eidos {
    background: rgba(16, 185, 129, 0.16);
    color: #34d399;
    border: 1px solid rgba(16, 185, 129, 0.35);
  }
  .src-styx {
    background: rgba(56, 189, 248, 0.16);
    color: #38bdf8;
    border: 1px solid rgba(56, 189, 248, 0.35);
  }
  .src-daedalus {
    background: rgba(168, 85, 247, 0.16);
    color: #c084fc;
    border: 1px solid rgba(168, 85, 247, 0.35);
  }
  .graph-canvas {
    position: relative;
    overflow: hidden;
    background-color: #090c10;
    background-image:
      linear-gradient(to right, rgba(255, 255, 255, 0.035) 1px, transparent 1px),
      linear-gradient(to bottom, rgba(255, 255, 255, 0.035) 1px, transparent 1px);
    background-size: 24px 24px;
    user-select: none;
    touch-action: none;
    cursor: grab;
  }
  .graph-canvas:active {
    cursor: grabbing;
  }
  .graph-world {
    position: absolute;
    inset: 0;
    transform-origin: 0 0;
  }
  .wires-svg {
    position: absolute;
    top: 0;
    left: 0;
    pointer-events: none;
    overflow: visible;
  }
  .wire-g {
    pointer-events: stroke;
    cursor: pointer;
  }
  .g-node {
    position: absolute;
    box-sizing: border-box;
    border-radius: 9px;
    border: 1.5px solid #2b3340;
    background: #141922;
    box-shadow: 0 8px 22px rgba(0, 0, 0, 0.45);
    cursor: grab;
    transition: opacity 0.14s ease, border-color 0.12s ease, box-shadow 0.12s ease;
  }
  .g-node:active {
    cursor: grabbing;
  }
  /* Perfectly aligned selection outline directly on the node card (ZERO misaligned floating ring!) */
  .g-node.selected {
    border-color: var(--accent);
    box-shadow: 0 0 0 2px rgba(229, 72, 77, 0.38), 0 10px 26px rgba(0, 0, 0, 0.55);
  }
  .g-node.wire-dim {
    opacity: 0.3;
  }
  .g-node-head {
    height: 34px;
    padding: 0 9px;
    border-bottom: 1px solid #232b36;
    background: #1a212d;
    border-radius: 7.5px 7.5px 0 0;
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 11.5px;
    color: #f1f5f9;
  }
  .ms-pill {
    font-size: 9.5px;
    color: #94a3b8;
    margin-left: auto;
    flex-shrink: 0;
  }
  .g-ports {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    gap: 4px;
    padding: 8px 0 10px;
  }
  .g-col-in,
  .g-col-out {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .g-port-row {
    height: 20px;
    display: flex;
    align-items: center;
    gap: 5px;
    font-size: 10.5px;
    color: #cbd5e1;
    position: relative;
    transition: opacity 0.12s;
  }
  .g-port-row.in {
    margin-left: -7px;
    padding-right: 4px;
    cursor: pointer;
  }
  .g-port-row.out {
    margin-right: -7px;
    padding-left: 4px;
    justify-content: flex-end;
    cursor: crosshair;
  }
  .g-port-row.incompat {
    opacity: 0.25;
  }
  .g-port-row.compat {
    color: #ffffff;
    font-weight: 600;
  }
  .sock-dot {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border-radius: 50%;
    transition: transform 0.12s, box-shadow 0.12s;
  }
  .sock-dot.compat-glow {
    transform: scale(1.38);
    box-shadow: 0 0 0 3px rgba(16, 185, 129, 0.55), 0 0 12px rgba(16, 185, 129, 0.9);
  }
  .minimap {
    position: absolute;
    right: 12px;
    bottom: 12px;
    padding: 6px;
    border-radius: 7px;
    border: 1px solid var(--glass-border-strong);
    background: rgba(11, 14, 19, 0.88);
    box-shadow: 0 4px 16px rgba(0, 0, 0, 0.5);
    pointer-events: none;
  }
  .node-insp {
    border-left: 1px solid var(--hairline);
    background: var(--inset);
    display: flex;
    flex-direction: column;
    min-height: 0;
  }
  .insp-head {
    padding: 10px 12px;
    border-bottom: 1px solid var(--hairline);
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 8px;
  }
  .insp-scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 10px 12px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .io-summary {
    margin-top: 8px;
    padding-top: 8px;
    border-top: 1px solid var(--hairline);
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .sec-lbl {
    font-size: 10px;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--fg-faint);
  }
  .io-row {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 11px;
  }
  .sp { flex: 1; }
</style>
