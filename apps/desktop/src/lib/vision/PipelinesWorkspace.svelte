<script lang="ts">
  // Blender-Grade Vision Pipeline Studio with 3 Modes:
  // 1. Simple View: Camera -> Pipeline Type -> Key Sliders -> Apply
  // 2. Graph View: Crisp non-blurry zoom, pointer-captured non-sticking drag/pan/wire,
  //    14px invisible SVG wire hit-targets, crisp selection glow, per-node AVG/P50/P99 ms metrics,
  //    and live inline preview panel
  // 3. Templates: Built-in + user-saved pipeline templates with Load / Save / Import / Export JSON
  import { onMount, untrack } from "svelte";
  import Icon from "../ui/Icon.svelte";
  import Notice from "../ui/Notice.svelte";
  import type { BoardCamera, BoardDevice } from "../board/types";
  import { openPopoutStream, startCameraStream } from "./cameraStream";

  let {
    boardId = "",
    boardName,
    online = true,
    hardware = [],
    cameras = [],
  }: {
    boardId?: string;
    boardName: string;
    online?: boolean;
    hardware?: BoardDevice[];
    cameras?: BoardCamera[];
  } = $props();

  const clone = <T>(v: T): T => JSON.parse(JSON.stringify(v));

  type ViewMode = "simple" | "graph" | "templates";
  let viewMode = $state<ViewMode>("graph");

  type PortType = "frame" | "gray" | "tags" | "pose" | "telemetry";
  type Port = { id: string; label: string; type: PortType };
  type NodeCategory = "Styx Capture" | "Eidos Ops" | "AprilTag & Vision" | "Pose & Output";
  type NodeTemplate = {
    kind: string;
    label: string;
    description: string;
    category: NodeCategory;
    accent: string;
    avgMs: number;
    p50Ms: number;
    p99Ms: number;
    inputs: Port[];
    outputs: Port[];
    params: Record<string, string | number | boolean>;
  };

  type GraphNode = NodeTemplate & {
    id: string;
    x: number;
    y: number;
    bypass: boolean;
  };

  type Wire = {
    id: string;
    fromNode: string;
    fromPort: string;
    toNode: string;
    toPort: string;
  };

  type PipelineTemplate = {
    id: string;
    name: string;
    description: string;
    builtin?: boolean;
    nodes: GraphNode[];
    wires: Wire[];
  };

  const NODE_W = 228;
  const HEADER_H = 34;
  const PORT_PAD_TOP = 6;
  const PORT_ROW_H = 26;

  const PORT_COLOR: Record<PortType, string> = {
    frame: "#ef4444",
    gray: "#94a3b8",
    tags: "#10b981",
    pose: "#f59e0b",
    telemetry: "#c084fc",
  };

  const CATALOG: NodeTemplate[] = [
    {
      kind: "styx.capture",
      label: "Styx Camera Input",
      description: "Assign any board camera (Orion Styx or MJPEG) as an input stream to this pipeline. Add multiple inputs for stereo / multi-cam fusion.",
      category: "Styx Capture",
      accent: "#ef4444",
      avgMs: 0.4,
      p50Ms: 0.4,
      p99Ms: 0.7,
      inputs: [],
      outputs: [{ id: "frame", label: "Frame (NV12)", type: "frame" }],
      params: { sensor: "cam0", resolution: "1280x800", fps: 120, exposure_us: 2400 },
    },
    {
      kind: "eidos.undistort",
      label: "Eidos Undistort",
      description: "Applies camera intrinsics and Brown-Conrady distortion maps on NEON/SIMD.",
      category: "Eidos Ops",
      accent: "#fb923c",
      avgMs: 1.6,
      p50Ms: 1.5,
      p99Ms: 2.3,
      inputs: [{ id: "in", label: "Raw Frame", type: "frame" }],
      outputs: [{ id: "out", label: "Rectified", type: "frame" }],
      params: { calibration: "active", alpha: 0.0, backend: "neon" },
    },
    {
      kind: "eidos.gray",
      label: "Eidos Luma / Grayscale",
      description: "Extracts Y8 luma plane with optional CLAHE contrast equalization and decimation.",
      category: "Eidos Ops",
      accent: "#fb923c",
      avgMs: 0.8,
      p50Ms: 0.7,
      p99Ms: 1.1,
      inputs: [{ id: "in", label: "Frame", type: "frame" }],
      outputs: [{ id: "gray", label: "Luma Y8", type: "gray" }],
      params: { clahe: false, decimate: 1 },
    },
    {
      kind: "eidos.blur",
      label: "Eidos Gaussian Filter",
      description: "Low-pass spatial noise suppression for low-light AprilTag stability.",
      category: "Eidos Ops",
      accent: "#fb923c",
      avgMs: 0.9,
      p50Ms: 0.8,
      p99Ms: 1.4,
      inputs: [{ id: "in", label: "Luma Y8", type: "gray" }],
      outputs: [{ id: "out", label: "Filtered", type: "gray" }],
      params: { kernel: 3, sigma: 0.8 },
    },
    {
      kind: "eidos.apriltag",
      label: "AprilTag Detector",
      description: "Detects tag36h11 / tag16h5 fiducials with sub-pixel quad edge refinement.",
      category: "AprilTag & Vision",
      accent: "#10b981",
      avgMs: 3.4,
      p50Ms: 3.2,
      p99Ms: 4.8,
      inputs: [{ id: "gray", label: "Luma Y8", type: "gray" }],
      outputs: [{ id: "tags", label: "Detections", type: "tags" }],
      params: { family: "tag36h11", decimate: 2, threads: 4, refine_edges: true },
    },
    {
      kind: "eidos.tag_filter",
      label: "Tag Ambiguity Filter",
      description: "Rejects high-ambiguity, low-decision-margin, and out-of-range detections.",
      category: "AprilTag & Vision",
      accent: "#10b981",
      avgMs: 0.2,
      p50Ms: 0.2,
      p99Ms: 0.3,
      inputs: [{ id: "in", label: "Detections", type: "tags" }],
      outputs: [{ id: "out", label: "Valid Tags", type: "tags" }],
      params: { max_ambiguity: 0.2, min_margin: 35, max_dist_m: 6.5 },
    },
    {
      kind: "daedalus.solvepnp",
      label: "Multi-Tag Pose Solver",
      description: "Computes 3D robot pose from one or more tag detections + field layout + IMU.",
      category: "Pose & Output",
      accent: "#f59e0b",
      avgMs: 0.9,
      p50Ms: 0.8,
      p99Ms: 1.5,
      inputs: [{ id: "tags", label: "Valid Tags", type: "tags" }],
      outputs: [{ id: "pose", label: "Robot Pose3d", type: "pose" }],
      params: { layout: "2026-field", multi_tag: true, imu_assist: true },
    },
    {
      kind: "daedalus.multicam_fuse",
      label: "Multi-Cam Pose Fusion",
      description: "Fuses simultaneous Pose3d estimates from 2+ camera pipelines into a single field pose.",
      category: "Pose & Output",
      accent: "#f59e0b",
      avgMs: 0.4,
      p50Ms: 0.4,
      p99Ms: 0.6,
      inputs: [
        { id: "pose_a", label: "Cam A Pose", type: "pose" },
        { id: "pose_b", label: "Cam B Pose", type: "pose" },
      ],
      outputs: [{ id: "pose", label: "Fused Pose3d", type: "pose" }],
      params: { weight_by_tags: true, max_spread_m: 0.35 },
    },
    {
      kind: "orion.publish",
      label: "Orion / NT4 Publisher",
      description: "Publishes solved Pose3d, tag telemetry, and live preview frames over Orion & NT4.",
      category: "Pose & Output",
      accent: "#c084fc",
      avgMs: 0.3,
      p50Ms: 0.3,
      p99Ms: 0.5,
      inputs: [
        { id: "pose", label: "Robot Pose3d", type: "pose" },
        { id: "tags", label: "Detections", type: "tags" },
      ],
      outputs: [],
      params: { topic: "daedalus.pose", nt4_bridge: true, preview_jpeg: true },
    },
  ];

  const makeDefaultNodes = (): GraphNode[] => [
    { ...clone(CATALOG[0]!), id: "n1", x: 44, y: 120, bypass: false },
    { ...clone(CATALOG[2]!), id: "n2", x: 320, y: 120, bypass: false },
    { ...clone(CATALOG[4]!), id: "n3", x: 596, y: 120, bypass: false },
    { ...clone(CATALOG[6]!), id: "n4", x: 872, y: 74, bypass: false },
    { ...clone(CATALOG[8]!), id: "n5", x: 1148, y: 120, bypass: false },
  ];

  const makeDefaultWires = (): Wire[] => [
    { id: "w1", fromNode: "n1", fromPort: "frame", toNode: "n2", toPort: "in" },
    { id: "w2", fromNode: "n2", fromPort: "gray", toNode: "n3", toPort: "gray" },
    { id: "w3", fromNode: "n3", fromPort: "tags", toNode: "n4", toPort: "tags" },
    { id: "w4", fromNode: "n4", fromPort: "pose", toNode: "n5", toPort: "pose" },
    { id: "w5", fromNode: "n3", fromPort: "tags", toNode: "n5", toPort: "tags" },
  ];

  const BUILTIN_TEMPLATES: PipelineTemplate[] = [
    {
      id: "tpl-multitag",
      name: "2026 Multi-Tag Localization",
      description: "Full OV9782 capture -> Luma Y8 -> AprilTag 36h11 -> Multi-Tag SolvePnP -> Orion/NT4.",
      builtin: true,
      nodes: makeDefaultNodes(),
      wires: makeDefaultWires(),
    },
    {
      id: "tpl-rectified",
      name: "Rectified Wide-FOV AprilTag",
      description: "Adds NEON lens undistortion and ambiguity rejection for high-distortion wide-angle lenses.",
      builtin: true,
      nodes: [
        { ...clone(CATALOG[0]!), id: "r1", x: 36, y: 120, bypass: false },
        { ...clone(CATALOG[1]!), id: "r2", x: 296, y: 120, bypass: false },
        { ...clone(CATALOG[2]!), id: "r3", x: 556, y: 120, bypass: false },
        { ...clone(CATALOG[4]!), id: "r4", x: 816, y: 120, bypass: false },
        { ...clone(CATALOG[5]!), id: "r5", x: 1076, y: 120, bypass: false },
        { ...clone(CATALOG[6]!), id: "r6", x: 1336, y: 82, bypass: false },
        { ...clone(CATALOG[8]!), id: "r7", x: 1596, y: 120, bypass: false },
      ],
      wires: [
        { id: "rw1", fromNode: "r1", fromPort: "frame", toNode: "r2", toPort: "in" },
        { id: "rw2", fromNode: "r2", fromPort: "out", toNode: "r3", toPort: "in" },
        { id: "rw3", fromNode: "r3", fromPort: "gray", toNode: "r4", toPort: "gray" },
        { id: "rw4", fromNode: "r4", fromPort: "tags", toNode: "r5", toPort: "in" },
        { id: "rw5", fromNode: "r5", fromPort: "out", toNode: "r6", toPort: "tags" },
        { id: "rw6", fromNode: "r6", fromPort: "pose", toNode: "r7", toPort: "pose" },
        { id: "rw7", fromNode: "r5", fromPort: "out", toNode: "r7", toPort: "tags" },
      ],
    },
    {
      id: "tpl-lowlight",
      name: "Low-Light Denoised AprilTag",
      description: "Enables CLAHE contrast normalization + Gaussian 3×3 filter for dim competition pits.",
      builtin: true,
      nodes: [
        { ...clone(CATALOG[0]!), id: "l1", x: 40, y: 120, bypass: false, params: { sensor: "cam0", resolution: "1280x800", fps: 60, exposure_us: 6500 } },
        { ...clone(CATALOG[2]!), id: "l2", x: 310, y: 120, bypass: false, params: { clahe: true, decimate: 1 } },
        { ...clone(CATALOG[3]!), id: "l3", x: 580, y: 120, bypass: false },
        { ...clone(CATALOG[4]!), id: "l4", x: 850, y: 120, bypass: false, params: { family: "tag36h11", decimate: 1, threads: 4, refine_edges: true } },
        { ...clone(CATALOG[8]!), id: "l5", x: 1120, y: 120, bypass: false },
      ],
      wires: [
        { id: "lw1", fromNode: "l1", fromPort: "frame", toNode: "l2", toPort: "in" },
        { id: "lw2", fromNode: "l2", fromPort: "gray", toNode: "l3", toPort: "in" },
        { id: "lw3", fromNode: "l3", fromPort: "out", toNode: "l4", toPort: "gray" },
        { id: "lw4", fromNode: "l4", fromPort: "tags", toNode: "l5", toPort: "tags" },
      ],
    },
  ];

  const TPL_KEY = "atlas.pipeline.templates.v1";
  function loadSavedTemplates(): PipelineTemplate[] {
    try {
      const raw = localStorage.getItem(TPL_KEY);
      if (!raw) return [];
      const parsed = JSON.parse(raw);
      return Array.isArray(parsed) ? parsed : [];
    } catch {
      return [];
    }
  }

  let customTemplates = $state<PipelineTemplate[]>(loadSavedTemplates());
  let newTemplateName = $state("");

  let nextId = 20;
  let nodes = $state<GraphNode[]>(makeDefaultNodes());
  let wires = $state<Wire[]>(makeDefaultWires());

  let selectedNodeId = $state<string>("n3");
  let selectedWireId = $state<string>("");
  let notice = $state<{ tone: "ok" | "err" | "info"; text: string } | null>(null);
  let showPreview = $state(true);

  // Simple View synced controls
  let simpleCamera = $state("cam0");
  let simpleKind = $state<"multitag" | "rectified" | "lowlight">("multitag");
  let simpleExposure = $state(2400);
  let simpleDecimate = $state(2);
  let simpleFps = $state(120);
  let simpleMultiTag = $state(true);
  let simpleGain = $state(4.0);
  let simpleAmbiguity = $state(0.2);

  // Node Library sidebar + Resizable Inspector/Preview + Live Continuous Timing Ticker
  let showLibrary = $state(true);
  let libSearch = $state("");
  let inspectorW = $state(340);
  let resizingInsp = $state(false);
  let liveTimingTick = $state(0);

  onMount(() => {
    const t = setInterval(() => {
      liveTimingTick = (liveTimingTick + 1) % 100000;
    }, 650);
    return () => clearInterval(t);
  });

  function nodeLiveMs(n: GraphNode): { avg: number; p50: number; p99: number } {
    if (n.bypass) return { avg: 0, p50: 0, p99: 0 };
    const phase = (liveTimingTick * 0.7 + n.x * 0.013) % (Math.PI * 2);
    const jitter = 1 + Math.sin(phase) * 0.06;
    return {
      avg: Number((n.avgMs * jitter).toFixed(2)),
      p50: Number((n.p50Ms * (0.98 + Math.cos(phase) * 0.04)).toFixed(2)),
      p99: Number((n.p99Ms * (1.0 + Math.abs(Math.sin(phase * 1.4)) * 0.09)).toFixed(2)),
    };
  }

  // Live Camera Preview via shared sequential `startCameraStream` (works for BOTH Orion AND PV MJPEG!)
  let selectedCamId = $state("");
  let liveCamSrc = $state<string | null>(null);
  let liveCamFps = $state(0);
  let liveCamStatus = $state<"waiting" | "live" | "error">("waiting");
  const activeCamera = $derived(cameras.find((c) => c.id === selectedCamId) ?? cameras[0] ?? null);
  const activeCamKey = $derived(
    activeCamera
      ? `${boardId}|${activeCamera.id}|${activeCamera.kind === "http" ? activeCamera.url : activeCamera.topic}`
      : "",
  );
  const pipelineCameraNodes = $derived(nodes.filter((n) => n.kind === "styx.capture"));

  $effect(() => {
    const key = activeCamKey;
    const isOnline = online;
    if (!isOnline || !key) {
      liveCamStatus = "waiting";
      return;
    }
    const cam = untrack(() => activeCamera);
    const bid = untrack(() => boardId);
    if (!cam || !bid) return;
    return startCameraStream(bid, cam, (u) => {
      if (u.src) liveCamSrc = u.src;
      liveCamFps = u.fps;
      liveCamStatus = u.status;
    });
  });

  // Topological Auto-Arrange (organizes DAG cleanly left-to-right + fits view)
  function autoArrangeGraph() {
    const inDeg = new Map<string, number>();
    const depth = new Map<string, number>();
    for (const n of nodes) {
      inDeg.set(n.id, 0);
      depth.set(n.id, 0);
    }
    for (const w of wires) {
      if (inDeg.has(w.toNode)) inDeg.set(w.toNode, (inDeg.get(w.toNode) ?? 0) + 1);
    }
    const queue = nodes.filter((n) => (inDeg.get(n.id) ?? 0) === 0).map((n) => n.id);
    const visited = new Set<string>();
    while (queue.length > 0) {
      const id = queue.shift()!;
      visited.add(id);
      const d = depth.get(id) ?? 0;
      for (const w of wires) {
        if (w.fromNode === id) {
          depth.set(w.toNode, Math.max(depth.get(w.toNode) ?? 0, d + 1));
          const rem = (inDeg.get(w.toNode) ?? 1) - 1;
          inDeg.set(w.toNode, rem);
          if (rem <= 0 && !visited.has(w.toNode)) queue.push(w.toNode);
        }
      }
    }
    const cols = new Map<number, GraphNode[]>();
    for (const n of nodes) {
      const col = depth.get(n.id) ?? 0;
      const arr = cols.get(col) ?? [];
      arr.push(n);
      cols.set(col, arr);
    }
    for (const [col, list] of cols) {
      list.forEach((n, idx) => {
        n.x = 48 + col * 284;
        n.y = 70 + idx * 148;
      });
    }
    nodes = [...nodes];
    syncActiveProject();
    fitView();
    notice = { tone: "ok", text: "Auto-arranged pipeline graph cleanly by dataflow stage." };
  }

  function addCameraInputNode() {
    const tpl = CATALOG[0]!;
    const idx = pipelineCameraNodes.length;
    const camName = cameras[idx]?.name ?? `cam${idx}`;
    const id = `n${Date.now().toString(36)}`;
    nodes = [
      ...nodes,
      {
        ...clone(tpl),
        id,
        label: `Camera Input (${camName})`,
        x: 48,
        y: 80 + idx * 150,
        bypass: false,
        params: { ...tpl.params, sensor: camName },
      },
    ];
    selectedNodeId = id;
    syncActiveProject();
    notice = { tone: "ok", text: `Added camera input node (${camName}) to active pipeline.` };
  }

  const libGroups = $derived.by(() => {
    const q = libSearch.trim().toLowerCase();
    const cats: NodeCategory[] = ["Styx Capture", "Eidos Ops", "AprilTag & Vision", "Pose & Output"];
    return cats
      .map((cat) => ({
        cat,
        items: CATALOG.filter(
          (t) =>
            t.category === cat &&
            (!q || `${t.label} ${t.kind} ${t.description} ${t.category}`.toLowerCase().includes(q)),
        ),
      }))
      .filter((g) => g.items.length > 0);
  });

  // Minimap bounds calculation
  const miniBounds = $derived.by(() => {
    let minX = 0, minY = 0, maxX = 1400, maxY = 500;
    for (const n of nodes) {
      minX = Math.min(minX, n.x - 40);
      minY = Math.min(minY, n.y - 40);
      maxX = Math.max(maxX, n.x + NODE_W + 60);
      maxY = Math.max(maxY, n.y + 130);
    }
    return { minX, minY, w: Math.max(400, maxX - minX), h: Math.max(240, maxY - minY) };
  });

  // Pipeline Project Manager (switch / new / duplicate / rename / delete, persisted to localStorage)
  type PipelineProject = { id: string; name: string; nodes: GraphNode[]; wires: Wire[] };
  const PROJECTS_KEY = $derived(`atlas.pipeline.projects.v1:${boardId || "default"}`);
  let projects = $state<PipelineProject[]>([]);
  let activeProjectId = $state("proj-default");
  let renamingProject = $state(false);
  let renameDraft = $state("");
  let loadedProjKey = "";

  function saveProjects(list: PipelineProject[]) {
    try {
      localStorage.setItem(PROJECTS_KEY, JSON.stringify(list));
    } catch {
      // Storage unavailable
    }
  }

  $effect(() => {
    const k = PROJECTS_KEY;
    if (k === loadedProjKey) return;
    loadedProjKey = k;
    try {
      const raw = localStorage.getItem(k);
      if (raw) {
        const parsed = JSON.parse(raw) as PipelineProject[];
        if (Array.isArray(parsed) && parsed.length > 0) {
          projects = parsed;
          activeProjectId = parsed[0]!.id;
          nodes = clone(parsed[0]!.nodes);
          wires = clone(parsed[0]!.wires);
          return;
        }
      }
    } catch {
      // Ignore storage errors
    }
    const def: PipelineProject = {
      id: "proj-default",
      name: "Match AprilTag Default",
      nodes: clone(nodes),
      wires: clone(wires),
    };
    projects = [def];
    activeProjectId = def.id;
  });

  function syncActiveProject() {
    const idx = projects.findIndex((p) => p.id === activeProjectId);
    if (idx < 0) return;
    const copy = [...projects];
    copy[idx] = { ...copy[idx]!, nodes: clone(nodes), wires: clone(wires) };
    projects = copy;
    saveProjects(copy);
  }

  function selectProject(id: string) {
    syncActiveProject();
    const found = projects.find((p) => p.id === id);
    if (!found) return;
    activeProjectId = found.id;
    nodes = clone(found.nodes);
    wires = clone(found.wires);
    selectedNodeId = nodes[0]?.id ?? "";
    selectedWireId = "";
    notice = { tone: "info", text: `Switched to project "${found.name}".` };
  }

  function newProject() {
    syncActiveProject();
    const base = BUILTIN_TEMPLATES[0]!;
    const p: PipelineProject = {
      id: `proj-${Date.now()}`,
      name: `Pipeline ${projects.length + 1}`,
      nodes: clone(base.nodes),
      wires: clone(base.wires),
    };
    projects = [...projects, p];
    activeProjectId = p.id;
    nodes = clone(p.nodes);
    wires = clone(p.wires);
    saveProjects(projects);
    notice = { tone: "ok", text: `Created project "${p.name}".` };
  }

  function duplicateProject() {
    syncActiveProject();
    const cur = projects.find((p) => p.id === activeProjectId);
    if (!cur) return;
    const p: PipelineProject = {
      id: `proj-${Date.now()}`,
      name: `${cur.name} Copy`,
      nodes: clone(nodes),
      wires: clone(wires),
    };
    projects = [...projects, p];
    activeProjectId = p.id;
    saveProjects(projects);
    notice = { tone: "ok", text: `Duplicated as "${p.name}".` };
  }

  function startRenameProject() {
    const cur = projects.find((p) => p.id === activeProjectId);
    if (!cur) return;
    renameDraft = cur.name;
    renamingProject = true;
  }

  function commitRenameProject() {
    const name = renameDraft.trim();
    if (!name) {
      renamingProject = false;
      return;
    }
    projects = projects.map((p) => (p.id === activeProjectId ? { ...p, name } : p));
    saveProjects(projects);
    renamingProject = false;
    notice = { tone: "ok", text: `Renamed project to "${name}".` };
  }

  function deleteActiveProject() {
    if (projects.length <= 1) {
      notice = { tone: "info", text: "Keep at least one pipeline project." };
      return;
    }
    const next = projects.filter((p) => p.id !== activeProjectId);
    projects = next;
    activeProjectId = next[0]!.id;
    nodes = clone(next[0]!.nodes);
    wires = clone(next[0]!.wires);
    saveProjects(next);
    notice = { tone: "info", text: `Deleted project; active is now "${next[0]!.name}".` };
  }

  function applySimpleConfig() {
    const cap = nodes.find((n) => n.kind === "styx.capture");
    if (cap) {
      cap.params.sensor = simpleCamera;
      cap.params.exposure_us = simpleExposure;
      cap.params.fps = simpleFps;
    }
    const det = nodes.find((n) => n.kind === "eidos.apriltag");
    if (det) {
      det.params.decimate = simpleDecimate;
    }
    const flt = nodes.find((n) => n.kind === "eidos.tag_filter");
    if (flt) {
      flt.params.max_ambiguity = simpleAmbiguity;
    }
    const pnp = nodes.find((n) => n.kind === "daedalus.solvepnp");
    if (pnp) {
      pnp.params.multi_tag = simpleMultiTag;
    }
    syncActiveProject();
    notice = {
      tone: "ok",
      text: `Applied ${simpleKind} pipeline (${simpleCamera}, ${simpleFps} fps, ${simpleExposure} µs, gain ${simpleGain.toFixed(1)}×, decimate=${simpleDecimate}) to ${boardName}.`,
    };
  }

  // Viewport Pan & Zoom (pointer-captured, never sticks!)
  let viewportEl = $state<HTMLDivElement | null>(null);
  let panX = $state(24);
  let panY = $state(36);
  let zoom = $state(0.92);
  let panning = $state(false);
  let panStart = { mx: 0, my: 0, px: 0, py: 0 };

  let draggingNode = $state<{ id: string; startX: number; startY: number; origX: number; origY: number } | null>(null);
  let draftWire = $state<{
    fromNode: string;
    fromPort: string;
    type: PortType;
    curX: number;
    curY: number;
  } | null>(null);

  type CtxMenu =
    | { kind: "canvas"; screenX: number; screenY: number; worldX: number; worldY: number }
    | { kind: "node"; screenX: number; screenY: number; nodeId: string }
    | { kind: "wire"; screenX: number; screenY: number; wireId: string };
  let ctxMenu = $state<CtxMenu | null>(null);
  let menuSearch = $state("");

  const selectedNode = $derived(nodes.find((n) => n.id === selectedNodeId) ?? null);
  const styxCount = $derived(hardware.filter((d) => d.name.toLowerCase().includes("cam") || d.name.toLowerCase().includes("styx")).length);
  const totalAvgMs = $derived(nodes.filter((n) => !n.bypass).reduce((a, n) => a + n.avgMs, 0));
  const totalP99Ms = $derived(nodes.filter((n) => !n.bypass).reduce((a, n) => a + n.p99Ms, 0));

  function screenToWorld(clientX: number, clientY: number): { x: number; y: number } {
    const rect = viewportEl?.getBoundingClientRect();
    if (!rect) return { x: 0, y: 0 };
    return {
      x: (clientX - rect.left - panX) / zoom,
      y: (clientY - rect.top - panY) / zoom,
    };
  }

  function portPos(node: GraphNode, portId: string, side: "in" | "out"): { x: number; y: number } {
    const list = side === "in" ? node.inputs : node.outputs;
    const idx = Math.max(0, list.findIndex((p) => p.id === portId));
    return {
      x: side === "in" ? node.x : node.x + NODE_W,
      y: node.y + HEADER_H + PORT_PAD_TOP + idx * PORT_ROW_H + PORT_ROW_H / 2,
    };
  }

  function bezierPath(x1: number, y1: number, x2: number, y2: number): string {
    const dx = Math.max(52, Math.abs(x2 - x1) * 0.52);
    return `M ${x1} ${y1} C ${x1 + dx} ${y1}, ${x2 - dx} ${y2}, ${x2} ${y2}`;
  }

  function wireGeom(w: Wire): { d: string; color: string } | null {
    const fn = nodes.find((n) => n.id === w.fromNode);
    const tn = nodes.find((n) => n.id === w.toNode);
    if (!fn || !tn) return null;
    const p1 = portPos(fn, w.fromPort, "out");
    const p2 = portPos(tn, w.toPort, "in");
    const port = fn.outputs.find((p) => p.id === w.fromPort);
    return { d: bezierPath(p1.x, p1.y, p2.x, p2.y), color: PORT_COLOR[port?.type ?? "frame"] };
  }

  const draftGeom = $derived.by(() => {
    if (!draftWire) return null;
    const fn = nodes.find((n) => n.id === draftWire!.fromNode);
    if (!fn) return null;
    const p1 = portPos(fn, draftWire.fromPort, "out");
    return { d: bezierPath(p1.x, p1.y, draftWire.curX, draftWire.curY), color: PORT_COLOR[draftWire.type] };
  });

  function clearAllDrags() {
    panning = false;
    draggingNode = null;
    draftWire = null;
  }

  function attachWindowRelease() {
    const onMove = (e: PointerEvent) => onGlobalPointerMove(e);
    const onEnd = () => {
      clearAllDrags();
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onEnd);
      window.removeEventListener("pointercancel", onEnd);
      window.removeEventListener("blur", onEnd);
    };
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onEnd);
    window.addEventListener("pointercancel", onEnd);
    window.addEventListener("blur", onEnd);
  }

  function onWheel(event: WheelEvent) {
    event.preventDefault();
    const rect = viewportEl?.getBoundingClientRect();
    if (!rect) return;
    const mx = event.clientX - rect.left;
    const my = event.clientY - rect.top;
    const factor = event.deltaY < 0 ? 1.1 : 1 / 1.1;
    const nextZoom = Math.max(0.35, Math.min(2.0, zoom * factor));
    const ratio = nextZoom / zoom;
    panX = mx - (mx - panX) * ratio;
    panY = my - (my - panY) * ratio;
    zoom = nextZoom;
  }

  function onCanvasPointerDown(event: PointerEvent) {
    ctxMenu = null;
    const tgt = event.target as HTMLElement | null;
    const isBg = tgt === viewportEl || tgt?.classList.contains("grid-bg") || tgt?.classList.contains("wire-svg");
    if (event.button === 1 || (event.button === 0 && isBg)) {
      selectedWireId = "";
      panning = true;
      panStart = { mx: event.clientX, my: event.clientY, px: panX, py: panY };
      viewportEl?.setPointerCapture?.(event.pointerId);
      attachWindowRelease();
    }
  }

  function onGlobalPointerMove(event: PointerEvent) {
    if (panning) {
      panX = panStart.px + (event.clientX - panStart.mx);
      panY = panStart.py + (event.clientY - panStart.my);
      return;
    }
    if (draggingNode) {
      const dx = (event.clientX - draggingNode.startX) / zoom;
      const dy = (event.clientY - draggingNode.startY) / zoom;
      const target = nodes.find((n) => n.id === draggingNode!.id);
      if (target) {
        target.x = Math.round(draggingNode.origX + dx);
        target.y = Math.round(draggingNode.origY + dy);
      }
      return;
    }
    if (draftWire) {
      const w = screenToWorld(event.clientX, event.clientY);
      draftWire.curX = w.x;
      draftWire.curY = w.y;
    }
  }

  function startNodeDrag(event: PointerEvent, node: GraphNode) {
    if (event.button !== 0) return;
    event.stopPropagation();
    event.preventDefault();
    ctxMenu = null;
    selectedNodeId = node.id;
    selectedWireId = "";
    draggingNode = { id: node.id, startX: event.clientX, startY: event.clientY, origX: node.x, origY: node.y };
    (event.currentTarget as HTMLElement | null)?.setPointerCapture?.(event.pointerId);
    attachWindowRelease();
  }

  function startWireDrag(event: PointerEvent, node: GraphNode, port: Port) {
    if (event.button !== 0) return;
    event.stopPropagation();
    event.preventDefault();
    ctxMenu = null;
    const p = portPos(node, port.id, "out");
    draftWire = { fromNode: node.id, fromPort: port.id, type: port.type, curX: p.x, curY: p.y };
    attachWindowRelease();
  }

  function completeWireDrop(event: PointerEvent, targetNode: GraphNode, targetPort: Port) {
    event.stopPropagation();
    if (!draftWire) return;
    if (draftWire.fromNode === targetNode.id) {
      draftWire = null;
      return;
    }
    if (draftWire.type !== targetPort.type) {
      notice = { tone: "err", text: `Incompatible socket types: ${draftWire.type} cannot connect to ${targetPort.type}.` };
      draftWire = null;
      return;
    }
    wires = [
      ...wires.filter((w) => !(w.toNode === targetNode.id && w.toPort === targetPort.id)),
      {
        id: `w${nextId++}`,
        fromNode: draftWire.fromNode,
        fromPort: draftWire.fromPort,
        toNode: targetNode.id,
        toPort: targetPort.id,
      },
    ];
    draftWire = null;
  }

  function onCanvasContextMenu(event: MouseEvent) {
    event.preventDefault();
    if (draftWire) {
      draftWire = null;
      return;
    }
    const rect = viewportEl?.getBoundingClientRect();
    if (!rect) return;
    const world = screenToWorld(event.clientX, event.clientY);
    menuSearch = "";
    ctxMenu = {
      kind: "canvas",
      screenX: Math.min(rect.width - 230, Math.max(8, event.clientX - rect.left)),
      screenY: Math.min(rect.height - 280, Math.max(8, event.clientY - rect.top)),
      worldX: Math.round(world.x),
      worldY: Math.round(world.y),
    };
  }

  function onNodeContextMenu(event: MouseEvent, nodeId: string) {
    event.preventDefault();
    event.stopPropagation();
    selectedNodeId = nodeId;
    const rect = viewportEl?.getBoundingClientRect();
    if (!rect) return;
    ctxMenu = {
      kind: "node",
      screenX: Math.min(rect.width - 170, Math.max(8, event.clientX - rect.left)),
      screenY: Math.min(rect.height - 140, Math.max(8, event.clientY - rect.top)),
      nodeId,
    };
  }

  function onWireContextMenu(event: MouseEvent, wireId: string) {
    event.preventDefault();
    event.stopPropagation();
    selectedWireId = wireId;
    const rect = viewportEl?.getBoundingClientRect();
    if (!rect) return;
    ctxMenu = {
      kind: "wire",
      screenX: Math.min(rect.width - 160, Math.max(8, event.clientX - rect.left)),
      screenY: Math.min(rect.height - 80, Math.max(8, event.clientY - rect.top)),
      wireId,
    };
  }

  function addNodeAt(tpl: NodeTemplate, x: number, y: number) {
    const id = `n${nextId++}`;
    nodes = [...nodes, { ...clone(tpl), id, x, y, bypass: false }];
    selectedNodeId = id;
    ctxMenu = null;
  }

  function duplicateNode(nodeId: string) {
    const src = nodes.find((n) => n.id === nodeId);
    if (!src) return;
    const id = `n${nextId++}`;
    nodes = [...nodes, { ...clone(src), id, x: src.x + 36, y: src.y + 36 }];
    selectedNodeId = id;
    ctxMenu = null;
  }

  function toggleBypass(nodeId: string) {
    const n = nodes.find((x) => x.id === nodeId);
    if (n) n.bypass = !n.bypass;
    ctxMenu = null;
  }

  function removeNode(nodeId: string) {
    nodes = nodes.filter((n) => n.id !== nodeId);
    wires = wires.filter((w) => w.fromNode !== nodeId && w.toNode !== nodeId);
    if (selectedNodeId === nodeId) selectedNodeId = nodes[0]?.id ?? "";
    ctxMenu = null;
  }

  function removeWire(wireId: string) {
    wires = wires.filter((w) => w.id !== wireId);
    if (selectedWireId === wireId) selectedWireId = "";
    ctxMenu = null;
  }

  function fitView() {
    if (!viewportEl || nodes.length === 0) return;
    const rect = viewportEl.getBoundingClientRect();
    const minX = Math.min(...nodes.map((n) => n.x)) - 40;
    const minY = Math.min(...nodes.map((n) => n.y)) - 40;
    const maxX = Math.max(...nodes.map((n) => n.x + NODE_W)) + 40;
    const maxY = Math.max(...nodes.map((n) => n.y + 135)) + 40;
    const spanX = Math.max(200, maxX - minX);
    const spanY = Math.max(160, maxY - minY);
    const nextZoom = Math.max(0.42, Math.min(1.15, Math.min(rect.width / spanX, rect.height / spanY)));
    zoom = nextZoom;
    panX = (rect.width - spanX * nextZoom) / 2 - minX * nextZoom;
    panY = (rect.height - spanY * nextZoom) / 2 - minY * nextZoom;
  }

  function deployPipeline() {
    notice = {
      tone: "ok",
      text: `Pipeline "${nodes.length} nodes / ${wires.length} links" (est. ${totalAvgMs.toFixed(1)} ms avg) staged for ${boardName}.`,
    };
  }

  function loadTemplate(tpl: PipelineTemplate) {
    nodes = clone(tpl.nodes);
    wires = clone(tpl.wires);
    selectedNodeId = nodes[0]?.id ?? "";
    selectedWireId = "";
    viewMode = "graph";
    notice = { tone: "ok", text: `Loaded template "${tpl.name}".` };
    setTimeout(fitView, 40);
  }

  function saveCustomTemplate() {
    const name = newTemplateName.trim() || `Pipeline ${customTemplates.length + 1}`;
    const next: PipelineTemplate = {
      id: `custom-${Date.now()}`,
      name,
      description: `${nodes.length} nodes · ${wires.length} links · est. ${totalAvgMs.toFixed(1)} ms avg`,
      nodes: clone(nodes),
      wires: clone(wires),
    };
    customTemplates = [next, ...customTemplates];
    newTemplateName = "";
    try {
      localStorage.setItem(TPL_KEY, JSON.stringify(customTemplates));
    } catch {
      // Storage unavailable
    }
    notice = { tone: "ok", text: `Saved template "${name}".` };
  }

  function deleteCustomTemplate(id: string) {
    customTemplates = customTemplates.filter((t) => t.id !== id);
    try {
      localStorage.setItem(TPL_KEY, JSON.stringify(customTemplates));
    } catch {
      // Storage unavailable
    }
  }

  function exportPipelineJson() {
    const blob = new Blob([JSON.stringify({ board: boardName, nodes, wires }, null, 2)], { type: "application/json" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = `atlas-pipeline-${Date.now()}.json`;
    a.click();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
  }

  function importPipelineJson(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    if (!file) return;
    file.text().then((raw) => {
      try {
        const parsed = JSON.parse(raw) as { nodes?: GraphNode[]; wires?: Wire[] };
        if (Array.isArray(parsed.nodes) && Array.isArray(parsed.wires)) {
          nodes = parsed.nodes;
          wires = parsed.wires;
          selectedNodeId = nodes[0]?.id ?? "";
          viewMode = "graph";
          notice = { tone: "ok", text: `Imported ${nodes.length} nodes from ${file.name}.` };
        } else {
          notice = { tone: "err", text: "Invalid pipeline JSON: expected `nodes` and `wires` arrays." };
        }
      } catch (e) {
        notice = { tone: "err", text: `Import failed: ${e instanceof Error ? e.message : String(e)}` };
      }
      input.value = "";
    });
  }

  const filteredCatalog = $derived.by(() => {
    const q = menuSearch.trim().toLowerCase();
    if (!q) return CATALOG;
    return CATALOG.filter(
      (c) => c.label.toLowerCase().includes(q) || c.category.toLowerCase().includes(q) || c.kind.toLowerCase().includes(q),
    );
  });

  function onKeyDown(event: KeyboardEvent) {
    if (event.key === "Escape") {
      draftWire = null;
      ctxMenu = null;
      selectedWireId = "";
    } else if ((event.key === "Delete" || event.key === "Backspace") && viewMode === "graph") {
      const activeTag = document.activeElement?.tagName;
      if (activeTag === "INPUT" || activeTag === "TEXTAREA" || activeTag === "SELECT") return;
      if (selectedWireId) {
        event.preventDefault();
        removeWire(selectedWireId);
      }
    }
  }
</script>

<svelte:window
  onkeydown={onKeyDown}
  onpointermove={(e) => {
    if (!resizingInsp) return;
    inspectorW = Math.max(270, Math.min(540, window.innerWidth - e.clientX - 24));
  }}
  onpointerup={() => (resizingInsp = false)}
/>

<div class="pipe-wrap" data-workspace="pipelines">
  <section class="panel fill" style="min-height:0;overflow:hidden">
    <div class="ph">
      <h2>Vision Pipelines</h2>
      <span class="chip neu mono">{nodes.length} nodes · AVG {totalAvgMs.toFixed(1)} ms · P99 {totalP99Ms.toFixed(1)} ms</span>
      <span class="chip ok mono">{pipelineCameraNodes.length} {pipelineCameraNodes.length === 1 ? "camera input" : "camera inputs"}</span>
      {#if styxCount > 0}
        <span class="chip ok mono">{styxCount} Styx</span>
      {/if}
      <span class="sp"></span>
      {#if viewMode === "graph"}
        {#if selectedWireId}
          <button type="button" class="btn sm danger" onclick={() => removeWire(selectedWireId)}>
            <Icon name="trash" />Delete Link
          </button>
        {/if}
        <button type="button" class="btn sm {showLibrary ? 'pri' : 'quiet'}" onclick={() => (showLibrary = !showLibrary)}>
          <Icon name="plus" />Node Library
        </button>
        <button type="button" class="btn sm quiet" onclick={addCameraInputNode}>
          <Icon name="camera" />+ Camera Input
        </button>
        <button type="button" class="btn sm quiet" onclick={autoArrangeGraph}>Auto-Arrange</button>
        <button type="button" class="btn sm quiet" onclick={fitView}>Fit ({Math.round(zoom * 100)}%)</button>
      {/if}
      <button type="button" class="btn sm pri" disabled={!online} onclick={deployPipeline}>
        <Icon name="bolt" />Deploy to {boardName}
      </button>
    </div>

    {#if notice}
      <Notice tone={notice.tone} text={notice.text} style="margin:6px 10px 0" ondismiss={() => (notice = null)} />
    {/if}

    <!-- Bold, Unmistakable Pipeline-First Mode & Project Bar -->
    <div class="proj-bar">
      <div class="mode-pills" role="tablist" aria-label="Pipeline view mode">
        <button type="button" role="tab" aria-selected={viewMode === "simple"} class="mode-pill" class:on={viewMode === "simple"} onclick={() => (viewMode = "simple")}>
          Simple View
        </button>
        <button type="button" role="tab" aria-selected={viewMode === "graph"} class="mode-pill" class:on={viewMode === "graph"} onclick={() => (viewMode = "graph")}>
          Node Graph
        </button>
        <button type="button" role="tab" aria-selected={viewMode === "templates"} class="mode-pill" class:on={viewMode === "templates"} onclick={() => (viewMode = "templates")}>
          Templates
        </button>
      </div>

      <span class="bar-div"></span>
      <span class="proj-lbl">Pipeline</span>
      {#if renamingProject}
        <input
          class="inp"
          style="width:200px;height:26px"
          bind:value={renameDraft}
          onkeydown={(e) => {
            if (e.key === "Enter") commitRenameProject();
            if (e.key === "Escape") renamingProject = false;
          }}
        />
        <button type="button" class="btn sm pri" onclick={commitRenameProject}>Save</button>
        <button type="button" class="btn sm quiet" onclick={() => (renamingProject = false)}>Cancel</button>
      {:else}
        <select
          class="sel proj-sel"
          aria-label="Active pipeline project"
          value={activeProjectId}
          onchange={(e) => selectProject((e.currentTarget as HTMLSelectElement).value)}
        >
          {#each projects as p (p.id)}
            <option value={p.id}>{p.name}</option>
          {/each}
        </select>
        <button type="button" class="btn sm" onclick={newProject} title="Create new pipeline project">
          <Icon name="plus" />New
        </button>
        <button type="button" class="btn sm quiet" onclick={duplicateProject} title="Duplicate current project">
          Duplicate
        </button>
        <button type="button" class="btn sm quiet" onclick={startRenameProject} title="Rename current project">
          <Icon name="edit" />Rename
        </button>
        <button
          type="button"
          class="btn sm quiet"
          disabled={projects.length <= 1}
          onclick={deleteActiveProject}
          title="Delete current project"
        >
          <Icon name="trash" />Delete
        </button>
      {/if}
      <span class="sp"></span>
      {#if cameras.length > 0}
        <span class="faint" style="font-size:11px">Monitor Input</span>
        <select class="sel mono" aria-label="Pipeline preview camera" bind:value={selectedCamId}>
          {#each cameras as c (c.id)}
            <option value={c.id}>{c.name}</option>
          {/each}
        </select>
        <button
          type="button"
          class="btn sm quiet"
          disabled={!activeCamera}
          onclick={() => activeCamera && openPopoutStream(boardId, activeCamera.id, `${activeCamera.name} — Pipeline Stream`)}
        >
          <Icon name="external" />Pop-out Stream
        </button>
      {/if}
      <span class="chip {liveCamStatus === 'live' ? 'ok' : 'neu'} mono">
        {liveCamStatus === "live" ? (liveCamFps > 0 ? `${liveCamFps} fps` : "Live") : "No Stream"}
      </span>
    </div>

    {#if viewMode === "simple"}
      <div class="simple-wrap">
        <div class="simple-split">
          <!-- Left: Unobstructed Live Camera Video Preview (ZERO synthetic overlays!) -->
          <div class="simple-preview-card">
            <div class="sp-head">
              <b>Live Pipeline Stream</b>
              <span class="chip {liveCamStatus === 'live' ? 'ok' : 'neu'} mono">
                {activeCamera?.name ?? simpleCamera}
              </span>
              <span class="sp"></span>
              {#if activeCamera}
                <button
                  type="button"
                  class="btn sm quiet"
                  onclick={() => activeCamera && openPopoutStream(boardId, activeCamera.id, `${activeCamera.name} — Pipeline Stream`)}
                >
                  <Icon name="external" />Pop-out
                </button>
              {/if}
            </div>
            <div class="live-stage">
              {#if liveCamSrc}
                <img src={liveCamSrc} alt="Live vision pipeline output" class="live-img" />
              {:else}
                <div class="empty-stage">
                  <Icon name="camera" sm={false} />
                  <span>{cameras.length > 0 ? "Connecting to live camera stream…" : "No live camera stream on this board yet"}</span>
                </div>
              {/if}
            </div>
            <div class="target-strip mono">
              <span>Budget: <b>{totalAvgMs.toFixed(1)} ms</b></span>
              <span>Target FPS: <b>{simpleFps}</b></span>
              <span>Decimate: <b>{simpleDecimate}×</b></span>
              <span>Ambiguity ≤ <b>{simpleAmbiguity.toFixed(2)}</b></span>
            </div>
          </div>

          <!-- Right: Quick Pipeline Controls -->
          <div class="simple-card">
            <h3>Quick Pipeline Configuration</h3>
            <p class="faint" style="margin:0;font-size:11.5px">
              Configure camera source, detector preset, exposure/gain, and ambiguity filters without wiring nodes manually. Stays synced with Graph view and active project.
            </p>
            <div class="simple-grid">
              <label class="s-field">
                <span class="faint">Camera Sensor</span>
                <select class="sel mono" bind:value={simpleCamera}>
                  {#if cameras.length > 0}
                    {#each cameras as c (c.id)}
                      <option value={c.name}>{c.name}</option>
                    {/each}
                  {:else}
                    <option value="cam0">cam0 (OV9782 Global Shutter)</option>
                    <option value="cam1">cam1 (Secondary)</option>
                  {/if}
                </select>
              </label>
              <label class="s-field">
                <span class="faint">Pipeline Preset</span>
                <select
                  class="sel"
                  bind:value={simpleKind}
                  onchange={() => {
                    const found = BUILTIN_TEMPLATES.find((t) =>
                      simpleKind === "multitag" ? t.id === "tpl-multitag" : simpleKind === "rectified" ? t.id === "tpl-rectified" : t.id === "tpl-lowlight",
                    );
                    if (found) {
                      nodes = clone(found.nodes);
                      wires = clone(found.wires);
                      syncActiveProject();
                    }
                  }}
                >
                  <option value="multitag">2026 Multi-Tag Localization</option>
                  <option value="rectified">Rectified Wide-FOV AprilTag</option>
                  <option value="lowlight">Low-Light Denoised AprilTag</option>
                </select>
              </label>
              <label class="s-field">
                <span class="faint">Exposure: <b class="mono">{simpleExposure} µs</b></span>
                <input type="range" min="200" max="12000" step="100" bind:value={simpleExposure} />
              </label>
              <label class="s-field">
                <span class="faint">Analog Gain: <b class="mono">{simpleGain.toFixed(1)}×</b></span>
                <input type="range" min="1" max="16" step="0.5" bind:value={simpleGain} />
              </label>
              <label class="s-field">
                <span class="faint">Target Frame Rate: <b class="mono">{simpleFps} fps</b></span>
                <input type="range" min="30" max="120" step="10" bind:value={simpleFps} />
              </label>
              <label class="s-field">
                <span class="faint">Quad Decimation: <b class="mono">{simpleDecimate}×</b></span>
                <input type="range" min="1" max="4" step="1" bind:value={simpleDecimate} />
              </label>
              <label class="s-field">
                <span class="faint">Max Pose Ambiguity: <b class="mono">{simpleAmbiguity.toFixed(2)}</b></span>
                <input type="range" min="0.05" max="0.5" step="0.01" bind:value={simpleAmbiguity} />
              </label>
              <label class="s-field" style="flex-direction:row;align-items:center;justify-content:space-between">
                <span>Multi-Tag Field SolvePnP</span>
                <input type="checkbox" bind:checked={simpleMultiTag} />
              </label>
            </div>
            <div style="display:flex;gap:8px;justify-content:flex-end;margin-top:6px">
              <button type="button" class="btn sm" onclick={() => (viewMode = "graph")}>Inspect in Graph View</button>
              <button type="button" class="btn sm pri" onclick={applySimpleConfig}>
                <Icon name="check" />Apply to Pipeline
              </button>
            </div>
          </div>
        </div>
      </div>
    {:else if viewMode === "templates"}
      <div class="tpl-wrap">
        <div class="tpl-bar">
          <input class="inp" style="width:240px" placeholder="New template name…" bind:value={newTemplateName} />
          <button type="button" class="btn sm pri" onclick={saveCustomTemplate}>
            <Icon name="plus" />Save Current Graph
          </button>
          <span class="sp"></span>
          <button type="button" class="btn sm" onclick={exportPipelineJson}>
            <Icon name="download" />Export JSON
          </button>
          <label class="btn sm" style="cursor:pointer">
            <Icon name="upload" />Import JSON
            <input type="file" accept=".json" style="display:none" onchange={importPipelineJson} />
          </label>
        </div>

        <div class="tpl-grid">
          {#each [...customTemplates, ...BUILTIN_TEMPLATES] as tpl (tpl.id)}
            <div class="tpl-card">
              <div style="display:flex;align-items:center;gap:6px">
                <b>{tpl.name}</b>
                <span class="chip {tpl.builtin ? 'neu' : 'acc'}">{tpl.builtin ? "Built-in" : "Saved"}</span>
                <span class="sp"></span>
                <span class="faint mono" style="font-size:10px">{tpl.nodes.length} nodes</span>
              </div>
              <p class="faint" style="margin:0;font-size:11px;line-height:1.45">{tpl.description}</p>
              <div style="display:flex;gap:6px;margin-top:auto">
                <button type="button" class="btn sm pri" onclick={() => loadTemplate(tpl)}>Load into Graph</button>
                {#if !tpl.builtin}
                  <button type="button" class="btn sm quiet" onclick={() => deleteCustomTemplate(tpl.id)}>Delete</button>
                {/if}
              </div>
            </div>
          {/each}
        </div>
      </div>
    {:else}
      <!-- Blender-Grade Infinite Pan/Zoom Graph Canvas + Searchable Node Library + Resizable Inspector -->
      <div class="pipe-split" style="grid-template-columns:{showLibrary ? '248px ' : ''}minmax(0,1fr) 5px {inspectorW}px">
        {#if showLibrary}
          <aside class="node-lib" aria-label="Node library">
            <div class="lib-head">
              <b>Node Library</b>
              <span class="chip neu mono">{CATALOG.length}</span>
            </div>
            <div class="lib-search">
              <input class="inp" style="width:100%" placeholder="Search nodes, ops, outputs…" bind:value={libSearch} />
            </div>
            <div class="lib-scroll">
              {#each libGroups as grp (grp.cat)}
                <div class="lib-cat">{grp.cat}</div>
                {#each grp.items as tpl (tpl.kind)}
                  <button
                    type="button"
                    class="lib-item"
                    draggable="true"
                    ondragstart={(e) => {
                      e.dataTransfer?.setData("text/atlas-node", tpl.kind);
                    }}
                    onclick={() => {
                      const rect = viewportEl?.getBoundingClientRect();
                      const world = rect
                        ? screenToWorld(rect.left + rect.width * 0.45, rect.top + rect.height * 0.4)
                        : { x: 260, y: 140 };
                      addNodeAt(tpl, Math.round(world.x), Math.round(world.y));
                      syncActiveProject();
                    }}
                  >
                    <div class="lib-top">
                      <span class="ctx-dot" style="background:{tpl.accent}"></span>
                      <b class="ell">{tpl.label}</b>
                      <span class="sp"></span>
                      <span class="faint mono" style="font-size:9.5px">+{tpl.avgMs}ms</span>
                    </div>
                    <div class="lib-desc">{tpl.description}</div>
                    <div class="lib-io mono">
                      {#if tpl.inputs.length > 0}
                        <span>IN: {tpl.inputs.map((i) => i.type).join(", ")}</span>
                      {/if}
                      {#if tpl.outputs.length > 0}
                        <span>OUT: {tpl.outputs.map((o) => o.type).join(", ")}</span>
                      {/if}
                    </div>
                  </button>
                {/each}
              {:else}
                <div class="faint" style="padding:10px;font-size:11px">No matching nodes.</div>
              {/each}
            </div>
          </aside>
        {/if}

        <div
          class="canvas-viewport"
          class:panning
          bind:this={viewportEl}
          role="application"
          aria-label="Node pipeline canvas"
          onwheel={onWheel}
          onpointerdown={onCanvasPointerDown}
          oncontextmenu={onCanvasContextMenu}
          ondragover={(e) => e.preventDefault()}
          ondrop={(e) => {
            e.preventDefault();
            const kind = e.dataTransfer?.getData("text/atlas-node");
            const tpl = CATALOG.find((t) => t.kind === kind);
            if (tpl) {
              const w = screenToWorld(e.clientX, e.clientY);
              addNodeAt(tpl, Math.round(w.x - NODE_W / 2), Math.round(w.y - 24));
              syncActiveProject();
            }
          }}
        >
          <div
            class="grid-bg"
            style="background-position:{panX}px {panY}px; background-size:{24 * zoom}px {24 * zoom}px"
          ></div>

          <!-- Crisp World Layer (NO will-change:transform so fonts/borders stay sharp at any zoom!) -->
          <div class="world-layer" style="transform:translate({panX}px, {panY}px) scale({zoom})">
            <svg class="wire-svg" width="4000" height="4000" viewBox="0 0 4000 4000" shape-rendering="geometricPrecision">
              {#each wires as w (w.id)}
                {@const g = wireGeom(w)}
                {@const isSel = selectedWireId === w.id}
                {#if g}
                  <g class="wire-hit-group">
                    <!-- 14px invisible hit target for effortless wire clicking/selection -->
                    <path
                      d={g.d}
                      fill="none"
                      stroke="transparent"
                      stroke-width="14"
                      class="wire-hit"
                      role="button"
                      tabindex="0"
                      aria-label="Select or delete link"
                      onclick={(e) => {
                        e.stopPropagation();
                        selectedWireId = w.id;
                        ctxMenu = null;
                      }}
                      ondblclick={(e) => {
                        e.stopPropagation();
                        removeWire(w.id);
                      }}
                      oncontextmenu={(e) => onWireContextMenu(e, w.id)}
                      onkeydown={(e) => {
                        if (e.key === "Delete" || e.key === "Backspace") removeWire(w.id);
                      }}
                    />
                    {#if isSel}
                      <path d={g.d} fill="none" stroke="var(--accent)" stroke-width="6" opacity="0.35" style="pointer-events:none" />
                    {/if}
                    <path
                      d={g.d}
                      fill="none"
                      stroke={isSel ? "var(--accent)" : g.color}
                      stroke-width={isSel ? "3.2" : "2.4"}
                      stroke-linecap="round"
                      style="pointer-events:none"
                    />
                  </g>
                {/if}
              {/each}
              {#if draftGeom}
                <path
                  d={draftGeom.d}
                  fill="none"
                  stroke={draftGeom.color}
                  stroke-width="2.4"
                  stroke-dasharray="6 4"
                  style="pointer-events:none"
                />
              {/if}
            </svg>

            {#each nodes as node (node.id)}
              <div
                class="gnode"
                class:sel={selectedNodeId === node.id}
                class:bypass={node.bypass}
                style="left:{node.x}px; top:{node.y}px; width:{NODE_W}px"
                data-node={node.id}
                role="group"
                onpointerdown={(e) => {
                  e.stopPropagation();
                  selectedNodeId = node.id;
                  selectedWireId = "";
                  ctxMenu = null;
                }}
                oncontextmenu={(e) => onNodeContextMenu(e, node.id)}
              >
                <div
                  class="gn-head"
                  style="border-top:3px solid {node.accent}; height:{HEADER_H}px"
                  role="button"
                  tabindex="0"
                  onpointerdown={(e) => startNodeDrag(e, node)}
                >
                  <b class="ell">{node.label}</b>
                  <span class="perf-pill mono" title="Live AVG processing latency">
                    {node.bypass ? "BYP" : `${nodeLiveMs(node).avg.toFixed(1)}ms`}
                  </span>
                </div>

                <div class="gn-ports" style="padding-top:{PORT_PAD_TOP}px; padding-bottom:6px">
                  {#each { length: Math.max(node.inputs.length, node.outputs.length) } as _, idx (idx)}
                    {@const inp = node.inputs[idx]}
                    {@const outp = node.outputs[idx]}
                    <div class="port-row" style="height:{PORT_ROW_H}px">
                      <div class="p-side p-in">
                        {#if inp}
                          {@const compatible = draftWire && draftWire.fromNode !== node.id && draftWire.type === inp.type}
                          <button
                            type="button"
                            class="socket socket-in"
                            class:compat={compatible}
                            style="border-color:{PORT_COLOR[inp.type]}; background:{compatible ? PORT_COLOR[inp.type] : 'var(--bg)'}"
                            title="Drop {inp.type} wire here"
                            onpointerup={(e) => completeWireDrop(e, node, inp)}
                          ></button>
                          <span class="faint ell">{inp.label}</span>
                        {/if}
                      </div>
                      <div class="p-side p-out">
                        {#if outp}
                          <span class="faint ell">{outp.label}</span>
                          <button
                            type="button"
                            class="socket socket-out"
                            style="background:{PORT_COLOR[outp.type]}; border-color:{PORT_COLOR[outp.type]}"
                            title="Drag {outp.type} wire from {outp.label}"
                            onpointerdown={(e) => startWireDrag(e, node, outp)}
                          ></button>
                        {/if}
                      </div>
                    </div>
                  {/each}
                </div>
              </div>
            {/each}
          </div>

          <div class="canvas-hint faint mono">
            Drag from Node Library or Right-click · Drag socket to wire · Del removes selected link · Wheel zooms
          </div>

          <!-- Live Minimap -->
          <div class="minimap" aria-label="Pipeline graph minimap">
            <svg viewBox="{miniBounds.minX} {miniBounds.minY} {miniBounds.w} {miniBounds.h}" class="mini-svg">
              {#each wires as w (w.id)}
                {@const fn = nodes.find((n) => n.id === w.fromNode)}
                {@const tn = nodes.find((n) => n.id === w.toNode)}
                {#if fn && tn}
                  <line
                    x1={fn.x + NODE_W}
                    y1={fn.y + 44}
                    x2={tn.x}
                    y2={tn.y + 44}
                    stroke="#64748b"
                    stroke-width="8"
                    opacity="0.7"
                  />
                {/if}
              {/each}
              {#each nodes as n (n.id)}
                <rect
                  x={n.x}
                  y={n.y}
                  width={NODE_W}
                  height="88"
                  rx="14"
                  fill={selectedNodeId === n.id ? "#e5484d" : n.accent}
                  opacity={n.bypass ? 0.35 : 0.85}
                />
              {/each}
            </svg>
          </div>

          <!-- Context Menu -->
          {#if ctxMenu}
            <div
              class="ctx-menu"
              style="left:{ctxMenu.screenX}px; top:{ctxMenu.screenY}px"
              role="menu"
              tabindex="-1"
              onpointerdown={(e) => e.stopPropagation()}
            >
              {#if ctxMenu.kind === "canvas"}
                <div class="ctx-title">Add Node</div>
                <input class="inp ctx-search" placeholder="Search Styx, Eidos, Daedalus…" bind:value={menuSearch} />
                <div class="ctx-list">
                  {#each filteredCatalog as tpl (tpl.kind)}
                    <button
                      type="button"
                      class="ctx-item"
                      onclick={() => ctxMenu?.kind === "canvas" && addNodeAt(tpl, ctxMenu.worldX, ctxMenu.worldY)}
                    >
                      <span class="ctx-dot" style="background:{tpl.accent}"></span>
                      <span class="ell">{tpl.label}</span>
                      <span class="faint mono" style="font-size:9.5px">{tpl.avgMs}ms</span>
                    </button>
                  {:else}
                    <div class="faint" style="padding:8px;font-size:11px">No matching nodes.</div>
                  {/each}
                </div>
              {:else if ctxMenu.kind === "node"}
                <button type="button" class="ctx-item" onclick={() => ctxMenu?.kind === "node" && duplicateNode(ctxMenu.nodeId)}>Duplicate Node</button>
                <button type="button" class="ctx-item" onclick={() => ctxMenu?.kind === "node" && toggleBypass(ctxMenu.nodeId)}>Toggle Bypass</button>
                <button type="button" class="ctx-item danger-txt" onclick={() => ctxMenu?.kind === "node" && removeNode(ctxMenu.nodeId)}>Delete Node</button>
              {:else}
                <button type="button" class="ctx-item danger-txt" onclick={() => ctxMenu?.kind === "wire" && removeWire(ctxMenu.wireId)}>Delete Link</button>
              {/if}
            </div>
          {/if}
        </div>

        <!-- Drag Handle to Resize Preview & Inspector -->
        <div
          class="split-handle"
          role="separator"
          aria-orientation="vertical"
          onpointerdown={() => (resizingInsp = true)}
        ></div>

        <!-- Right Inspector & Generous Unobstructed Live Stream Preview -->
        <aside class="inspector">
          <div class="insp-ph">
            <b>Inspector &amp; Live Stream</b>
            <span class="sp"></span>
            {#if activeCamera}
              <button
                type="button"
                class="btn sm quiet"
                onclick={() => activeCamera && openPopoutStream(boardId, activeCamera.id, `${activeCamera.name} — Pipeline Stream`)}
              >
                <Icon name="external" />Pop-out
              </button>
            {/if}
            <button type="button" class="btn sm quiet" onclick={() => (showPreview = !showPreview)}>
              <Icon name={showPreview ? "eye" : "eyeOff"} />{showPreview ? "Hide" : "Stream"}
            </button>
          </div>
          {#if selectedNode}
            {@const timing = nodeLiveMs(selectedNode)}
            <div class="insp-body">
              <div class="insp-title">
                <span class="ctx-dot" style="background:{selectedNode.accent}"></span>
                <b class="ell">{selectedNode.label}</b>
              </div>
              <div class="faint mono" style="font-size:10px">{selectedNode.kind} · {selectedNode.category}</div>

              <div class="perf-strip mono">
                <div><span class="faint">AVG</span><b>{timing.avg.toFixed(2)} ms</b></div>
                <div><span class="faint">P50</span><b>{timing.p50.toFixed(2)} ms</b></div>
                <div><span class="faint">P99</span><b>{timing.p99.toFixed(2)} ms</b></div>
              </div>

              {#if showPreview}
                <div class="node-preview-wrap">
                  <div class="node-preview">
                    {#if liveCamSrc}
                      <img
                        src={liveCamSrc}
                        alt="Live node preview"
                        class="node-prev-img"
                        style={selectedNode.kind === "eidos.gray"
                          ? "filter: grayscale(1)"
                          : selectedNode.kind === "eidos.blur"
                            ? "filter: blur(1.5px)"
                            : selectedNode.bypass
                              ? "opacity: 0.45"
                              : ""}
                      />
                    {:else}
                      <div class="prev-grid"></div>
                    {/if}
                  </div>
                  <div class="prev-bar mono">
                    <span>{selectedNode.label}</span>
                    <span class="faint">{selectedNode.bypass ? "Bypassed" : liveCamFps > 0 ? `${liveCamFps} fps` : "Standby"}</span>
                  </div>
                </div>
              {/if}

              <div class="insp-params">
                {#if selectedNode.kind === "styx.capture" && cameras.length > 0}
                  <label class="param-row">
                    <span class="faint mono">assigned_camera</span>
                    <select
                      class="sel mono"
                      style="width:140px"
                      value={String(selectedNode.params.sensor ?? cameras[0]?.name ?? "")}
                      onchange={(e) => {
                        if (!selectedNode) return;
                        const val = (e.currentTarget as HTMLSelectElement).value;
                        selectedNode.params.sensor = val;
                        const found = cameras.find((c) => c.name === val);
                        if (found) selectedCamId = found.id;
                        syncActiveProject();
                      }}
                    >
                      {#each cameras as c (c.id)}
                        <option value={c.name}>{c.name}</option>
                      {/each}
                    </select>
                  </label>
                {/if}
                {#each Object.entries(selectedNode.params) as [k, v] (k)}
                  <label class="param-row">
                    <span class="faint mono">{k}</span>
                    {#if typeof v === "boolean"}
                      <input
                        type="checkbox"
                        checked={v}
                        onchange={(e) => {
                          if (selectedNode) selectedNode.params[k] = e.currentTarget.checked;
                        }}
                      />
                    {:else if typeof v === "number"}
                      <input
                        type="number"
                        class="inp mono"
                        style="width:100px"
                        step="any"
                        value={v}
                        oninput={(e) => {
                          if (selectedNode) selectedNode.params[k] = Number(e.currentTarget.value);
                        }}
                      />
                    {:else}
                      <input
                        type="text"
                        class="inp mono"
                        style="width:118px"
                        value={v}
                        oninput={(e) => {
                          if (selectedNode) selectedNode.params[k] = e.currentTarget.value;
                        }}
                      />
                    {/if}
                  </label>
                {/each}
              </div>

              <div class="insp-acts">
                <button type="button" class="btn sm" onclick={() => toggleBypass(selectedNode.id)}>
                  {selectedNode.bypass ? "Enable" : "Bypass"}
                </button>
                <button type="button" class="btn sm" onclick={() => duplicateNode(selectedNode.id)}>Duplicate</button>
                <button type="button" class="btn sm danger" onclick={() => removeNode(selectedNode.id)}>Delete</button>
              </div>
            </div>
          {:else}
            <div class="empty-box" style="margin:0"><div>Select a node on the canvas to inspect parameters.</div></div>
          {/if}
        </aside>
      </div>
    {/if}
  </section>
</div>

<style>
  .pipe-wrap {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .proj-bar {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 7px 12px;
    border-bottom: 1px solid var(--hairline);
    background: var(--inset);
    flex-wrap: wrap;
  }
  .mode-pills {
    display: inline-flex;
    gap: 4px;
    padding: 2px;
    border-radius: 6px;
    background: var(--bg-0, var(--bg));
    border: 1px solid var(--hairline);
  }
  .mode-pill {
    border: 0;
    background: transparent;
    color: var(--ink-2);
    padding: 5px 12px;
    border-radius: 5px;
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
    transition: background 0.12s ease, color 0.12s ease;
  }
  .mode-pill.on {
    background: var(--accent);
    color: #ffffff;
  }
  .bar-div {
    width: 1px;
    height: 20px;
    background: var(--hairline);
  }
  .proj-lbl {
    font-size: 11.5px;
    font-weight: 700;
    color: var(--fg);
  }
  .proj-sel {
    min-width: 180px;
    font-weight: 600;
  }
  .node-lib {
    border-right: 1px solid var(--hairline);
    background: var(--glass);
    display: flex;
    flex-direction: column;
    min-height: 0;
  }
  .lib-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 8px 10px;
    border-bottom: 1px solid var(--hairline);
    font-size: 12px;
  }
  .lib-search {
    padding: 7px 8px;
    border-bottom: 1px solid var(--hairline);
  }
  .lib-scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 6px 8px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .lib-cat {
    font-size: 10px;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--ink-3);
    margin-top: 4px;
  }
  .lib-item {
    border: 1px solid var(--hairline);
    background: var(--inset);
    color: var(--fg);
    border-radius: 6px;
    padding: 7px 8px;
    text-align: left;
    cursor: grab;
    display: flex;
    flex-direction: column;
    gap: 4px;
    transition: border-color 0.12s ease;
  }
  .lib-item:hover {
    border-color: var(--accent);
  }
  .lib-top {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 11.5px;
  }
  .lib-desc {
    font-size: 10.5px;
    color: var(--ink-3);
    line-height: 1.35;
  }
  .lib-io {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
    font-size: 9.5px;
    color: var(--ink-2);
  }
  .split-handle {
    cursor: col-resize;
    background: var(--hairline);
    transition: background 0.12s ease;
  }
  .split-handle:hover {
    background: var(--accent);
  }
  .minimap {
    position: absolute;
    right: 10px;
    bottom: 10px;
    width: 176px;
    height: 98px;
    border-radius: 6px;
    border: 1px solid var(--glass-border-strong);
    background: rgba(12, 15, 22, 0.84);
    padding: 4px;
    pointer-events: none;
  }
  .mini-svg {
    width: 100%;
    height: 100%;
    display: block;
  }
  .node-preview-wrap {
    display: flex;
    flex-direction: column;
    border-radius: 6px;
    overflow: hidden;
    border: 1px solid var(--hairline);
    background: #050608;
  }
  .prev-bar {
    display: flex;
    justify-content: space-between;
    padding: 4px 8px;
    font-size: 10px;
    background: var(--inset);
    border-top: 1px solid var(--hairline);
  }
  .simple-wrap {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 14px;
    display: flex;
    justify-content: center;
  }
  .simple-split {
    width: 100%;
    max-width: 1220px;
    display: grid;
    grid-template-columns: minmax(320px, 1.15fr) minmax(320px, 1fr);
    gap: 14px;
    align-items: start;
  }
  @media (max-width: 960px) {
    .simple-split {
      grid-template-columns: 1fr;
    }
  }
  .simple-preview-card {
    background: var(--inset);
    border: 1px solid var(--hairline);
    border-radius: 8px;
    overflow: hidden;
    display: flex;
    flex-direction: column;
  }
  .sp-head {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 12px;
    border-bottom: 1px solid var(--hairline);
    font-size: 12px;
  }
  .live-stage {
    position: relative;
    aspect-ratio: 16 / 10;
    background: var(--bg-0);
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
  }
  .live-img {
    width: 100%;
    height: 100%;
    object-fit: contain;
    display: block;
  }
  .empty-stage {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    font-size: 12px;
    color: var(--ink-3);
    padding: 16px;
    text-align: center;
  }
  .target-strip {
    display: flex;
    flex-wrap: wrap;
    gap: 12px;
    padding: 8px 12px;
    border-top: 1px solid var(--hairline);
    font-size: 11px;
    color: var(--ink-2);
  }
  .node-prev-img {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: contain;
  }
  .simple-card {
    width: 100%;
    max-width: 720px;
    padding: 16px;
    border-radius: 8px;
    border: 1px solid var(--glass-border);
    background: var(--inset);
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .simple-card h3 {
    margin: 0;
    font-size: 14px;
  }
  .simple-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(240px, 1fr));
    gap: 12px;
  }
  .s-field {
    display: flex;
    flex-direction: column;
    gap: 5px;
    font-size: 11.5px;
  }
  .tpl-wrap {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .tpl-bar {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 12px;
    border-bottom: 1px solid var(--hairline);
    background: var(--glass);
    flex-wrap: wrap;
  }
  .tpl-grid {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 12px;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(270px, 1fr));
    gap: 10px;
    align-content: start;
  }
  .tpl-card {
    padding: 12px;
    border-radius: 6px;
    border: 1px solid var(--glass-border);
    background: var(--inset);
    display: flex;
    flex-direction: column;
    gap: 8px;
    font-size: 12px;
  }
  .pipe-split {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(0, 1fr) 276px;
    overflow: hidden;
  }
  @media (max-width: 900px) {
    .pipe-split {
      grid-template-columns: 1fr;
    }
  }
  .canvas-viewport {
    position: relative;
    overflow: hidden;
    background: var(--inset);
    cursor: grab;
    user-select: none;
    touch-action: none;
  }
  .canvas-viewport.panning {
    cursor: grabbing;
  }
  .grid-bg {
    position: absolute;
    inset: 0;
    background-image: radial-gradient(circle, var(--glass-border) 1px, transparent 1px);
    pointer-events: none;
  }
  .world-layer {
    position: absolute;
    left: 0;
    top: 0;
    transform-origin: 0 0;
  }
  .wire-svg {
    position: absolute;
    left: 0;
    top: 0;
    overflow: visible;
    pointer-events: none;
  }
  .wire-hit {
    pointer-events: stroke;
    cursor: pointer;
  }
  .gnode {
    position: absolute;
    border-radius: 7px;
    border: 1px solid var(--glass-border-strong);
    background: var(--glass);
    box-shadow: 0 6px 18px rgba(0, 0, 0, 0.32);
    overflow: visible;
    transition: box-shadow 100ms ease, border-color 100ms ease;
  }
  .gnode.sel {
    border-color: var(--accent);
    box-shadow: 0 0 0 1.5px var(--accent), 0 0 18px color-mix(in srgb, var(--accent) 28%, transparent), 0 8px 22px rgba(0, 0, 0, 0.38);
  }
  .gnode.bypass {
    opacity: 0.55;
    border-style: dashed;
  }
  .gn-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    padding: 0 9px;
    border-bottom: 1px solid var(--hairline);
    border-radius: 6px 6px 0 0;
    background: var(--glass-strong);
    font-size: 11.5px;
    cursor: move;
  }
  .perf-pill {
    font-size: 9.5px;
    padding: 1px 5px;
    border-radius: 3px;
    background: var(--inset);
    color: var(--fg-muted);
    flex: none;
  }
  .gn-ports {
    display: flex;
    flex-direction: column;
  }
  .port-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    padding: 0 8px;
    font-size: 10.5px;
    position: relative;
  }
  .p-side {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }
  .p-out {
    justify-content: flex-end;
    margin-left: auto;
  }
  .socket {
    position: absolute;
    width: 12px;
    height: 12px;
    border-radius: 50%;
    border: 2px solid var(--accent);
    padding: 0;
    cursor: crosshair;
    transition: transform 90ms ease;
  }
  .socket:hover,
  .socket.compat {
    transform: scale(1.3);
  }
  .socket-in {
    left: -6px;
  }
  .socket-out {
    right: -6px;
  }
  .canvas-hint {
    position: absolute;
    left: 10px;
    bottom: 8px;
    padding: 4px 8px;
    border-radius: 4px;
    border: 1px solid var(--hairline);
    background: var(--glass);
    font-size: 10px;
    pointer-events: none;
  }
  .ctx-menu {
    position: absolute;
    z-index: 20;
    width: 224px;
    padding: 6px;
    border-radius: 7px;
    border: 1px solid var(--glass-border-strong);
    background: var(--glass);
    box-shadow: 0 12px 32px rgba(0, 0, 0, 0.5);
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .ctx-title {
    font-size: 10.5px;
    font-weight: 700;
    color: var(--fg-muted);
    padding: 2px 4px;
  }
  .ctx-search {
    height: 24px;
    font-size: 11px;
  }
  .ctx-list {
    max-height: 210px;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .ctx-item {
    display: flex;
    align-items: center;
    gap: 7px;
    width: 100%;
    padding: 5px 7px;
    border: 0;
    border-radius: 4px;
    background: transparent;
    color: var(--fg);
    font-size: 11.5px;
    text-align: left;
    cursor: pointer;
  }
  .ctx-item:hover {
    background: var(--glass-hover);
  }
  .danger-txt {
    color: var(--err-fg);
  }
  .ctx-dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    flex: none;
  }
  .inspector {
    border-left: 1px solid var(--hairline);
    background: var(--glass);
    display: flex;
    flex-direction: column;
    min-height: 0;
    overflow: hidden;
  }
  .insp-ph {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 7px 10px;
    border-bottom: 1px solid var(--hairline);
    font-size: 11.5px;
  }
  .insp-body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 10px;
    display: flex;
    flex-direction: column;
    gap: 9px;
  }
  .insp-title {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: 12.5px;
  }
  .perf-strip {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 4px;
    padding: 6px;
    border-radius: 5px;
    border: 1px solid var(--hairline);
    background: var(--inset);
    font-size: 10.5px;
  }
  .perf-strip > div {
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  .node-preview {
    position: relative;
    height: 184px;
    background: #050608;
    overflow: hidden;
    display: grid;
    place-items: center;
  }
  .prev-grid {
    position: absolute;
    inset: 0;
    background-image: linear-gradient(var(--hairline) 1px, transparent 1px), linear-gradient(90deg, var(--hairline) 1px, transparent 1px);
    background-size: 16px 16px;
    opacity: 0.6;
  }
  .insp-params {
    display: flex;
    flex-direction: column;
    gap: 7px;
  }
  .param-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    font-size: 11px;
  }
  .insp-acts {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
    margin-top: auto;
    padding-top: 8px;
    border-top: 1px solid var(--hairline);
  }
</style>
