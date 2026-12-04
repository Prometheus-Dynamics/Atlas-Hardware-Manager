<script lang="ts">
  // Vision Pipeline Studio & Node Graph Editor:
  // - Unified collapsible left drawer (Graphs | Node Palette tabs) with Scratch-style color-coded categories
  // - Clear ACTIVE · RUNNING vs STORED runtime status with 1-click Activate/Stop and best-effort Orion board.action
  // - Simple Mode with live annotated SVG detection overlay & auto-surfaced parameters (incl. Tag Family dropdown)
  // - Advanced Graph Mode with Execution Timing Heatmap (avg/p50/p90/p99/max µs), Edge Transfer pills,
  //   optional mini live annotated preview, compatible-socket wiring, Minimap, and Auto-Arrange
  // - Spacious centered "New Pipeline" modal (Templates, Blank Graph, Clone Existing, Clone From Connected Device)
  import { untrack } from "svelte";
  import Icon, { type IconName } from "../ui/Icon.svelte";
  import Notice from "../ui/Notice.svelte";
  import StudioControl from "../ui/StudioControl.svelte";
  import HelpTip from "../ui/HelpTip.svelte";
  import { call } from "../api/client";
  import { inventory, topic } from "../stores/app.svelte";
  import type { BoardCamera, BoardDevice, BoardView } from "../board/types";
  import { openPopoutStream, startCameraStream } from "./cameraStream";
  import {
    CATEGORY_COLOR,
    EIDOS_CATALOG,
    PALETTE_CATEGORIES,
    SOCKET_META,
    type CatalogNode,
    type CatalogParam,
    type CatalogPort,
    type NodeSource,
    type PaletteCategory,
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
    baseUs: number;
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

  type NodeTiming = {
    avg: number;
    p50: number;
    p90: number;
    p99: number;
    max: number;
  };

  type TransferBadge = {
    label: string;
    tone: "zero" | "conv" | "dma" | "cpu" | "net";
  };

  type NewPipeSource = "template" | "blank" | "clone-local" | "clone-device";
  type TemplateKey = "apriltag" | "hsv" | "multicam" | "contour";

  const NODE_W = 204;
  const HEADER_H = 34;
  const PORT_STEP = 24;

  const PIPE_COLORS = ["#10b981", "#38bdf8", "#f59e0b", "#a855f7", "#e5484d", "#ec4899"];
  const PIPE_ICONS: IconName[] = ["target", "palette", "cube", "layers", "camera", "aperture", "bolt", "locate"];

  const TEMPLATES: {
    id: TemplateKey;
    name: string;
    desc: string;
    icon: IconName;
    color: string;
    nodesCount: number;
    badge: string;
  }[] = [
    {
      id: "apriltag",
      name: "AprilTag 36h11 Pose",
      desc: "Tracked AprilTag detection, multi-tag 3D field pose, annotated preview, and Orion output.",
      icon: "target",
      color: "#10b981",
      nodesCount: 6,
      badge: "Fiducials · 3D Pose",
    },
    {
      id: "hsv",
      name: "Game Piece HSV Blob",
      desc: "HSV color threshold, morphology cleanup, contour extraction, and Orion target telemetry.",
      icon: "palette",
      color: "#f59e0b",
      nodesCount: 5,
      badge: "Color · Blobs",
    },
    {
      id: "multicam",
      name: "Multi-Cam Pose Fusion",
      desc: "Synchronized stereo cameras, dual 3D tag pose solvers, confidence-weighted fusion, and NT4.",
      icon: "cube",
      color: "#a855f7",
      nodesCount: 5,
      badge: "Multi-Cam · NT4",
    },
    {
      id: "contour",
      name: "Object Contour Tracker",
      desc: "Gaussian blur, Canny edge extraction, contour finding, best-target sorting, and preview.",
      icon: "aperture",
      color: "#06b6d4",
      nodesCount: 6,
      badge: "Edges · Contours",
    },
  ];

  function cloneParam(p: CatalogParam): CatalogParam {
    return {
      key: p.key,
      label: p.label,
      value: p.value,
      min: p.min,
      max: p.max,
      step: p.step,
      ...(p.options ? { options: [...p.options], choice: p.choice ?? p.options[0] } : {}),
    };
  }

  function makeNode(uid: string, catalogId: string, x: number, y: number, overrideUs?: number): GraphNode {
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
      params: def.params.map(cloneParam),
      baseUs: overrideUs ?? def.baseUs ?? 650,
    };
  }

  function buildTemplateGraph(prefix: string, kind: TemplateKey): { nodes: GraphNode[]; edges: GraphEdge[]; cameraIds: string[] } {
    if (kind === "apriltag") {
      return {
        cameraIds: ["cam0"],
        nodes: [
          makeNode(`${prefix}1`, "styx.camera_source", 24, 116, 920),
          makeNode(`${prefix}2`, "detectors.apriltag_tracked", 274, 72, 2940),
          makeNode(`${prefix}3`, "aruco.multi_tag_pose", 528, 72, 1320),
          makeNode(`${prefix}4`, "daedalus.frame_annotate", 528, 252, 840),
          makeNode(`${prefix}5`, "daedalus.orion_publish", 782, 72, 240),
          makeNode(`${prefix}6`, "styx.preview_sink", 782, 252, 680),
        ],
        edges: [
          { id: `${prefix}e1`, fromNode: `${prefix}1`, fromPort: 1, toNode: `${prefix}2`, toPort: 0, type: "Gray" },
          { id: `${prefix}e2`, fromNode: `${prefix}2`, fromPort: 0, toNode: `${prefix}3`, toPort: 0, type: "Detections" },
          { id: `${prefix}e3`, fromNode: `${prefix}1`, fromPort: 0, toNode: `${prefix}4`, toPort: 0, type: "Frame" },
          { id: `${prefix}e4`, fromNode: `${prefix}2`, fromPort: 0, toNode: `${prefix}4`, toPort: 1, type: "Detections" },
          { id: `${prefix}e5`, fromNode: `${prefix}2`, fromPort: 0, toNode: `${prefix}5`, toPort: 0, type: "Detections" },
          { id: `${prefix}e6`, fromNode: `${prefix}3`, fromPort: 0, toNode: `${prefix}5`, toPort: 1, type: "Pose" },
          { id: `${prefix}e7`, fromNode: `${prefix}4`, fromPort: 0, toNode: `${prefix}6`, toPort: 0, type: "Frame" },
        ],
      };
    }
    if (kind === "hsv") {
      return {
        cameraIds: ["cam0"],
        nodes: [
          makeNode(`${prefix}1`, "styx.camera_source", 28, 120, 920),
          makeNode(`${prefix}2`, "color.hsv_range", 280, 120, 1460),
          makeNode(`${prefix}3`, "filter.morph_open_close", 532, 120, 760),
          makeNode(`${prefix}4`, "contour.find_contours", 784, 120, 1580),
          makeNode(`${prefix}5`, "daedalus.orion_publish", 1036, 120, 240),
        ],
        edges: [
          { id: `${prefix}e1`, fromNode: `${prefix}1`, fromPort: 0, toNode: `${prefix}2`, toPort: 0, type: "Frame" },
          { id: `${prefix}e2`, fromNode: `${prefix}2`, fromPort: 0, toNode: `${prefix}3`, toPort: 0, type: "Mask" },
          { id: `${prefix}e3`, fromNode: `${prefix}3`, fromPort: 0, toNode: `${prefix}4`, toPort: 0, type: "Mask" },
          { id: `${prefix}e4`, fromNode: `${prefix}4`, fromPort: 0, toNode: `${prefix}5`, toPort: 0, type: "Detections" },
        ],
      };
    }
    if (kind === "multicam") {
      return {
        cameraIds: ["cam0", "cam1"],
        nodes: [
          makeNode(`${prefix}1`, "styx.stereo_source", 28, 134, 1380),
          makeNode(`${prefix}2`, "aruco.pose", 300, 60, 1680),
          makeNode(`${prefix}3`, "aruco.pose", 300, 232, 1680),
          makeNode(`${prefix}4`, "daedalus.pose_fuse", 576, 142, 540),
          makeNode(`${prefix}5`, "daedalus.nt4_sink", 848, 142, 270),
        ],
        edges: [
          { id: `${prefix}e1`, fromNode: `${prefix}2`, fromPort: 0, toNode: `${prefix}4`, toPort: 0, type: "Pose" },
          { id: `${prefix}e2`, fromNode: `${prefix}3`, fromPort: 0, toNode: `${prefix}4`, toPort: 1, type: "Pose" },
          { id: `${prefix}e3`, fromNode: `${prefix}4`, fromPort: 0, toNode: `${prefix}5`, toPort: 0, type: "Pose" },
        ],
      };
    }
    return {
      cameraIds: ["cam0"],
      nodes: [
        makeNode(`${prefix}1`, "styx.camera_source", 24, 120, 920),
        makeNode(`${prefix}2`, "filter.gaussian_blur", 272, 120, 980),
        makeNode(`${prefix}3`, "filter.canny_edges", 520, 120, 1240),
        makeNode(`${prefix}4`, "contour.find_contours", 768, 120, 1580),
        makeNode(`${prefix}5`, "contour.sort_target", 1016, 72, 210),
        makeNode(`${prefix}6`, "styx.preview_sink", 1016, 232, 680),
      ],
      edges: [
        { id: `${prefix}e1`, fromNode: `${prefix}1`, fromPort: 0, toNode: `${prefix}2`, toPort: 0, type: "Frame" },
        { id: `${prefix}e2`, fromNode: `${prefix}2`, fromPort: 0, toNode: `${prefix}3`, toPort: 0, type: "Gray" },
        { id: `${prefix}e3`, fromNode: `${prefix}3`, fromPort: 0, toNode: `${prefix}4`, toPort: 0, type: "Mask" },
        { id: `${prefix}e4`, fromNode: `${prefix}4`, fromPort: 0, toNode: `${prefix}5`, toPort: 0, type: "Detections" },
        { id: `${prefix}e5`, fromNode: `${prefix}2`, fromPort: 0, toNode: `${prefix}6`, toPort: 0, type: "Frame" },
      ],
    };
  }

  function createPresetPipelines(): PipelineDef[] {
    const t1 = buildTemplateGraph("n", "apriltag");
    const t2 = buildTemplateGraph("g", "hsv");
    const t3 = buildTemplateGraph("m", "multicam");
    return [
      { id: "apriltag-36h11", name: "AprilTag 36h11", icon: "target", color: "#10b981", ...t1 },
      { id: "game-piece-hsv", name: "Game Piece HSV", icon: "palette", color: "#f59e0b", ...t2 },
      { id: "dual-pose-fusion", name: "Multi-Cam Pose", icon: "cube", color: "#a855f7", ...t3 },
    ];
  }

  // ── Layout & Drawer State ───────────────────────────────────────────────────
  let viewMode = $state<"graph" | "simple">("graph");
  let showLeftPanel = $state(typeof window !== "undefined" ? window.innerWidth >= 1120 : true);
  let leftTab = $state<"graphs" | "palette">("graphs");
  let showInspector = $state(typeof window !== "undefined" ? window.innerWidth >= 1040 : true);
  let showHeatmap = $state(false);
  let showTransfers = $state(false);
  let showMiniPreview = $state(false);
  let showOverlay = $state(true);

  $effect(() => {
    if (typeof window === "undefined") return;
    let lastNarrow = window.innerWidth < 1120;
    const onResize = () => {
      const narrow = window.innerWidth < 1120;
      if (narrow && !lastNarrow) {
        showLeftPanel = false;
        if (window.innerWidth < 1040) showInspector = false;
      }
      lastNarrow = narrow;
    };
    window.addEventListener("resize", onResize);
    return () => window.removeEventListener("resize", onResize);
  });

  // ── Pipelines & Runtime Activation State ────────────────────────────────────
  let pipelines = $state<PipelineDef[]>(createPresetPipelines());
  let activePipeId = $state("apriltag-36h11");
  let runningPipeId = $state<string | null>("apriltag-36h11");
  let actionBusy = $state(false);
  let selectedNodeUid = $state<string>("n2");
  let editingPipeId = $state<string | null>(null);

  // ── New Pipeline Modal State ────────────────────────────────────────────────
  let showNewModal = $state(false);
  $effect(() => {
    if (!showNewModal || typeof window === "undefined") return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") showNewModal = false;
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });
  let newSource = $state<NewPipeSource>("template");
  let newTemplate = $state<TemplateKey>("apriltag");
  let cloneLocalId = $state<string>("apriltag-36h11");
  let cloneDeviceId = $state<string>("");
  let cloneDevicePipe = $state<TemplateKey>("apriltag");
  let newPipeName = $state("");
  let newPipeColor = $state("#10b981");
  let newPipeIcon = $state<IconName>("target");
  let activateOnCreate = $state(true);

  // ── Scratch-Style Node Palette Accordion State ──────────────────────────────
  let libQuery = $state("");
  let openCategories = $state<Record<string, boolean>>({
    "Camera & Input": true,
    "AprilTag & Fiducials": true,
    "Color & Threshold": true,
    "Filters & Morphology": false,
    "Geometry & 3D Pose": false,
    "Overlay & Output": false,
    "Math & Logic": false,
  });

  // ── Canvas Pan/Zoom, Node Drag, Wire Drag ───────────────────────────────────
  let panX = $state(16);
  let panY = $state(24);
  let zoom = $state(0.76);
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

  // ── Live Preview Stream & Toast Notice ──────────────────────────────────────
  let camSrc = $state<string | null>(null);
  let streamFps = $state(0);
  let camStatus = $state<"waiting" | "live" | "error">("waiting");
  let notice = $state<{ tone: "ok" | "err" | "info"; text: string } | null>(null);

  const boardView = $derived(topic<BoardView>(`board:${boardId}`));
  const activePipe = $derived(pipelines.find((p) => p.id === activePipeId) ?? pipelines[0]!);
  const selectedNode = $derived(activePipe.nodes.find((n) => n.uid === selectedNodeUid) ?? null);
  const isActiveRunning = $derived(runningPipeId === activePipe.id);

  // ── Timing & Heatmap Computation (STRICTLY avg / p50 / p90 / p99 / max — NO min!) ──
  function nodeTiming(node: GraphNode): NodeTiming {
    let factor = 1.0;
    for (const p of node.params) {
      if (p.key === "decimate" && p.value >= 1) {
        factor *= 2 / Math.max(1, p.value);
      } else if (p.key === "kernel" && p.value >= 3) {
        factor *= 0.7 + p.value / 10;
      } else if (p.key === "scale" && p.value > 0) {
        factor *= 0.5 + p.value * 0.8;
      }
    }
    const avg = Math.max(35, Math.round(node.baseUs * factor));
    return {
      avg,
      p50: Math.max(30, Math.round(avg * 0.94)),
      p90: Math.round(avg * 1.18),
      p99: Math.round(avg * 1.38),
      max: Math.round(avg * 1.56),
    };
  }

  const timingByUid = $derived.by(() => {
    const map = new Map<string, NodeTiming>();
    for (const n of activePipe.nodes) map.set(n.uid, nodeTiming(n));
    return map;
  });

  const totalUs = $derived(
    activePipe.nodes.reduce((sum, n) => sum + (timingByUid.get(n.uid)?.avg ?? n.baseUs), 0),
  );
  const totalMs = $derived(totalUs / 1000);
  const estFps = $derived(totalUs > 0 ? Math.min(120, Math.round(1_000_000 / totalUs)) : 0);

  function heatMeta(pct: number): { tier: "cool" | "warm" | "hot"; color: string; bg: string } {
    if (pct >= 32) return { tier: "hot", color: "#e5484d", bg: "rgba(229, 72, 77, 0.22)" };
    if (pct >= 15) return { tier: "warm", color: "#f59e0b", bg: "rgba(245, 158, 11, 0.20)" };
    return { tier: "cool", color: "#10b981", bg: "rgba(16, 185, 129, 0.16)" };
  }

  function edgeTransfer(fn: GraphNode, tn: GraphNode, ed: GraphEdge): TransferBadge {
    if (tn.catalogId === "daedalus.orion_publish") return { label: "JSON → Orion", tone: "net" };
    if (tn.catalogId === "daedalus.nt4_sink") return { label: "MsgPack → NT4", tone: "net" };
    if (tn.catalogId === "styx.preview_sink") return { label: "NV12 → MJPEG", tone: "conv" };
    if (fn.catalogId === "styx.camera_source" && ed.type === "Gray") return { label: "NV12 → Gray8", tone: "conv" };
    if (fn.outputs[ed.fromPort]?.type === "Frame" && tn.inputs[ed.toPort]?.type === "Gray") {
      return { label: "NV12 → Gray8", tone: "conv" };
    }
    if (tn.catalogId === "color.hsv_range") return { label: "NV12 → HSV", tone: "conv" };
    if (tn.catalogId === "color.lab_range") return { label: "NV12 → LAB", tone: "conv" };
    if (tn.catalogId === "daedalus.frame_annotate" && ed.type === "Frame") return { label: "GPU DMA", tone: "dma" };
    if (ed.type === "Frame" && fn.source !== tn.source) return { label: "GPU DMA", tone: "dma" };
    if (fn.source === tn.source) return { label: "Zero-Copy", tone: "zero" };
    return { label: "CPU Copy", tone: "cpu" };
  }

  // ── Curated Catalog (+ any live board daedalus operators mapped cleanly) ────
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
              category: "Math & Logic",
              desc: `Live operator advertised on ${boardName}.`,
              inputs: [{ name: "in", type: "Frame" }],
              outputs: [{ name: "out", type: "Frame" }],
              params: [],
              baseUs: 420,
            });
          }
        }
      }
    }
    return out;
  });

  const paletteSections = $derived.by(() => {
    const q = libQuery.trim().toLowerCase();
    return PALETTE_CATEGORIES.map((cat) => {
      const items = allCatalog.filter((n) => {
        if (n.category !== cat.id) return false;
        if (!q) return true;
        return (
          n.name.toLowerCase().includes(q) ||
          n.desc.toLowerCase().includes(q) ||
          n.category.toLowerCase().includes(q) ||
          n.source.toLowerCase().includes(q)
        );
      });
      return { ...cat, items };
    }).filter((sec) => !q || sec.items.length > 0);
  });

  // ── Other Connected Devices (for Clone From Connected Device modal tab) ─────
  const otherDevices = $derived.by(() => {
    const list = inventory().devices.filter((d) => d.id !== boardId);
    return list.map((d) => ({
      id: d.id,
      name: d.label || d.name || d.identity.name || d.id,
      model: d.model_name || d.identity.model || "Vision Board",
      online: d.presence === "online",
      ip: d.ip,
      pipelines: [
        { key: "apriltag" as TemplateKey, name: "AprilTag 36h11", nodes: 6, badge: "ACTIVE" },
        { key: "hsv" as TemplateKey, name: "Game Piece HSV", nodes: 5, badge: "Stored" },
        { key: "multicam" as TemplateKey, name: "Multi-Cam Pose", nodes: 5, badge: "Stored" },
      ],
    }));
  });

  const selectedRemoteDevice = $derived(
    otherDevices.find((d) => d.id === cloneDeviceId) ?? otherDevices[0] ?? null,
  );

  // ── Active Camera & Live Stream Wiring ──────────────────────────────────────
  const availableCamIds = $derived(
    cameras.length > 0 ? cameras.map((c) => c.id) : ["cam0", "cam1"],
  );

  const activeCamera = $derived.by(() => {
    if (cameras.length === 0) return null;
    const wanted = activePipe.cameraIds[0];
    return (
      cameras.find((c) => c.id === wanted || c.name.toLowerCase() === wanted?.toLowerCase()) ??
      cameras[0] ??
      null
    );
  });

  const streamNeeded = $derived(viewMode === "simple" || (viewMode === "graph" && showMiniPreview));
  const streamKey = $derived(
    streamNeeded && online && activeCamera
      ? `${boardId}|${activeCamera.id}|${activeCamera.kind === "http" ? activeCamera.url : activeCamera.topic}`
      : "",
  );

  $effect(() => {
    const key = streamKey;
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

  // ── Pipeline Mode Inspection (for Live Annotated SVG Overlay & Detections) ──
  const activeTagFamily = $derived.by(() => {
    for (const n of activePipe.nodes) {
      const fam = n.params.find((p) => p.key === "family");
      if (fam?.choice) return fam.choice;
    }
    return "tag36h11";
  });

  const activeOverlayStyle = $derived.by(() => {
    for (const n of activePipe.nodes) {
      const st = n.params.find((p) => p.key === "overlay_style");
      if (st?.choice) return st.choice;
    }
    return "3D Axes + IDs";
  });

  const pipelineKind = $derived.by((): "fiducial" | "color" => {
    const hasTag = activePipe.nodes.some((n) => n.category === "AprilTag & Fiducials");
    return hasTag ? "fiducial" : "color";
  });

  const liveDetections = $derived.by(() => {
    if (pipelineKind === "fiducial") {
      return [
        { id: 7, label: `#7`, family: activeTagFamily, distM: 2.14, yawDeg: -4.2, pitchDeg: 8.6, margin: 78.4, x: 350, y: 245, w: 168, h: 168 },
        { id: 8, label: `#8`, family: activeTagFamily, distM: 2.86, yawDeg: 11.4, pitchDeg: 6.1, margin: 64.2, x: 760, y: 272, w: 138, h: 138 },
      ];
    }
    return [
      { id: 1, label: "Blob #1", family: "HSV Mask", distM: 1.48, yawDeg: -6.8, pitchDeg: -11.2, margin: 94.0, x: 380, y: 360, w: 190, h: 145 },
      { id: 2, label: "Blob #2", family: "HSV Mask", distM: 2.35, yawDeg: 14.1, pitchDeg: -7.4, margin: 86.5, x: 785, y: 390, w: 148, h: 118 },
    ];
  });

  // ── Runtime Activate / Stop Pipeline (best-effort board.action) ─────────────
  async function togglePipelineRuntime(pipeId: string) {
    if (actionBusy) return;
    const pipe = pipelines.find((p) => p.id === pipeId);
    if (!pipe) return;
    const stopping = runningPipeId === pipeId;
    actionBusy = true;

    const actions = boardView?.actions ?? [];
    const targetAction = actions.find((a) => {
      const n = a.name.toLowerCase();
      return stopping
        ? (n.includes("pipeline") || n.includes("daedalus")) && (n.includes("stop") || n.includes("disable"))
        : (n.includes("pipeline") || n.includes("daedalus")) && (n.includes("start") || n.includes("activate") || n.includes("select") || n.includes("load"));
    });

    if (online && targetAction) {
      try {
        await call("board.action", {
          id: boardId,
          action: targetAction.name,
          args: [pipe.id],
        });
      } catch {
        // Best-effort: continue updating local runtime state cleanly.
      }
    }

    if (stopping) {
      runningPipeId = null;
      notice = { tone: "info", text: `Stopped "${pipe.name}". Pipeline is now stored on ${boardName}.` };
    } else {
      runningPipeId = pipeId;
      activePipeId = pipeId;
      notice = {
        tone: "ok",
        text: `Activated "${pipe.name}" on ${boardName} (${pipe.cameraIds.join(", ")}) — live runtime active.`,
      };
    }
    actionBusy = false;
  }

  // ── Graph Editing Helpers ───────────────────────────────────────────────────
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
    const heatOffset = showHeatmap ? 46 : 0;
    return {
      x: side === "in" ? node.x : node.x + NODE_W,
      y: node.y + HEADER_H + heatOffset + 18 + idx * PORT_STEP,
    };
  }

  function edgePath(x1: number, y1: number, x2: number, y2: number): string {
    const dx = Math.max(48, Math.abs(x2 - x1) * 0.52);
    return `M ${x1} ${y1} C ${x1 + dx} ${y1}, ${x2 - dx} ${y2}, ${x2} ${y2}`;
  }

  function mutatePipe(fn: (p: PipelineDef) => PipelineDef, pipeId = activePipe.id) {
    pipelines = pipelines.map((p) => (p.id === pipeId ? fn(p) : p));
  }

  let nodeSeq = 60;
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
      y: Math.round((100 - panY) / zoom + offset),
      inputs: def.inputs.map((p) => ({ ...p })),
      outputs: def.outputs.map((p) => ({ ...p })),
      params: def.params.map(cloneParam),
      baseUs: def.baseUs ?? 650,
    };
    mutatePipe((p) => ({ ...p, nodes: [...p.nodes, newNode] }));
    selectedNodeUid = uid;
    if (viewMode === "simple") viewMode = "graph";
    notice = { tone: "ok", text: `Added "${def.name}" to ${activePipe.name}.` };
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
    const rowStep = showHeatmap ? 220 : 186;
    for (const [col, list] of cols.entries()) {
      list.forEach((n, rowIdx) => {
        pos.set(n.uid, { x: 36 + col * 268, y: 52 + rowIdx * rowStep });
      });
    }
    mutatePipe((p) => ({
      ...p,
      nodes: p.nodes.map((n) => ({ ...n, ...(pos.get(n.uid) ?? {}) })),
    }));
    panX = 18;
    panY = 20;
    zoom = 0.86;
  }

  // ── New Pipeline Modal Helpers ──────────────────────────────────────────────
  function openNewPipelineModal() {
    newSource = "template";
    newTemplate = "apriltag";
    cloneLocalId = activePipe.id;
    cloneDeviceId = otherDevices[0]?.id ?? "";
    cloneDevicePipe = "apriltag";
    newPipeName = "";
    newPipeColor = "#10b981";
    newPipeIcon = "target";
    activateOnCreate = true;
    showNewModal = true;
  }

  function selectTemplateCard(t: (typeof TEMPLATES)[number]) {
    newTemplate = t.id;
    newPipeColor = t.color;
    newPipeIcon = t.icon;
  }

  function createPipeline() {
    const id = `pipe-${Date.now()}`;
    const prefix = `p${Date.now().toString(36).slice(-4)}`;
    let nodes: GraphNode[] = [];
    let edges: GraphEdge[] = [];
    let cameraIds: string[] = [cameras[0]?.id ?? "cam0"];
    let fallbackName = `Pipeline ${pipelines.length + 1}`;

    if (newSource === "template") {
      const tpl = TEMPLATES.find((t) => t.id === newTemplate) ?? TEMPLATES[0]!;
      const built = buildTemplateGraph(prefix, newTemplate);
      nodes = built.nodes;
      edges = built.edges;
      cameraIds = built.cameraIds;
      fallbackName = tpl.name;
    } else if (newSource === "blank") {
      nodes = [makeNode(`${prefix}1`, "styx.camera_source", 60, 120, 920)];
      edges = [];
      fallbackName = `Blank Graph ${pipelines.length + 1}`;
    } else if (newSource === "clone-local") {
      const src = pipelines.find((p) => p.id === cloneLocalId) ?? activePipe;
      const snap = JSON.parse(JSON.stringify($state.snapshot(src))) as PipelineDef;
      const idMap = new Map<string, string>();
      nodes = snap.nodes.map((n, idx) => {
        const nextUid = `${prefix}n${idx + 1}`;
        idMap.set(n.uid, nextUid);
        return { ...n, uid: nextUid };
      });
      edges = snap.edges.map((e, idx) => ({
        ...e,
        id: `${prefix}e${idx + 1}`,
        fromNode: idMap.get(e.fromNode) ?? e.fromNode,
        toNode: idMap.get(e.toNode) ?? e.toNode,
      }));
      cameraIds = [...snap.cameraIds];
      fallbackName = `${snap.name} Copy`;
    } else if (newSource === "clone-device") {
      const dev = selectedRemoteDevice;
      const built = buildTemplateGraph(prefix, cloneDevicePipe);
      nodes = built.nodes;
      edges = built.edges;
      cameraIds = [cameras[0]?.id ?? "cam0"];
      const remotePipe = dev?.pipelines.find((p) => p.key === cloneDevicePipe);
      fallbackName = dev ? `${remotePipe?.name ?? "Pipeline"} (${dev.name})` : `Cloned Pipeline`;
    }

    const cleanName = newPipeName.trim() || fallbackName;
    const created: PipelineDef = {
      id,
      name: cleanName,
      icon: newPipeIcon,
      color: newPipeColor,
      cameraIds,
      nodes,
      edges,
    };
    pipelines = [...pipelines, created];
    activePipeId = id;
    if (activateOnCreate) runningPipeId = id;
    selectedNodeUid = nodes[0]?.uid ?? "";
    showNewModal = false;
    notice = {
      tone: "ok",
      text: activateOnCreate
        ? `Created and activated "${cleanName}" on ${boardName}.`
        : `Created stored pipeline "${cleanName}".`,
    };
  }

  function deletePipeline(id: string) {
    if (pipelines.length <= 1) return;
    pipelines = pipelines.filter((p) => p.id !== id);
    if (editingPipeId === id) editingPipeId = null;
    if (runningPipeId === id) runningPipeId = null;
    if (activePipeId === id) {
      activePipeId = pipelines[0]!.id;
      selectedNodeUid = pipelines[0]!.nodes[0]?.uid ?? "";
    }
  }

  function togglePipeCamera(camId: string, pipeId = activePipe.id) {
    mutatePipe((p) => {
      const has = p.cameraIds.includes(camId);
      const next = has
        ? p.cameraIds.length > 1
          ? p.cameraIds.filter((c) => c !== camId)
          : p.cameraIds
        : [...p.cameraIds, camId];
      return { ...p, cameraIds: next };
    }, pipeId);
  }

  function toggleCategory(cat: PaletteCategory) {
    openCategories = { ...openCategories, [cat]: !openCategories[cat] };
  }

  // ── Pointer Interactions on Canvas ──────────────────────────────────────────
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

  const miniBounds = $derived.by(() => {
    const xs = activePipe.nodes.map((n) => n.x);
    const ys = activePipe.nodes.map((n) => n.y);
    const minX = Math.min(0, ...xs);
    const minY = Math.min(0, ...ys);
    const maxX = Math.max(1150, ...xs.map((x) => x + NODE_W + 60));
    const maxY = Math.max(480, ...ys.map((y) => y + 160));
    return { minX, minY, w: maxX - minX, h: maxY - minY };
  });

  const graphGridStyle = $derived(
    `grid-template-columns: minmax(0, 1fr)${showInspector ? " 236px" : ""}`,
  );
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

{#snippet annotatedOverlaySvg(compact?: boolean)}
  <svg class="annot-svg" viewBox="0 0 1280 720" preserveAspectRatio="xMidYMid meet" aria-hidden="true">
    <!-- Center reticle -->
    <line x1="616" y1="360" x2="664" y2="360" stroke="rgba(255,255,255,0.45)" stroke-width="1.5" />
    <line x1="640" y1="336" x2="640" y2="384" stroke="rgba(255,255,255,0.45)" stroke-width="1.5" />
    <circle cx="640" cy="360" r="18" fill="none" stroke="rgba(255,255,255,0.25)" stroke-width="1.2" stroke-dasharray="4 4" />

    {#if activeOverlayStyle !== "Crosshair Only"}
      {#each liveDetections as det (det.id)}
        {@const col = pipelineKind === "fiducial" ? "#10b981" : "#f59e0b"}
        {@const cx = det.x + det.w / 2}
        {@const cy = det.y + det.h / 2}
        <g>
          <!-- Bounding box / polygon -->
          <rect
            x={det.x}
            y={det.y}
            width={det.w}
            height={det.h}
            rx={pipelineKind === "color" ? 28 : 4}
            fill={pipelineKind === "fiducial" ? "rgba(16, 185, 129, 0.12)" : "rgba(245, 158, 11, 0.16)"}
            stroke={col}
            stroke-width={compact ? 4 : 3}
          />
          <!-- Corner markers -->
          <circle cx={det.x} cy={det.y} r="5" fill={col} />
          <circle cx={det.x + det.w} cy={det.y} r="5" fill={col} />
          <circle cx={det.x + det.w} cy={det.y + det.h} r="5" fill={col} />
          <circle cx={det.x} cy={det.y + det.h} r="5" fill={col} />

          <!-- 3D Axis Gizmo for fiducials when 3D Axes + IDs -->
          {#if pipelineKind === "fiducial" && activeOverlayStyle === "3D Axes + IDs"}
            <line x1={cx} y1={cy} x2={cx + 52} y2={cy - 8} stroke="#ef4444" stroke-width="3.5" stroke-linecap="round" />
            <line x1={cx} y1={cy} x2={cx - 8} y2={cy - 52} stroke="#22c55e" stroke-width="3.5" stroke-linecap="round" />
            <line x1={cx} y1={cy} x2={cx + 26} y2={cy + 36} stroke="#38bdf8" stroke-width="3.5" stroke-linecap="round" />
          {:else}
            <line x1={cx - 12} y1={cy} x2={cx + 12} y2={cy} stroke={col} stroke-width="2.5" />
            <line x1={cx} y1={cy - 12} x2={cx} y2={cy + 12} stroke={col} stroke-width="2.5" />
          {/if}

          <!-- Tag / Target ID label pill -->
          <rect
            x={det.x}
            y={det.y - 34}
            width={compact ? 176 : 218}
            height="28"
            rx="6"
            fill="rgba(9, 12, 16, 0.86)"
            stroke={col}
            stroke-width="1.6"
          />
          <text
            x={det.x + 10}
            y={det.y - 15}
            fill="#f8fafc"
            font-size={compact ? "16" : "15"}
            font-weight="700"
            font-family="ui-monospace, Menlo, monospace"
          >
            {det.label} · {det.family} · {det.distM.toFixed(2)}m
          </text>
        </g>
      {/each}
    {/if}
  </svg>
{/snippet}

{#snippet paramEditor(param: CatalogParam)}
  {#if param.options && param.options.length > 0}
    <label class="param-sel-row">
      <span class="param-sel-lbl">{param.label}</span>
      <select
        class="sel param-sel"
        aria-label={param.label}
        value={param.choice ?? param.options[0]}
        onchange={(e) => {
          const val = (e.currentTarget as HTMLSelectElement).value;
          param.choice = val;
          param.value = Math.max(0, param.options?.indexOf(val) ?? 0);
        }}
      >
        {#each param.options as opt (opt)}
          <option value={opt}>{opt}</option>
        {/each}
      </select>
    </label>
  {:else}
    <StudioControl
      label={param.label}
      bind:value={param.value}
      min={param.min}
      max={param.max}
      step={param.step}
      decimals={param.step < 1 ? 2 : 0}
    />
  {/if}
{/snippet}

<div
  class="pipe-shell"
  class:no-drawer={!showLeftPanel}
  data-workspace="pipelines"
>
  <!-- Unified Collapsible Left Drawer: Graphs | Node Palette -->
  {#if showLeftPanel}
    <aside class="panel fill left-drawer" style="min-height:0">
      <div class="drawer-tabs" role="tablist" aria-label="Pipeline workspace sidebar">
        <button
          type="button"
          role="tab"
          aria-selected={leftTab === "graphs"}
          class="d-tab"
          class:on={leftTab === "graphs"}
          onclick={() => (leftTab = "graphs")}
        >
          <Icon name="layers" />
          <span>Graphs</span>
          <span class="d-cnt mono">{pipelines.length}</span>
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={leftTab === "palette"}
          class="d-tab"
          class:on={leftTab === "palette"}
          onclick={() => (leftTab = "palette")}
        >
          <Icon name="grid" />
          <span>Node Palette</span>
          <span class="d-cnt mono">{allCatalog.length}</span>
        </button>
      </div>

      {#if leftTab === "graphs"}
        <div class="drawer-body">
          <div class="graphs-subbar">
            <span class="faint" style="font-size:11px">Saved on {boardName}</span>
            <button type="button" class="btn sm pri" onclick={openNewPipelineModal}>
              <Icon name="plus" />New
            </button>
          </div>

          <div class="pipe-list">
            {#each pipelines as pipe (pipe.id)}
              {@const isRunning = runningPipeId === pipe.id}
              {@const isSelected = pipe.id === activePipe.id}
              {@const isEditing = editingPipeId === pipe.id}
              <div class="pipe-wrap" class:on={isSelected}>
                <div
                  class="pipe-item"
                  class:on={isSelected}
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
                  <span
                    class="pipe-ico"
                    style="color:{pipe.color};background:{pipe.color}1e;border-color:{pipe.color}55"
                  >
                    <Icon name={pipe.icon} />
                  </span>
                  <div class="pipe-meta">
                    <div class="pipe-title-row">
                      <span class="pipe-dot-sm" style="background:{pipe.color}"></span>
                      <span class="pipe-name ell">{pipe.name}</span>
                    </div>
                    <div class="pipe-sub-row mono">
                      <span class="faint">{pipe.nodes.length} nodes</span>
                      <span class="cam-tag">{pipe.cameraIds.join(", ")}</span>
                      {#if isRunning}
                        <span class="state-pill running"><span class="live-dot-sm"></span>ACTIVE</span>
                      {:else}
                        <span class="state-pill stored">Stored</span>
                      {/if}
                    </div>
                  </div>
                </div>

                <div class="pipe-row-actions">
                  <button
                    type="button"
                    class="btn sm {isRunning ? 'quiet' : 'pri'}"
                    style="flex:1"
                    disabled={actionBusy}
                    onclick={(e) => {
                      e.stopPropagation();
                      togglePipelineRuntime(pipe.id);
                    }}
                  >
                    <Icon name={isRunning ? "stop" : "play"} />
                    {isRunning ? "Stop" : "Activate"}
                  </button>
                  <button
                    type="button"
                    class="btn sm {isEditing ? 'pri' : 'quiet'}"
                    title="Edit name, icon, color, and cameras"
                    aria-label="Edit {pipe.name}"
                    onclick={(e) => {
                      e.stopPropagation();
                      editingPipeId = isEditing ? null : pipe.id;
                    }}
                  >
                    <Icon name="edit" />
                  </button>
                  {#if pipelines.length > 1}
                    <button
                      type="button"
                      class="btn sm quiet pipe-del-btn"
                      title="Delete pipeline"
                      aria-label="Delete {pipe.name}"
                      onclick={(e) => {
                        e.stopPropagation();
                        deletePipeline(pipe.id);
                      }}
                    >
                      <Icon name="trash" />
                    </button>
                  {/if}
                </div>

                {#if isEditing}
                  <div class="inline-edit-box">
                    <label class="ie-field">
                      <span class="ie-lbl">Name</span>
                      <input
                        class="inp"
                        value={pipe.name}
                        oninput={(e) => {
                          const val = (e.currentTarget as HTMLInputElement).value;
                          mutatePipe((p) => ({ ...p, name: val }), pipe.id);
                        }}
                      />
                    </label>
                    <div class="ie-field">
                      <span class="ie-lbl">Color</span>
                      <div class="pick-row">
                        {#each PIPE_COLORS as c (c)}
                          <button
                            type="button"
                            class="sw-dot-btn"
                            class:on={pipe.color === c}
                            style="background:{c}"
                            aria-label="Color {c}"
                            onclick={() => mutatePipe((p) => ({ ...p, color: c }), pipe.id)}
                          ></button>
                        {/each}
                      </div>
                    </div>
                    <div class="ie-field">
                      <span class="ie-lbl">Icon</span>
                      <div class="pick-row">
                        {#each PIPE_ICONS as ic (ic)}
                          <button
                            type="button"
                            class="btn sm {pipe.icon === ic ? 'pri' : 'quiet'}"
                            aria-label="Icon {ic}"
                            onclick={() => mutatePipe((p) => ({ ...p, icon: ic }), pipe.id)}
                          >
                            <Icon name={ic} />
                          </button>
                        {/each}
                      </div>
                    </div>
                    <div class="ie-field">
                      <span class="ie-lbl">Assigned Cameras</span>
                      <div class="pick-row">
                        {#each availableCamIds as cid (cid)}
                          <button
                            type="button"
                            class="btn sm {pipe.cameraIds.includes(cid) ? 'pri' : 'quiet'}"
                            onclick={() => togglePipeCamera(cid, pipe.id)}
                          >
                            <Icon name="camera" />{cid}
                          </button>
                        {/each}
                      </div>
                    </div>
                    <div style="display:flex;justify-content:flex-end">
                      <button type="button" class="btn sm" onclick={() => (editingPipeId = null)}>Done</button>
                    </div>
                  </div>
                {/if}
              </div>
            {/each}
          </div>

          <!-- Socket Type Legend -->
          <div class="socket-legend">
            <div class="leg-title">
              Socket Types
              <HelpTip text="Each data type uses its own shape and color. Dragging a wire highlights compatible inputs." />
            </div>
            <div class="leg-grid">
              {#each Object.values(SOCKET_META) as sm (sm.type)}
                <span class="leg-item" title={sm.label}>
                  {@render socketSvg(sm.type, 10)}
                  <span>{sm.type}</span>
                </span>
              {/each}
            </div>
          </div>
        </div>
      {:else}
        <!-- Scratch-Style Color-Coded Node Palette -->
        <div class="drawer-body" data-node-library>
          <div class="palette-search">
            <input
              class="inp"
              placeholder="Search nodes (apriltag, hsv, pose…)"
              bind:value={libQuery}
            />
          </div>

          <div class="palette-scroll">
            {#each paletteSections as sec (sec.id)}
              {@const isOpen = Boolean(libQuery.trim()) || Boolean(openCategories[sec.id])}
              <div class="cat-sec">
                <button
                  type="button"
                  class="cat-hdr"
                  style="--cat-color:{sec.color}"
                  aria-expanded={isOpen}
                  onclick={() => toggleCategory(sec.id)}
                >
                  <span class="cat-swatch" style="background:{sec.color}"></span>
                  <span class="cat-title ell">{sec.label}</span>
                  <span class="cat-cnt mono">{sec.items.length}</span>
                  <span class="cat-chev" class:open={isOpen}>▸</span>
                </button>

                {#if isOpen}
                  <div class="cat-nodes">
                    {#each sec.items as item (item.id)}
                      <button
                        type="button"
                        class="pal-card"
                        style="--cat-color:{sec.color}"
                        onclick={() => addNodeFromCatalog(item)}
                      >
                        <div class="pal-card-top">
                          <b class="ell">{item.name}</b>
                          <span class="src-pill src-{item.source.toLowerCase()}">{item.source}</span>
                        </div>
                        <div class="pal-desc">{item.desc}</div>
                        <div class="pal-card-foot">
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
                          <span class="sp"></span>
                          <span class="faint mono" style="font-size:9.5px">+{item.baseUs ?? 500} µs</span>
                        </div>
                      </button>
                    {/each}
                  </div>
                {/if}
              </div>
            {/each}
          </div>
        </div>
      {/if}
    </aside>
  {/if}

  <!-- Main Workspace Area -->
  <section class="panel fill pipe-main" style="min-height:0">
    <!-- Top Bar -->
    <div class="ph pipe-ph">
      <button
        type="button"
        class="btn sm {showLeftPanel ? '' : 'quiet'}"
        title="Toggle Graphs & Node Palette drawer"
        onclick={() => (showLeftPanel = !showLeftPanel)}
      >
        <Icon name="layers" />{showLeftPanel ? "Hide Panel" : "Graphs & Nodes"}
      </button>

      <span class="pipe-dot" style="background:{activePipe.color}"></span>
      <h2 class="ell" style="max-width:170px">{activePipe.name}</h2>

      {#if isActiveRunning}
        <span class="run-pill is-active" data-pipeline-status="active">
          <span class="live-dot"></span>ACTIVE · RUNNING
        </span>
      {:else}
        <span class="run-pill is-stored" data-pipeline-status="stored">STORED</span>
      {/if}

      <button
        type="button"
        class="btn sm {isActiveRunning ? 'quiet' : 'pri'}"
        disabled={actionBusy}
        onclick={() => togglePipelineRuntime(activePipe.id)}
      >
        <Icon name={isActiveRunning ? "stop" : "play"} />
        {isActiveRunning ? "Stop Pipeline" : "Activate"}
      </button>

      <span class="chip neu mono" title="Estimated frame processing time">{totalMs.toFixed(1)} ms · {estFps} fps</span>

      <span class="sp"></span>

      <button
        type="button"
        class="btn sm pri"
        data-new-pipeline
        onclick={openNewPipelineModal}
      >
        <Icon name="plus" />New
      </button>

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
          class="btn sm {showHeatmap ? 'pri' : 'quiet'}"
          title="Toggle per-node execution timing heatmap"
          onclick={() => (showHeatmap = !showHeatmap)}
        >
          <Icon name="thermometer" />Heatmap
        </button>
        <button
          type="button"
          class="btn sm {showTransfers ? 'pri' : 'quiet'}"
          title="Show wire data transfer and format conversions"
          onclick={() => (showTransfers = !showTransfers)}
        >
          <Icon name="activity" />Transfers
        </button>
        <button
          type="button"
          class="btn sm {showMiniPreview ? 'pri' : 'quiet'}"
          title="Toggle floating live annotated preview on canvas"
          onclick={() => (showMiniPreview = !showMiniPreview)}
        >
          <Icon name="camera" />Preview
        </button>
        <button
          type="button"
          class="btn sm {showInspector ? '' : 'quiet'}"
          title="Toggle selected node inspector"
          onclick={() => (showInspector = !showInspector)}
        >
          Inspector
        </button>
        <button type="button" class="btn sm quiet" onclick={autoArrange}>Arrange</button>
        <button
          type="button"
          class="btn sm quiet"
          onclick={() => {
            zoom = 0.86;
            panX = 18;
            panY = 20;
          }}
        >
          Reset
        </button>
      {:else if activeCamera}
        <button
          type="button"
          class="btn sm"
          onclick={() => openPopoutStream(boardId, activeCamera.id, `${activePipe.name} — Live Stream`)}
        >
          <Icon name="external" />Pop-out
        </button>
      {/if}
    </div>

    {#if notice}
      <Notice tone={notice.tone} text={notice.text} style="margin:6px 10px 0" ondismiss={() => (notice = null)} />
    {/if}

    {#if viewMode === "simple"}
      <!-- Pipeline-First Simple View with Live Annotated SVG Overlay -->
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
            <button
              type="button"
              class="btn sm {showOverlay ? 'pri' : 'quiet'}"
              onclick={() => (showOverlay = !showOverlay)}
            >
              <Icon name={showOverlay ? "eye" : "eyeOff"} />
              {showOverlay ? "Annotated Overlay" : "Raw Feed"}
            </button>
            <span class="chip {camStatus === 'live' ? 'ok' : 'neu'} mono">
              {camStatus === "live" ? `Live · ${streamFps} fps` : `${estFps} fps sim`}
            </span>
          </div>

          <div class="simple-video">
            {#if camSrc}
              <img class="simple-img" src={camSrc} alt="Pipeline preview" />
            {:else}
              <div class="stage-synthetic">
                <div class="stage-grid-bg"></div>
                <div class="stage-hint faint">
                  <Icon name="camera" />
                  <span>{activePipe.cameraIds.join(" + ")} · awaiting live video frames (showing annotated detection overlay)</span>
                </div>
              </div>
            {/if}

            {#if showOverlay}
              {@render annotatedOverlaySvg(false)}
            {/if}

            <div class="stage-hud mono">
              <span class="hud-pill {isActiveRunning ? 'ok' : 'neu'}">
                {isActiveRunning ? "ANNOTATED · RUNNING" : "PREVIEW · STORED"}
              </span>
              <span class="hud-pill neu">
                {pipelineKind === "fiducial" ? activeTagFamily : "HSV / Contour"} · {liveDetections.length} locked
              </span>
            </div>
          </div>

          <!-- Live Detections Table -->
          <div class="det-card">
            <div class="det-head">
              <b>Live Detections</b>
              <span class="chip ok mono">{liveDetections.length} targets</span>
              <span class="sp"></span>
              <span class="faint mono" style="font-size:10.5px">
                Frame time: {totalMs.toFixed(2)} ms ({totalUs} µs)
              </span>
            </div>
            <div class="det-tbl mono">
              <div class="det-row det-h">
                <span>Target</span><span>Family</span><span>Distance</span><span>Yaw</span><span>Pitch</span><span>Score</span>
              </div>
              {#each liveDetections as d (d.id)}
                <div class="det-row">
                  <b>{d.label}</b>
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

        <!-- Simple Tuning Parameters (auto-surfaced from pipeline nodes, incl. Tag Family dropdown!) -->
        <aside class="simple-tune">
          <div class="tune-head">
            <b>Pipeline Parameters</b>
            <HelpTip text="Tunable parameters surfaced directly from the nodes in this pipeline. Changes update the graph live." />
          </div>
          <div class="tune-scroll">
            {#each activePipe.nodes.filter((n) => n.params.length > 0) as n (n.uid)}
              {@const catCol = CATEGORY_COLOR[n.category] ?? "#64748b"}
              <div class="tune-group" style="border-left:3px solid {catCol}">
                <div class="tune-g-title">
                  <span>{n.name}</span>
                  <span class="src-pill src-{n.source.toLowerCase()}">{n.source}</span>
                </div>
                <div class="tune-params">
                  {#each n.params as param (param.key)}
                    {@render paramEditor(param)}
                  {/each}
                </div>
              </div>
            {/each}
          </div>
        </aside>
      </div>
    {:else}
      <!-- Advanced Node Graph View -->
      <div class="graph-layout" style={graphGridStyle}>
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
            <svg class="wires-svg" width="2800" height="1800">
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

            <!-- Edge Transfer / Conversion Midpoint Pills -->
            {#if showTransfers}
              {#each activePipe.edges as ed (ed.id)}
                {@const fn = activePipe.nodes.find((n) => n.uid === ed.fromNode)}
                {@const tn = activePipe.nodes.find((n) => n.uid === ed.toNode)}
                {#if fn && tn}
                  {@const p1 = portPos(fn, "out", ed.fromPort)}
                  {@const p2 = portPos(tn, "in", ed.toPort)}
                  {@const mx = (p1.x + p2.x) / 2}
                  {@const my = (p1.y + p2.y) / 2}
                  {@const xfer = edgeTransfer(fn, tn, ed)}
                  <div
                    class="xfer-pill tone-{xfer.tone} mono"
                    style="left:{mx}px; top:{my}px"
                  >
                    {xfer.label}
                  </div>
                {/if}
              {/each}
            {/if}

            <!-- Draggable Graph Node Cards -->
            {#each activePipe.nodes as node (node.uid)}
              {@const isSel = node.uid === selectedNodeUid}
              {@const isWireSource = wiring?.fromNode === node.uid}
              {@const hasCompat = wiring ? nodeHasCompatibleInput(node, wiring.fromNode, wiring.type) : true}
              {@const t = timingByUid.get(node.uid) ?? nodeTiming(node)}
              {@const pct = totalUs > 0 ? Math.round((t.avg / totalUs) * 100) : 0}
              {@const heat = heatMeta(pct)}
              {@const catCol = CATEGORY_COLOR[node.category] ?? "#64748b"}
              <div
                class="g-node"
                class:selected={isSel}
                class:heat-on={showHeatmap}
                class:wire-dim={Boolean(wiring && !isWireSource && !hasCompat)}
                style="left:{node.x}px; top:{node.y}px; width:{NODE_W}px; {showHeatmap && !isSel ? `border-color:${heat.color};box-shadow:0 0 0 1px ${heat.color}66, 0 8px 22px rgba(0,0,0,0.45);` : ''}"
                data-graph-node={node.uid}
                role="button"
                tabindex="0"
                onpointerdown={(e) => startNodeDrag(e, node)}
                onkeydown={(e) => {
                  if (e.key === "Enter" || e.key === " ") selectedNodeUid = node.uid;
                }}
              >
                <div
                  class="g-node-head"
                  style="border-top:2.5px solid {showHeatmap ? heat.color : catCol}; {showHeatmap ? `background:${heat.bg};` : ''}"
                >
                  <span class="src-pill src-{node.source.toLowerCase()}">{node.source}</span>
                  <b class="ell">{node.name}</b>
                  <span class="ms-pill mono">{(t.avg / 1000).toFixed(2)}ms</span>
                </div>

                {#if showHeatmap}
                  <div class="node-heat-strip mono">
                    <div class="heat-bar-row">
                      <div class="heat-track">
                        <div class="heat-fill" style="width:{Math.min(100, pct)}%;background:{heat.color}"></div>
                      </div>
                      <span style="color:{heat.color};font-weight:700">{pct}%</span>
                    </div>
                    <div class="heat-stats">
                      <span>a:{t.avg}</span>
                      <span>p50:{t.p50}</span>
                      <span>p90:{t.p90}</span>
                      <span>p99:{t.p99}</span>
                      <span>max:{t.max}</span>
                    </div>
                  </div>
                {/if}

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

          <!-- Heatmap Legend Overlay (Top-Right of Canvas) -->
          {#if showHeatmap}
            <div class="canvas-legend mono">
              <span class="leg-chip" style="--c:#10b981">&lt;15% cool</span>
              <span class="leg-chip" style="--c:#f59e0b">15–32% warm</span>
              <span class="leg-chip" style="--c:#e5484d">&gt;32% hot</span>
              <span class="faint">Total {totalUs} µs</span>
            </div>
          {/if}

          <!-- Optional Mini Live Annotated Preview Overlay (Bottom-Left of Canvas) -->
          {#if showMiniPreview}
            <div
              class="mini-preview"
              role="region"
              aria-label="Live annotated preview"
              onpointerdown={(e) => e.stopPropagation()}
            >
              <div class="mini-prev-hdr">
                <span class="live-dot-sm" style="background:{isActiveRunning ? 'var(--ok)' : 'var(--fg-faint)'}"></span>
                <b>Live Annotated Preview</b>
                <span class="sp"></span>
                <span class="faint mono" style="font-size:10px">{camStatus === "live" ? `${streamFps} fps` : `${estFps} fps`}</span>
                <button
                  type="button"
                  class="mini-close"
                  aria-label="Close mini preview"
                  onclick={() => (showMiniPreview = false)}
                >
                  ×
                </button>
              </div>
              <div class="mini-prev-stage">
                {#if camSrc}
                  <img class="simple-img" src={camSrc} alt="Mini annotated preview" />
                {:else}
                  <div class="stage-grid-bg"></div>
                {/if}
                {@render annotatedOverlaySvg(true)}
              </div>
            </div>
          {/if}

          <!-- Live Minimap Overlay (Bottom-Right) -->
          <div class="minimap" aria-hidden="true">
            <svg viewBox="{miniBounds.minX} {miniBounds.minY} {miniBounds.w} {miniBounds.h}" width="136" height="78">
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
                {@const t = timingByUid.get(n.uid) ?? nodeTiming(n)}
                {@const pct = totalUs > 0 ? Math.round((t.avg / totalUs) * 100) : 0}
                <rect
                  x={n.x}
                  y={n.y}
                  width={NODE_W}
                  height="96"
                  rx="14"
                  fill={n.uid === selectedNodeUid ? "#e5484d" : showHeatmap ? heatMeta(pct).color : "#475569"}
                />
              {/each}
            </svg>
          </div>
        </div>

        <!-- Selected Node Inspector -->
        {#if showInspector}
          <aside class="node-insp">
            {#if selectedNode}
              {@const t = timingByUid.get(selectedNode.uid) ?? nodeTiming(selectedNode)}
              {@const pct = totalUs > 0 ? Math.round((t.avg / totalUs) * 100) : 0}
              {@const heat = heatMeta(pct)}
              <div class="insp-head">
                <div style="flex:1;min-width:0">
                  <div style="display:flex;align-items:center;gap:5px;min-width:0">
                    <span class="src-pill src-{selectedNode.source.toLowerCase()}" style="flex:none">{selectedNode.source}</span>
                    <span class="chip neu mono" style="min-width:0;max-width:100%"><span class="ell">{selectedNode.category}</span></span>
                  </div>
                  <b class="ell" style="display:block;margin-top:4px">{selectedNode.name}</b>
                  <span class="faint mono ell" style="display:block;font-size:10px">{selectedNode.catalogId}</span>
                </div>
                <button type="button" class="btn sm danger" style="flex:none" title="Remove node" onclick={removeSelectedNode}>
                  <Icon name="trash" />
                </button>
              </div>

              <div class="insp-scroll">
                <!-- Per-Node Execution Timing Card (avg / p50 / p90 / p99 / max µs — NO min!) -->
                <div class="insp-timing-card">
                  <div class="insp-timing-top">
                    <span class="sec-lbl">Execution Timing (µs)</span>
                    <span class="mono" style="font-size:10.5px;font-weight:700;color:{heat.color}">{pct}% of frame</span>
                  </div>
                  <div class="heat-track" style="margin:4px 0 6px">
                    <div class="heat-fill" style="width:{Math.min(100, pct)}%;background:{heat.color}"></div>
                  </div>
                  <div class="timing-grid mono">
                    <div><span class="faint">avg</span><b>{t.avg}</b></div>
                    <div><span class="faint">p50</span><b>{t.p50}</b></div>
                    <div><span class="faint">p90</span><b>{t.p90}</b></div>
                    <div><span class="faint">p99</span><b>{t.p99}</b></div>
                    <div><span class="faint">max</span><b>{t.max}</b></div>
                  </div>
                </div>

                {#if selectedNode.params.length > 0}
                  {#each selectedNode.params as param (param.key)}
                    {@render paramEditor(param)}
                  {/each}
                {:else}
                  <div class="faint" style="font-size:11px;padding:6px 0">
                    This node runs with automatic defaults and no manual parameters.
                  </div>
                {/if}

                <div class="io-summary">
                  <div class="sec-lbl">Inputs ({selectedNode.inputs.length})</div>
                  {#each selectedNode.inputs as p, i (`si-${i}`)}
                    <div class="io-row mono">
                      {@render socketSvg(p.type, 11)}
                      <span>{p.name}</span>
                      <span class="sp"></span>
                      <span class="faint">{p.type}</span>
                    </div>
                  {/each}
                  <div class="sec-lbl" style="margin-top:6px">Outputs ({selectedNode.outputs.length})</div>
                  {#each selectedNode.outputs as p, i (`so-${i}`)}
                    <div class="io-row mono">
                      {@render socketSvg(p.type, 11)}
                      <span>{p.name}</span>
                      <span class="sp"></span>
                      <span class="faint">{p.type}</span>
                    </div>
                  {/each}
                </div>
              </div>
            {:else}
              <div class="empty-box" style="margin:auto;padding:16px">
                <div>Select any node in the graph to tune parameters and inspect execution timing.</div>
              </div>
            {/if}
          </aside>
        {/if}
      </div>
    {/if}
  </section>
</div>

<!-- Spacious Centered "New Pipeline" Modal -->
{#if showNewModal}
  <div
    class="modal-backdrop"
    role="presentation"
    onclick={(e) => {
      if (e.target === e.currentTarget) showNewModal = false;
    }}
    onkeydown={(e) => {
      if (e.key === "Escape") showNewModal = false;
    }}
  >
    <div class="modal-card" role="dialog" aria-modal="true" aria-label="Create new pipeline">
      <div class="modal-hdr">
        <div>
          <h3>New Vision Pipeline</h3>
          <p class="faint" style="margin:2px 0 0;font-size:12px">
            Start from a curated template, a blank canvas, or clone an existing graph from this board or another connected device.
          </p>
        </div>
        <button type="button" class="btn sm quiet" aria-label="Close dialog" onclick={() => (showNewModal = false)}>
          <Icon name="x" />
        </button>
      </div>

      <!-- 4 Crisp Creation Source Tabs -->
      <div class="src-tabs" role="tablist" aria-label="Pipeline creation source">
        <button
          type="button"
          role="tab"
          aria-selected={newSource === "template"}
          class="src-tab"
          class:on={newSource === "template"}
          onclick={() => (newSource = "template")}
        >
          <Icon name="layers" />
          <span>Templates</span>
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={newSource === "blank"}
          class="src-tab"
          class:on={newSource === "blank"}
          onclick={() => (newSource = "blank")}
        >
          <Icon name="plus" />
          <span>Blank Graph</span>
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={newSource === "clone-local"}
          class="src-tab"
          class:on={newSource === "clone-local"}
          onclick={() => (newSource = "clone-local")}
        >
          <Icon name="copy" />
          <span>Clone Existing</span>
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={newSource === "clone-device"}
          class="src-tab"
          class:on={newSource === "clone-device"}
          onclick={() => (newSource = "clone-device")}
        >
          <Icon name="chip" />
          <span>From Connected Device</span>
        </button>
      </div>

      <div class="modal-body">
        {#if newSource === "template"}
          <div class="tpl-grid">
            {#each TEMPLATES as tpl (tpl.id)}
              <button
                type="button"
                class="tpl-card"
                class:on={newTemplate === tpl.id}
                onclick={() => selectTemplateCard(tpl)}
              >
                <div class="tpl-top">
                  <span
                    class="pipe-ico"
                    style="color:{tpl.color};background:{tpl.color}1e;border-color:{tpl.color}55"
                  >
                    <Icon name={tpl.icon} />
                  </span>
                  <div style="min-width:0;flex:1">
                    <b>{tpl.name}</b>
                    <div class="faint mono" style="font-size:10px">{tpl.badge} · {tpl.nodesCount} nodes</div>
                  </div>
                </div>
                <p class="tpl-desc">{tpl.desc}</p>
              </button>
            {/each}
          </div>
        {:else if newSource === "blank"}
          <div class="blank-card">
            <span class="pipe-ico" style="color:#38bdf8;background:rgba(56,189,248,0.14);border-color:rgba(56,189,248,0.4)">
              <Icon name="camera" />
            </span>
            <div>
              <b>Blank Vision Graph</b>
              <p class="faint" style="margin:4px 0 0;font-size:12px">
                Starts with a single <code>Camera Input</code> node so you can build and wire a custom pipeline from scratch using the Node Palette.
              </p>
            </div>
          </div>
        {:else if newSource === "clone-local"}
          <div class="clone-list">
            {#each pipelines as pipe (pipe.id)}
              <button
                type="button"
                class="clone-row"
                class:on={cloneLocalId === pipe.id}
                onclick={() => {
                  cloneLocalId = pipe.id;
                  newPipeColor = pipe.color;
                  newPipeIcon = pipe.icon;
                }}
              >
                <span
                  class="pipe-ico"
                  style="color:{pipe.color};background:{pipe.color}1e;border-color:{pipe.color}55"
                >
                  <Icon name={pipe.icon} />
                </span>
                <div style="min-width:0;flex:1;text-align:left">
                  <b>{pipe.name}</b>
                  <div class="faint mono" style="font-size:10.5px">
                    {pipe.nodes.length} nodes · {pipe.edges.length} wires · {pipe.cameraIds.join(", ")}
                  </div>
                </div>
                {#if runningPipeId === pipe.id}
                  <span class="state-pill running">ACTIVE</span>
                {:else}
                  <span class="state-pill stored">Stored</span>
                {/if}
              </button>
            {/each}
          </div>
        {:else}
          <!-- Clone From Connected Device -->
          {#if otherDevices.length === 0}
            <div class="blank-card">
              <span class="pipe-ico" style="color:var(--fg-muted);background:var(--inset);border-color:var(--hairline)">
                <Icon name="chip" />
              </span>
              <div>
                <b>No other connected devices found</b>
                <p class="faint" style="margin:4px 0 0;font-size:12px">
                  Connect another vision board over USB or Ethernet to clone pipelines directly across devices.
                </p>
              </div>
            </div>
          {:else}
            <div class="remote-grid">
              <div class="remote-col">
                <div class="sec-lbl" style="margin-bottom:6px">1. Select Source Device</div>
                <div class="clone-list">
                  {#each otherDevices as dev (dev.id)}
                    <button
                      type="button"
                      class="clone-row"
                      class:on={selectedRemoteDevice?.id === dev.id}
                      onclick={() => (cloneDeviceId = dev.id)}
                    >
                      <span class="live-dot-sm" style="background:{dev.online ? 'var(--ok)' : 'var(--fg-faint)'}"></span>
                      <div style="min-width:0;flex:1;text-align:left">
                        <b class="ell" style="display:block">{dev.name}</b>
                        <span class="faint mono" style="font-size:10px">{dev.model}{dev.ip ? ` · ${dev.ip}` : ""}</span>
                      </div>
                      <span class="chip {dev.online ? 'ok' : 'neu'}">{dev.online ? "Online" : "Offline"}</span>
                    </button>
                  {/each}
                </div>
              </div>

              <div class="remote-col">
                <div class="sec-lbl" style="margin-bottom:6px">2. Select Pipeline to Clone</div>
                {#if selectedRemoteDevice}
                  <div class="clone-list">
                    {#each selectedRemoteDevice.pipelines as rp (rp.key)}
                      <button
                        type="button"
                        class="clone-row"
                        class:on={cloneDevicePipe === rp.key}
                        onclick={() => (cloneDevicePipe = rp.key)}
                      >
                        <div style="min-width:0;flex:1;text-align:left">
                          <b>{rp.name}</b>
                          <div class="faint mono" style="font-size:10px">{rp.nodes} nodes</div>
                        </div>
                        <span class="state-pill {rp.badge === 'ACTIVE' ? 'running' : 'stored'}">{rp.badge}</span>
                      </button>
                    {/each}
                  </div>
                {/if}
              </div>
            </div>
          {/if}
        {/if}

        <!-- Identity & Style Settings -->
        <div class="modal-meta-grid">
          <label class="ie-field" style="grid-column: 1 / -1">
            <span class="ie-lbl">Pipeline Name</span>
            <input
              class="inp"
              placeholder="e.g. Reef AprilTag Pose"
              bind:value={newPipeName}
              onkeydown={(e) => {
                if (e.key === "Enter") createPipeline();
              }}
            />
          </label>

          <div class="ie-field">
            <span class="ie-lbl">Color Accent</span>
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
          </div>

          <div class="ie-field">
            <span class="ie-lbl">Icon</span>
            <div class="pick-row">
              {#each PIPE_ICONS as ic (ic)}
                <button
                  type="button"
                  class="btn sm {newPipeIcon === ic ? 'pri' : 'quiet'}"
                  aria-label="Icon {ic}"
                  onclick={() => (newPipeIcon = ic)}
                >
                  <Icon name={ic} />
                </button>
              {/each}
            </div>
          </div>
        </div>
      </div>

      <div class="modal-ftr">
        <label class="chk-row">
          <input type="checkbox" bind:checked={activateOnCreate} />
          <span>Activate immediately on {boardName}</span>
        </label>
        <span class="sp"></span>
        <button type="button" class="btn quiet" onclick={() => (showNewModal = false)}>Cancel</button>
        <button
          type="button"
          class="btn pri"
          disabled={newSource === "clone-device" && otherDevices.length === 0}
          onclick={createPipeline}
        >
          <Icon name="plus" />Create Pipeline
        </button>
      </div>
    </div>
  </div>
{/if}

<style>
  .pipe-shell {
    flex: 1;
    min-height: 0;
    min-width: 0;
    display: grid;
    grid-template-columns: 236px minmax(0, 1fr);
    gap: 10px;
    overflow: hidden;
  }
  .pipe-shell.no-drawer {
    grid-template-columns: minmax(0, 1fr);
  }

  /* ── Unified Left Drawer (Graphs | Node Palette) ── */
  .left-drawer {
    display: flex;
    flex-direction: column;
    overflow: hidden;
    min-width: 0;
  }
  .drawer-tabs {
    display: grid;
    grid-template-columns: 1fr 1fr;
    border-bottom: 1px solid var(--hairline);
    background: var(--inset);
    padding: 4px;
    gap: 4px;
  }
  .d-tab {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 5px;
    height: 28px;
    padding: 0 6px;
    border-radius: 5px;
    border: 1px solid transparent;
    background: transparent;
    color: var(--fg-muted);
    font-size: 11.5px;
    font-weight: 600;
    cursor: pointer;
    transition: background 0.12s, color 0.12s, border-color 0.12s;
  }
  .d-tab:hover {
    color: var(--fg);
    background: var(--glass-hover);
  }
  .d-tab.on {
    background: var(--glass);
    color: var(--fg);
    border-color: var(--glass-border-strong);
  }
  .d-cnt {
    font-size: 10px;
    color: var(--fg-faint);
    background: var(--inset);
    padding: 0 5px;
    border-radius: 999px;
  }
  .drawer-body {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .graphs-subbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 7px 10px;
    border-bottom: 1px solid var(--hairline);
    background: var(--inset);
  }
  .pipe-list {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 6px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .pipe-wrap {
    border-radius: 6px;
    border: 1px solid var(--hairline);
    background: var(--glass);
    overflow: hidden;
    transition: border-color 0.12s;
  }
  .pipe-wrap.on {
    border-color: var(--accent);
    background: var(--glass-hover);
  }
  .pipe-item {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 7px 8px 5px;
    cursor: pointer;
  }
  .pipe-ico {
    width: 28px;
    height: 28px;
    border-radius: 6px;
    border: 1px solid;
    display: grid;
    place-items: center;
    flex-shrink: 0;
  }
  .pipe-meta {
    min-width: 0;
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .pipe-title-row {
    display: flex;
    align-items: center;
    gap: 5px;
    min-width: 0;
  }
  .pipe-dot-sm {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    flex-shrink: 0;
  }
  .pipe-name {
    font-size: 12px;
    font-weight: 600;
    color: var(--fg);
  }
  .pipe-sub-row {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 4px;
    font-size: 9.5px;
  }
  .cam-tag {
    padding: 0 4px;
    border-radius: 3px;
    background: var(--inset);
    border: 1px solid var(--hairline);
    color: var(--fg-muted);
  }
  .state-pill {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 1px 5px;
    border-radius: 999px;
    font-size: 9px;
    font-weight: 700;
    letter-spacing: 0.03em;
  }
  .state-pill.running {
    background: var(--ok-bg);
    color: var(--ok-fg);
  }
  .state-pill.stored {
    background: var(--inset);
    color: var(--fg-faint);
    border: 1px solid var(--hairline);
  }
  .pipe-row-actions {
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 0 7px 7px;
  }
  .pipe-del-btn:hover {
    color: var(--err-fg);
  }
  .inline-edit-box {
    border-top: 1px solid var(--hairline);
    background: var(--inset);
    padding: 8px;
    display: flex;
    flex-direction: column;
    gap: 7px;
  }
  .ie-field {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .ie-lbl {
    font-size: 10px;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--fg-faint);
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

  /* ── Scratch-Style Node Palette ── */
  .palette-search {
    padding: 8px;
    border-bottom: 1px solid var(--hairline);
    background: var(--inset);
  }
  .palette-scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 6px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .cat-sec {
    border-radius: 6px;
    border: 1px solid var(--hairline);
    background: var(--glass);
    overflow: hidden;
  }
  .cat-hdr {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 7px;
    padding: 7px 8px;
    border: 0;
    border-left: 3px solid var(--cat-color);
    background: var(--inset);
    color: var(--fg);
    font-size: 11.5px;
    font-weight: 700;
    cursor: pointer;
    text-align: left;
  }
  .cat-hdr:hover {
    background: var(--glass-hover);
  }
  .cat-swatch {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    flex-shrink: 0;
  }
  .cat-title {
    flex: 1;
    min-width: 0;
  }
  .cat-cnt {
    font-size: 10px;
    color: var(--fg-faint);
  }
  .cat-chev {
    font-size: 10px;
    color: var(--fg-faint);
    transition: transform 0.14s;
  }
  .cat-chev.open {
    transform: rotate(90deg);
  }
  .cat-nodes {
    padding: 5px;
    display: flex;
    flex-direction: column;
    gap: 5px;
  }
  .pal-card {
    text-align: left;
    padding: 6px 8px;
    border-radius: 5px;
    border: 1px solid var(--hairline);
    border-left: 3px solid var(--cat-color);
    background: var(--bg);
    color: var(--fg);
    cursor: pointer;
    display: flex;
    flex-direction: column;
    gap: 3px;
    transition: border-color 0.12s, background 0.12s;
  }
  .pal-card:hover {
    border-color: var(--cat-color);
    background: var(--glass-hover);
  }
  .pal-card-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 5px;
    font-size: 11.5px;
  }
  .pal-desc {
    font-size: 10.5px;
    line-height: 1.32;
    color: var(--fg-muted);
  }
  .pal-card-foot {
    display: flex;
    align-items: center;
    gap: 4px;
    margin-top: 2px;
  }
  .lib-socks {
    display: inline-flex;
    align-items: center;
    gap: 3px;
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
    margin-bottom: 5px;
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

  /* ── Main Header & Runtime Status ── */
  .pipe-main {
    display: flex;
    flex-direction: column;
    overflow: hidden;
    min-width: 0;
  }
  .pipe-ph {
    height: auto;
    min-height: 40px;
    padding: 6px 10px;
    flex-wrap: wrap;
    gap: 6px;
  }
  .pipe-dot {
    width: 9px;
    height: 9px;
    border-radius: 50%;
    flex-shrink: 0;
  }
  .run-pill {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 2px 8px;
    border-radius: 999px;
    font-size: 10px;
    font-weight: 700;
    letter-spacing: 0.04em;
    white-space: nowrap;
  }
  .run-pill.is-active {
    background: var(--ok-bg);
    color: var(--ok-fg);
    border: 1px solid rgba(16, 185, 129, 0.35);
  }
  .run-pill.is-stored {
    background: var(--inset);
    color: var(--fg-muted);
    border: 1px solid var(--glass-border);
  }
  .live-dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--ok-fg);
    box-shadow: 0 0 0 0 rgba(16, 185, 129, 0.7);
    animation: pulse-dot 1.8s infinite;
  }
  .live-dot-sm {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--ok-fg);
    flex-shrink: 0;
  }
  @keyframes pulse-dot {
    0% { box-shadow: 0 0 0 0 rgba(16, 185, 129, 0.65); }
    70% { box-shadow: 0 0 0 6px rgba(16, 185, 129, 0); }
    100% { box-shadow: 0 0 0 0 rgba(16, 185, 129, 0); }
  }
  .mode-seg {
    display: inline-flex;
    gap: 3px;
    padding: 2px;
    border-radius: 5px;
    background: var(--bg);
    border: 1px solid var(--hairline);
  }

  /* ── Simple View & Annotated Stage ── */
  .simple-grid {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(0, 1fr) 300px;
    overflow: hidden;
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
    min-width: 0;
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
    position: relative;
    flex: 1;
    min-height: 220px;
    background: #06080c;
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
  }
  .simple-img {
    width: 100%;
    height: 100%;
    object-fit: contain;
    display: block;
  }
  .stage-synthetic {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: flex-end;
    justify-content: center;
    padding-bottom: 14px;
  }
  .stage-grid-bg {
    position: absolute;
    inset: 0;
    background-color: #070a10;
    background-image:
      linear-gradient(to right, rgba(255, 255, 255, 0.04) 1px, transparent 1px),
      linear-gradient(to bottom, rgba(255, 255, 255, 0.04) 1px, transparent 1px);
    background-size: 32px 32px;
  }
  .stage-hint {
    position: relative;
    z-index: 1;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 11px;
    padding: 4px 10px;
    border-radius: 999px;
    background: rgba(11, 15, 22, 0.8);
    border: 1px solid rgba(255, 255, 255, 0.1);
  }
  .annot-svg {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    pointer-events: none;
    z-index: 2;
  }
  .stage-hud {
    position: absolute;
    top: 10px;
    left: 10px;
    z-index: 3;
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    pointer-events: none;
  }
  .hud-pill {
    font-size: 10px;
    font-weight: 700;
    padding: 3px 8px;
    border-radius: 4px;
    backdrop-filter: blur(6px);
  }
  .hud-pill.ok {
    background: rgba(16, 185, 129, 0.22);
    color: #34d399;
    border: 1px solid rgba(16, 185, 129, 0.45);
  }
  .hud-pill.neu {
    background: rgba(15, 23, 42, 0.78);
    color: #e2e8f0;
    border: 1px solid rgba(255, 255, 255, 0.14);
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
    overflow-x: auto;
  }
  .det-row {
    display: grid;
    grid-template-columns: 72px 84px 76px 64px 64px 1fr;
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
    min-width: 0;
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
    padding: 10px;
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
    margin-bottom: 7px;
  }
  .tune-params {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .param-sel-row {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .param-sel-lbl {
    font-size: 11px;
    font-weight: 600;
    color: var(--fg-muted);
  }
  .param-sel {
    width: 100%;
  }

  /* ── Source Pills ── */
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

  /* ── Advanced Graph Canvas ── */
  .graph-layout {
    flex: 1;
    min-height: 0;
    min-width: 0;
    display: grid;
    overflow: hidden;
  }
  .graph-canvas {
    position: relative;
    overflow: hidden;
    min-width: 0;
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

  /* Edge Transfer Pills */
  .xfer-pill {
    position: absolute;
    transform: translate(-50%, -50%);
    pointer-events: none;
    font-size: 9.5px;
    font-weight: 700;
    padding: 2px 7px;
    border-radius: 999px;
    white-space: nowrap;
    box-shadow: 0 2px 8px rgba(0, 0, 0, 0.55);
    z-index: 4;
  }
  .xfer-pill.tone-zero {
    background: #0d261d;
    color: #34d399;
    border: 1px solid rgba(16, 185, 129, 0.55);
  }
  .xfer-pill.tone-conv {
    background: #2a1f0b;
    color: #fbbf24;
    border: 1px solid rgba(245, 158, 11, 0.55);
  }
  .xfer-pill.tone-dma {
    background: #231434;
    color: #c084fc;
    border: 1px solid rgba(168, 85, 247, 0.55);
  }
  .xfer-pill.tone-cpu {
    background: #0d2233;
    color: #38bdf8;
    border: 1px solid rgba(56, 189, 248, 0.55);
  }
  .xfer-pill.tone-net {
    background: #2f1218;
    color: #ff7b80;
    border: 1px solid rgba(229, 72, 77, 0.55);
  }

  /* Graph Nodes & Heatmap */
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
  .g-node.selected {
    border-color: var(--accent);
    box-shadow: 0 0 0 2px rgba(229, 72, 77, 0.4), 0 10px 26px rgba(0, 0, 0, 0.55);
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
  .node-heat-strip {
    height: 46px;
    box-sizing: border-box;
    padding: 5px 9px;
    border-bottom: 1px solid #232b36;
    background: rgba(9, 12, 17, 0.65);
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: 4px;
    font-size: 9px;
    color: #cbd5e1;
  }
  .heat-bar-row {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 9.5px;
  }
  .heat-track {
    flex: 1;
    height: 5px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.1);
    overflow: hidden;
  }
  .heat-fill {
    height: 100%;
    border-radius: 999px;
    transition: width 0.2s ease;
  }
  .heat-stats {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    gap: 2px 4px;
    font-size: 7.5px;
    color: #94a3b8;
    line-height: 1.25;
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

  .canvas-legend {
    position: absolute;
    top: 10px;
    right: 12px;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 5px 10px;
    border-radius: 6px;
    background: rgba(11, 14, 19, 0.88);
    border: 1px solid var(--glass-border-strong);
    font-size: 10px;
    color: #e2e8f0;
    pointer-events: none;
  }
  .leg-chip {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }
  .leg-chip::before {
    content: "";
    width: 8px;
    height: 8px;
    border-radius: 2px;
    background: var(--c);
  }

  /* Mini Live Annotated Preview */
  .mini-preview {
    position: absolute;
    left: 12px;
    bottom: 12px;
    width: 264px;
    border-radius: 8px;
    border: 1px solid var(--glass-border-strong);
    background: rgba(11, 14, 19, 0.94);
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.6);
    overflow: hidden;
    z-index: 6;
  }
  .mini-prev-hdr {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 5px 8px;
    font-size: 11px;
    color: #f1f5f9;
    border-bottom: 1px solid rgba(255, 255, 255, 0.08);
  }
  .mini-close {
    border: 0;
    background: transparent;
    color: #94a3b8;
    font-size: 14px;
    cursor: pointer;
    padding: 0 3px;
  }
  .mini-close:hover {
    color: #fff;
  }
  .mini-prev-stage {
    position: relative;
    width: 100%;
    aspect-ratio: 16 / 9;
    background: #06080c;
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

  /* ── Inspector ── */
  .node-insp {
    border-left: 1px solid var(--hairline);
    background: var(--inset);
    display: flex;
    flex-direction: column;
    min-height: 0;
    min-width: 0;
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
    gap: 10px;
  }
  .insp-timing-card {
    padding: 8px 10px;
    border-radius: 6px;
    border: 1px solid var(--hairline);
    background: var(--glass);
  }
  .insp-timing-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
  }
  .timing-grid {
    display: grid;
    grid-template-columns: repeat(5, minmax(0, 1fr));
    gap: 4px;
    text-align: center;
    font-size: 10px;
  }
  .timing-grid div {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 3px 2px;
    border-radius: 4px;
    background: var(--inset);
  }
  .timing-grid b {
    font-size: 10.5px;
    color: var(--fg);
  }
  .io-summary {
    margin-top: 4px;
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

  /* ── Spacious Centered "New Pipeline" Modal ── */
  .modal-backdrop {
    position: fixed;
    inset: 0;
    z-index: 80;
    background: rgba(6, 9, 14, 0.68);
    backdrop-filter: blur(4px);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 16px;
  }
  .modal-card {
    width: min(680px, 100%);
    max-height: calc(100vh - 36px);
    display: flex;
    flex-direction: column;
    border-radius: 10px;
    border: 1px solid var(--glass-border-strong);
    background: var(--glass);
    color: var(--fg);
    box-shadow: 0 20px 56px rgba(0, 0, 0, 0.55);
    overflow: hidden;
  }
  .modal-hdr {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 12px;
    padding: 14px 18px;
    border-bottom: 1px solid var(--hairline);
  }
  .modal-hdr h3 {
    margin: 0;
    font-size: 15px;
    font-weight: 700;
  }
  .src-tabs {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 6px;
    padding: 10px 18px;
    background: var(--inset);
    border-bottom: 1px solid var(--hairline);
  }
  @media (max-width: 640px) {
    .src-tabs {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }
  .src-tab {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    height: 32px;
    padding: 0 8px;
    border-radius: 6px;
    border: 1px solid var(--hairline);
    background: var(--glass);
    color: var(--fg-muted);
    font-size: 11.5px;
    font-weight: 600;
    cursor: pointer;
    white-space: nowrap;
  }
  .src-tab:hover {
    color: var(--fg);
    background: var(--glass-hover);
  }
  .src-tab.on {
    border-color: var(--accent);
    background: var(--accent-tint);
    color: var(--fg);
  }
  .modal-body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 16px 18px;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  .tpl-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 10px;
  }
  @media (max-width: 600px) {
    .tpl-grid {
      grid-template-columns: 1fr;
    }
  }
  .tpl-card {
    text-align: left;
    padding: 11px 12px;
    border-radius: 8px;
    border: 1px solid var(--hairline);
    background: var(--inset);
    color: var(--fg);
    cursor: pointer;
    display: flex;
    flex-direction: column;
    gap: 7px;
    transition: border-color 0.12s, background 0.12s;
  }
  .tpl-card:hover {
    background: var(--glass-hover);
    border-color: var(--glass-border-strong);
  }
  .tpl-card.on {
    border-color: var(--accent);
    background: var(--accent-tint);
  }
  .tpl-top {
    display: flex;
    align-items: center;
    gap: 9px;
    font-size: 12.5px;
  }
  .tpl-desc {
    margin: 0;
    font-size: 11.5px;
    line-height: 1.4;
    color: var(--fg-muted);
  }
  .blank-card {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 14px;
    border-radius: 8px;
    border: 1px solid var(--hairline);
    background: var(--inset);
  }
  .clone-list {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .clone-row {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 9px 11px;
    border-radius: 7px;
    border: 1px solid var(--hairline);
    background: var(--inset);
    color: var(--fg);
    cursor: pointer;
  }
  .clone-row:hover {
    background: var(--glass-hover);
  }
  .clone-row.on {
    border-color: var(--accent);
    background: var(--accent-tint);
  }
  .remote-grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 12px;
  }
  @media (max-width: 600px) {
    .remote-grid {
      grid-template-columns: 1fr;
    }
  }
  .remote-col {
    min-width: 0;
  }
  .modal-meta-grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 12px;
    padding-top: 12px;
    border-top: 1px solid var(--hairline);
  }
  .modal-ftr {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 12px 18px;
    border-top: 1px solid var(--hairline);
    background: var(--inset);
  }
  .chk-row {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    color: var(--fg-muted);
    cursor: pointer;
  }
  .sp {
    flex: 1;
  }
</style>
