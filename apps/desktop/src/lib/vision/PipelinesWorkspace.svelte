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
  import { CamSets, controlSpan, flagAsOption, type Confirmed } from "./camControlSets.svelte";
  import StudioControl from "../ui/StudioControl.svelte";
  import HelpTip from "../ui/HelpTip.svelte";
  import type { ResultTab } from "./ActivePipelinesBar.svelte";
  import MlOverlay, { hasLiveMlContent, type MlPayload } from "./MlOverlay.svelte";
  import FeatureOverlay from "./FeatureOverlay.svelte";
  import TagOverlay from "./TagOverlay.svelte";
  import { parseDetectionsResponse, tryParseJson, type LiveDetection } from "./tagOverlay";
  import { FeatureTracks, featuresOf, type FeatureTrack } from "./featureTracks";
  import { call } from "../api/client";
  import { IS_WEB_MODE } from "../api/mode";
  import { inventory, topic } from "../stores/app.svelte";
  import { followBoardTopic } from "../api/live";
  import { camerasMatch } from "./cameraMatch";
  import { tagCamera } from "./cameraResults";
  import type { BoardAction, BoardCamera, BoardDevice, BoardView } from "../board/types";
  import { cameraTitle } from "../board/types";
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
    type CatalogNode,
    type CatalogParam,
    type CatalogPort,
    type NodeSource,
    type PaletteCategory,
    type SocketType,
  } from "./eidosCatalog";
  import { PATCH_APPLIES, besideNeighbours, boardGroup, codeSpans, documentValues, editedDocument, fitSetting, paramsFromEntry, refusalText, patchArg, readableKind, runGraph, runIsDocument, runSettings, settingInputs } from "./boardPipeline";
  import { camShown, camText } from "./camUnits";
  import { npuStatus } from "../board/npuStatus";

  let {
    boardId,
    boardName = "Board",
    online = true,
    hardware = [],
    cameras = [],
    actions = [],
    appUrl = null,
    initialMode = "simple",
    onNavigate,
  }: {
    boardId: string;
    boardName?: string;
    online?: boolean;
    hardware?: BoardDevice[];
    cameras?: BoardCamera[];
    actions?: BoardAction[];
    appUrl?: string | null;
    initialMode?: "simple" | "graph" | "cameras";
    onNavigate?: (ws: ResultTab) => void;
  } = $props();

  type GraphNode = {
    uid: string;
    catalogId: string;
    /** Its name in the board's run (`run.nodes`), which its heatmap step carries; absent for a node the page added. */
    label?: string;
    name: string;
    source: NodeSource;
    category: string;
    x: number;
    y: number;
    inputs: CatalogPort[];
    outputs: CatalogPort[];
    params: CatalogParam[];
  };

  type GraphEdge = {
    id: string;
    fromNode: string;
    fromPort: number;
    toNode: string;
    toPort: number;
    type: SocketType;
    /** What the board's planner put on this wire, as it reports them (`RunEdge.inserted`). */
    inserted?: string[];
  };

  type PipelineDef = {
    id: string;
    name: string;
    icon: IconName;
    color: string;
    cameraIds: string[];
    nodes: GraphNode[];
    edges: GraphEdge[];
    /** Set when its nodes are the board's report of its run (`runGraph`): which plan they were drawn from. */
    runKey?: string;
  };

  type NodeTiming = {
    avg: number;
    /** Null when the board does not give it. */
    p50: number | null;
    p90: number | null;
    p99: number | null;
    max: number | null;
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
  let modelsLoadedFor = "";
  let customPathInputs = $state<Record<string, boolean>>({});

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

  function pathBasename(p: string): string {
    const trimmed = p.trim();
    if (!trimmed) return "";
    const parts = trimmed.split("/");
    return parts[parts.length - 1] || trimmed;
  }

  function inferModelKind(name: string): string | null {
    const lo = name.toLowerCase();
    if (lo.endsWith(".rknn")) return "rknn";
    if (lo.endsWith(".tflite")) return "tflite";
    if (lo.endsWith(".onnx")) return "onnx";
    if (lo.endsWith(".txt") || lo.endsWith(".labels") || lo.endsWith(".names")) return "labels";
    if (lo.endsWith(".json")) return "metadata";
    return null;
  }

  function pathDropdownOptions(paramKey: string, currentPath: string): { path: string; label: string }[] {
    const isLabels = paramKey === "labels_path";
    const out: { path: string; label: string }[] = [];
    const seen = new Set<string>();
    const add = (p: string) => {
      const clean = p.trim();
      if (!clean || seen.has(clean)) return;
      seen.add(clean);
      out.push({ path: clean, label: pathBasename(clean) });
    };
    if (currentPath.trim()) add(currentPath);
    for (const m of boardModels) {
      const lo = m.name.toLowerCase();
      const looksLabels =
        m.kind === "labels" || lo.endsWith(".txt") || lo.endsWith(".labels") || lo.endsWith(".names");
      const looksModel =
        m.kind === "rknn" ||
        m.kind === "tflite" ||
        m.kind === "onnx" ||
        lo.endsWith(".rknn") ||
        lo.endsWith(".tflite") ||
        lo.endsWith(".onnx");
      if (isLabels ? looksLabels : looksModel) add(m.path);
    }
    return out;
  }

  async function discoverBoardModelsViaFiles(bid: string): Promise<BoardModelEntry[]> {
    const out: BoardModelEntry[] = [];
    const seen = new Set<string>();
    const add = (name: string, path: string, sizeBytes: number) => {
      const kind = inferModelKind(name);
      if (!kind || seen.has(path)) return;
      seen.add(path);
      out.push({ name, path, size_bytes: sizeBytes, kind });
    };
    try {
      const rootsRes = await call<{ offered?: boolean; roots?: { name: string; path?: string }[] }>(
        "board.files.roots",
        { id: bid },
      );
      const roots = Array.isArray(rootsRes?.roots) ? rootsRes.roots : [];
      const attempts: { root: string; path: string; prefix: string }[] = [];
      for (const r of roots) {
        const rn = r.name.toLowerCase();
        if (rn === "models" || rn.includes("model")) {
          attempts.push({ root: r.name, path: "", prefix: r.path?.replace(/\/+$/, "") || "/data/models" });
        } else if (rn === "data") {
          attempts.push({
            root: r.name,
            path: "models",
            prefix: `${(r.path ?? "/data").replace(/\/+$/, "")}/models`,
          });
        }
      }
      if (attempts.length === 0) {
        attempts.push({ root: "models", path: "", prefix: "/data/models" });
      }
      for (const att of attempts) {
        try {
          const listRes = await call<{ entries?: { name: string; kind?: string; size?: number }[] }>(
            "board.files.list",
            { id: bid, root: att.root, path: att.path },
          );
          for (const e of listRes?.entries ?? []) {
            if (e.kind === "dir" || !e.name) continue;
            add(e.name, `${att.prefix}/${e.name}`, Number(e.size ?? 0));
          }
        } catch {
          // Optional root/path
        }
      }
    } catch {
      // board.files.roots not offered on this board
    }
    return out;
  }

  async function refreshBoardModels(quiet = false) {
    if (!quiet) modelsError = null;
    const bid = boardId;
    if (!bid) return;
    const isSim = bid.startsWith("simulated:");
    const base = modelsEndpointBase;
    if (isSim) {
      modelsSimulated = true;
      if (boardModels.length === 0) boardModels = defaultDemoModels();
      return;
    }
    modelsSimulated = false;
    modelsLoading = true;
    try {
      const merged = new Map<string, BoardModelEntry>();
      let httpErr: string | null = null;
      const [httpRes, filesRes] = await Promise.allSettled([
        base !== null
          ? fetch(`${base}/api/models`, { method: "GET" }).then(async (resp) => {
              if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
              const json = (await resp.json()) as { models?: BoardModelEntry[] };
              return Array.isArray(json.models) ? json.models : [];
            })
          : Promise.resolve<BoardModelEntry[]>([]),
        online ? discoverBoardModelsViaFiles(bid) : Promise.resolve<BoardModelEntry[]>([]),
      ]);
      if (bid !== boardId) return;
      if (httpRes.status === "fulfilled") {
        for (const m of httpRes.value) merged.set(m.path, m);
      } else if (base !== null) {
        httpErr = httpRes.reason instanceof Error ? httpRes.reason.message : String(httpRes.reason);
      }
      if (filesRes.status === "fulfilled") {
        for (const m of filesRes.value) {
          if (!merged.has(m.path)) merged.set(m.path, m);
        }
      }
      if (merged.size > 0) {
        boardModels = Array.from(merged.values()).sort((a, b) => a.name.localeCompare(b.name));
      } else {
        boardModels = [];
        if (!quiet && httpErr && base !== null) {
          modelsError = `Could not reach ${base}/api/models (${httpErr}).`;
        }
      }
    } finally {
      modelsLoading = false;
    }
  }

  $effect(() => {
    const bid = boardId;
    const isOnline = online;
    if (!bid) return;
    const key = `${bid}|${isOnline ? "1" : "0"}`;
    if (modelsLoadedFor === key) return;
    modelsLoadedFor = key;
    void refreshBoardModels(true);
  });

  function openModelsModal() {
    showModelsModal = true;
    void refreshBoardModels(false);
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
    const kind = inferModelKind(cleanName);
    if (!kind) {
      modelsError = "Unsupported file type (allowed: .rknn, .tflite, .onnx, .txt, .labels, .json).";
      return;
    }

    if (boardId.startsWith("simulated:")) {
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
    if (modelsEndpointBase === null) {
      modelsError = "Upload failed: this board has no model endpoint (no app URL).";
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
    if (boardId.startsWith("simulated:")) {
      boardModels = boardModels.filter((m) => m.name !== name);
      notice = { tone: "info", text: `Deleted ${name} from /data/models.` };
      return;
    }
    if (modelsEndpointBase === null) {
      modelsError = "Delete failed: this board has no model endpoint (no app URL).";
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

  async function applyModelPathChange(node: GraphNode, param: CatalogParam, nextVal: string) {
    param.text = nextVal;
    dirtyTextParams.add(`${activePipe.id}|${node.uid}|${param.key}`);
    // The patch restarts the run on the new file (helios-api applies model_path and labels_path to an ML preset).
    schedulePipelinePatch(node, param, nextVal, true);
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
        void applyModelPathChange(targetNode, param, entry.path);
      }
      selectedNodeUid = targetNode.uid;
      notice = { tone: "ok", text: `Set ${targetNode.name}.${paramKey} = ${entry.name}` };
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
        setPending(presetId, "starting");
        await call("board.pipeline.activate", {
          id: boardId,
          name: presetId,
          model_path: entry.path,
          labels_path: labelsPath,
          additive: true,
        });
        hasLiveDaedalus = true;
        pipeFault(presetId, null);
        // What it runs now is what the board says.
        await loadBoardPipelines(true);
        window.dispatchEvent(new CustomEvent("atlas:pipelines-changed", { detail: { boardId } }));
        return;
      } catch (err) {
        if (!isRpcMissingError(err)) {
          pipeFault(presetId, `Could not activate: ${err instanceof Error ? err.message : String(err)}`);
          return;
        }
      } finally {
        setPending(presetId, null);
      }
    }
    // Not started: set up only, until the board can run it.
    notice = { tone: "info", text: `Configured "${presetId}" with ${entry.path}; not started (the board did not take it).` };
  }

  let liveMlPayload = $state<MlPayload | null>(null);
  let apriltagSourceCamera = $state<string | null>(null);
  let depthSourceCamera = $state<string | null>(null);

  /** A reading the board did not give shows as a dash. */
  function fmtNum(v: number | null | undefined, digits: number, suffix = ""): string {
    return v === null || v === undefined ? "—" : `${v.toFixed(digits)}${suffix}`;
  }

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
      desc: "A feature map with stereo depth from a side-by-side pair (`stereo-mapping-3d-live`); depth is accurate near the centre on a wide lens; the picture is not rectified yet.",
      icon: "cube",
      color: "#06b6d4",
      nodesCount: 5,
      badge: "Stereo · 3D Map",
    },
    {
      id: "stereo-depth-live",
      name: "Stereo Depth Cloud",
      desc: "Depth from a side-by-side stereo pair (`stereo-depth-live`): accurate near the centre on a wide lens; the picture is not rectified yet.",
      icon: "layers",
      color: "#0284c7",
      nodesCount: 3,
      badge: "Stereo Depth",
    },
    {
      id: "mono-depth-live",
      name: "Mono Depth Cloud",
      desc: "A feature map and its dense depth from one camera (`mono-depth-live`); depth is accurate near the centre on a wide lens; the picture is not rectified yet.",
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

  /** A setting whose only values are true and false (a `bool` port, or a run setting such as `tracked`). */
  function yesNo(p: CatalogParam): boolean {
    return p.options?.length === 2 && p.options.includes("true") && p.options.includes("false");
  }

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
      ...(p.readonly ? { readonly: true } : {}),
      ...(p.unranged ? { unranged: true } : {}),
      ...(p.odd ? { odd: true } : {}),
      // The board's type and default: what Apply needs to send a change as a typed constant (`constOf`).
      ...(p.boardType !== undefined ? { boardType: p.boardType, boardDefault: p.boardDefault } : {}),
    };
  }

  function makeNode(uid: string, catalogId: string, x: number, y: number): GraphNode {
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
    };
  }


  function buildTemplateGraph(prefix: string, kind: TemplateKey): { nodes: GraphNode[]; edges: GraphEdge[]; cameraIds: string[] } {
    if (kind === "apriltag") {
      return {
        cameraIds: ["cam0"],
        nodes: [
          makeNode(`${prefix}1`, "styx.camera_source", 24, 116),
          makeNode(`${prefix}2`, "detectors.apriltag_tracked", 274, 72),
          makeNode(`${prefix}3`, "aruco.multi_tag_pose", 528, 72),
          makeNode(`${prefix}4`, "daedalus.frame_annotate", 528, 252),
          makeNode(`${prefix}5`, "daedalus.orion_publish", 782, 72),
          makeNode(`${prefix}6`, "styx.preview_sink", 782, 252),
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
          makeNode(`${prefix}1`, "styx.camera_source", 28, 120),
          makeNode(`${prefix}2`, "color.hsv_range", 280, 120),
          makeNode(`${prefix}3`, "filter.morph_open_close", 532, 120),
          makeNode(`${prefix}4`, "contour.find_contours", 784, 120),
          makeNode(`${prefix}5`, "daedalus.orion_publish", 1036, 120),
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
          makeNode(`${prefix}1`, "styx.stereo_source", 28, 134),
          makeNode(`${prefix}2`, "aruco.pose", 300, 60),
          makeNode(`${prefix}3`, "aruco.pose", 300, 232),
          makeNode(`${prefix}4`, "daedalus.pose_fuse", 576, 142),
          makeNode(`${prefix}5`, "daedalus.nt4_sink", 848, 142),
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
          makeNode(`${prefix}1`, "styx.stereo_source", 24, 72),
          makeNode(`${prefix}2`, "lemnos.orientation", 24, 232),
          makeNode(`${prefix}3`, "eidos:depth.stereo_sgbm", 300, 120),
          makeNode(`${prefix}4`, "eidos:export.depth_json", 576, 68),
          makeNode(`${prefix}5`, "eidos:export.map_json", 576, 214),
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
          makeNode(`${prefix}1`, "styx.stereo_source", 24, 120),
          makeNode(`${prefix}2`, "eidos:depth.stereo_sgbm", 300, 120),
          makeNode(`${prefix}3`, "eidos:export.depth_json", 576, 120),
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
          makeNode(`${prefix}1`, "styx.camera_source", 24, 120),
          makeNode(`${prefix}2`, "eidos:ml.yolo_detect", 300, 120),
          makeNode(`${prefix}3`, "eidos:export.detections_2d_json", 580, 120),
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
          makeNode(`${prefix}1`, "styx.camera_source", 24, 120),
          makeNode(`${prefix}2`, "eidos:ml.classify", 300, 120),
          makeNode(`${prefix}3`, "eidos:export.detections_2d_json", 580, 120),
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
          makeNode(`${prefix}1`, "styx.camera_source", 24, 72),
          makeNode(`${prefix}2`, "lemnos.orientation", 24, 224),
          makeNode(`${prefix}3`, "eidos:depth.mono_keyframe", 292, 118),
          makeNode(`${prefix}4`, "eidos:export.depth_json", 564, 64),
          makeNode(`${prefix}5`, "eidos:export.map_json", 564, 212),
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
        makeNode(`${prefix}1`, "styx.camera_source", 24, 120),
        makeNode(`${prefix}2`, "filter.gaussian_blur", 272, 120),
        makeNode(`${prefix}3`, "filter.canny_edges", 520, 120),
        makeNode(`${prefix}4`, "contour.find_contours", 768, 120),
        makeNode(`${prefix}5`, "contour.sort_target", 1016, 72),
        makeNode(`${prefix}6`, "styx.preview_sink", 1016, 232),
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

  // ── Layout, Floating Preview Window & Resizable Splitter State ──────────────
  // Default to the calm unified Simple view; users can toggle to the underlying Graph editor anytime.
  let viewMode = $state<"graph" | "simple">(untrack(() => (initialMode === "graph" ? "graph" : "simple")));
  let openSecOutput = $state(untrack(() => initialMode !== "cameras"));
  let openSecPipeline = $state(untrack(() => initialMode !== "cameras"));
  let openSecCamera = $state(true);

  let lastInitialMode = untrack(() => initialMode);
  $effect(() => {
    const mode = initialMode;
    if (mode === lastInitialMode) return;
    lastInitialMode = mode;
    if (mode === "graph") {
      viewMode = "graph";
      previewExpanded = false;
    } else if (mode === "cameras") {
      viewMode = "simple";
      previewExpanded = false;
      openSecCamera = true;
    } else {
      viewMode = "simple";
    }
  });


  let showLeftPanel = $state(typeof window !== "undefined" ? window.innerWidth >= 1120 : true);
  let leftTab = $state<"graphs" | "palette">("graphs");
  let showInspector = $state(typeof window !== "undefined" ? window.innerWidth >= 1040 : true);
  let showHeatmap = $state(false);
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
  let simpleTuneWidth = $state(296);
  let simpleDetHeight = $state(136);
  const PRIMARY_PARAM_KEYS = new Set([
    "family",
    "pyramid_level",
    "tracked",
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
  // Empty until the board lists its pipelines (or the person makes one here).
  let pipelines = $state<PipelineDef[]>([]);
  let activePipeId = $state("");
  // What the board says it runs (`board.pipeline.list`), nothing before it has said.
  let runningPipeIds = $state<string[]>([]);
  let runningCameraByPipe = $state<Record<string, string>>({});
  /** Each run's latest daedalusd fault by its graph, from the result's `runs[].fault` (HeliOS f3849c86): the node at
   *  fault, its own words, and how many in a row; gone on the run's next result. */
  type RunFault = { node: string; reason: string; consecutive: number };
  let runFaultByPipe = $state<Record<string, RunFault>>({});
  let selectedNodeUid = $state<string>("n2");
  let editingPipeId = $state<string | null>(null);

  let hasLiveDaedalus = $state(false);
  let loadingPipes = $state(false);
  let loadedPipesFor = "";
  let catalogLoadedFor = "";
  let remoteCatalogNodes = $state<CatalogNode[]>([]);
  /** Each listed pipeline's preset (`pipeline.preset`), null for a graph of the user's own. */
  let presetOf = $state<Record<string, string | null>>({});
  /** Each stored pipeline's node count as the board gives it (`pipelines[].nodes`: the document it keeps for a graph
   *  of the user's own, host bridge included; null for a preset, whose document is made when it runs). */
  let boardNodeCount = $state<Record<string, number | null>>({});
  /** A pipeline's node count as its canvas draws it: the plan the page holds, else the board's count less the host
   *  bridge (node 0 of a graph document, which the canvas never draws); null when not known. The board's count
   *  for an edited graph is one more than its canvas otherwise. */
  function nodeCount(pipe: PipelineDef): number | null {
    if (pipe.nodes.length > 0) return pipe.nodes.length;
    const given = boardNodeCount[pipe.id];
    return typeof given === "number" ? Math.max(0, given - 1) : null;
  }
  /** Each running pipeline's settings as the board last reported them (`runSettings`). */
  const runSettingsOf: Record<string, Record<string, unknown>> = {};
  /** Each pipeline's plan as the board last reported its run (`adoptRunGraph`): what Reset goes back to, and the
   *  wires data is drawn flowing on. */
  let boardPlans = $state.raw<Record<string, { nodes: GraphNode[]; edges: GraphEdge[] }>>({});

  /** A wire by what it joins (node and port names), so the same wire drawn again is the same wire. */
  function wireKey(nodes: GraphNode[], e: GraphEdge): string {
    const from = nodes.find((n) => n.uid === e.fromNode);
    const to = nodes.find((n) => n.uid === e.toNode);
    return `${e.fromNode}.${from?.outputs[e.fromPort]?.name ?? e.fromPort}>${e.toNode}.${to?.inputs[e.toPort]?.name ?? e.toPort}`;
  }
  /** Whether `pipe`'s nodes or wires are not the board's plan `plan`. Where nodes stand is not the plan. */
  function planDiffers(pipe: { nodes: GraphNode[]; edges: GraphEdge[] }, plan: { nodes: GraphNode[]; edges: GraphEdge[] }): boolean {
    const nodesOf = (p: typeof plan) => p.nodes.map((n) => `${n.uid}=${n.catalogId}`).sort().join(",");
    const wiresOf = (p: typeof plan) => p.edges.map((e) => wireKey(p.nodes, e)).sort().join(",");
    return nodesOf(pipe) !== nodesOf(plan) || wiresOf(pipe) !== wiresOf(plan);
  }
  /** The documents Apply sent, by the name they run under: a run is checked against its own (`runIsDocument`). */
  const sentDocuments: Record<string, Record<string, any>> = {};
  /** Whether a pipeline's run, as the board reports it, is not the document Apply sent. */
  let runDiffers = $state<Record<string, boolean>>({});
  let applying = $state(false);
  /** What Apply carries over to the pipeline it ran, by the uids its run's plan gives the nodes (`run<index>`, the
   *  index in the document sent): where the user put each node, the node selected, and each node's settings as the
   *  board stored them (read back from `board.pipeline.graph`). The run's plan draws only kinds and wires. */
  const appliedLayout: Record<string, { at: Map<string, { x: number; y: number }>; selected: string; values: Map<string, Record<string, unknown>> }> = {};

  /** Apply: the edited plan to the board, the way a stored pipeline is sent and run (`board.pipeline.deploy`). The
   *  board's own document for the pipeline (`board.pipeline.graph`) is edited as the page shows the plan
   *  (`editedDocument`), stored under "<name> (edited)" (a graph of the user's own keeps its name) and run in place of
   *  the running one: a full restart. A refusal is the board's own words, whole; nothing is stored then and the run
   *  goes on. Done, the page shows the new pipeline as the board reports its run. */
  async function applyPlan() {
    const bid = boardId;
    const pipe = activePipe;
    const name = pipe.id;
    if (!bid || applying) return;
    applying = true;
    try {
      const editedPlan = clonePlan(pipe);
      const held = tryParseJson(await call<unknown>("board.pipeline.graph", { id: bid, name }));
      const built = editedDocument(held?.document, pipe);
      if ("refused" in built) {
        notice = { tone: "err", text: built.refused };
        return;
      }
      const target = presetOf[name] === null ? name : `${name} (edited)`;
      const answer = tryParseJson(
        await call<unknown>("board.pipeline.deploy", {
          id: bid,
          name: target,
          graph_json: JSON.stringify(built.document),
          activate: true,
        }),
      );
      if (answer?.ok === false) {
        notice = { tone: "err", text: refusalText(answer.diagnostics) };
        return;
      }
      if (bid !== boardId) return;
      sentDocuments[target] = built.document;
      const at = new Map<string, { x: number; y: number }>();
      for (const n of pipe.nodes) {
        const index = built.indexOf.get(n.uid);
        if (index !== undefined) at.set(`run${index}`, { x: n.x, y: n.y });
      }
      const selectedIndex = built.indexOf.get(selectedNodeUid);
      // The settings shown after are the board's: the document it stored, read back.
      const stored = tryParseJson(await call<unknown>("board.pipeline.graph", { id: bid, name: target }));
      appliedLayout[target] = {
        at,
        selected: selectedIndex === undefined ? "" : `run${selectedIndex}`,
        values: documentValues(stored?.document),
      };
      if (bid !== boardId) return;
      // The preset's own plan is the board's again; the edit now runs as its own pipeline.
      const plan = boardPlans[name];
      if (plan && target !== name) {
        const back = clonePlan(plan);
        pipelines = pipelines.map((p) => (p.id === name ? { ...p, nodes: back.nodes, edges: back.edges } : p));
      }
      if (target === name) boardPlans = Object.fromEntries(Object.entries(boardPlans).filter(([k]) => k !== name));
      await loadBoardPipelines(true);
      // Until the board reports the run's plan, the applied pipeline is drawn as the plan sent (its nodes by the
      // uids the run will give them): the canvas never goes empty or moves in between.
      const ran = pipelines.find((p) => p.id === target);
      if (ran && ran.nodes.length === 0) {
        const uidOf = (uid: string) => {
          const index = built.indexOf.get(uid);
          return index === undefined ? uid : `run${index}`;
        };
        const carried = appliedLayout[target]!;
        ran.nodes = editedPlan.nodes.map((n) => {
          const values = carried.values.get(uidOf(n.uid)) ?? {};
          return {
            ...n,
            uid: uidOf(n.uid),
            params: n.params.map((p) => (p.key in values ? { ...p, value: values[p.key] as typeof p.value } : p)),
          };
        });
        ran.edges = editedPlan.edges.map((e) => ({ ...e, id: `${uidOf(e.fromNode)}:${e.fromPort}>${uidOf(e.toNode)}:${e.toPort}`, fromNode: uidOf(e.fromNode), toNode: uidOf(e.toNode) }));
        // Drawn by Atlas, not yet the board's: the run's plan replaces it (`adoptRunGraph`).
        ran.runKey = "";
        pipelines = [...pipelines];
      }
      if (pipelines.some((p) => p.id === target)) {
        activePipeId = target;
        if (appliedLayout[target]!.selected) selectedNodeUid = appliedLayout[target]!.selected;
      }
      notice = { tone: "ok", text: `Applied as "${target}": the board restarted it.` };
    } catch (err) {
      notice = { tone: "err", text: err instanceof Error ? err.message : String(err) };
    } finally {
      applying = false;
    }
  }

  const clonePlan = (p: { nodes: GraphNode[]; edges: GraphEdge[] }) => ({
    nodes: p.nodes.map((n) => ({
      ...n,
      inputs: n.inputs.map((x) => ({ ...x })),
      outputs: n.outputs.map((x) => ({ ...x })),
      params: n.params.map(cloneParam),
    })),
    edges: p.edges.map((e) => ({ ...e })),
  });

  /** Draws a pipeline the board lists by name only from its run's plan (`board.pipeline.heatmap`'s `run`), once per
   *  plan and catalog: its node kinds' settings, the run's values, and only the run settings its preset's patch
   *  applies offered (`PATCH_APPLIES`); the rest is shown. A pipeline with a graph of its own is left as it is. */
  function adoptRunGraph(pipeId: string, run: unknown) {
    const pipe = pipelines.find((p) => p.id === pipeId);
    if (!pipe || (pipe.nodes.length > 0 && pipe.runKey === undefined)) return;
    if (!run || typeof run !== "object" || (run as { graph?: unknown }).graph !== pipeId) return;
    const built = runGraph(run, new Map(allCatalog.map((n) => [n.id, n])), parseSocketType);
    if (!built) return;
    // The board's label for a kind Atlas has no words for: its title wherever the kind is shown (`kindTitle`).
    const labels = { ...kindLabels };
    for (const n of built.nodes) if (n.label && !labels[n.catalogId]) labels[n.catalogId] = n.label;
    if (Object.keys(labels).length !== Object.keys(kindLabels).length) kindLabels = labels;
    const catalogSize = allCatalog.length;
    const key = `${catalogSize}|${built.nodes.map((n) => n.catalogId).join(",")}|${built.edges.map((e) => e.id).join(",")}`;
    if (pipe.runKey === key) return;
    // A plan the user edited away from the board's is kept as it is; only what Reset goes back to follows the board.
    const before = boardPlans[pipeId];
    const edited = before !== undefined && planDiffers(pipe, before);
    const preset = presetOf[pipeId] ?? null;
    const applies = preset ? (PATCH_APPLIES[preset] ?? []) : [];
    const nodes: GraphNode[] = built.nodes.map((n) => ({
      uid: n.uid,
      catalogId: n.catalogId,
      label: n.label,
      name: kindTitle(n.catalogId, n.label),
      source: n.kind?.source ?? "Daedalus",
      category: n.kind?.category ?? boardGroup(n.catalogId),
      x: n.x,
      y: n.y,
      inputs: n.inputs,
      outputs: n.outputs,
      params: (n.kind?.params ?? []).map((p) => ({ ...cloneParam(p), ...(applies.includes(p.key) ? {} : { readonly: true }) })),
    }));
    applyParamMapToNodes(nodes, runSettingsOf[pipeId] ?? {});
    // A plan Apply ran: each node where the user put it (one the board added, beside its neighbours), with the
    // settings the board stored, and the selection kept.
    const carried = appliedLayout[pipeId];
    if (carried) {
      const placed = new Map<string, { x: number; y: number }>();
      for (const n of nodes) {
        const p = carried.at.get(n.uid);
        if (p) {
          n.x = p.x;
          n.y = p.y;
          placed.set(n.uid, p);
        }
      }
      for (const n of nodes) {
        if (placed.has(n.uid)) continue;
        const p = besideNeighbours(n.uid, placed, built.edges);
        if (p) {
          n.x = p.x;
          n.y = p.y;
        }
      }
      for (const n of nodes) {
        const values = carried.values.get(n.uid);
        if (!values) continue;
        for (const param of n.params) if (param.key in values) param.value = values[param.key] as typeof param.value;
      }
    }
    boardPlans = { ...boardPlans, [pipeId]: clonePlan({ nodes, edges: built.edges }) };
    pipe.runKey = key;
    if (!edited) {
      pipe.nodes = nodes;
      pipe.edges = built.edges;
    }
    if (activePipeId === pipeId && !pipe.nodes.some((n) => n.uid === selectedNodeUid)) {
      const kept = carried?.selected && pipe.nodes.some((n) => n.uid === carried.selected) ? carried.selected : "";
      selectedNodeUid = kept || (pipe.nodes[1]?.uid ?? pipe.nodes[0]?.uid ?? "");
    }
    pipelines = [...pipelines];
  }
  let daedalusRpcMissingFor = $state("");
  let liveHeatmapByKey = $state<Record<string, NodeTiming> | null>(null);
  let liveHeatmapTotalUs = $state<number | null>(null);
  let liveBoardDetections = $state<LiveDetection[] | null>(null);
  /** The pipeline they came in for. */
  let liveDetectionsOf = $state("");
  /** The frame size the board reported with its last detections; null until it does. */
  let liveFrameSize = $state<{ w: number; h: number } | null>(null);
  /** A mapping run's followed points on its camera's picture (`map.features`), with their trails. */
  const featureTracks = new FeatureTracks();
  let liveFeatures = $state<FeatureTrack[] | null>(null);
  let featureFrame = $state<{ w: number; h: number } | null>(null);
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
  let cloneLocalId = $state<string>("");
  let cloneDeviceId = $state<string>("");
  let cloneDevicePipe = $state<string>("");
  type RemotePipeRow = { id: string; name: string; running: boolean; def: PipelineDef };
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
  let streamLatencyMs = $state<number | null>(null);
  let camStatus = $state<"waiting" | "live" | "error">("waiting");
  let previewStreamFailedFor = $state("");
  let previewStreamLive = $state(false);
  let previewNonce = $state(0);
  let notice = $state<{ tone: "ok" | "err" | "info"; text: string } | null>(null);
  /** A start or stop the board refused, on that pipeline's own card (its ACTIVE / Stored pill says the rest). */
  let pipeFaults = $state<Record<string, string>>({});
  function pipeFault(pipeId: string, text: string | null) {
    const { [pipeId]: _gone, ...rest } = pipeFaults;
    pipeFaults = text === null ? rest : { ...rest, [pipeId]: text };
  }
  /** The camera controls' sets: what the camera last confirmed, the newest set of each, and failures. */
  const camSets = new CamSets();
  /** Whether "More camera settings" is open, as the person left it (undefined until they toggle it). */
  let camMoreOpen = $state<boolean | undefined>(undefined);

  const boardView = $derived(topic<BoardView>(`board:${boardId}`));
  const realCameras = $derived(filterRealCameras(cameras));
  const EMPTY_PIPE: PipelineDef = { id: "", name: "", icon: "cube", color: "#64748b", cameraIds: [], nodes: [], edges: [] };
  const activePipe = $derived(pipelines.find((p) => p.id === activePipeId) ?? pipelines[0] ?? EMPTY_PIPE);
  const selectedNode = $derived(activePipe.nodes.find((n) => n.uid === selectedNodeUid) ?? null);
  const isActiveRunning = $derived(runningPipeIds.includes(activePipe.id));
  /** The wires of the board's plan for the shown pipeline's run (data is drawn flowing on these only), and whether
   *  the shown plan was edited away from it. */
  const boardWires = $derived.by(() => {
    const plan = boardPlans[activePipe.id];
    return new Set(plan ? plan.edges.map((e) => wireKey(plan.nodes, e)) : []);
  });
  const planEdited = $derived(boardPlans[activePipe.id] !== undefined && planDiffers(activePipe, boardPlans[activePipe.id]!));
  const hasAnyRunning = $derived(runningPipeIds.length > 0);
  const isSelectedMlPipe = $derived(
    /(?:ml-|yolo|classify|tflite|mobilenet)/i.test(activePipe.id) ||
      activePipe.nodes.some((n) => n.catalogId.toLowerCase().includes(":ml.")),
  );
  const isSelectedDepthPipe = $derived(
    /(?:depth|stereo|mapping|slam)/i.test(activePipe.id) ||
      activePipe.nodes.some((n) => n.catalogId.toLowerCase().includes(":depth.")),
  );
  /** The depth stream is live: this pipeline runs and the board has sent a depth sample. */
  const depthStreamLive = $derived(isSelectedDepthPipe && isActiveRunning && depthSourceCamera !== null);

  function isRpcMissingError(err: unknown): boolean {
    const msg = (err instanceof Error ? err.message : String(err)).toLowerCase();
    return (
      msg.includes("no call named") ||
      msg.includes("unknown call") ||
      msg.includes("not implemented") ||
      msg.includes("is not on this board")
    );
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
      // Name only: no graph is reported, so none is drawn.
      return {
        def: { id, name: id, icon: "cube", color: PIPE_COLORS[idx % PIPE_COLORS.length]!, cameraIds: [], nodes: [], edges: [] },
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
          const gn = makeNode(uid, catMatch.id, x, y);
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
          inputs: Array.isArray(rn.inputs) ? rn.inputs : [],
          outputs: Array.isArray(rn.outputs) ? rn.outputs : [],
          params: [],
        };
      });
      // Only wires the board reports, with their ports; nothing is guessed.
      edges = rawEdges.flatMap((re, ei): GraphEdge[] => {
        const fromNode = String(re.fromNode ?? re.from ?? re.source ?? "");
        const toNode = String(re.toNode ?? re.to ?? re.target ?? "");
        const fromPort = Number(re.fromPort ?? re.from_port);
        const toPort = Number(re.toPort ?? re.to_port);
        if (!fromNode || !toNode || !Number.isFinite(fromPort) || !Number.isFinite(toPort)) return [];
        return [
          {
            id: String(re.id ?? `r${idx}e${ei + 1}`),
            fromNode,
            fromPort,
            toNode,
            toPort,
            type: (SOCKET_META[re.type as SocketType] ? re.type : "Frame") as SocketType,
          },
        ];
      });
      cameraIds = Array.isArray(rp.cameraIds)
        ? rp.cameraIds.map(String)
        : Array.isArray(rp.cameras)
          ? rp.cameras.map(String)
          : rp.camera
            ? [String(rp.camera)]
            : [];
    } else {
      // Named but no graph reported.
      nodes = [];
      edges = [];
      cameraIds = Array.isArray(rp.cameraIds)
        ? rp.cameraIds.map(String)
        : Array.isArray(rp.cameras)
          ? rp.cameras.map(String)
          : rp.camera
            ? [String(rp.camera)]
            : [];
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
        icon: (PIPE_ICONS.includes(rp.icon) ? rp.icon : "cube") as IconName,
        color: typeof rp.color === "string" && rp.color.startsWith("#") ? rp.color : PIPE_COLORS[idx % PIPE_COLORS.length]!,
        cameraIds,
        nodes,
        edges,
      },
      running,
    };
  }

  /** The run settings the page holds for `pipe` (each from the board's report or the user's change), in the
   *  board's range; a setting the page does not hold is not sent, so the board uses its own. */
  function extractPipelineRuntimeConfig(pipe: PipelineDef): Record<string, unknown> {
    const out: Record<string, unknown> = {};
    const put = (arg: [string, unknown] | null) => {
      if (arg) out[arg[0]] = arg[1];
    };
    for (const n of pipe.nodes) {
      for (const p of n.params) {
        if (p.key === "family" || p.key === "tracked") put(p.choice ? patchArg(p.key, p.choice) : null);
        else if (p.key === "decimate" && Number.isFinite(p.value)) put(patchArg("pyramid_level", p.value - 1));
        else if ((p.key === "pyramid_level" || p.key === "tag_size_m") && Number.isFinite(p.value)) put(patchArg(p.key, p.value));
      }
    }
    // A graph of the user's own drawn with the tracked detector, and no setting saying otherwise.
    if (out.tracked === undefined && pipe.nodes.some((n) => n.catalogId === "detectors.apriltag_tracked")) out.tracked = true;
    return out;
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
    // The run's settings by the names its node kinds' settings use (a real board's catalog: pyramid_level, tracked).
    const reported = runSettings(activeDesc);
    Object.assign(paramPatch, reported);
    runSettingsOf[graphName] = reported;
    const camStr = typeof activeDesc.camera === "string" && activeDesc.camera.trim() ? activeDesc.camera.trim() : null;

    let match = pipelines.find(
      (p) => p.id === graphName || p.name.toLowerCase() === graphName.toLowerCase(),
    );
    if (!match) {
      // The run names a graph the board did not list; no graph is drawn for it.
      match = {
        id: graphName,
        name: graphName,
        icon: "cube",
        color: PIPE_COLORS[pipelines.length % PIPE_COLORS.length]!,
        nodes: [],
        edges: [],
        cameraIds: camStr ? [camStr] : [],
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
      const label = typeof item.label === "string" ? item.label.trim() : "";
      const name = String(item.label ?? item.title ?? item.name ?? "").trim() || readableKind(id);
      const rawSrc = String(item.source ?? item.provider ?? item.namespace ?? "").toLowerCase();
      // A board names a source plugin by its library and "daedalus" (`lemnos-daedalus-source`): the library first;
      // HeliOS's fusion sources (`helios-fusion-source`) are HeliOS's.
      const source: NodeSource =
        rawSrc.includes("helios") || id.toLowerCase().startsWith("helios.")
          ? "Helios"
          : rawSrc.includes("styx") || id.toLowerCase().startsWith("styx.")
          ? "Styx"
          : rawSrc.includes("lemnos") || id.toLowerCase().startsWith("lemnos.")
            ? "Lemnos"
            : rawSrc.includes("daedalus") || id.toLowerCase().startsWith("daedalus.")
              ? "Daedalus"
              : "Eidos";
      const category = boardGroup(id, item.category ?? item.group);
      const asSettings = new Set(settingInputs(item.inputs).map((i) => String(i.name)));
      const parsePorts = (rawPorts: unknown, fallback: CatalogPort[]): CatalogPort[] => {
        if (!Array.isArray(rawPorts)) return fallback;
        return rawPorts.map((p: any, i: number) =>
          typeof p === "string"
            ? { name: p, type: parseSocketType(p) }
            : { name: String(p?.name ?? p?.id ?? `p${i}`), type: parseSocketType(p?.type ?? p?.kind ?? p?.socket ?? p?.name) },
        );
      };
      // A real board gives a node kind's settings as `config[].fields` (helios-api catalog, Raze #2 2026-12-11).
      const params: CatalogParam[] = !Array.isArray(item.params) && (Array.isArray(item.config) || Array.isArray(item.inputs))
        ? paramsFromEntry(item)
        : Array.isArray(item.params)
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
        ...(label ? { label } : {}),
        source,
        category,
        desc: String(item.desc ?? item.summary ?? item.description ?? ""),
        // An optional input with a value of its own is a setting (`paramsFromEntry`), not a socket.
        inputs: parsePorts(Array.isArray(item.inputs) ? item.inputs.filter((i: any) => !asSettings.has(String(i?.name))) : item.inputs, [{ name: "in", type: "Frame" }]),
        outputs: parsePorts(item.outputs, [{ name: "out", type: "Frame" }]),
        params,
      });
    }
    return out;
  }

  /** The one pending re-ask of a board's node list. */
  let catalogRetry: ReturnType<typeof setTimeout> | null = null;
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
      if (remoteCatalogNodes.length > 0) return;
    } catch {
      if (bid !== boardId) return;
    }
    // No list yet (none given, or the call failed): asked again in 5 s while this board is shown, never given up.
    if (catalogRetry !== null || retriesStopped) return;
    catalogRetry = setTimeout(() => {
      catalogRetry = null;
      if (bid === boardId && catalogLoadedFor === bid && remoteCatalogNodes.length === 0) void loadBoardCatalog(bid, true);
    }, 5000);
  }



  /** The one pending re-read of a board that has no pipelines to give yet. */
  let listRetry: ReturnType<typeof setTimeout> | null = null;
  // The page gone, nothing is asked again.
  $effect(() => () => {
    if (listRetry !== null) clearTimeout(listRetry);
    if (catalogRetry !== null) clearTimeout(catalogRetry);
    listRetry = catalogRetry = null;
    retriesStopped = true;
  });
  let retriesStopped = false;
  async function loadBoardPipelines(force = false) {
    const bid = boardId;
    if (!bid || !online) return;
    if (!force && loadedPipesFor === bid) return;
    if (loadedPipesFor !== bid) {
      dirtyTextParams.clear();
      pipelines = [];
    }
    loadedPipesFor = bid;
    loadingPipes = true;
    try {
      const raw = await call<unknown>("board.pipeline.list", { id: bid });
      if (bid !== boardId) return;
      // `pipeline_list` (helios/api/board.toml): the stored pipelines are `graphs` (Daedalus's, by name), the
      // running one `active`.
      const parsed = tryParseJson(raw);
      const graphs: unknown[] = Array.isArray(parsed?.graphs) ? parsed.graphs : [];
      // A board that has stored no graph yet still says which pipelines it can run (`pipelines`, by name).
      const named: unknown[] = Array.isArray(parsed?.pipelines) ? parsed.pipelines.map((p: any) => String(p?.name ?? "")) : [];
      // What each is built from (`pipeline.preset`; null: a graph of the user's own): which run settings a patch applies.
      if (Array.isArray(parsed?.pipelines)) {
        presetOf = Object.fromEntries(
          parsed.pipelines
            .filter((p: any) => typeof p?.name === "string")
            .map((p: any) => [p.name, typeof p.preset === "string" ? p.preset : null]),
        );
        boardNodeCount = Object.fromEntries(
          parsed.pipelines
            .filter((p: any) => typeof p?.name === "string")
            .map((p: any) => [p.name, Number.isInteger(p.nodes) && p.nodes >= 0 ? p.nodes : null]),
        );
      }
      const list = graphs.length > 0 ? graphs : named;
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
        // A pipeline listed by name only keeps the graph its run's plan drew (`adoptRunGraph`) between list reads.
        const drawn = new Map(pipelines.filter((p) => p.runKey !== undefined).map((p) => [p.id, p]));
        pipelines = mapped.map((m) => {
          const prev = drawn.get(m.def.id);
          return prev && m.def.nodes.length === 0
            ? { ...m.def, nodes: prev.nodes, edges: prev.edges, runKey: prev.runKey }
            : m.def;
        });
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
        runningPipeIds = [];
        runningCameraByPipe = {};
      }
    } catch (err) {
      if (bid !== boardId) return;
      hasLiveDaedalus = false;
      runningPipeIds = [];
      runningCameraByPipe = {};
      if (isRpcMissingError(err)) {
        daedalusRpcMissingFor = bid;
      }
    } finally {
      // A board with no pipelines to give yet (none running, or the call failed) is asked again in 5 s while it is
      // shown, never given up: its pipelines and node list appear when it starts giving them.
      if (bid === boardId && !hasLiveDaedalus && listRetry === null && !retriesStopped) {
        listRetry = setTimeout(() => {
          listRetry = null;
          if (bid === boardId && !hasLiveDaedalus) void loadBoardPipelines(true);
        }, 5000);
      }
      loadingPipes = false;
    }
  }

  // Load real board pipelines on board open / reconnect and stay synced with ActivePipelinesBar
  $effect(() => {
    const bid = boardId;
    const isOnline = online;
    if (!isOnline) {
      runningPipeIds = [];
      runningCameraByPipe = {};
    }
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
    const toUs = (usVal: unknown, msVal: unknown): number | null => {
      const u = Number(usVal ?? NaN);
      if (Number.isFinite(u) && u >= 0) return Math.round(u);
      const m = Number(msVal ?? NaN);
      return Number.isFinite(m) && m >= 0 ? Math.round(m * 1000) : null;
    };
    // STRICTLY avg / p50 / p90 / p99 / max µs — NEVER min!
    return {
      avg: Math.round(avg),
      p50: toUs(src.p50_us ?? src.p50 ?? src.median_us, src.p50_ms),
      p90: toUs(src.p90_us ?? src.p90, src.p90_ms),
      p99: toUs(src.p99_us ?? src.p99, src.p99_ms),
      max: toUs(src.max_us ?? src.max, src.max_ms),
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
        const hmRun = tryParseJson(hmRaw)?.run;
        adoptRunGraph(selectedId, hmRun);
        const sent = sentDocuments[selectedId];
        if (sent && hmRun && typeof hmRun === "object" && hmRun.graph === selectedId) {
          runDiffers = { ...runDiffers, [selectedId]: !runIsDocument(hmRun, sent) };
        }
        if (parsedHm) {
          hasLiveDaedalus = true;
          liveHeatmapByKey = parsedHm.map;
          liveHeatmapTotalUs = parsedHm.totalUs;
        } else {
          liveHeatmapByKey = null;
          liveHeatmapTotalUs = null;
        }
      } catch (err) {
        if (!alive) return;
        liveHeatmapByKey = null;
        liveHeatmapTotalUs = null;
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
  type Result = { pipe: string; ts: number; items: LiveDetection[]; fw?: number; fh?: number };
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

  const LIVE_STALE_MS = 2500;
  /** When the last detections sample arrived (performance.now); 0 before any. */
  let lastResultAtMs = 0;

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
    lastResultAtMs = 0;
    depthSourceCamera = null;
    featureTracks.clear();
    liveFeatures = null;
  }

  /** Tags and the rate go once the topic has been silent for a while. */
  function clearStaleResults() {
    lastResultAtMs = 0;
    liveBoardDetections = null;
    resultRate = null;
    resultTimes = [];
    featureTracks.clear();
    liveFeatures = null;
  }

  function showResult(r: Result, shot: Shot | null) {
    liveBoardDetections = r.items;
    liveDetectionsOf = r.pipe;
    liveFrameSize = r.fw && r.fh ? { w: r.fw, h: r.fh } : null;
    if (shot) pairedShot = shot;
  }

  function takeShot(ts: number, src: string) {
    newestShotTs = ts;
    shotRing.push({ ts, src });
    if (shotRing.length > 40) shotRing.shift();
    const r = resultRing.find((x) => x.ts === ts && x.pipe === activePipe.id);
    if (r) showResult(r, { ts, src });
  }

  function takeResult(raw: unknown) {
    const sample = tryParseJson(raw);
    if (!sample || typeof sample !== "object") return;
    // HeliOS says every run on every result; a result without `runs` carries no fault.
    const faults: Record<string, RunFault> = {};
    for (const r of Array.isArray(sample.runs) ? (sample.runs as Record<string, unknown>[]) : []) {
      const f = r?.fault as Record<string, unknown> | null | undefined;
      const g = typeof r?.graph === "string" ? r.graph.trim() : "";
      if (!g || !f || typeof f !== "object" || typeof f.reason !== "string" || !f.reason.trim()) continue;
      faults[g] = {
        node: typeof f.node === "string" ? f.node.trim() : "",
        reason: f.reason.trim(),
        consecutive: typeof f.consecutive === "number" && Number.isFinite(f.consecutive) ? f.consecutive : 1,
      };
    }
    if (JSON.stringify(faults) !== JSON.stringify(runFaultByPipe)) runFaultByPipe = faults;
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
    // With a tag pipeline on each of several cameras, a result of another camera's says nothing of this one.
    const ownCamera = runningCameraByPipe[activePipe.id];
    const tagsOf = tagCamera(sample);
    const another =
      !isSelectedMlPipe && !isSelectedDepthPipe && Boolean(ownCamera) && tagsOf !== "" && !camerasMatch(ownCamera, tagsOf);
    if (another) {
      // Its tags are not drawn on this pipeline's picture.
    } else if (typeof sample.apriltag_camera === "string" && sample.apriltag_camera.trim()) {
      apriltagSourceCamera = sample.apriltag_camera.trim();
    } else if (typeof sample.camera === "string" && sample.camera.trim() && !apriltagSourceCamera) {
      apriltagSourceCamera = sample.camera.trim();
    }
    if (sample.depth && typeof sample.depth === "object" && typeof sample.depth.camera === "string" && sample.depth.camera.trim()) {
      depthSourceCamera = sample.depth.camera.trim();
    }
    const followed =
      isSelectedDepthPipe && sample.active === true && sample.map && typeof sample.map === "object"
        ? featuresOf((sample.map as Record<string, unknown>).features)
        : null;
    const fw = Number(sample.frame_width);
    const fh = Number(sample.frame_height);
    if (followed !== null && fw > 0 && fh > 0) {
      liveFeatures = featureTracks.take(followed);
      featureFrame = { w: fw, h: fh };
      lastResultAtMs = performance.now();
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
    if (another) return;
    const parsed = parseDetectionsResponse(sample);
    if (!parsed) return;
    lastResultAtMs = performance.now();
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
    const r: Result = { pipe: activePipe.id, ts: ts ?? -1, items: parsed.items, fw: parsed.fw, fh: parsed.fh };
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
    const staleTimer = setInterval(() => {
      if (lastResultAtMs > 0 && performance.now() - lastResultAtMs > LIVE_STALE_MS) clearStaleResults();
    }, 500);
    const offDetections = followBoardTopic<unknown>(bid, "detections", takeResult);
    return () => {
      clearInterval(staleTimer);
      offDetections();
    };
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
      if (param.readonly) return;
      const arg =
        param.key === "decimate" ? patchArg("pyramid_level", Number(nextVal) - 1) : patchArg(param.key, nextVal);
      if (!arg) return;
      const payload: Record<string, unknown> = { id: bid, name: pipeId, [arg[0]]: arg[1] };

      try {
        // The board answers with the run's settings as it now holds them: those are what is shown.
        const answer = tryParseJson(await call<unknown>("board.pipeline.patch", payload));
        hasLiveDaedalus = true;
        const held = runSettings(answer);
        runSettingsOf[pipeId] = { ...(runSettingsOf[pipeId] ?? {}), ...held };
        const pipe = pipelines.find((p) => p.id === pipeId);
        if (pipe && applyParamMapToNodes(pipe.nodes, held)) pipelines = [...pipelines];
      } catch (err) {
        if (isRpcMissingError(err)) {
          daedalusRpcMissingFor = bid;
        } else if (hasLiveDaedalus) {
          notice = {
            tone: "err",
            text: `Failed to patch ${param.label}: ${err instanceof Error ? err.message : String(err)}`,
          };
          // What the board still holds is shown again.
          const pipe = pipelines.find((p) => p.id === pipeId);
          if (pipe && applyParamMapToNodes(pipe.nodes, runSettingsOf[pipeId] ?? {})) pipelines = [...pipelines];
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
  function lookupLiveTiming(node: GraphNode, liveMap: Record<string, NodeTiming> | null): NodeTiming | null {
    if (!liveMap) return null;
    const directKeys = [
      node.uid.toLowerCase(),
      node.catalogId.toLowerCase(),
      (node.label || node.name).toLowerCase(),
    ];
    for (const k of directKeys) {
      if (liveMap[k]) return liveMap[k]!;
    }
    return null;
  }

  // Each step's time, as the board reports it; a step it reports no time for is not in the map.
  const timingByUid = $derived.by(() => {
    const map = new Map<string, NodeTiming>();
    const liveMap = isActiveRunning ? liveHeatmapByKey : null;
    for (const n of activePipe.nodes) {
      const timing = lookupLiveTiming(n, liveMap);
      if (timing) map.set(n.uid, timing);
    }
    return map;
  });

  const isHeatmapLive = $derived(
    Boolean(isActiveRunning && liveHeatmapByKey && Object.keys(liveHeatmapByKey).length > 0),
  );

  /** The board's frame total in µs; null when the board gave no step times. */
  const totalUs = $derived<number | null>(
    isHeatmapLive && liveHeatmapTotalUs !== null
      ? liveHeatmapTotalUs
      : timingByUid.size > 0
        ? activePipe.nodes.reduce((sum, n) => sum + (timingByUid.get(n.uid)?.avg ?? 0), 0)
        : null,
  );
  const totalMs = $derived(totalUs === null ? null : totalUs / 1000);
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
    return 0;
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

  // ── The node list: the board's `board.pipeline.catalog`, nothing else, less the copies its planner inserts
  // (`eidos_copy:*`, shown in a run's plan as the board reports them). A kind's title has one source, `kindTitle`,
  // for its card and every node of it on the canvas: Atlas's words for its id (EIDOS_CATALOG), else the label the
  // board's own runs give it, else its id read as words. It is listed in Atlas's group for it, else in the board's
  // own (`boardGroup`). ────
  let kindLabels = $state.raw<Record<string, string>>({});
  const atlasWords = (id: string) => EIDOS_CATALOG.find((c) => c.id === id || `eidos:${c.id}` === id);
  /** The board's own titles for kinds (the catalog's `label`, where it gives one). */
  const boardLabels = $derived(new Map(remoteCatalogNodes.flatMap((n) => (n.label ? [[n.id, n.label] as const] : []))));
  /** The provider that declares a kind, from the board's catalog: a node's badge. None until the catalog has loaded,
   *  never a guessed word. */
  const boardSources = $derived(new Map(remoteCatalogNodes.map((n) => [n.id, n.source] as const)));
  function badgeOf(id: string): NodeSource | undefined {
    return boardSources.get(id) ?? boardSources.get(`eidos:${id}`);
  }
  function kindTitle(id: string, label = ""): string {
    return boardLabels.get(id) || (atlasWords(id)?.name ?? (kindLabels[id] || label || readableKind(id)));
  }
  const allCatalog = $derived.by((): CatalogNode[] => {
    return remoteCatalogNodes
      .filter((n) => !n.id.startsWith("eidos_copy:"))
      .map((n) => {
        const ours = atlasWords(n.id);
        return { ...n, name: kindTitle(n.id), category: ours?.category ?? n.category, desc: n.desc || ours?.desc || "" };
      });
  });

  const paletteSections = $derived.by(() => {
    const q = libQuery.trim().toLowerCase();
    // Atlas's groups first, in its order, then the board's own, by name.
    const boardGroups = [...new Set(allCatalog.map((n) => n.category))]
      .filter((g) => !PALETTE_CATEGORIES.some((c) => c.id === g))
      .sort((a, b) => a.localeCompare(b))
      .map((g) => ({ id: g, label: g, color: "#64748b", shortDesc: "" }));
    return [...PALETTE_CATEGORIES, ...boardGroups].map((cat) => {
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
    }));
  });

  const selectedRemoteDevice = $derived(
    otherDevices.find((d) => d.id === cloneDeviceId) ?? otherDevices[0] ?? null,
  );
  // Pipelines each other board lists itself (`board.pipeline.list`), by device id; [] when it did not answer.
  let remotePipes = $state<Record<string, RemotePipeRow[]>>({});
  const selectedRemoteRows = $derived(selectedRemoteDevice ? (remotePipes[selectedRemoteDevice.id] ?? []) : []);
  const selectedRemotePipe = $derived(selectedRemoteRows.find((r) => r.id === cloneDevicePipe) ?? null);

  async function loadRemoteDevicePipes(dev: { id: string; online: boolean }) {
    if (!dev.online) {
      remotePipes = { ...remotePipes, [dev.id]: [] };
      return;
    }
    try {
      const parsed = tryParseJson(await call<unknown>("board.pipeline.list", { id: dev.id }));
      const list: unknown[] = Array.isArray(parsed?.graphs) ? parsed.graphs : [];
      const rows: RemotePipeRow[] = [];
      list.forEach((item, idx) => {
        const m = mapRemotePipeline(item, idx);
        if (m) rows.push({ id: m.def.id, name: m.def.name, running: m.running, def: m.def });
      });
      remotePipes = { ...remotePipes, [dev.id]: rows };
    } catch {
      remotePipes = { ...remotePipes, [dev.id]: [] };
    }
  }

  $effect(() => {
    const dev = selectedRemoteDevice;
    if (!showNewModal || newSource !== "clone-device" || !dev || remotePipes[dev.id] !== undefined) return;
    void loadRemoteDevicePipes(dev);
  });

  // ── Active Camera & Live Pipeline Preview MJPEG Stream Wiring ───────────────
  const availableCamIds = $derived(realCameras.map((c) => c.id));

  // Live camera choices for camera source nodes (preferring Styx camera ID when present); none when the board lists none.
  const liveCameraOptions = $derived.by(() => {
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
              key === "left_camera" ? val : nodeStringParam(node, "left_camera", liveCameraOptions[0]?.id ?? ""),
              key === "right_camera" ? val : nodeStringParam(node, "right_camera", liveCameraOptions[1]?.id ?? liveCameraOptions[0]?.id ?? ""),
            ];
        return { ...p, cameraIds: Array.from(new Set(nextIds)) };
      });
    }
    schedulePipelinePatch(node, target, val, true);
  }

  // ── Merged Camera Controls (Styx Modes, ISP, Pause & Snapshot) ──────────────
  let selectedCamId = $state("");
  let paused = $state(false);
  let frozenSrc = $state<string | null>(null);
  let camImgEl = $state<HTMLImageElement | null>(null);
  let savingSnapshot = $state(false);
  let naturalRes = $state("");
  /** The board's own record state for the camera on the page; null until it says. */
  let recording = $state<boolean | null>(null);

  type StyxMode = {
    index: number;
    width: number;
    height: number;
    max_fps_milli: number;
    bits?: number;
    format: string;
    current: boolean;
    label: string;
  };

  /** `value` is undefined when the board reported none; the page shows "—" for it. */
  type StyxStandardControl = {
    name: string;
    label: string;
    controlType: "enum" | "flag" | "range" | "text";
    wireKind: "bool" | "int" | "float" | "text";
    value: number | boolean | string | undefined;
    auto: boolean;
    supportsAuto: boolean;
    defaultValue?: number | boolean | string;
    defaultAuto?: boolean;
    unit: string;
    min?: number;
    max?: number;
    step: number;
    options?: string[];
    range_text?: string;
    access: string;
  };

  type StyxDeviceControl = {
    id: number;
    name: string;
    kind: "menu" | "range" | "bool";
    min?: number;
    max?: number;
    step: number;
    value: number | boolean | undefined;
    defaultValue?: number | boolean;
    menu?: { value: number; label: string }[];
  };

  let styxModes = $state<StyxMode[]>([]);
  let activeModeIndex = $state<number | null>(null);
  let styxStandardControls = $state<StyxStandardControl[]>([]);
  let styxDeviceControls = $state<StyxDeviceControl[]>([]);
  let styxLoaded = $state(false);
  let styxLoading = $state(false);
  /** Why the controls could not be read (the board's own error), null when they were read or not yet asked. */
  let styxControlsError = $state<string | null>(null);
  let styxLoadedFor = "";
  let resettingAllIsp = $state(false);

  const DUPLICATE_PREVIEW_NAMES = new Set([
    "preview_fps_milli",
    "preview_max_width",
    "preview_quality",
    "preview.fps_milli",
    "preview.max_width",
    "preview.quality",
  ]);

  function isDuplicatePreviewControl(name: string): boolean {
    const lo = name.trim().toLowerCase();
    return DUPLICATE_PREVIEW_NAMES.has(lo) || lo.startsWith("preview.");
  }

  function isTestPatternControl(name: string): boolean {
    const lo = name.trim().toLowerCase();
    return lo.includes("test_pattern") || lo.includes("test pattern");
  }

  function extractControlScalar(raw: unknown): number | boolean | string | undefined {
    if (raw === null || raw === undefined) return undefined;
    if (typeof raw === "object") {
      const o = raw as Record<string, unknown>;
      if (o.value !== undefined && o.value !== null) return extractControlScalar(o.value);
      return undefined;
    }
    if (typeof raw === "number" || typeof raw === "boolean" || typeof raw === "string") return raw;
    return undefined;
  }

  function toFiniteNumber(v: unknown): number | undefined {
    if (typeof v === "number" && Number.isFinite(v)) return v;
    if (typeof v === "string" && v.trim() !== "") {
      const n = Number(v.trim());
      if (Number.isFinite(n)) return n;
    }
    return undefined;
  }

  function parseRangeText(rangeText?: string): {
    options?: string[];
    min?: number;
    max?: number;
    hasFloat?: boolean;
  } {
    if (!rangeText) return {};
    const trimmed = rangeText.trim();
    if (!trimmed) return {};
    if (trimmed.includes("|")) {
      const parts = trimmed
        .split("|")
        .map((s) => s.trim())
        .filter((s) => s.length > 0);
      if (parts.length >= 2) return { options: parts };
    }
    const m = /^(-?\d+(?:\.\d+)?)\s*\.\.=?\s*(-?\d+(?:\.\d+)?)$/.exec(trimmed);
    if (m && m[1] !== undefined && m[2] !== undefined) {
      const a = Number(m[1]);
      const b = Number(m[2]);
      if (Number.isFinite(a) && Number.isFinite(b) && a <= b) {
        return { min: a, max: b, hasFloat: m[1].includes(".") || m[2].includes(".") };
      }
    }
    return {};
  }

  function computeCamStep(min?: number, max?: number, hasFloat?: boolean): number {
    if (min === undefined || max === undefined) return 1;
    const span = Math.abs(max - min);
    if (span <= 0) return 1;
    if (span <= 2) return 0.05;
    if (span <= 6) return 0.1;
    if (span <= 20) return hasFloat ? 0.1 : 0.5;
    if (span <= 40) return 0.5;
    if (span <= 250) return 1;
    if (span <= 5000) return 10;
    return 50;
  }

  function camDecimalsForStep(step: number): number {
    if (step < 0.1) return 2;
    if (step < 1) return 1;
    return 0;
  }

  function humanizeCamControl(name: string): string {
    return name.replace(/[_-]+/g, " ").replace(/\b\w/g, (ch) => ch.toUpperCase());
  }

  function sameCamValue(a: unknown, b: unknown): boolean {
    const x = toFiniteNumber(a);
    const y = toFiniteNumber(b);
    return x !== undefined && y !== undefined ? Math.abs(x - y) < 1e-6 : String(a) === String(b);
  }

  function canResetCamStandard(ctl: StyxStandardControl): boolean {
    if (ctl.access === "ro") return false;
    if (ctl.defaultAuto === true) return !ctl.auto;
    if (ctl.defaultValue !== undefined) {
      if (ctl.auto) return true;
      if (typeof ctl.value === "number" && typeof ctl.defaultValue === "number") {
        return Math.abs(ctl.value - ctl.defaultValue) > 1e-6;
      }
      return ctl.value !== ctl.defaultValue;
    }
    return false;
  }

  function canResetCamDevice(dctl: StyxDeviceControl): boolean {
    if (dctl.defaultValue === undefined) return false;
    if (typeof dctl.value === "number" && typeof dctl.defaultValue === "number") {
      return Math.abs(dctl.value - dctl.defaultValue) > 1e-6;
    }
    return dctl.value !== dctl.defaultValue;
  }

  function isPrimaryIspControl(name: string): boolean {
    const lo = name.trim().toLowerCase();
    return (
      lo.includes("exposure") ||
      lo.includes("gain") ||
      lo.includes("white_balance") ||
      lo.includes("awb") ||
      lo.includes("wb_") ||
      lo.includes("brightness") ||
      lo.includes("colour") ||
      lo.includes("color") ||
      lo.includes("rotation")
    );
  }

  const ispStandardControls = $derived(
    styxStandardControls.filter((c) => !isTestPatternControl(c.name)),
  );
  const primaryIspControls = $derived(
    ispStandardControls.filter((c) => isPrimaryIspControl(c.name)),
  );
  const secondaryIspControls = $derived(
    ispStandardControls.filter((c) => !isPrimaryIspControl(c.name)),
  );
  const ispDeviceControls = $derived(
    styxDeviceControls.filter((d) => !isTestPatternControl(d.name)),
  );
  const modifiedIspCount = $derived(
    ispStandardControls.filter(canResetCamStandard).length +
      ispDeviceControls.filter(canResetCamDevice).length,
  );

  const activeCamera = $derived.by(() => {
    if (realCameras.length === 0) return null;
    // 0. Explicit user camera choice in Camera Controls
    if (selectedCamId) {
      const m = realCameras.find((c) => c.id === selectedCamId);
      if (m) return m;
    }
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

  const styxCamera = $derived(activeCamera?.kind === "topic" ? (activeCamera.styx ?? null) : null);
  const styxTargetId = $derived(styxCamera?.camera ?? "");
  const isStyxTopic = $derived(styxCamera !== null);
  const boardCameraActions = $derived.by(() => {
    const merged = actions.length > 0 ? actions : (boardView?.actions ?? []);
    return merged.filter((a) => {
      const n = a.name.toLowerCase();
      return (n.startsWith("camera.") || n.startsWith("styx.")) && !n.includes("list");
    });
  });

  // Load real Styx modes and standard/device controls for the active camera (same contract as CamerasWorkspace)
  $effect(() => {
    const cam = activeCamera;
    const isOnline = online;
    const targetId = styxTargetId;
    const camKey = cam ? `${boardId}|${cam.id}|${targetId}` : "";
    if (!isOnline || !boardId || !cam || styxLoadedFor === camKey) return;
    if (!isStyxTopic || !targetId) {
      styxModes = [];
      styxStandardControls = [];
      styxDeviceControls = [];
      styxLoaded = false;
      return;
    }
    styxLoadedFor = camKey;
    styxLoading = true;
    const bid = boardId;
    void (async () => {
      try {
        const camArg = JSON.stringify({ camera: targetId });
        try {
          const raw = await call<string>("board.action", {
            id: bid,
            action: "styx.modes",
            args: camArg,
          });
          if (bid !== boardId || targetId !== styxTargetId) return;
          const parsed = tryParseJson(raw);
          const rawModes: any[] = Array.isArray(parsed)
            ? parsed
            : Array.isArray(parsed?.modes)
              ? parsed.modes
              : [];
          const mapped: StyxMode[] = rawModes.map((m, idx) => {
            const width = Number(m.width ?? 0);
            const height = Number(m.height ?? 0);
            const maxFpsMilli = Number(m.max_fps_milli ?? (m.fps ? m.fps * 1000 : 0));
            const fpsText =
              maxFpsMilli > 0 ? `${(maxFpsMilli / 1000).toFixed(maxFpsMilli % 1000 === 0 ? 0 : 1)} fps` : "";
            const fmt = String(m.format ?? "");
            const dims = width > 0 && height > 0 ? `${width}×${height}` : "—";
            const label =
              typeof m === "string"
                ? m
                : `${dims}${fpsText ? ` · ${fpsText}` : ""}${fmt ? ` (${fmt})` : ""}`;
            return {
              index: typeof m.index === "number" ? m.index : idx,
              width,
              height,
              max_fps_milli: maxFpsMilli,
              bits: typeof m.bits === "number" ? m.bits : undefined,
              format: fmt,
              current: Boolean(m.current),
              label,
            };
          });
          styxModes = mapped;
          const cur = mapped.find((m) => m.current);
          activeModeIndex = cur ? cur.index : null;
        } catch {
          styxModes = [];
        }

        try {
          const raw = await call<string>("board.action", {
            id: bid,
            action: "styx.controls",
            args: camArg,
          });
          if (bid !== boardId || targetId !== styxTargetId) return;
          const parsed = tryParseJson(raw);
          const stdList: StyxStandardControl[] = [];
          const devList: StyxDeviceControl[] = [];

          if (parsed && Array.isArray(parsed.standard)) {
            for (const c of parsed.standard) {
              const name = String(c.name ?? "").trim();
              if (!name || isDuplicatePreviewControl(name)) continue;
              const valObj = c.value;
              const valKind = valObj && typeof valObj === "object" ? String(valObj.kind ?? "").toLowerCase() : "";
              const defObj = c.default;
              const defKind = defObj && typeof defObj === "object" ? String(defObj.kind ?? "").toLowerCase() : "";
              const effObj = c.effective;
              const effKind = effObj && typeof effObj === "object" ? String(effObj.kind ?? "").toLowerCase() : "";
              const rangeKind = c.range && typeof c.range === "object" ? String(c.range.kind ?? "").toLowerCase() : "";
              const rangeText = typeof c.range_text === "string" ? c.range_text : undefined;
              const parsedRange = parseRangeText(rangeText);

              const { min, max } = controlSpan(c, parsedRange);
              const options = parsedRange.options;
              const explicitInt =
                valKind === "int" || defKind === "int" || effKind === "int" || rangeKind === "int";
              const explicitFloat =
                valKind === "float" || defKind === "float" || effKind === "float" || rangeKind === "float";
              const rawStep =
                typeof c.step === "number" && Number.isFinite(c.step) && c.step > 0
                  ? c.step
                  : computeCamStep(min, max, explicitFloat || (!explicitInt && parsedRange.hasFloat));
              const step = explicitInt ? Math.max(1, Math.round(rawStep)) : rawStep;
              const valScalar = extractControlScalar(valObj);
              const effScalar = extractControlScalar(effObj);
              const defScalar = extractControlScalar(defObj);
              const isAuto = valKind === "auto";
              const defaultAuto =
                defKind === "auto" ? true : defObj !== undefined && defObj !== null ? false : undefined;

              let controlType: StyxStandardControl["controlType"];
              if (options && options.length >= 2) {
                controlType = "enum";
              } else if (
                valKind === "flag" ||
                valKind === "bool" ||
                defKind === "flag" ||
                defKind === "bool" ||
                rangeKind === "bool" ||
                typeof valScalar === "boolean" ||
                typeof defScalar === "boolean"
              ) {
                controlType = "flag";
              } else if (
                (min !== undefined && max !== undefined) ||
                valKind === "auto" ||
                valKind === "manual" ||
                valKind === "int" ||
                valKind === "float" ||
                defKind === "int" ||
                defKind === "float" ||
                rangeKind === "int" ||
                rangeKind === "float" ||
                typeof valScalar === "number" ||
                typeof defScalar === "number" ||
                typeof effScalar === "number"
              ) {
                controlType = "range";
              } else {
                controlType = "text";
              }

              let wireKind: StyxStandardControl["wireKind"];
              if (controlType === "flag") wireKind = "bool";
              else if (controlType === "enum" && options && options.every((o) => /^-?\d+$/.test(o))) wireKind = "int";
              else if (controlType === "enum" || controlType === "text") wireKind = "text";
              else if (explicitInt) wireKind = "int";
              else if (
                explicitFloat ||
                parsedRange.hasFloat ||
                !Number.isInteger(step) ||
                (typeof valScalar === "number" && !Number.isInteger(valScalar)) ||
                (typeof defScalar === "number" && !Number.isInteger(defScalar)) ||
                (typeof effScalar === "number" && !Number.isInteger(effScalar))
              ) {
                wireKind = "float";
              } else {
                wireKind = "int";
              }

              let value: number | boolean | string | undefined;
              let defaultValue: number | boolean | string | undefined;
              let supportsAuto = false;
              let autoFlag = false;

              if (controlType === "enum" && options) {
                const autoOption = options.find((o) => o.toLowerCase() === "auto");
                const enumScalar = valScalar ?? effScalar ?? defScalar;
                const picked = enumScalar === undefined ? undefined : flagAsOption(options, enumScalar);
                const rawStr: string | undefined =
                  isAuto && autoOption ? autoOption : picked === undefined ? undefined : String(picked);
                value =
                  rawStr === undefined
                    ? undefined
                    : options.includes(rawStr)
                      ? rawStr
                      : (options.find((o) => o.toLowerCase() === rawStr.toLowerCase()) ?? rawStr);
                if (defKind === "auto" && autoOption) defaultValue = autoOption;
                else if (defScalar !== undefined) {
                  const ds = String(flagAsOption(options, defScalar));
                  defaultValue = options.find((o) => o.toLowerCase() === ds.toLowerCase()) ?? ds;
                }
                if (isAuto && !autoOption) {
                  supportsAuto = true;
                  autoFlag = true;
                }
              } else if (controlType === "flag") {
                const flagScalar = valScalar ?? effScalar ?? defScalar;
                value = flagScalar === undefined ? undefined : Boolean(flagScalar);
                if (typeof defScalar === "boolean") defaultValue = defScalar;
              } else if (controlType === "range") {
                const defNum = toFiniteNumber(defScalar);
                const effNum = toFiniteNumber(effScalar);
                const valNum = toFiniteNumber(valScalar);
                value = isAuto ? effNum : (valNum ?? defNum ?? effNum);
                defaultValue = defNum;
                autoFlag = isAuto;
                supportsAuto = isAuto || defKind === "auto" || (c.auto === true && valKind === "manual");
              } else {
                const textScalar = valScalar ?? effScalar ?? defScalar;
                value = textScalar === undefined ? undefined : String(textScalar);
                if (defScalar !== undefined) defaultValue = String(defScalar);
              }

              stdList.push({
                name,
                label: humanizeCamControl(name),
                controlType,
                wireKind,
                value,
                auto: autoFlag,
                supportsAuto,
                defaultValue,
                defaultAuto: controlType === "range" ? defaultAuto : undefined,
                unit: String(c.unit ?? ""),
                min,
                max,
                step,
                options,
                range_text: rangeText,
                access: String(c.access ?? "rw"),
              });
            }
          }

          if (parsed && Array.isArray(parsed.device)) {
            for (const d of parsed.device) {
              const idNum = Number(d.id);
              const name = String(d.name ?? "").trim();
              if (!Number.isFinite(idNum) || !name || isDuplicatePreviewControl(name)) continue;
              const kind: StyxDeviceControl["kind"] =
                d.kind === "menu" ? "menu" : d.kind === "boolean" || d.kind === "bool" ? "bool" : "range";
              const dMin = typeof d.min === "number" && Number.isFinite(d.min) ? d.min : undefined;
              const dMax = typeof d.max === "number" && Number.isFinite(d.max) ? d.max : undefined;
              const dDefScalar = extractControlScalar(d.default);
              const dValScalar = extractControlScalar(d.value);
              const dDefVal =
                dDefScalar === undefined
                  ? undefined
                  : kind === "bool"
                    ? Boolean(dDefScalar)
                    : toFiniteNumber(dDefScalar);
              const dValKnown = dValScalar ?? dDefScalar;
              const dVal =
                kind === "bool"
                  ? dValKnown === undefined ? undefined : Boolean(dValKnown)
                  : (toFiniteNumber(dValScalar) ?? toFiniteNumber(dDefScalar));
              devList.push({
                id: idNum,
                name,
                kind,
                min: dMin,
                max: dMax,
                step: typeof d.step === "number" && d.step > 0 ? d.step : 1,
                value: dVal,
                defaultValue: dDefVal,
                menu: Array.isArray(d.menu)
                  ? d.menu.map((opt: any) => ({ value: Number(opt.value), label: String(opt.label ?? opt.value) }))
                  : undefined,
              });
            }
          }

          // Styx lists `rotation` and `colour` only on a camera with a processed stream; on another it refuses them
          // ("has no processed stream"). They stay on the page, and that refusal is shown when one is set.
          if (cam.kind === "topic" && cam.styx && !cam.styx.processed) {
            const unlisted: [string, string, string[], StyxStandardControl["wireKind"]][] = [
              ["rotation", "deg", ["0", "90", "180", "270"], "int"],
              ["colour", "", ["colour", "mono"], "text"],
            ];
            for (const [name, unit, options, wireKind] of unlisted) {
              if (stdList.some((c) => c.name === name)) continue;
              stdList.push({
                name,
                label: humanizeCamControl(name),
                controlType: "enum",
                wireKind,
                value: undefined,
                auto: false,
                supportsAuto: false,
                unit,
                step: 1,
                options,
                range_text: options.join("|"),
                access: "read_write",
              });
            }
          }

          styxStandardControls = stdList;
          styxDeviceControls = devList;
          // A control the board gave no value for is kept with none: a refused set puts it back to "—".
          camSets.reset([
            ...stdList.map((c): [string, Confirmed] => [c.name, { value: c.value, auto: c.auto }]),
            ...devList.map((d): [string, Confirmed] => [`dev:${d.id}`, { value: d.value, auto: false }]),
          ]);
          styxLoaded = stdList.length > 0 || devList.length > 0 || styxModes.length > 0;
          styxControlsError = null;
        } catch (err) {
          styxStandardControls = [];
          styxDeviceControls = [];
          styxLoaded = styxModes.length > 0;
          styxControlsError = err instanceof Error ? err.message : String(err);
        }
      } finally {
        styxLoading = false;
      }
    })();
  });

  async function readBackCamControls(
    camera: string,
    name: string,
  ): Promise<{ held?: number | boolean | string; auto: boolean } | undefined> {
    let entries: any[];
    try {
      const raw = await call<string>("board.action", {
        id: boardId,
        action: "styx.controls",
        args: JSON.stringify({ camera }),
      });
      entries = tryParseJson(raw)?.standard ?? [];
    } catch {
      return undefined;
    }
    if (camera !== styxTargetId) return undefined;
    const byName = new Map<string, any>(entries.filter((e) => typeof e?.name === "string").map((e) => [e.name, e]));
    styxStandardControls = styxStandardControls.map((c) => {
      const entry = byName.get(c.name);
      if (!entry) return c;
      if (String(entry.value?.kind ?? "").toLowerCase() === "auto") {
        const autoOption = c.options?.find((o) => o.toLowerCase() === "auto");
        const value = autoOption ?? c.value;
        camSets.confirm(c.name, { value, auto: true });
        return { ...c, auto: true, value };
      }
      const held = extractControlScalar(entry.value);
      if (held === undefined) return c;
      const value =
        c.controlType === "enum"
          ? String(flagAsOption(c.options ?? [], held))
          : c.controlType === "range"
            ? (toFiniteNumber(held) ?? c.value)
            : held;
      camSets.confirm(c.name, { value, auto: false });
      return { ...c, auto: false, value };
    });
    const entry = byName.get(name);
    if (!entry) return undefined;
    const own = styxStandardControls.find((c) => c.name === name);
    return String(entry.value?.kind ?? "").toLowerCase() === "auto"
      ? { auto: true }
      : { held: flagAsOption(own?.options ?? [], extractControlScalar(entry.value)) as number | boolean | string, auto: false };
  }

  /** A set that failed: the control shows what the camera last confirmed, and why on the control itself. */
  function camSetFailed(name: string, label: string, e: unknown) {
    const was = camSets.failed(name, label, e);
    const live = styxStandardControls.find((c) => c.name === name);
    if (live && was) {
      live.value = was.value;
      live.auto = was.auto;
    }
  }

  function encodeCamStandardWireValue(
    ctl: StyxStandardControl,
    nextVal: number | boolean | string,
  ):
    | { kind: "bool"; value: boolean }
    | { kind: "int"; value: number }
    | { kind: "float"; value: number }
    | { kind: "text"; value: string } {
    if (ctl.wireKind === "bool") return { kind: "bool", value: Boolean(nextVal) };
    if (ctl.wireKind === "text") return { kind: "text", value: String(nextVal) };
    const num = Number(nextVal);
    if (ctl.wireKind === "float") return { kind: "float", value: Number.isFinite(num) ? num : 0 };
    return { kind: "int", value: Number.isFinite(num) ? Math.round(num) : 0 };
  }

  async function pushCamStandardAuto(ctl: StyxStandardControl, _quiet = false): Promise<boolean> {
    if (!online || !styxTargetId) return false;
    const { name, label, unit } = ctl;
    const latest = camSets.begin(name);
    try {
      await call("board.action", {
        id: boardId,
        action: "styx.set_control",
        args: JSON.stringify({ camera: styxTargetId, name, value: { kind: "auto" } }),
      });
      const back = await readBackCamControls(styxTargetId, name);
      if (latest()) {
        camSets.say(
          name,
          back === undefined || back.auto
            ? null
            : `${label}: sent Auto, the camera holds ${String(back.held)}${unit ? ` ${unit}` : ""}`,
        );
      }
      return true;
    } catch (e) {
      if (latest()) camSetFailed(name, label, e);
      return false;
    } finally {
      camSets.end();
    }
  }

  async function pushCamStandardControl(
    ctl: StyxStandardControl,
    nextVal: number | boolean | string,
    _quiet = false,
  ): Promise<boolean> {
    if (!online || !styxTargetId) return false;
    const { name, label } = ctl;
    const latest = camSets.begin(name);
    try {
      const tagged = encodeCamStandardWireValue(ctl, nextVal);
      const camera = styxTargetId;
      await call("board.action", {
        id: boardId,
        action: "styx.set_control",
        args: JSON.stringify({ camera, name, value: tagged }),
      });
      const back = await readBackCamControls(camera, name);
      if (latest()) {
        // The control shows what the camera holds (read back above); a difference is said on the control.
        const held = back?.auto ? "Auto" : back?.held;
        camSets.say(
          name,
          held === undefined || sameCamValue(held, tagged.value)
            ? null
            : `${label}: sent ${camText(tagged.value, ctl.unit)}, the camera holds ${back?.auto ? "Auto" : camText(held, ctl.unit)}`,
        );
      }
      return true;
    } catch (e) {
      if (latest()) camSetFailed(name, label, e);
      return false;
    } finally {
      camSets.end();
    }
  }

  async function toggleCamStandardAuto(ctl: StyxStandardControl) {
    if (ctl.access === "ro") return;
    if (ctl.auto) {
      ctl.auto = false;
      const numVal = toFiniteNumber(ctl.value) ?? ctl.min ?? 0;
      ctl.value = numVal;
      await pushCamStandardControl(ctl, numVal);
    } else {
      ctl.auto = true;
      await pushCamStandardAuto(ctl);
    }
  }

  async function resetCamStandardControl(ctl: StyxStandardControl, quiet = false): Promise<boolean> {
    if (ctl.access === "ro") return false;
    if (ctl.defaultAuto === true) {
      ctl.auto = true;
      if (ctl.defaultValue !== undefined) ctl.value = ctl.defaultValue;
      return await pushCamStandardAuto(ctl, quiet);
    }
    if (ctl.defaultValue !== undefined) {
      ctl.auto = false;
      ctl.value = ctl.defaultValue;
      return await pushCamStandardControl(ctl, ctl.defaultValue, quiet);
    }
    return false;
  }

  /** A device control's value as the board holds it now (`styx.controls`); undefined when it does not say. */
  async function readBackCamDevice(camera: string, id: number): Promise<number | boolean | undefined> {
    try {
      const raw = await call<string>("board.action", {
        id: boardId,
        action: "styx.controls",
        args: JSON.stringify({ camera }),
      });
      const devices = tryParseJson(raw)?.device;
      const dev = Array.isArray(devices) ? devices.find((d: any) => Number(d?.id) === id) : undefined;
      const held = extractControlScalar(dev?.value);
      return typeof held === "string" ? undefined : held;
    } catch {
      return undefined;
    }
  }

  async function pushCamDeviceControl(
    ctl: StyxDeviceControl,
    nextVal: number | boolean,
    _quiet = false,
  ): Promise<boolean> {
    if (!online || !styxTargetId) return false;
    const key = `dev:${ctl.id}`;
    const latest = camSets.begin(key);
    try {
      const taggedValue =
        ctl.kind === "bool"
          ? { kind: "bool", value: Boolean(nextVal) }
          : { kind: "int", value: Math.round(Number(nextVal)) };
      await call("board.action", {
        id: boardId,
        action: "styx.set_control",
        args: JSON.stringify({ camera: styxTargetId, id: ctl.id, value: taggedValue }),
      });
      // Confirmed only by what the board reads back, not by the set being accepted.
      const held = await readBackCamDevice(styxTargetId, ctl.id);
      if (latest()) {
        if (held !== undefined) {
          camSets.confirm(key, { value: held, auto: false });
          const live = styxDeviceControls.find((d) => d.id === ctl.id);
          if (live) live.value = held;
        }
        camSets.say(key, null);
      }
      return true;
    } catch (e) {
      if (latest()) {
        const was = camSets.failed(key, ctl.name, e);
        const live = styxDeviceControls.find((d) => d.id === ctl.id);
        if (live && was) live.value = was.value as number | boolean | undefined;
      }
      return false;
    } finally {
      camSets.end();
    }
  }

  async function resetCamDeviceControl(dctl: StyxDeviceControl, quiet = false): Promise<boolean> {
    if (dctl.defaultValue === undefined) return false;
    dctl.value = dctl.defaultValue;
    return await pushCamDeviceControl(dctl, dctl.defaultValue, quiet);
  }

  async function resetAllCamIspDefaults() {
    if (!online || resettingAllIsp) return;
    resettingAllIsp = true;
    let count = 0;
    try {
      for (const ctl of ispStandardControls) {
        if (ctl.access === "ro") continue;
        if (ctl.defaultAuto !== undefined || ctl.defaultValue !== undefined) {
          if (await resetCamStandardControl(ctl, true)) count += 1;
        }
      }
      for (const dctl of ispDeviceControls) {
        if (dctl.defaultValue !== undefined) {
          if (await resetCamDeviceControl(dctl, true)) count += 1;
        }
      }
      notice =
        count > 0
          ? { tone: "ok", text: `Reset ${count} camera control${count === 1 ? "" : "s"} to defaults.` }
          : { tone: "info", text: "No camera controls with defaults to reset." };
    } finally {
      resettingAllIsp = false;
    }
  }

  async function switchCamMode(modeIdx: number) {
    const before = activeModeIndex;
    activeModeIndex = modeIdx;
    const chosen = styxModes.find((m) => m.index === modeIdx);
    if (!online || !chosen || !styxTargetId) return;
    try {
      await call("board.action", {
        id: boardId,
        action: "styx.switch_mode",
        args: JSON.stringify({
          camera: styxTargetId,
          width: chosen.width,
          height: chosen.height,
          fps_milli: chosen.max_fps_milli || undefined,
          format: chosen.format || undefined,
        }),
      });
      notice = { tone: "ok", text: `Switched ${styxTargetId} → ${chosen.label}` };
    } catch (e) {
      activeModeIndex = before;
      notice = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    }
  }

  /** Whether the board says this camera is recording (`styx.list`); null until it says. */
  async function readRecordingState(bid: string, target: string) {
    try {
      const raw = await call<string>("board.action", { id: bid, action: "styx.list" });
      if (bid !== boardId || target !== styxTargetId) return;
      const match: any = styxListEntries(JSON.parse(raw)).find((entry: any) => entry?.id === target) ?? null;
      recording = typeof match?.recording === "boolean" ? match.recording : null;
    } catch {
      if (bid === boardId && target === styxTargetId) recording = null;
    }
  }

  $effect(() => {
    const bid = boardId;
    const target = styxTargetId;
    recording = null;
    if (!bid || !online || !target) return;
    void readRecordingState(bid, target);
  });

  async function toggleCamRecord() {
    if (!online || !activeCamera || !isStyxTopic || !styxTargetId) return;
    try {
      const starting = recording !== true;
      await call("board.action", {
        id: boardId,
        action: starting ? "styx.record.start" : "styx.record.stop",
        args: JSON.stringify({ camera: styxTargetId }),
      });
      notice = {
        tone: "ok",
        text: starting ? `Recording ${styxTargetId} on board…` : "Recording stopped and saved on board.",
      };
      void readRecordingState(boardId, styxTargetId);
    } catch (e) {
      notice = { tone: "err", text: e instanceof Error ? e.message : String(e) };
    }
  }

  function selectCameraSource(camId: string) {
    selectedCamId = camId;
    paused = false;
    frozenSrc = null;
    camSrc = null;
    naturalRes = "";
    styxLoadedFor = "";
    previewStreamFailedFor = "";
    previewNonce += 1;
  }

  function captureImgToDataUrl(img: HTMLImageElement | null): string | null {
    if (!img || !img.complete || img.naturalWidth <= 0 || img.naturalHeight <= 0) return null;
    try {
      const c = document.createElement("canvas");
      c.width = img.naturalWidth;
      c.height = img.naturalHeight;
      const ctx = c.getContext("2d");
      if (!ctx) return null;
      ctx.drawImage(img, 0, 0);
      return c.toDataURL("image/jpeg", 0.92);
    } catch {
      return null;
    }
  }

  function togglePauseStream() {
    if (!activeCamera) return;
    if (!paused) {
      const current = activePreviewSrc;
      if (current && current.startsWith("data:")) {
        frozenSrc = current;
      } else {
        const snap = captureImgToDataUrl(camImgEl);
        if (snap) {
          frozenSrc = snap;
        } else {
          const cam = activeCamera;
          const bid = boardId;
          void call<{ mime?: string; data_base64?: string } | null>(
            "board.camera.frame",
            cam.kind === "http" ? { id: bid, url: cam.url } : { id: bid, topic: cam.topic, field: cam.field },
          )
            .then((res) => {
              if (paused && res?.data_base64) {
                frozenSrc = `data:${res.mime ?? "image/jpeg"};base64,${res.data_base64}`;
              }
            })
            .catch(() => {});
        }
      }
      paused = true;
    } else {
      frozenSrc = null;
      previewNonce += 1;
      paused = false;
    }
  }

  async function saveCameraSnapshot() {
    if (!activeCamera || savingSnapshot) return;
    savingSnapshot = true;
    const filename = `atlas-${(styxTargetId || activeCamera.name).replace(/[^A-Za-z0-9_-]+/g, "-")}-${Date.now()}.jpg`;
    const activeDataUrl =
      (paused ? frozenSrc : activePreviewSrc)?.startsWith("data:")
        ? (paused ? frozenSrc : activePreviewSrc)
        : captureImgToDataUrl(camImgEl);
    try {
      if (!IS_WEB_MODE) {
        const payload = activeDataUrl
          ? { filename, data_base64: activeDataUrl }
          : activeCamera.kind === "http"
            ? { filename, url: activeCamera.url }
            : { filename, board_id: boardId, topic: activeCamera.topic, field: activeCamera.field };
        const res = await call<{ path: string; display_path?: string; bytes: number }>(
          "camera.snapshot.save",
          payload,
        );
        notice = {
          tone: "ok",
          text: `Saved snapshot to ${res.display_path || res.path} (${(res.bytes / 1024).toFixed(1)} KB)`,
        };
      } else {
        let dataUrl = activeDataUrl;
        if (!dataUrl) {
          const frame = await call<{ mime?: string; data_base64?: string } | null>(
            "board.camera.frame",
            activeCamera.kind === "http"
              ? { id: boardId, url: activeCamera.url }
              : { id: boardId, topic: activeCamera.topic, field: activeCamera.field },
          );
          if (frame?.data_base64) {
            dataUrl = `data:${frame.mime ?? "image/jpeg"};base64,${frame.data_base64}`;
          }
        }
        if (!dataUrl) throw new Error("No camera frame available to save.");
        const resp = await fetch(dataUrl);
        const blob = await resp.blob();
        const blobUrl = URL.createObjectURL(blob);
        const a = document.createElement("a");
        a.href = blobUrl;
        a.download = filename;
        document.body.appendChild(a);
        a.click();
        a.remove();
        setTimeout(() => URL.revokeObjectURL(blobUrl), 4000);
        notice = { tone: "ok", text: `Downloaded snapshot ${filename}` };
      }
    } catch (e) {
      notice = { tone: "err", text: `Snapshot failed: ${e instanceof Error ? e.message : String(e)}` };
    } finally {
      savingSnapshot = false;
    }
  }

  // ── Live ML Output Summary Helpers (for right-hand panel) ───────────────────
  const ML_CLASS_PALETTE = [
    "#10b981",
    "#38bdf8",
    "#f59e0b",
    "#a855f7",
    "#e5484d",
    "#ec4899",
    "#14b8a6",
  ];
  function mlClassColor(id?: number, idx = 0): string {
    const k = typeof id === "number" && Number.isFinite(id) ? Math.abs(Math.round(id)) : idx;
    return ML_CLASS_PALETTE[k % ML_CLASS_PALETTE.length]!;
  }
  const liveMlTimingStages = $derived.by(() => {
    const t = liveMlPayload?.timing_us;
    if (!t || typeof t !== "object") return [];
    const pick = (a?: number, b?: number) =>
      typeof a === "number" && Number.isFinite(a) ? a : typeof b === "number" && Number.isFinite(b) ? b : null;
    const raw = [
      { key: "prep", label: "Prep", us: pick(t.prep, t.prep_us) },
      { key: "h2d", label: "H2D", us: pick(t.h2d, t.h2d_us) },
      { key: "infer", label: "Infer", us: pick(t.infer, t.infer_us) },
      { key: "d2h", label: "D2H", us: pick(t.d2h, t.d2h_us) },
      { key: "post", label: "Post", us: pick(t.post, t.post_us) },
    ];
    return raw
      .filter((s): s is { key: string; label: string; us: number } => s.us !== null && s.us >= 0)
      .map((s) => ({ key: s.key, label: s.label, ms: s.us / 1000 }));
  });
  // The board's NPU as Lemnos reports it, for an ML pipeline that may run on it (accelerator npu or auto): a chip
  // whose runs fail stays Degraded with how it failed, so the pipeline never reads Ready over a failing NPU.
  const mlAccelSetting = $derived(
    String(activePipe.nodes.flatMap((n) => n.params).find((p) => p.key === "accelerator")?.value ?? liveMlPayload?.accelerator ?? "auto")
      .trim()
      .toLowerCase(),
  );
  const mlNpu = $derived(isSelectedMlPipe && mlAccelSetting !== "cpu" ? npuStatus(hardware) : null);
  // The run's latest fault, while it runs: what failed, in the node's own words (12-10: "the NPU link to lemnosd
  // failed; retrying after a backoff", which no device state could show).
  const mlFault = $derived(isSelectedMlPipe && isActiveRunning ? (runFaultByPipe[activePipe.id] ?? null) : null);
  const liveMlAccelLabel = $derived.by(() => {
    const lo = (liveMlPayload?.accelerator ?? "").trim().toLowerCase();
    if (!lo) return "";
    if (lo.includes("coral") || lo.includes("edgetpu") || lo.includes("tpu")) return "CORAL TPU";
    if (lo.includes("rknn") || lo === "npu") return "NPU";
    if (lo.includes("neon") || lo.includes("simd") || lo.includes("xnnpack")) return "NEON";
    return lo.toUpperCase();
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
    if (!online || paused) return null;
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
    if (paused) return frozenSrc;
    if (usePipelinePreviewMjpeg && pipelinePreviewUrl) {
      return previewNonce > 0 ? `${pipelinePreviewUrl}&_t=${previewNonce}` : pipelinePreviewUrl;
    }
    // A result paired with its own frame shows on that frame (at most a second behind the newest).
    if (pairedFresh && pairedShot) return pairedShot.src;
    return camSrc;
  });

  const streamNeeded = $derived(!paused && (viewMode === "simple" || (viewMode === "graph" && showMiniPreview)));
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
    const stop = startCameraStream(bid, cam, (u) => {
      if (u.src) camSrc = u.src;
      streamFps = u.fps;
      streamLatencyMs = u.latencyMs ?? null;
      if (u.source && u.source.width > 0 && u.source.height > 0) {
        naturalRes = `${u.source.width}×${u.source.height}`;
      }
      camStatus = u.status;
      if (u.src && u.source) takeShot(u.source.timestampNs, u.src);
    });
    return () => {
      stop();
      // The stream is gone: its rate, latency and size go with it.
      streamFps = 0;
      streamLatencyMs = null;
      naturalRes = "";
      camStatus = "waiting";
    };
  });

  // ── Pipeline Mode Inspection (for Live Annotated SVG Overlay & Detections) ──
  /** The tag family the pipeline is set to; null when no node names one. */
  const activeTagFamily = $derived.by((): string | null => {
    for (const n of activePipe.nodes) {
      const fam = n.params.find((p) => p.key === "family");
      if (fam?.choice) return fam.choice;
    }
    return null;
  });

  const activeOverlayStyle = $derived.by(() => {
    for (const n of activePipe.nodes) {
      const st = n.params.find((p) => p.key === "overlay_style");
      if (st?.choice) return st.choice;
    }
    return "3D Axes + IDs";
  });

  const isDetectionsLive = $derived(isActiveRunning && liveBoardDetections !== null);

  const liveDetections = $derived.by((): LiveDetection[] => {
    if (!isActiveRunning || liveBoardDetections === null || liveDetectionsOf !== activePipe.id) return [];
    // While the preview names its frames, a result is drawn only on the frame it was found on.
    if (newestShotTs !== null && !usePipelinePreviewMjpeg && !pairedFresh) return [];
    return liveBoardDetections;
  });


  // The live output's rows: every tag seen since this pipeline started on this board, in id order. A row stays when a
  // frame lacks its tag (shown empty), so rows never move while results come and go.
  let outRowIds = $state<{ id: number; label: string }[]>([]);
  let outRowsFor = "";
  $effect(() => {
    const key = `${boardId}|${activePipe.id}|${isActiveRunning}`;
    const seen = liveDetections;
    untrack(() => {
      let rows = key === outRowsFor ? outRowIds : [];
      outRowsFor = key;
      const fresh = seen.filter((d) => !rows.some((r) => r.id === d.id));
      if (fresh.length > 0) rows = [...rows, ...fresh.map((d) => ({ id: d.id, label: d.label }))].sort((a, b) => a.id - b.id);
      if (rows !== outRowIds) outRowIds = rows;
    });
  });
  const outRows = $derived(outRowIds.map((r) => ({ ...r, det: liveDetections.find((d) => d.id === r.id) ?? null })));

  function selectPipelineById(nextId: string) {
    activePipeId = nextId;
    selectedCamId = "";
    const found = pipelines.find((p) => p.id === nextId);
    if (found) selectedNodeUid = found.nodes[1]?.uid ?? found.nodes[0]?.uid ?? "";
  }

  // ── Runtime Activate / Stop Pipeline (`board.pipeline.activate` / `.stop`) ─
  /** A start or stop asked of the board and not answered yet, on that pipeline's card. */
  let pipePending = $state<Record<string, "starting" | "stopping">>({});
  function setPending(pipeId: string, what: "starting" | "stopping" | null) {
    const { [pipeId]: _gone, ...rest } = pipePending;
    pipePending = what === null ? rest : { ...rest, [pipeId]: what };
  }

  // A pipeline is shown running or stopped only on the board's word: the request shows as pending on its card until
  // the board answers or the call fails; then the card shows what the board says it runs (`board.pipeline.list`), or
  // the refusal. Nothing is marked from the request alone (2026-12-09 coordinator ruling).
  async function togglePipelineRuntime(pipeId: string) {
    if (pipePending[pipeId]) return;
    const pipe = pipelines.find((p) => p.id === pipeId);
    if (!pipe) return;
    const stopping = runningPipeIds.includes(pipeId);
    const verb = stopping ? "Stop" : "Activate";
    if (!online) {
      pipeFault(pipeId, `${verb} not sent: the board is offline.`);
      return;
    }
    pipeFault(pipeId, null);
    setPending(pipeId, stopping ? "stopping" : "starting");
    try {
      let viaRuntime = false;
      if (daedalusRpcMissingFor !== boardId) {
        try {
          if (stopping) {
            await call("board.pipeline.stop", { id: boardId, name: pipe.id });
          } else {
            const cfg = extractPipelineRuntimeConfig(pipe);
            const mp = pipe.nodes.flatMap((n) => n.params).find((p) => p.key === "model_path")?.text;
            const lp = pipe.nodes.flatMap((n) => n.params).find((p) => p.key === "labels_path")?.text;
            await call("board.pipeline.activate", {
              id: boardId,
              name: pipe.id,
              ...cfg,
              ...(mp ? { model_path: mp } : {}),
              ...(lp ? { labels_path: lp } : {}),
              ...(runningPipeIds.length > 0 ? { additive: true } : {}),
            });
          }
          viaRuntime = true;
          hasLiveDaedalus = true;
        } catch (err) {
          if (!isRpcMissingError(err)) throw err;
          daedalusRpcMissingFor = boardId;
        }
      }
      if (viaRuntime) {
        // The board took it: what it runs now is what it says.
        await loadBoardPipelines(true);
      } else {
        // No pipeline runtime: the board's own action, if it has one; its answer is the board's word.
        const fallbackActions = actions.length > 0 ? actions : (boardView?.actions ?? []);
        const targetAction = fallbackActions.find((a) => {
          const n = a.name.toLowerCase();
          return stopping
            ? (n.includes("pipeline") || n.includes("daedalus")) && (n.includes("stop") || n.includes("disable"))
            : (n.includes("pipeline") || n.includes("daedalus")) && (n.includes("start") || n.includes("activate") || n.includes("select") || n.includes("load"));
        });
        if (!targetAction) throw new Error("this board has no pipeline runtime to ask");
        await call("board.action", { id: boardId, action: targetAction.name, args: [pipe.id] });
        runningPipeIds = stopping ? runningPipeIds.filter((id) => id !== pipeId) : [...new Set([...runningPipeIds, pipeId])];
      }
      if (runningPipeIds.includes(pipeId)) {
        activePipeId = pipeId;
        previewStreamFailedFor = "";
        previewNonce += 1;
        if (!/(?:ml-|yolo|classify|tflite)/i.test(pipe.id) && runningPipeIds.length === 1) liveMlPayload = null;
      } else {
        if (/(?:ml-|yolo|classify|tflite)/i.test(pipe.id)) liveMlPayload = null;
        if (activePipe.id === pipeId) {
          liveHeatmapByKey = null;
          liveHeatmapTotalUs = null;
        }
        if (runningPipeIds.length === 0) {
          liveBoardDetections = null;
          liveMlPayload = null;
        }
      }
      window.dispatchEvent(new CustomEvent("atlas:pipelines-changed", { detail: { boardId } }));
    } catch (err) {
      pipeFault(pipeId, `${verb} failed: ${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setPending(pipeId, null);
    }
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
    cloneDevicePipe = "";
    remotePipes = {};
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
    const prefix = `p${Date.now().toString(36).slice(-4)}`;
    let nodes: GraphNode[] = [];
    let edges: GraphEdge[] = [];
    let cameraIds: string[] = realCameras[0] ? [realCameras[0].id] : [];
    let fallbackName = `Pipeline ${pipelines.length + 1}`;
    let preferredId = "";

    if (newSource === "template") {
      const tpl = TEMPLATES.find((t) => t.id === newTemplate) ?? TEMPLATES[0]!;
      const built = buildTemplateGraph(prefix, newTemplate);
      nodes = built.nodes;
      edges = built.edges;
      cameraIds = built.cameraIds;
      fallbackName = tpl.name;
      preferredId = tpl.id;
    } else if (newSource === "blank") {
      nodes = [makeNode(`${prefix}1`, "styx.camera_source", 60, 120)];
      edges = [];
      fallbackName = `Blank Graph ${pipelines.length + 1}`;
    } else if (newSource === "clone-local" || newSource === "clone-device") {
      const fromDevice = newSource === "clone-device";
      const src = fromDevice
        ? selectedRemotePipe?.def
        : (pipelines.find((p) => p.id === cloneLocalId) ?? activePipe);
      if (!src) return;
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
      cameraIds = fromDevice ? (realCameras[0] ? [realCameras[0].id] : []) : [...snap.cameraIds];
      fallbackName = fromDevice
        ? `${snap.name} (${selectedRemoteDevice?.name ?? "device"})`
        : `${snap.name} Copy`;
    }

    const cleanName = newPipeName.trim() || fallbackName;
    const slug = newPipeName
      .trim()
      .toLowerCase()
      .replace(/[^a-z0-9_-]+/g, "-")
      .replace(/^-+|-+$/g, "");
    const baseId = slug || preferredId || `pipe-${Date.now()}`;
    let id = baseId;
    if (pipelines.some((p) => p.id === id)) {
      let n = 2;
      while (pipelines.some((p) => p.id === `${baseId}-${n}`)) n += 1;
      id = `${baseId}-${n}`;
    }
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

  function toggleCategory(cat: string) {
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
  {#if activeOverlayStyle !== "Crosshair Only" && liveFrameSize !== null}
    <TagOverlay detections={liveDetections} frame={liveFrameSize} {compact} />
  {/if}
{/snippet}

{#snippet paramEditor(node: GraphNode, param: CatalogParam)}
  {#if param.readonly}
    <div class="param-sel-row" data-param={param.key} data-param-readonly>
      <span class="param-sel-lbl">{param.label}</span>
      <span class="param-ro mono">{yesNo(param) ? (param.choice === "true" ? "On" : "Off") : (param.choice ?? (param.text === undefined ? undefined : param.text || "—") ?? (param.step < 1 ? param.value.toFixed(4).replace(/0+$/, "").replace(/\.$/, "") : String(param.value)))}</span>
    </div>
  {:else if yesNo(param)}
    <!-- A yes/no setting is a switch, as elsewhere in Atlas; it is sent as the board's word for it. -->
    {@const on = param.choice === "true"}
    <div class="param-sel-row param-sw-row" data-param={param.key} data-param-switch>
      <span class="param-sel-lbl">{param.label}</span>
      <button
        type="button"
        class="sw {on ? 'on' : ''}"
        role="switch"
        aria-checked={on}
        aria-label={param.label}
        onclick={() => {
          const val = on ? "false" : "true";
          param.choice = val;
          param.value = Math.max(0, param.options?.indexOf(val) ?? 0);
          schedulePipelinePatch(node, param, val, true);
        }}
      ></button>
    </div>
  {:else if param.options && param.options.length > 0}
    <label class="param-sel-row" data-param={param.key}>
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
  {:else if param.key === "model_path" || param.key === "labels_path"}
    {@const pathKey = `${activePipe.id}|${node.uid}|${param.key}`}
    {@const currentPath = param.text ?? ""}
    {@const choices = pathDropdownOptions(param.key, currentPath)}
    {@const isCustom = Boolean(customPathInputs[pathKey])}
    <div class="param-sel-row">
      <span class="param-sel-lbl">{param.key === "model_path" ? "Model" : "Labels"}</span>
      {#if !isCustom}
        <select
          class="sel param-sel mono"
          aria-label={param.label}
          title={currentPath || param.placeholder || param.label}
          value={currentPath}
          onchange={(e) => {
            const val = (e.currentTarget as HTMLSelectElement).value;
            if (val === "__custom__") {
              customPathInputs = { ...customPathInputs, [pathKey]: true };
              return;
            }
            void applyModelPathChange(node, param, val);
          }}
        >
          {#if choices.length === 0}
            <option value="">No board files found</option>
          {:else}
            {#each choices as opt (opt.path)}
              <option value={opt.path} title={opt.path}>{opt.label}</option>
            {/each}
          {/if}
          <option value="__custom__">Custom path…</option>
        </select>
      {:else}
        <div class="custom-path-row">
          <input
            class="inp mono param-sel"
            type="text"
            aria-label={param.label}
            placeholder={param.placeholder ?? "/data/models/…"}
            value={currentPath}
            onchange={(e) => {
              const val = (e.currentTarget as HTMLInputElement).value;
              void applyModelPathChange(node, param, val);
            }}
          />
          <button
            type="button"
            class="btn sm quiet"
            title="Choose from discovered board files"
            onclick={() => {
              const next = { ...customPathInputs };
              delete next[pathKey];
              customPathInputs = next;
            }}
          >
            List
          </button>
        </div>
      {/if}
    </div>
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
  {:else if param.unranged}
    <!-- A number with no range a slider can set: typed, within its declared limits, shown beside it. -->
    <label class="param-sel-row" data-param={param.key} data-param-number>
      <span class="param-sel-lbl">{param.label}</span>
      <span class="param-num-row">
      <input
        class="inp mono param-sel"
        type="number"
        aria-label={param.label}
        step={param.step}
        min={Number.isFinite(param.min) ? param.min : undefined}
        max={Number.isFinite(param.max) ? param.max : undefined}
        value={param.value}
        onchange={(e) => {
          const input = e.currentTarget as HTMLInputElement;
          let n = Number(input.value);
          if (input.value.trim() === "" || !Number.isFinite(n)) {
            input.value = String(param.value);
            return;
          }
          n = fitSetting(param, n);
          input.value = String(n);
          param.value = n;
          schedulePipelinePatch(node, param, n, false);
        }}
      />
      {#if Number.isFinite(param.min) || Number.isFinite(param.max)}
        <span class="faint mono param-limits" data-param-limits>{Number.isFinite(param.min) && Number.isFinite(param.max)
            ? `${param.min} – ${param.max}`
            : Number.isFinite(param.min)
              ? `≥ ${param.min}`
              : `≤ ${param.max}`}</span>
      {/if}
      </span>
    </label>
  {:else}
    <div data-param={param.key}>
      <StudioControl
        label={param.label}
        bind:value={param.value}
        min={param.min}
        max={param.max}
        step={param.step}
        decimals={param.step < 0.01 ? 4 : param.step < 1 ? 2 : 0}
        onchange={(v) => schedulePipelinePatch(node, param, v, false)}
      />
    </div>
  {/if}
{/snippet}

{#snippet renderCamStdControl(ctl: StyxStandardControl)}
  {@const resettable = canResetCamStandard(ctl)}
  {#if ctl.controlType === "enum" && ctl.options}
    <div class="cam-ctl-row">
      <label class="cam-ctl-sel-wrap">
        <span class="param-sel-lbl ell" title={ctl.range_text ? `${ctl.label} (${ctl.range_text})` : ctl.label}>{ctl.label}</span>
        <select
          class="sel mono cam-ctl-sel"
          aria-label={ctl.label}
          disabled={ctl.access === "ro"}
          value={ctl.value ?? ""}
          onchange={(e) => {
            const v = (e.currentTarget as HTMLSelectElement).value;
            ctl.value = v;
            ctl.auto = v.toLowerCase() === "auto";
            void pushCamStandardControl(ctl, v);
          }}
        >
          {#if ctl.value === undefined}
            <option value="" disabled>—</option>
          {/if}
          {#each ctl.options as opt (opt)}
            <option value={opt}>{opt}</option>
          {/each}
        </select>
      </label>
      {#if resettable}
        <button
          type="button"
          class="cam-rst-btn"
          title="Reset {ctl.label} to default"
          aria-label="Reset {ctl.label} to default"
          onclick={() => void resetCamStandardControl(ctl)}
        >↺</button>
      {/if}
    </div>
  {:else if ctl.controlType === "flag"}
    <div class="cam-ctl-row">
      <label class="cam-chk-lbl">
        <input
          type="checkbox"
          checked={ctl.value === true}
          disabled={ctl.access === "ro"}
          onchange={(e) => {
            const v = (e.currentTarget as HTMLInputElement).checked;
            ctl.value = v;
            void pushCamStandardControl(ctl, v);
          }}
        />
        {#if ctl.value === undefined}<span class="mono faint">—</span>{/if}
        <span class="ell">{ctl.label}</span>
      </label>
      {#if resettable}
        <button
          type="button"
          class="cam-rst-btn"
          title="Reset {ctl.label} to default"
          aria-label="Reset {ctl.label} to default"
          onclick={() => void resetCamStandardControl(ctl)}
        >↺</button>
      {/if}
    </div>
  {:else if ctl.controlType === "text"}
    <div class="cam-ctl-row">
      <label class="cam-ctl-sel-wrap">
        <span class="param-sel-lbl ell">{ctl.label}</span>
        <input
          class="inp mono cam-ctl-sel"
          disabled={ctl.access === "ro"}
          value={ctl.value ?? ""}
          placeholder="—"
          onchange={(e) => {
            const v = (e.currentTarget as HTMLInputElement).value;
            ctl.value = v;
            void pushCamStandardControl(ctl, v);
          }}
        />
      </label>
    </div>
  {:else if ctl.min === undefined || ctl.max === undefined}
    <!-- The board reported no range for it: the page says so and makes none up. -->
    <div class="cam-ctl-row" data-cam-no-range={ctl.name}>
      <label class="cam-ctl-sel-wrap">
        <span class="param-sel-lbl ell">{ctl.label}</span>
        <input
          class="inp mono cam-ctl-sel"
          inputmode="decimal"
          aria-label={ctl.label}
          disabled={ctl.access === "ro"}
          value={ctl.value ?? ""}
          placeholder="—"
          onchange={(e) => {
            const v = Number((e.currentTarget as HTMLInputElement).value);
            if (!Number.isFinite(v)) return;
            ctl.auto = false;
            ctl.value = v;
            void pushCamStandardControl(ctl, v);
          }}
        />
      </label>
      <span class="chip mono">no range from the board</span>
    </div>
  {:else}
    {@const shown = camShown(ctl.unit)}
    {@const safeNum = toFiniteNumber(ctl.value)}
    {@const safeMin = ctl.min / shown.scale}
    {@const safeMax = ctl.max / shown.scale}
    <div class="cam-ctl-range" class:is-auto={ctl.auto} data-cam-control={ctl.name}>
      {#if ctl.supportsAuto || resettable}
        <div class="cam-ctl-meta">
          {#if ctl.supportsAuto}
            <button
              type="button"
              class="cam-auto-pill mono"
              class:on={ctl.auto}
              disabled={ctl.access === "ro"}
              onclick={() => void toggleCamStandardAuto(ctl)}
            >
              {ctl.auto ? "Auto" : "Manual"}
            </button>
          {/if}
          <span class="sp"></span>
          {#if resettable}
            <button
              type="button"
              class="cam-rst-btn"
              title="Reset {ctl.label} to default"
              aria-label="Reset {ctl.label} to default"
              onclick={() => void resetCamStandardControl(ctl)}
            >↺</button>
          {/if}
        </div>
      {/if}
      <StudioControl
        label={ctl.label}
        value={safeNum === undefined || safeNum === null ? null : safeNum / shown.scale}
        min={safeMin}
        max={safeMax}
        step={ctl.step / shown.scale}
        decimals={shown.scale === 1 ? camDecimalsForStep(ctl.step) : 2}
        unit={shown.unit}
        disabled={ctl.access === "ro"}
        onchange={(v) => {
          // Sent in the camera's own unit (gain in thousandths: 1.5× is 1500).
          const own = shown.scale === 1 ? v : Math.round(v * shown.scale);
          ctl.auto = false;
          ctl.value = own;
          void pushCamStandardControl(ctl, own);
        }}
      />
    </div>
  {/if}
  {#if camSets.faults[ctl.name]}
    <div data-cam-fault={ctl.name}>
      <Notice tone="err" text={camSets.faults[ctl.name] ?? ""} style="margin:2px 0 4px" ondismiss={() => camSets.say(ctl.name, null)} />
    </div>
  {/if}
{/snippet}

{#snippet renderCamDevControl(dctl: StyxDeviceControl)}
  {@const resettable = canResetCamDevice(dctl)}
  {#if dctl.kind === "bool"}
    <div class="cam-ctl-row">
      <label class="cam-chk-lbl">
        <input
          type="checkbox"
          checked={dctl.value === true}
          onchange={(e) => {
            const v = (e.currentTarget as HTMLInputElement).checked;
            dctl.value = v;
            void pushCamDeviceControl(dctl, v);
          }}
        />
        {#if dctl.value === undefined}<span class="mono faint">—</span>{/if}
        <span class="ell">{dctl.name}</span>
      </label>
      {#if resettable}
        <button
          type="button"
          class="cam-rst-btn"
          title="Reset {dctl.name} to default"
          aria-label="Reset {dctl.name} to default"
          onclick={() => void resetCamDeviceControl(dctl)}
        >↺</button>
      {/if}
    </div>
  {:else if dctl.kind === "menu" && dctl.menu && dctl.menu.length > 0}
    <div class="cam-ctl-row">
      <label class="cam-ctl-sel-wrap">
        <span class="param-sel-lbl ell">{dctl.name}</span>
        <select
          class="sel mono cam-ctl-sel"
          value={toFiniteNumber(dctl.value) ?? ""}
          onchange={(e) => {
            const v = Number((e.currentTarget as HTMLSelectElement).value);
            dctl.value = v;
            void pushCamDeviceControl(dctl, v);
          }}
        >
          {#if toFiniteNumber(dctl.value) === undefined}
            <option value="" disabled>—</option>
          {/if}
          {#each dctl.menu as opt (opt.value)}
            <option value={opt.value}>{opt.label}</option>
          {/each}
        </select>
      </label>
    </div>
  {:else}
    {@const safeNum = toFiniteNumber(dctl.value)}
    {#if dctl.min !== undefined && dctl.max !== undefined}
      <StudioControl
        label={dctl.name}
        value={safeNum ?? null}
        min={dctl.min}
        max={dctl.max}
        step={dctl.step}
        decimals={0}
        onchange={(v) => {
          dctl.value = v;
          void pushCamDeviceControl(dctl, v);
        }}
      />
    {:else}
      <!-- No range from the board: a typed number. -->
      <div class="cam-ctl-row">
        <label class="cam-ctl-sel-wrap">
          <span class="param-sel-lbl ell">{dctl.name}</span>
          <input
            class="inp mono cam-ctl-sel"
            type="number"
            min={dctl.min}
            max={dctl.max}
            step={dctl.step}
            value={safeNum ?? ""}
            placeholder="—"
            onchange={(e) => {
              const v = Number((e.currentTarget as HTMLInputElement).value);
              if (!Number.isFinite(v)) return;
              dctl.value = v;
              void pushCamDeviceControl(dctl, v);
            }}
          />
        </label>
      </div>
    {/if}
  {/if}
  {#if camSets.faults[`dev:${dctl.id}`]}
    <div data-cam-fault={`dev:${dctl.id}`}>
      <Notice
        tone="err"
        text={camSets.faults[`dev:${dctl.id}`] ?? ""}
        style="margin:2px 0 4px"
        ondismiss={() => camSets.say(`dev:${dctl.id}`, null)}
      />
    </div>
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
          <span class="d-cnt mono">{pipelines.length || "—"}</span>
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
          {#if allCatalog.length > 0}
            <span class="d-cnt mono" data-node-count>{allCatalog.length}</span>
          {/if}
        </button>
      </div>

      {#if leftTab === "graphs"}
        <div class="drawer-body">
          <div class="graphs-subbar">
            <span class="faint ell" style="font-size:11px">
              {hasLiveDaedalus ? `Daedalus · ${boardName}` : "—"}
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
                      {#if nodeCount(pipe) !== null}
                        <span class="faint" data-pipe-nodes>{nodeCount(pipe)} nodes</span>
                      {/if}
                      <span class="cam-tag">{pipe.cameraIds.join(", ")}</span>
                      {#if pipePending[pipe.id]}
                        <span class="state-pill pending" data-pipe-pending={pipePending[pipe.id]}>
                          {pipePending[pipe.id] === "starting" ? "STARTING…" : "STOPPING…"}
                        </span>
                      {:else if isRunning}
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
                    disabled={!!pipePending[pipe.id]}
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

                {#if pipeFaults[pipe.id]}
                  <div data-pipe-fault={pipe.id}>
                    <Notice tone="err" text={pipeFaults[pipe.id] ?? ""} style="margin:0 8px 8px" ondismiss={() => pipeFault(pipe.id, null)} />
                  </div>
                {/if}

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
            {#if allCatalog.length === 0}
              <div class="sec-empty" data-node-library-empty>
                {online ? `${boardName} gives no node list.` : `${boardName} is not connected: the node list comes from the board.`}
              </div>
            {/if}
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
                          <span class="src-pill src-{item.source.toLowerCase()}" data-badge>{item.source}</span>
                        </div>
                        <div class="pal-desc">
                          {#each codeSpans(item.desc) as piece, at (at)}{#if piece.code}<code>{piece.text}</code>{:else}{piece.text}{/if}{/each}
                        </div>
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
    <!-- ONE clean 40 px single-row top bar (zero badge collisions, zero wrapping at 1024×680) -->
    <div class="ph pipe-ph">
      <div class="ph-left">
        <button
          type="button"
          class="btn sm quiet ph-icon-btn"
          title={showLeftPanel ? "Hide Graphs & Nodes drawer" : "Show Graphs & Nodes drawer"}
          aria-label={showLeftPanel ? "Hide Graphs & Nodes drawer" : "Show Graphs & Nodes drawer"}
          onclick={() => (showLeftPanel = !showLeftPanel)}
        >
          <Icon name={showLeftPanel ? "sidebarClose" : "sidebarOpen"} />
        </button>

        <span class="pipe-dot" style="background:{activePipe.color}"></span>
        <!-- Pipelines are picked in the left list only (one switcher); this names the one shown. -->
        <span class="pipe-picker ell" data-pipe-current title={activePipe.name}>{activePipe.name}</span>

      </div>

      <div class="ph-right">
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
            Simple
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
            Graph
          </button>
        </div>

        <button
          type="button"
          class="btn sm quiet"
          data-new-pipeline
          onclick={openNewPipelineModal}
        >
          <Icon name="plus" />New
        </button>
      </div>
    </div>

    <!-- Graph-Mode-Only Compact Toolbar (Simple mode has ZERO second row!) -->
    {#if viewMode === "graph"}
      <div class="graph-subbar">
        <!-- While the plan shown is edited, it is not what the board processes: its timing gives way to the edit's state. -->
        {#if !planEdited}
          <span class="chip {isHeatmapLive ? 'ok' : 'neu'} mono" title="The board's own step timings for one frame, summed" data-pipeline-processing>
            {totalMs !== null ? `processing ${totalMs.toFixed(1)} ms/frame` : "processing —"}
          </span>
        {/if}
        {#if planEdited}
          <span class="chip warn mono" data-plan-edited>edited · not applied</span>
          <button type="button" class="btn sm pri" data-plan-apply disabled={applying} onclick={applyPlan}>
            {applying ? "Applying…" : "Apply · restarts the pipeline"}
          </button>
        {:else if runDiffers[activePipe.id]}
          <span class="chip err mono" data-plan-differs>the board runs another plan than the one applied</span>
        {/if}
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
          class="btn sm {showHeatmap ? 'pri' : 'quiet'}"
          title="Toggle per-node execution timing heatmap"
          onclick={() => (showHeatmap = !showHeatmap)}
        >
          <Icon name="thermometer" />Heat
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
          data-graph-reset
          onclick={() => {
            zoom = 0.86;
            panX = 18;
            panY = 20;
            // An edited plan goes back to the board's.
            const plan = boardPlans[activePipe.id];
            if (plan && planEdited) {
              const back = clonePlan(plan);
              mutatePipe((p) => ({ ...p, nodes: back.nodes, edges: back.edges }));
              selectedNodeUid = back.nodes[1]?.uid ?? back.nodes[0]?.uid ?? "";
            }
          }}
        >
          Reset
        </button>
      </div>
    {/if}

    <!-- Page notices float over the top of the stage and take no layout space: nothing above the stage comes or goes. -->
    <div class="page-notice-anchor">
      {#if notice}
        <div class="page-notice" data-page-notice>
          <Notice tone={notice.tone} text={notice.text} ondismiss={() => (notice = null)} />
        </div>
      {/if}
    </div>

    {#if viewMode === "simple"}
      <!-- Unified Calm Cameras & Pipelines Simple View: Full-Height Video Canvas + ONE Right-Hand Panel -->
      <div
        class="simple-grid"
        class:expanded={previewExpanded}
        data-pipeline-simple-view
        style={!previewExpanded ? `grid-template-columns: minmax(0, 1fr) 5px ${simpleTuneWidth}px` : undefined}
      >
        <div class="simple-stage-col">
          <div class="simple-video" data-pipeline-preview data-pipeline-preview-pane>
            {#if activePreviewSrc}
              <img
                bind:this={camImgEl}
                class="simple-img"
                src={activePreviewSrc}
                alt="Live camera preview"
                onload={(e) => {
                  const img = e.currentTarget as HTMLImageElement;
                  if (img.naturalWidth > 0 && img.naturalHeight > 0) {
                    naturalRes = `${img.naturalWidth}×${img.naturalHeight}`;
                  }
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
                    {realCameras.length === 0
                      ? online && boardView?.cameras !== undefined
                        ? "No camera detected on this board"
                        : "—"
                      : `${activeCamera ? cameraTitle(activeCamera) : activePipe.cameraIds.join(" + ")} · awaiting video`}
                  </span>
                </div>
              </div>
            {/if}

            <!-- Subtle Geometric Overlays ONLY (zero giant opaque cards!) -->
            {#if showOverlay && tagsMatchActivePreview && liveDetections.length > 0}
              {@render annotatedOverlaySvg(false)}
            {/if}
            {#if showOverlay && mlMatchesActivePreview}
              <MlOverlay ml={liveMlPayload} camera={activeCamera} />
            {/if}
            {#if showOverlay && isSelectedDepthPipe && liveFeatures && featureFrame}
              <FeatureOverlay tracks={liveFeatures} frame={featureFrame} />
            {/if}
            {#if showOverlay && depthStreamLive}
              <div class="depth-tint-ov" aria-hidden="true"></div>
            {/if}

            {#if previewExpanded}
              <button
                type="button"
                class="stage-restore-btn"
                title="Show controls panel"
                onclick={() => (previewExpanded = false)}
              >
                <Icon name="sliders" />Controls
              </button>
            {/if}
          </div>
          <!-- The rates, under the picture: one fixed row, each chip always there and of one width, so nothing moves. -->
          <div class="stage-rates" data-stage-rates>
            <span class="chip mono rate-chip cam" class:warn={paused} class:ok={!paused && streamFps > 0} data-stream-fps>
              {paused ? "Paused" : streamFps > 0 ? `camera ${Math.round(streamFps)} fps` : "camera — fps"}
            </span>
            <span class="chip mono rate-chip res" class:ok={!paused && isDetectionsLive && resultRate !== null} data-result-rate>
              {!paused && isDetectionsLive && resultRate !== null ? `results ${Math.round(resultRate)}/s` : "results —/s"}
            </span>
            <span class="chip mono rate-chip lat" title="From capture on the board to this screen" data-stream-latency>
              {!paused && streamLatencyMs !== null ? `latency ${Math.round(streamLatencyMs)} ms` : "latency — ms"}
            </span>
            <span class="chip mono rate-chip size faint" data-stream-size>{naturalRes || "—"}</span>
          </div>
        </div>

        {#if !previewExpanded}
          <div
            class="split-bar-v"
            class:dragging={activeSplitDrag === "simple-v"}
            role="separator"
            aria-orientation="vertical"
            aria-label="Resize controls panel width"
            onpointerdown={(e) => startSplitDrag("simple-v", e)}
            onpointermove={moveSplitDrag}
            onpointerup={endSplitDrag}
            onpointercancel={endSplitDrag}
          >
            <span class="split-grip-v"></span>
          </div>

          <!-- ONE Calm Right-Hand Simple Panel (280–310 px, collapsible): Output · Pipeline · Camera -->
          <aside class="simple-tune" data-pipeline-simple-io data-cam-sets-pending={camSets.pending}>
            <div class="tune-head">
              <button
                type="button"
                class="btn sm quiet"
                data-stream-pause
                disabled={!activeCamera}
                title={paused ? "Resume live video" : "Freeze current frame"}
                onclick={togglePauseStream}
              >
                <Icon name={paused ? "play" : "pause"} />{paused ? "Resume" : "Pause"}
              </button>
              <button
                type="button"
                class="btn sm quiet"
                disabled={!activeCamera || savingSnapshot}
                title="Save camera snapshot"
                onclick={() => void saveCameraSnapshot()}
              >
                <Icon name="camera" />Snap
              </button>
              <button
                type="button"
                class="btn sm {showOverlay ? '' : 'quiet'}"
                title={showOverlay ? "Hide geometric overlays" : "Show geometric overlays"}
                onclick={() => (showOverlay = !showOverlay)}
              >
                <Icon name={showOverlay ? "eye" : "eyeOff"} />{showOverlay ? "Overlay" : "Raw"}
              </button>
              <span class="sp"></span>
              <button
                type="button"
                class="btn sm quiet ph-icon-btn"
                data-pipeline-popout
                title="Pop out camera preview"
                aria-label="Pop out preview"
                onclick={popoutPipelinePreview}
              >
                <Icon name="external" />
              </button>
              <button
                type="button"
                class="btn sm quiet ph-icon-btn"
                title="Collapse controls panel"
                aria-label="Collapse controls panel"
                onclick={() => (previewExpanded = true)}
              >
                <Icon name="maximize" />
              </button>
            </div>

            <div class="tune-scroll">
              <!-- 1. Compact Live Output Readout -->
              <section class="sec-card">
                <button
                  type="button"
                  class="sec-hdr"
                  aria-expanded={openSecOutput}
                  onclick={() => (openSecOutput = !openSecOutput)}
                >
                  <span class="sec-chev" class:open={openSecOutput}>▸</span>
                  <span class="sec-title">Live Output</span>
                  <span class="sp"></span>
                  <span class="sec-meta mono">
                    {#if isSelectedMlPipe}
                      {#if liveMlPayload?.classes?.length}
                        Top {Math.min(5, liveMlPayload.classes.length)}
                      {:else if liveMlPayload?.detections?.length}
                        {liveMlPayload.detections.length} obj
                      {:else}
                        {isActiveRunning ? "—" : "Idle"}
                      {/if}
                    {:else if isSelectedDepthPipe}
                      {isActiveRunning ? "Depth" : "Idle"}
                    {:else if liveBoardDetections === null}
                      —
                    {:else}
                      {liveDetections.length} {liveDetections.length === 1 ? "tag" : "tags"}
                    {/if}
                  </span>
                </button>

                {#if openSecOutput}
                  <div class="sec-body out-body">
                    <div class="out-fixed" data-live-output>
                    {#if isSelectedMlPipe}
                      {#if liveMlPayload?.classes && liveMlPayload.classes.length > 0}
                        <div class="ml-bar-list" data-ml-classes>
                          {#each liveMlPayload.classes.slice(0, 5) as cls, idx (idx)}
                            {@const pct = cls.confidence != null ? Math.max(0, Math.min(100, Math.round(cls.confidence * 100))) : null}
                            {@const clsName = cls.label ?? (cls.class_id != null ? `class ${cls.class_id}` : "—")}
                            <div class="ml-bar-row">
                              <span class="ml-bar-lbl ell" title={clsName}>
                                {clsName}
                              </span>
                              <div class="ml-bar-track">
                                <div
                                  class="ml-bar-fill"
                                  style="width:{pct ?? 0}%;background:{mlClassColor(cls.class_id, idx)}"
                                ></div>
                              </div>
                              <span class="ml-bar-pct mono">{pct === null ? "—" : `${pct}%`}</span>
                            </div>
                          {/each}
                        </div>
                      {:else if liveMlPayload?.detections && liveMlPayload.detections.length > 0}
                        <div class="out-det-list">
                          {#each liveMlPayload.detections.slice(0, 6) as d, idx (idx)}
                            <div class="out-det-row mono">
                              <span class="out-dot" style="background:{mlClassColor(d.class_id, idx)}"></span>
                              <span class="ell">{d.label ?? (d.class_id != null ? `class ${d.class_id}` : "—")}</span>
                              <span class="sp"></span>
                              <span class="ok-txt">{d.confidence != null ? `${Math.round(d.confidence * 100)}%` : "—"}</span>
                            </div>
                          {/each}
                        </div>
                      {:else}
                        <div class="sec-empty">
                          {isActiveRunning
                            ? "Waiting for live inference output…"
                            : "Start this pipeline to view live classifications or detections."}
                        </div>
                      {/if}
                    {:else if isSelectedDepthPipe}
                      <div class="sec-empty">
                        {#if depthStreamLive && depthSourceCamera}
                          Depth stream active on <b>{depthSourceCamera}</b>.
                        {:else}
                          —
                        {/if}
                      </div>
                      {#if onNavigate}
                        <button type="button" class="btn sm quiet" style="align-self:flex-start" onclick={() => onNavigate("depth3d")}>
                          <Icon name="cube" />Open 3D &amp; Depth →
                        </button>
                      {/if}
                    {:else if outRows.length > 0}
                      <div class="out-det-list">
                        {#each outRows as r (r.id)}
                          <div class="out-det-row mono" class:gone={!r.det} data-out-row={r.id}>
                            <b class="out-c-tag ell">{r.label}</b>
                            <span class="out-c-num faint">{fmtNum(r.det?.distM, 2, "m")}</span>
                            <span class="sp"></span>
                            <span class="out-c-num faint">{fmtNum(r.det?.yawDeg, 1, "°")}</span>
                            <span class="out-c-num ok-txt">{r.det?.margin != null ? `m:${r.det.margin.toFixed(0)}` : "—"}</span>
                          </div>
                        {/each}
                      </div>
                    {:else}
                      <div class="sec-empty">
                        {!isActiveRunning
                          ? "Start pipeline to stream live detections."
                          : liveBoardDetections === null
                            ? "—"
                            : "No targets currently in view."}
                      </div>
                    {/if}
                    </div>
                    <!-- Always one line, so the box below never moves. -->
                    {#if mlNpu || mlFault}
                      {@const tone = !mlNpu ? "neu" : mlNpu.state === "ready" ? "ok" : mlNpu.state === "absent" || mlNpu.state === "held" ? "neu" : mlNpu.state === "failed" ? "err" : "warn"}
                      <div class="ml-npu mono" data-ml-npu={mlNpu?.state ?? "unused"}>
                        {#if mlNpu}<span class="chip {tone}"><span class="dot {tone}"></span>NPU {mlNpu.word}</span>{/if}
                        {#if mlFault}
                          <span class="chip err" data-ml-fault={mlFault.consecutive}><span class="dot err"></span>Failing ×{mlFault.consecutive}</span>
                          <span class="why" data-ml-fault-reason>{mlFault.node ? `${mlFault.node}: ` : ""}{mlFault.reason}</span>
                        {:else if mlNpu?.reason}
                          <span class="why" data-ml-npu-reason>{mlNpu.reason}</span>
                        {/if}
                      </div>
                    {/if}
                    {#if isSelectedMlPipe && (liveMlAccelLabel || liveMlTimingStages.length > 0)}
                      <div class="ml-meta-foot out-foot mono" data-ml-timing>
                        {#if liveMlAccelLabel}
                          <span class="ml-accel-tag">{liveMlAccelLabel}</span>
                        {/if}
                        {#each liveMlTimingStages as st (st.key)}
                          <span>{st.label} {st.ms < 10 ? st.ms.toFixed(1) : Math.round(st.ms)}ms</span>
                        {/each}
                      </div>
                    {:else}
                      <div class="ml-meta-foot out-foot mono" data-pipeline-timing>
                        <span title="The board's own step timings for one frame, summed">{totalMs !== null ? `processing ${totalMs.toFixed(1)} ms/frame` : "processing —"}</span>
                      </div>
                    {/if}
                  </div>
                {/if}
              </section>

              <!-- 2. Active Pipeline Controls -->
              <section class="sec-card">
                <div class="sec-hdr-row">
                  <button
                    type="button"
                    class="sec-hdr"
                    style="flex:1"
                    aria-expanded={openSecPipeline}
                    onclick={() => (openSecPipeline = !openSecPipeline)}
                  >
                    <span class="sec-chev" class:open={openSecPipeline}>▸</span>
                    <span class="sec-title">Pipeline Controls</span>
                  </button>
                  <button
                    type="button"
                    class="btn sm quiet sec-hdr-act"
                    data-models-btn
                    title="Manage on-board AI models (/data/models)"
                    onclick={openModelsModal}
                  >
                    <Icon name="cube" />Models
                  </button>
                </div>

                {#if openSecPipeline}
                  <div class="sec-body">
                    {#if simpleParamSplit.primary.length > 0}
                      <div class="tune-params">
                        {#each simpleParamSplit.primary as item (`${item.node.uid}-${item.param.key}`)}
                          {@render paramEditor(item.node, item.param)}
                        {/each}
                      </div>
                    {:else}
                      <div class="sec-empty">No primary parameters exposed by this pipeline.</div>
                    {/if}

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
                {/if}
              </section>

              <!-- 3. Camera Controls (Merged from Cameras workspace) -->
              <section class="sec-card">
                <button
                  type="button"
                  class="sec-hdr"
                  aria-expanded={openSecCamera}
                  onclick={() => (openSecCamera = !openSecCamera)}
                >
                  <span class="sec-chev" class:open={openSecCamera}>▸</span>
                  <span class="sec-title">Camera Controls</span>
                  <span class="sp"></span>
                  <span class="sec-meta mono ell" style="max-width:110px">
                    {activeCamera ? cameraTitle(activeCamera) : "None"}
                  </span>
                </button>

                {#if openSecCamera}
                  <div class="sec-body">
                    {#if realCameras.length === 0}
                      <div class="sec-empty">No cameras detected on this board.</div>
                    {:else}
                      <label class="param-sel-row">
                        <span class="param-sel-lbl">Camera Source</span>
                        <select
                          class="sel param-sel mono"
                          aria-label="Camera source"
                          data-camera-select
                          value={activeCamera?.id ?? ""}
                          onchange={(e) => selectCameraSource((e.currentTarget as HTMLSelectElement).value)}
                        >
                          {#each realCameras as cam (cam.id)}
                            <option value={cam.id}>
                              {cam.id === activeCamera?.id && naturalRes ? `${cam.name} · ${naturalRes}` : cam.name}
                            </option>
                          {/each}
                        </select>
                      </label>

                      {#if styxModes.length > 0}
                        <label class="param-sel-row">
                          <span class="param-sel-lbl">Resolution &amp; Format</span>
                          <select
                            class="sel param-sel mono"
                            aria-label="Camera resolution and format"
                            value={activeModeIndex ?? ""}
                            onchange={(e) => void switchCamMode(Number((e.currentTarget as HTMLSelectElement).value))}
                          >
                            {#if activeModeIndex === null}
                              <option value="" disabled>—</option>
                            {/if}
                            {#each styxModes as m (m.index)}
                              <option value={m.index}>{m.label}</option>
                            {/each}
                          </select>
                        </label>
                      {/if}

                      {#if isStyxTopic}
                        <div class="cam-quick-row">
                          <button
                            type="button"
                            class="btn sm {recording ? 'danger' : 'quiet'}"
                            disabled={!online}
                            onclick={() => void toggleCamRecord()}
                          >
                            <Icon name={recording ? "stop" : "camera"} />{recording ? "Stop Rec" : "Record"}
                          </button>
                          {#if modifiedIspCount > 0}
                            <button
                              type="button"
                              class="btn sm quiet"
                              disabled={!online || resettingAllIsp}
                              onclick={() => void resetAllCamIspDefaults()}
                            >
                              Reset ISP ({modifiedIspCount})
                            </button>
                          {/if}
                        </div>
                      {/if}

                      {#if styxLoading}
                        <div class="sec-empty">Loading camera controls…</div>
                      {:else if primaryIspControls.length > 0 || secondaryIspControls.length > 0 || ispDeviceControls.length > 0}
                        {#if primaryIspControls.length > 0}
                          <div class="tune-params">
                            {#each primaryIspControls as ctl (ctl.name)}
                              {@render renderCamStdControl(ctl)}
                            {/each}
                          </div>
                        {/if}

                        {#if secondaryIspControls.length > 0 || ispDeviceControls.length > 0}
                          <!-- Open while the person keeps it open: a computed `open` closed it again at each read-back. -->
                          <details
                            class="adv-disclosure"
                            open={camMoreOpen ?? primaryIspControls.length === 0}
                            ontoggle={(e) => (camMoreOpen = (e.currentTarget as HTMLDetailsElement).open)}
                          >
                            <summary class="adv-summary">
                              <span>More camera settings ({secondaryIspControls.length + ispDeviceControls.length})</span>
                            </summary>
                            <div class="adv-body">
                              {#each secondaryIspControls as ctl (ctl.name)}
                                {@render renderCamStdControl(ctl)}
                              {/each}
                              {#each ispDeviceControls as dctl (dctl.id)}
                                {@render renderCamDevControl(dctl)}
                              {/each}
                            </div>
                          </details>
                        {/if}
                      {:else if !isStyxTopic && boardCameraActions.length === 0}
                        <div class="sec-empty">No hardware camera controls exposed for this source.</div>
                      {:else if styxControlsError !== null}
                        <div class="sec-empty">Could not read camera controls: {styxControlsError}</div>
                      {:else if !styxLoaded}
                        <div class="sec-empty">No adjustable sensor controls reported by camera.</div>
                      {/if}
                    {/if}
                  </div>
                {/if}
              </section>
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
            {#if activePipe.nodes.length === 0}
              <div class="faint mono" style="position:absolute;left:16px;top:14px;font-size:12px">
                {activePipe.id ? "Graph not reported by the board" : "—"}
              </div>
            {/if}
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
                      data-edge="{fn.name} → {tn.name}"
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
                      {#if isActiveRunning && !wiring && boardWires.has(wireKey(activePipe.nodes, ed))}
                        <path
                          class="wire-flow"
                          d={dPath}
                          fill="none"
                          stroke="#ffffff"
                          stroke-width="2.2"
                          stroke-linecap="round"
                        />
                      {/if}
                      {#if ed.inserted && ed.inserted.length > 0}
                        <!-- What the board's planner put on this wire (a copy between workers), by its own ids. -->
                        {@const text = ed.inserted.join(" · ")}
                        {@const w = text.length * 6.1 + 12}
                        <g class="wire-inserted" data-edge-inserted={text} transform="translate({(p1.x + p2.x) / 2} {(p1.y + p2.y) / 2})">
                          <rect x={-w / 2} y="-9" width={w} height="18" rx="3" />
                          <text x="0" y="4" text-anchor="middle">{text}</text>
                        </g>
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

              <!-- Draggable Graph Node Cards -->
              {#each activePipe.nodes as node (node.uid)}
                {@const isSel = node.uid === selectedNodeUid}
                {@const isWireSource = wiring?.fromNode === node.uid}
                {@const hasCompat = wiring ? nodeHasCompatibleInput(node, wiring.fromNode, wiring.type) : true}
                {@const t = timingByUid.get(node.uid)}
                {@const pct = t && totalUs !== null && totalUs > 0 ? Math.round((t.avg / totalUs) * 100) : 0}
                {@const heat = heatMeta(pct)}
                {@const catCol = CATEGORY_COLOR[node.category] ?? "#64748b"}
                <div
                  class="g-node"
                  class:selected={isSel}
                  class:heat-on={showHeatmap}
                  class:wire-dim={Boolean(wiring && !isWireSource && !hasCompat)}
                  style="left:{node.x}px; top:{node.y}px; width:{NODE_W}px; {showHeatmap && t && !isSel ? `border-color:${heat.color};box-shadow:0 0 0 1px ${heat.color}66, 0 10px 24px rgba(0,0,0,0.48);` : ''}"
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
                    style="border-top:3px solid {showHeatmap && t ? heat.color : catCol}; {showHeatmap && t ? `background:${heat.bg};` : ''}"
                  >
                    {#if badgeOf(node.catalogId)}
                      <span class="src-pill src-{badgeOf(node.catalogId)!.toLowerCase()}" data-badge>{badgeOf(node.catalogId)}</span>
                    {/if}
                    <b class="ell">{node.name}</b>
                    <span class="ms-pill mono">{t ? `${(t.avg / 1000).toFixed(2)}ms` : "—"}</span>
                  </div>

                  <div class="node-heat-strip mono" class:open={showHeatmap} aria-hidden={!showHeatmap}>
                    <div class="heat-bar-row">
                      <div class="heat-track">
                        <div class="heat-fill" style="width:{Math.min(100, pct)}%;background:{heat.color}"></div>
                      </div>
                      <span style="color:{heat.color};font-weight:700">{t ? `${pct}%` : "—"}</span>
                    </div>
                    <div class="heat-stats">
                      <span>a:{t?.avg ?? "—"}</span>
                      <span>p50:{t?.p50 ?? "—"}</span>
                      <span>p90:{t?.p90 ?? "—"}</span>
                      <span>p99:{t?.p99 ?? "—"}</span>
                      <span>max:{t?.max ?? "—"}</span>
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
                        value={nodeStringParam(node, "camera", liveCameraOptions[0]?.id ?? "")}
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
                          value={nodeStringParam(node, "left_camera", liveCameraOptions[0]?.id ?? "")}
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
                          value={nodeStringParam(node, "right_camera", liveCameraOptions[1]?.id ?? liveCameraOptions[0]?.id ?? "")}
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
                        value={nodeStringParam(node, "resource", liveSensorOptions[0]?.id ?? "")}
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
              <span class="faint">Total {totalUs !== null ? `${totalUs} µs` : "—"}</span>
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
                  {@const t = timingByUid.get(n.uid)}
                  {@const pct = t && totalUs !== null && totalUs > 0 ? Math.round((t.avg / totalUs) * 100) : 0}
                  <rect
                    x={n.x}
                    y={n.y}
                    width={NODE_W}
                    height="96"
                    rx="14"
                    fill={n.uid === selectedNodeUid ? "#e5484d" : showHeatmap && t ? heatMeta(pct).color : "#64748b"}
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
            {@const displayFps = camStatus === "live" && streamFps > 0 ? `${streamFps} fps` : "— fps"}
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
                  · {liveDetections.length} {liveDetections.length === 1 ? "tag" : "tags"} · {displayFps}{resultRateText ? ` · ${resultRateText}` : ""}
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
                    {camStatus === "live" && streamFps > 0 ? `camera ${streamFps} fps` : "camera — fps"}{resultRateText ? ` · ${resultRateText}` : ""}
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
                    {#if showOverlay && isSelectedDepthPipe && liveFeatures && featureFrame}
                      <FeatureOverlay tracks={liveFeatures} frame={featureFrame} compact={!previewExpanded && floatW < 460} />
                    {/if}
                  </div>

                  {#if previewExpanded || floatW >= 500}
                    <div class="float-prev-dets mono">
                      <div class="dock-det-hdr">
                        <span>Detections ({liveDetections.length})</span>
                        <span class="faint">{activeTagFamily ?? "—"}</span>
                      </div>
                      {#if liveDetections.length === 0}
                        <div class="faint" style="font-size:10.5px;padding:6px 0">{liveBoardDetections === null ? "—" : "No targets in view"}</div>
                      {:else}
                        <div class="dock-det-list">
                          {#each liveDetections as d (d.id)}
                            <div class="dock-det-item">
                              <div class="dock-det-top">
                                <b>{d.label}</b>
                                <span class="ok-txt">{fmtNum(d.distM, 2, " m")} · {fmtNum(d.yawDeg, 1, "°")}</span>
                              </div>
                              <div class="faint" style="font-size:9.5px">
                                xyz ({fmtNum(d.poseX, 2)}, {fmtNum(d.poseY, 2)}, {fmtNum(d.poseZ, 2)}) · {d.hamming !== undefined ? `h:${d.hamming} ` : ""}m:{fmtNum(d.margin, 0)}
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
              {@const t = timingByUid.get(selectedNode.uid)}
              {@const pct = t && totalUs !== null && totalUs > 0 ? Math.round((t.avg / totalUs) * 100) : 0}
              {@const heat = heatMeta(pct)}
              <div class="insp-head">
                <div style="flex:1;min-width:0">
                  <div style="display:flex;align-items:center;gap:5px;min-width:0;overflow:hidden">
                    {#if badgeOf(selectedNode.catalogId)}
                      <span class="src-pill src-{badgeOf(selectedNode.catalogId)!.toLowerCase()}" style="flex:none" data-badge>{badgeOf(selectedNode.catalogId)}</span>
                    {/if}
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
                    <span class="mono" style="font-size:10.5px;font-weight:700;color:{heat.color}">{t ? `${pct}% of frame` : "—"}</span>
                  </div>
                  <div class="heat-track" style="margin:4px 0 6px">
                    <div class="heat-fill" style="width:{Math.min(100, pct)}%;background:{heat.color}"></div>
                  </div>
                  <div class="timing-grid mono">
                    <div><span class="faint">avg</span><b>{t?.avg ?? "—"}</b></div>
                    <div><span class="faint">p50</span><b>{t?.p50 ?? "—"}</b></div>
                    <div><span class="faint">p90</span><b>{t?.p90 ?? "—"}</b></div>
                    <div><span class="faint">p99</span><b>{t?.p99 ?? "—"}</b></div>
                    <div><span class="faint">max</span><b>{t?.max ?? "—"}</b></div>
                  </div>
                </div>

                {#if isSingleCamNode(selectedNode.catalogId)}
                  <label class="param-sel-row">
                    <span class="param-sel-lbl">Camera Source</span>
                    <select
                      class="sel param-sel mono"
                      aria-label="Inspector camera source"
                      value={nodeStringParam(selectedNode, "camera", liveCameraOptions[0]?.id ?? "")}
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
                      value={nodeStringParam(selectedNode, "left_camera", liveCameraOptions[0]?.id ?? "")}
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
                      value={nodeStringParam(selectedNode, "right_camera", liveCameraOptions[1]?.id ?? liveCameraOptions[0]?.id ?? "")}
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
                      value={nodeStringParam(selectedNode, "resource", liveSensorOptions[0]?.id ?? "")}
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
                  {#if selectedNode.params.some((p) => p.readonly)}
                    <div class="faint" style="font-size:11px;padding:4px 0" data-readonly-hint>Edit the graph and Apply to change.</div>
                  {/if}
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
            accept=".rknn,.tflite,.onnx,.txt,.labels,.json"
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
            No AI models stored in <code>/data/models</code> yet. Click <b>Upload Model / Labels</b> above to deploy a model.
          </div>
        {:else}
          {#each boardModels as entry (entry.name)}
            <div class="model-row" data-model-row={entry.name}>
              <div class="model-meta">
                <div class="model-name mono">
                  <span class="chip {entry.kind === 'rknn' || entry.kind === 'tflite' || entry.kind === 'onnx' ? 'acc' : 'neu'} mono" style="font-size:10px;padding:1px 5px">{entry.kind}</span>
                  <span class="ell">{entry.name}</span>
                </div>
                <div class="faint mono" style="font-size:11px">{entry.path} · {entry.size_bytes > 0 ? formatModelBytes(entry.size_bytes) : "—"}</div>
              </div>
              <div class="model-acts">
                {#if entry.kind === "rknn" || entry.kind === "tflite" || entry.kind === "onnx"}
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
                    {[
                      nodeCount(pipe) !== null ? `${nodeCount(pipe)} nodes` : "",
                      pipe.edges.length > 0 ? `${pipe.edges.length} wires` : "",
                      pipe.cameraIds.join(", "),
                    ]
                      .filter(Boolean)
                      .join(" · ")}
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
                    {#each selectedRemoteRows as rp (rp.id)}
                      <button
                        type="button"
                        class="clone-row"
                        class:on={cloneDevicePipe === rp.id}
                        onclick={() => (cloneDevicePipe = rp.id)}
                      >
                        <div style="min-width:0;flex:1;text-align:left">
                          <b>{rp.name}</b>
                          <div class="faint mono" style="font-size:10px">{rp.def.nodes.length > 0 ? `${rp.def.nodes.length} nodes` : "graph not reported"}</div>
                        </div>
                        <span class="state-pill {rp.running ? 'running' : 'stored'}">{rp.running ? "ACTIVE" : "Stored"}</span>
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
          disabled={newSource === "clone-device" && (selectedRemotePipe === null || selectedRemotePipe.def.nodes.length === 0)}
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
  .state-pill.pending {
    background: var(--warn-bg);
    color: var(--warn-fg);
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
  .pal-desc code {
    font-family: var(--font-code);
    font-size: 10px;
    color: var(--fg);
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

  /* ── Main Header (ONE clean 40 px single-row top bar) ── */
  .pipe-main {
    display: flex;
    flex-direction: column;
    overflow: hidden;
    min-height: 0;
    min-width: 0;
  }
  .pipe-ph {
    flex: none;
    height: 40px;
    min-height: 40px;
    padding: 0 10px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: nowrap;
    gap: 8px;
    position: relative;
    z-index: 16;
  }
  .ph-left {
    min-width: 0;
    flex: 1;
    display: flex;
    align-items: center;
    gap: 6px;
    overflow: visible;
  }
  .ph-right {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .ph-icon-btn {
    padding: 0 6px;
    flex-shrink: 0;
  }
  .pipe-dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    flex-shrink: 0;
  }
  .pipe-picker {
    min-width: 0;
    max-width: 220px;
    flex: 0 1 auto;
    font-weight: 600;
    font-size: 12px;
    text-overflow: ellipsis;
    white-space: nowrap;
    overflow: hidden;
  }
  .live-dot-sm {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--ok-fg);
    flex-shrink: 0;
  }
  .page-notice-anchor {
    position: relative;
    height: 0;
    z-index: 30;
  }
  .page-notice {
    position: absolute;
    top: 6px;
    left: 10px;
    right: 10px;
  }
  .mode-seg {
    display: inline-flex;
    gap: 2px;
    padding: 2px;
    border-radius: var(--r);
    background: var(--bg);
    border: 1px solid var(--hairline);
    flex-shrink: 0;
  }
  .graph-subbar {
    flex: none;
    height: 32px;
    padding: 0 10px;
    display: flex;
    align-items: center;
    gap: 5px;
    border-bottom: 1px solid var(--hairline);
    background: var(--inset);
    overflow-x: auto;
    scrollbar-width: none;
  }
  .graph-subbar::-webkit-scrollbar {
    display: none;
  }

  /* ── Simple View & Clean Unobstructed Stage ── */
  .simple-grid {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(0, 1fr) 5px 296px;
    grid-template-rows: minmax(0, 1fr);
    overflow: hidden;
  }
  .simple-grid.expanded {
    grid-template-columns: minmax(0, 1fr);
  }
  @media (max-width: 820px) {
    .simple-grid {
      grid-template-columns: minmax(0, 1fr) !important;
      overflow-y: auto;
    }
    .split-bar-v {
      display: none;
    }
    .simple-stage-col {
      min-height: 240px;
      border-bottom: 1px solid var(--hairline);
    }
  }
  .simple-stage-col {
    display: flex;
    flex-direction: column;
    min-height: 0;
    min-width: 0;
  }
  .simple-video {
    position: relative;
    flex: 1;
    min-height: 0;
    background: #06080c;
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    contain: layout style paint;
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
    align-items: center;
    justify-content: center;
  }
  .stage-grid-bg {
    position: absolute;
    inset: 0;
    background-color: #070a10;
    background-image:
      linear-gradient(to right, rgba(255, 255, 255, 0.035) 1px, transparent 1px),
      linear-gradient(to bottom, rgba(255, 255, 255, 0.035) 1px, transparent 1px);
    background-size: 32px 32px;
  }
  .stage-hint {
    position: relative;
    z-index: 1;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 11.5px;
    padding: 5px 12px;
    border-radius: 999px;
    background: rgba(11, 15, 22, 0.78);
    border: 1px solid rgba(255, 255, 255, 0.1);
  }
  .depth-tint-ov {
    position: absolute;
    inset: 0;
    pointer-events: none;
    z-index: 2;
    background: radial-gradient(circle at 50% 50%, rgba(6, 182, 212, 0.06) 0%, rgba(14, 116, 144, 0.18) 100%);
    box-shadow: inset 0 0 0 1px rgba(56, 189, 248, 0.28);
  }
  .stage-rates {
    flex: none;
    display: flex;
    align-items: center;
    gap: 4px;
    height: 26px;
    padding: 0 6px;
    border-top: 1px solid var(--hairline);
    overflow: hidden;
  }
  .rate-chip {
    border-radius: 2px;
    justify-content: center;
    font-variant-numeric: tabular-nums;
  }
  .rate-chip.cam {
    width: 15ch;
  }
  .rate-chip.res {
    width: 14ch;
  }
  .rate-chip.lat {
    width: 15ch;
  }
  .rate-chip.size {
    width: 11ch;
  }
  .stage-restore-btn {
    position: absolute;
    right: 10px;
    bottom: 10px;
    z-index: 9;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 28px;
    padding: 0 10px;
    border-radius: 999px;
    border: 1px solid rgba(255, 255, 255, 0.18);
    background: rgba(11, 15, 22, 0.84);
    color: #f8fafc;
    font-size: 11.5px;
    font-weight: 600;
    cursor: pointer;
    backdrop-filter: blur(8px);
  }
  .stage-restore-btn:hover {
    border-color: var(--accent);
    background: rgba(18, 24, 36, 0.94);
  }

  /* Pointer-Captured Vertical Splitter */
  .split-bar-v {
    width: 5px;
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
    width: 2px;
    height: 36px;
    border-radius: 999px;
    background: var(--glass-border-strong);
  }
  .split-bar-v:hover .split-grip-v,
  .split-bar-v.dragging .split-grip-v {
    background: var(--accent);
  }

  .ok-txt {
    color: var(--ok-fg);
  }

  /* ── Calm Right-Hand Simple Panel (280–310 px) ── */
  .simple-tune {
    display: flex;
    flex-direction: column;
    min-height: 0;
    min-width: 0;
    overflow: hidden;
    background: var(--inset);
    contain: layout style paint;
  }
  .tune-head {
    flex: none;
    height: 36px;
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 0 8px;
    border-bottom: 1px solid var(--hairline);
  }
  .tune-scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    overflow-x: hidden;
    overscroll-behavior: contain;
    padding: 8px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .sec-card {
    flex: none;
    border-radius: var(--r);
    border: 1px solid var(--hairline);
    background: var(--glass);
    overflow: hidden;
  }
  .sec-hdr-row {
    display: flex;
    align-items: center;
    padding-right: 6px;
  }
  .sec-hdr {
    width: 100%;
    height: 32px;
    padding: 0 9px;
    border: 0;
    background: transparent;
    color: var(--fg);
    font: inherit;
    font-size: 11.5px;
    font-weight: 600;
    display: flex;
    align-items: center;
    gap: 6px;
    cursor: pointer;
    text-align: left;
    min-width: 0;
  }
  .sec-hdr:hover {
    background: var(--glass-hover);
  }
  .sec-hdr-act {
    flex-shrink: 0;
  }
  .sec-chev {
    font-size: 10px;
    color: var(--fg-faint);
    transition: transform 120ms ease;
    flex-shrink: 0;
  }
  .sec-chev.open {
    transform: rotate(90deg);
  }
  .sec-title {
    white-space: nowrap;
  }
  .sec-meta {
    font-size: 10px;
    color: var(--fg-muted);
    white-space: nowrap;
  }
  .sec-body {
    padding: 8px 9px 10px;
    border-top: 1px solid var(--hairline);
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .sec-empty {
    font-size: 11px;
    line-height: 1.4;
    color: var(--fg-faint);
  }
  .ml-bar-list {
    display: flex;
    flex-direction: column;
    gap: 5px;
  }
  .ml-bar-row {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 56px 32px;
    align-items: center;
    gap: 6px;
    font-size: 11px;
  }
  .ml-bar-lbl {
    color: var(--fg);
    font-weight: 500;
  }
  .ml-bar-track {
    height: 5px;
    border-radius: 99px;
    background: var(--inset);
    overflow: hidden;
  }
  .ml-bar-fill {
    height: 100%;
    border-radius: 99px;
  }
  .ml-bar-pct {
    text-align: right;
    font-size: 10.5px;
    color: var(--fg-muted);
  }
  .ml-meta-foot {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 8px;
    padding-top: 6px;
    border-top: 1px solid var(--hairline);
    font-size: 10px;
    color: var(--fg-faint);
  }
  /* The chips, then the reason on a line of its own: the panel is narrow and the reason is what says what failed. Its
     height is kept whether or not there is a reason, so a fault coming or going never moves the box below. */
  .ml-npu {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    align-content: flex-start;
    gap: 4px 8px;
    min-width: 0;
    min-height: 56px;
    padding-top: 6px;
    border-top: 1px solid var(--hairline);
    font-size: 10px;
    color: var(--fg-faint);
  }
  .ml-npu .chip {
    flex: none;
  }
  .ml-npu .why {
    flex: 1 0 100%;
    min-width: 0;
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    overflow: hidden;
    white-space: normal;
    line-height: 1.3;
  }
  .ml-accel-tag {
    padding: 1px 5px;
    border-radius: 4px;
    font-size: 9.5px;
    font-weight: 700;
    background: var(--ok-bg);
    color: var(--ok-fg);
  }
  .out-det-list {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  /* The live output's box: one height whatever it shows, its own scroll. */
  .out-fixed {
    height: 150px;
    overflow-y: auto;
    overscroll-behavior: contain;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .out-foot {
    flex-wrap: nowrap;
    height: 22px;
    overflow: hidden;
    white-space: nowrap;
  }
  .out-c-tag {
    width: 9ch;
    flex: none;
  }
  .out-c-num {
    flex: none;
    width: 7ch;
    text-align: right;
    font-variant-numeric: tabular-nums;
  }
  .out-det-row.gone {
    opacity: 0.45;
  }
  .out-det-row {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 11px;
    padding: 3px 6px;
    border-radius: var(--r-sm);
    background: var(--inset);
  }
  .out-dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    flex-shrink: 0;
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
    min-width: 0;
  }
  .param-sw-row {
    flex-direction: row;
    align-items: center;
    justify-content: space-between;
  }
  .param-num-row {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .param-limits {
    flex: none;
    font-size: 11px;
  }
  .param-ro {
    font-size: 12px;
    color: var(--fg);
    padding: 3px 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .custom-path-row {
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .cam-quick-row {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 5px;
  }
  .cam-ctl-row {
    display: flex;
    align-items: flex-end;
    gap: 5px;
  }
  .cam-ctl-sel-wrap {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .cam-ctl-sel {
    width: 100%;
    min-width: 0;
  }
  .cam-chk-lbl {
    flex: 1;
    min-width: 0;
    display: inline-flex;
    align-items: center;
    gap: 7px;
    font-size: 11.5px;
    color: var(--fg);
    cursor: pointer;
  }
  .cam-ctl-range {
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .cam-ctl-range.is-auto {
    opacity: 0.85;
  }
  .cam-ctl-meta {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .cam-auto-pill {
    height: 18px;
    padding: 0 6px;
    border-radius: 999px;
    border: 1px solid var(--hairline);
    background: var(--inset);
    color: var(--fg-muted);
    font-size: 9.5px;
    font-weight: 600;
    cursor: pointer;
  }
  .cam-auto-pill.on {
    background: var(--ok-bg);
    color: var(--ok-fg);
    border-color: rgba(16, 185, 129, 0.38);
  }
  .cam-rst-btn {
    width: 22px;
    height: 22px;
    border: 1px solid var(--hairline);
    border-radius: var(--r-sm);
    background: var(--inset);
    color: var(--fg-muted);
    font-size: 12px;
    line-height: 1;
    cursor: pointer;
    flex-shrink: 0;
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }
  .cam-rst-btn:hover {
    color: var(--fg);
    border-color: var(--glass-border-strong);
  }
  .adv-disclosure {
    border: 1px solid var(--hairline);
    border-radius: var(--r);
    background: var(--inset);
    overflow: hidden;
  }
  .adv-summary {
    padding: 6px 9px;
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
    padding: 8px 9px 9px;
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
  .src-helios {
    background: rgba(20, 184, 166, 0.14);
    color: var(--series-7);
    border: 1px solid rgba(20, 184, 166, 0.4);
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
  .wire-inserted {
    pointer-events: none;
  }
  .wire-inserted rect {
    fill: var(--bg);
    stroke: var(--glass-border);
  }
  .wire-inserted text {
    font: 10px var(--font-code);
    fill: var(--fg-muted);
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
