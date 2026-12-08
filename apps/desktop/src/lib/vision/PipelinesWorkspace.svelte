<script lang="ts">
  // Vision Pipeline Studio & Node Graph Editor:
  // - Unified collapsible left drawer (Graphs | Nodes tabs) with Scratch-style color-coded categories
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
  import ActivePipelinesBar, { type ResultTab } from "./ActivePipelinesBar.svelte";
  import MlOverlay, { hasLiveMlContent, type MlPayload } from "./MlOverlay.svelte";
  import { call } from "../api/client";
  import { IS_WEB_MODE } from "../api/mode";
  import { inventory, topic } from "../stores/app.svelte";
  import { followBoardTopic } from "../api/live";
  import type { BoardCamera, BoardDevice, BoardView } from "../board/types";
  import {
    cameraMatchesTarget,
    filterRealCameras,
    findMatchingCamera,
    isStereoCameraCandidate,
    openPopoutStream,
    startCameraStream,
    styxListEntries,
    styxPreviewTopic,
  } from "./cameraStream";
  import {
    CATEGORY_COLOR,
    EIDOS_CATALOG,
    PALETTE_CATEGORIES,
    SOCKET_META,
    inferPaletteCategory,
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
    appUrl = null,
    onNavigate,
  }: {
    boardId: string;
    boardName?: string;
    online?: boolean;
    hardware?: BoardDevice[];
    cameras?: BoardCamera[];
    appUrl?: string | null;
    onNavigate?: (ws: ResultTab) => void;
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

  // ── On-Board AI Models Manager (`/api/models`: GET, PUT, DELETE) ───────────
  type BoardModelEntry = {
    name: string;
    path: string;
    size_bytes: number;
    kind: string;
    modified_ms?: number;
  };
  let showModelsModal = $state(false);
  let modelsLoading = $state(false);
  let modelsBusy = $state(false);
  let modelsError = $state<string | null>(null);
  let modelsSimulated = $state(false);
  let boardModels = $state<BoardModelEntry[]>([]);

  const modelsEndpointBase = $derived.by(() => {
    if (IS_WEB_MODE) return "";
    if (appUrl && /^https?:\/\//i.test(appUrl)) return appUrl.replace(/\/+$/, "");
    return null;
  });

  function defaultDemoModels(): BoardModelEntry[] {
    return [
      { name: "yolov8n_gamepiece_int8.tflite", path: "/data/models/yolov8n_gamepiece_int8.tflite", size_bytes: 3_412_480, kind: "tflite" },
      { name: "mobilenet_v2_int8.tflite", path: "/data/models/mobilenet_v2_int8.tflite", size_bytes: 2_614_272, kind: "tflite" },
      { name: "gamepiece_labels.txt", path: "/data/models/gamepiece_labels.txt", size_bytes: 64, kind: "labels" },
    ];
  }

  function formatModelBytes(n: number): string {
    if (n >= 1024 * 1024) return `${(n / (1024 * 1024)).toFixed(2)} MiB`;
    if (n >= 1024) return `${(n / 1024).toFixed(1)} KiB`;
    return `${n} B`;
  }

  async function refreshBoardModels() {
    modelsError = null;
    const isSim = boardId.startsWith("simulated:");
    const base = modelsEndpointBase;
    if (isSim || base === null) {
      modelsSimulated = true;
      if (boardModels.length === 0) boardModels = defaultDemoModels();
      return;
    }
    modelsLoading = true;
    try {
      const resp = await fetch(`${base}/api/models`, { method: "GET" });
      if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
      const json = (await resp.json()) as { models?: BoardModelEntry[] };
      boardModels = Array.isArray(json.models) ? json.models : [];
      modelsSimulated = false;
    } catch (err) {
      modelsError = `Could not reach ${base}/api/models (${err instanceof Error ? err.message : String(err)}).`;
      modelsSimulated = false;
    } finally {
      modelsLoading = false;
    }
  }

  function openModelsModal() {
    showModelsModal = true;
    void refreshBoardModels();
  }

  async function uploadBoardModel(ev: Event) {
    const input = ev.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    if (!file) return;
    input.value = "";
    modelsError = null;
    if (file.size === 0) {
      modelsError = "Model file is empty.";
      return;
    }
    if (file.size > 64 * 1024 * 1024) {
      modelsError = "Model exceeds the 64 MiB on-board storage limit.";
      return;
    }
    const cleanName = file.name.replace(/[^a-zA-Z0-9._-]+/g, "_");
    const ext = cleanName.toLowerCase();
    const kind = ext.endsWith(".tflite")
      ? "tflite"
      : ext.endsWith(".onnx")
        ? "onnx"
        : ext.endsWith(".txt") || ext.endsWith(".labels")
          ? "labels"
          : ext.endsWith(".json")
            ? "metadata"
            : null;
    if (!kind) {
      modelsError = "Unsupported file type (allowed: .tflite, .onnx, .txt, .labels, .json).";
      return;
    }

    if (modelsSimulated || modelsEndpointBase === null) {
      const entry: BoardModelEntry = {
        name: cleanName,
        path: `/data/models/${cleanName}`,
        size_bytes: file.size,
        kind,
        modified_ms: Date.now(),
      };
      boardModels = [...boardModels.filter((m) => m.name !== cleanName), entry].sort((a, b) => a.name.localeCompare(b.name));
      notice = { tone: "ok", text: `Uploaded ${cleanName} to /data/models (simulated).` };
      return;
    }

    modelsBusy = true;
    try {
      const buf = await file.arrayBuffer();
      const resp = await fetch(`${modelsEndpointBase}/api/models/${encodeURIComponent(cleanName)}`, {
        method: "PUT",
        headers: { "Content-Type": "application/octet-stream" },
        body: buf,
      });
      if (!resp.ok) {
        const errBody = await resp.text().catch(() => "");
        throw new Error(`HTTP ${resp.status}${errBody ? `: ${errBody}` : ""}`);
      }
      notice = { tone: "ok", text: `Uploaded ${cleanName} to ${boardName} (/data/models/${cleanName}).` };
      await refreshBoardModels();
    } catch (err) {
      modelsError = `Upload failed: ${err instanceof Error ? err.message : String(err)}`;
    } finally {
      modelsBusy = false;
    }
  }

  async function deleteBoardModel(name: string) {
    modelsError = null;
    if (modelsSimulated || modelsEndpointBase === null) {
      boardModels = boardModels.filter((m) => m.name !== name);
      notice = { tone: "info", text: `Deleted ${name} from /data/models.` };
      return;
    }
    modelsBusy = true;
    try {
      const resp = await fetch(`${modelsEndpointBase}/api/models/${encodeURIComponent(name)}`, {
        method: "DELETE",
      });
      if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
      notice = { tone: "info", text: `Deleted ${name} from ${boardName}.` };
      await refreshBoardModels();
    } catch (err) {
      modelsError = `Delete failed: ${err instanceof Error ? err.message : String(err)}`;
    } finally {
      modelsBusy = false;
    }
  }

  function applyModelToNode(entry: BoardModelEntry) {
    const paramKey = entry.kind === "labels" ? "labels_path" : "model_path";
    const targetNode =
      (selectedNode && selectedNode.params.some((p) => p.key === paramKey) ? selectedNode : null) ??
      activePipe.nodes.find((n) => n.params.some((p) => p.key === paramKey)) ??
      null;
    if (targetNode) {
      const param = targetNode.params.find((p) => p.key === paramKey);
      if (param) {
        param.text = entry.path;
        schedulePipelinePatch(targetNode, param, entry.path, true);
      }
      selectedNodeUid = targetNode.uid;
      notice = { tone: "ok", text: `Set ${targetNode.name}.${paramKey} = ${entry.path}` };
      showModelsModal = false;
      return;
    }
    if (typeof navigator !== "undefined" && navigator.clipboard?.writeText) {
      void navigator.clipboard.writeText(entry.path).catch(() => {});
    }
    notice = { tone: "info", text: `Copied ${entry.path} (add a YOLO Detect or Classifier node to auto-fill).` };
  }

  async function runModelOnCamera(entry: BoardModelEntry) {
    const isClassify = /classif|mobilenet|efficientnet|resnet/i.test(entry.name);
    const presetId: TemplateKey = isClassify ? "ml-classify-live" : "ml-detect-live";
    const labelsEntry = boardModels.find((m) => m.kind === "labels");
    const labelsPath = labelsEntry ? labelsEntry.path : "/data/models/labels.txt";

    // Create or switch to a matching local pipeline graph configured with this model
    let targetPipe = pipelines.find((p) => p.id === presetId);
    if (!targetPipe) {
      const built = buildTemplateGraph(`${presetId}_`, presetId);
      const tpl = TEMPLATES.find((t) => t.id === presetId)!;
      targetPipe = {
        id: presetId,
        name: tpl.name,
        icon: tpl.icon,
        color: tpl.color,
        cameraIds: built.cameraIds,
        nodes: built.nodes,
        edges: built.edges,
      };
      pipelines = [...pipelines, targetPipe];
    }
    for (const node of targetPipe.nodes) {
      const mp = node.params.find((p) => p.key === "model_path");
      if (mp) {
        mp.text = entry.path;
        dirtyTextParams.delete(`${targetPipe.id}|${node.uid}|model_path`);
      }
      const lp = node.params.find((p) => p.key === "labels_path");
      if (lp) {
        lp.text = labelsPath;
        dirtyTextParams.delete(`${targetPipe.id}|${node.uid}|labels_path`);
      }
    }
    activePipeId = targetPipe.id;
    showModelsModal = false;

    // Activate the ML preset concurrently (`additive: true`) so existing AprilTag/Depth runs keep running
    if (online && daedalusRpcMissingFor !== boardId) {
      try {
        await call("board.pipeline.activate", {
          id: boardId,
          name: presetId,
          model_path: entry.path,
          labels_path: labelsPath,
          additive: true,
        });
        if (!runningPipeIds.includes(presetId)) {
          runningPipeIds = [...runningPipeIds, presetId];
        }
        hasLiveDaedalus = true;
        window.dispatchEvent(new CustomEvent("atlas:pipelines-changed", { detail: { boardId } }));
        notice = { tone: "ok", text: `Running ${entry.name} live via "${presetId}" on ${boardName}.` };
        return;
      } catch (err) {
        if (!isRpcMissingError(err) && hasLiveDaedalus) {
          notice = { tone: "err", text: `Could not activate "${presetId}": ${err instanceof Error ? err.message : String(err)}` };
          return;
        }
      }
    }
    if (!runningPipeIds.includes(presetId)) {
      runningPipeIds = [...runningPipeIds, presetId];
    }
    notice = { tone: "ok", text: `Configured "${presetId}" with ${entry.path}.` };
  }

  let liveMlPayload = $state<MlPayload | null>(null);
  let apriltagSourceCamera = $state<string | null>(null);
  let depthSourceCamera = $state<string | null>(null);

  type LiveDetection = {
    id: number;
    label: string;
    family: string;
    poseX: number;
    poseY: number;
    poseZ: number;
    distM: number;
    yawDeg: number;
    pitchDeg: number;
    hamming?: number;
    margin: number;
    x: number;
    y: number;
    w: number;
    h: number;
    corners?: [number, number][];
  };

  type TransferBadge = {
    label: string;
    tone: "zero" | "conv" | "dma" | "cpu" | "net";
  };

  type NewPipeSource = "template" | "blank" | "clone-local" | "clone-device";
  type TemplateKey =
    | "apriltag"
    | "hsv"
    | "multicam"
    | "stereo-mapping-3d-live"
    | "stereo-depth-live"
    | "mono-depth-live"
    | "mapping-3d-live"
    | "ml-detect-live"
    | "ml-classify-live"
    | "contour";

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
      id: "stereo-mapping-3d-live",
      name: "Stereo 3D Reconstruction",
      desc: "Synchronized stereo pair dense depth cloud + live 3D map reconstruction (`stereo-mapping-3d-live`) with IMU fusion.",
      icon: "cube",
      color: "#06b6d4",
      nodesCount: 5,
      badge: "Stereo · 3D Map",
    },
    {
      id: "stereo-depth-live",
      name: "Stereo Depth Cloud",
      desc: "Metric stereo disparity depth cloud (`stereo-depth-live`) rendered live in Robot & Field Space.",
      icon: "layers",
      color: "#0284c7",
      nodesCount: 3,
      badge: "Stereo Depth",
    },
    {
      id: "mono-depth-live",
      name: "Mono Depth Cloud",
      desc: "Single-camera monocular keyframe depth cloud (`mono-depth-live`) with live IMU fusion.",
      icon: "locate",
      color: "#0ea5e9",
      nodesCount: 4,
      badge: "Mono Depth",
    },
    {
      id: "mapping-3d-live",
      name: "3D SLAM Mapping",
      desc: "Sparse 3D feature map & keyframe trajectory reconstruction (`mapping-3d-live`) with live IMU fusion.",
      icon: "grid",
      color: "#14b8a6",
      nodesCount: 5,
      badge: "3D SLAM · Map",
    },
    {
      id: "ml-detect-live",
      name: "AI YOLO Object Detection",
      desc: "Real-time YOLOv5/v8/v11 INT8 TFLite 2D object detection (`ml-detect-live`) on CPU or Edge TPU NPU.",
      icon: "cube",
      color: "#8b5cf6",
      nodesCount: 3,
      badge: "AI · YOLO 2D",
    },
    {
      id: "ml-classify-live",
      name: "AI Image Classification",
      desc: "Real-time TFLite top-K image classification (`ml-classify-live`) with live probability bars on CPU or NPU.",
      icon: "bolt",
      color: "#7c3aed",
      nodesCount: 3,
      badge: "AI · Classify",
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
      ...(p.text !== undefined ? { text: p.text, placeholder: p.placeholder } : {}),
    };
  }

  function makeNode(uid: string, catalogId: string, x: number, y: number, overrideUs?: number): GraphNode {
    const def =
      EIDOS_CATALOG.find((n) => n.id === catalogId) ??
      EIDOS_CATALOG[0]!;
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
          { id: `${prefix}e1`, fromNode: `${prefix}1`, fromPort: 0, toNode: `${prefix}2`, toPort: 0, type: "Frame" },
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
    if (kind === "stereo-mapping-3d-live") {
      return {
        cameraIds: ["cam0", "cam1"],
        nodes: [
          makeNode(`${prefix}1`, "styx.stereo_source", 24, 72, 1380),
          makeNode(`${prefix}2`, "lemnos.orientation", 24, 232, 35),
          makeNode(`${prefix}3`, "eidos:depth.stereo_sgbm", 300, 120, 4100),
          makeNode(`${prefix}4`, "eidos:export.depth_json", 576, 68, 180),
          makeNode(`${prefix}5`, "eidos:export.map_json", 576, 214, 140),
        ],
        edges: [
          { id: `${prefix}e1`, fromNode: `${prefix}1`, fromPort: 0, toNode: `${prefix}3`, toPort: 0, type: "Frame" },
          { id: `${prefix}e2`, fromNode: `${prefix}1`, fromPort: 1, toNode: `${prefix}3`, toPort: 1, type: "Frame" },
          { id: `${prefix}e3`, fromNode: `${prefix}2`, fromPort: 0, toNode: `${prefix}3`, toPort: 2, type: "Pose" },
          { id: `${prefix}e4`, fromNode: `${prefix}3`, fromPort: 0, toNode: `${prefix}4`, toPort: 0, type: "Frame" },
          { id: `${prefix}e5`, fromNode: `${prefix}3`, fromPort: 1, toNode: `${prefix}5`, toPort: 0, type: "Pose" },
        ],
      };
    }
    if (kind === "stereo-depth-live") {
      return {
        cameraIds: ["cam0", "cam1"],
        nodes: [
          makeNode(`${prefix}1`, "styx.stereo_source", 24, 120, 1380),
          makeNode(`${prefix}2`, "eidos:depth.stereo_sgbm", 300, 120, 4100),
          makeNode(`${prefix}3`, "eidos:export.depth_json", 576, 120, 180),
        ],
        edges: [
          { id: `${prefix}e1`, fromNode: `${prefix}1`, fromPort: 0, toNode: `${prefix}2`, toPort: 0, type: "Frame" },
          { id: `${prefix}e2`, fromNode: `${prefix}1`, fromPort: 1, toNode: `${prefix}2`, toPort: 1, type: "Frame" },
          { id: `${prefix}e3`, fromNode: `${prefix}2`, fromPort: 0, toNode: `${prefix}3`, toPort: 0, type: "Frame" },
        ],
      };
    }
    if (kind === "ml-detect-live") {
      return {
        cameraIds: ["cam0"],
        nodes: [
          makeNode(`${prefix}1`, "styx.camera_source", 24, 120, 920),
          makeNode(`${prefix}2`, "eidos:ml.yolo_detect", 300, 120, 6800),
          makeNode(`${prefix}3`, "eidos:export.detections_2d_json", 580, 120, 140),
        ],
        edges: [
          { id: `${prefix}e1`, fromNode: `${prefix}1`, fromPort: 0, toNode: `${prefix}2`, toPort: 0, type: "Frame" },
          { id: `${prefix}e2`, fromNode: `${prefix}2`, fromPort: 0, toNode: `${prefix}3`, toPort: 0, type: "Detections" },
        ],
      };
    }
    if (kind === "ml-classify-live") {
      return {
        cameraIds: ["cam0"],
        nodes: [
          makeNode(`${prefix}1`, "styx.camera_source", 24, 120, 920),
          makeNode(`${prefix}2`, "eidos:ml.classify", 300, 120, 4200),
          makeNode(`${prefix}3`, "eidos:export.detections_2d_json", 580, 120, 140),
        ],
        edges: [
          { id: `${prefix}e1`, fromNode: `${prefix}1`, fromPort: 0, toNode: `${prefix}2`, toPort: 0, type: "Frame" },
          { id: `${prefix}e2`, fromNode: `${prefix}2`, fromPort: 0, toNode: `${prefix}3`, toPort: 1, type: "Detections" },
        ],
      };
    }
    if (kind === "mono-depth-live" || kind === "mapping-3d-live") {
      return {
        cameraIds: ["cam0"],
        nodes: [
          makeNode(`${prefix}1`, "styx.camera_source", 24, 72, 920),
          makeNode(`${prefix}2`, "lemnos.orientation", 24, 224, 35),
          makeNode(`${prefix}3`, "eidos:depth.mono_keyframe", 292, 118, 3400),
          makeNode(`${prefix}4`, "eidos:export.depth_json", 564, 64, 180),
          makeNode(`${prefix}5`, "eidos:export.map_json", 564, 212, 140),
        ],
        edges: [
          { id: `${prefix}e1`, fromNode: `${prefix}1`, fromPort: 0, toNode: `${prefix}3`, toPort: 0, type: "Frame" },
          { id: `${prefix}e2`, fromNode: `${prefix}2`, fromPort: 0, toNode: `${prefix}3`, toPort: 1, type: "Pose" },
          { id: `${prefix}e3`, fromNode: `${prefix}3`, fromPort: 0, toNode: `${prefix}4`, toPort: 0, type: "Frame" },
          { id: `${prefix}e4`, fromNode: `${prefix}3`, fromPort: 1, toNode: `${prefix}5`, toPort: 0, type: "Pose" },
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

  // ── Layout, Floating Preview Window & Resizable Splitter State ──────────────
  // Default to the dynamic graph-I/O Simple view; users can toggle to the underlying Graph editor anytime.
  let viewMode = $state<"graph" | "simple">("simple");
  let showLeftPanel = $state(typeof window !== "undefined" ? window.innerWidth >= 1120 : true);
  let leftTab = $state<"graphs" | "palette">("graphs");
  let showInspector = $state(typeof window !== "undefined" ? window.innerWidth >= 1040 : true);
  let showHeatmap = $state(false);
  let showTransfers = $state(false);
  let showMiniPreview = $state(typeof window !== "undefined" ? window.innerWidth >= 1080 : true);
  let showOverlay = $state(true);
  let previewExpanded = $state(false);
  let floatCollapsed = $state(false);
  let floatX = $state(14);
  let floatY = $state(14);
  let floatW = $state(442);
  let floatH = $state(256);
  let floatPositioned = false;
  let floatDrag = $state<{
    mode: "move" | "resize";
    startX: number;
    startY: number;
    origX: number;
    origY: number;
    origW: number;
    origH: number;
  } | null>(null);
  let canvasW = $state(920);
  let canvasH = $state(520);
  let simpleTuneWidth = $state(typeof window !== "undefined" && window.innerWidth < 1180 ? 256 : 296);
  let simpleDetHeight = $state(typeof window !== "undefined" && window.innerWidth < 1180 ? 108 : 136);
  const PRIMARY_PARAM_KEYS = new Set([
    "family",
    "tag_size_m",
    "decimate",
    "model_path",
    "labels_path",
    "confidence",
    "accelerator",
    "num_disparities",
    "block_size",
    "hue_min",
    "hue_max",
    "sat_min",
    "val_min",
  ]);
  const simpleParamSplit = $derived.by(() => {
    const primary: { node: GraphNode; param: CatalogParam }[] = [];
    const advanced: { node: GraphNode; param: CatalogParam }[] = [];
    for (const n of activePipe.nodes) {
      for (const p of n.params) {
        if (p.key === "camera" || p.key === "left_camera" || p.key === "right_camera" || p.key === "device") continue;
        if (PRIMARY_PARAM_KEYS.has(p.key)) primary.push({ node: n, param: p });
        else advanced.push({ node: n, param: p });
      }
    }
    // If a custom graph has no recognized primary keys, surface its first 3 params cleanly up front.
    if (primary.length === 0 && advanced.length > 0) {
      return { primary: advanced.slice(0, 3), advanced: advanced.slice(3) };
    }
    return { primary, advanced };
  });
  let activeSplitDrag = $state<"simple-v" | "simple-h" | null>(null);
  let splitStartPos = 0;
  let splitStartSize = 0;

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

  function clampFloatingPreview(nextX: number, nextY: number, nextW: number, nextH: number) {
    const stageW = Math.max(300, canvasW);
    const stageH = Math.max(220, canvasH);
    const cw = Math.max(260, Math.min(nextW, Math.max(260, stageW - 16)));
    const ch = Math.max(176, Math.min(nextH, Math.max(176, stageH - 16)));
    const boxW = floatCollapsed ? Math.min(340, stageW - 16) : cw;
    const boxH = floatCollapsed ? 36 : ch;
    const cx = Math.max(8, Math.min(nextX, Math.max(8, stageW - boxW - 8)));
    const cy = Math.max(8, Math.min(nextY, Math.max(8, stageH - boxH - 8)));
    floatW = Math.round(cw);
    floatH = Math.round(ch);
    floatX = Math.round(cx);
    floatY = Math.round(cy);
  }

  $effect(() => {
    const el = canvasEl;
    if (!el || typeof ResizeObserver === "undefined") return;
    const syncSize = () => {
      const w = el.clientWidth;
      const h = el.clientHeight;
      if (w <= 0 || h <= 0) return;
      canvasW = w;
      canvasH = h;
      if (!floatPositioned) {
        floatPositioned = true;
        const initW = Math.min(442, Math.max(320, w - 180));
        const initH = Math.min(256, Math.max(186, h - 36));
        clampFloatingPreview(14, Math.max(12, h - initH - 14), initW, initH);
      } else {
        clampFloatingPreview(floatX, floatY, floatW, floatH);
      }
    };
    syncSize();
    const ro = new ResizeObserver(syncSize);
    ro.observe(el);
    return () => ro.disconnect();
  });

  function startFloatDrag(mode: "move" | "resize", e: PointerEvent) {
    if (e.button !== 0 || previewExpanded) return;
    const target = e.target as HTMLElement | null;
    if (mode === "move" && target?.closest("button, select, input")) return;
    e.preventDefault();
    e.stopPropagation();
    const el = e.currentTarget as HTMLElement | null;
    try {
      el?.setPointerCapture(e.pointerId);
    } catch {
      // Optional pointer capture
    }
    floatDrag = {
      mode,
      startX: e.clientX,
      startY: e.clientY,
      origX: floatX,
      origY: floatY,
      origW: floatW,
      origH: floatH,
    };
  }

  function moveFloatDrag(e: PointerEvent) {
    if (!floatDrag) return;
    e.stopPropagation();
    const dx = e.clientX - floatDrag.startX;
    const dy = e.clientY - floatDrag.startY;
    if (floatDrag.mode === "move") {
      clampFloatingPreview(floatDrag.origX + dx, floatDrag.origY + dy, floatW, floatH);
    } else {
      const maxW = Math.max(260, canvasW - floatX - 8);
      const maxH = Math.max(176, canvasH - floatY - 8);
      floatW = Math.round(Math.max(260, Math.min(maxW, floatDrag.origW + dx)));
      floatH = Math.round(Math.max(176, Math.min(maxH, floatDrag.origH + dy)));
    }
  }

  function endFloatDrag(e: PointerEvent) {
    if (!floatDrag) return;
    e.stopPropagation();
    const el = e.currentTarget as HTMLElement | null;
    try {
      if (el?.hasPointerCapture(e.pointerId)) el.releasePointerCapture(e.pointerId);
    } catch {
      // Ignore release errors
    }
    floatDrag = null;
  }

  function startSplitDrag(kind: "simple-v" | "simple-h", e: PointerEvent) {
    if (e.button !== 0) return;
    e.preventDefault();
    e.stopPropagation();
    const target = e.currentTarget as HTMLElement | null;
    try {
      target?.setPointerCapture(e.pointerId);
    } catch {
      // Optional pointer capture
    }
    activeSplitDrag = kind;
    if (kind === "simple-v") {
      splitStartPos = e.clientX;
      splitStartSize = simpleTuneWidth;
    } else {
      splitStartPos = e.clientY;
      splitStartSize = simpleDetHeight;
    }
  }

  function moveSplitDrag(e: PointerEvent) {
    if (!activeSplitDrag) return;
    if (activeSplitDrag === "simple-v") {
      const dx = splitStartPos - e.clientX;
      simpleTuneWidth = Math.max(220, Math.min(520, Math.round(splitStartSize + dx)));
    } else {
      const dy = splitStartPos - e.clientY;
      simpleDetHeight = Math.max(88, Math.min(340, Math.round(splitStartSize + dy)));
    }
  }

  function endSplitDrag(e: PointerEvent) {
    if (!activeSplitDrag) return;
    const target = e.currentTarget as HTMLElement | null;
    try {
      if (target?.hasPointerCapture(e.pointerId)) target.releasePointerCapture(e.pointerId);
    } catch {
      // Ignore release errors
    }
    activeSplitDrag = null;
  }

  // ── Pipelines & Real HeliOS `daedalusd` Runtime State ───────────────────────
  let pipelines = $state<PipelineDef[]>(createPresetPipelines());
  let activePipeId = $state("apriltag-36h11");
  let runningPipeIds = $state<string[]>(["apriltag-36h11"]);
  let runningCameraByPipe = $state<Record<string, string>>({});
  let actionBusy = $state(false);
  let selectedNodeUid = $state<string>("n2");
  let editingPipeId = $state<string | null>(null);

  let hasLiveDaedalus = $state(false);
  let loadingPipes = $state(false);
  let loadedPipesFor = "";
  let catalogLoadedFor = "";
  let remoteCatalogNodes = $state<CatalogNode[]>([]);
  let daedalusRpcMissingFor = $state("");
  let liveHeatmapByKey = $state<Record<string, NodeTiming> | null>(null);
  let liveHeatmapTotalUs = $state<number | null>(null);
  let liveBoardDetections = $state<LiveDetection[] | null>(null);
  let liveFrameSize = $state<{ w: number; h: number }>({ w: 1280, h: 720 });
  const patchTimers = new Map<string, number>();
  const dirtyTextParams = new Set<string>();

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

  // ── Scratch-Style Nodes Accordion State ──────────────────────────────
  let libQuery = $state("");
  let openCategories = $state<Record<string, boolean>>({
    "Camera & Input": true,
    Sensors: true,
    "Filters & Preprocess": true,
    "Color & Threshold": true,
    "Contours & Morphology": false,
    "AprilTag & Fiducials": true,
    "Pose & Geometry": false,
    "Outputs & Publish": false,
    "Math & Logic": false,
  });

  // ── Canvas Pan/Zoom, Node Drag, Wire Drag, Interactive Minimap ──────────────
  let panX = $state(16);
  let panY = $state(24);
  let zoom = $state(0.76);
  let canvasEl = $state<HTMLDivElement | null>(null);
  let minimapSvgEl = $state<SVGSVGElement | null>(null);
  let minimapDragging = $state(false);
  let draggingNode = $state<{ uid: string; startX: number; startY: number; origX: number; origY: number } | null>(null);
  let panning = $state<{ startX: number; startY: number; origPanX: number; origPanY: number; moved: boolean } | null>(null);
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
  let previewStreamFailedFor = $state("");
  let previewStreamLive = $state(false);
  let previewNonce = $state(0);
  let notice = $state<{ tone: "ok" | "err" | "info"; text: string } | null>(null);

  const boardView = $derived(topic<BoardView>(`board:${boardId}`));
  const realCameras = $derived(filterRealCameras(cameras));
  const activePipe = $derived(pipelines.find((p) => p.id === activePipeId) ?? pipelines[0]!);
  const selectedNode = $derived(activePipe.nodes.find((n) => n.uid === selectedNodeUid) ?? null);
  const isActiveRunning = $derived(runningPipeIds.includes(activePipe.id));
  const hasAnyRunning = $derived(runningPipeIds.length > 0);
  const isSelectedMlPipe = $derived(
    /(?:ml-|yolo|classify|tflite|mobilenet)/i.test(activePipe.id) ||
      activePipe.nodes.some((n) => n.catalogId.toLowerCase().includes(":ml.")),
  );
  const isSelectedDepthPipe = $derived(
    /(?:depth|stereo|mapping|slam)/i.test(activePipe.id) ||
      activePipe.nodes.some((n) => n.catalogId.toLowerCase().includes(":depth.")),
  );

  function tryParseJson(raw: unknown): any {
    if (typeof raw === "string") {
      try {
        return JSON.parse(raw);
      } catch {
        return null;
      }
    }
    return raw;
  }

  function isRpcMissingError(err: unknown): boolean {
    const msg = (err instanceof Error ? err.message : String(err)).toLowerCase();
    return (
      msg.includes("no call named") ||
      msg.includes("unknown call") ||
      msg.includes("not implemented") ||
      msg.includes("is not on this board")
    );
  }

  function inferTemplateForRemote(id: string, name: string, kind?: string): TemplateKey {
    const hay = `${id} ${name} ${kind ?? ""}`.toLowerCase();
    if (hay.includes("classify") || hay.includes("mobilenet")) return "ml-classify-live";
    if (hay.includes("ml-") || hay.includes("yolo") || hay.includes("tflite") || hay.includes("detect")) return "ml-detect-live";
    if (hay.includes("stereo") && (hay.includes("map") || hay.includes("3d") || hay.includes("slam"))) return "stereo-mapping-3d-live";
    if (hay.includes("stereo") || hay.includes("disparity") || hay.includes("sgbm")) return "stereo-depth-live";
    if (hay.includes("mono-depth") || hay.includes("mono_depth")) return "mono-depth-live";
    if (hay.includes("mapping") || hay.includes("slam")) return "mapping-3d-live";
    if (hay.includes("hsv") || hay.includes("color") || hay.includes("blob")) return "hsv";
    if (hay.includes("multi") || hay.includes("fusion")) return "multicam";
    if (hay.includes("contour") || hay.includes("edge") || hay.includes("canny")) return "contour";
    return "apriltag";
  }

  function applyParamMapToNodes(
    nodes: GraphNode[],
    paramObj: Record<string, unknown>,
    pipeIdForDirtyCheck?: string,
  ): boolean {
    let changed = false;
    for (const node of nodes) {
      for (const p of node.params) {
        const direct = paramObj[p.key];
        const alias =
          direct !== undefined
            ? direct
            : p.key === "family"
              ? (paramObj.tag_family ?? paramObj.apriltag_family)
              : p.key === "quad_sigma"
                ? (paramObj.blur ?? paramObj.sigma)
                : p.key === "min_margin"
                  ? (paramObj.threshold ?? paramObj.decision_margin)
                  : p.key === "decimate"
                    ? paramObj.quad_decimate
                    : p.key === "model_path"
                      ? (paramObj.model ?? paramObj.tflite_path ?? paramObj.onnx_path)
                      : p.key === "labels_path"
                        ? (paramObj.labels ?? paramObj.label_path)
                        : p.key === "confidence"
                          ? (paramObj.min_confidence ?? paramObj.score_threshold ?? paramObj.threshold)
                          : p.key === "num_threads"
                            ? paramObj.threads
                            : undefined;
        if (alias === undefined || alias === null) continue;
        if (p.options && p.options.length > 0) {
          const s = String(alias);
          const match = p.options.find((o) => o.toLowerCase() === s.toLowerCase());
          if (match && p.choice !== match) {
            p.choice = match;
            p.value = Math.max(0, p.options.indexOf(match));
            changed = true;
          }
        } else if (p.text !== undefined) {
          const s = String(alias).trim();
          const dirtyKey = pipeIdForDirtyCheck ? `${pipeIdForDirtyCheck}|${node.uid}|${p.key}` : "";
          if (s && (!dirtyKey || !dirtyTextParams.has(dirtyKey)) && p.text !== s) {
            p.text = s;
            changed = true;
          }
        } else {
          const n = Number(alias);
          if (Number.isFinite(n) && p.value !== n) {
            p.value = n;
            changed = true;
          }
        }
      }
    }
    return changed;
  }

  function mapRemotePipeline(rp: any, idx: number): { def: PipelineDef; running: boolean } | null {
    if (typeof rp === "string") {
      const id = rp.trim();
      if (!id) return null;
      const tpl = inferTemplateForRemote(id, id);
      const built = buildTemplateGraph(`r${idx}_`, tpl);
      const meta = TEMPLATES.find((t) => t.id === tpl) ?? TEMPLATES[0]!;
      return {
        def: { id, name: id, icon: meta.icon, color: meta.color, ...built },
        running: false,
      };
    }
    if (!rp || typeof rp !== "object") return null;
    const id = String(rp.id ?? rp.pipeline ?? rp.name ?? "").trim();
    if (!id) return null;
    const name = String(rp.name ?? rp.label ?? id);
    const running = Boolean(
      rp.active === true ||
        rp.running === true ||
        String(rp.status ?? "").toLowerCase() === "running" ||
        String(rp.status ?? "").toLowerCase() === "active",
    );
    const tpl = inferTemplateForRemote(id, name, typeof rp.kind === "string" ? rp.kind : undefined);
    const meta = TEMPLATES.find((t) => t.id === tpl) ?? TEMPLATES[0]!;
    const rawNodes: any[] = Array.isArray(rp.nodes)
      ? rp.nodes
      : Array.isArray(rp.graph?.nodes)
        ? rp.graph.nodes
        : [];
    const rawEdges: any[] = Array.isArray(rp.edges)
      ? rp.edges
      : Array.isArray(rp.graph?.edges)
        ? rp.graph.edges
        : [];

    let nodes: GraphNode[];
    let edges: GraphEdge[];
    let cameraIds: string[];

    if (rawNodes.length > 0) {
      nodes = rawNodes.map((rn, ni) => {
        const uid = String(rn.uid ?? rn.id ?? `r${idx}n${ni + 1}`);
        const catId = String(rn.catalogId ?? rn.operator ?? rn.type ?? rn.kind ?? "");
        const catMatch =
          EIDOS_CATALOG.find((c) => c.id === catId) ??
          EIDOS_CATALOG.find((c) => catId && c.id.toLowerCase().includes(catId.toLowerCase()));
        const x = typeof rn.x === "number" && Number.isFinite(rn.x) ? rn.x : 36 + ni * 252;
        const y = typeof rn.y === "number" && Number.isFinite(rn.y) ? rn.y : 100 + (ni % 2) * 120;
        if (catMatch) {
          const gn = makeNode(uid, catMatch.id, x, y, typeof rn.baseUs === "number" ? rn.baseUs : undefined);
          if (typeof rn.name === "string" && rn.name.trim()) gn.name = rn.name.trim();
          if (rn.params && typeof rn.params === "object" && !Array.isArray(rn.params)) {
            applyParamMapToNodes([gn], rn.params as Record<string, unknown>);
          }
          return gn;
        }
        return {
          uid,
          catalogId: catId || `daedalus.${uid}`,
          name: String(rn.name ?? rn.label ?? catId ?? uid),
          source: "Daedalus",
          category: "AprilTag & Fiducials",
          x,
          y,
          inputs: Array.isArray(rn.inputs) ? rn.inputs : [{ name: "in", type: "Frame" }],
          outputs: Array.isArray(rn.outputs) ? rn.outputs : [{ name: "out", type: "Frame" }],
          params: [],
          baseUs: typeof rn.baseUs === "number" && Number.isFinite(rn.baseUs) ? rn.baseUs : 550,
        };
      });
      edges =
        rawEdges.length > 0
          ? rawEdges.map((re, ei) => ({
              id: String(re.id ?? `r${idx}e${ei + 1}`),
              fromNode: String(re.fromNode ?? re.from ?? re.source ?? ""),
              fromPort: Number(re.fromPort ?? re.from_port ?? 0) || 0,
              toNode: String(re.toNode ?? re.to ?? re.target ?? ""),
              toPort: Number(re.toPort ?? re.to_port ?? 0) || 0,
              type: (SOCKET_META[re.type as SocketType] ? re.type : "Frame") as SocketType,
            }))
          : nodes.slice(0, -1).map((n, ei) => ({
              id: `r${idx}e${ei + 1}`,
              fromNode: n.uid,
              fromPort: 0,
              toNode: nodes[ei + 1]!.uid,
              toPort: 0,
              type: n.outputs[0]?.type ?? "Frame",
            }));
      cameraIds = Array.isArray(rp.cameraIds)
        ? rp.cameraIds.map(String)
        : Array.isArray(rp.cameras)
          ? rp.cameras.map(String)
          : rp.camera
            ? [String(rp.camera)]
            : [cameras[0]?.id ?? "cam0"];
    } else {
      const built = buildTemplateGraph(`r${idx}_`, tpl);
      nodes = built.nodes;
      edges = built.edges;
      cameraIds = Array.isArray(rp.cameraIds)
        ? rp.cameraIds.map(String)
        : Array.isArray(rp.cameras)
          ? rp.cameras.map(String)
          : rp.camera
            ? [String(rp.camera)]
            : built.cameraIds;
    }

    const paramBag =
      rp.params && typeof rp.params === "object"
        ? (rp.params as Record<string, unknown>)
        : rp.config && typeof rp.config === "object"
          ? (rp.config as Record<string, unknown>)
          : null;
    if (paramBag) applyParamMapToNodes(nodes, paramBag);

    return {
      def: {
        id,
        name,
        icon: (PIPE_ICONS.includes(rp.icon) ? rp.icon : meta.icon) as IconName,
        color: typeof rp.color === "string" && rp.color.startsWith("#") ? rp.color : PIPE_COLORS[idx % PIPE_COLORS.length]!,
        cameraIds,
        nodes,
        edges,
      },
      running,
    };
  }

  function extractPipelineRuntimeConfig(pipe: PipelineDef): {
    family: string;
    tracked: boolean;
    pyramid_level: number;
    tag_size_m: number;
  } {
    let family = "tag36h11";
    let tracked = pipe.nodes.some((n) => n.catalogId === "detectors.apriltag_tracked");
    let pyramid_level = 1;
    let tag_size_m = 0.165;
    for (const n of pipe.nodes) {
      for (const p of n.params) {
        if (p.key === "family" && p.choice) family = p.choice;
        else if (p.key === "decimate" && Number.isFinite(p.value)) {
          pyramid_level = Math.max(0, Math.round(p.value) - 1);
        } else if (p.key === "tag_size_m" && Number.isFinite(p.value)) {
          tag_size_m = Number(p.value);
        }
      }
    }
    return { family, tracked, pyramid_level, tag_size_m };
  }

  /** Sync a single or concurrent run descriptor (`active_runs` / `runs` / `active`) into `pipelines` and `runningPipeIds`. */
  function applyActiveRunDescriptor(activeDesc: any, selectIfEmpty = true) {
    if (!activeDesc || typeof activeDesc !== "object") return;
    const graphName = String(activeDesc.graph ?? activeDesc.name ?? "").trim();
    if (!graphName) return;
    const paramPatch: Record<string, unknown> = {};
    if (activeDesc.params && typeof activeDesc.params === "object" && !Array.isArray(activeDesc.params)) {
      Object.assign(paramPatch, activeDesc.params as Record<string, unknown>);
    }
    if (activeDesc.config && typeof activeDesc.config === "object" && !Array.isArray(activeDesc.config)) {
      Object.assign(paramPatch, activeDesc.config as Record<string, unknown>);
    }
    if (typeof activeDesc.family === "string" && activeDesc.family) paramPatch.family = activeDesc.family;
    if (typeof activeDesc.pyramid_level === "number" && Number.isFinite(activeDesc.pyramid_level)) {
      paramPatch.decimate = Math.max(1, Math.min(4, Math.round(activeDesc.pyramid_level) + 1));
    }
    if (typeof activeDesc.tag_size_m === "number" && Number.isFinite(activeDesc.tag_size_m)) {
      paramPatch.tag_size_m = activeDesc.tag_size_m;
    }
    for (const k of ["model_path", "model", "labels_path", "labels", "accelerator"]) {
      if (typeof activeDesc[k] === "string" && activeDesc[k].trim()) {
        paramPatch[k] = activeDesc[k].trim();
      }
    }
    for (const k of ["confidence", "min_confidence", "score_threshold", "top_k", "num_threads", "threads"]) {
      if (typeof activeDesc[k] === "number" && Number.isFinite(activeDesc[k])) {
        paramPatch[k] = activeDesc[k];
      }
    }
    const camStr = typeof activeDesc.camera === "string" && activeDesc.camera.trim() ? activeDesc.camera.trim() : null;

    let match = pipelines.find(
      (p) => p.id === graphName || p.name.toLowerCase() === graphName.toLowerCase(),
    );
    if (!match) {
      const tpl = inferTemplateForRemote(graphName, graphName);
      const built = buildTemplateGraph(`live_${graphName.replace(/[^a-z0-9]/gi, "")}_`, tpl);
      const meta = TEMPLATES.find((t) => t.id === tpl) ?? TEMPLATES[0]!;
      match = {
        id: graphName,
        name: graphName,
        icon: meta.icon,
        color: meta.color,
        ...built,
        ...(camStr ? { cameraIds: [camStr] } : {}),
      };
      pipelines = [...pipelines, match];
    } else if (camStr && !match.cameraIds.includes(camStr)) {
      match.cameraIds = [camStr];
    }
    if (Object.keys(paramPatch).length > 0) {
      applyParamMapToNodes(match.nodes, paramPatch);
      pipelines = [...pipelines];
    }
    if (!runningPipeIds.includes(match.id)) {
      runningPipeIds = [...runningPipeIds, match.id];
    }
    if (camStr) {
      runningCameraByPipe = { ...runningCameraByPipe, [match.id]: camStr };
    }
    if (selectIfEmpty && (!activePipeId || !pipelines.some((p) => p.id === activePipeId))) {
      activePipeId = match.id;
      selectedNodeUid = match.nodes[1]?.uid ?? match.nodes[0]?.uid ?? "";
    }
  }

  function parseSocketType(raw: unknown): SocketType {
    const s = String(raw ?? "").trim().toLowerCase();
    if (s.includes("gray") || s.includes("luma") || s === "r8" || s === "y8") return "Gray";
    if (s.includes("mask") || s.includes("bin")) return "Mask";
    if (s.includes("det") || s.includes("tag") || s.includes("blob") || s.includes("contour") || s.includes("corner")) return "Detections";
    if (s.includes("pose") || s.includes("tf") || s.includes("transform") || s.includes("orient") || s.includes("quat")) return "Pose";
    if (s.includes("bool") || s.includes("flag") || s.includes("trigger")) return "Bool";
    if (s.includes("mesh") || s.includes("cloud") || s.includes("map")) return "Mesh";
    if (s.includes("scalar") || s.includes("num") || s.includes("float") || s.includes("int") || s.includes("count") || s.includes("imu") || s.includes("accel") || s.includes("gyro") || s.includes("mag") || s.includes("temp") || s.includes("volt") || s.includes("watt") || s.includes("power")) return "Scalar";
    return "Frame";
  }

  function parseRemoteCatalog(raw: unknown): CatalogNode[] {
    const parsed = tryParseJson(raw);
    const list: any[] = Array.isArray(parsed)
      ? parsed
      : Array.isArray(parsed?.nodes)
        ? parsed.nodes
        : Array.isArray(parsed?.operators)
          ? parsed.operators
          : Array.isArray(parsed?.catalog)
            ? parsed.catalog
            : Array.isArray(parsed?.items)
              ? parsed.items
              : [];
    const out: CatalogNode[] = [];
    for (const item of list) {
      if (!item || typeof item !== "object") continue;
      const id = String(item.id ?? item.operator ?? item.name ?? "").trim();
      if (!id) continue;
      const rawName = String(item.label ?? item.title ?? item.name ?? id).trim();
      const name = rawName === id
        ? id.replace(/^(eidos|styx|daedalus|lemnos)[:.]/i, "").replace(/[._-]+/g, " ").replace(/\b\w/g, (c) => c.toUpperCase())
        : rawName;
      const rawSrc = String(item.source ?? item.provider ?? item.namespace ?? "").toLowerCase();
      const source: NodeSource =
        rawSrc.includes("styx") || id.toLowerCase().startsWith("styx.")
          ? "Styx"
          : rawSrc.includes("daedalus") || id.toLowerCase().startsWith("daedalus.")
            ? "Daedalus"
            : rawSrc.includes("lemnos") || id.toLowerCase().startsWith("lemnos.")
              ? "Lemnos"
              : "Eidos";
      const category = inferPaletteCategory(String(item.category ?? item.group ?? ""), id);
      const parsePorts = (rawPorts: unknown, fallback: CatalogPort[]): CatalogPort[] => {
        if (!Array.isArray(rawPorts)) return fallback;
        return rawPorts.map((p: any, i: number) =>
          typeof p === "string"
            ? { name: p, type: parseSocketType(p) }
            : { name: String(p?.name ?? p?.id ?? `p${i}`), type: parseSocketType(p?.type ?? p?.kind ?? p?.socket ?? p?.name) },
        );
      };
      const params: CatalogParam[] = Array.isArray(item.params)
        ? item.params
            .map((p: any): CatalogParam | null => {
              if (!p || typeof p !== "object") return null;
              const key = String(p.key ?? p.name ?? "").trim();
              if (!key) return null;
              const options = Array.isArray(p.options) ? p.options.map(String) : undefined;
              const min = typeof p.min === "number" && Number.isFinite(p.min) ? p.min : 0;
              const max = typeof p.max === "number" && Number.isFinite(p.max) ? p.max : options ? Math.max(0, options.length - 1) : 100;
              const step = typeof p.step === "number" && p.step > 0 ? p.step : 1;
              const valNum = typeof p.default === "number" ? p.default : typeof p.value === "number" ? p.value : min;
              return {
                key,
                label: String(p.label ?? key.replace(/[_-]+/g, " ").replace(/\b\w/g, (c) => c.toUpperCase())),
                value: Number.isFinite(valNum) ? valNum : 0,
                min,
                max,
                step,
                ...(options && options.length > 0
                  ? { options, choice: typeof p.default === "string" ? p.default : options[0] }
                  : {}),
              };
            })
            .filter((x: CatalogParam | null): x is CatalogParam => x !== null)
        : [];
      out.push({
        id,
        name,
        source,
        category,
        desc: String(item.desc ?? item.description ?? `Live ${source} operator advertised by ${boardName}.`),
        inputs: parsePorts(item.inputs, [{ name: "in", type: "Frame" }]),
        outputs: parsePorts(item.outputs, [{ name: "out", type: "Frame" }]),
        params,
        baseUs: typeof item.base_us === "number" && Number.isFinite(item.base_us)
          ? Math.round(item.base_us)
          : typeof item.baseUs === "number" && Number.isFinite(item.baseUs)
            ? Math.round(item.baseUs)
            : 450,
      });
    }
    return out;
  }

  async function loadBoardCatalog(bid: string, force = false) {
    if (!bid || !online) return;
    if (!force && catalogLoadedFor === bid) return;
    catalogLoadedFor = bid;
    // helios-api pages the catalog (HeliOS 268f9226 `api/board.toml`): ask after each page's `next` until it
    // is null. A cursor seen twice would loop forever, so it ends the read.
    try {
      const nodes: unknown[] = [];
      const asked = new Set<string>();
      let after = "";
      for (;;) {
        const page = tryParseJson(await call<unknown>("board.pipeline.catalog", { id: bid, after }));
        if (bid !== boardId) return;
        if (Array.isArray(page?.nodes)) nodes.push(...page.nodes);
        const next = typeof page?.next === "string" ? page.next : null;
        if (next === null || asked.has(next)) break;
        asked.add(next);
        after = next;
      }
      remoteCatalogNodes = parseRemoteCatalog({ nodes });
    } catch {
      // Optional live board catalog RPC; curated Eidos + Styx catalog remains complete
    }
  }



  async function loadBoardPipelines(force = false) {
    const bid = boardId;
    if (!bid || !online) return;
    if (!force && loadedPipesFor === bid) return;
    if (loadedPipesFor !== bid) dirtyTextParams.clear();
    loadedPipesFor = bid;
    loadingPipes = true;
    try {
      const raw = await call<unknown>("board.pipeline.list", { id: bid });
      if (bid !== boardId) return;
      // `pipeline_list` (helios/api/board.toml): the stored pipelines are `graphs` (Daedalus's, by name), the
      // running one `active`.
      const parsed = tryParseJson(raw);
      const list: unknown[] = Array.isArray(parsed?.graphs) ? parsed.graphs : [];
      const mapped = list
        .map((item, idx) => mapRemotePipeline(item, idx))
        .filter((x): x is { def: PipelineDef; running: boolean } => x !== null);

      const rawRuns: any[] = Array.isArray(parsed?.active_runs)
        ? parsed.active_runs
        : Array.isArray(parsed?.runs) && parsed.runs.length > 0
          ? parsed.runs
          : parsed?.active && typeof parsed.active === "object"
            ? [parsed.active]
            : [];

      if (mapped.length > 0) {
        hasLiveDaedalus = true;
        daedalusRpcMissingFor = "";
        const prevSelected = activePipeId;
        pipelines = mapped.map((m) => m.def);
        runningPipeIds = [];
        runningCameraByPipe = {};
        for (const r of rawRuns) {
          applyActiveRunDescriptor(r, false);
        }
        const topActiveId =
          typeof parsed?.active?.graph === "string"
            ? parsed.active.graph
            : runningPipeIds[0] ?? null;
        const keepSelected = pipelines.some((p) => p.id === prevSelected) ? prevSelected : null;
        const nextActive = keepSelected ?? topActiveId ?? pipelines[0]!.id;
        activePipeId = nextActive;
        const activeObj = pipelines.find((p) => p.id === nextActive) ?? pipelines[0]!;
        if (!activeObj.nodes.some((n) => n.uid === selectedNodeUid)) {
          selectedNodeUid = activeObj.nodes[1]?.uid ?? activeObj.nodes[0]?.uid ?? "";
        }
        void loadBoardCatalog(bid, force);
      } else if (parsed && typeof parsed === "object" && parsed.available === true) {
        hasLiveDaedalus = true;
        daedalusRpcMissingFor = "";
        runningPipeIds = [];
        runningCameraByPipe = {};
        for (const r of rawRuns) {
          applyActiveRunDescriptor(r, true);
        }
        void loadBoardCatalog(bid, force);
      } else {
        hasLiveDaedalus = false;
      }
    } catch (err) {
      if (bid !== boardId) return;
      hasLiveDaedalus = false;
      if (isRpcMissingError(err)) {
        daedalusRpcMissingFor = bid;
      }
      // Fall back cleanly to preset catalog/sim pipelines when board doesn't run daedalusd yet.
    } finally {
      loadingPipes = false;
    }
  }

  // Load real board pipelines on board open / reconnect and stay synced with ActivePipelinesBar
  $effect(() => {
    const bid = boardId;
    const isOnline = online;
    if (!bid || !isOnline) return;
    void loadBoardPipelines(false);
    const onChanged = (e: Event) => {
      const ce = e as CustomEvent<{ boardId?: string }>;
      if (!ce.detail?.boardId || ce.detail.boardId === bid) {
        void loadBoardPipelines(true);
      }
    };
    window.addEventListener("atlas:pipelines-changed", onChanged);
    return () => window.removeEventListener("atlas:pipelines-changed", onChanged);
  });

  // Also fetch live `board.pipeline.catalog` whenever live Daedalus becomes active
  $effect(() => {
    const bid = boardId;
    if (!bid || !online || !hasLiveDaedalus) return;
    void loadBoardCatalog(bid, false);
  });

  // ── Live 1 Hz Polling: `board.pipeline.heatmap` (the results come on the detections topic, below) ──
  function parseNodeTimingRow(row: any): NodeTiming | null {
    if (!row || typeof row !== "object") return null;
    const src =
      row.stats && typeof row.stats === "object"
        ? row.stats
        : row.timing && typeof row.timing === "object"
          ? row.timing
          : row.latency && typeof row.latency === "object"
            ? row.latency
            : row;
    const avgFromMs =
      typeof src.avg_ms === "number" && Number.isFinite(src.avg_ms)
        ? src.avg_ms * 1000
        : typeof src.mean_ms === "number" && Number.isFinite(src.mean_ms)
          ? src.mean_ms * 1000
          : NaN;
    const avg = Number(src.avg_us ?? src.avg ?? src.mean_us ?? src.mean ?? avgFromMs);
    if (!Number.isFinite(avg) || avg < 0) return null;
    const toUs = (usVal: unknown, msVal: unknown, fallback: number): number => {
      const u = Number(usVal);
      if (Number.isFinite(u) && u >= 0) return u;
      const m = Number(msVal);
      if (Number.isFinite(m) && m >= 0) return m * 1000;
      return fallback;
    };
    const p50 = toUs(src.p50_us ?? src.p50 ?? src.median_us, src.p50_ms, avg * 0.95);
    const p90 = toUs(src.p90_us ?? src.p90, src.p90_ms, avg * 1.18);
    const p99 = toUs(src.p99_us ?? src.p99, src.p99_ms, avg * 1.38);
    const max = toUs(src.max_us ?? src.max, src.max_ms, p99 * 1.12);
    // STRICTLY avg / p50 / p90 / p99 / max µs — NEVER min!
    return {
      avg: Math.round(avg),
      p50: Math.round(p50),
      p90: Math.round(p90),
      p99: Math.round(p99),
      max: Math.round(max),
    };
  }

  /** `pipeline_heatmap` (helios/api/board.toml): one row per step of the active pipeline (Daedalus's
   *  `heatmap_row`: `node_id`, `nodes`, `avg_us` ... `max_us`); a frame's total is the steps' sum. */
  function parseHeatmapResponse(raw: unknown): { map: Record<string, NodeTiming>; totalUs: number | null } | null {
    const parsed = tryParseJson(raw);
    if (!parsed || typeof parsed !== "object" || parsed.active !== true) return null;
    const rows: any[] = Array.isArray(parsed.heatmap) ? parsed.heatmap : [];
    const map: Record<string, NodeTiming> = {};
    let total = 0;
    for (const r of rows) {
      const timing = parseNodeTimingRow(r);
      if (!timing) continue;
      total += timing.avg;
      const keys = [r.node_id, ...(Array.isArray(r.nodes) ? r.nodes : [])]
        .filter((v): v is string => typeof v === "string" && v.trim().length > 0)
        .map((v) => v.trim().toLowerCase());
      for (const k of keys) map[k] = timing;
    }
    const totalUs = total > 0 ? Math.round(total) : null;
    return Object.keys(map).length > 0 || totalUs !== null ? { map, totalUs } : null;
  }

  function parseDetectionsResponse(raw: unknown): { items: LiveDetection[]; fw?: number; fh?: number } | null {
    // A `pipeline_detections` sample of the detections topic (helios/api/board.toml): `detections` and `poses` (each an
    // AprilTag item as Eidos gives it), its `family` and the frame size.
    const parsed = tryParseJson(raw);
    if (!parsed || typeof parsed !== "object" || !Array.isArray(parsed.detections)) return null;
    const arr: any[] = parsed.detections;
    const fw = Number(parsed.frame_width ?? 0);
    const fh = Number(parsed.frame_height ?? 0);
    const defaultFamily = String(parsed.family ?? activeTagFamily);
    const poseItems: any[] = Array.isArray(parsed.poses) ? parsed.poses : [];
    const poseById = new Map<number, any>();
    for (const p of poseItems) {
      const pid = Number(p?.id ?? p?.tag_id ?? NaN);
      if (Number.isFinite(pid)) poseById.set(pid, p);
    }

    const items: LiveDetection[] = arr.map((d, idx) => {
      const idNum = Number(d.id ?? d.tag_id ?? d.fiducial_id ?? idx);
      const id = Number.isFinite(idNum) ? idNum : idx;
      const family = String(d.family ?? d.tag_family ?? defaultFamily);

      const matchedPoseItem = poseById.get(id) ?? poseItems[idx] ?? null;
      const poseObj = matchedPoseItem?.pose ?? d.pose ?? d.camera_to_target ?? {};
      const trans = poseObj?.translation ?? d.translation;

      let px: number;
      let py: number;
      let pz: number;
      if (Array.isArray(trans) && trans.length >= 3) {
        px = Number(trans[0]);
        py = Number(trans[1]);
        pz = Number(trans[2]);
      } else if (trans && typeof trans === "object") {
        px = Number(trans.x ?? 0);
        py = Number(trans.y ?? 0);
        pz = Number(trans.z ?? 0);
      } else {
        px = Number(poseObj?.x ?? d.x_m ?? d.tx ?? d.x ?? 0);
        py = Number(poseObj?.y ?? d.y_m ?? d.ty ?? d.y ?? 0);
        pz = Number(poseObj?.z ?? d.z_m ?? d.tz ?? d.z ?? 0);
      }
      const safeX = Number.isFinite(px) ? px : 0;
      const safeY = Number.isFinite(py) ? py : 0;
      const safeZ = Number.isFinite(pz) ? pz : 0;

      const rawDist = Number(d.distance_m ?? d.dist_m ?? d.distance ?? NaN);
      const distM = Number.isFinite(rawDist) && rawDist > 0 ? rawDist : Math.hypot(safeX, safeY, safeZ);

      const explicitYaw = Number(d.yaw_deg ?? poseObj?.yaw_deg ?? poseObj?.yaw ?? d.yaw ?? NaN);
      const explicitPitch = Number(d.pitch_deg ?? poseObj?.pitch_deg ?? poseObj?.pitch ?? d.pitch ?? NaN);
      const yawDeg = Number.isFinite(explicitYaw)
        ? explicitYaw
        : Math.abs(safeZ) > 1e-4
          ? (Math.atan2(safeX, safeZ) * 180) / Math.PI
          : 0;
      const pitchDeg = Number.isFinite(explicitPitch)
        ? explicitPitch
        : Math.hypot(safeX, safeZ) > 1e-4
          ? (Math.atan2(-safeY, Math.hypot(safeX, safeZ)) * 180) / Math.PI
          : 0;

      const hamming = typeof d.hamming === "number" && Number.isFinite(d.hamming) ? d.hamming : undefined;
      const rawMargin = Number(
        d.decision_margin ?? d.margin ?? d.confidence ?? d.score ?? 0,
      );

      let corners: [number, number][] | undefined;
      let bx = 360 + (idx % 3) * 260;
      let by = 240;
      let bw = 150;
      let bh = 150;

      if (Array.isArray(d.corners) && d.corners.length >= 4) {
        const pts: [number, number][] = d.corners
          .map((pt: any): [number, number] | null => {
            if (Array.isArray(pt) && pt.length >= 2) {
              const cx = Number(pt[0]);
              const cy = Number(pt[1]);
              return Number.isFinite(cx) && Number.isFinite(cy) ? [cx, cy] : null;
            }
            if (pt && typeof pt === "object") {
              const cx = Number(pt.x);
              const cy = Number(pt.y);
              return Number.isFinite(cx) && Number.isFinite(cy) ? [cx, cy] : null;
            }
            return null;
          })
          .filter((p: [number, number] | null): p is [number, number] => p !== null);
        if (pts.length >= 4) {
          corners = pts;
          const xs = pts.map((p) => p[0]);
          const ys = pts.map((p) => p[1]);
          bx = Math.min(...xs);
          by = Math.min(...ys);
          bw = Math.max(24, Math.max(...xs) - bx);
          bh = Math.max(24, Math.max(...ys) - by);
        }
      } else if (d.bbox && typeof d.bbox === "object") {
        if (Array.isArray(d.bbox) && d.bbox.length >= 4) {
          bx = Number(d.bbox[0]) || bx;
          by = Number(d.bbox[1]) || by;
          bw = Math.max(24, Number(d.bbox[2]) || bw);
          bh = Math.max(24, Number(d.bbox[3]) || bh);
        } else {
          bx = Number(d.bbox.x ?? bx);
          by = Number(d.bbox.y ?? by);
          bw = Math.max(24, Number(d.bbox.w ?? d.bbox.width ?? bw));
          bh = Math.max(24, Number(d.bbox.h ?? d.bbox.height ?? bh));
        }
      } else if (d.center) {
        const cx = Array.isArray(d.center) ? Number(d.center[0]) : Number(d.center.x);
        const cy = Array.isArray(d.center) ? Number(d.center[1]) : Number(d.center.y);
        if (Number.isFinite(cx) && Number.isFinite(cy)) {
          bx = cx - 72;
          by = cy - 72;
          bw = 144;
          bh = 144;
        }
      }

      return {
        id,
        label: d.label ? String(d.label) : `#${id}`,
        family,
        poseX: safeX,
        poseY: safeY,
        poseZ: safeZ,
        distM: Number.isFinite(distM) ? distM : 0,
        yawDeg: Number.isFinite(yawDeg) ? yawDeg : 0,
        pitchDeg: Number.isFinite(pitchDeg) ? pitchDeg : 0,
        hamming,
        margin: Number.isFinite(rawMargin) ? rawMargin : 0,
        x: bx,
        y: by,
        w: bw,
        h: bh,
        corners,
      };
    });

    return {
      items,
      fw: Number.isFinite(fw) && fw > 0 ? fw : undefined,
      fh: Number.isFinite(fh) && fh > 0 ? fh : undefined,
    };
  }

  $effect(() => {
    const bid = boardId;
    const isOnline = online;
    const selectedId = activePipe.id;
    const activeRun = isActiveRunning;
    const skip = daedalusRpcMissingFor === bid;
    if (!bid || !isOnline || !activeRun || skip) {
      liveHeatmapByKey = null;
      liveHeatmapTotalUs = null;
      return;
    }

    let alive = true;
    const poll = async () => {
      try {
        const hmRaw = await call<unknown>("board.pipeline.heatmap", { id: bid, name: selectedId });
        if (!alive) return;
        const parsedHm = parseHeatmapResponse(hmRaw);
        if (parsedHm) {
          hasLiveDaedalus = true;
          liveHeatmapByKey = parsedHm.map;
          liveHeatmapTotalUs = parsedHm.totalUs;
        }
      } catch (err) {
        if (!alive) return;
        if (isRpcMissingError(err)) {
          daedalusRpcMissingFor = bid;
          return;
        }
      }
    };

    void poll();
    const timer = window.setInterval(() => void poll(), 1000);
    return () => {
      alive = false;
      clearInterval(timer);
    };
  });

  // ── Live results (`<resource>.detections`, helios/api/board.toml) on the preview frame they were found on ──────
  // The board pushes one `pipeline_detections` per result of the running graph, each named by its source frame's
  // capture time (`timestamp_ns`). The preview names its frames the same way (SPV1), so a result is drawn on its own
  // frame: whichever of the two comes in second makes the pair. `sequence` is only read for results that never came.
  type Shot = { ts: number; src: string };
  type Result = { ts: number; items: LiveDetection[]; fw?: number; fh?: number };
  /** The preview frames and results of the last few seconds, by capture time. Not reactive: read by `pairShot`. */
  let shotRing: Shot[] = [];
  let resultRing: Result[] = [];
  /** The newest preview frame's capture time; null while the preview names no frames (an MJPEG `<img>`, a camera
   *  without a Styx header): then a result is drawn on whatever frame shows, as it comes. */
  let newestShotTs = $state<number | null>(null);
  /** The newest result whose own preview frame came in, with that frame. */
  let pairedShot = $state<Shot | null>(null);
  /** Results per second: the board's own `rate_hz`, else counted on the results' frame times. */
  let resultRate = $state<number | null>(null);
  /** Results the board made that never reached the app (gaps in `sequence`) since the run started. */
  let missedResults = $state(0);
  let lastSequence: number | null = null;
  let resultTimes: number[] = [];

  function resetLiveResults() {
    shotRing = [];
    resultRing = [];
    newestShotTs = null;
    pairedShot = null;
    resultRate = null;
    missedResults = 0;
    lastSequence = null;
    resultTimes = [];
    liveBoardDetections = null;
    liveMlPayload = null;
  }

  function showResult(r: Result, shot: Shot | null) {
    liveBoardDetections = r.items;
    if (r.fw && r.fh) liveFrameSize = { w: r.fw, h: r.fh };
    if (shot) pairedShot = shot;
  }

  function takeShot(ts: number, src: string) {
    newestShotTs = ts;
    shotRing.push({ ts, src });
    if (shotRing.length > 40) shotRing.shift();
    const r = resultRing.find((x) => x.ts === ts);
    if (r) showResult(r, { ts, src });
  }

  function takeResult(raw: unknown) {
    const sample = tryParseJson(raw);
    if (!sample || typeof sample !== "object") return;
    if (Array.isArray(sample.runs)) {
      const nextMap: Record<string, string> = { ...runningCameraByPipe };
      let syncedAnyParam = false;
      for (const r of sample.runs as Record<string, unknown>[]) {
        const g = typeof r?.graph === "string" ? r.graph.trim() : "";
        const c = typeof r?.camera === "string" ? r.camera.trim() : "";
        if (g && c) nextMap[g] = c;
        if (g) {
          const pipe = pipelines.find((p) => p.id === g || p.name.toLowerCase() === g.toLowerCase());
          if (pipe) {
            const runPatch: Record<string, unknown> = {};
            if (typeof r.model_path === "string" && r.model_path.trim()) runPatch.model_path = r.model_path.trim();
            if (typeof r.labels_path === "string" && r.labels_path.trim()) runPatch.labels_path = r.labels_path.trim();
            if (typeof r.accelerator === "string" && r.accelerator.trim()) runPatch.accelerator = r.accelerator.trim();
            if (Object.keys(runPatch).length > 0 && applyParamMapToNodes(pipe.nodes, runPatch, pipe.id)) {
              syncedAnyParam = true;
            }
          }
        }
      }
      runningCameraByPipe = nextMap;
      if (syncedAnyParam) pipelines = [...pipelines];
    }
    if (typeof sample.apriltag_camera === "string" && sample.apriltag_camera.trim()) {
      apriltagSourceCamera = sample.apriltag_camera.trim();
    } else if (typeof sample.camera === "string" && sample.camera.trim() && !apriltagSourceCamera) {
      apriltagSourceCamera = sample.camera.trim();
    }
    if (sample.depth && typeof sample.depth === "object" && typeof sample.depth.camera === "string" && sample.depth.camera.trim()) {
      depthSourceCamera = sample.depth.camera.trim();
    }
    const rawMl = sample.ml && typeof sample.ml === "object" ? (sample.ml as MlPayload) : null;
    liveMlPayload = sample.active !== false && hasLiveMlContent(rawMl) ? rawMl : null;
    if (liveMlPayload && (liveMlPayload.model_path || liveMlPayload.labels_path)) {
      const mlPatch: Record<string, unknown> = {};
      if (typeof liveMlPayload.model_path === "string" && liveMlPayload.model_path.trim()) {
        mlPatch.model_path = liveMlPayload.model_path.trim();
      }
      if (typeof liveMlPayload.labels_path === "string" && liveMlPayload.labels_path.trim()) {
        mlPatch.labels_path = liveMlPayload.labels_path.trim();
      }
      if (Object.keys(mlPatch).length > 0 && isSelectedMlPipe && applyParamMapToNodes(activePipe.nodes, mlPatch, activePipe.id)) {
        pipelines = [...pipelines];
      }
    }
    if (sample.active !== true) {
      liveBoardDetections = null;
      return;
    }
    const parsed = parseDetectionsResponse(sample);
    if (!parsed) return;
    hasLiveDaedalus = true;
    const ts = typeof sample.timestamp_ns === "number" ? sample.timestamp_ns : null;
    const seq = typeof sample.sequence === "number" ? sample.sequence : null;
    if (seq !== null) {
      if (lastSequence !== null && seq > lastSequence + 1) missedResults += seq - lastSequence - 1;
      if (lastSequence === null || seq > lastSequence) lastSequence = seq;
    }
    if (ts !== null) {
      resultTimes.push(ts);
      while (resultTimes.length > 2 && ts - resultTimes[0]! > 2e9) resultTimes.shift();
    }
    const span = resultTimes.length > 1 ? resultTimes[resultTimes.length - 1]! - resultTimes[0]! : 0;
    const counted = span > 0 ? ((resultTimes.length - 1) * 1e9) / span : null;
    resultRate = typeof sample.rate_hz === "number" && sample.rate_hz > 0 ? sample.rate_hz : counted;
    const r: Result = { ts: ts ?? -1, items: parsed.items, fw: parsed.fw, fh: parsed.fh };
    if (ts === null || newestShotTs === null) {
      showResult(r, null);
      return;
    }
    resultRing.push(r);
    if (resultRing.length > 64) resultRing.shift();
    const shot = shotRing.find((x) => x.ts === ts);
    if (shot) showResult(r, shot);
  }

  $effect(() => {
    const bid = boardId;
    const run = hasAnyRunning;
    if (!bid || !online || !run || daedalusRpcMissingFor === bid) {
      untrack(resetLiveResults);
      return;
    }
    untrack(resetLiveResults);
    return followBoardTopic<unknown>(bid, "detections", takeResult);
  });

  /** A paired frame is shown while it is recent (a second behind the newest), and its result with it; past that the
   *  newest frame shows bare, never under a result found on another frame. */
  const pairedFresh = $derived(
    pairedShot !== null && newestShotTs !== null && newestShotTs - pairedShot.ts < 1e9,
  );
  const resultRateText = $derived(
    resultRate === null
      ? ""
      : `results ${resultRate >= 10 ? Math.round(resultRate) : resultRate.toFixed(1)}/s${missedResults > 0 ? ` · ${missedResults} missed` : ""}`,
  );

  // ── Live Parameter Patch (`board.pipeline.patch`) ───────────────────────────
  function schedulePipelinePatch(node: GraphNode, param: CatalogParam, nextVal: number | string, immediate = false) {
    const bid = boardId;
    const pipeId = activePipe.id;
    if (!bid || !online || daedalusRpcMissingFor === bid) return;
    const timerKey = `${bid}|${pipeId}|${node.uid}|${param.key}`;
    const prevTimer = patchTimers.get(timerKey);
    if (prevTimer !== undefined) window.clearTimeout(prevTimer);

    const send = async () => {
      patchTimers.delete(timerKey);
      // board.pipeline.patch takes the active pipeline's settings by name (helios/api/board.toml); a node
      // parameter that is none of them is not the board's to change, so nothing is sent for it.
      const payload: Record<string, unknown> = { id: bid, name: pipeId };
      if (param.key === "family") payload.family = String(nextVal);
      else if (param.key === "decimate") payload.pyramid_level = Math.max(0, Math.round(Number(nextVal)) - 1);
      else if (param.key === "tag_size_m") payload.tag_size_m = Number(nextVal);
      else if (param.key === "tracked") payload.tracked = Boolean(nextVal);
      else return;

      try {
        await call("board.pipeline.patch", payload);
        hasLiveDaedalus = true;
      } catch (err) {
        if (isRpcMissingError(err)) {
          daedalusRpcMissingFor = bid;
        } else if (hasLiveDaedalus) {
          notice = {
            tone: "err",
            text: `Failed to patch ${param.label}: ${err instanceof Error ? err.message : String(err)}`,
          };
        }
      }
    };

    if (immediate) {
      void send();
    } else {
      const id = window.setTimeout(() => void send(), 120);
      patchTimers.set(timerKey, id);
    }
  }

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

  function lookupLiveTiming(node: GraphNode, liveMap: Record<string, NodeTiming> | null): NodeTiming | null {
    if (!liveMap) return null;
    const directKeys = [
      node.uid.toLowerCase(),
      node.catalogId.toLowerCase(),
      node.name.toLowerCase(),
    ];
    for (const k of directKeys) {
      if (liveMap[k]) return liveMap[k]!;
    }
    // Fuzzy match common daedalusd stage names (e.g. "capture", "apriltag", "pose", "annotate", "preview", "publish")
    const hay = `${node.catalogId} ${node.name}`.toLowerCase();
    for (const [k, timing] of Object.entries(liveMap)) {
      if (hay.includes(k) || k.includes(node.catalogId.split(".").pop() ?? "")) {
        return timing;
      }
    }
    return null;
  }

  const timingByUid = $derived.by(() => {
    const map = new Map<string, NodeTiming>();
    const liveMap = isActiveRunning ? liveHeatmapByKey : null;
    for (const n of activePipe.nodes) {
      map.set(n.uid, lookupLiveTiming(n, liveMap) ?? nodeTiming(n));
    }
    return map;
  });

  const isHeatmapLive = $derived(
    Boolean(isActiveRunning && liveHeatmapByKey && Object.keys(liveHeatmapByKey).length > 0),
  );

  const totalUs = $derived(
    isHeatmapLive && liveHeatmapTotalUs !== null
      ? liveHeatmapTotalUs
      : activePipe.nodes.reduce((sum, n) => sum + (timingByUid.get(n.uid)?.avg ?? n.baseUs), 0),
  );
  const totalMs = $derived(totalUs / 1000);
  const estFps = $derived(totalUs > 0 ? Math.min(120, Math.round(1_000_000 / totalUs)) : 0);
  const liveMlFps = $derived.by(() => {
    if (!liveMlPayload) return 0;
    if (typeof liveMlPayload.fps === "number" && Number.isFinite(liveMlPayload.fps) && liveMlPayload.fps > 0) {
      return Math.round(liveMlPayload.fps);
    }
    const t = liveMlPayload.timing_us;
    if (t && typeof t === "object") {
      const tot = Number(t.total ?? t.total_us ?? 0);
      if (Number.isFinite(tot) && tot > 0) return Math.min(240, Math.round(1_000_000 / tot));
      const sum =
        (Number(t.prep ?? t.prep_us ?? 0) || 0) +
        (Number(t.h2d ?? t.h2d_us ?? 0) || 0) +
        (Number(t.infer ?? t.infer_us ?? 0) || 0) +
        (Number(t.d2h ?? t.d2h_us ?? 0) || 0) +
        (Number(t.post ?? t.post_us ?? 0) || 0);
      if (sum > 0) return Math.min(240, Math.round(1_000_000 / sum));
    }
    if (resultRate !== null && resultRate > 0) return Math.round(resultRate);
    return estFps;
  });
  const liveMlInferUs = $derived.by(() => {
    const t = liveMlPayload?.timing_us;
    if (!t || typeof t !== "object") return 0;
    const v = Number(t.infer ?? t.infer_us ?? 0);
    return Number.isFinite(v) && v > 0 ? v : 0;
  });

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

  // ── Curated Catalog (+ dynamically merged `board.pipeline.catalog` operators) ────
  const allCatalog = $derived.by((): CatalogNode[] => {
    const out = [...EIDOS_CATALOG];
    const seen = new Set(out.map((n) => n.id));
    for (const rn of remoteCatalogNodes) {
      if (!seen.has(rn.id)) {
        seen.add(rn.id);
        out.push(rn);
      }
    }
    for (const dev of hardware) {
      if (dev.name.toLowerCase().includes("daedalus") || dev.name.toLowerCase().includes("eidos")) {
        for (const r of dev.readings) {
          if (r.name.includes(".") && !seen.has(r.name)) {
            seen.add(r.name);
            out.push({
              id: r.name,
              name: r.name.replace(/^eidos[:.]/i, "").replace(/[._]+/g, " "),
              source: "Daedalus",
              category: inferPaletteCategory("", r.name),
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
          n.source.toLowerCase().includes(q) ||
          n.id.toLowerCase().includes(q)
        );
      });
      return { ...cat, items };
    }).filter((sec) => sec.items.length > 0);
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

  // ── Active Camera & Live Pipeline Preview MJPEG Stream Wiring ───────────────
  const availableCamIds = $derived(
    realCameras.length > 0 ? realCameras.map((c) => c.id) : ["cam0", "cam1"],
  );

  // Live camera choices for camera source nodes (preferring Styx camera ID when present).
  const liveCameraOptions = $derived.by(() => {
    if (realCameras.length === 0) {
      return [
        { id: "cam0", label: "cam0" },
        { id: "cam1", label: "cam1" },
      ];
    }
    return realCameras.map((c) => {
      const cid = c.kind === "topic" && c.styx?.camera ? c.styx.camera : c.id;
      const lbl = c.name && c.name !== cid ? `${c.name} (${cid})` : cid;
      return { id: cid, label: lbl };
    });
  });

  // Live Lemnos board sensor/device choices for generic dynamic `lemnos.read` / `lemnos.write` nodes.
  const liveSensorOptions = $derived.by(() => {
    const out: { id: string; label: string }[] = [];
    for (const dev of hardware) {
      const clean = dev.shown.replace(/^lemnos\./, "");
      out.push({ id: dev.name, label: clean !== dev.name ? `${clean} (${dev.name})` : dev.name });
    }
    if (out.length === 0) {
      out.push(
        { id: "lemnos.imu", label: "imu (lemnos.imu)" },
        { id: "lemnos.orientation", label: "orientation (lemnos.orientation)" },
        { id: "lemnos.power", label: "power (lemnos.power)" },
        { id: "lemnos.thermal", label: "thermal (lemnos.thermal)" },
        { id: "lemnos.ring", label: "ring (lemnos.ring)" },
      );
    }
    return out;
  });

  function isSingleCamNode(opId: string): boolean {
    const lo = opId.toLowerCase();
    return (
      lo === "styx.source" ||
      lo === "styx.camera_source" ||
      lo.endsWith(":styx.source") ||
      lo.endsWith(".camera_source")
    );
  }

  function isStereoCamNode(opId: string): boolean {
    const lo = opId.toLowerCase();
    return lo === "styx.stereo_source" || lo.endsWith(".stereo_source") || lo.includes("stereo_source");
  }

  function isDynamicLemnosNode(opId: string): boolean {
    const lo = opId.toLowerCase();
    return lo === "lemnos.read" || lo === "lemnos.write" || lo.endsWith(":lemnos.read") || lo.endsWith(":lemnos.write");
  }

  function nodeStringParam(node: GraphNode, key: string, fallback: string): string {
    const p = node.params.find((x) => x.key === key);
    return p?.choice ?? fallback;
  }

  function setNodeBindingParam(node: GraphNode, key: string, label: string, val: string, options: string[]) {
    let target = node.params.find((x) => x.key === key);
    if (!target) {
      target = {
        key,
        label,
        value: Math.max(0, options.indexOf(val)),
        min: 0,
        max: Math.max(0, options.length - 1),
        step: 1,
        options,
        choice: val,
      };
      node.params = [target, ...node.params];
    } else {
      target.choice = val;
      target.options = options;
      target.value = Math.max(0, options.indexOf(val));
    }
    if (key === "camera" || key === "left_camera" || key === "right_camera") {
      mutatePipe((p) => {
        const nextIds = key === "camera"
          ? [val]
          : [
              key === "left_camera" ? val : nodeStringParam(node, "left_camera", liveCameraOptions[0]?.id ?? "cam0"),
              key === "right_camera" ? val : nodeStringParam(node, "right_camera", liveCameraOptions[1]?.id ?? liveCameraOptions[0]?.id ?? "cam1"),
            ];
        return { ...p, cameraIds: Array.from(new Set(nextIds)) };
      });
    }
    schedulePipelinePatch(node, target, val, true);
  }

  const activeCamera = $derived.by(() => {
    if (realCameras.length === 0) return null;
    // 1. Live runtime camera bound to the selected pipeline (from active_runs / runs[])
    const runCam = runningCameraByPipe[activePipe.id];
    if (runCam) {
      const m = findMatchingCamera(realCameras, runCam);
      if (m) return m;
    }
    // 2. Topic-stamped source camera matching the selected pipeline kind
    if (isSelectedMlPipe && liveMlPayload?.camera) {
      const m = findMatchingCamera(realCameras, liveMlPayload.camera);
      if (m) return m;
    }
    if (isSelectedDepthPipe && depthSourceCamera) {
      const m = findMatchingCamera(realCameras, depthSourceCamera);
      if (m) return m;
    }
    if (!isSelectedMlPipe && !isSelectedDepthPipe && apriltagSourceCamera) {
      const m = findMatchingCamera(realCameras, apriltagSourceCamera);
      if (m) return m;
    }
    // 3. Explicit cameraIds assigned on the pipeline graph
    const wanted = activePipe.cameraIds[0];
    if (wanted) {
      const m = findMatchingCamera(realCameras, wanted);
      if (m) return m;
    }
    // 4. Stereo/depth pipeline fallback to USB stereo camera before falling back to first real camera
    if (isSelectedDepthPipe) {
      const s = realCameras.find(isStereoCameraCandidate);
      if (s) return s;
    }
    return realCameras[0] ?? null;
  });

  // Strict per-pipeline modality & per-camera overlay match guards:
  // - AprilTag / fiducial pipeline -> AprilTag SVG only (NEVER ML HUD)
  // - ML pipeline -> ML overlay only (NEVER AprilTag boxes)
  // - Stereo / Depth pipeline -> stereo preview only (NEVER AprilTag boxes or ML HUD)
  const tagsMatchActivePreview = $derived.by(() => {
    if (isSelectedMlPipe || isSelectedDepthPipe) return false;
    if (!apriltagSourceCamera || !activeCamera) return true;
    return cameraMatchesTarget(activeCamera, apriltagSourceCamera);
  });
  const mlMatchesActivePreview = $derived.by(() => {
    if (!isSelectedMlPipe) return false;
    if (!liveMlPayload) return false;
    if (liveMlPayload.camera && activeCamera) {
      return cameraMatchesTarget(activeCamera, liveMlPayload.camera);
    }
    return true;
  });

  // Dynamic graph I/O descriptors for the first-class Simple view
  const graphInputNodes = $derived(
    activePipe.nodes.filter(
      (n) => isSingleCamNode(n.catalogId) || isStereoCamNode(n.catalogId) || isDynamicLemnosNode(n.catalogId),
    ),
  );
  const graphOutputNodes = $derived(
    activePipe.nodes.filter(
      (n) => n.outputs.length === 0 || /(?:publish|sink|export|nt4|orion|preview)/i.test(n.catalogId),
    ),
  );

  // The preview topic of the board's first Styx camera, as `styx.list` names it (`preview_topic`): used when the
  // board lists no camera topic to pick. The name is the image's to set, so it is read, never formed.
  let styxListedTopic = $state<string | null>(null);
  $effect(() => {
    const bid = boardId;
    const needed = online && !(activeCamera?.kind === "topic" && activeCamera.topic);
    styxListedTopic = null;
    if (!bid || !needed) return;
    let alive = true;
    void call<string>("board.action", { id: bid, action: "styx.list" })
      .then((raw) => {
        if (!alive) return;
        const named = styxListEntries(JSON.parse(raw))
          .map(styxPreviewTopic)
          .find((topic) => topic !== null);
        styxListedTopic = named ?? null;
      })
      .catch(() => {
        // No Styx on this board, or it did not answer: there is no preview topic to show.
      });
    return () => {
      alive = false;
    };
  });

  const liveCameraTopic = $derived.by(() => {
    if (activeCamera?.kind === "topic" && activeCamera.topic) {
      return activeCamera.topic;
    }
    return styxListedTopic;
  });

  const pipelinePreviewUrl = $derived.by(() => {
    if (!online) return null;
    const topic = liveCameraTopic;
    if (!topic) return null;
    // Atlas served by the board's own app streams the topic from that same origin. Otherwise the preview is read over
    // Orion (`board.camera.frame`, below), the one way to a board: never from an HTTP port guessed beside it.
    if (IS_WEB_MODE) return `/stream?topic=${encodeURIComponent(topic)}`;
    return null;
  });

  const previewStreamKey = $derived(
    pipelinePreviewUrl ? `${boardId}|${activePipe.id}|${pipelinePreviewUrl}` : "",
  );
  const usePipelinePreviewMjpeg = $derived(
    Boolean(pipelinePreviewUrl) && previewStreamFailedFor !== previewStreamKey,
  );
  const activePreviewSrc = $derived.by(() => {
    if (usePipelinePreviewMjpeg && pipelinePreviewUrl) {
      return previewNonce > 0 ? `${pipelinePreviewUrl}&_t=${previewNonce}` : pipelinePreviewUrl;
    }
    // A result paired with its own frame shows on that frame (at most a second behind the newest).
    if (pairedFresh && pairedShot) return pairedShot.src;
    return camSrc;
  });

  const streamNeeded = $derived(viewMode === "simple" || (viewMode === "graph" && showMiniPreview));
  const fallbackStreamKey = $derived(
    streamNeeded && online && activeCamera && !usePipelinePreviewMjpeg
      ? `${boardId}|${activeCamera.id}|${activeCamera.kind === "http" ? activeCamera.url : activeCamera.topic}`
      : "",
  );

  $effect(() => {
    const key = fallbackStreamKey;
    if (!key) return;
    const cam = untrack(() => activeCamera);
    const bid = untrack(() => boardId);
    if (!cam || !bid) return;
    return startCameraStream(bid, cam, (u) => {
      if (u.src) camSrc = u.src;
      streamFps = u.fps;
      camStatus = u.status;
      if (u.src && u.source) takeShot(u.source.timestampNs, u.src);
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

  const isDetectionsLive = $derived(isActiveRunning && liveBoardDetections !== null);

  const liveDetections = $derived.by((): LiveDetection[] => {
    if (!isActiveRunning || liveBoardDetections === null) return [];
    // While the preview names its frames, a result is drawn only on the frame it was found on.
    if (newestShotTs !== null && !usePipelinePreviewMjpeg && !pairedFresh) return [];
    return liveBoardDetections;
  });


  // ── Runtime Activate / Stop Pipeline (`board.pipeline.activate` / `.stop`) ─
  async function togglePipelineRuntime(pipeId: string) {
    if (actionBusy) return;
    const pipe = pipelines.find((p) => p.id === pipeId);
    if (!pipe) return;
    const stopping = runningPipeIds.includes(pipeId);
    actionBusy = true;

    let rpcHandled = false;
    if (online && daedalusRpcMissingFor !== boardId) {
      try {
        if (stopping) {
          await call("board.pipeline.stop", { id: boardId, name: pipe.id });
          if (/(?:ml-|yolo|classify|tflite)/i.test(pipe.id)) liveMlPayload = null;
        } else {
          const cfg = extractPipelineRuntimeConfig(pipe);
          const payload: Record<string, unknown> = {
            id: boardId,
            name: pipe.id,
            family: cfg.family,
            tracked: cfg.tracked,
            pyramid_level: cfg.pyramid_level,
            tag_size_m: cfg.tag_size_m,
          };
          if (runningPipeIds.length > 0) {
            payload.additive = true;
          }
          await call("board.pipeline.activate", payload);
          if (!/(?:ml-|yolo|classify|tflite)/i.test(pipe.id) && runningPipeIds.length === 0) {
            liveMlPayload = null;
          }
        }
        hasLiveDaedalus = true;
        rpcHandled = true;
        window.dispatchEvent(new CustomEvent("atlas:pipelines-changed", { detail: { boardId } }));
      } catch (err) {
        if (isRpcMissingError(err)) {
          daedalusRpcMissingFor = boardId;
        } else if (hasLiveDaedalus) {
          notice = {
            tone: "err",
            text: `${stopping ? "Stop" : "Activate"} failed: ${err instanceof Error ? err.message : String(err)}`,
          };
          actionBusy = false;
          return;
        }
      }
    }

    if (!rpcHandled && online) {
      const actions = boardView?.actions ?? [];
      const targetAction = actions.find((a) => {
        const n = a.name.toLowerCase();
        return stopping
          ? (n.includes("pipeline") || n.includes("daedalus")) && (n.includes("stop") || n.includes("disable"))
          : (n.includes("pipeline") || n.includes("daedalus")) && (n.includes("start") || n.includes("activate") || n.includes("select") || n.includes("load"));
      });
      if (targetAction) {
        try {
          await call("board.action", {
            id: boardId,
            action: targetAction.name,
            args: [pipe.id],
          });
        } catch {
          // Best-effort fallback
        }
      }
    }

    if (stopping) {
      runningPipeIds = runningPipeIds.filter((id) => id !== pipeId);
      if (activePipe.id === pipeId) {
        liveHeatmapByKey = null;
        liveHeatmapTotalUs = null;
      }
      if (runningPipeIds.length === 0) {
        liveBoardDetections = null;
        liveMlPayload = null;
      }
      notice = { tone: "info", text: `Stopped "${pipe.name}". Pipeline is now stored on ${boardName}.` };
    } else {
      if (!runningPipeIds.includes(pipeId)) {
        runningPipeIds = [...runningPipeIds, pipeId];
      }
      activePipeId = pipeId;
      previewStreamFailedFor = "";
      previewNonce += 1;
      notice = {
        tone: "ok",
        text: `Activated "${pipe.name}" on ${boardName} (${pipe.cameraIds.join(", ")}) — live runtime active.`,
      };
    }
    actionBusy = false;
  }

  function popoutPipelinePreview() {
    const camId = activeCamera?.id ?? (liveCameraTopic ? `${liveCameraTopic}:frame` : "pipeline.preview");
    void openPopoutStream(boardId, camId, `${activePipe.name} — Pipeline Preview`);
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
    let cameraIds: string[] = [realCameras[0]?.id ?? "cam0"];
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
      cameraIds = [realCameras[0]?.id ?? "cam0"];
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
    selectedNodeUid = nodes[0]?.uid ?? "";
    showNewModal = false;
    if (activateOnCreate) {
      void togglePipelineRuntime(id);
    } else {
      notice = { tone: "ok", text: `Created stored pipeline "${cleanName}".` };
    }
  }

  function deletePipeline(id: string) {
    if (pipelines.length <= 1) return;
    if (online && hasLiveDaedalus) {
      void call("board.pipeline.delete", { id: boardId, name: id }).catch(() => {});
    }
    pipelines = pipelines.filter((p) => p.id !== id);
    if (editingPipeId === id) editingPipeId = null;
    runningPipeIds = runningPipeIds.filter((rid) => rid !== id);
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
    const target = e.target as HTMLElement | null;
    if (target?.closest(".float-preview, .minimap, .canvas-legend, .g-node, .wire-g")) return;
    panning = { startX: e.clientX, startY: e.clientY, origPanX: panX, origPanY: panY, moved: false };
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
      const dx = e.clientX - panning.startX;
      const dy = e.clientY - panning.startY;
      if (!panning.moved && Math.hypot(dx, dy) > 4) {
        panning.moved = true;
      }
      panX = Math.round(panning.origPanX + dx);
      panY = Math.round(panning.origPanY + dy);
    }
  }

  function onCanvasPointerUp(isLeave = false) {
    if (!isLeave && panning && !panning.moved) {
      selectedNodeUid = "";
    }
    draggingNode = null;
    panning = null;
    wiring = null;
  }

  const miniBounds = $derived.by(() => {
    const xs = activePipe.nodes.map((n) => n.x);
    const ys = activePipe.nodes.map((n) => n.y);
    const minX = Math.min(-120, ...xs.map((x) => x - 100));
    const minY = Math.min(-80, ...ys.map((y) => y - 80));
    const maxX = Math.max(1220, ...xs.map((x) => x + NODE_W + 140));
    const maxY = Math.max(580, ...ys.map((y) => y + 200));
    return { minX, minY, w: maxX - minX, h: maxY - minY };
  });

  const miniViewport = $derived.by(() => {
    const vw = (canvasW > 0 ? canvasW : 920) / zoom;
    const vh = (canvasH > 0 ? canvasH : 520) / zoom;
    return {
      x: -panX / zoom,
      y: -panY / zoom,
      w: vw,
      h: vh,
    };
  });

  function panToMinimapPoint(clientX: number, clientY: number) {
    if (!minimapSvgEl) return;
    const rect = minimapSvgEl.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) return;
    const b = miniBounds;
    const scale = Math.min(rect.width / b.w, rect.height / b.h);
    const drawW = b.w * scale;
    const drawH = b.h * scale;
    const offX = (rect.width - drawW) / 2;
    const offY = (rect.height - drawH) / 2;
    const gx = b.minX + (clientX - rect.left - offX) / scale;
    const gy = b.minY + (clientY - rect.top - offY) / scale;
    const cw = canvasW > 0 ? canvasW : 920;
    const ch = canvasH > 0 ? canvasH : 520;
    panX = Math.round(cw / 2 - gx * zoom);
    panY = Math.round(ch / 2 - gy * zoom);
  }

  function onMinimapPointerDown(e: PointerEvent) {
    if (e.button !== 0) return;
    e.preventDefault();
    e.stopPropagation();
    const el = e.currentTarget as HTMLElement | null;
    try {
      el?.setPointerCapture(e.pointerId);
    } catch {
      // Optional pointer capture
    }
    minimapDragging = true;
    panToMinimapPoint(e.clientX, e.clientY);
  }

  function onMinimapPointerMove(e: PointerEvent) {
    if (!minimapDragging) return;
    e.stopPropagation();
    panToMinimapPoint(e.clientX, e.clientY);
  }

  function onMinimapPointerUp(e: PointerEvent) {
    if (!minimapDragging) return;
    e.stopPropagation();
    const el = e.currentTarget as HTMLElement | null;
    try {
      if (el?.hasPointerCapture(e.pointerId)) el.releasePointerCapture(e.pointerId);
    } catch {
      // Ignore release errors
    }
    minimapDragging = false;
  }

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
  {@const vw = isDetectionsLive ? liveFrameSize.w : 1280}
  {@const vh = isDetectionsLive ? liveFrameSize.h : 720}
  <!-- Drawn in the frame's own pixels. The marks and labels keep about one size on screen whatever the frame's: they
       are sized for the preview as shown (about 380 px wide floating and compact, 640 px otherwise). -->
  {@const k = vw / (compact ? 380 : 640)}
  {@const midX = vw / 2}
  {@const midY = vh / 2}
  <svg class="annot-svg" viewBox="0 0 {vw} {vh}" preserveAspectRatio="xMidYMid meet" aria-hidden="true">
    <!-- Center reticle -->
    <line x1={midX - 24 * k} y1={midY} x2={midX + 24 * k} y2={midY} stroke="rgba(255,255,255,0.45)" stroke-width={1.5 * k} />
    <line x1={midX} y1={midY - 24 * k} x2={midX} y2={midY + 24 * k} stroke="rgba(255,255,255,0.45)" stroke-width={1.5 * k} />
    <circle cx={midX} cy={midY} r={18 * k} fill="none" stroke="rgba(255,255,255,0.25)" stroke-width={1.2 * k} stroke-dasharray="{4 * k} {4 * k}" />

    {#if activeOverlayStyle !== "Crosshair Only"}
      {#each liveDetections as det (det.id)}
        {@const col = pipelineKind === "fiducial" ? "#10b981" : "#f59e0b"}
        {@const cx = det.x + det.w / 2}
        {@const cy = det.y + det.h / 2}
        {@const pillW = (compact ? 186 : 236) * k}
        {@const pillH = 28 * k}
        {@const pillY = Math.max(4 * k, det.y - 34 * k)}
        {@const pillX = Math.max(4 * k, Math.min(vw - pillW - 4 * k, det.x))}
        {@const line = (compact ? 4 : 3) * k}
        <g>
          <!-- Real 4-corner polygon when reported by eidos:detections, else bounding box -->
          {#if det.corners && det.corners.length >= 4}
            <polygon
              points={det.corners.map((pt) => `${pt[0].toFixed(1)},${pt[1].toFixed(1)}`).join(" ")}
              fill={pipelineKind === "fiducial" ? "rgba(16, 185, 129, 0.14)" : "rgba(245, 158, 11, 0.16)"}
              stroke={col}
              stroke-width={line}
            />
            {#each det.corners as pt, ci (`c-${ci}`)}
              <circle cx={pt[0]} cy={pt[1]} r={4.5 * k} fill={col} />
            {/each}
          {:else}
            <rect
              x={det.x}
              y={det.y}
              width={det.w}
              height={det.h}
              rx={(pipelineKind === "color" ? 28 : 4) * k}
              fill={pipelineKind === "fiducial" ? "rgba(16, 185, 129, 0.12)" : "rgba(245, 158, 11, 0.16)"}
              stroke={col}
              stroke-width={line}
            />
            <circle cx={det.x} cy={det.y} r={5 * k} fill={col} />
            <circle cx={det.x + det.w} cy={det.y} r={5 * k} fill={col} />
            <circle cx={det.x + det.w} cy={det.y + det.h} r={5 * k} fill={col} />
            <circle cx={det.x} cy={det.y + det.h} r={5 * k} fill={col} />
          {/if}

          <!-- 3D Axis Gizmo for fiducials when 3D Axes + IDs -->
          {#if pipelineKind === "fiducial" && activeOverlayStyle === "3D Axes + IDs"}
            <line x1={cx} y1={cy} x2={cx + 52 * k} y2={cy - 8 * k} stroke="#ef4444" stroke-width={3.5 * k} stroke-linecap="round" />
            <line x1={cx} y1={cy} x2={cx - 8 * k} y2={cy - 52 * k} stroke="#22c55e" stroke-width={3.5 * k} stroke-linecap="round" />
            <line x1={cx} y1={cy} x2={cx + 26 * k} y2={cy + 36 * k} stroke="#38bdf8" stroke-width={3.5 * k} stroke-linecap="round" />
          {:else}
            <line x1={cx - 12 * k} y1={cy} x2={cx + 12 * k} y2={cy} stroke={col} stroke-width={2.5 * k} />
            <line x1={cx} y1={cy - 12 * k} x2={cx} y2={cy + 12 * k} stroke={col} stroke-width={2.5 * k} />
          {/if}

          <!-- Tag / Target ID label pill -->
          <rect x={pillX} y={pillY} width={pillW} height={pillH} rx={6 * k} fill="rgba(9, 12, 16, 0.88)" stroke={col} stroke-width={1.6 * k} />
          <text
            x={pillX + 10 * k}
            y={pillY + 19 * k}
            fill="#f8fafc"
            font-size={(compact ? 15 : 14) * k}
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

{#snippet paramEditor(node: GraphNode, param: CatalogParam)}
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
          schedulePipelinePatch(node, param, val, true);
        }}
      >
        {#each param.options as opt (opt)}
          <option value={opt}>{opt}</option>
        {/each}
      </select>
    </label>
  {:else if param.text !== undefined}
    <label class="param-sel-row">
      <span class="param-sel-lbl">{param.label}</span>
      <input
        class="inp mono param-sel"
        type="text"
        aria-label={param.label}
        placeholder={param.placeholder ?? ""}
        value={param.text}
        onchange={(e) => {
          const val = (e.currentTarget as HTMLInputElement).value;
          param.text = val;
          dirtyTextParams.add(`${activePipe.id}|${node.uid}|${param.key}`);
          schedulePipelinePatch(node, param, val, true);
        }}
      />
    </label>
  {:else}
    <StudioControl
      label={param.label}
      bind:value={param.value}
      min={param.min}
      max={param.max}
      step={param.step}
      decimals={param.step < 1 ? 2 : 0}
      onchange={(v) => schedulePipelinePatch(node, param, v, false)}
    />
  {/if}
{/snippet}

<div
  class="pipe-shell"
  class:no-drawer={!showLeftPanel}
  data-workspace="pipelines"
>
  <!-- Unified Collapsible Left Drawer: Graphs | Nodes -->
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
          <span>Nodes</span>
          <span class="d-cnt mono">{allCatalog.length}</span>
        </button>
      </div>

      {#if leftTab === "graphs"}
        <div class="drawer-body">
          <div class="graphs-subbar">
            <span class="faint ell" style="font-size:11px">
              {hasLiveDaedalus ? `Daedalus · ${boardName}` : `Saved on ${boardName}`}
            </span>
            <div style="display:flex;align-items:center;gap:4px">
              <button
                type="button"
                class="btn sm quiet"
                disabled={!online || loadingPipes}
                title="Refresh pipelines from board"
                aria-label="Refresh board pipelines"
                onclick={() => void loadBoardPipelines(true)}
              >
                <Icon name="retry" />
              </button>
              <button type="button" class="btn sm pri" onclick={openNewPipelineModal}>
                <Icon name="plus" />New
              </button>
            </div>
          </div>

          <div class="pipe-list">
            {#each pipelines as pipe (pipe.id)}
              {@const isRunning = runningPipeIds.includes(pipe.id)}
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
        <!-- Scratch-Style Color-Coded Nodes -->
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
    <!-- Single Clean Top Bar (zero wrapped orphan rows even at 1024×680) -->
    <div class="ph pipe-ph" class:is-simple={viewMode === "simple"}>
      <button
        type="button"
        class="btn sm {showLeftPanel ? '' : 'quiet'}"
        title={showLeftPanel ? "Hide Graphs & Nodes drawer" : "Show Graphs & Nodes drawer"}
        onclick={() => (showLeftPanel = !showLeftPanel)}
      >
        <Icon name="layers" />{showLeftPanel ? "Panel" : "Graphs"}
      </button>

      {#if viewMode === "simple"}
        <div class="pipe-picker-wrap">
          <span class="pipe-dot" style="background:{activePipe.color}"></span>
          <select
            class="sel pipe-picker"
            aria-label="Active pipeline"
            value={activePipe.id}
            onchange={(e) => {
              const nextId = (e.currentTarget as HTMLSelectElement).value;
              activePipeId = nextId;
              const found = pipelines.find((p) => p.id === nextId);
              if (found) selectedNodeUid = found.nodes[1]?.uid ?? found.nodes[0]?.uid ?? "";
            }}
          >
            {#each pipelines as p (p.id)}
              <option value={p.id}>
                {runningPipeIds.includes(p.id) ? "● " : ""}{p.name}
              </option>
            {/each}
          </select>
        </div>
      {:else}
        <span class="pipe-dot" style="background:{activePipe.color}"></span>
        <h2 class="ell" style="max-width:155px">{activePipe.name}</h2>
      {/if}

      {#if isActiveRunning}
        <span class="run-pill is-active" data-pipeline-status="active">
          <span class="live-dot"></span>LIVE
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
        {isActiveRunning ? "Stop" : "Activate"}
      </button>

      <span class="chip {isHeatmapLive ? 'ok' : 'neu'} mono" title={isHeatmapLive ? "Live per-frame board execution timing" : "Estimated frame processing time"}>
        {totalMs.toFixed(1)} ms · {estFps} fps{isHeatmapLive ? " · live" : ""}
      </span>

      <span class="sp"></span>

      {#if viewMode === "simple"}
        <button
          type="button"
          class="btn sm {showOverlay ? 'pri' : 'quiet'}"
          onclick={() => (showOverlay = !showOverlay)}
        >
          <Icon name={showOverlay ? "eye" : "eyeOff"} />
          {showOverlay ? "Overlay" : "Raw"}
        </button>
      {:else}
        <button
          type="button"
          class="btn sm {showModelsModal ? 'pri' : 'quiet'}"
          data-models-btn
          title="Manage on-board AI models (/data/models)"
          onclick={openModelsModal}
        >
          <Icon name="cube" />Models
        </button>
      {/if}

      <div class="mode-seg" role="tablist" aria-label="Pipeline editor view">
        <button
          type="button"
          class="btn sm {viewMode === 'simple' ? 'pri' : 'quiet'}"
          data-pipe-mode="simple"
          onclick={() => {
            viewMode = "simple";
            previewExpanded = false;
          }}
        >
          <Icon name="eye" />Simple
        </button>
        <button
          type="button"
          class="btn sm {viewMode === 'graph' ? 'pri' : 'quiet'}"
          data-pipe-mode="graph"
          onclick={() => {
            viewMode = "graph";
            previewExpanded = false;
          }}
        >
          <Icon name="layers" />Graph
        </button>
      </div>

      <button
        type="button"
        class="btn sm pri"
        data-new-pipeline
        onclick={openNewPipelineModal}
      >
        <Icon name="plus" />New
      </button>

      {#if viewMode === "graph"}
        <button
          type="button"
          class="btn sm {showHeatmap ? 'pri' : 'quiet'}"
          title="Toggle per-node execution timing heatmap"
          onclick={() => (showHeatmap = !showHeatmap)}
        >
          <Icon name="thermometer" />Heat
        </button>
        <button
          type="button"
          class="btn sm {showTransfers ? 'pri' : 'quiet'}"
          title="Show wire data transfer and format conversions"
          onclick={() => (showTransfers = !showTransfers)}
        >
          <Icon name="activity" />Wires
        </button>
        <button
          type="button"
          class="btn sm {showMiniPreview ? 'pri' : 'quiet'}"
          title="Toggle floating live pipeline preview window"
          onclick={() => {
            showMiniPreview = !showMiniPreview;
            if (!showMiniPreview) {
              previewExpanded = false;
              floatCollapsed = false;
            }
          }}
        >
          <Icon name="camera" />Preview
        </button>
        <button
          type="button"
          class="btn sm {showInspector ? '' : 'quiet'}"
          title="Toggle selected node inspector"
          onclick={() => (showInspector = !showInspector)}
        >
          Inspect
        </button>
        <button type="button" class="btn sm quiet" title="Auto-arrange graph nodes" onclick={autoArrange}>Arrange</button>
        <button
          type="button"
          class="btn sm quiet"
          title="Reset canvas zoom and pan"
          onclick={() => {
            zoom = 0.86;
            panX = 18;
            panY = 20;
          }}
        >
          Reset
        </button>
      {/if}
    </div>

    <ActivePipelinesBar
      {boardId}
      currentTab="pipelines"
      {onNavigate}
      onSelectGraph={(g) => {
        if (pipelines.some((p) => p.id === g)) activePipeId = g;
      }}
    />

    {#if notice}
      <Notice tone={notice.tone} text={notice.text} style="margin:6px 10px 0" ondismiss={() => (notice = null)} />
    {/if}

    {#if viewMode === "simple"}
      <!-- Clean, Spacious Pipeline-First Simple View (single top bar, zero redundant toolbars) -->
      <div
        class="simple-grid"
        class:expanded={previewExpanded}
        data-pipeline-simple-view
        style={!previewExpanded ? `grid-template-columns: minmax(0, 1fr) 6px ${simpleTuneWidth}px` : undefined}
      >
        <div class="simple-stage-col">
          <div class="simple-video" data-pipeline-preview data-pipeline-preview-pane>
            {#if activePreviewSrc}
              <img
                class="simple-img"
                src={activePreviewSrc}
                alt="Live pipeline preview"
                onload={() => {
                  if (usePipelinePreviewMjpeg) {
                    previewStreamLive = true;
                    camStatus = "live";
                  }
                }}
                onerror={() => {
                  if (usePipelinePreviewMjpeg) {
                    previewStreamLive = false;
                    previewStreamFailedFor = previewStreamKey;
                  }
                }}
              />
            {:else}
              <div class="stage-synthetic">
                <div class="stage-grid-bg"></div>
                <div class="stage-hint faint">
                  <Icon name="camera" />
                  <span>
                    {`${activePipe.cameraIds.join(" + ")} · awaiting live video frames`}
                  </span>
                </div>
              </div>
            {/if}

            {#if showOverlay && tagsMatchActivePreview && liveDetections.length > 0}
              {@render annotatedOverlaySvg(false)}
            {/if}
            {#if showOverlay && mlMatchesActivePreview}
              <MlOverlay ml={liveMlPayload} camera={activeCamera} />
            {/if}

            <!-- Subtle floating stage corner actions (Expand + Pop-out) -->
            <div class="stage-corner-acts">
              <button
                type="button"
                class="stage-icon-btn"
                title={previewExpanded ? "Restore split view" : "Expand preview pane"}
                aria-label={previewExpanded ? "Restore split view" : "Expand preview pane"}
                onclick={() => (previewExpanded = !previewExpanded)}
              >
                <Icon name={previewExpanded ? "minimize" : "maximize"} />
              </button>
              <button
                type="button"
                class="stage-icon-btn"
                data-pipeline-popout
                title="Pop out pipeline preview into standalone window"
                aria-label="Pop out preview"
                onclick={popoutPipelinePreview}
              >
                <Icon name="external" />
              </button>
            </div>

            <div class="stage-hud mono">
              <span class="hud-pill {isActiveRunning ? 'ok' : 'neu'}">
                {#if previewStreamLive}
                  LIVE
                {:else if isActiveRunning}
                  {isSelectedMlPipe ? "AI · RUNNING" : isSelectedDepthPipe ? "DEPTH · RUNNING" : "RUNNING"}
                {:else}
                  STORED
                {/if}
              </span>
              <span class="hud-pill neu">
                {#if isSelectedMlPipe}
                  {liveMlPayload?.classes?.length ? `${liveMlPayload.classes.length} classes` : liveMlPayload?.detections?.length ? `${liveMlPayload.detections.length} objects` : "Awaiting inference"}
                {:else if isSelectedDepthPipe}
                  Depth &amp; 3D Map
                {:else}
                  {`${pipelineKind === "fiducial" ? activeTagFamily : "HSV / Contour"} · ${liveDetections.length} ${liveDetections.length === 1 ? "tag" : "tags"}`}
                {/if}
              </span>
              <span class="hud-pill {previewStreamLive || camStatus === 'live' ? 'ok' : 'neu'}" data-pipeline-rates>
                {camStatus === "live" && streamFps > 0 ? `camera ${streamFps} fps` : `${estFps} fps est`}{resultRateText ? ` · ${resultRateText}` : ""}
              </span>
            </div>
          </div>

          {#if !previewExpanded}
            <!-- Pointer-Captured Horizontal Splitter between Video Preview & Live Results -->
            <div
              class="split-bar-h"
              class:dragging={activeSplitDrag === "simple-h"}
              role="separator"
              aria-orientation="horizontal"
              aria-label="Resize pipeline preview height"
              onpointerdown={(e) => startSplitDrag("simple-h", e)}
              onpointermove={moveSplitDrag}
              onpointerup={endSplitDrag}
              onpointercancel={endSplitDrag}
            >
              <span class="split-grip-h"></span>
            </div>

            <!-- Modality-Aware Live Results Card -->
            <div class="det-card" style="height:{simpleDetHeight}px">
              {#if isSelectedMlPipe}
                <div class="det-head">
                  <b>Live AI Output</b>
                  <span class="chip {liveMlPayload ? 'ok' : 'neu'} mono">
                    {liveMlPayload ? `${liveMlFps > 0 ? `${liveMlFps} fps` : `${totalMs.toFixed(1)} ms`} · ${(liveMlPayload.accelerator ?? "CPU").toUpperCase()}` : "Standby"}
                  </span>
                  <span class="sp"></span>
                  <button type="button" class="btn sm quiet" onclick={openModelsModal}>
                    <Icon name="chip" />Models
                  </button>
                  <span class="faint mono" style="font-size:10.5px">
                    Frame time: {totalMs.toFixed(2)} ms ({totalUs} µs)
                  </span>
                </div>
                <div class="det-tbl mono">
                  {#if liveMlPayload?.classes && liveMlPayload.classes.length > 0}
                    <div class="det-row det-h">
                      <span>Class</span><span>Confidence</span><span>Accel</span><span>Stage Timing</span><span>Camera</span>
                    </div>
                    {#each liveMlPayload.classes.slice(0, 5) as cls, idx (idx)}
                      <div class="det-row">
                        <b>{cls.label ?? `class ${cls.class_id ?? idx}`}</b>
                        <span class="ok-txt">{Math.round((cls.confidence ?? 0) * 100)}%</span>
                        <span>{(liveMlPayload.accelerator ?? "cpu").toUpperCase()}</span>
                        <span>{liveMlInferUs > 0 ? `${(liveMlInferUs / 1000).toFixed(1)} ms infer` : "—"}</span>
                        <span class="faint ell">{liveMlPayload.camera ?? activeCamera?.name ?? "—"}</span>
                      </div>
                    {/each}
                  {:else if liveMlPayload?.detections && liveMlPayload.detections.length > 0}
                    <div class="det-row det-h">
                      <span>Object</span><span>Confidence</span><span>Box (x1, y1, x2, y2)</span><span>Accel</span><span>Camera</span>
                    </div>
                    {#each liveMlPayload.detections.slice(0, 5) as d, idx (idx)}
                      <div class="det-row">
                        <b>{d.label ?? `class ${d.class_id ?? idx}`}</b>
                        <span class="ok-txt">{Math.round((d.confidence ?? 0) * 100)}%</span>
                        <span>{Array.isArray(d.bbox) ? d.bbox.map((v) => Math.round(Number(v))).join(", ") : "—"}</span>
                        <span>{(liveMlPayload.accelerator ?? "cpu").toUpperCase()}</span>
                        <span class="faint ell">{liveMlPayload.camera ?? activeCamera?.name ?? "—"}</span>
                      </div>
                    {/each}
                  {:else}
                    <div class="faint" style="padding:10px 0;font-size:11px">
                      {isActiveRunning ? "Waiting for live AI inference output from board…" : "Activate this AI pipeline to stream live classifications or bounding boxes."}
                    </div>
                  {/if}
                </div>
              {:else if isSelectedDepthPipe}
                <div class="det-head">
                  <b>Live Depth &amp; 3D Output</b>
                  <span class="chip {isActiveRunning ? 'ok' : 'neu'} mono">
                    {isActiveRunning ? "Streaming" : "Stored"}
                  </span>
                  <span class="sp"></span>
                  {#if onNavigate}
                    <button type="button" class="btn sm pri" onclick={() => onNavigate("depth3d")}>
                      <Icon name="cube" />Open Depth Overlay →
                    </button>
                  {/if}
                  <span class="faint mono" style="font-size:10.5px">
                    Frame time: {totalMs.toFixed(2)} ms ({totalUs} µs)
                  </span>
                </div>
                <div class="faint mono" style="padding:10px 12px;font-size:11px;line-height:1.5">
                  Stereo depth grids &amp; 3D point clouds publish over Orion to the <b>3D &amp; Depth</b> workspace. Source camera: <b>{depthSourceCamera ?? activeCamera?.name ?? activePipe.cameraIds.join(", ")}</b>.
                </div>
              {:else}
                <div class="det-head">
                  <b>Live Detections</b>
                  <span class="chip {isDetectionsLive ? 'ok' : 'neu'} mono">
                    {liveDetections.length} {liveDetections.length === 1 ? "tag" : "tags"}{isDetectionsLive ? " · live" : ""}
                  </span>
                  <span class="sp"></span>
                  <span class="faint mono" style="font-size:10.5px">
                    Frame time: {totalMs.toFixed(2)} ms ({totalUs} µs)
                  </span>
                </div>
                <div class="det-tbl mono">
                  <div class="det-row det-h">
                    <span>Target</span><span>Family</span><span>Pose (X, Y, Z)</span><span>Yaw</span><span>Ham / Margin</span>
                  </div>
                  {#if liveDetections.length === 0}
                    <div class="faint" style="padding:10px 0;font-size:11px">
                      No fiducial targets currently detected in view.
                    </div>
                  {:else}
                    {#each liveDetections as d (d.id)}
                      <div class="det-row">
                        <b>{d.label}</b>
                        <span>{d.family}</span>
                        <span>{d.poseX.toFixed(2)}, {d.poseY.toFixed(2)}, {d.poseZ.toFixed(2)} m</span>
                        <span>{d.yawDeg.toFixed(1)}°</span>
                        <span class="ok-txt">
                          {d.hamming !== undefined ? `h:${d.hamming} · ` : ""}{d.margin.toFixed(1)}
                        </span>
                      </div>
                    {/each}
                  {/if}
                </div>
              {/if}
            </div>
          {/if}
        </div>

        {#if !previewExpanded}
          <!-- Pointer-Captured Vertical Splitter between Preview Stage & Graph I/O Parameters -->
          <div
            class="split-bar-v"
            class:dragging={activeSplitDrag === "simple-v"}
            role="separator"
            aria-orientation="vertical"
            aria-label="Resize pipeline preview width"
            onpointerdown={(e) => startSplitDrag("simple-v", e)}
            onpointermove={moveSplitDrag}
            onpointerup={endSplitDrag}
            onpointercancel={endSplitDrag}
          >
            <span class="split-grip-v"></span>
          </div>

          <!-- Clean Primary Controls + Collapsed Advanced Disclosure -->
          <aside class="simple-tune" data-pipeline-simple-io>
            <div class="tune-head">
              <b>Controls</b>
              <span class="sp"></span>
              <button
                type="button"
                class="btn sm {showModelsModal ? 'pri' : 'quiet'}"
                data-models-btn
                title="Manage on-board AI models (/data/models)"
                onclick={openModelsModal}
              >
                <Icon name="cube" />Models
              </button>
              <button
                type="button"
                class="btn sm quiet"
                title="Open underlying node graph editor"
                onclick={() => (viewMode = "graph")}
              >
                <Icon name="layers" />Graph
              </button>
            </div>
            <div class="tune-scroll">
              <!-- Graph Inputs (clean Camera / Sensor selectors) -->
              {#if graphInputNodes.length > 0}
                <div class="tune-group">
                  <div class="tune-g-title">
                    <span>Input Source</span>
                  </div>
                  <div class="tune-params">
                    {#each graphInputNodes as srcNode (srcNode.uid)}
                      {#if isSingleCamNode(srcNode.catalogId)}
                        <label class="ie-field">
                          <span class="ie-lbl">Camera</span>
                          <select
                            class="sel mono"
                            value={nodeStringParam(srcNode, "camera", liveCameraOptions[0]?.id ?? "cam0")}
                            onchange={(e) =>
                              setNodeBindingParam(
                                srcNode,
                                "camera",
                                "Camera Source",
                                (e.currentTarget as HTMLSelectElement).value,
                                liveCameraOptions.map((c) => c.id),
                              )}
                          >
                            {#each liveCameraOptions as opt (opt.id)}
                              <option value={opt.id}>{opt.label}</option>
                            {/each}
                          </select>
                        </label>
                      {:else if isStereoCamNode(srcNode.catalogId)}
                        <label class="ie-field">
                          <span class="ie-lbl">Left Camera</span>
                          <select
                            class="sel mono"
                            value={nodeStringParam(srcNode, "left_camera", liveCameraOptions[0]?.id ?? "cam0")}
                            onchange={(e) =>
                              setNodeBindingParam(
                                srcNode,
                                "left_camera",
                                "Left Camera",
                                (e.currentTarget as HTMLSelectElement).value,
                                liveCameraOptions.map((c) => c.id),
                              )}
                          >
                            {#each liveCameraOptions as opt (opt.id)}
                              <option value={opt.id}>{opt.label}</option>
                            {/each}
                          </select>
                        </label>
                        <label class="ie-field">
                          <span class="ie-lbl">Right Camera</span>
                          <select
                            class="sel mono"
                            value={nodeStringParam(srcNode, "right_camera", liveCameraOptions[1]?.id ?? liveCameraOptions[0]?.id ?? "cam1")}
                            onchange={(e) =>
                              setNodeBindingParam(
                                srcNode,
                                "right_camera",
                                "Right Camera",
                                (e.currentTarget as HTMLSelectElement).value,
                                liveCameraOptions.map((c) => c.id),
                              )}
                          >
                            {#each liveCameraOptions as opt (opt.id)}
                              <option value={opt.id}>{opt.label}</option>
                            {/each}
                          </select>
                        </label>
                      {:else if isDynamicLemnosNode(srcNode.catalogId)}
                        <label class="ie-field">
                          <span class="ie-lbl">Sensor</span>
                          <select
                            class="sel mono"
                            value={nodeStringParam(srcNode, "device", liveSensorOptions[0]?.id ?? "lemnos.imu")}
                            onchange={(e) =>
                              setNodeBindingParam(
                                srcNode,
                                "device",
                                "Sensor Device",
                                (e.currentTarget as HTMLSelectElement).value,
                                liveSensorOptions.map((s) => s.id),
                              )}
                          >
                            {#each liveSensorOptions as opt (opt.id)}
                              <option value={opt.id}>{opt.label}</option>
                            {/each}
                          </select>
                        </label>
                      {/if}
                    {/each}
                  </div>
                </div>
              {/if}

              <!-- Core Primary Parameters (calm, focused tuning) -->
              {#if simpleParamSplit.primary.length > 0}
                <div class="tune-group">
                  <div class="tune-g-title">
                    <span>Tuning</span>
                  </div>
                  <div class="tune-params">
                    {#each simpleParamSplit.primary as item (`${item.node.uid}-${item.param.key}`)}
                      {@render paramEditor(item.node, item.param)}
                    {/each}
                  </div>
                </div>
              {/if}

              <!-- Secondary Parameters & Graph Outputs tucked neatly behind Advanced disclosure -->
              {#if simpleParamSplit.advanced.length > 0 || graphOutputNodes.length > 0}
                <details class="adv-disclosure">
                  <summary class="adv-summary">
                    <span>Advanced ({simpleParamSplit.advanced.length} params{graphOutputNodes.length > 0 ? ` · ${graphOutputNodes.length} outputs` : ""})</span>
                  </summary>
                  <div class="adv-body">
                    {#each simpleParamSplit.advanced as item (`${item.node.uid}-${item.param.key}`)}
                      {@render paramEditor(item.node, item.param)}
                    {/each}
                    {#if graphOutputNodes.length > 0}
                      <div class="adv-outs">
                        <span class="ie-lbl">Published Outputs</span>
                        {#each graphOutputNodes as outNode (outNode.uid)}
                          <div class="io-out-row mono">
                            <span class="ell">{outNode.name}</span>
                            <span class="faint">{outNode.inputs.map((i) => i.name).join(", ") || "stream"}</span>
                          </div>
                        {/each}
                      </div>
                    {/if}
                  </div>
                </details>
              {/if}
            </div>
          </aside>
        {/if}
      </div>
    {:else}
      <!-- Advanced Node Graph View + Floating Draggable/Resizable Pipeline Preview Window -->
      <div class="graph-layout" style={graphGridStyle}>
        <div class="graph-center-col">
          <!-- Full-Bleed Interactive Node Canvas -->
          <div
            bind:this={canvasEl}
            class="graph-canvas"
            class:wiring-active={Boolean(wiring)}
            role="application"
            aria-label="Vision pipeline node graph canvas"
            onpointerdown={onCanvasPointerDown}
            onpointermove={onCanvasPointerMove}
            onpointerup={() => onCanvasPointerUp(false)}
            onpointerleave={() => onCanvasPointerUp(true)}
            onwheel={(e) => {
              e.preventDefault();
              const factor = e.deltaY < 0 ? 1.07 : 0.93;
              zoom = Math.max(0.45, Math.min(1.6, Number((zoom * factor).toFixed(2))));
            }}
          >
            <div class="graph-world" style="transform:translate({panX}px, {panY}px) scale({zoom})">
              <!-- Wires SVG Layer (with gentle animated flow when pipeline is running) -->
              <svg class="wires-svg" width="2800" height="1800">
                {#each activePipe.edges as ed (ed.id)}
                  {@const fn = activePipe.nodes.find((n) => n.uid === ed.fromNode)}
                  {@const tn = activePipe.nodes.find((n) => n.uid === ed.toNode)}
                  {#if fn && tn}
                    {@const p1 = portPos(fn, "out", ed.fromPort)}
                    {@const p2 = portPos(tn, "in", ed.toPort)}
                    {@const col = SOCKET_META[ed.type].color}
                    {@const dPath = edgePath(p1.x, p1.y, p2.x, p2.y)}
                    <g
                      class="wire-g"
                      role="button"
                      tabindex="0"
                      aria-label="Disconnect wire"
                      onpointerdown={(e) => e.stopPropagation()}
                      onclick={(e) => {
                        e.stopPropagation();
                        removeEdge(ed.id);
                      }}
                      onkeydown={(e) => {
                        if (e.key === "Delete" || e.key === "Backspace" || e.key === "Enter") removeEdge(ed.id);
                      }}
                    >
                      <path d={dPath} fill="none" stroke="transparent" stroke-width="14" />
                      <path
                        d={dPath}
                        fill="none"
                        stroke={col}
                        stroke-width="2.4"
                        stroke-linecap="round"
                        opacity={wiring ? 0.35 : 0.85}
                      />
                      {#if isActiveRunning && !wiring}
                        <path
                          class="wire-flow"
                          d={dPath}
                          fill="none"
                          stroke="#ffffff"
                          stroke-width="2.2"
                          stroke-linecap="round"
                        />
                      {/if}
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

              <!-- Edge Transfer / Conversion Midpoint Pills (smooth opacity & scale transition) -->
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
                    class:visible={showTransfers}
                    style="left:{mx}px; top:{my}px"
                  >
                    {xfer.label}
                  </div>
                {/if}
              {/each}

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
                  style="left:{node.x}px; top:{node.y}px; width:{NODE_W}px; {showHeatmap && !isSel ? `border-color:${heat.color};box-shadow:0 0 0 1px ${heat.color}66, 0 10px 24px rgba(0,0,0,0.48);` : ''}"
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
                    style="border-top:3px solid {showHeatmap ? heat.color : catCol}; {showHeatmap ? `background:${heat.bg};` : ''}"
                  >
                    <span class="src-pill src-{node.source.toLowerCase()}">{node.source}</span>
                    <b class="ell">{node.name}</b>
                    <span class="ms-pill mono">{(t.avg / 1000).toFixed(2)}ms</span>
                  </div>

                  <div class="node-heat-strip mono" class:open={showHeatmap} aria-hidden={!showHeatmap}>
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

                  {#if isSingleCamNode(node.catalogId)}
                    <div class="g-node-bind" role="presentation" onpointerdown={(e) => e.stopPropagation()}>
                      <span class="faint mono">cam</span>
                      <select
                        class="sel node-bind-sel mono"
                        aria-label="Camera source"
                        value={nodeStringParam(node, "camera", liveCameraOptions[0]?.id ?? "cam0")}
                        onchange={(e) =>
                          setNodeBindingParam(
                            node,
                            "camera",
                            "Camera",
                            (e.currentTarget as HTMLSelectElement).value,
                            liveCameraOptions.map((c) => c.id),
                          )}
                      >
                        {#each liveCameraOptions as cam (cam.id)}
                          <option value={cam.id}>{cam.label}</option>
                        {/each}
                      </select>
                    </div>
                  {:else if isStereoCamNode(node.catalogId)}
                    <div class="g-node-bind stereo" role="presentation" onpointerdown={(e) => e.stopPropagation()}>
                      <label class="bind-pair">
                        <span class="faint mono">L</span>
                        <select
                          class="sel node-bind-sel mono"
                          aria-label="Left stereo camera"
                          value={nodeStringParam(node, "left_camera", liveCameraOptions[0]?.id ?? "cam0")}
                          onchange={(e) =>
                            setNodeBindingParam(
                              node,
                              "left_camera",
                              "Left Camera",
                              (e.currentTarget as HTMLSelectElement).value,
                              liveCameraOptions.map((c) => c.id),
                            )}
                        >
                          {#each liveCameraOptions as cam (cam.id)}
                            <option value={cam.id}>{cam.label}</option>
                          {/each}
                        </select>
                      </label>
                      <label class="bind-pair">
                        <span class="faint mono">R</span>
                        <select
                          class="sel node-bind-sel mono"
                          aria-label="Right stereo camera"
                          value={nodeStringParam(node, "right_camera", liveCameraOptions[1]?.id ?? liveCameraOptions[0]?.id ?? "cam1")}
                          onchange={(e) =>
                            setNodeBindingParam(
                              node,
                              "right_camera",
                              "Right Camera",
                              (e.currentTarget as HTMLSelectElement).value,
                              liveCameraOptions.map((c) => c.id),
                            )}
                        >
                          {#each liveCameraOptions as cam (cam.id)}
                            <option value={cam.id}>{cam.label}</option>
                          {/each}
                        </select>
                      </label>
                    </div>
                  {:else if isDynamicLemnosNode(node.catalogId)}
                    <div class="g-node-bind" role="presentation" onpointerdown={(e) => e.stopPropagation()}>
                      <span class="faint mono">dev</span>
                      <select
                        class="sel node-bind-sel mono"
                        aria-label="Board Lemnos sensor"
                        value={nodeStringParam(node, "resource", liveSensorOptions[0]?.id ?? "lemnos.imu")}
                        onchange={(e) =>
                          setNodeBindingParam(
                            node,
                            "resource",
                            "Board Resource",
                            (e.currentTarget as HTMLSelectElement).value,
                            liveSensorOptions.map((s) => s.id),
                          )}
                      >
                        {#each liveSensorOptions as s (s.id)}
                          <option value={s.id}>{s.label}</option>
                        {/each}
                      </select>
                    </div>
                  {/if}
                </div>
              {/each}
            </div>

            <!-- Heatmap Legend Overlay (Top-Right of Canvas) -->
            <div class="canvas-legend mono" class:visible={showHeatmap} aria-hidden={!showHeatmap}>
              {#if isHeatmapLive}
                <span class="chip ok" style="padding:0 5px;font-size:9px">LIVE</span>
              {/if}
              <span class="leg-chip" style="--c:#10b981">&lt;15% cool</span>
              <span class="leg-chip" style="--c:#f59e0b">15–32% warm</span>
              <span class="leg-chip" style="--c:#e5484d">&gt;32% hot</span>
              <span class="faint">Total {totalUs} µs</span>
            </div>

            <!-- Real Interactive Minimap Overlay (Bottom-Right: live viewport rect + click/drag pan!) -->
            <div
              class="minimap"
              class:dragging={minimapDragging}
              role="application"
              aria-label="Graph minimap — click or drag to pan"
              data-graph-minimap
              onpointerdown={onMinimapPointerDown}
              onpointermove={onMinimapPointerMove}
              onpointerup={onMinimapPointerUp}
              onpointercancel={onMinimapPointerUp}
            >
              <svg
                bind:this={minimapSvgEl}
                viewBox="{miniBounds.minX} {miniBounds.minY} {miniBounds.w} {miniBounds.h}"
                width="156"
                height="92"
                preserveAspectRatio="xMidYMid meet"
              >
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
                      stroke-width="11"
                      opacity="0.72"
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
                    fill={n.uid === selectedNodeUid ? "#e5484d" : showHeatmap ? heatMeta(pct).color : "#64748b"}
                  />
                {/each}
                <!-- Exact Live Viewport Rectangle synced 1:1 to panX, panY, zoom & canvasEl size -->
                <rect
                  class="mini-vp"
                  x={miniViewport.x}
                  y={miniViewport.y}
                  width={miniViewport.w}
                  height={miniViewport.h}
                  rx="16"
                />
              </svg>
            </div>
          </div>

          <!-- Floating, Draggable & Resizable Live Pipeline Preview Window -->
          {#if showMiniPreview}
            {@const displayFps = camStatus === "live" && streamFps > 0 ? streamFps : estFps}
            {@const previewLiveNow = previewStreamLive || isActiveRunning}
            {#if floatCollapsed && !previewExpanded}
              <!-- Compact Floating Pill -->
              <div
                class="float-preview float-pill"
                class:dragging={floatDrag?.mode === "move"}
                style="left:{floatX}px; top:{floatY}px;"
                role="region"
                aria-label="Collapsed live pipeline preview"
                data-pipeline-preview-pane
                onpointerdown={(e) => startFloatDrag("move", e)}
                onpointermove={moveFloatDrag}
                onpointerup={endFloatDrag}
                onpointercancel={endFloatDrag}
              >
                <span class="live-dot-sm" style="background:{previewLiveNow ? 'var(--ok)' : 'var(--fg-faint)'}"></span>
                <b style="font-size:11px;white-space:nowrap">Live Preview</b>
                <span class="faint mono" style="font-size:10.5px;white-space:nowrap">
                  · {liveDetections.length} {liveDetections.length === 1 ? "tag" : "tags"} · {displayFps} fps{resultRateText ? ` · ${resultRateText}` : ""}
                </span>
                <button
                  type="button"
                  class="btn sm pri"
                  title="Restore floating preview window"
                  onclick={() => {
                    floatCollapsed = false;
                    clampFloatingPreview(floatX, floatY, floatW, floatH);
                  }}
                >
                  Expand
                </button>
                <button
                  type="button"
                  class="btn sm quiet"
                  title="Pop out pipeline preview into standalone window"
                  data-pipeline-popout
                  onclick={popoutPipelinePreview}
                >
                  <Icon name="external" />
                </button>
              </div>
            {:else}
              <!-- Full Floating Window (or Maximized inside Graph Stage) -->
              <div
                class="float-preview"
                class:expanded={previewExpanded}
                class:dragging={Boolean(floatDrag)}
                style={previewExpanded ? undefined : `left:${floatX}px; top:${floatY}px; width:${floatW}px; height:${floatH}px;`}
                role="region"
                aria-label="Live pipeline preview"
                data-pipeline-preview-pane
              >
                <div
                  class="float-prev-hdr"
                  class:draggable={!previewExpanded}
                  role="presentation"
                  onpointerdown={(e) => startFloatDrag("move", e)}
                  onpointermove={moveFloatDrag}
                  onpointerup={endFloatDrag}
                  onpointercancel={endFloatDrag}
                >
                  <span class="live-dot-sm" style="background:{previewLiveNow ? 'var(--ok)' : 'var(--fg-faint)'};flex-shrink:0"></span>
                  <b class="ell" style="font-size:11px;min-width:48px">Live Preview</b>
                  <span class="chip {isDetectionsLive ? 'ok' : 'neu'} mono" style="font-size:10px;flex-shrink:0">
                    {liveDetections.length} {liveDetections.length === 1 ? "tag" : "tags"}
                  </span>
                  <span class="faint mono ell" style="font-size:10px;min-width:0;flex:1" data-pipeline-rates>
                    {camStatus === "live" && streamFps > 0 ? `camera ${streamFps} fps` : `${estFps} fps est`}{resultRateText ? ` · ${resultRateText}` : ""}
                  </span>
                  <button
                    type="button"
                    class="btn sm {showOverlay ? 'pri' : 'quiet'} float-ov-btn"
                    title="Toggle detection SVG overlay"
                    onclick={() => (showOverlay = !showOverlay)}
                  >
                    <Icon name={showOverlay ? "eye" : "eyeOff"} />{showOverlay ? "Overlay" : "Raw"}
                  </button>
                  {#if !previewExpanded}
                    <button
                      type="button"
                      class="btn sm quiet"
                      title="Collapse to compact floating pill"
                      aria-label="Collapse preview to pill"
                      onclick={() => (floatCollapsed = true)}
                    >
                      <Icon name="minimize" />
                    </button>
                  {/if}
                  <button
                    type="button"
                    class="btn sm quiet"
                    title={previewExpanded ? "Restore floating window" : "Maximize preview inside graph stage"}
                    data-preview-expand
                    onclick={() => {
                      previewExpanded = !previewExpanded;
                      floatCollapsed = false;
                    }}
                  >
                    <Icon name={previewExpanded ? "minimize" : "maximize"} />
                    {previewExpanded ? "Restore" : ""}
                  </button>
                  <button
                    type="button"
                    class="btn sm quiet"
                    title="Pop out pipeline preview into standalone window"
                    data-pipeline-popout
                    onclick={popoutPipelinePreview}
                  >
                    <Icon name="external" />
                  </button>
                  <button
                    type="button"
                    class="btn sm quiet"
                    aria-label="Close preview window"
                    onclick={() => {
                      showMiniPreview = false;
                      previewExpanded = false;
                      floatCollapsed = false;
                    }}
                  >
                    <Icon name="x" />
                  </button>
                </div>

                <div class="float-prev-body" class:with-dets={previewExpanded || floatW >= 500}>
                  <div class="float-prev-video">
                    {#if activePreviewSrc}
                      <img
                        class="simple-img"
                        src={activePreviewSrc}
                        alt="Live pipeline preview"
                        onload={() => {
                          if (usePipelinePreviewMjpeg) {
                            previewStreamLive = true;
                            camStatus = "live";
                          }
                        }}
                        onerror={() => {
                          if (usePipelinePreviewMjpeg) {
                            previewStreamLive = false;
                            previewStreamFailedFor = previewStreamKey;
                          }
                        }}
                      />
                    {:else}
                      <div class="stage-synthetic">
                        <div class="stage-grid-bg"></div>
                        <div class="stage-hint faint">
                          <Icon name="camera" />
                          <span>
                            {isActiveRunning ? "Awaiting live preview frames…" : "Activate pipeline for live preview"}
                          </span>
                        </div>
                      </div>
                    {/if}
                    {#if showOverlay && tagsMatchActivePreview && liveDetections.length > 0}
                      {@render annotatedOverlaySvg(!previewExpanded && floatW < 460)}
                    {/if}
                    {#if showOverlay && mlMatchesActivePreview}
                      <MlOverlay ml={liveMlPayload} camera={activeCamera} compact={!previewExpanded && floatW < 460} />
                    {/if}
                  </div>

                  {#if previewExpanded || floatW >= 500}
                    <div class="float-prev-dets mono">
                      <div class="dock-det-hdr">
                        <span>Detections ({liveDetections.length})</span>
                        <span class="faint">{activeTagFamily}</span>
                      </div>
                      {#if liveDetections.length === 0}
                        <div class="faint" style="font-size:10.5px;padding:6px 0">No targets in view</div>
                      {:else}
                        <div class="dock-det-list">
                          {#each liveDetections as d (d.id)}
                            <div class="dock-det-item">
                              <div class="dock-det-top">
                                <b>{d.label}</b>
                                <span class="ok-txt">{d.distM.toFixed(2)} m · {d.yawDeg.toFixed(1)}°</span>
                              </div>
                              <div class="faint" style="font-size:9.5px">
                                xyz ({d.poseX.toFixed(2)}, {d.poseY.toFixed(2)}, {d.poseZ.toFixed(2)}) · {d.hamming !== undefined ? `h:${d.hamming} ` : ""}m:{d.margin.toFixed(0)}
                              </div>
                            </div>
                          {/each}
                        </div>
                      {/if}
                    </div>
                  {/if}
                </div>

                {#if !previewExpanded}
                  <div
                    class="float-resize-handle"
                    role="presentation"
                    title="Drag to resize preview window"
                    onpointerdown={(e) => startFloatDrag("resize", e)}
                    onpointermove={moveFloatDrag}
                    onpointerup={endFloatDrag}
                    onpointercancel={endFloatDrag}
                  ></div>
                {/if}
              </div>
            {/if}
          {/if}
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
                  <div style="display:flex;align-items:center;gap:5px;min-width:0;overflow:hidden">
                    <span class="src-pill src-{selectedNode.source.toLowerCase()}" style="flex:none">{selectedNode.source}</span>
                    <span class="chip neu mono" style="min-width:0;flex:0 1 auto;overflow:hidden"><span class="ell">{selectedNode.category}</span></span>
                  </div>
                  <b class="ell" style="display:block;margin-top:4px">{selectedNode.name}</b>
                  <span class="faint mono ell" style="display:block;font-size:10px">{selectedNode.catalogId}</span>
                </div>
                <button type="button" class="btn sm danger" style="flex:none" title="Remove node" onclick={removeSelectedNode}>
                  <Icon name="trash" />
                </button>
              </div>

              <div class="insp-scroll">
                <!-- Per-Node Execution Timing Card (avg / p50 / p90 / p99 / max µs — STRICTLY NO min!) -->
                <div class="insp-timing-card">
                  <div class="insp-timing-top">
                    <span class="sec-lbl">Execution Timing (µs){isHeatmapLive ? " · LIVE" : ""}</span>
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

                {#if isSingleCamNode(selectedNode.catalogId)}
                  <label class="param-sel-row">
                    <span class="param-sel-lbl">Camera Source</span>
                    <select
                      class="sel param-sel mono"
                      aria-label="Inspector camera source"
                      value={nodeStringParam(selectedNode, "camera", liveCameraOptions[0]?.id ?? "cam0")}
                      onchange={(e) =>
                        setNodeBindingParam(
                          selectedNode,
                          "camera",
                          "Camera",
                          (e.currentTarget as HTMLSelectElement).value,
                          liveCameraOptions.map((c) => c.id),
                        )}
                    >
                      {#each liveCameraOptions as cam (cam.id)}
                        <option value={cam.id}>{cam.label}</option>
                      {/each}
                    </select>
                  </label>
                {:else if isStereoCamNode(selectedNode.catalogId)}
                  <label class="param-sel-row">
                    <span class="param-sel-lbl">Left Camera</span>
                    <select
                      class="sel param-sel mono"
                      aria-label="Inspector left camera"
                      value={nodeStringParam(selectedNode, "left_camera", liveCameraOptions[0]?.id ?? "cam0")}
                      onchange={(e) =>
                        setNodeBindingParam(
                          selectedNode,
                          "left_camera",
                          "Left Camera",
                          (e.currentTarget as HTMLSelectElement).value,
                          liveCameraOptions.map((c) => c.id),
                        )}
                    >
                      {#each liveCameraOptions as cam (cam.id)}
                        <option value={cam.id}>{cam.label}</option>
                      {/each}
                    </select>
                  </label>
                  <label class="param-sel-row">
                    <span class="param-sel-lbl">Right Camera</span>
                    <select
                      class="sel param-sel mono"
                      aria-label="Inspector right camera"
                      value={nodeStringParam(selectedNode, "right_camera", liveCameraOptions[1]?.id ?? liveCameraOptions[0]?.id ?? "cam1")}
                      onchange={(e) =>
                        setNodeBindingParam(
                          selectedNode,
                          "right_camera",
                          "Right Camera",
                          (e.currentTarget as HTMLSelectElement).value,
                          liveCameraOptions.map((c) => c.id),
                        )}
                    >
                      {#each liveCameraOptions as cam (cam.id)}
                        <option value={cam.id}>{cam.label}</option>
                      {/each}
                    </select>
                  </label>
                {:else if isDynamicLemnosNode(selectedNode.catalogId)}
                  <label class="param-sel-row">
                    <span class="param-sel-lbl">Board Sensor / Resource</span>
                    <select
                      class="sel param-sel mono"
                      aria-label="Inspector Lemnos resource"
                      value={nodeStringParam(selectedNode, "resource", liveSensorOptions[0]?.id ?? "lemnos.imu")}
                      onchange={(e) =>
                        setNodeBindingParam(
                          selectedNode,
                          "resource",
                          "Board Resource",
                          (e.currentTarget as HTMLSelectElement).value,
                          liveSensorOptions.map((s) => s.id),
                        )}
                    >
                      {#each liveSensorOptions as s (s.id)}
                        <option value={s.id}>{s.label}</option>
                      {/each}
                    </select>
                  </label>
                {/if}

                {#if selectedNode.params.filter((p) => !["camera", "left_camera", "right_camera", "resource"].includes(p.key)).length > 0}
                  {#each selectedNode.params.filter((p) => !["camera", "left_camera", "right_camera", "resource"].includes(p.key)) as param (param.key)}
                    {@render paramEditor(selectedNode, param)}
                  {/each}
                {:else if !isSingleCamNode(selectedNode.catalogId) && !isStereoCamNode(selectedNode.catalogId) && !isDynamicLemnosNode(selectedNode.catalogId)}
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

<!-- On-Board AI Models Manager Modal (`/api/models` -> `/data/models`) -->
{#if showModelsModal}
  <div
    class="modal-backdrop"
    role="presentation"
    onclick={(e) => {
      if (e.target === e.currentTarget) showModelsModal = false;
    }}
    onkeydown={(e) => {
      if (e.key === "Escape") showModelsModal = false;
    }}
  >
    <div class="modal-card models-card" role="dialog" aria-modal="true" aria-label="On-board AI Models" data-models-modal>
      <div class="modal-hdr">
        <div>
          <h3>AI Models (<span class="mono">/data/models</span>)</h3>
          <p class="faint" style="margin:2px 0 0;font-size:12px">
            Upload INT8/FP32 <code>.tflite</code>, <code>.onnx</code>, <code>labels.txt</code>, or metadata <code>.json</code> files (up to 64 MiB) to {boardName} and fill into <code>eidos:ml.*</code> nodes.
          </p>
        </div>
        <button type="button" class="btn sm quiet" aria-label="Close models dialog" onclick={() => (showModelsModal = false)}>
          <Icon name="x" />
        </button>
      </div>

      <div class="models-bar">
        <label class="btn sm pri models-upload-btn">
          <Icon name="upload" />Upload Model / Labels
          <input
            type="file"
            accept=".tflite,.onnx,.txt,.labels,.json"
            style="display:none"
            disabled={modelsBusy}
            data-models-upload-input
            onchange={uploadBoardModel}
          />
        </label>
        <button type="button" class="btn sm quiet" disabled={modelsLoading || modelsBusy} onclick={() => void refreshBoardModels()}>
          <Icon name="retry" />Refresh
        </button>
        <span class="sp"></span>
        {#if modelsSimulated}
          <span class="chip neu mono">Simulated /data/models</span>
        {:else}
          <span class="chip ok mono">{boardModels.length} file{boardModels.length === 1 ? "" : "s"}</span>
        {/if}
      </div>

      {#if modelsError}
        <Notice tone="err" text={modelsError} style="margin:0 18px 10px" ondismiss={() => (modelsError = null)} />
      {/if}

      <div class="models-list" data-models-list>
        {#if modelsLoading}
          <div class="faint" style="padding:20px;text-align:center">Loading models from {boardName}…</div>
        {:else if boardModels.length === 0}
          <div class="faint" style="padding:24px;text-align:center">
            No AI models stored in <code>/data/models</code> yet. Click <b>Upload Model / Labels</b> above to deploy a <code>.tflite</code> model.
          </div>
        {:else}
          {#each boardModels as entry (entry.name)}
            <div class="model-row" data-model-row={entry.name}>
              <div class="model-meta">
                <div class="model-name mono">
                  <span class="chip {entry.kind === 'tflite' || entry.kind === 'onnx' ? 'acc' : 'neu'} mono" style="font-size:10px;padding:1px 5px">{entry.kind}</span>
                  <span class="ell">{entry.name}</span>
                </div>
                <div class="faint mono" style="font-size:11px">{entry.path} · {formatModelBytes(entry.size_bytes)}</div>
              </div>
              <div class="model-acts">
                {#if entry.kind === "tflite" || entry.kind === "onnx"}
                  <button
                    type="button"
                    class="btn sm pri"
                    data-model-run={entry.name}
                    title="Configure and activate live AI inference with this model"
                    onclick={() => void runModelOnCamera(entry)}
                  >
                    <Icon name="play" />Run on Camera
                  </button>
                {/if}
                <button
                  type="button"
                  class="btn sm"
                  data-model-use={entry.name}
                  title="Fill into selected ML node's model_path / labels_path (or copy path)"
                  onclick={() => applyModelToNode(entry)}
                >
                  Use Path
                </button>
                <button
                  type="button"
                  class="btn sm quiet"
                  disabled={modelsBusy}
                  data-model-delete={entry.name}
                  title="Delete model from /data/models"
                  onclick={() => void deleteBoardModel(entry.name)}
                >
                  <Icon name="trash" />
                </button>
              </div>
            </div>
          {/each}
        {/if}
      </div>

      <div class="modal-ftr">
        <span class="faint mono" style="font-size:11px">HTTP API: GET/PUT/DELETE /api/models/&lt;name&gt;</span>
        <span class="sp"></span>
        <button type="button" class="btn sm" onclick={() => (showModelsModal = false)}>Done</button>
      </div>
    </div>
  </div>
{/if}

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
                Starts with a single <code>Camera Input</code> node so you can build and wire a custom pipeline from scratch using the Nodes list.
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
                {#if runningPipeIds.includes(pipe.id)}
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
    height: 100%;
    min-height: 0;
    min-width: 0;
    display: grid;
    grid-template-columns: 236px minmax(0, 1fr);
    grid-template-rows: minmax(0, 1fr);
    gap: 6px;
    overflow: hidden;
  }
  .pipe-shell.no-drawer {
    grid-template-columns: minmax(0, 1fr);
  }

  /* ── Unified Left Drawer (Graphs | Nodes) ── */
  .left-drawer {
    display: flex;
    flex-direction: column;
    overflow: hidden;
    min-height: 0;
    min-width: 0;
  }
  .drawer-tabs {
    display: grid;
    grid-template-columns: 1fr 1fr;
    border-bottom: 1px solid var(--hairline);
    background: var(--inset);
    padding: 4px;
    gap: 4px;
    flex: none;
  }
  .d-tab {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 5px;
    height: 28px;
    padding: 0 6px;
    border-radius: var(--r);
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
    flex: none;
  }
  .pipe-list {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    overflow-x: hidden;
    overscroll-behavior: contain;
    padding: 6px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .pipe-wrap {
    flex: none;
    border-radius: var(--r);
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
    border-radius: var(--r);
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
    border-radius: var(--r);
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

  /* ── Scratch-Style Nodes ── */
  .palette-search {
    padding: 8px;
    border-bottom: 1px solid var(--hairline);
    background: var(--inset);
    flex: none;
  }
  .palette-scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    overflow-x: hidden;
    overscroll-behavior: contain;
    padding: 6px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .cat-sec {
    flex: none;
    border-radius: var(--r);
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
    flex: none;
    text-align: left;
    padding: 6px 8px;
    border-radius: var(--r);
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
    flex: none;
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
    min-height: 0;
    min-width: 0;
  }
  .pipe-ph {
    flex: none;
    height: auto;
    min-height: 38px;
    padding: 5px 10px;
    flex-wrap: wrap;
    gap: 6px;
  }
  .pipe-ph.is-simple {
    flex-wrap: nowrap;
    overflow-x: hidden;
  }
  .pipe-picker-wrap {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }
  .pipe-picker {
    height: 26px;
    max-width: 196px;
    font-weight: 600;
    font-size: 12px;
    padding: 0 24px 0 8px;
  }
  .stage-corner-acts {
    position: absolute;
    top: 8px;
    right: 8px;
    z-index: 4;
    display: flex;
    align-items: center;
    gap: 5px;
  }
  .stage-icon-btn {
    width: 26px;
    height: 26px;
    border-radius: 5px;
    border: 1px solid rgba(255, 255, 255, 0.16);
    background: rgba(10, 14, 22, 0.72);
    color: #e2e8f0;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    backdrop-filter: blur(6px);
    transition: background 110ms ease, border-color 110ms ease;
  }
  .stage-icon-btn:hover {
    background: rgba(20, 26, 38, 0.92);
    border-color: var(--accent);
    color: #fff;
  }
  .adv-disclosure {
    border: 1px solid var(--hairline);
    border-radius: var(--r);
    background: var(--inset);
    overflow: hidden;
  }
  .adv-summary {
    padding: 7px 10px;
    font-size: 11px;
    font-weight: 600;
    color: var(--fg-muted);
    cursor: pointer;
    user-select: none;
    list-style: none;
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  .adv-summary::-webkit-details-marker {
    display: none;
  }
  .adv-summary::after {
    content: "▸";
    font-size: 10px;
    opacity: 0.7;
    transition: transform 120ms ease;
  }
  .adv-disclosure[open] .adv-summary::after {
    transform: rotate(90deg);
  }
  .adv-body {
    padding: 8px 10px 10px;
    border-top: 1px solid var(--hairline);
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .adv-outs {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding-top: 4px;
    border-top: 1px solid var(--hairline);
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
    border-radius: var(--r);
    background: var(--bg);
    border: 1px solid var(--hairline);
  }

  /* ── Simple View & Annotated Stage ── */
  .simple-grid {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(0, 1fr) 6px 310px;
    grid-template-rows: minmax(0, 1fr);
    overflow: hidden;
  }
  .simple-grid.expanded {
    grid-template-columns: minmax(0, 1fr);
  }
  @media (max-width: 1020px) {
    .simple-grid {
      grid-template-columns: minmax(0, 1fr) !important;
      overflow-y: auto;
    }
    .split-bar-v {
      display: none;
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
  }
  .simple-cam-bar {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 5px;
    padding: 6px 10px;
    font-size: 11.5px;
    border-bottom: 1px solid var(--hairline);
    background: var(--inset);
  }
  .simple-video {
    position: relative;
    flex: 1;
    min-height: 200px;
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
  .simple-img.pixelated {
    image-rendering: pixelated;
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

  /* Pointer-Captured Drag Splitters */
  .split-bar-h {
    height: 7px;
    flex-shrink: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    cursor: ns-resize;
    background: var(--inset);
    border-top: 1px solid var(--hairline);
    border-bottom: 1px solid var(--hairline);
    touch-action: none;
    user-select: none;
    transition: background 0.12s;
  }
  .split-bar-h:hover,
  .split-bar-h.dragging {
    background: var(--accent-tint);
  }
  .split-grip-h {
    width: 44px;
    height: 3px;
    border-radius: 999px;
    background: var(--glass-border-strong);
  }
  .split-bar-h:hover .split-grip-h,
  .split-bar-h.dragging .split-grip-h {
    background: var(--accent);
  }
  .split-bar-v {
    width: 6px;
    display: flex;
    align-items: center;
    justify-content: center;
    cursor: ew-resize;
    background: var(--inset);
    border-left: 1px solid var(--hairline);
    border-right: 1px solid var(--hairline);
    touch-action: none;
    user-select: none;
    transition: background 0.12s;
  }
  .split-bar-v:hover,
  .split-bar-v.dragging {
    background: var(--accent-tint);
  }
  .split-grip-v {
    width: 3px;
    height: 44px;
    border-radius: 999px;
    background: var(--glass-border-strong);
  }
  .split-bar-v:hover .split-grip-v,
  .split-bar-v.dragging .split-grip-v {
    background: var(--accent);
  }

  .det-card {
    display: flex;
    flex-direction: column;
    min-height: 0;
    overflow: hidden;
    background: var(--glass);
    flex-shrink: 0;
  }
  .det-head {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 5px 12px;
    font-size: 11.5px;
    border-bottom: 1px solid var(--hairline);
    flex-shrink: 0;
  }
  .det-tbl {
    flex: 1;
    min-height: 0;
    padding: 4px 12px 8px;
    font-size: 11px;
    overflow: auto;
  }
  .det-row {
    display: grid;
    grid-template-columns: 64px 86px minmax(140px, 1.3fr) 62px minmax(88px, 0.9fr);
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
    overflow: hidden;
    background: var(--inset);
  }
  .tune-head {
    flex: none;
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
    overflow-x: hidden;
    overscroll-behavior: contain;
    padding: 10px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .tune-group {
    flex: none;
    padding: 8px 10px;
    border-radius: var(--r);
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
    background: var(--ok-bg);
    color: var(--ok-fg);
    border: 1px solid rgba(16, 185, 129, 0.38);
  }
  .src-styx {
    background: var(--info-bg);
    color: var(--info-fg);
    border: 1px solid rgba(56, 189, 248, 0.38);
  }
  .src-daedalus {
    background: rgba(168, 85, 247, 0.16);
    color: var(--series-5);
    border: 1px solid rgba(168, 85, 247, 0.38);
  }
  .src-lemnos {
    background: var(--warn-bg);
    color: var(--warn-fg);
    border: 1px solid rgba(245, 158, 11, 0.42);
  }

  /* ── Advanced Graph Canvas & Floating Preview Window ── */
  .graph-layout {
    flex: 1;
    min-height: 0;
    min-width: 0;
    display: grid;
    grid-template-rows: minmax(0, 1fr);
    overflow: hidden;
  }
  .graph-center-col {
    position: relative;
    display: flex;
    flex-direction: column;
    min-height: 0;
    min-width: 0;
    overflow: hidden;
  }
  .graph-canvas {
    position: relative;
    flex: 1;
    min-height: 160px;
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
  .wire-flow {
    pointer-events: none;
    stroke-dasharray: 5 15;
    opacity: 0.48;
    animation: wire-flow-anim 1.35s linear infinite;
  }
  @keyframes wire-flow-anim {
    from {
      stroke-dashoffset: 40;
    }
    to {
      stroke-dashoffset: 0;
    }
  }

  /* Edge Transfer Pills (smooth fade/scale transition) */
  .xfer-pill {
    position: absolute;
    transform: translate(-50%, -50%) scale(0.88);
    pointer-events: none;
    font-size: 9.5px;
    font-weight: 700;
    padding: 2px 7px;
    border-radius: 999px;
    white-space: nowrap;
    box-shadow: 0 2px 8px rgba(0, 0, 0, 0.55);
    z-index: 4;
    opacity: 0;
    transition: opacity 220ms ease, transform 220ms ease, background 220ms ease, border-color 220ms ease;
  }
  .xfer-pill.visible {
    opacity: 1;
    transform: translate(-50%, -50%) scale(1);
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

  /* Graph Nodes & Smooth Heatmap Transitions */
  .g-node {
    position: absolute;
    box-sizing: border-box;
    border-radius: var(--r);
    border: 1.5px solid #2b3340;
    background: linear-gradient(180deg, #171e2a 0%, #111620 100%);
    box-shadow: 0 8px 22px rgba(0, 0, 0, 0.45);
    cursor: grab;
    transition: background 220ms ease, border-color 220ms ease, box-shadow 220ms ease, opacity 220ms ease;
  }
  .g-node:active {
    cursor: grabbing;
  }
  .g-node.selected {
    border-color: var(--accent);
    box-shadow: 0 0 0 2px rgba(229, 72, 77, 0.42), 0 10px 26px rgba(0, 0, 0, 0.55);
  }
  .g-node.wire-dim {
    opacity: 0.3;
  }
  .g-node-head {
    height: 34px;
    padding: 0 9px;
    border-bottom: 1px solid #232b36;
    background: linear-gradient(180deg, rgba(255, 255, 255, 0.06) 0%, rgba(255, 255, 255, 0.015) 100%);
    border-radius: 7.5px 7.5px 0 0;
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 11.5px;
    color: #f1f5f9;
    transition: background 220ms ease, border-color 220ms ease;
  }
  .ms-pill {
    font-size: 9.5px;
    color: #94a3b8;
    margin-left: auto;
    flex-shrink: 0;
  }
  .node-heat-strip {
    max-height: 0;
    opacity: 0;
    overflow: hidden;
    box-sizing: border-box;
    padding: 0 9px;
    border-bottom: 1px solid transparent;
    background: rgba(9, 12, 17, 0.65);
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: 4px;
    font-size: 9px;
    color: #cbd5e1;
    transition: max-height 220ms ease, opacity 220ms ease, padding 220ms ease, border-color 220ms ease, background 220ms ease;
  }
  .node-heat-strip.open {
    max-height: 46px;
    height: 46px;
    opacity: 1;
    padding: 5px 9px;
    border-bottom-color: #232b36;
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
    transition: width 220ms ease, background 220ms ease;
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
  .g-node-bind {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 4px 8px 6px;
    border-top: 1px solid var(--border);
    font-size: 10px;
  }
  .g-node-bind.stereo {
    flex-direction: column;
    align-items: stretch;
    gap: 3px;
  }
  .bind-pair {
    display: flex;
    align-items: center;
    gap: 5px;
    font-size: 10px;
  }
  .node-bind-sel {
    flex: 1;
    min-width: 0;
    height: 22px;
    font-size: 10px;
    padding: 0 4px;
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
    border-radius: var(--r);
    background: rgba(11, 14, 19, 0.88);
    border: 1px solid var(--glass-border-strong);
    font-size: 10px;
    color: #e2e8f0;
    pointer-events: none;
    opacity: 0;
    transform: translateY(-4px);
    transition: opacity 220ms ease, transform 220ms ease;
    z-index: 6;
  }
  .canvas-legend.visible {
    opacity: 1;
    transform: translateY(0);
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

  /* ── Floating, Draggable & Resizable Live Pipeline Preview Window ── */
  .float-preview {
    position: absolute;
    z-index: 20;
    display: flex;
    flex-direction: column;
    border-radius: var(--r);
    border: 1px solid var(--glass-border-strong);
    background: rgba(12, 16, 23, 0.94);
    backdrop-filter: blur(10px);
    box-shadow: 0 14px 38px rgba(0, 0, 0, 0.62), 0 0 0 1px rgba(255, 255, 255, 0.04);
    overflow: hidden;
    user-select: none;
  }
  .float-preview.expanded {
    inset: 10px;
    width: auto !important;
    height: auto !important;
    z-index: 24;
  }
  .float-preview.dragging {
    box-shadow: 0 18px 46px rgba(0, 0, 0, 0.72), 0 0 0 1.5px var(--accent);
  }
  .float-pill {
    flex-direction: row;
    align-items: center;
    gap: 7px;
    padding: 5px 8px 5px 10px;
    border-radius: 999px;
    cursor: move;
    touch-action: none;
    max-width: calc(100% - 20px);
  }
  .float-prev-hdr {
    display: flex;
    align-items: center;
    gap: 5px;
    padding: 5px 8px;
    font-size: 11px;
    color: var(--fg);
    background: var(--inset);
    border-bottom: 1px solid var(--hairline);
    flex-shrink: 0;
    min-width: 0;
  }
  .float-prev-hdr > button {
    flex-shrink: 0;
    white-space: nowrap;
  }
  .float-ov-btn {
    padding: 0 7px;
  }
  .io-out-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    font-size: 11px;
    padding: 4px 6px;
    border-radius: var(--r-sm);
    background: var(--inset);
    border: 1px solid var(--hairline);
  }
  .float-prev-hdr.draggable {
    cursor: move;
    touch-action: none;
  }
  .float-prev-body {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    overflow: hidden;
  }
  .float-prev-body.with-dets {
    grid-template-columns: minmax(0, 1fr) 216px;
  }
  @media (max-width: 960px) {
    .float-prev-body.with-dets {
      grid-template-columns: minmax(0, 1fr);
    }
    .float-prev-dets {
      display: none;
    }
  }
  .float-prev-video {
    position: relative;
    min-width: 0;
    min-height: 0;
    background: #06080c;
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
  }
  .float-prev-dets {
    border-left: 1px solid var(--hairline);
    background: var(--inset);
    padding: 7px 9px;
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-height: 0;
    overflow-y: auto;
    font-size: 10.5px;
    color: var(--fg);
  }
  .float-resize-handle {
    position: absolute;
    right: 0;
    bottom: 0;
    width: 18px;
    height: 18px;
    cursor: nwse-resize;
    touch-action: none;
    z-index: 4;
    background: linear-gradient(
      135deg,
      transparent 45%,
      rgba(148, 163, 184, 0.55) 45%,
      rgba(148, 163, 184, 0.55) 55%,
      transparent 55%,
      transparent 72%,
      rgba(148, 163, 184, 0.55) 72%,
      rgba(148, 163, 184, 0.55) 82%,
      transparent 82%
    );
    border-bottom-right-radius: 8px;
  }
  .float-resize-handle:hover {
    background: linear-gradient(
      135deg,
      transparent 45%,
      var(--accent) 45%,
      var(--accent) 55%,
      transparent 55%,
      transparent 72%,
      var(--accent) 72%,
      var(--accent) 82%,
      transparent 82%
    );
  }
  .dock-det-hdr {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 10px;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.03em;
    color: var(--fg-muted);
    padding-bottom: 4px;
    border-bottom: 1px solid var(--hairline);
  }
  .dock-det-list {
    display: flex;
    flex-direction: column;
    gap: 5px;
  }
  .dock-det-item {
    padding: 5px 7px;
    border-radius: var(--r);
    border: 1px solid var(--hairline);
    background: var(--glass);
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .dock-det-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    font-size: 11px;
  }

  /* ── Real Interactive Minimap with Live Viewport Rectangle ── */
  .minimap {
    position: absolute;
    right: 12px;
    bottom: 12px;
    padding: 6px;
    border-radius: var(--r);
    border: 1px solid var(--glass-border-strong);
    background: rgba(11, 14, 19, 0.9);
    backdrop-filter: blur(6px);
    box-shadow: 0 6px 20px rgba(0, 0, 0, 0.55);
    pointer-events: auto;
    cursor: crosshair;
    touch-action: none;
    z-index: 12;
    transition: border-color 140ms ease;
  }
  .minimap:hover,
  .minimap.dragging {
    border-color: var(--accent);
  }
  .minimap.dragging {
    cursor: grabbing;
  }
  .minimap svg {
    display: block;
  }
  .mini-vp {
    fill: rgba(56, 189, 248, 0.14);
    stroke: #38bdf8;
    stroke-width: 16;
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
    overflow: hidden;
  }
  .insp-head {
    flex: none;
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
    overflow-x: hidden;
    overscroll-behavior: contain;
    padding: 10px 12px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .insp-timing-card {
    flex: none;
    padding: 8px 10px;
    border-radius: var(--r);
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
    flex: none;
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
    border-radius: var(--r);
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
    gap: 8px;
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
    border-radius: var(--r);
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
    gap: 8px;
  }
  .tpl-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 6px;
  }
  @media (max-width: 600px) {
    .tpl-grid {
      grid-template-columns: 1fr;
    }
  }
  .tpl-card {
    text-align: left;
    padding: 11px 12px;
    border-radius: var(--r);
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
    gap: 8px;
    padding: 14px;
    border-radius: var(--r);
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
    gap: 6px;
    padding: 9px 11px;
    border-radius: var(--r);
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
    gap: 8px;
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
    gap: 8px;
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
  .models-card {
    max-width: 620px;
  }
  .models-bar {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 10px 18px;
    border-bottom: 1px solid var(--hairline);
    flex-wrap: wrap;
  }
  .models-upload-btn {
    cursor: pointer;
  }
  .models-list {
    max-height: 320px;
    overflow-y: auto;
    padding: 10px 18px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .model-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 8px 10px;
    border-radius: var(--r);
    border: 1px solid var(--hairline);
    background: var(--inset);
  }
  .model-meta {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .model-name {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    font-weight: 600;
    min-width: 0;
  }
  .model-acts {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-shrink: 0;
  }
</style>
