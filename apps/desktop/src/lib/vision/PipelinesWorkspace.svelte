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
  import { CamSets, type Confirmed } from "./camControlSets.svelte";
  import {
    applyStyxReadBack,
    encodeStyxWireValue,
    isSegmentedStyxControl,
    parseStyxStandardControls,
    seedManualRangeValue,
    styxOptionLabel,
    type StyxStandardControl,
  } from "./styxControls";
  import StudioControl from "../ui/StudioControl.svelte";
  import HelpTip from "../ui/HelpTip.svelte";
  import type { ResultTab } from "./ActivePipelinesBar.svelte";
  import MlOverlay, { hasLiveMlContent, type MlPayload } from "./MlOverlay.svelte";
  import FeatureOverlay from "./FeatureOverlay.svelte";
  import TagOverlay from "./TagOverlay.svelte";
  import OrionTopicCombobox, { type OrionComboOption } from "./OrionTopicCombobox.svelte";
  import {
    DEFAULT_BOARD_TAG_MAP_PRESETS,
    TAG_MAP_CHANGED_EVENT,
    fetchBoardTagMap,
    setBoardTagMap,
    type BoardTagMapState,
  } from "./tagMapSync";
  import { parseDetectionsResponse, tryParseJson, type LiveDetection } from "./tagOverlay";
  import { FeatureTracks, featuresOf, type FeatureTrack } from "./featureTracks";
  import { call } from "../api/client";
  import { IS_WEB_MODE } from "../api/mode";
  import { inventory, topic } from "../stores/app.svelte";
  import { followBoardTopic } from "../api/live";
  import { camerasMatch } from "./cameraMatch";
  import { extractStreamMetrics, tagCamera } from "./cameraResults";
  import type { BoardAction, BoardCamera, BoardDevice, BoardView } from "../board/types";
  import { cameraTitle } from "../board/types";
  import {
    cameraMatchesTarget,
    fetchLoopbackStreamStats,
    filterLiveCameras,
    filterRealCameras,
    findMatchingCamera,
    isReplayCamera,
    isStereoCameraCandidate,
    openPopoutStream,
    releaseMjpegImg,
    resolveMjpegUrl,
    resolveStyxCameraId,
    sensorFpsFromStyxEntry,
    startCameraStream,
    startSyncedMjpegStream,
    styxListEntries,
    styxPreviewTopic,
    SyncedFrameRing,
    watchMjpegLiveness,
    withStreamNonce,
    type SyncedFrame,
  } from "./cameraStream";
  import {
    buildColormapLut,
    colorizeDepthGridInto,
    colorizeRelativeGridInto,
    decodeDepthGridB64,
    depthKindOf,
    depthSourceOf,
  } from "./depthMath";
  import {
    CATEGORY_COLOR,
    DEPRECATED_EXPORT_NODE_IDS,
    EIDOS_CATALOG,
    ORION_AND_LOGIC_NODES,
    PALETTE_CATEGORIES,
    PARAM_FALLBACK_OPTIONS,
    SOCKET_META,
    type CatalogNode,
    type CatalogParam,
    type CatalogPort,
    type NodeSource,
    type PaletteCategory,
    type SocketType,
  } from "./eidosCatalog";
  import {
    BUILTIN_NODE_GROUPS,
    GROUP_INPUT_CATALOG_ID,
    GROUP_INPUT_UID,
    GROUP_OUTPUT_CATALOG_ID,
    GROUP_OUTPUT_UID,
    NODE_GROUP_CATALOG_ID,
    PATCH_APPLIES,
    besideNeighbours,
    boardGroup,
    codeSpans,
    deleteCustomGroup,
    documentFrames,
    documentGraph,
    documentNodeGroups,
    documentReroutes,
    documentValues,
    editedDocument,
    ensureCalibrationExtrinsicsPorts,
    fitSetting,
    loadCustomGroups,
    paramsFromEntry,
    patchArg,
    presetFallbackGraph,
    readableKind,
    recollapseNodeGroups,
    refusalText,
    runGraph,
    runIsDocument,
    runSettings,
    saveCustomGroup,
    settingInputs,
    type NodeGroupDef,
    type NodeGroupMeta,
    type RunEdge,
    type RunNode,
  } from "./boardPipeline";
  import {
    FRAME_COLORS,
    alignSelectedNodes,
    buildRoutedPath,
    computeLayeredLayout,
    fmtTimingUs,
    isGenericAnyNode,
    isLogicNode,
    isMultiCamDepthNode,
    isOrionPublish,
    isOrionSubscribe,
    parseSocketType,
    snapCoord,
    type GraphFrame,
    type GraphReroute,
  } from "./graphTools";
  import StagePreviewPane from "./StagePreviewPane.svelte";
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
    /** Parameter keys toggled as dynamic typed input sockets on the canvas node (persisted in `meta.exposed_params`). */
    exposedParams?: string[];
    /** Visual/graph bypass toggle from right-click context menu. */
    bypassed?: boolean;
    /** Present when `catalogId === NODE_GROUP_CATALOG_ID`: inner atomic nodes/edges and boundary sockets. */
    groupDef?: NodeGroupDef;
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
    /** Linked cooperating upstream pipeline (e.g. `apriltag-live` feeding `mapping-3d-live`). */
    upstreamPipeline?: string;
    /** Explicit stereo pair left/right camera sockets (`left_socket` / `right_socket`). */
    leftSocket?: string;
    rightSocket?: string;
    /** Labeled comment backdrop frames persisted in `doc.metadata.frames`. */
    frames?: GraphFrame[];
    /** Per-edge wire reroute junction dots persisted in `doc.metadata.reroutes`. */
    reroutes?: Record<string, GraphReroute[]>;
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
    if (untrack(() => modelsLoadedFor) === key) return;
    untrack(() => {
      modelsLoadedFor = key;
      void refreshBoardModels(true);
    });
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
    const presetId: TemplateKey = "ml-live";
    const taskChoice = isClassify ? "classify" : "detect";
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
      const tp = node.params.find((p) => p.key === "task");
      if (tp) {
        tp.choice = taskChoice;
        if (tp.options) tp.value = Math.max(0, tp.options.indexOf(taskChoice));
      }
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

    // Activate the unified ML preset concurrently (`additive: true`) so existing AprilTag/Depth runs keep running
    if (online && daedalusRpcMissingFor !== boardId) {
      try {
        setPending(presetId, "starting");
        await call("board.pipeline.activate", {
          id: boardId,
          name: presetId,
          task: taskChoice,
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

  type NewPipeSource = "template" | "blank" | "clone";
  type TemplateKey =
    | "apriltag"
    | "localization-live"
    | "features-live"
    | "hsv"
    | "multicam"
    | "depth-live"
    | "mapping-3d-live"
    | "ml-live"
    | "contour";

  const NODE_W = 204;
  const HEADER_H = 34;
  const PORT_STEP = 24;

  const PIPE_COLORS = ["#10b981", "#38bdf8", "#f59e0b", "#a855f7", "#e5484d", "#ec4899"];
  const PIPE_ICONS: IconName[] = ["target", "palette", "cube", "layers", "camera", "aperture", "bolt", "locate"];

  function presetVisuals(id: string, fallbackIdx = 0): { icon: IconName; color: string } {
    const lo = id.trim().toLowerCase();
    if (lo === "localization-live" || lo.includes("localization")) return { icon: "locate", color: "#0ea5e9" };
    if (lo === "apriltag-live" || lo.includes("apriltag")) return { icon: "target", color: "#10b981" };
    if (lo === "features-live" || lo.includes("feature")) return { icon: "aperture", color: "#06b6d4" };
    if (lo === "mapping-3d-live" || lo.includes("mapping") || lo.includes("slam")) return { icon: "grid", color: "#14b8a6" };
    if (lo === "depth-live" || lo.includes("depth")) return { icon: "layers", color: "#0284c7" };
    if (lo === "ml-live" || lo.includes("ml-") || lo.includes("yolo") || lo.includes("classify")) return { icon: "cube", color: "#8b5cf6" };
    return { icon: "cube", color: PIPE_COLORS[fallbackIdx % PIPE_COLORS.length]! };
  }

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
      name: "AprilTag 36h11 Detector",
      desc: "Pure AprilTag detection, refined corners, and single-tag poses published directly over Orion (`apriltag-live`).",
      icon: "target",
      color: "#10b981",
      nodesCount: 5,
      badge: "Fiducials · Orion Out",
    },
    {
      id: "localization-live",
      name: "Multi-Source Localization",
      desc: "Generic 6-DOF robot pose fusion (`localization-live`) subscribing to local or peer-Raze AprilTag, camera, and 3D map poses over Orion.",
      icon: "locate",
      color: "#0ea5e9",
      nodesCount: 8,
      badge: "Orion In · Pose Fusion",
    },
    {
      id: "features-live",
      name: "Feature Extraction & Tracking",
      desc: "Keypoint pyramid detection and optical-flow tracking (`features-live`) published over Orion.",
      icon: "aperture",
      color: "#06b6d4",
      nodesCount: 3,
      badge: "Optical Flow · Orion Out",
    },
    {
      id: "hsv",
      name: "Game Piece HSV Blob",
      desc: "HSV color threshold, morphology cleanup, contour extraction, and Orion target telemetry.",
      icon: "palette",
      color: "#f59e0b",
      nodesCount: 3,
      badge: "Color · Blobs",
    },
    {
      id: "multicam",
      name: "Multi-Cam Pose Fusion",
      desc: "Synchronized stereo cameras, dual 3D tag pose solvers, confidence-weighted fusion, and Orion publish.",
      icon: "cube",
      color: "#a855f7",
      nodesCount: 5,
      badge: "Multi-Cam · Fusion",
    },
    {
      id: "depth-live",
      name: "Unified Depth (Mono / Dual-Cam / SBS Stereo)",
      desc: "Single depth pipeline (`depth-live`) supporting 1-camera mono, 2 separate cameras stereo, side-by-side stereo, or adaptive mode — accurate near the centre on a wide lens; the picture is not rectified yet.",
      icon: "layers",
      color: "#0284c7",
      nodesCount: 4,
      badge: "Mono · Stereo · SBS",
    },
    {
      id: "mapping-3d-live",
      name: "3D SLAM Mapping",
      desc: "Sparse 3D feature map & keyframe trajectory (`mapping-3d-live`) subscribing to AprilTag & feature feeds over Orion.",
      icon: "grid",
      color: "#14b8a6",
      nodesCount: 7,
      badge: "3D SLAM · Orion In/Out",
    },
    {
      id: "ml-live",
      name: "AI / ML Inference",
      desc: "Unified generic ML pipeline (`ml-live`) for auto/detect/classify/depth via `eidos:ml.infer` and Orion Publish.",
      icon: "cube",
      color: "#8b5cf6",
      nodesCount: 3,
      badge: "AI · Detect · Classify",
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
    // `orion.trigger` is a Palette preset that compiles cleanly as a standard `orion.subscribe` on `trigger.*`
    if (def.id === "orion.trigger") {
      return {
        uid,
        catalogId: "orion.subscribe",
        name: "Trigger Button",
        source: def.source,
        category: def.category,
        x,
        y,
        inputs: [{ name: "fallback", type: "Any" }],
        outputs: [{ name: "value", type: "Bool" }],
        params: def.params.map(cloneParam),
      };
    }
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


  function makeBuiltinGroupNode(uid: string, builtinId: string, x: number, y: number): GraphNode {
    const src = BUILTIN_NODE_GROUPS.find((g) => g.id === builtinId) ?? BUILTIN_NODE_GROUPS[0]!;
    const cloned: NodeGroupDef = JSON.parse(JSON.stringify(src));
    cloned.id = uid;
    return {
      uid,
      catalogId: NODE_GROUP_CATALOG_ID,
      name: cloned.name,
      source: "Daedalus",
      category: "Pose & Geometry",
      x,
      y,
      inputs: cloned.inputs.map((b) => ({ name: b.name, type: b.type })),
      outputs: cloned.outputs.map((b) => ({ name: b.name, type: b.type })),
      params: [],
      groupDef: cloned,
    };
  }

  function buildTemplateGraph(prefix: string, kind: TemplateKey): { nodes: GraphNode[]; edges: GraphEdge[]; cameraIds: string[] } {
    if (kind === "apriltag") {
      // Pure AprilTag detection (NO multi_tag_pose, NO To JSON): publishes detections, refined_corners & poses over Orion.
      const pubDet = makeNode(`${prefix}3`, "orion.publish", 580, 32);
      setParamText(pubDet, "topic", "vision.apriltag-live.detections");
      const pubRef = makeNode(`${prefix}4`, "orion.publish", 580, 176);
      setParamText(pubRef, "topic", "vision.apriltag-live.refined_corners");
      const pubPoses = makeNode(`${prefix}5`, "orion.publish", 580, 320);
      setParamText(pubPoses, "topic", "vision.apriltag-live.poses");
      return {
        cameraIds: ["cam0"],
        nodes: [
          makeNode(`${prefix}1`, "styx.source", 24, 140),
          makeBuiltinGroupNode(`${prefix}2`, "grp_apriltag", 290, 120),
          pubDet,
          pubRef,
          pubPoses,
        ],
        edges: [
          { id: `${prefix}e1`, fromNode: `${prefix}1`, fromPort: 0, toNode: `${prefix}2`, toPort: 0, type: "Frame" },
          { id: `${prefix}e2`, fromNode: `${prefix}2`, fromPort: 0, toNode: pubDet.uid, toPort: 0, type: "Detections" },
          { id: `${prefix}e3`, fromNode: `${prefix}2`, fromPort: 1, toNode: pubRef.uid, toPort: 0, type: "Detections" },
          { id: `${prefix}e4`, fromNode: `${prefix}2`, fromPort: 2, toNode: pubPoses.uid, toPort: 0, type: "Pose" },
        ],
      };
    }
    if (kind === "localization-live") {
      // Generic multi-source localization: explicit `field.tag_map` -> `Tag Map` + Tags + Peer Cam + Mapping VO + Depth -> Multi-Source Pose Fusion.
      const subDet = makeNode(`${prefix}1`, "orion.subscribe", 24, 20);
      setParamText(subDet, "topic", "vision.apriltag-live.detections");
      const waitP = subDet.params.find((p) => p.key === "wait_ms");
      if (waitP) waitP.value = 20;
      const subRef = makeNode(`${prefix}2`, "orion.subscribe", 24, 152);
      setParamText(subRef, "topic", "vision.apriltag-live.refined_corners");
      const subMapJson = makeNode(`${prefix}3`, "orion.subscribe", 24, 284);
      setParamText(subMapJson, "topic", "field.tag_map");
      const tagMapNode = makeNode(`${prefix}4`, "eidos:aruco.tag_map", 280, 260);
      const solver = makeNode(`${prefix}5`, "eidos:aruco.multi_tag_pose", 530, 88);
      solver.name = "Tag Field Solver";
      const subCam1 = makeNode(`${prefix}6`, "orion.subscribe", 530, 260);
      setParamText(subCam1, "topic", "vision.cam1.camera_pose");
      const subMapPose = makeNode(`${prefix}7`, "orion.subscribe", 530, 392);
      setParamText(subMapPose, "topic", "vision.mapping-3d-live.pose");
      const subDepth = makeNode(`${prefix}8`, "orion.subscribe", 530, 524);
      setParamText(subDepth, "topic", "vision.depth-live.depth");
      const fuse = makeNode(`${prefix}9`, "eidos:localization.multi_pose_fuse", 820, 220);
      const pubRobot = makeNode(`${prefix}10`, "orion.publish", 1110, 150);
      setParamText(pubRobot, "topic", "vision.localization-live.robot_pose");
      const pubCam = makeNode(`${prefix}11`, "orion.publish", 1110, 300);
      setParamText(pubCam, "topic", "vision.localization-live.camera_pose");
      return {
        cameraIds: [],
        nodes: [subDet, subRef, subMapJson, tagMapNode, solver, subCam1, subMapPose, subDepth, fuse, pubRobot, pubCam],
        edges: [
          { id: `${prefix}e0`, fromNode: subMapJson.uid, fromPort: 0, toNode: tagMapNode.uid, toPort: 0, type: "Scalar" },
          { id: `${prefix}e1`, fromNode: subDet.uid, fromPort: 0, toNode: solver.uid, toPort: 0, type: "Detections" },
          { id: `${prefix}e2`, fromNode: subRef.uid, fromPort: 0, toNode: solver.uid, toPort: 1, type: "Detections" },
          { id: `${prefix}e3`, fromNode: tagMapNode.uid, fromPort: 0, toNode: solver.uid, toPort: 2, type: "Scalar" },
          { id: `${prefix}e4`, fromNode: solver.uid, fromPort: 0, toNode: fuse.uid, toPort: 0, type: "Pose" },
          { id: `${prefix}e5`, fromNode: subCam1.uid, fromPort: 0, toNode: fuse.uid, toPort: 1, type: "Pose" },
          { id: `${prefix}e6`, fromNode: subMapPose.uid, fromPort: 0, toNode: fuse.uid, toPort: 4, type: "Pose" },
          { id: `${prefix}e7`, fromNode: subDepth.uid, fromPort: 0, toNode: fuse.uid, toPort: 5, type: "Frame" },
          { id: `${prefix}e8`, fromNode: fuse.uid, fromPort: 0, toNode: pubRobot.uid, toPort: 0, type: "Pose" },
          { id: `${prefix}e9`, fromNode: fuse.uid, fromPort: 1, toNode: pubCam.uid, toPort: 0, type: "Pose" },
        ],
      };
    }
    if (kind === "features-live") {
      const pub = makeNode(`${prefix}3`, "orion.publish", 580, 120);
      setParamText(pub, "topic", "vision.features-live.tracks");
      return {
        cameraIds: ["cam0"],
        nodes: [
          makeNode(`${prefix}1`, "styx.source", 24, 120),
          makeBuiltinGroupNode(`${prefix}2`, "grp_features", 290, 110),
          pub,
        ],
        edges: [
          { id: `${prefix}e1`, fromNode: `${prefix}1`, fromPort: 0, toNode: `${prefix}2`, toPort: 0, type: "Frame" },
          { id: `${prefix}e2`, fromNode: `${prefix}2`, fromPort: 1, toNode: pub.uid, toPort: 0, type: "Detections" },
        ],
      };
    }
    if (kind === "hsv") {
      const pub = makeNode(`${prefix}3`, "orion.publish", 580, 120);
      setParamText(pub, "topic", "vision.hsv.blobs");
      return {
        cameraIds: ["cam0"],
        nodes: [
          makeNode(`${prefix}1`, "styx.source", 28, 120),
          makeBuiltinGroupNode(`${prefix}2`, "builtin_color_blob", 300, 120),
          pub,
        ],
        edges: [
          { id: `${prefix}e1`, fromNode: `${prefix}1`, fromPort: 0, toNode: `${prefix}2`, toPort: 0, type: "Frame" },
          { id: `${prefix}e2`, fromNode: `${prefix}2`, fromPort: 0, toNode: pub.uid, toPort: 0, type: "Detections" },
        ],
      };
    }
    if (kind === "multicam") {
      const pub = makeNode(`${prefix}5`, "orion.publish", 848, 142);
      setParamText(pub, "topic", "vision.multicam.robot_pose");
      return {
        cameraIds: ["cam0", "cam1"],
        nodes: [
          makeNode(`${prefix}1`, "styx.stereo_source", 28, 134),
          makeNode(`${prefix}2`, "aruco.pose", 300, 60),
          makeNode(`${prefix}3`, "aruco.pose", 300, 232),
          makeNode(`${prefix}4`, "eidos:localization.multi_pose_fuse", 576, 142),
          pub,
        ],
        edges: [
          { id: `${prefix}e1`, fromNode: `${prefix}2`, fromPort: 0, toNode: `${prefix}4`, toPort: 0, type: "Pose" },
          { id: `${prefix}e2`, fromNode: `${prefix}3`, fromPort: 0, toNode: `${prefix}4`, toPort: 1, type: "Pose" },
          { id: `${prefix}e3`, fromNode: `${prefix}4`, fromPort: 0, toNode: pub.uid, toPort: 0, type: "Pose" },
        ],
      };
    }
    if (kind === "depth-live") {
      const subPose = makeNode(`${prefix}2`, "orion.subscribe", 24, 240);
      setParamText(subPose, "topic", "vision.localization-live.robot_pose");
      const pubDepth = makeNode(`${prefix}4`, "orion.publish", 590, 120);
      setParamText(pubDepth, "topic", "vision.depth-live.depth");
      return {
        cameraIds: ["cam0"],
        nodes: [
          makeNode(`${prefix}1`, "styx.source", 24, 72),
          subPose,
          makeNode(`${prefix}3`, "eidos:depth.unified", 310, 120),
          pubDepth,
        ],
        edges: [
          { id: `${prefix}e1`, fromNode: `${prefix}1`, fromPort: 0, toNode: `${prefix}3`, toPort: 0, type: "Frame" },
          { id: `${prefix}e2`, fromNode: subPose.uid, fromPort: 0, toNode: `${prefix}3`, toPort: 2, type: "Pose" },
          { id: `${prefix}e3`, fromNode: `${prefix}3`, fromPort: 0, toNode: pubDepth.uid, toPort: 0, type: "Frame" },
        ],
      };
    }
    if (kind === "ml-live") {
      // Just 3 clean nodes: Camera Input -> ML Inference -> Orion Publish (ZERO To JSON!).
      const pub = makeNode(`${prefix}3`, "orion.publish", 580, 120);
      setParamText(pub, "topic", "vision.ml-live.output");
      return {
        cameraIds: ["cam0"],
        nodes: [
          makeNode(`${prefix}1`, "styx.source", 24, 120),
          makeNode(`${prefix}2`, "eidos:ml.infer", 300, 120),
          pub,
        ],
        edges: [
          { id: `${prefix}e1`, fromNode: `${prefix}1`, fromPort: 0, toNode: `${prefix}2`, toPort: 0, type: "Frame" },
          { id: `${prefix}e2`, fromNode: `${prefix}2`, fromPort: 0, toNode: pub.uid, toPort: 0, type: "Detections" },
        ],
      };
    }
    if (kind === "mapping-3d-live") {
      const subDet = makeNode(`${prefix}2`, "orion.subscribe", 24, 168);
      setParamText(subDet, "topic", "vision.apriltag-live.detections");
      const subRef = makeNode(`${prefix}3`, "orion.subscribe", 24, 300);
      setParamText(subRef, "topic", "vision.apriltag-live.refined_corners");
      const subFeat = makeNode(`${prefix}4`, "orion.subscribe", 24, 432);
      setParamText(subFeat, "topic", "vision.features-live.tracks");
      const subMapJson = makeNode(`${prefix}5`, "orion.subscribe", 24, 564);
      setParamText(subMapJson, "topic", "field.tag_map");
      const tagMapNode = makeNode(`${prefix}6`, "eidos:aruco.tag_map", 290, 520);
      const mapGrp = makeBuiltinGroupNode(`${prefix}7`, "grp_mapping", 560, 180);
      const pubPose = makeNode(`${prefix}8`, "orion.publish", 850, 120);
      setParamText(pubPose, "topic", "vision.mapping-3d-live.pose");
      const pubMap = makeNode(`${prefix}9`, "orion.publish", 850, 270);
      setParamText(pubMap, "topic", "vision.mapping-3d-live.map");
      return {
        cameraIds: ["cam0"],
        nodes: [makeNode(`${prefix}1`, "styx.source", 24, 32), subDet, subRef, subFeat, subMapJson, tagMapNode, mapGrp, pubPose, pubMap],
        edges: [
          { id: `${prefix}e0`, fromNode: subMapJson.uid, fromPort: 0, toNode: tagMapNode.uid, toPort: 0, type: "Scalar" },
          { id: `${prefix}e1`, fromNode: `${prefix}1`, fromPort: 0, toNode: mapGrp.uid, toPort: 0, type: "Frame" },
          { id: `${prefix}e2`, fromNode: subDet.uid, fromPort: 0, toNode: mapGrp.uid, toPort: 1, type: "Detections" },
          { id: `${prefix}e3`, fromNode: tagMapNode.uid, fromPort: 0, toNode: mapGrp.uid, toPort: 2, type: "Scalar" },
          { id: `${prefix}e4`, fromNode: mapGrp.uid, fromPort: 0, toNode: pubPose.uid, toPort: 0, type: "Pose" },
          { id: `${prefix}e5`, fromNode: mapGrp.uid, fromPort: 1, toNode: pubMap.uid, toPort: 0, type: "Mesh" },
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
  let floatW = $state(468);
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
    const seenPrimaryKeys = new Set<string>();
    for (const n of activePipe.nodes) {
      for (const p of n.params) {
        if (p.key === "camera" || p.key === "left_camera" || p.key === "right_camera" || p.key === "device") continue;
        if (PRIMARY_PARAM_KEYS.has(p.key)) {
          if (!seenPrimaryKeys.has(p.key)) {
            seenPrimaryKeys.add(p.key);
            primary.push({ node: n, param: p });
          }
        } else {
          advanced.push({ node: n, param: p });
        }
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
      const exposedMap: Record<string, string[]> = {};
      for (const n of pipe.nodes) {
        if (n.exposedParams && n.exposedParams.length > 0) exposedMap[n.uid] = [...n.exposedParams];
      }
      const built = editedDocument(held?.document, {
        nodes: pipe.nodes,
        edges: pipe.edges,
        exposedParams: exposedMap,
        frames: pipe.frames,
        reroutes: pipe.reroutes,
      });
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

  /** Cached `doc.metadata` (`node_groups`, `frames`, `reroutes`) per pipeline from `board.pipeline.graph`,
   *  so running graphs (`adoptRunGraph`) preserve collapsed Node Groups, comment frames, and wire reroutes! */
  let docMetaByPipe = $state.raw<
    Record<string, { nodeGroups: Record<string, NodeGroupMeta>; frames: GraphFrame[]; reroutes: Record<string, GraphReroute[]> }>
  >({});
  /** Cached `consts` per node UID from `board.pipeline.graph` (e.g. `orion.publish` `topic` constants),
   *  applied inside `adoptRunGraph` so live running graphs keep real Orion topics instead of default `"out"`. */
  let docValsByPipe = $state.raw<Record<string, Map<string, Record<string, unknown>>>>({});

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
    const docMeta = docMetaByPipe[pipeId];
    const docVals = docValsByPipe[pipeId];
    const groupSig = docMeta ? Object.keys(docMeta.nodeGroups).sort().join(",") : "";
    const valsSig = docVals ? String(docVals.size) : "0";
    const key = `${catalogSize}|${groupSig}|${valsSig}|${built.nodes.map((n) => n.catalogId).join(",")}|${built.edges.map((e) => e.id).join(",")}`;
    if (pipe.runKey === key) return;
    // A plan the user edited away from the board's is kept as it is; only what Reset goes back to follows the board.
    const before = boardPlans[pipeId];
    const edited = before !== undefined && planDiffers(pipe, before);
    const preset = presetOf[pipeId] ?? null;
    const applies = preset ? (PATCH_APPLIES[preset] ?? []) : [];
    const flatNodes: GraphNode[] = built.nodes.map((n) => ({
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
    if (docVals && docVals.size > 0) {
      applyDocValuesToNodes(flatNodes, docVals);
    }
    applyParamMapToNodes(flatNodes, runSettingsOf[pipeId] ?? {});
    // A plan Apply ran: each node where the user put it (one the board added, beside its neighbours), with the
    // settings the board stored, and the selection kept.
    const carried = appliedLayout[pipeId];
    if (carried) {
      const placed = new Map<string, { x: number; y: number }>();
      for (const n of flatNodes) {
        const p = carried.at.get(n.uid);
        if (p) {
          n.x = p.x;
          n.y = p.y;
          placed.set(n.uid, p);
        }
      }
      for (const n of flatNodes) {
        if (placed.has(n.uid)) continue;
        const p = besideNeighbours(n.uid, placed, built.edges);
        if (p) {
          n.x = p.x;
          n.y = p.y;
        }
      }
      for (const n of flatNodes) {
        const values = carried.values.get(n.uid);
        if (!values) continue;
        for (const param of n.params) if (param.key in values) param.value = values[param.key] as typeof param.value;
      }
    }
    // Preserve collapsed Node Groups from `doc.metadata.node_groups` on active running pipelines too!
    const collapsed = recollapseNodeGroups(flatNodes, built.edges, docMeta?.nodeGroups);
    const nodes = collapsed.nodes;
    const edges = collapsed.edges;
    boardPlans = { ...boardPlans, [pipeId]: clonePlan({ nodes, edges }) };
    pipe.runKey = key;
    if (!edited) {
      pipe.nodes = nodes;
      pipe.edges = edges;
      if (docMeta?.frames?.length && (!pipe.frames || pipe.frames.length === 0)) pipe.frames = docMeta.frames;
      if (docMeta?.reroutes && Object.keys(docMeta.reroutes).length > 0 && (!pipe.reroutes || Object.keys(pipe.reroutes).length === 0)) {
        pipe.reroutes = docMeta.reroutes;
      }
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
  let panEl = $state<HTMLDivElement | null>(null);
  let worldEl = $state<HTMLDivElement | null>(null);
  let liveWirePathEl = $state<SVGPathElement | null>(null);
  let minimapSvgEl = $state<SVGSVGElement | null>(null);
  let miniVpRectEl = $state<SVGRectElement | null>(null);
  let minimapDragging = $state(false);
  let wiring = $state<{
    fromNode: string;
    fromPort: number;
    type: SocketType;
    rawType: SocketType;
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
  let showReplaySources = $state(false);
  const allRealCameras = $derived(filterRealCameras(cameras));
  const hasReplayCameras = $derived(allRealCameras.some(isReplayCamera));
  const realCameras = $derived.by(() => filterLiveCameras(cameras, showReplaySources));
  const EMPTY_PIPE: PipelineDef = { id: "", name: "", icon: "cube", color: "#64748b", cameraIds: [], nodes: [], edges: [] };
  const activePipe = $derived(pipelines.find((p) => p.id === activePipeId) ?? pipelines[0] ?? EMPTY_PIPE);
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
    nodes: { uid: string; params: CatalogParam[] }[],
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
      const vis = presetVisuals(id, idx);
      // Name only: no graph is reported, so none is drawn.
      return {
        def: { id, name: id, icon: vis.icon, color: vis.color, cameraIds: [], nodes: [], edges: [] },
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
    // Stopped pipelines hydrated from a stored document or preset template for graph viewing have not yet
    // reported live run settings; return empty so `board.pipeline.activate` preserves the board's own values.
    if (pipe.runKey && (pipe.runKey.startsWith("preset:") || pipe.runKey.startsWith("doc:"))) {
      return {};
    }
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
      const vis = presetVisuals(graphName, pipelines.length);
      // The run names a graph the board did not list; no graph is drawn for it.
      match = {
        id: graphName,
        name: graphName,
        icon: vis.icon,
        color: vis.color,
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
        inputs: ensureCalibrationExtrinsicsPorts(
          id,
          parsePorts(Array.isArray(item.inputs) ? item.inputs.filter((i: any) => !asSettings.has(String(i?.name))) : item.inputs, [{ name: "in", type: "Frame" }]),
        ),
        outputs: parsePorts(item.outputs, [{ name: "out", type: "Frame" }]),
        params,
      });
    }
    return out;
  }

  /** The one pending re-ask of a board's node list, plus in-flight deduplication per board. */
  let catalogRetry: ReturnType<typeof setTimeout> | null = null;
  let catalogInFlightFor: string | null = null;
  async function loadBoardCatalog(bid: string, force = false) {
    if (!bid || !online) return;
    if (catalogInFlightFor === bid) return;
    if (!force && catalogLoadedFor === bid && remoteCatalogNodes.length > 0) return;
    catalogLoadedFor = bid;
    catalogInFlightFor = bid;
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
    } finally {
      if (catalogInFlightFor === bid) catalogInFlightFor = null;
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
        // A pipeline listed by name only (or active before appearing in `graphs`) keeps its already-loaded/created graph.
        const drawn = new Map(pipelines.filter((p) => p.nodes.length > 0).map((p) => [p.id, p]));
        pipelines = mapped.map((m) => {
          const prev = drawn.get(m.def.id);
          return prev && m.def.nodes.length === 0
            ? {
                ...m.def,
                nodes: prev.nodes,
                edges: prev.edges,
                runKey: prev.runKey,
                ...(prev.frames?.length ? { frames: prev.frames } : {}),
                ...(prev.reroutes && Object.keys(prev.reroutes).length > 0 ? { reroutes: prev.reroutes } : {}),
              }
            : m.def;
        });
        for (const r of rawRuns) {
          const rName = typeof r?.graph === "string" ? r.graph.trim() : typeof r?.name === "string" ? r.name.trim() : "";
          if (rName && !pipelines.some((p) => p.id === rName)) {
            const prev = drawn.get(rName);
            if (prev) pipelines = [...pipelines, prev];
          }
        }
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
        void loadBoardCatalog(bid, false);
      } else if (parsed && typeof parsed === "object" && parsed.available === true) {
        hasLiveDaedalus = true;
        daedalusRpcMissingFor = "";
        runningPipeIds = [];
        runningCameraByPipe = {};
        for (const r of rawRuns) {
          applyActiveRunDescriptor(r, true);
        }
        void loadBoardCatalog(bid, false);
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
      untrack(() => {
        runningPipeIds = [];
        runningCameraByPipe = {};
      });
    }
    if (!bid || !isOnline) return;
    untrack(() => void loadBoardPipelines(false));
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
    untrack(() => void loadBoardCatalog(bid, false));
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

  /** Loads `board.pipeline.graph` for ANY selected pipeline (stopped OR running), falling back cleanly
   *  to built-in preset templates so selecting a stopped pipeline ALWAYS renders its full editable node graph. */
  const fetchedGraphFor = new Set<string>();
  const inFlightGraphFor = new Set<string>();
  const pipeListKey = $derived(pipelines.map((p) => p.id).join(","));

  /** Applies `docVals` (node `consts` from `board.pipeline.graph`) onto nodes and any collapsed group members,
   *  prioritizing real `consts.topic` values over `"out"` placeholders on Orion Subscribe/Publish nodes. */
  function applyDocValuesToNodes(nodes: GraphNode[], docVals: Map<string, Record<string, unknown>>): boolean {
    if (docVals.size === 0) return false;
    let changed = false;
    // Collect ordered Orion topic consts in case `plan_explain` shifted numeric `run<idx>` indices.
    const unusedTopicVals: Record<string, unknown>[] = [];
    const matchedUids = new Set<string>();
    const applyOrionVals = (
      n: { uid: string; catalogId: string; params: CatalogParam[] },
      vals: Record<string, unknown>,
    ) => {
      // Prioritize explicit `topic` over legacy `channel`, and NEVER overwrite a real topic with `"out"`.
      const rawTopic = typeof vals.topic === "string" ? vals.topic.trim() : "";
      const rawChannel = typeof vals.channel === "string" ? vals.channel.trim() : "";
      const keysToApply: [string, string, string][] = [];
      if (rawTopic) {
        keysToApply.push(["topic", "Orion Topic", rawTopic]);
      } else if (rawChannel && rawChannel.toLowerCase() !== "out") {
        keysToApply.push(["topic", "Orion Topic", rawChannel]);
      }
      if (rawChannel) {
        keysToApply.push(["channel", "Channel", rawChannel]);
      }
      if (typeof vals.peer === "string" && vals.peer.trim()) {
        keysToApply.push(["peer", "Board / Peer", vals.peer.trim()]);
      }
      if (typeof vals.source_pipeline === "string" && vals.source_pipeline.trim()) {
        keysToApply.push(["source_pipeline", "Source Pipeline", vals.source_pipeline.trim()]);
      }
      for (const [key, label, trimmed] of keysToApply) {
        const existing = n.params.find((p) => p.key === key);
        const curText = (existing?.text ?? existing?.choice ?? "").trim();
        // Never overwrite a real non-`"out"` topic with a fallback `"out"` default!
        if (key === "topic" && trimmed.toLowerCase() === "out" && curText && curText.toLowerCase() !== "out") {
          continue;
        }
        if (!existing) {
          n.params = [
            ...n.params,
            { key, label, value: 0, min: 0, max: 0, step: 1, text: trimmed, choice: trimmed },
          ];
          changed = true;
        } else if (existing.text !== trimmed) {
          existing.text = trimmed;
          if (existing.choice !== undefined) existing.choice = trimmed;
          changed = true;
        }
      }
    };
    const visit = (list: { uid: string; catalogId: string; params: CatalogParam[]; groupDef?: NodeGroupDef }[]) => {
      for (const n of list) {
        const vals = docVals.get(n.uid);
        if (vals) {
          matchedUids.add(n.uid);
          if (applyParamMapToNodes([n], vals)) changed = true;
          if (isOrionSubscribe(n.catalogId) || isOrionPublish(n.catalogId)) {
            applyOrionVals(n, vals);
          }
        }
        if (n.groupDef && n.groupDef.nodes.length > 0) {
          visit(n.groupDef.nodes);
        }
      }
    };
    visit(nodes);
    // Fallback for running pipelines where planner-inserted nodes shifted `run<idx>` indices:
    // match remaining Orion `topic` consts in order onto unmatched Orion Publish/Subscribe nodes still at `"out"`/empty.
    for (const [uid, vals] of docVals.entries()) {
      if (matchedUids.has(uid)) continue;
      if (typeof vals.topic === "string" && vals.topic.trim() && vals.topic.trim().toLowerCase() !== "out") {
        unusedTopicVals.push(vals);
      }
    }
    if (unusedTopicVals.length > 0) {
      let idx = 0;
      const fillUnmatched = (list: { uid: string; catalogId: string; params: CatalogParam[]; groupDef?: NodeGroupDef }[]) => {
        for (const n of list) {
          if (idx < unusedTopicVals.length && !matchedUids.has(n.uid) && (isOrionPublish(n.catalogId) || isOrionSubscribe(n.catalogId))) {
            applyOrionVals(n, unusedTopicVals[idx++]!);
          }
          if (n.groupDef && n.groupDef.nodes.length > 0) fillUnmatched(n.groupDef.nodes);
        }
      };
      fillUnmatched(nodes);
    }
    return changed;
  }

  function hydratePipeFromGraphResult(
    pipeId: string,
    built: {
      nodes: RunNode[];
      edges: RunEdge[];
      exposedParams?: Record<string, string[]>;
      nodeGroups?: Record<string, NodeGroupMeta>;
      frames?: GraphFrame[];
      reroutes?: Record<string, GraphReroute[]>;
    },
    docVals: Map<string, Record<string, unknown>>,
    sourceTag: string,
  ) {
    const pipe = pipelines.find((p) => p.id === pipeId);
    if (!pipe) return;
    if (sourceTag === "doc" && docVals.size > 0) {
      docValsByPipe = { ...docValsByPipe, [pipeId]: docVals };
    }
    if (sourceTag === "doc" && (built.nodeGroups || built.frames || built.reroutes)) {
      docMetaByPipe = {
        ...docMetaByPipe,
        [pipeId]: {
          nodeGroups: built.nodeGroups ?? {},
          frames: built.frames ?? [],
          reroutes: built.reroutes ?? {},
        },
      };
    }
    if (pipe.nodes.length > 0 && pipe.runKey && !pipe.runKey.startsWith("doc:") && !pipe.runKey.startsWith("preset:")) {
      // Running pipeline already hydrated from `adoptRunGraph`: apply `docVals` (e.g. portal `channel` /
      // `source_pipeline` consts) AND any newly arrived `metadata.node_groups`, `frames`, or `reroutes`
      // without clobbering user edits!
      const before = boardPlans[pipeId];
      const edited = before !== undefined && planDiffers(pipe, before);
      const valsChanged = applyDocValuesToNodes(pipe.nodes, docVals);
      const canCollapse =
        !edited &&
        Boolean(built.nodeGroups && Object.keys(built.nodeGroups).length > 0) &&
        !pipe.nodes.some((n) => n.catalogId === NODE_GROUP_CATALOG_ID);
      const hasNewFrames = Boolean(built.frames?.length && !(pipe.frames && pipe.frames.length > 0));
      const hasNewReroutes = Boolean(
        built.reroutes && Object.keys(built.reroutes).length > 0 && !(pipe.reroutes && Object.keys(pipe.reroutes).length > 0),
      );
      if (canCollapse) {
        const collapsed = recollapseNodeGroups(pipe.nodes, pipe.edges, built.nodeGroups);
        boardPlans = { ...boardPlans, [pipeId]: clonePlan({ nodes: collapsed.nodes, edges: collapsed.edges }) };
        pipelines = pipelines.map((p) =>
          p.id === pipeId
            ? {
                ...p,
                nodes: collapsed.nodes,
                edges: collapsed.edges,
                frames: built.frames?.length ? built.frames : p.frames,
                reroutes: built.reroutes && Object.keys(built.reroutes).length > 0 ? built.reroutes : p.reroutes,
              }
            : p,
        );
      } else if (valsChanged || hasNewFrames || hasNewReroutes) {
        if (valsChanged && !edited) {
          boardPlans = { ...boardPlans, [pipeId]: clonePlan({ nodes: pipe.nodes, edges: pipe.edges }) };
        }
        pipelines = pipelines.map((p) =>
          p.id === pipeId
            ? {
                ...p,
                nodes: [...p.nodes],
                frames: hasNewFrames ? built.frames : p.frames,
                reroutes: hasNewReroutes ? built.reroutes : p.reroutes,
              }
            : p,
        );
      }
      return;
    }
    const preset = presetOf[pipeId] ?? null;
    const applies = preset ? (PATCH_APPLIES[preset] ?? []) : [];
    const flatNodes: GraphNode[] = built.nodes.map((n) => {
      const kind = n.kind ?? EIDOS_CATALOG.find((c) => c.id === n.catalogId) ?? null;
      const exposed = built.exposedParams?.[n.uid] ?? [];
      const baseParams = (kind?.params ?? []).map((p) => ({
        ...cloneParam(p),
        ...(preset && !applies.includes(p.key) ? {} : {}),
      }));
      const inputs = ensureCalibrationExtrinsicsPorts(n.catalogId, n.inputs.map((p) => ({ ...p })));
      for (const ek of exposed) {
        if (!inputs.some((p) => p.name === ek)) {
          const ep = baseParams.find((p) => p.key === ek);
          inputs.push({ name: ek, type: ep?.options?.length === 2 && ep.options.includes("true") ? "Bool" : "Scalar" });
        }
      }
      return {
        uid: n.uid,
        catalogId: n.catalogId,
        label: n.label,
        name: kindTitle(n.catalogId, n.label),
        source: kind?.source ?? "Daedalus",
        category: kind?.category ?? boardGroup(n.catalogId),
        x: n.x,
        y: n.y,
        inputs,
        outputs: n.outputs.map((p) => ({ ...p })),
        params: baseParams,
        ...(exposed.length > 0 ? { exposedParams: exposed } : {}),
      };
    });
    applyDocValuesToNodes(flatNodes, docVals);
    applyParamMapToNodes(flatNodes, runSettingsOf[pipeId] ?? {});
    const flatEdges: GraphEdge[] = built.edges.map((e) => ({ ...e }));
    // Re-collapse any `metadata.node_groups` (HeliOS built-in presets or user-deployed groups) losslessly!
    const collapsed = recollapseNodeGroups(flatNodes, flatEdges, built.nodeGroups);
    const nodes = collapsed.nodes;
    const edges = collapsed.edges;
    const nextRunKey = `${sourceTag}:${allCatalog.length}:${nodes.map((n) => n.catalogId).join(",")}`;
    if (pipe.runKey === nextRunKey && pipe.nodes.length === nodes.length) return;
    boardPlans = { ...boardPlans, [pipeId]: clonePlan({ nodes, edges }) };
    pipelines = pipelines.map((p) =>
      p.id === pipeId
        ? {
            ...p,
            nodes,
            edges,
            runKey: nextRunKey,
            ...(built.frames && built.frames.length > 0 ? { frames: built.frames } : {}),
            ...(built.reroutes && Object.keys(built.reroutes).length > 0 ? { reroutes: built.reroutes } : {}),
          }
        : p,
    );
    if (activePipeId === pipeId && (!selectedNodeUid || !nodes.some((n) => n.uid === selectedNodeUid))) {
      selectedNodeUid = nodes[1]?.uid ?? nodes[0]?.uid ?? "";
    }
  }

  $effect(() => {
    const bid = boardId;
    const selectedPipeId = activePipeId;
    const listKey = pipeListKey;
    const isOnline = online;
    const catLen = allCatalog.length;
    const rpcMissing = daedalusRpcMissingFor === bid;
    void listKey;

    // Untrack reads/writes to `pipelines` and `docMetaByPipe` so hydrating the fallback preset
    // NEVER tears down this effect and cancels the live `board.pipeline.graph` fetch!
    const init = untrack(() => {
      const pipe = pipelines.find((p) => p.id === selectedPipeId) ?? pipelines[0];
      if (!pipe) return null;
      const pipeId = pipe.id;
      const alreadyHasDocMeta = pipeId in docMetaByPipe;
      if (pipe.nodes.length > 0 && pipe.runKey && !pipe.runKey.startsWith("preset:") && alreadyHasDocMeta) {
        return null;
      }
      const catalogMap = new Map<string, CatalogNode>();
      for (const c of EIDOS_CATALOG) catalogMap.set(c.id, c);
      for (const c of allCatalog) catalogMap.set(c.id, c);

      // Immediately show preset template while live board.pipeline.graph loads so canvas is never empty.
      if (pipe.nodes.length === 0) {
        const fb = presetFallbackGraph(pipeId, catalogMap, parseSocketType);
        if (fb) hydratePipeFromGraphResult(pipeId, fb, fb.docValues, "preset");
      }
      return { pipeId, catalogMap };
    });

    if (!init || !bid || !isOnline || rpcMissing) return;
    const { pipeId, catalogMap } = init;
    const reqKey = `${bid}|${pipeId}|${catLen}`;
    if (fetchedGraphFor.has(reqKey) || inFlightGraphFor.has(reqKey)) return;
    inFlightGraphFor.add(reqKey);

    let alive = true;
    void (async () => {
      try {
        const res = tryParseJson(await call<unknown>("board.pipeline.graph", { id: bid, name: pipeId }));
        if (!alive || bid !== boardId) return;
        const doc = res?.document ?? (res?.graph ? res : null);
        if (doc) {
          fetchedGraphFor.add(reqKey);
          docMetaByPipe = {
            ...docMetaByPipe,
            [pipeId]: {
              nodeGroups: documentNodeGroups(doc),
              frames: documentFrames(doc),
              reroutes: documentReroutes(doc),
            },
          };
        }
        const built = documentGraph(doc, catalogMap, parseSocketType);
        if (built && built.nodes.length > 0) {
          hydratePipeFromGraphResult(pipeId, built, documentValues(doc), "doc");
        }
      } catch {
        // Fallback preset already hydrated above when known; do NOT mark `fetchedGraphFor` so retry works.
      } finally {
        inFlightGraphFor.delete(reqKey);
      }
    })();
    return () => {
      alive = false;
    };
  });

  /** Clears cached fetch keys for `pipeId` and immediately re-fetches `board.pipeline.graph` from the live board
   *  (used after `board.pipeline.patch` switches `depth_mode` or camera sockets so the canvas shows the board's live graph). */
  async function refreshPipeGraph(pipeId: string) {
    const bid = boardId;
    if (!bid || !online || daedalusRpcMissingFor === bid) return;
    for (const k of [...fetchedGraphFor]) {
      if (k.startsWith(`${bid}|${pipeId}|`)) fetchedGraphFor.delete(k);
    }
    for (const k of [...inFlightGraphFor]) {
      if (k.startsWith(`${bid}|${pipeId}|`)) inFlightGraphFor.delete(k);
    }
    const catalogMap = new Map<string, CatalogNode>();
    for (const c of EIDOS_CATALOG) catalogMap.set(c.id, c);
    for (const c of allCatalog) catalogMap.set(c.id, c);
    try {
      const res = tryParseJson(await call<unknown>("board.pipeline.graph", { id: bid, name: pipeId }));
      if (bid !== boardId) return;
      const doc = res?.document ?? (res?.graph ? res : null);
      if (!doc) return;
      const built = documentGraph(doc, catalogMap, parseSocketType);
      if (built && built.nodes.length > 0) {
        docMetaByPipe = {
          ...docMetaByPipe,
          [pipeId]: {
            nodeGroups: documentNodeGroups(doc),
            frames: documentFrames(doc),
            reroutes: documentReroutes(doc),
          },
        };
        // Reset runKey so hydratePipeFromGraphResult adopts the board's newly patched graph immediately
        pipelines = pipelines.map((p) => (p.id === pipeId ? { ...p, runKey: `doc:refresh:${Date.now()}` } : p));
        hydratePipeFromGraphResult(pipeId, built, documentValues(doc), "doc");
      }
    } catch {
      // Board did not return a stored graph for this pipeline; keep local graph intact.
    }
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
    const timer = window.setInterval(() => {
      if (!document.hidden) void poll();
    }, 1000);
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

  /** Honest separate sensor/camera FPS, pipeline processing FPS, latency, and SLAM live stats. */
  let boardCamFps = $state<number | null>(null);
  let styxSensorFps = $state<number | null>(null);
  let boardPipelineFps = $state<number | null>(null);
  let boardLatencyMs = $state<number | null>(null);
  let liveSlamStats = $state<{
    state: string | null;
    trackedFeatures: number;
    keyframes: number;
    mapPoints: number;
    tags: number;
  } | null>(null);
  let liveDepthStatus = $state<string | null>(null);

  /** Honest Cam FPS: prefers true sensor rate (`boardCamFps` / `styxSensorFps` `measured_milli/1000`), never conflating pipeline FPS. */
  const honestCamFps = $derived(boardCamFps ?? styxSensorFps ?? (streamFps > 0 ? streamFps : null));
  /** Honest Pipeline FPS: prefers board `pipeline_fps` / `run.rate_hz` / counted result rate. */
  const honestPipelineFps = $derived(boardPipelineFps ?? resultRate);
  /** Honest latency in ms: prefers board `latency_ms` or measured capture-to-display latency. */
  const honestLatencyMs = $derived(boardLatencyMs ?? streamLatencyMs);

  function resetLiveResults() {
    boardCamFps = null;
    boardPipelineFps = null;
    boardLatencyMs = null;
    liveSlamStats = null;
    liveDepthStatus = null;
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
    if (sample.depth && typeof sample.depth === "object") {
      const d = sample.depth as Record<string, unknown>;
      if (typeof d.camera === "string" && d.camera.trim()) {
        depthSourceCamera = d.camera.trim();
      }
      const gridB64 = typeof d.grid_b64 === "string" && d.grid_b64.length > 0 ? d.grid_b64 : null;
      const gw = Number(d.grid_w ?? d.width ?? 0);
      const gh = Number(d.grid_h ?? d.height ?? 0);
      if (gridB64 && gw > 0 && gh > 0) {
        const minM = Number.isFinite(Number(d.min_m)) ? Number(d.min_m) : 0.25;
        const maxM = Number.isFinite(Number(d.max_m)) ? Number(d.max_m) : 5.0;
        liveDepthGrid = {
          gridB64,
          w: gw,
          h: gh,
          minM,
          maxM,
          relative: depthKindOf(d) === "relative",
          source: depthSourceOf(d) ?? "mono",
        };
        lastResultAtMs = performance.now();
      }
    }
    const metrics = extractStreamMetrics(sample as Record<string, unknown>, activePipe.id);
    if (metrics.cameraFps !== null) boardCamFps = metrics.cameraFps;
    if (metrics.pipelineFps !== null) boardPipelineFps = metrics.pipelineFps;
    if (metrics.latencyMs !== null) boardLatencyMs = metrics.latencyMs;
    if (metrics.depthError || metrics.depthStatus) liveDepthStatus = metrics.depthError ?? metrics.depthStatus;
    if (metrics.slam) liveSlamStats = metrics.slam;

    const mapObj = sample.map && typeof sample.map === "object" ? (sample.map as Record<string, unknown>) : null;
    const rawTracked =
      sample.features ??
      sample.tracks ??
      sample.keypoints ??
      (mapObj ? (mapObj.tracked_2d ?? mapObj.features) : null);
    const wantsFeatures = isSelectedFeaturesPipe || isSelectedDepthPipe || isSelectedMappingPipe;
    const followed =
      wantsFeatures && sample.active === true && rawTracked
        ? featuresOf(rawTracked)
        : null;
    const natMatch = naturalRes ? /^(\d+)×(\d+)$/.exec(naturalRes) : null;
    const fw = Number(sample.frame_width) || Number(sample.width) || (natMatch ? Number(natMatch[1]) : 0) || featureFrame?.w || 640;
    const fh = Number(sample.frame_height) || Number(sample.height) || (natMatch ? Number(natMatch[2]) : 0) || featureFrame?.h || 480;
    if (followed !== null && fw > 0 && fh > 0) {
      liveFeatures = featureTracks.take(followed);
      featureFrame = { w: fw, h: fh };
      lastResultAtMs = performance.now();
    }
    const rawMl =
      sample.ml && typeof sample.ml === "object"
        ? (sample.ml as MlPayload)
        : sample.ml_output && typeof sample.ml_output === "object"
          ? (sample.ml_output as MlPayload)
          : null;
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
      if (!document.hidden && lastResultAtMs > 0 && performance.now() - lastResultAtMs > LIVE_STALE_MS) clearStaleResults();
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

  function isBlockingWaitNode(node: GraphNode): boolean {
    const cid = node.catalogId.toLowerCase();
    if (cid === "styx.source" || cid === "styx.stereo_source" || cid === "camera.source" || cid.endsWith(".source")) {
      return true;
    }
    if (cid === "orion.subscribe") {
      const waitP = node.params.find((p) => p.key === "wait_ms");
      if (waitP && Number(waitP.value) > 0) return true;
    }
    return false;
  }

  type TimingNodeLike = {
    uid: string;
    catalogId: string;
    name: string;
    label?: string;
    groupDef?: { nodes: readonly TimingNodeLike[] };
  };

  // ── Timing & Heatmap Computation (STRICTLY avg / p50 / p90 / p99 / max — NO min!) ──
  function lookupLiveTiming(node: TimingNodeLike, liveMap: Record<string, NodeTiming> | null): NodeTiming | null {
    if (!liveMap) return null;
    if (node.catalogId === NODE_GROUP_CATALOG_ID && node.groupDef) {
      let avg = 0;
      let p50 = 0;
      let p90 = 0;
      let p99 = 0;
      let max = 0;
      let hits = 0;
      for (const inner of node.groupDef.nodes) {
        const hit = lookupLiveTiming(inner, liveMap);
        if (hit) {
          avg += hit.avg;
          p50 += hit.p50 ?? hit.avg;
          p90 += hit.p90 ?? hit.avg;
          p99 += hit.p99 ?? hit.avg;
          max += hit.max ?? hit.avg;
          hits += 1;
        }
      }
      return hits > 0 ? { avg, p50, p90, p99, max } : null;
    }
    const directKeys = [
      node.uid.toLowerCase(),
      node.catalogId.toLowerCase(),
      node.label?.toLowerCase(),
      node.name.toLowerCase(),
    ].filter((k): k is string => Boolean(k));
    for (const k of directKeys) {
      if (liveMap[k]) return liveMap[k]!;
    }
    return null;
  }

  // Each step's time, as the board reports it (populated recursively for BOTH root nodes AND inner Node Group nodes!).
  const timingByUid = $derived.by(() => {
    const map = new Map<string, NodeTiming>();
    const liveMap = isActiveRunning ? liveHeatmapByKey : null;
    const visit = (nodes: readonly TimingNodeLike[]) => {
      for (const n of nodes) {
        const timing = lookupLiveTiming(n, liveMap);
        if (timing) map.set(n.uid, timing);
        if (n.groupDef?.nodes?.length) visit(n.groupDef.nodes);
      }
    };
    visit(activePipe.nodes);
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
  /** Compute-only total in µs, excluding blocking source/subscribe wait nodes so actual vision compute hotspots stand out. */
  const computeTotalUs = $derived.by<number | null>(() => {
    if (timingByUid.size === 0) return null;
    let sum = 0;
    for (const n of activePipe.nodes) {
      if (isBlockingWaitNode(n)) continue;
      sum += timingByUid.get(n.uid)?.avg ?? 0;
    }
    return sum > 0 ? sum : totalUs;
  });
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

  function heatMeta(pct: number, isWait = false): { tier: "wait" | "cool" | "warm" | "hot"; color: string; bg: string } {
    if (isWait) return { tier: "wait", color: "#64748b", bg: "rgba(100, 116, 139, 0.14)" };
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

  const paletteCatalog = $derived.by((): CatalogNode[] => {
    return allCatalog.filter((n) => !DEPRECATED_EXPORT_NODE_IDS.has(n.id));
  });

  const paletteSections = $derived.by(() => {
    const q = libQuery.trim().toLowerCase();
    // Atlas's groups first, in its order, then the board's own, by name.
    const boardGroups = [...new Set(paletteCatalog.map((n) => n.category))]
      .filter((g) => !PALETTE_CATEGORIES.some((c) => c.id === g))
      .sort((a, b) => a.localeCompare(b))
      .map((g) => ({ id: g, label: g, color: "#64748b", shortDesc: "" }));
    return [...PALETTE_CATEGORIES, ...boardGroups].map((cat) => {
      const items = paletteCatalog.filter((n) => {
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

  // Unified clone device selector (`"__local__"` = This Board, else peer device ID)
  let cloneSourceBoardId = $state<string>("__local__");
  $effect(() => {
    const dev = selectedRemoteDevice;
    if (!showNewModal || newSource !== "clone" || cloneSourceBoardId === "__local__" || !dev || remotePipes[dev.id] !== undefined) return;
    void loadRemoteDevicePipes(dev);
  });

  // ── Active Camera & Live Pipeline Preview MJPEG Stream Wiring ───────────────
  const availableCamIds = $derived(realCameras.map((c) => c.id));

  // Live camera choices grouped into This Board + Other Boards (Orion Fleet: `orion://<board_id>/<cam_id>`).
  type GroupedCamOpt = { id: string; label: string; group: "local" | "fleet"; boardLabel?: string };
  const localCameraOptions = $derived.by((): GroupedCamOpt[] =>
    realCameras.map((c) => {
      const cid = resolveStyxCameraId(c);
      const lbl = c.name && c.name !== cid ? `${c.name} (${cid})` : cid;
      return { id: cid, label: lbl, group: "local" };
    }),
  );

  const fleetCameraOptions = $derived.by((): GroupedCamOpt[] => {
    const out: GroupedCamOpt[] = [];
    const devs = inventory().devices;
    for (const dev of devs) {
      if (dev.id === boardId || dev.presence !== "online") continue;
      if (dev.role === "controller" || dev.identity.state !== "running") continue;
      const bLabel = dev.label ?? dev.identity.name ?? dev.name ?? dev.id;
      const peerView = topic<BoardView>(`board:${dev.id}`);
      const peerCams = filterLiveCameras(peerView?.cameras ?? [], showReplaySources);
      if (peerCams.length > 0) {
        for (const c of peerCams) {
          const cid = resolveStyxCameraId(c);
          out.push({
            id: `orion://${dev.id}/${cid}`,
            label: `${bLabel} / ${cameraTitle(c)}`,
            group: "fleet",
            boardLabel: bLabel,
          });
        }
      } else {
        // Online peer Raze/vision board whose `board:<id>` topic hasn't been opened yet still exposes cam0 over Orion.
        const prod = (dev.identity.versions["product"] ?? "").toLowerCase();
        const isVisionPeer =
          dev.id.toLowerCase().startsWith("raze:") ||
          dev.id.toLowerCase().startsWith("simulated:") ||
          prod.includes("helios") ||
          prod.includes("demo-os");
        if (isVisionPeer) {
          out.push({
            id: `orion://${dev.id}/cam0`,
            label: `${bLabel} / cam0`,
            group: "fleet",
            boardLabel: bLabel,
          });
        }
      }
    }
    return out;
  });

  const liveCameraOptions = $derived<GroupedCamOpt[]>([...localCameraOptions, ...fleetCameraOptions]);

  // Stereo pipeline & upstream AprilTag linking helpers (Items 7 & 8)
  const isSelectedStereoPipe = $derived(
    activePipe.id.toLowerCase().includes("stereo") ||
      activePipe.nodes.some((n) => isStereoCamNode(n.catalogId) || n.catalogId.includes("stereo")),
  );
  const isSelectedMappingPipe = $derived(
    activePipe.id.toLowerCase().includes("mapping") ||
      activePipe.id.toLowerCase().includes("slam") ||
      activePipe.nodes.some((n) => n.catalogId.includes("mapping") || n.catalogId.includes("live_map")),
  );
  const isSelectedFeaturesPipe = $derived(
    activePipe.id.toLowerCase().includes("feature") ||
      activePipe.nodes.some((n) => n.catalogId.toLowerCase().includes("features.")),
  );
  const availableAprilTagPipes = $derived(
    pipelines.filter((p) => p.id !== activePipe.id && p.id.toLowerCase().includes("apriltag")),
  );

  async function setPipelineUpstream(pipeId: string, upstreamId: string) {
    mutatePipe((p) => ({ ...p, upstreamPipeline: upstreamId || undefined }), pipeId);
    if (online && hasLiveDaedalus) {
      await call("board.pipeline.patch", {
        id: boardId,
        name: pipeId,
        upstream_pipeline: upstreamId,
      }).catch(() => {});
    }
  }

  async function setStereoSockets(pipeId: string, left: string, right: string) {
    mutatePipe(
      (p) => ({
        ...p,
        leftSocket: left,
        rightSocket: right,
        cameraIds: [left, right].filter(Boolean),
        nodes: p.nodes.map((n) => {
          if (!isStereoCamNode(n.catalogId)) return n;
          const next = { ...n, params: n.params.map((pm) => ({ ...pm })) };
          setParamText(next, "left_camera", left);
          setParamText(next, "right_camera", right);
          return next;
        }),
      }),
      pipeId,
    );
    if (online && boardId && daedalusRpcMissingFor !== boardId) {
      const isDepth = pipeId.toLowerCase().includes("depth");
      await call("board.pipeline.patch", {
        id: boardId,
        name: pipeId,
        ...(isDepth ? { depth_mode: currentDepthInputMode, socket: left } : {}),
        left_socket: left,
        right_socket: right,
        cameras: [left, right].filter(Boolean),
      }).catch(() => {});
      if (isDepth) {
        void refreshPipeGraph(pipeId);
      }
    }
  }

  // Collapsible per-camera dropdown sidebar grouping (Item 7)
  let collapsedCamGroups = $state<Record<string, boolean>>({});
  function toggleCamGroup(key: string) {
    collapsedCamGroups = { ...collapsedCamGroups, [key]: !collapsedCamGroups[key] };
  }
  const cameraSidebarGroups = $derived.by(() => {
    const groups = new Map<string, { key: string; label: string; pipes: PipelineDef[] }>();
    const camLabelFor = (cid: string): string => {
      if (!cid) return "Unassigned";
      if (cid.startsWith("orion://")) return `Fleet · ${cid.slice(8)}`;
      const found = findMatchingCamera(allRealCameras, cid);
      if (found) return cameraTitle(found);
      return cid;
    };
    for (const pipe of pipelines) {
      const runCam = runningCameraByPipe[pipe.id];
      const primaryCam = runCam || pipe.leftSocket || pipe.cameraIds[0] || "";
      const isMulti = pipe.cameraIds.length > 1 || Boolean(pipe.leftSocket && pipe.rightSocket);
      const isFusionOnly =
        !primaryCam &&
        !isMulti &&
        (pipe.id.toLowerCase().includes("localization") ||
          (pipe.nodes.length > 0 &&
            pipe.nodes.some((n) => isOrionSubscribe(n.catalogId)) &&
            !pipe.nodes.some((n) => isSingleCamNode(n.catalogId) || isStereoCamNode(n.catalogId))));
      const key = isMulti ? "stereo-multi" : primaryCam ? primaryCam : isFusionOnly ? "fusion-localization" : "unassigned";
      const label = isMulti
        ? "Stereo / Multi-Cam"
        : primaryCam
          ? camLabelFor(primaryCam)
          : isFusionOnly
            ? "Fusion & Localization"
            : "All Cameras";
      let g = groups.get(key);
      if (!g) {
        g = { key, label, pipes: [] };
        groups.set(key, g);
      }
      g.pipes.push(pipe);
    }
    // Order downstream linked pipelines immediately after their upstream pipeline so the visual flow connector connects cleanly.
    for (const g of groups.values()) {
      const ids = new Set(g.pipes.map((p) => p.id));
      const roots = g.pipes.filter((p) => !p.upstreamPipeline || !ids.has(p.upstreamPipeline));
      const childrenByParent = new Map<string, PipelineDef[]>();
      for (const p of g.pipes) {
        if (p.upstreamPipeline && ids.has(p.upstreamPipeline)) {
          const arr = childrenByParent.get(p.upstreamPipeline) ?? [];
          arr.push(p);
          childrenByParent.set(p.upstreamPipeline, arr);
        }
      }
      const ordered: PipelineDef[] = [];
      for (const r of roots) {
        ordered.push(r);
        for (const ch of childrenByParent.get(r.id) ?? []) ordered.push(ch);
      }
      g.pipes = ordered;
    }
    return [...groups.values()];
  });

  // Inline Delete Pipeline confirmation state (Item 13)
  let confirmDeletePipeId = $state<string | null>(null);

  // Synced MJPEG 4-frame ImageBitmap ring state for Simple Mode (Item 4)
  let syncedCanvasEl = $state<HTMLCanvasElement | null>(null);
  let usingSyncedMjpeg = $state(false);
  let syncedMjpegFailedFor = $state("");
  let syncedFrameTsNs = $state<number | null>(null);
  const syncedRing = new SyncedFrameRing(4);

  function paintSyncedFrame(frame: SyncedFrame) {
    const canvas = syncedCanvasEl;
    if (!canvas) return;
    if (canvas.width !== frame.width || canvas.height !== frame.height) {
      canvas.width = frame.width;
      canvas.height = frame.height;
    }
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    ctx.drawImage(frame.bitmap, 0, 0);
  }

  $effect(() => {
    const url = IS_WEB_MODE && usePipelinePreviewMjpeg ? activePreviewSrc : null;
    const key = previewStreamKey;
    const isPaused = paused;
    const isSimple = viewMode === "simple";
    if (!url || !isSimple || isPaused || syncedMjpegFailedFor === key) {
      usingSyncedMjpeg = false;
      syncedRing.clear();
      return;
    }
    usingSyncedMjpeg = true;
    const stop = startSyncedMjpegStream(
      url,
      (frame) => {
        syncedRing.push(frame);
        syncedFrameTsNs = frame.timestampNs ?? frame.captureNs;
        if (frame.width > 0 && frame.height > 0) {
          naturalRes = `${frame.width}×${frame.height}`;
        }
        if (frame.fps > 0) streamFps = frame.fps;
        camStatus = "live";
        previewStreamLive = true;
        // Lock rendered frame to the latest detection's timestamp when within tight 4-frame ring!
        const matched = syncedRing.match(newestShotTs);
        paintSyncedFrame(matched ?? frame);
      },
      () => {
        usingSyncedMjpeg = false;
        syncedMjpegFailedFor = key;
      },
    );
    return () => {
      stop();
      syncedRing.clear();
    };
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
    if (!p) return fallback;
    if (typeof p.text === "string" && p.text.length > 0) return p.text;
    if (typeof p.choice === "string" && p.choice.length > 0) return p.choice;
    return fallback;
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
        ...(options.length > 0 ? { options } : {}),
        choice: val,
        text: val,
      };
      node.params = [target, ...node.params];
    } else {
      target.choice = val;
      if (options.length === 0 || target.text !== undefined) {
        target.text = val;
      }
      if (options.length > 0) {
        target.options = options;
        target.value = Math.max(0, options.indexOf(val));
      }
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
    } else {
      pipelines = [...pipelines];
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
            stdList.push(...parseStyxStandardControls(parsed.standard, { skipPreview: true }));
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
    const applied = applyStyxReadBack(styxStandardControls, entries);
    styxStandardControls = applied.controls;
    for (const c of applied.controls) {
      if (applied.heldByName.has(c.name)) {
        camSets.confirm(c.name, { value: c.value, auto: c.auto });
      }
    }
    return applied.heldByName.get(name);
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
      const tagged = encodeStyxWireValue(ctl, nextVal);
      const camera = styxTargetId;
      await call("board.action", {
        id: boardId,
        action: "styx.set_control",
        args: JSON.stringify({ camera, name, value: tagged }),
      });
      const back = await readBackCamControls(camera, name);
      if (latest()) {
        if (tagged.kind === "auto") {
          camSets.say(
            name,
            back === undefined || back.auto
              ? null
              : `${label}: sent Auto, the camera holds ${String(back.held ?? "—")}`,
          );
        } else {
          // The control shows what the camera holds (read back above); a difference is said on the control.
          const held = back?.auto ? "Auto" : back?.held;
          camSets.say(
            name,
            held === undefined || sameCamValue(held, tagged.value)
              ? null
              : `${label}: sent ${camText(tagged.value, ctl.unit)}, the camera holds ${back?.auto ? "Auto" : camText(held, ctl.unit)}`,
          );
        }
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
      const numVal = seedManualRangeValue(ctl);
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
      styxSensorFps = sensorFpsFromStyxEntry(match);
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

  const DEFAULT_LED_ANIMATIONS: { name: string; kind: string; builtin: boolean }[] = [
    { name: "idle", kind: "pattern", builtin: true },
    { name: "looking", kind: "pattern", builtin: true },
    { name: "target", kind: "pattern", builtin: true },
    { name: "tracking", kind: "pattern", builtin: true },
    { name: "mapping", kind: "pattern", builtin: true },
    { name: "ml_detect", kind: "pattern", builtin: true },
    { name: "calibrating", kind: "pattern", builtin: true },
    { name: "capture_ok", kind: "pattern", builtin: true },
    { name: "prometheus", kind: "pattern", builtin: true },
    { name: "fault", kind: "pattern", builtin: true },
    { name: "illuminate", kind: "pattern", builtin: true },
    { name: "off", kind: "pattern", builtin: true },
  ];
  let boardLedAnimations = $state<{ name: string; kind: string; builtin: boolean }[]>(DEFAULT_LED_ANIMATIONS);

  async function refreshBoardLedAnimations(bid: string) {
    if (!bid || !online) return;
    try {
      const res = await call<{ animations?: { name: string; kind?: string; builtin?: boolean }[] }>("board.led.animations", { id: bid });
      if (bid !== boardId) return;
      const seen = new Set<string>();
      const list: { name: string; kind: string; builtin: boolean }[] = [];
      for (const a of res?.animations ?? []) {
        if (!a?.name || seen.has(a.name)) continue;
        seen.add(a.name);
        list.push({ name: a.name, kind: a.kind ?? "pattern", builtin: a.builtin !== false });
      }
      for (const d of DEFAULT_LED_ANIMATIONS) {
        if (!seen.has(d.name)) list.push(d);
      }
      boardLedAnimations = list;
    } catch {
      // Keep built-in animation suggestions when board doesn't expose led.animations yet.
    }
  }

  $effect(() => {
    const bid = boardId;
    const on = online;
    const isLedSelected = selectedNode?.catalogId === "eidos:led.play";
    if (!bid || !on) return;
    void isLedSelected;
    untrack(() => void refreshBoardLedAnimations(bid));
  });

  const ledAnimComboOptions = $derived<OrionComboOption[]>(
    boardLedAnimations.map((a) => ({
      topic: a.name,
      type: a.builtin ? "shipped" : a.kind,
      peer: a.builtin ? "built-in" : "LED Studio",
    })),
  );

  // Live 2D Turbo Depth preview state for `depth-live` in Simple View (replaces the old fake blue tint box!)
  let liveDepthGrid = $state<{
    gridB64: string;
    w: number;
    h: number;
    minM: number;
    maxM: number;
    relative: boolean;
    source: string;
  } | null>(null);
  let depthPreviewMode = $state<"depth" | "overlay" | "camera">("depth");
  let depthCanvasEl = $state<HTMLCanvasElement | null>(null);
  const depthTurboLut = buildColormapLut("turbo");

  $effect(() => {
    const grid = liveDepthGrid;
    const canvas = depthCanvasEl;
    if (!grid || !canvas || !isSelectedDepthPipe || !isActiveRunning || depthPreviewMode === "camera") return;
    const cells = decodeDepthGridB64(grid.gridB64, grid.w * grid.h);
    if (!cells || cells.length === 0) return;
    if (canvas.width !== grid.w || canvas.height !== grid.h) {
      canvas.width = grid.w;
      canvas.height = grid.h;
    }
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    const imgData = ctx.createImageData(grid.w, grid.h);
    const count = grid.w * grid.h;
    if (grid.relative) {
      colorizeRelativeGridInto(cells, count, "turbo", imgData.data);
    } else {
      colorizeDepthGridInto(
        cells,
        count,
        Math.max(0.05, grid.minM),
        Math.max(grid.minM + 0.2, grid.maxM),
        "turbo",
        imgData.data,
      );
    }
    const overlayAlpha = depthPreviewMode === "overlay" ? 175 : 255;
    if (overlayAlpha < 255) {
      for (let i = 3; i < imgData.data.length; i += 4) {
        if (imgData.data[i]! > 0) imgData.data[i] = overlayAlpha;
      }
    } else {
      for (let i = 0; i < imgData.data.length; i += 4) {
        if (imgData.data[i + 3] === 0) {
          imgData.data[i] = 11;
          imgData.data[i + 1] = 15;
          imgData.data[i + 2] = 23;
          imgData.data[i + 3] = 255;
        }
      }
    }
    ctx.putImageData(imgData, 0, 0);
  });

  // Graph Trigger / Action buttons (`board.pipeline.trigger`)
  let triggerBusyKey = $state<string | null>(null);
  let triggerSentKey = $state<string | null>(null);
  let mapPausedTrigger = $state(false);

  function triggerLabelForNode(node: { params: { key: string; text?: string }[] }, topicVal: string): string {
    const lbl = node.params.find((p) => p.key === "label")?.text?.trim();
    if (lbl) return lbl;
    const tail = topicVal.replace(/^trigger\./, "").split(".").pop() ?? "Trigger";
    return tail
      .replace(/[_-]+/g, " ")
      .replace(/\b\w/g, (c) => c.toUpperCase());
  }

  const activeGraphTriggers = $derived.by(() => {
    const out: { key: string; topic: string; label: string; value: unknown }[] = [];
    const seen = new Set<string>();
    const visit = (nodes: readonly { uid: string; catalogId: string; params: { key: string; text?: string }[]; groupDef?: { nodes: readonly { uid: string; catalogId: string; params: { key: string; text?: string }[] }[] } }[]) => {
      for (const n of nodes) {
        if (n.groupDef) {
          visit(n.groupDef.nodes);
          continue;
        }
        if (n.catalogId === "orion.subscribe") {
          const t = (n.params.find((p) => p.key === "topic")?.text ?? "").trim();
          if (t.startsWith("trigger.") && !seen.has(t)) {
            seen.add(t);
            out.push({ key: n.uid, topic: t, label: triggerLabelForNode(n, t), value: true });
          }
        }
      }
    };
    visit(activePipe.nodes);
    if (isSelectedMappingPipe) {
      if (!seen.has("trigger.mapping.reset")) {
        out.push({ key: "builtin-map-reset", topic: "trigger.mapping.reset", label: "Reset Map", value: true });
      }
      if (!seen.has("trigger.mapping.pause")) {
        out.push({
          key: "builtin-map-pause",
          topic: "trigger.mapping.pause",
          label: mapPausedTrigger ? "Resume Map" : "Pause Map",
          value: !mapPausedTrigger,
        });
      }
    }
    return out;
  });

  async function firePipelineTrigger(topicName: string, value: unknown = true, label?: string) {
    if (!online || !boardId || !topicName.trim()) return;
    triggerBusyKey = topicName;
    try {
      await call("board.pipeline.trigger", { id: boardId, topic: topicName.trim(), value });
      if (topicName.trim() === "trigger.mapping.pause") {
        mapPausedTrigger = Boolean(value);
      }
      triggerSentKey = topicName;
      window.setTimeout(() => {
        if (triggerSentKey === topicName) triggerSentKey = null;
      }, 1400);
    } catch (e) {
      notice = { tone: "err", text: `${label ?? topicName}: ${e instanceof Error ? e.message : String(e)}` };
    } finally {
      if (triggerBusyKey === topicName) triggerBusyKey = null;
    }
  }

  // Zero-base64 local loopback MJPEG URL for Atlas Desktop (kills sequential base64 JSON RPC latency & hiccups!)
  let desktopMjpegUrl = $state<string | null>(null);
  const desktopMjpegKey = $derived(
    !IS_WEB_MODE && online && !paused && activeCamera
      ? `${boardId}|${activeCamera.id}|${activeCamera.kind === "http" ? activeCamera.url : activeCamera.topic}`
      : "",
  );
  $effect(() => {
    const key = desktopMjpegKey;
    desktopMjpegUrl = null;
    if (!key) return;
    const bid = untrack(() => boardId);
    const cam = untrack(() => activeCamera);
    if (!bid || !cam) return;
    let alive = true;
    void resolveMjpegUrl(bid, cam).then((url) => {
      if (alive) desktopMjpegUrl = url;
    });
    return () => {
      alive = false;
    };
  });

  const pipelinePreviewUrl = $derived.by(() => {
    if (!online || paused) return null;
    if (IS_WEB_MODE) {
      const topic = liveCameraTopic;
      return topic ? `/stream?topic=${encodeURIComponent(topic)}` : null;
    }
    return desktopMjpegUrl;
  });

  const previewStreamKey = $derived(
    pipelinePreviewUrl ? `${boardId}|${activePipe.id}|${pipelinePreviewUrl}` : "",
  );
  const usePipelinePreviewMjpeg = $derived(
    Boolean(pipelinePreviewUrl) && previewStreamFailedFor !== previewStreamKey,
  );

  // Poll loopback MJPEG stream stats (FPS / latency / resolution) at 2.5 Hz when streaming natively over loopback MJPEG
  $effect(() => {
    if (IS_WEB_MODE || !usePipelinePreviewMjpeg || !online || paused || !activeCamera) return;
    const bid = boardId;
    const cam = activeCamera;
    let alive = true;
    const poll = async () => {
      const st = await fetchLoopbackStreamStats(bid, cam);
      if (!alive || !st) return;
      if (st.active) {
        streamFps = Math.round(st.fps);
        streamLatencyMs = typeof st.latency_ms === "number" && Number.isFinite(st.latency_ms) ? st.latency_ms : null;
        if (st.width > 0 && st.height > 0) naturalRes = `${st.width}×${st.height}`;
        camStatus = "live";
      }
    };
    const stopWatch = watchMjpegLiveness(bid, cam, () => {
      if (!alive) return;
      previewStreamFailedFor = "";
      previewNonce += 1;
    });
    void poll();
    const timer = window.setInterval(() => {
      if (!document.hidden) void poll();
    }, 400);
    return () => {
      alive = false;
      stopWatch();
      window.clearInterval(timer);
      streamFps = 0;
      streamLatencyMs = null;
    };
  });
  const needsFrameLockedPairing = $derived(
    activePipe.id.toLowerCase().includes("apriltag") ||
      activePipe.nodes.some((n) => {
        const cid = n.catalogId.toLowerCase();
        return cid.includes("apriltag") || cid.includes("aruco");
      }),
  );
  const activePreviewSrc = $derived.by(() => {
    if (paused) return frozenSrc;
    if (usePipelinePreviewMjpeg && pipelinePreviewUrl) {
      return withStreamNonce(pipelinePreviewUrl, previewNonce, "pipelines");
    }
    // Frame-locked pairing only for AprilTag/ArUco overlays; feature tracking, depth, mapping, and ML streams
    // render live `camSrc` directly so concurrent pipelines never stall or flicker on mismatched paired shots!
    if (needsFrameLockedPairing && pairedFresh && pairedShot) return pairedShot.src;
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
    if (outType === "Any" || inType === "Any") return true;
    if (outType === inType) return true;
    if ((outType === "Frame" && inType === "Gray") || (outType === "Gray" && inType === "Frame")) return true;
    return false;
  }

  const ALL_SOCKET_TYPES: readonly SocketType[] = [
    "Any",
    "Frame",
    "Gray",
    "Mask",
    "Detections",
    "Pose",
    "Scalar",
    "Bool",
    "Mesh",
  ];

  /** Infers the effective visual `SocketType` of a port on generic `Any` nodes (`To JSON`, `Orion Publish`,
   *  `Orion Subscribe`, `Switch`, `Gate`, `Coalesce`) from any connected wire so the port adopts that wire's color/shape
   *  (including propagating `Orion Publish.value` -> `Orion Publish.out` from upstream source ports). */
  function effectivePortType(node: GraphNode, side: "in" | "out", portIdx: number, visited?: Set<string>): SocketType {
    const port = side === "in" ? node.inputs[portIdx] : node.outputs[portIdx];
    if (!port) return "Any";
    if (port.type !== "Any") return port.type;
    if (!isGenericAnyNode(node.catalogId)) return port.type;
    const seen = visited ?? new Set<string>();
    const visitKey = `${node.uid}:${side}:${portIdx}`;
    if (seen.has(visitKey)) return "Any";
    seen.add(visitKey);
    const resolveEdgeType = (ed: GraphEdge): SocketType => {
      if (ed.type !== "Any") return ed.type;
      const fn = canvasNodes.find((n) => n.uid === ed.fromNode);
      if (fn) {
        const up = effectivePortType(fn, "out", ed.fromPort, seen);
        if (up !== "Any") return up;
      }
      const tn = canvasNodes.find((n) => n.uid === ed.toNode);
      if (tn) {
        const dn = tn.inputs[ed.toPort]?.type;
        if (dn && dn !== "Any") return dn;
      }
      return "Any";
    };
    // First check a wire directly attached to this port
    for (const ed of canvasEdges) {
      if (side === "in" && ed.toNode === node.uid && ed.toPort === portIdx) {
        const t = resolveEdgeType(ed);
        if (t !== "Any") return t;
      }
      if (side === "out" && ed.fromNode === node.uid && ed.fromPort === portIdx) {
        const t = resolveEdgeType(ed);
        if (t !== "Any") return t;
      }
    }
    // Otherwise propagate from any other connected non-Bool data port on this same generic node (e.g. Orion Publish.value -> .out)
    for (const ed of canvasEdges) {
      if (ed.toNode === node.uid) {
        const p = node.inputs[ed.toPort];
        if (p?.name !== "cond") {
          const t = resolveEdgeType(ed);
          if (t !== "Any") return t;
        }
      }
      if (ed.fromNode === node.uid) {
        const t = resolveEdgeType(ed);
        if (t !== "Any") return t;
      }
    }
    return "Any";
  }

  function nodeHasCompatibleInput(node: GraphNode, fromNode: string, outType: SocketType, rawOutType: SocketType = outType): boolean {
    if (node.uid === fromNode) return false;
    return node.inputs.some((p) => isSocketCompatible(outType, p.type) || isSocketCompatible(rawOutType, p.type));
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
  // ── Exposable Node Parameters, First-Class Node Groups & Right-Click Context Menu ──
  let selectedNodeUids = $state<string[]>([]);
  let groupBreadcrumb = $state<{ uid: string; name: string }[]>([]);
  let customGroups = $state<NodeGroupDef[]>(loadCustomGroups());
  let nodeInfoTarget = $state<GraphNode | null>(null);
  let ctxMenu = $state<
    | { kind: "node"; x: number; y: number; uid: string }
    | { kind: "wire"; x: number; y: number; edgeId: string }
    | { kind: "canvas"; x: number; y: number; graphX: number; graphY: number }
    | null
  >(null);

  const activeOpenGroupNode = $derived.by((): GraphNode | null => {
    if (groupBreadcrumb.length === 0) return null;
    const top = groupBreadcrumb[groupBreadcrumb.length - 1]!;
    return activePipe.nodes.find((n) => n.uid === top.uid && n.groupDef) ?? null;
  });

  // Reset breadcrumb if switching pipelines
  $effect(() => {
    void activePipeId;
    groupBreadcrumb = [];
    selectedNodeUids = [];
    ctxMenu = null;
  });

  /** Nodes & edges currently rendered on the canvas: either root pipeline OR the opened Node Group interior
   *  (complete with Blender-style `Group Input` & `Group Output` boundary nodes and 1-to-many fan-out wires!). */
  const canvasNodes = $derived.by((): GraphNode[] => {
    const grp = activeOpenGroupNode?.groupDef;
    if (!grp) return activePipe.nodes;
    const inner: GraphNode[] = grp.nodes.map((n) => ({
      uid: n.uid,
      catalogId: n.catalogId,
      name: n.name,
      source: EIDOS_CATALOG.find((c) => c.id === n.catalogId)?.source ?? "Eidos",
      category: EIDOS_CATALOG.find((c) => c.id === n.catalogId)?.category ?? boardGroup(n.catalogId),
      x: n.x,
      y: n.y,
      inputs: n.inputs,
      outputs: n.outputs,
      params: n.params,
      exposedParams: n.exposedParams,
      bypassed: n.bypassed,
    }));
    const maxInnerX = inner.length > 0 ? Math.max(...inner.map((n) => n.x)) : 290;
    const groupInputNode: GraphNode = {
      uid: GROUP_INPUT_UID,
      catalogId: GROUP_INPUT_CATALOG_ID,
      name: "Group Input",
      source: "Daedalus",
      category: "Camera & Input",
      x: grp.inputPos?.x ?? 40,
      y: grp.inputPos?.y ?? 110,
      inputs: [],
      outputs: grp.inputs.map((b) => ({ name: b.name, type: b.type })),
      params: [],
    };
    const groupOutputNode: GraphNode = {
      uid: GROUP_OUTPUT_UID,
      catalogId: GROUP_OUTPUT_CATALOG_ID,
      name: "Group Output",
      source: "Daedalus",
      category: "Outputs & Publish",
      x: grp.outputPos?.x ?? maxInnerX + 260,
      y: grp.outputPos?.y ?? 110,
      inputs: grp.outputs.map((b) => ({ name: b.name, type: b.type })),
      outputs: [],
      params: [],
    };
    return [groupInputNode, ...inner, groupOutputNode];
  });

  const selectedNode = $derived(canvasNodes.find((n) => n.uid === selectedNodeUid) ?? null);

  const canvasEdges = $derived.by((): GraphEdge[] => {
    const grp = activeOpenGroupNode?.groupDef;
    if (!grp) return activePipe.edges;
    const byUid = new Map(canvasNodes.map((n) => [n.uid, n]));
    const rawEdges = [...grp.edges];
    // Synthesize explicit boundary wires for legacy groups saved before `__group_input__` edges existed.
    if (!rawEdges.some((e) => e.fromNode === GROUP_INPUT_UID)) {
      for (const bp of grp.inputs) {
        if (bp.innerNodeUid && bp.innerPortName) {
          rawEdges.push({
            id: `gi_${bp.name}_${bp.innerNodeUid}_${bp.innerPortName}`,
            fromNode: GROUP_INPUT_UID,
            fromPortName: bp.name,
            toNode: bp.innerNodeUid,
            toPortName: bp.innerPortName,
            type: bp.type,
          });
        }
      }
    }
    if (!rawEdges.some((e) => e.toNode === GROUP_OUTPUT_UID)) {
      for (const bp of grp.outputs) {
        if (bp.innerNodeUid && bp.innerPortName) {
          rawEdges.push({
            id: `go_${bp.innerNodeUid}_${bp.innerPortName}_${bp.name}`,
            fromNode: bp.innerNodeUid,
            fromPortName: bp.innerPortName,
            toNode: GROUP_OUTPUT_UID,
            toPortName: bp.name,
            type: bp.type,
          });
        }
      }
    }
    const resolved: GraphEdge[] = [];
    for (const e of rawEdges) {
      const fn = byUid.get(e.fromNode);
      const tn = byUid.get(e.toNode);
      if (!fn || !tn) continue;
      const fp = fn.outputs.findIndex((p) => p.name === e.fromPortName);
      const tp = tn.inputs.findIndex((p) => p.name === e.toPortName);
      if (fp < 0 || tp < 0) continue;
      resolved.push({ id: e.id, fromNode: e.fromNode, fromPort: fp, toNode: e.toNode, toPort: tp, type: e.type });
    }
    return resolved;
  });

  function mutateActiveCanvas(fn: (nodes: GraphNode[], edges: GraphEdge[]) => { nodes: GraphNode[]; edges: GraphEdge[] }) {
    const grpNode = activeOpenGroupNode;
    if (grpNode?.groupDef) {
      const next = fn(canvasNodes, canvasEdges);
      const byUid = new Map(next.nodes.map((n) => [n.uid, n]));
      const giNode = byUid.get(GROUP_INPUT_UID);
      const goNode = byUid.get(GROUP_OUTPUT_UID);
      const innerOnly = next.nodes.filter((n) => n.uid !== GROUP_INPUT_UID && n.uid !== GROUP_OUTPUT_UID);
      const nextEdges = next.edges.map((e) => ({
        id: e.id,
        fromNode: e.fromNode,
        fromPortName: byUid.get(e.fromNode)?.outputs[e.fromPort]?.name ?? "out",
        toNode: e.toNode,
        toPortName: byUid.get(e.toNode)?.inputs[e.toPort]?.name ?? "in",
        type: e.type,
      }));
      const prevInputsByName = new Map(grpNode.groupDef.inputs.map((b) => [b.name, b]));
      const prevOutputsByName = new Map(grpNode.groupDef.outputs.map((b) => [b.name, b]));
      const nextInputs = (giNode?.outputs ?? grpNode.groupDef.inputs.map((b) => ({ name: b.name, type: b.type }))).map((p) => {
        const prev = prevInputsByName.get(p.name);
        const firstWire = nextEdges.find((e) => e.fromNode === GROUP_INPUT_UID && e.fromPortName === p.name);
        const pinned = Boolean(prev?.pinnedType);
        // Auto-infer boundary input type from connected inner node's input port unless explicitly pinned!
        let inferredType: SocketType = p.type;
        if (!pinned) {
          if (firstWire) {
            const targetNode = byUid.get(firstWire.toNode);
            const targetPort = targetNode?.inputs.find((ip) => ip.name === firstWire.toPortName);
            inferredType = targetPort && targetPort.type !== "Any" ? targetPort.type : firstWire.type;
          } else if (prev && !prev.innerNodeUid && prev.type === "Any") {
            inferredType = "Any";
          } else if (!firstWire && prev && prev.innerNodeUid) {
            // Unplugged an auto-inferred boundary port -> cleanly reverts to `Any`!
            inferredType = "Any";
          }
        }
        return {
          name: p.name,
          type: inferredType,
          ...(pinned ? { pinnedType: true } : {}),
          ...(firstWire ? { innerNodeUid: firstWire.toNode, innerPortName: firstWire.toPortName } : {}),
        };
      });
      const nextOutputs = (goNode?.inputs ?? grpNode.groupDef.outputs.map((b) => ({ name: b.name, type: b.type }))).map((p) => {
        const prev = prevOutputsByName.get(p.name);
        const firstWire = nextEdges.find((e) => e.toNode === GROUP_OUTPUT_UID && e.toPortName === p.name);
        const pinned = Boolean(prev?.pinnedType);
        // Auto-infer boundary output type from connected inner node's output port unless explicitly pinned!
        let inferredType: SocketType = p.type;
        if (!pinned) {
          if (firstWire) {
            const srcNode = byUid.get(firstWire.fromNode);
            const srcPort = srcNode?.outputs.find((op) => op.name === firstWire.fromPortName);
            inferredType = srcPort && srcPort.type !== "Any" ? srcPort.type : firstWire.type;
          } else if (prev && !prev.innerNodeUid && prev.type === "Any") {
            inferredType = "Any";
          } else if (!firstWire && prev && prev.innerNodeUid) {
            // Unplugged an auto-inferred boundary port -> cleanly reverts to `Any`!
            inferredType = "Any";
          }
        }
        return {
          name: p.name,
          type: inferredType,
          ...(pinned ? { pinnedType: true } : {}),
          ...(firstWire ? { innerNodeUid: firstWire.fromNode, innerPortName: firstWire.fromPortName } : {}),
        };
      });
      const nextGroupDef: NodeGroupDef = {
        ...grpNode.groupDef,
        inputPos: giNode ? { x: giNode.x, y: giNode.y } : grpNode.groupDef.inputPos,
        outputPos: goNode ? { x: goNode.x, y: goNode.y } : grpNode.groupDef.outputPos,
        inputs: nextInputs,
        outputs: nextOutputs,
        nodes: innerOnly.map((n) => ({
          uid: n.uid,
          catalogId: n.catalogId,
          name: n.name,
          x: n.x,
          y: n.y,
          params: n.params,
          inputs: n.inputs,
          outputs: n.outputs,
          exposedParams: n.exposedParams,
          bypassed: n.bypassed,
        })),
        edges: nextEdges,
      };
      mutatePipe((p) => ({
        ...p,
        nodes: p.nodes.map((n) =>
          n.uid === grpNode.uid
            ? {
                ...n,
                inputs: nextInputs.map((b) => ({ name: b.name, type: b.type })),
                outputs: nextOutputs.map((b) => ({ name: b.name, type: b.type })),
                groupDef: nextGroupDef,
              }
            : n,
        ),
      }));
    } else {
      mutatePipe((p) => {
        const next = fn(p.nodes, p.edges);
        return { ...p, nodes: next.nodes, edges: next.edges };
      });
    }
  }

  let editingBoundaryPort = $state<{ side: "in" | "out"; idx: number } | null>(null);

  function addGroupBoundaryPort(side: "in" | "out", portType: SocketType = "Any") {
    const grpNode = activeOpenGroupNode;
    if (!grpNode?.groupDef) return;
    mutateActiveCanvas((nodes, edges) => {
      const targetUid = side === "in" ? GROUP_INPUT_UID : GROUP_OUTPUT_UID;
      const nextNodes = nodes.map((n) => {
        if (n.uid !== targetUid) return n;
        const list = side === "in" ? n.outputs : n.inputs;
        const base = side === "in" ? "input" : "output";
        let idx = list.length + 1;
        let name = `${base}_${idx}`;
        while (list.some((p) => p.name === name)) name = `${base}_${++idx}`;
        return side === "in"
          ? { ...n, outputs: [...n.outputs, { name, type: portType }] }
          : { ...n, inputs: [...n.inputs, { name, type: portType }] };
      });
      return { nodes: nextNodes, edges };
    });
  }

  function renameGroupBoundaryPort(side: "in" | "out", portIdx: number, rawName: string) {
    const grpNode = activeOpenGroupNode;
    if (!grpNode?.groupDef) return;
    const list = side === "in" ? grpNode.groupDef.inputs : grpNode.groupDef.outputs;
    const prev = list[portIdx];
    if (!prev) return;
    const clean = rawName.trim().replace(/\s+/g, "_");
    if (!clean || clean === prev.name || list.some((p, i) => i !== portIdx && p.name === clean)) return;
    const oldName = prev.name;
    mutatePipe((p) => ({
      ...p,
      nodes: p.nodes.map((n) => {
        if (n.uid !== grpNode.uid || !n.groupDef) return n;
        const nextInputs =
          side === "in"
            ? n.groupDef.inputs.map((b, i) => (i === portIdx ? { ...b, name: clean } : b))
            : n.groupDef.inputs;
        const nextOutputs =
          side === "out"
            ? n.groupDef.outputs.map((b, i) => (i === portIdx ? { ...b, name: clean } : b))
            : n.groupDef.outputs;
        const nextEdges = n.groupDef.edges.map((e) => {
          if (side === "in" && e.fromNode === GROUP_INPUT_UID && e.fromPortName === oldName) {
            return { ...e, fromPortName: clean };
          }
          if (side === "out" && e.toNode === GROUP_OUTPUT_UID && e.toPortName === oldName) {
            return { ...e, toPortName: clean };
          }
          return e;
        });
        return {
          ...n,
          inputs: nextInputs.map((b) => ({ name: b.name, type: b.type })),
          outputs: nextOutputs.map((b) => ({ name: b.name, type: b.type })),
          groupDef: { ...n.groupDef, inputs: nextInputs, outputs: nextOutputs, edges: nextEdges },
        };
      }),
    }));
  }

  function removeGroupBoundaryPort(side: "in" | "out", portIdx: number) {
    const grpNode = activeOpenGroupNode;
    if (!grpNode?.groupDef) return;
    const list = side === "in" ? grpNode.groupDef.inputs : grpNode.groupDef.outputs;
    const victim = list[portIdx];
    if (!victim) return;
    mutatePipe((p) => {
      const nextNodes = p.nodes.map((n) => {
        if (n.uid !== grpNode.uid || !n.groupDef) return n;
        const nextInputs = side === "in" ? n.groupDef.inputs.filter((_, i) => i !== portIdx) : n.groupDef.inputs;
        const nextOutputs = side === "out" ? n.groupDef.outputs.filter((_, i) => i !== portIdx) : n.groupDef.outputs;
        const nextEdges = n.groupDef.edges.filter((e) => {
          if (side === "in" && e.fromNode === GROUP_INPUT_UID && e.fromPortName === victim.name) return false;
          if (side === "out" && e.toNode === GROUP_OUTPUT_UID && e.toPortName === victim.name) return false;
          return true;
        });
        return {
          ...n,
          inputs: nextInputs.map((b) => ({ name: b.name, type: b.type })),
          outputs: nextOutputs.map((b) => ({ name: b.name, type: b.type })),
          groupDef: { ...n.groupDef, inputs: nextInputs, outputs: nextOutputs, edges: nextEdges },
        };
      });
      // Clean up & re-index external parent wires attached to this group boundary port
      const nextRootEdges = p.edges
        .filter((e) => {
          if (side === "in" && e.toNode === grpNode.uid && e.toPort === portIdx) return false;
          if (side === "out" && e.fromNode === grpNode.uid && e.fromPort === portIdx) return false;
          return true;
        })
        .map((e) => {
          if (side === "in" && e.toNode === grpNode.uid && e.toPort > portIdx) return { ...e, toPort: e.toPort - 1 };
          if (side === "out" && e.fromNode === grpNode.uid && e.fromPort > portIdx) return { ...e, fromPort: e.fromPort - 1 };
          return e;
        });
      return { ...p, nodes: nextNodes, edges: nextRootEdges };
    });
    if (editingBoundaryPort?.side === side && editingBoundaryPort.idx === portIdx) {
      editingBoundaryPort = null;
    }
  }

  function setGroupBoundaryPortType(side: "in" | "out", portIdx: number, nextType: SocketType) {
    const grpNode = activeOpenGroupNode;
    if (!grpNode?.groupDef) return;
    const pinned = nextType !== "Any";
    mutatePipe((p) => ({
      ...p,
      nodes: p.nodes.map((n) => {
        if (n.uid !== grpNode.uid || !n.groupDef) return n;
        const targetList = side === "in" ? n.groupDef.inputs : n.groupDef.outputs;
        const target = targetList[portIdx];
        if (!target) return n;
        // If reset to Auto (`Any`), immediately infer from any currently connected wire!
        let resolvedType: SocketType = nextType;
        if (!pinned) {
          const connected = n.groupDef.edges.find((e) =>
            side === "in"
              ? e.fromNode === GROUP_INPUT_UID && e.fromPortName === target.name
              : e.toNode === GROUP_OUTPUT_UID && e.toPortName === target.name,
          );
          if (connected && connected.type !== "Any") resolvedType = connected.type;
        }
        const nextInputs =
          side === "in"
            ? n.groupDef.inputs.map((b, i) => (i === portIdx ? { ...b, type: resolvedType, pinnedType: pinned } : b))
            : n.groupDef.inputs;
        const nextOutputs =
          side === "out"
            ? n.groupDef.outputs.map((b, i) => (i === portIdx ? { ...b, type: resolvedType, pinnedType: pinned } : b))
            : n.groupDef.outputs;
        return {
          ...n,
          inputs: nextInputs.map((b) => ({ name: b.name, type: b.type })),
          outputs: nextOutputs.map((b) => ({ name: b.name, type: b.type })),
          groupDef: { ...n.groupDef, inputs: nextInputs, outputs: nextOutputs },
        };
      }),
    }));
  }

  function renameActiveGroup(newName: string) {
    const grpNode = activeOpenGroupNode;
    if (!grpNode?.groupDef) return;
    const clean = newName.trim() || grpNode.name;
    mutatePipe((p) => ({
      ...p,
      nodes: p.nodes.map((n) =>
        n.uid === grpNode.uid && n.groupDef
          ? { ...n, name: clean, groupDef: { ...n.groupDef, name: clean } }
          : n,
      ),
    }));
    groupBreadcrumb = groupBreadcrumb.map((c) => (c.uid === grpNode.uid ? { ...c, name: clean } : c));
  }

  function paramSocketType(param: CatalogParam): SocketType {
    if (param.options && param.options.length === 2 && param.options.includes("true") && param.options.includes("false")) {
      return "Bool";
    }
    return "Scalar";
  }

  /** Item 11: Toggle exposing any node parameter as a typed input socket on the canvas node (persisted in meta.exposed_params). */
  function toggleExposeParam(node: GraphNode, param: CatalogParam) {
    const key = param.key;
    const currentlyExposed = Boolean(node.exposedParams?.includes(key));
    mutateActiveCanvas((nodes, edges) => {
      const nextNodes = nodes.map((n) => {
        if (n.uid !== node.uid) return n;
        const prevExp = n.exposedParams ?? [];
        if (currentlyExposed) {
          const nextExp = prevExp.filter((k) => k !== key);
          const nextInputs = n.inputs.filter((p) => p.name !== key);
          return { ...n, exposedParams: nextExp, inputs: nextInputs };
        } else {
          const nextExp = [...new Set([...prevExp, key])];
          const nextInputs = n.inputs.some((p) => p.name === key)
            ? n.inputs
            : [...n.inputs, { name: key, type: paramSocketType(param) }];
          return { ...n, exposedParams: nextExp, inputs: nextInputs };
        }
      });
      const nextEdges = currentlyExposed
        ? edges.filter((e) => {
            if (e.toNode !== node.uid) return true;
            const targetPort = node.inputs[e.toPort];
            return targetPort?.name !== key;
          })
        : edges;
      return { nodes: nextNodes, edges: nextEdges };
    });
  }

  /** Item 12: Collapse 1+ selected nodes into a reusable first-class NodeGroup node with boundary sockets. */
  function groupSelectedNodes(explicitUids?: string[]) {
    if (groupBreadcrumb.length > 0) return; // Keep single-level nesting crisp & predictable.
    const uids = new Set(
      explicitUids && explicitUids.length > 0
        ? explicitUids
        : selectedNodeUids.length > 0
          ? selectedNodeUids
          : selectedNodeUid
            ? [selectedNodeUid]
            : [],
    );
    const picked = activePipe.nodes.filter((n) => uids.has(n.uid) && n.catalogId !== NODE_GROUP_CATALOG_ID);
    if (picked.length === 0) {
      notice = { tone: "info", text: "Select nodes with Shift+Click or Shift+Drag to group them." };
      return;
    }

    const pickedSet = new Set(picked.map((n) => n.uid));
    const avgX = Math.round(picked.reduce((a, n) => a + n.x, 0) / picked.length);
    const avgY = Math.round(picked.reduce((a, n) => a + n.y, 0) / picked.length);
    const minX = Math.min(...picked.map((n) => n.x));
    const minY = Math.min(...picked.map((n) => n.y));

    const innerNodes = picked.map((n) => ({
      uid: n.uid,
      catalogId: n.catalogId,
      name: n.name,
      x: n.x - minX + 290,
      y: n.y - minY + 60,
      params: n.params.map(cloneParam),
      inputs: n.inputs.map((p) => ({ ...p })),
      outputs: n.outputs.map((p) => ({ ...p })),
      exposedParams: n.exposedParams ? [...n.exposedParams] : undefined,
      bypassed: n.bypassed,
    }));
    const maxInnerX = Math.max(290, ...innerNodes.map((n) => n.x));

    const innerEdges = activePipe.edges
      .filter((e) => pickedSet.has(e.fromNode) && pickedSet.has(e.toNode))
      .map((e) => {
        const fn = picked.find((n) => n.uid === e.fromNode)!;
        const tn = picked.find((n) => n.uid === e.toNode)!;
        return {
          id: e.id,
          fromNode: e.fromNode,
          fromPortName: fn.outputs[e.fromPort]?.name ?? "out",
          toNode: e.toNode,
          toPortName: tn.inputs[e.toPort]?.name ?? "in",
          type: e.type,
        };
      });

    // Boundary inputs: group external edges sharing `(fromNode, fromPort)` into ONE fan-out Group Input socket!
    const boundaryInputs: NodeGroupDef["inputs"] = [];
    const boundaryOutputs: NodeGroupDef["outputs"] = [];
    const externalInEdges = activePipe.edges.filter((e) => !pickedSet.has(e.fromNode) && pickedSet.has(e.toNode));
    const externalOutEdges = activePipe.edges.filter((e) => pickedSet.has(e.fromNode) && !pickedSet.has(e.toNode));

    const extInSourceMap = new Map<string, number>();
    for (const e of externalInEdges) {
      const tn = picked.find((n) => n.uid === e.toNode)!;
      const p = tn.inputs[e.toPort];
      if (!p) continue;
      const srcKey = `${e.fromNode}:${e.fromPort}`;
      let bIdx = extInSourceMap.get(srcKey);
      if (bIdx === undefined) {
        let name = p.name;
        let sfx = 2;
        while (boundaryInputs.some((b) => b.name === name)) name = `${p.name}_${sfx++}`;
        bIdx = boundaryInputs.length;
        boundaryInputs.push({ name, type: p.type, innerNodeUid: tn.uid, innerPortName: p.name });
        extInSourceMap.set(srcKey, bIdx);
      }
      const bName = boundaryInputs[bIdx]!.name;
      innerEdges.push({
        id: `gi_${bName}_${tn.uid}_${p.name}`,
        fromNode: GROUP_INPUT_UID,
        fromPortName: bName,
        toNode: tn.uid,
        toPortName: p.name,
        type: p.type,
      });
    }
    if (boundaryInputs.length === 0) {
      for (const n of picked) {
        for (const p of n.inputs) {
          if (!innerEdges.some((ie) => ie.toNode === n.uid && ie.toPortName === p.name)) {
            boundaryInputs.push({ name: p.name, type: p.type, innerNodeUid: n.uid, innerPortName: p.name });
            innerEdges.push({
              id: `gi_${p.name}_${n.uid}_${p.name}`,
              fromNode: GROUP_INPUT_UID,
              fromPortName: p.name,
              toNode: n.uid,
              toPortName: p.name,
              type: p.type,
            });
            if (boundaryInputs.length >= 4) break;
          }
        }
        if (boundaryInputs.length >= 4) break;
      }
    }

    for (const e of externalOutEdges) {
      const fn = picked.find((n) => n.uid === e.fromNode)!;
      const p = fn.outputs[e.fromPort];
      if (!p) continue;
      if (!boundaryOutputs.some((b) => b.innerNodeUid === fn.uid && b.innerPortName === p.name)) {
        let name = p.name;
        let sfx = 2;
        while (boundaryOutputs.some((b) => b.name === name)) name = `${p.name}_${sfx++}`;
        boundaryOutputs.push({ name, type: p.type, innerNodeUid: fn.uid, innerPortName: p.name });
        innerEdges.push({
          id: `go_${fn.uid}_${p.name}_${name}`,
          fromNode: fn.uid,
          fromPortName: p.name,
          toNode: GROUP_OUTPUT_UID,
          toPortName: name,
          type: p.type,
        });
      }
    }
    if (boundaryOutputs.length === 0) {
      for (const n of picked) {
        for (const p of n.outputs) {
          if (!innerEdges.some((ie) => ie.fromNode === n.uid && ie.fromPortName === p.name)) {
            boundaryOutputs.push({ name: p.name, type: p.type, innerNodeUid: n.uid, innerPortName: p.name });
            innerEdges.push({
              id: `go_${n.uid}_${p.name}_${p.name}`,
              fromNode: n.uid,
              fromPortName: p.name,
              toNode: GROUP_OUTPUT_UID,
              toPortName: p.name,
              type: p.type,
            });
            if (boundaryOutputs.length >= 4) break;
          }
        }
        if (boundaryOutputs.length >= 4) break;
      }
    }

    const groupUid = `grp${++nodeSeq}`;
    const groupName = picked.length === 1 ? `${picked[0]!.name} Group` : `Node Group (${picked.length})`;
    const groupDef: NodeGroupDef = {
      id: groupUid,
      name: groupName,
      desc: `Reusable group of ${picked.length} node${picked.length === 1 ? "" : "s"}`,
      nodes: innerNodes,
      edges: innerEdges,
      inputs: boundaryInputs,
      outputs: boundaryOutputs,
      inputPos: { x: 40, y: 110 },
      outputPos: { x: maxInnerX + 260, y: 110 },
    };

    const groupNode: GraphNode = {
      uid: groupUid,
      catalogId: NODE_GROUP_CATALOG_ID,
      name: groupName,
      source: "Daedalus",
      category: "Pose & Geometry",
      x: avgX,
      y: avgY,
      inputs: boundaryInputs.map((b) => ({ name: b.name, type: b.type })),
      outputs: boundaryOutputs.map((b) => ({ name: b.name, type: b.type })),
      params: [],
      groupDef,
    };

    mutatePipe((p) => {
      const remainingNodes = p.nodes.filter((n) => !pickedSet.has(n.uid));
      const nextEdges: GraphEdge[] = [];
      const seenGroupIn = new Set<string>();
      for (const e of p.edges) {
        const fromIn = pickedSet.has(e.fromNode);
        const toIn = pickedSet.has(e.toNode);
        if (fromIn && toIn) continue;
        if (!fromIn && !toIn) {
          nextEdges.push(e);
          continue;
        }
        if (!fromIn && toIn) {
          const bIdx = extInSourceMap.get(`${e.fromNode}:${e.fromPort}`);
          if (bIdx !== undefined) {
            const key = `${e.fromNode}:${e.fromPort}>${groupUid}:${bIdx}`;
            if (!seenGroupIn.has(key)) {
              seenGroupIn.add(key);
              nextEdges.push({ ...e, toNode: groupUid, toPort: bIdx });
            }
          }
        } else if (fromIn && !toIn) {
          const fn = picked.find((n) => n.uid === e.fromNode);
          const portName = fn?.outputs[e.fromPort]?.name;
          const bIdx = boundaryOutputs.findIndex((b) => b.innerNodeUid === e.fromNode && b.innerPortName === portName);
          if (bIdx >= 0) nextEdges.push({ ...e, fromNode: groupUid, fromPort: bIdx });
        }
      }
      return { ...p, nodes: [...remainingNodes, groupNode], edges: nextEdges };
    });
    selectedNodeUid = groupUid;
    selectedNodeUids = [groupUid];
    notice = { tone: "ok", text: `Grouped ${picked.length} node${picked.length === 1 ? "" : "s"} into "${groupName}". Double-click to open.` };
  }

  /** Expands a Node Group back onto the root canvas, cleanly restoring every internal node and all internal/external edges. */
  function ungroupNode(groupNode: GraphNode) {
    if (groupNode.catalogId !== NODE_GROUP_CATALOG_ID || !groupNode.groupDef) return;
    const def = groupNode.groupDef;
    if (groupBreadcrumb.some((b) => b.uid === groupNode.uid)) {
      groupBreadcrumb = [];
    }
    const minInnerX = def.nodes.length > 0 ? Math.min(...def.nodes.map((n) => n.x)) : 0;
    const minInnerY = def.nodes.length > 0 ? Math.min(...def.nodes.map((n) => n.y)) : 0;
    const existingUids = new Set(activePipe.nodes.map((n) => n.uid));
    const uidMap = new Map<string, string>();
    const restoredNodes: GraphNode[] = def.nodes.map((inner) => {
      let nextUid = inner.uid;
      while (existingUids.has(nextUid) || [...uidMap.values()].includes(nextUid)) {
        nextUid = `n${++nodeSeq}`;
      }
      uidMap.set(inner.uid, nextUid);
      const cat = allCatalog.find((c) => c.id === inner.catalogId);
      return {
        uid: nextUid,
        catalogId: inner.catalogId,
        name: inner.name,
        source: cat?.source ?? "Daedalus",
        category: cat?.category ?? boardGroup(inner.catalogId),
        x: Math.max(16, Math.round(groupNode.x + (inner.x - minInnerX))),
        y: Math.max(16, Math.round(groupNode.y + (inner.y - minInnerY))),
        inputs: inner.inputs.map((p) => ({ ...p })),
        outputs: inner.outputs.map((p) => ({ ...p })),
        params: inner.params.map(cloneParam),
        ...(inner.exposedParams ? { exposedParams: [...inner.exposedParams] } : {}),
        ...(inner.bypassed ? { bypassed: true } : {}),
      };
    });
    const byRestoredUid = new Map(restoredNodes.map((n) => [n.uid, n]));
    const restoredEdges: GraphEdge[] = [];
    const seenEdge = new Set<string>();
    const pushEdge = (fromNode: string, fromPort: number, toNode: string, toPort: number, type: SocketType) => {
      if (fromPort < 0 || toPort < 0) return;
      const key = `${fromNode}:${fromPort}>${toNode}:${toPort}`;
      if (seenEdge.has(key)) return;
      seenEdge.add(key);
      restoredEdges.push({ id: `e${++nodeSeq}`, fromNode, fromPort, toNode, toPort, type });
    };

    // 1. Internal node-to-node edges
    for (const ie of def.edges) {
      if (ie.fromNode === GROUP_INPUT_UID || ie.toNode === GROUP_OUTPUT_UID) continue;
      const fnUid = uidMap.get(ie.fromNode);
      const tnUid = uidMap.get(ie.toNode);
      if (!fnUid || !tnUid) continue;
      const fn = byRestoredUid.get(fnUid);
      const tn = byRestoredUid.get(tnUid);
      if (!fn || !tn) continue;
      const fp = fn.outputs.findIndex((p) => p.name === ie.fromPortName);
      const tp = tn.inputs.findIndex((p) => p.name === ie.toPortName);
      pushEdge(fnUid, fp, tnUid, tp, ie.type);
    }

    // 2. Reconnect external edges entering/leaving the group through boundary sockets
    mutatePipe((p) => {
      const keptNodes = p.nodes.filter((n) => n.uid !== groupNode.uid);
      const nextEdges: GraphEdge[] = [];
      for (const e of p.edges) {
        if (e.toNode === groupNode.uid) {
          const bIn = def.inputs[e.toPort];
          if (!bIn) continue;
          const fanOuts = def.edges.filter((ie) => ie.fromNode === GROUP_INPUT_UID && ie.fromPortName === bIn.name);
          if (fanOuts.length > 0) {
            for (const fo of fanOuts) {
              const tnUid = uidMap.get(fo.toNode);
              const tn = tnUid ? byRestoredUid.get(tnUid) : undefined;
              const tp = tn ? tn.inputs.findIndex((pt) => pt.name === fo.toPortName) : -1;
              if (tnUid && tp >= 0) pushEdge(e.fromNode, e.fromPort, tnUid, tp, e.type);
            }
          } else if (bIn.innerNodeUid && bIn.innerPortName) {
            const tnUid = uidMap.get(bIn.innerNodeUid);
            const tn = tnUid ? byRestoredUid.get(tnUid) : undefined;
            const tp = tn ? tn.inputs.findIndex((pt) => pt.name === bIn.innerPortName) : -1;
            if (tnUid && tp >= 0) pushEdge(e.fromNode, e.fromPort, tnUid, tp, e.type);
          }
        } else if (e.fromNode === groupNode.uid) {
          const bOut = def.outputs[e.fromPort];
          if (!bOut) continue;
          const srcs = def.edges.filter((ie) => ie.toNode === GROUP_OUTPUT_UID && ie.toPortName === bOut.name);
          if (srcs.length > 0) {
            for (const src of srcs) {
              const fnUid = uidMap.get(src.fromNode);
              const fn = fnUid ? byRestoredUid.get(fnUid) : undefined;
              const fp = fn ? fn.outputs.findIndex((pt) => pt.name === src.fromPortName) : -1;
              if (fnUid && fp >= 0) pushEdge(fnUid, fp, e.toNode, e.toPort, e.type);
            }
          } else if (bOut.innerNodeUid && bOut.innerPortName) {
            const fnUid = uidMap.get(bOut.innerNodeUid);
            const fn = fnUid ? byRestoredUid.get(fnUid) : undefined;
            const fp = fn ? fn.outputs.findIndex((pt) => pt.name === bOut.innerPortName) : -1;
            if (fnUid && fp >= 0) pushEdge(fnUid, fp, e.toNode, e.toPort, e.type);
          }
        } else {
          nextEdges.push(e);
        }
      }
      return {
        ...p,
        nodes: [...keptNodes, ...restoredNodes],
        edges: [...nextEdges, ...restoredEdges],
      };
    });
    selectedNodeUids = restoredNodes.map((n) => n.uid);
    selectedNodeUid = restoredNodes[0]?.uid ?? "";
    notice = { tone: "ok", text: `Ungrouped "${groupNode.name}" into ${restoredNodes.length} node${restoredNodes.length === 1 ? "" : "s"}.` };
  }

  function openNodeGroup(node: GraphNode) {
    if (node.catalogId !== NODE_GROUP_CATALOG_ID || !node.groupDef) return;
    groupBreadcrumb = [...groupBreadcrumb, { uid: node.uid, name: node.name }];
    selectedNodeUid = node.groupDef.nodes[0]?.uid ?? "";
    selectedNodeUids = [];
    ctxMenu = null;
  }

  function exitToRootGraph() {
    groupBreadcrumb = [];
    selectedNodeUids = [];
    ctxMenu = null;
  }

  function saveNodeGroupToLibrary(node: GraphNode) {
    if (!node.groupDef) return;
    const savedDef: NodeGroupDef = { ...node.groupDef, name: node.name };
    customGroups = saveCustomGroup(savedDef);
    openCategories = { ...openCategories, __node_groups__: true };
    notice = { tone: "ok", text: `Saved "${node.name}" to Custom Group Library.` };
  }

  function insertCustomGroup(def: NodeGroupDef, atX?: number, atY?: number) {
    if (groupBreadcrumb.length > 0) exitToRootGraph();
    const uid = `grp${++nodeSeq}`;
    const cloned: NodeGroupDef = JSON.parse(JSON.stringify(def));
    cloned.id = uid;
    const node: GraphNode = {
      uid,
      catalogId: NODE_GROUP_CATALOG_ID,
      name: def.name,
      source: "Daedalus",
      category: "Pose & Geometry",
      x: Math.round(atX ?? (180 - panX) / zoom),
      y: Math.round(atY ?? (120 - panY) / zoom),
      inputs: cloned.inputs.map((b) => ({ name: b.name, type: b.type })),
      outputs: cloned.outputs.map((b) => ({ name: b.name, type: b.type })),
      params: [],
      groupDef: cloned,
    };
    mutatePipe((p) => ({ ...p, nodes: [...p.nodes, node] }));
    selectedNodeUid = uid;
    selectedNodeUids = [uid];
    notice = { tone: "ok", text: `Inserted custom group "${def.name}".` };
  }

  function duplicateNode(uid: string) {
    if (uid === GROUP_INPUT_UID || uid === GROUP_OUTPUT_UID) return;
    const src = canvasNodes.find((n) => n.uid === uid);
    if (!src) return;
    const nextUid = `n${++nodeSeq}`;
    const copy: GraphNode = {
      ...src,
      uid: nextUid,
      x: src.x + 36,
      y: src.y + 36,
      inputs: src.inputs.map((p) => ({ ...p })),
      outputs: src.outputs.map((p) => ({ ...p })),
      params: src.params.map(cloneParam),
      exposedParams: src.exposedParams ? [...src.exposedParams] : undefined,
      groupDef: src.groupDef ? JSON.parse(JSON.stringify(src.groupDef)) : undefined,
    };
    mutateActiveCanvas((nodes, edges) => ({ nodes: [...nodes, copy], edges }));
    selectedNodeUid = nextUid;
    selectedNodeUids = [nextUid];
  }

  function toggleBypassNode(uid: string) {
    if (uid === GROUP_INPUT_UID || uid === GROUP_OUTPUT_UID) return;
    mutateActiveCanvas((nodes, edges) => ({
      nodes: nodes.map((n) => (n.uid === uid ? { ...n, bypassed: !n.bypassed } : n)),
      edges,
    }));
  }

  function deleteNodeByUid(uid: string) {
    if (uid === GROUP_INPUT_UID || uid === GROUP_OUTPUT_UID) return;
    mutateActiveCanvas((nodes, edges) => ({
      nodes: nodes.filter((n) => n.uid !== uid),
      edges: edges.filter((e) => e.fromNode !== uid && e.toNode !== uid),
    }));
    if (selectedNodeUid === uid) selectedNodeUid = "";
    selectedNodeUids = selectedNodeUids.filter((u) => u !== uid);
  }

  function fitGraphView() {
    const nodes = canvasNodes;
    if (nodes.length === 0) {
      panX = 18;
      panY = 20;
      zoom = 0.86;
      return;
    }
    const minX = Math.min(...nodes.map((n) => n.x));
    const minY = Math.min(...nodes.map((n) => n.y));
    const maxX = Math.max(...nodes.map((n) => n.x + NODE_W));
    const maxY = Math.max(...nodes.map((n) => n.y + 140));
    const w = Math.max(240, maxX - minX + 80);
    const h = Math.max(180, maxY - minY + 80);
    const vw = Math.max(400, canvasW || 880);
    const vh = Math.max(300, canvasH || 480);
    const nextZoom = Math.max(0.45, Math.min(1.15, Math.min(vw / w, vh / h)));
    zoom = Number(nextZoom.toFixed(2));
    panX = Math.round((vw - (maxX - minX) * zoom) / 2 - minX * zoom);
    panY = Math.round((vh - (maxY - minY) * zoom) / 2 - minY * zoom);
  }

  function findFreeNodeSlot(prefX: number, prefY: number): { x: number; y: number } {
    const overlaps = (cx: number, cy: number) =>
      canvasNodes.some((n) => Math.abs(n.x - cx) < NODE_W + 18 && Math.abs(n.y - cy) < 128);
    if (!overlaps(prefX, prefY)) return { x: Math.round(prefX), y: Math.round(prefY) };
    // Try neat grid slots in the visible area first, then below existing nodes
    for (let row = 0; row < 6; row++) {
      for (let col = 0; col < 5; col++) {
        const cx = Math.round(40 + col * (NODE_W + 36));
        const cy = Math.round(280 + row * 150);
        if (!overlaps(cx, cy)) return { x: cx, y: cy };
      }
    }
    const maxY = canvasNodes.reduce((m, n) => Math.max(m, n.y), 120);
    return { x: Math.round(prefX), y: Math.round(maxY + 160) };
  }

  function addNodeFromCatalog(def: CatalogNode) {
    const uid = `n${++nodeSeq}`;
    const offset = (canvasNodes.length % 5) * 28;
    const slot = findFreeNodeSlot((160 - panX) / zoom + offset, (100 - panY) / zoom + offset);
    const newNode: GraphNode = {
      uid,
      catalogId: def.id,
      name: def.name,
      source: def.source,
      category: def.category,
      x: slot.x,
      y: slot.y,
      inputs: ensureCalibrationExtrinsicsPorts(def.id, def.inputs.map((p) => ({ ...p }))),
      outputs: def.outputs.map((p) => ({ ...p })),
      params: def.params.map((p) => {
        const cloned = cloneParam(p);
        if (isOrionSubscribe(def.id) && p.key === "topic") {
          const firstTopic = orionTopicChoices[0]?.topic;
          if (firstTopic) cloned.text = firstTopic;
        } else if (isOrionPublish(def.id) && p.key === "topic") {
          cloned.text = `vision.${activePipe.id || "pipeline"}.output`;
        }
        return cloned;
      }),
    };
    mutateActiveCanvas((nodes, edges) => ({ nodes: [...nodes, newNode], edges }));
    selectedNodeUid = uid;
    selectedNodeUids = [uid];
    // Item 13: Never hijack the user out of Simple Mode on node click — show node details inline with an explicit "Edit in Graph" button!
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

  // ── Graph Editor Tools: Stage Preview, Frames, Reroutes, Layout, Orion Pub/Sub & Unified Depth ──
  let tappedStage = $state<{ nodeUid: string; portName: string } | null>(null);
  const tappedStageNode = $derived(
    tappedStage ? canvasNodes.find((n) => n.uid === tappedStage!.nodeUid) ?? null : null,
  );
  const tappedStageNodeIndex = $derived.by((): number | null => {
    const tn = tappedStageNode;
    if (!tn) return null;
    const direct = /^n(\d+)$/i.exec(tn.uid.trim());
    if (direct) return Number(direct[1]);
    const doc = boardPlans[activePipe.id];
    if (doc && Array.isArray(doc.nodes)) {
      const byUid = doc.nodes.findIndex((dn) => dn.uid === tn.uid);
      if (byUid >= 0) return byUid;
      const byCat = doc.nodes.findIndex((dn) => dn.catalogId === tn.catalogId);
      if (byCat >= 0) return byCat;
    }
    const idx = activePipe.nodes.findIndex((n) => n.uid === tn.uid);
    return idx >= 0 ? idx : null;
  });
  function openStagePreview(node: GraphNode, portName?: string) {
    const p = portName || node.outputs[0]?.name || "output";
    tappedStage = { nodeUid: node.uid, portName: p };
    selectedNodeUid = node.uid;
  }

  // Hovering a wire gently emphasizes its stroke without ever graying/dimming nodes on click!
  let hoveredEdgeId = $state<string | null>(null);

  // Snap to Grid & Ctrl+F Graph Node Search
  let snapToGrid = $state(false);
  let showGraphSearch = $state(false);
  let graphSearchQuery = $state("");
  let graphSearchInputEl = $state<HTMLInputElement | null>(null);
  const graphSearchMatches = $derived.by(() => {
    const q = graphSearchQuery.trim().toLowerCase();
    return canvasNodes.filter(
      (n) => !q || n.name.toLowerCase().includes(q) || n.catalogId.toLowerCase().includes(q) || n.category.toLowerCase().includes(q),
    );
  });
  function jumpToGraphNode(node: GraphNode) {
    selectedNodeUid = node.uid;
    selectedNodeUids = [node.uid];
    const cw = canvasW > 0 ? canvasW : 920;
    const ch = canvasH > 0 ? canvasH : 520;
    panX = Math.round(cw / 2 - (node.x + NODE_W / 2) * zoom);
    panY = Math.round(ch / 2 - (node.y + 60) * zoom);
    showGraphSearch = false;
  }

  // Comment Frames (`metadata.frames`) — active drags run in rAF direct-DOM (zero Svelte churn!)
  let frameSeq = 0;
  let editingFrameId = $state<string | null>(null);

  const activeFrames = $derived<GraphFrame[]>(groupBreadcrumb.length === 0 ? (activePipe.frames ?? []) : []);
  const activeReroutes = $derived<Record<string, GraphReroute[]>>(groupBreadcrumb.length === 0 ? (activePipe.reroutes ?? {}) : {});

  function addCommentFrame(x?: number, y?: number) {
    const selNodes = canvasNodes.filter((n) => selectedNodeUids.includes(n.uid) || n.uid === selectedNodeUid);
    let fx = x ?? 20;
    let fy = y ?? 20;
    let fw = 380;
    let fh = 240;
    if (x === undefined && selNodes.length > 0) {
      const minX = Math.min(...selNodes.map((n) => n.x));
      const minY = Math.min(...selNodes.map((n) => n.y));
      const maxX = Math.max(...selNodes.map((n) => n.x + NODE_W));
      const maxY = Math.max(...selNodes.map((n) => n.y + 150));
      fx = Math.round(minX - 24);
      fy = Math.round(minY - 42);
      fw = Math.max(280, Math.round(maxX - minX + 48));
      fh = Math.max(200, Math.round(maxY - minY + 66));
    }
    const id = `frm_${Date.now().toString(36)}_${++frameSeq}`;
    const color = FRAME_COLORS[(activeFrames.length + 1) % FRAME_COLORS.length]!.color;
    const frame: GraphFrame = { id, title: `Region ${activeFrames.length + 1}`, color, x: fx, y: fy, w: fw, h: fh };
    mutatePipe((p) => ({ ...p, frames: [...(p.frames ?? []), frame] }));
    editingFrameId = id;
  }

  function updateCommentFrame(frameId: string, patch: Partial<GraphFrame>) {
    mutatePipe((p) => ({
      ...p,
      frames: (p.frames ?? []).map((f) => (f.id === frameId ? { ...f, ...patch } : f)),
    }));
  }

  function deleteCommentFrame(frameId: string) {
    mutatePipe((p) => ({
      ...p,
      frames: (p.frames ?? []).filter((f) => f.id !== frameId),
    }));
    if (editingFrameId === frameId) editingFrameId = null;
  }

  // Wire Reroute / Junction Dots (`metadata.reroutes`)
  let rerouteSeq = 0;

  function insertRerouteDot(edgeId: string, gx?: number, gy?: number) {
    if (groupBreadcrumb.length > 0) return;
    const ed = activePipe.edges.find((e) => e.id === edgeId);
    if (!ed) return;
    const fn = activePipe.nodes.find((n) => n.uid === ed.fromNode);
    const tn = activePipe.nodes.find((n) => n.uid === ed.toNode);
    if (!fn || !tn) return;
    const p1 = portPos(fn, "out", ed.fromPort);
    const p2 = portPos(tn, "in", ed.toPort);
    const x = snapCoord(gx ?? (p1.x + p2.x) / 2, snapToGrid);
    const y = snapCoord(gy ?? (p1.y + p2.y) / 2, snapToGrid);
    const dot: GraphReroute = { id: `rr_${++rerouteSeq}`, x, y };
    mutatePipe((p) => {
      const prev = p.reroutes ?? {};
      const nextList = [...(prev[edgeId] ?? []), dot].sort((a, b) => a.x - b.x);
      return { ...p, reroutes: { ...prev, [edgeId]: nextList } };
    });
  }

  function removeRerouteDot(edgeId: string, dotId: string) {
    mutatePipe((p) => {
      const prev = p.reroutes ?? {};
      const rem = (prev[edgeId] ?? []).filter((d) => d.id !== dotId);
      const next = { ...prev };
      if (rem.length > 0) next[edgeId] = rem;
      else delete next[edgeId];
      return { ...p, reroutes: next };
    });
  }

  // Align / Distribute helpers for 2+ selected nodes
  function applyAlign(mode: "left" | "top" | "distribute-h") {
    const uids = selectedNodeUids.length >= 2 ? selectedNodeUids : selectedNodeUid ? [selectedNodeUid] : [];
    const pos = alignSelectedNodes(canvasNodes, uids, mode);
    if (pos.size === 0) return;
    mutateActiveCanvas((nodes, edges) => ({
      nodes: nodes.map((n) => (pos.has(n.uid) ? { ...n, ...pos.get(n.uid)! } : n)),
      edges,
    }));
  }

  // ── Live Board Tag Map (`board.pipeline.tag_map` <-> Orion `field.tag_map`) ────────────────
  let boardTagMap = $state<BoardTagMapState | null>(null);
  let tagMapBusy = $state(false);

  $effect(() => {
    const bid = boardId;
    if (!bid || !online) {
      boardTagMap = null;
      return;
    }
    let alive = true;
    void fetchBoardTagMap(bid).then((res) => {
      if (alive && res) boardTagMap = res;
    });
    const onChanged = (e: Event) => {
      const ce = e as CustomEvent<{ boardId?: string; state?: BoardTagMapState }>;
      if (ce.detail?.boardId === bid && ce.detail.state) {
        boardTagMap = ce.detail.state;
      }
    };
    window.addEventListener(TAG_MAP_CHANGED_EVENT, onChanged);
    return () => {
      alive = false;
      window.removeEventListener(TAG_MAP_CHANGED_EVENT, onChanged);
    };
  });

  async function applyBoardTagMapPreset(presetId: string) {
    if (!boardId || tagMapBusy) return;
    tagMapBusy = true;
    try {
      const next = await setBoardTagMap(boardId, { preset: presetId });
      if (next) {
        boardTagMap = next;
        notice = { tone: "ok", text: `Board Tag Map updated: ${next.name} (${next.tag_count} tags) published to field.tag_map.` };
      } else {
        notice = { tone: "info", text: `Selected Tag Map preset "${presetId}" (board.pipeline.tag_map unavailable on this firmware).` };
      }
    } finally {
      tagMapBusy = false;
    }
  }

  // ── Real Orion Pub/Sub Topics & Discovered Peer Boards ──────────────────────────────────────
  type PipeChannelInfo = { pipeline: string; channel: string; topic: string; type: SocketType; running: boolean; rateHz?: number | null; peer?: string };
  let boardChannels = $state<PipeChannelInfo[]>([]);

  $effect(() => {
    const bid = boardId;
    const isOnline = online;
    if (!bid || !isOnline || daedalusRpcMissingFor === bid) {
      boardChannels = [];
      return;
    }
    let alive = true;
    void (async () => {
      try {
        const res = tryParseJson(await call<unknown>("board.pipeline.channels", { id: bid }));
        if (!alive || !res) return;
        const list = Array.isArray(res) ? res : Array.isArray(res.channels) ? res.channels : [];
        const parsed: PipeChannelInfo[] = [];
        for (const item of list) {
          if (item && typeof item === "object") {
            const p = String((item as any).pipeline ?? (item as any).graph ?? "");
            const ch = String((item as any).channel ?? (item as any).name ?? "");
            const top = String((item as any).topic ?? (p && ch ? `vision.${p}.${ch}` : ch));
            if (top) {
              parsed.push({
                pipeline: p,
                channel: ch || top,
                topic: top,
                type: parseSocketType(String((item as any).type ?? ch)),
                running: Boolean((item as any).running ?? runningPipeIds.includes(p)),
              });
            }
          }
        }
        boardChannels = parsed;
      } catch {
        // Optional board RPC; local pipeline Orion topics below always populate cleanly.
      }
    })();
    return () => {
      alive = false;
    };
  });

  const orionPeers = $derived.by(() => {
    const peers: { value: string; label: string }[] = [
      { value: "local", label: `This Board (${boardName})` },
    ];
    for (const d of inventory().devices) {
      if (d.id === boardId) continue;
      if (d.identity.state !== "running" || d.presence !== "online") continue;
      const addr = d.ip || d.mdns_host || d.id;
      const lbl = d.label || d.name || d.identity.name || d.id;
      peers.push({ value: addr, label: `${lbl}${d.ip ? ` (${d.ip})` : d.mdns_host ? ` (${d.mdns_host})` : ""}` });
    }
    return peers;
  });

  const orionTopicChoices = $derived.by((): PipeChannelInfo[] => {
    const seen = new Set<string>();
    const out: PipeChannelInfo[] = [];
    const push = (c: PipeChannelInfo) => {
      if (!c.topic || seen.has(c.topic)) return;
      seen.add(c.topic);
      out.push(c);
    };
    for (const c of boardChannels) push(c);
    for (const p of pipelines) {
      const running = runningPipeIds.includes(p.id);
      for (const n of p.nodes) {
        if (isOrionPublish(n.catalogId)) {
          const top = nodeStringParam(n, "topic", "") || `vision.${p.id}.${nodeStringParam(n, "channel", "output")}`;
          push({ pipeline: p.id, channel: top, topic: top, type: "Any", running });
        }
      }
      const lo = p.id.toLowerCase();
      if (lo.includes("apriltag")) {
        push({ pipeline: p.id, channel: "detections", topic: `vision.${p.id}.detections`, type: "Detections", running });
        push({ pipeline: p.id, channel: "refined_corners", topic: `vision.${p.id}.refined_corners`, type: "Detections", running });
        push({ pipeline: p.id, channel: "poses", topic: `vision.${p.id}.poses`, type: "Pose", running });
      } else if (lo.includes("localization")) {
        push({ pipeline: p.id, channel: "robot_pose", topic: `vision.${p.id}.robot_pose`, type: "Pose", running });
        push({ pipeline: p.id, channel: "camera_pose", topic: `vision.${p.id}.camera_pose`, type: "Pose", running });
      } else if (lo.includes("feature")) {
        push({ pipeline: p.id, channel: "tracks", topic: `vision.${p.id}.tracks`, type: "Detections", running });
      } else if (lo.includes("depth")) {
        push({ pipeline: p.id, channel: "depth", topic: `vision.${p.id}.depth`, type: "Frame", running });
      } else if (lo.includes("map")) {
        push({ pipeline: p.id, channel: "pose", topic: `vision.${p.id}.pose`, type: "Pose", running });
        push({ pipeline: p.id, channel: "map", topic: `vision.${p.id}.map`, type: "Mesh", running });
      } else {
        push({ pipeline: p.id, channel: "output", topic: `vision.${p.id}.output`, type: "Any", running });
      }
    }
    // Always include standard Orion topics so searchable dropdown offers instant suggestions even before runs start.
    const commonDefaults: { topic: string; type: SocketType }[] = [
      { topic: "field.tag_map", type: "Scalar" },
      { topic: "vision.apriltag-live.detections", type: "Detections" },
      { topic: "vision.apriltag-live.refined_corners", type: "Detections" },
      { topic: "vision.apriltag-live.poses", type: "Pose" },
      { topic: "vision.localization-live.robot_pose", type: "Pose" },
      { topic: "vision.localization-live.camera_pose", type: "Pose" },
      { topic: "vision.mapping-3d-live.pose", type: "Pose" },
      { topic: "vision.mapping-3d-live.map", type: "Mesh" },
      { topic: "vision.depth-live.depth", type: "Frame" },
      { topic: "vision.features-live.tracks", type: "Detections" },
      { topic: "vision.cam1.camera_pose", type: "Pose" },
      { topic: "vision.ml-live.output", type: "Detections" },
      { topic: "trigger.mapping.reset", type: "Bool" },
      { topic: "trigger.mapping.pause", type: "Bool" },
    ];
    for (const def of commonDefaults) {
      push({ pipeline: "orion", channel: def.topic, topic: def.topic, type: def.type, running: false });
    }
    return out;
  });

  const orionComboOptions = $derived.by((): OrionComboOption[] =>
    orionTopicChoices.map((c) => ({
      topic: c.topic,
      type: c.type,
      peer: c.peer,
      rateHz: c.rateHz ?? null,
      running: c.running,
    })),
  );

  const activePoseFuseNode = $derived(
    canvasNodes.find((n) => n.catalogId === "eidos:localization.multi_pose_fuse") ?? null,
  );

  /** Spawns a new `orion.subscribe` node and wires it into the next free `pose_0`..`pose_3` input
   *  on `eidos:localization.multi_pose_fuse` (adding `pose_N` if all 4 are wired). */
  function addOrionPoseInput(targetFuse?: GraphNode | null) {
    const fuse = targetFuse ?? activePoseFuseNode;
    if (!fuse) return;
    const wiredPorts = new Set(
      canvasEdges.filter((e) => e.toNode === fuse.uid).map((e) => e.toPort),
    );
    let portIdx = fuse.inputs.findIndex((p, idx) => /^pose_\d+$/.test(p.name) && !wiredPorts.has(idx));
    let nextInputs = fuse.inputs;
    if (portIdx < 0) {
      const existingPoseCount = fuse.inputs.filter((p) => /^pose_\d+$/.test(p.name)).length;
      portIdx = fuse.inputs.length;
      nextInputs = [...fuse.inputs, { name: `pose_${existingPoseCount}`, type: "Pose" as SocketType }];
    }
    const existingSubs = canvasNodes.filter((n) => isOrionSubscribe(n.catalogId));
    const subX = Math.max(24, fuse.x - 290);
    const subY =
      existingSubs.length > 0
        ? Math.max(...existingSubs.map((s) => s.y)) + 152
        : Math.max(24, fuse.y + portIdx * 110);
    const subUid = `n${++nodeSeq}`;
    const subNode = makeNode(subUid, "orion.subscribe", subX, subY);
    setParamText(subNode, "topic", `vision.cam${portIdx}.camera_pose`);
    const newEdge: GraphEdge = {
      id: `e${++nodeSeq}`,
      fromNode: subUid,
      fromPort: 0,
      toNode: fuse.uid,
      toPort: portIdx,
      type: "Pose",
    };
    mutatePipe((p) => ({
      ...p,
      nodes: [
        ...p.nodes.map((n) => (n.uid === fuse.uid ? { ...n, inputs: nextInputs } : n)),
        subNode,
      ],
      edges: [...p.edges, newEdge],
    }));
    selectedNodeUid = subUid;
    selectedNodeUids = [subUid];
    notice = {
      tone: "ok",
      text: `Added Orion pose input wired to ${fuse.name} (${nextInputs[portIdx]?.name ?? `pose_${portIdx}`}).`,
    };
  }

  function resolveOrionTopic(node: GraphNode, fallback: string): string {
    const direct = nodeStringParam(node, "topic", "").trim();
    const src = nodeStringParam(node, "source_pipeline", "").trim();
    const ch = nodeStringParam(node, "channel", "").trim();
    // Always prioritize a real explicit `topic` over legacy `"out"` placeholder defaults
    if (direct && direct.toLowerCase() !== "out") return direct;
    if (src && ch && ch.toLowerCase() !== "out") return `vision.${src}.${ch}`;
    if (ch && ch.toLowerCase() !== "out") return ch.includes(".") ? ch : `vision.${activePipe.id || "pipeline"}.${ch}`;
    if (direct) return direct;
    if (ch) return ch;
    return fallback;
  }

  /** Detects duplicate Orion Publish topics within the current graph OR across active running pipelines. */
  const orionTopicClashes = $derived.by(() => {
    const counts = new Map<string, number>();
    const nodeTopics = new Map<string, string>();
    const fallback = `vision.${activePipe.id || "pipeline"}.output`;
    const record = (topicStr: string) => {
      const k = topicStr.trim().toLowerCase();
      if (!k) return;
      counts.set(k, (counts.get(k) ?? 0) + 1);
    };
    for (const n of canvasNodes) {
      if (!isOrionPublish(n.catalogId)) continue;
      const t = resolveOrionTopic(n, fallback).trim();
      if (!t) continue;
      nodeTopics.set(n.uid, t.toLowerCase());
      record(t);
    }
    // Also count Orion Publish topics on OTHER active running pipelines so cross-pipeline topic clashes surface!
    for (const p of pipelines) {
      if (p.id === activePipe.id || !runningPipeIds.includes(p.id)) continue;
      for (const n of p.nodes) {
        if (!isOrionPublish(n.catalogId)) continue;
        const t = resolveOrionTopic(n, `vision.${p.id}.output`).trim();
        if (t) record(t);
      }
    }
    const clashingTopics = new Set<string>();
    for (const [k, cnt] of counts.entries()) {
      if (cnt >= 2) clashingTopics.add(k);
    }
    const clashingNodeUids = new Set<string>();
    for (const [uid, k] of nodeTopics.entries()) {
      if (clashingTopics.has(k)) clashingNodeUids.add(uid);
    }
    return { clashingTopics, clashingNodeUids };
  });

  function setOrionSubscribeBinding(node: GraphNode, peer: string, topicName: string) {
    setNodeBindingParam(node, "peer", "Board / Peer", peer || "local", []);
    setNodeBindingParam(node, "topic", "Orion Topic", topicName, []);
  }

  function setOrionPublishTopic(node: GraphNode, topicName: string) {
    const clean = topicName.trim() || `vision.${activePipe.id || "pipeline"}.output`;
    setNodeBindingParam(node, "topic", "Orion Topic", clean, []);
    // Keep legacy `channel` in sync if the stored node came from an older `daedalus:pipeline.publish` doc
    if (node.params.some((p) => p.key === "channel")) {
      const suffix = clean.split(".").pop() || clean;
      setNodeBindingParam(node, "channel", "Channel", suffix, []);
    }
  }

  // ── Unified `depth-live` Camera Input Mode (Mono | Dual-Cam Stereo | SBS Stereo | Adaptive Conditional) ──
  type DepthInputMode = "mono" | "stereo_dual" | "stereo_sbs" | "adaptive";

  const currentDepthInputMode = $derived.by((): DepthInputMode => {
    const nodes = activePipe.nodes;
    const hasStereo = nodes.some((n) => n.catalogId.toLowerCase().includes("depth.stereo"));
    const hasMono = nodes.some((n) => n.catalogId.toLowerCase().includes("depth.mono"));
    const hasLogic = nodes.some((n) => n.catalogId.toLowerCase().includes("logic.switch") || n.catalogId.toLowerCase().includes("logic.coalesce"));
    if ((hasStereo && hasMono) || hasLogic) return "adaptive";
    if (nodes.some((n) => n.catalogId.toLowerCase().includes("split_sbs"))) return "stereo_sbs";
    const camCount = nodes.filter((n) => isSingleCamNode(n.catalogId)).length;
    if (nodes.some((n) => isStereoCamNode(n.catalogId)) || camCount >= 2) return "stereo_dual";
    const depthNode = nodes.find((n) => isMultiCamDepthNode(n.catalogId));
    const depthCamSockets = depthNode ? depthNode.inputs.filter((i) => /^cam_\d+$|^left$|^right$/.test(i.name)).length : 0;
    if (depthCamSockets >= 2) return "stereo_dual";
    return "mono";
  });

  async function applyDepthInputMode(mode: DepthInputMode) {
    const pipeId = activePipe.id;
    const leftCam = activePipe.leftSocket ?? activePipe.cameraIds[0] ?? liveCameraOptions[0]?.id ?? "cam0";
    const rightCam = activePipe.rightSocket ?? activePipe.cameraIds[1] ?? liveCameraOptions[1]?.id ?? liveCameraOptions[0]?.id ?? "cam1";
    const prefix = `d${++nodeSeq}_`;
    let nodes: GraphNode[];
    let edges: GraphEdge[];
    let cameraIds: string[];

    if (mode === "mono") {
      const cam = makeNode(`${prefix}1`, "styx.source", 36, 120);
      setParamText(cam, "camera", leftCam);
      const depth = makeNode(`${prefix}2`, "eidos:depth.mono_infer", 316, 120);
      const pub = makeNode(`${prefix}3`, "orion.publish", 600, 120);
      setParamText(pub, "topic", `vision.${pipeId || "depth-live"}.depth`);
      nodes = [cam, depth, pub];
      edges = [
        { id: `${prefix}e1`, fromNode: cam.uid, fromPort: 0, toNode: depth.uid, toPort: 0, type: "Frame" },
        { id: `${prefix}e2`, fromNode: depth.uid, fromPort: 0, toNode: pub.uid, toPort: 0, type: "Frame" },
      ];
      cameraIds = [leftCam];
    } else if (mode === "stereo_dual") {
      const stereo = makeNode(`${prefix}1`, "styx.stereo_source", 36, 120);
      setParamText(stereo, "left_camera", leftCam);
      setParamText(stereo, "right_camera", rightCam);
      const depth = makeNode(`${prefix}2`, "eidos:depth.stereo", 320, 120);
      const pub = makeNode(`${prefix}3`, "orion.publish", 610, 120);
      setParamText(pub, "topic", `vision.${pipeId || "depth-live"}.depth`);
      nodes = [stereo, depth, pub];
      edges = [
        { id: `${prefix}e1`, fromNode: stereo.uid, fromPort: 0, toNode: depth.uid, toPort: 0, type: "Frame" },
        { id: `${prefix}e2`, fromNode: stereo.uid, fromPort: 1, toNode: depth.uid, toPort: 1, type: "Frame" },
        { id: `${prefix}e3`, fromNode: depth.uid, fromPort: 0, toNode: pub.uid, toPort: 0, type: "Frame" },
      ];
      cameraIds = Array.from(new Set([leftCam, rightCam]));
    } else if (mode === "stereo_sbs") {
      const cam = makeNode(`${prefix}1`, "styx.source", 36, 120);
      setParamText(cam, "camera", leftCam);
      const split = makeNode(`${prefix}2`, "eidos:stereo.split_sbs", 296, 120);
      const depth = makeNode(`${prefix}3`, "eidos:depth.stereo", 560, 120);
      const pub = makeNode(`${prefix}4`, "orion.publish", 844, 120);
      setParamText(pub, "topic", `vision.${pipeId || "depth-live"}.depth`);
      nodes = [cam, split, depth, pub];
      edges = [
        { id: `${prefix}e1`, fromNode: cam.uid, fromPort: 0, toNode: split.uid, toPort: 0, type: "Frame" },
        { id: `${prefix}e2`, fromNode: split.uid, fromPort: 0, toNode: depth.uid, toPort: 0, type: "Frame" },
        { id: `${prefix}e3`, fromNode: split.uid, fromPort: 1, toNode: depth.uid, toPort: 1, type: "Frame" },
        { id: `${prefix}e4`, fromNode: depth.uid, fromPort: 0, toNode: pub.uid, toPort: 0, type: "Frame" },
      ];
      cameraIds = [leftCam];
    } else {
      // `adaptive`: Adaptive Conditional 1-or-2 Camera Depth using `logic.coalesce` (stereo primary + mono fallback)
      const stereo = makeNode(`${prefix}1`, "styx.stereo_source", 28, 120);
      setParamText(stereo, "left_camera", leftCam);
      setParamText(stereo, "right_camera", rightCam);
      const stereoDepth = makeNode(`${prefix}2`, "eidos:depth.stereo", 304, 48);
      const monoDepth = makeNode(`${prefix}3`, "eidos:depth.mono_infer", 304, 250);
      const coalesce = makeNode(`${prefix}4`, "logic.coalesce", 590, 140);
      const pub = makeNode(`${prefix}5`, "orion.publish", 860, 140);
      setParamText(pub, "topic", `vision.${pipeId || "depth-live"}.depth`);
      nodes = [stereo, stereoDepth, monoDepth, coalesce, pub];
      edges = [
        { id: `${prefix}e1`, fromNode: stereo.uid, fromPort: 0, toNode: stereoDepth.uid, toPort: 0, type: "Frame" },
        { id: `${prefix}e2`, fromNode: stereo.uid, fromPort: 1, toNode: stereoDepth.uid, toPort: 1, type: "Frame" },
        { id: `${prefix}e3`, fromNode: stereo.uid, fromPort: 0, toNode: monoDepth.uid, toPort: 0, type: "Frame" },
        { id: `${prefix}e4`, fromNode: stereoDepth.uid, fromPort: 0, toNode: coalesce.uid, toPort: 0, type: "Frame" },
        { id: `${prefix}e5`, fromNode: monoDepth.uid, fromPort: 0, toNode: coalesce.uid, toPort: 1, type: "Frame" },
        { id: `${prefix}e6`, fromNode: coalesce.uid, fromPort: 0, toNode: pub.uid, toPort: 0, type: "Frame" },
      ];
      cameraIds = Array.from(new Set([leftCam, rightCam]));
    }

    mutatePipe((p) => ({
      ...p,
      cameraIds,
      leftSocket: leftCam,
      rightSocket: mode === "stereo_dual" || mode === "adaptive" ? rightCam : p.rightSocket,
      nodes,
      edges,
    }));
    selectedNodeUid = nodes[0]?.uid ?? "";
    notice = {
      tone: "info",
      text:
        mode === "mono"
          ? "Depth mode set to 1 Camera (Mono Depth)."
          : mode === "stereo_dual"
            ? "Depth mode set to 2 Separate Cameras (Dual-Cam Stereo)."
            : mode === "stereo_sbs"
              ? "Depth mode set to 1 Side-by-Side Stereo Camera (SBS)."
              : "Depth mode set to Adaptive Conditional (Mono + Stereo fallback).",
    };

    // Actually switch the mode on the live board via `board.pipeline.patch` and immediately re-fetch `board.pipeline.graph`!
    if (online && boardId && pipeId && daedalusRpcMissingFor !== boardId) {
      try {
        await call("board.pipeline.patch", {
          id: boardId,
          name: pipeId,
          depth_mode: mode,
          socket: leftCam,
          left_socket: leftCam,
          right_socket: rightCam,
        });
        await refreshPipeGraph(pipeId);
      } catch {
        // Local graph already reflects the selected mode cleanly; Apply deploys if needed.
      }
    }
  }

  function setParamText(node: GraphNode, key: string, val: string) {
    const p = node.params.find((x) => x.key === key);
    if (p) {
      p.text = val;
      p.choice = val;
    } else {
      node.params = [
        { key, label: key, value: 0, min: 0, max: 0, step: 1, text: val, choice: val },
        ...node.params,
      ];
    }
  }

  // Dynamic Multi-Camera Sockets on Unified Depth (`+ Add Camera` / `- Remove Camera`)
  function addDepthCameraSocket(node: GraphNode) {
    mutateActiveCanvas((nodes, edges) => ({
      nodes: nodes.map((n) => {
        if (n.uid !== node.uid) return n;
        const camCount = n.inputs.filter((i) => /^cam_\d+$|^left$|^right$/.test(i.name)).length;
        const nextName = `cam_${camCount}`;
        const calIdx = n.inputs.findIndex((i) => i.name === "calibration" || i.name === "extrinsics");
        const nextInputs = [...n.inputs];
        if (calIdx >= 0) nextInputs.splice(calIdx, 0, { name: nextName, type: "Frame" });
        else nextInputs.push({ name: nextName, type: "Frame" });
        return { ...n, inputs: nextInputs };
      }),
      edges,
    }));
  }

  function removeDepthCameraSocket(node: GraphNode) {
    mutateActiveCanvas((nodes, edges) => {
      const target = nodes.find((n) => n.uid === node.uid);
      if (!target) return { nodes, edges };
      const camIndices = target.inputs
        .map((i, idx) => ({ name: i.name, idx }))
        .filter((x) => /^cam_\d+$/.test(x.name));
      if (camIndices.length <= 1) return { nodes, edges };
      const dropIdx = camIndices[camIndices.length - 1]!.idx;
      return {
        nodes: nodes.map((n) =>
          n.uid === node.uid ? { ...n, inputs: n.inputs.filter((_, idx) => idx !== dropIdx) } : n,
        ),
        edges: edges
          .filter((e) => !(e.toNode === node.uid && e.toPort === dropIdx))
          .map((e) => (e.toNode === node.uid && e.toPort > dropIdx ? { ...e, toPort: e.toPort - 1 } : e)),
      };
    });
  }

  function autoArrange() {
    const pos = computeLayeredLayout(canvasNodes, canvasEdges, { showHeatmap });
    mutateActiveCanvas((nodes, edges) => ({
      nodes: nodes.map((n) => ({ ...n, ...(pos.get(n.uid) ?? {}) })),
      edges,
    }));
    panX = 18;
    panY = 20;
    zoom = 0.86;
  }

  // ── New Pipeline Modal Helpers ──────────────────────────────────────────────
  function openNewPipelineModal() {
    newSource = "template";
    newTemplate = "apriltag";
    cloneSourceBoardId = "__local__";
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
    } else if (newSource === "clone") {
      const fromDevice = cloneSourceBoardId !== "__local__";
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

  // ── Locked 60+ FPS Direct-DOM Canvas Interaction Engine (Zero Svelte State Churn on pointermove/wheel) ──
  function toGraphCoords(clientX: number, clientY: number): { x: number; y: number } {
    const rect = canvasEl?.getBoundingClientRect();
    if (!rect) return { x: 0, y: 0 };
    const px = livePanZoom ? livePanZoom.panX : panX;
    const py = livePanZoom ? livePanZoom.panY : panY;
    const z = livePanZoom ? livePanZoom.zoom : zoom;
    return {
      x: (clientX - rect.left - px) / z,
      y: (clientY - rect.top - py) / z,
    };
  }

  type PanLiveState = { startX: number; startY: number; origPanX: number; origPanY: number; curPanX: number; curPanY: number; moved: boolean };
  type DragLiveState = {
    uid: string;
    startX: number;
    startY: number;
    origX: number;
    origY: number;
    nx: number;
    ny: number;
    el: HTMLElement | null;
    miniEl: SVGRectElement | null;
  };
  type FrameLiveState = {
    mode: "move" | "resize";
    frameId: string;
    startX: number;
    startY: number;
    origX: number;
    origY: number;
    origW: number;
    origH: number;
    nx: number;
    ny: number;
    nw: number;
    nh: number;
    el: HTMLElement | null;
    memberOrig: Map<string, { x: number; y: number; el: HTMLElement | null }>;
  };
  type RerouteLiveState = {
    edgeId: string;
    dotId: string;
    startX: number;
    startY: number;
    origX: number;
    origY: number;
    nx: number;
    ny: number;
    dotEl: SVGGElement | null;
  };
  type WireLiveState = {
    fromX: number;
    fromY: number;
    x: number;
    y: number;
  };

  let panLive: PanLiveState | null = null;
  let dragLive: DragLiveState | null = null;
  let frameLive: FrameLiveState | null = null;
  let rerouteLive: RerouteLiveState | null = null;
  let wireLive: WireLiveState | null = null;
  let livePanZoom: { panX: number; panY: number; zoom: number } | null = null;
  let miniPanLive: { panX: number; panY: number } | null = null;
  let graphRafId = 0;
  let wheelCommitTimer: ReturnType<typeof setTimeout> | null = null;

  function applyPanZoomDom(px: number, py: number, z: number) {
    if (canvasEl) {
      canvasEl.dataset.graphZoom = String(Number(z.toFixed(2)));
    }
    if (panEl) {
      panEl.style.transform = `translate3d(${Math.round(px)}px, ${Math.round(py)}px, 0)`;
    }
    if (worldEl) {
      worldEl.style.zoom = String(z);
    }
    if (miniVpRectEl) {
      const vw = (canvasW > 0 ? canvasW : 920) / z;
      const vh = (canvasH > 0 ? canvasH : 520) / z;
      miniVpRectEl.setAttribute("x", String(-px / z));
      miniVpRectEl.setAttribute("y", String(-py / z));
      miniVpRectEl.setAttribute("width", String(vw));
      miniVpRectEl.setAttribute("height", String(vh));
    }
  }

  function updateWiresForOffsetsDom(offsets: ReadonlyMap<string, { dx: number; dy: number }>) {
    if (!canvasEl || offsets.size === 0) return;
    const nodeByUid = new Map(canvasNodes.map((n) => [n.uid, n]));
    for (const ed of canvasEdges) {
      const fOff = offsets.get(ed.fromNode);
      const tOff = offsets.get(ed.toNode);
      if (!fOff && !tOff) continue;
      const fn = nodeByUid.get(ed.fromNode);
      const tn = nodeByUid.get(ed.toNode);
      if (!fn || !tn) continue;
      const fnPos = fOff ? { ...fn, x: fn.x + fOff.dx, y: fn.y + fOff.dy } : fn;
      const tnPos = tOff ? { ...tn, x: tn.x + tOff.dx, y: tn.y + tOff.dy } : tn;
      const p1 = portPos(fnPos, "out", ed.fromPort);
      const p2 = portPos(tnPos, "in", ed.toPort);
      const dots = activeReroutes[ed.id] ?? [];
      const d = buildRoutedPath(p1, p2, dots).d;
      const g = canvasEl.querySelector<SVGGElement>(`g[data-edge-id="${CSS.escape(ed.id)}"]`);
      if (!g) continue;
      for (const path of g.querySelectorAll<SVGPathElement>("path")) {
        path.setAttribute("d", d);
      }
    }
  }

  function flushGraphRaf() {
    graphRafId = 0;
    if (panLive) {
      applyPanZoomDom(panLive.curPanX, panLive.curPanY, zoom);
    }
    if (livePanZoom) {
      applyPanZoomDom(livePanZoom.panX, livePanZoom.panY, livePanZoom.zoom);
    }
    if (miniPanLive) {
      applyPanZoomDom(miniPanLive.panX, miniPanLive.panY, zoom);
    }
    if (dragLive) {
      const { uid, origX, origY, nx, ny, el, miniEl } = dragLive;
      if (el) {
        el.style.left = `${nx}px`;
        el.style.top = `${ny}px`;
      }
      if (miniEl) {
        miniEl.setAttribute("x", String(nx));
        miniEl.setAttribute("y", String(ny));
      }
      updateWiresForOffsetsDom(new Map([[uid, { dx: nx - origX, dy: ny - origY }]]));
    }
    if (frameLive) {
      const fl = frameLive;
      if (fl.mode === "move") {
        if (fl.el) {
          fl.el.style.left = `${fl.nx}px`;
          fl.el.style.top = `${fl.ny}px`;
        }
        const ddx = fl.nx - fl.origX;
        const ddy = fl.ny - fl.origY;
        const offsets = new Map<string, { dx: number; dy: number }>();
        for (const [uid, m] of fl.memberOrig) {
          if (m.el) {
            m.el.style.left = `${Math.round(m.x + ddx)}px`;
            m.el.style.top = `${Math.round(m.y + ddy)}px`;
          }
          offsets.set(uid, { dx: ddx, dy: ddy });
        }
        updateWiresForOffsetsDom(offsets);
      } else if (fl.el) {
        fl.el.style.width = `${fl.nw}px`;
        fl.el.style.height = `${fl.nh}px`;
      }
    }
    if (rerouteLive && canvasEl) {
      const rl = rerouteLive;
      if (rl.dotEl) {
        rl.dotEl.setAttribute("transform", `translate(${rl.nx} ${rl.ny})`);
      }
      const ed = canvasEdges.find((e) => e.id === rl.edgeId);
      if (ed) {
        const fn = canvasNodes.find((n) => n.uid === ed.fromNode);
        const tn = canvasNodes.find((n) => n.uid === ed.toNode);
        if (fn && tn) {
          const p1 = portPos(fn, "out", ed.fromPort);
          const p2 = portPos(tn, "in", ed.toPort);
          const dots = (activeReroutes[ed.id] ?? []).map((d) => (d.id === rl.dotId ? { ...d, x: rl.nx, y: rl.ny } : d));
          const dPath = buildRoutedPath(p1, p2, dots).d;
          const g = canvasEl.querySelector<SVGGElement>(`g[data-edge-id="${CSS.escape(ed.id)}"]`);
          if (g) {
            for (const path of g.querySelectorAll<SVGPathElement>("path")) {
              path.setAttribute("d", dPath);
            }
          }
        }
      }
    }
    if (wireLive && liveWirePathEl) {
      liveWirePathEl.setAttribute("d", edgePath(wireLive.fromX, wireLive.fromY, wireLive.x, wireLive.y));
    }
  }

  function scheduleGraphRaf() {
    if (!graphRafId) {
      graphRafId = requestAnimationFrame(flushGraphRaf);
    }
  }

  function startFrameDrag(e: PointerEvent, frame: GraphFrame, mode: "move" | "resize") {
    if (e.button !== 0) return;
    e.stopPropagation();
    const memberOrig = new Map<string, { x: number; y: number; el: HTMLElement | null }>();
    if (mode === "move" && canvasEl) {
      for (const n of activePipe.nodes) {
        const cx = n.x + NODE_W / 2;
        const cy = n.y + 44;
        if (cx >= frame.x && cx <= frame.x + frame.w && cy >= frame.y && cy <= frame.y + frame.h) {
          const nel = canvasEl.querySelector<HTMLElement>(`[data-graph-node="${CSS.escape(n.uid)}"]`);
          memberOrig.set(n.uid, { x: n.x, y: n.y, el: nel });
        }
      }
    }
    const el = canvasEl?.querySelector<HTMLElement>(`[data-graph-frame="${CSS.escape(frame.id)}"]`) ?? null;
    frameLive = {
      mode,
      frameId: frame.id,
      startX: e.clientX,
      startY: e.clientY,
      origX: frame.x,
      origY: frame.y,
      origW: frame.w,
      origH: frame.h,
      nx: frame.x,
      ny: frame.y,
      nw: frame.w,
      nh: frame.h,
      el,
      memberOrig,
    };
  }

  function startRerouteDrag(e: PointerEvent, edgeId: string, dot: GraphReroute) {
    if (e.button !== 0) return;
    e.stopPropagation();
    const dotEl = (e.currentTarget as SVGGElement | null) ?? null;
    rerouteLive = {
      edgeId,
      dotId: dot.id,
      startX: e.clientX,
      startY: e.clientY,
      origX: dot.x,
      origY: dot.y,
      nx: dot.x,
      ny: dot.y,
      dotEl,
    };
  }

  let marqueeBox = $state<{ x1: number; y1: number; x2: number; y2: number } | null>(null);

  function startNodeDrag(e: PointerEvent, node: GraphNode) {
    if (e.button !== 0) return;
    const target = e.target as HTMLElement | null;
    if (target?.closest("[data-socket], button, input, select, .orion-combo")) return;
    e.stopPropagation();
    ctxMenu = null;
    if (e.shiftKey || e.ctrlKey || e.metaKey) {
      const has = selectedNodeUids.includes(node.uid);
      const next = has ? selectedNodeUids.filter((u) => u !== node.uid) : [...selectedNodeUids, node.uid];
      selectedNodeUids = next;
      selectedNodeUid = next.length > 0 ? (has ? next[next.length - 1]! : node.uid) : "";
    } else {
      selectedNodeUid = node.uid;
      if (!selectedNodeUids.includes(node.uid)) {
        selectedNodeUids = [node.uid];
      }
    }
    const el = (e.currentTarget as HTMLElement | null) ?? null;
    const miniEl = minimapSvgEl?.querySelector<SVGRectElement>(`[data-minimap-node="${CSS.escape(node.uid)}"]`) ?? null;
    dragLive = {
      uid: node.uid,
      startX: e.clientX,
      startY: e.clientY,
      origX: node.x,
      origY: node.y,
      nx: node.x,
      ny: node.y,
      el,
      miniEl,
    };
  }

  function startWire(e: PointerEvent, node: GraphNode, portIdx: number, type: SocketType) {
    e.stopPropagation();
    e.preventDefault();
    ctxMenu = null;
    const rawType: SocketType = node.outputs[portIdx]?.type ?? type;
    const pt = portPos(node, "out", portIdx);
    wireLive = { fromX: pt.x, fromY: pt.y, x: pt.x, y: pt.y };
    wiring = { fromNode: node.uid, fromPort: portIdx, type, rawType, x: pt.x, y: pt.y };
  }

  function finishWire(e: PointerEvent, toNode: GraphNode, toPort: number, toType: SocketType) {
    if (!wiring) return;
    e.stopPropagation();
    const compat = isSocketCompatible(wiring.type, toType) || isSocketCompatible(wiring.rawType, toType);
    if (wiring.fromNode !== toNode.uid && compat) {
      const fromNode = wiring.fromNode;
      const fromPort = wiring.fromPort;
      const type: SocketType =
        toType !== "Any"
          ? toType
          : wiring.type !== "Any"
            ? wiring.type
            : wiring.rawType !== "Any"
              ? wiring.rawType
              : "Any";
      mutateActiveCanvas((nodes, edges) => ({
        nodes,
        edges: [
          ...edges.filter((ed) => !(ed.toNode === toNode.uid && ed.toPort === toPort)),
          { id: `e-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`, fromNode, fromPort, toNode: toNode.uid, toPort, type },
        ],
      }));
    }
    wireLive = null;
    wiring = null;
  }

  function onCanvasPointerDown(e: PointerEvent) {
    ctxMenu = null;
    if (e.button !== 0 && e.button !== 1) return;
    const target = e.target as HTMLElement | null;
    if (target?.closest(".float-preview, .stage-preview, .graph-search-box, .minimap, .canvas-legend, .g-node, .g-frame, .wire-g, .reroute-dot, .graph-ctx-menu, .group-crumb-bar")) return;
    if (e.button === 0 && e.shiftKey) {
      e.preventDefault();
      const pt = toGraphCoords(e.clientX, e.clientY);
      marqueeBox = { x1: pt.x, y1: pt.y, x2: pt.x, y2: pt.y };
      return;
    }
    const curX = livePanZoom ? livePanZoom.panX : panX;
    const curY = livePanZoom ? livePanZoom.panY : panY;
    panLive = { startX: e.clientX, startY: e.clientY, origPanX: curX, origPanY: curY, curPanX: curX, curPanY: curY, moved: false };
  }

  function onCanvasPointerMove(e: PointerEvent) {
    if (marqueeBox) {
      const pt = toGraphCoords(e.clientX, e.clientY);
      marqueeBox = { ...marqueeBox, x2: pt.x, y2: pt.y };
      const minX = Math.min(marqueeBox.x1, marqueeBox.x2);
      const maxX = Math.max(marqueeBox.x1, marqueeBox.x2);
      const minY = Math.min(marqueeBox.y1, marqueeBox.y2);
      const maxY = Math.max(marqueeBox.y1, marqueeBox.y2);
      const hitUids = canvasNodes
        .filter((n) => {
          const nw = NODE_W;
          const nh = HEADER_H + Math.max(1, n.inputs.length, n.outputs.length) * PORT_STEP + 38;
          return n.x + nw >= minX && n.x <= maxX && n.y + nh >= minY && n.y <= maxY;
        })
        .map((n) => n.uid);
      selectedNodeUids = hitUids;
      selectedNodeUid = hitUids[hitUids.length - 1] ?? "";
      return;
    }
    if (frameLive) {
      const z = livePanZoom ? livePanZoom.zoom : zoom;
      const dx = (e.clientX - frameLive.startX) / z;
      const dy = (e.clientY - frameLive.startY) / z;
      if (frameLive.mode === "move") {
        frameLive.nx = snapCoord(frameLive.origX + dx, snapToGrid);
        frameLive.ny = snapCoord(frameLive.origY + dy, snapToGrid);
      } else {
        frameLive.nw = Math.max(200, snapCoord(frameLive.origW + dx, snapToGrid));
        frameLive.nh = Math.max(140, snapCoord(frameLive.origH + dy, snapToGrid));
      }
      scheduleGraphRaf();
      return;
    }
    if (rerouteLive) {
      const z = livePanZoom ? livePanZoom.zoom : zoom;
      rerouteLive.nx = snapCoord(rerouteLive.origX + (e.clientX - rerouteLive.startX) / z, snapToGrid);
      rerouteLive.ny = snapCoord(rerouteLive.origY + (e.clientY - rerouteLive.startY) / z, snapToGrid);
      scheduleGraphRaf();
      return;
    }
    if (dragLive) {
      const z = livePanZoom ? livePanZoom.zoom : zoom;
      dragLive.nx = snapCoord(dragLive.origX + (e.clientX - dragLive.startX) / z, snapToGrid);
      dragLive.ny = snapCoord(dragLive.origY + (e.clientY - dragLive.startY) / z, snapToGrid);
      scheduleGraphRaf();
      return;
    }
    if (wireLive && wiring) {
      const pt = toGraphCoords(e.clientX, e.clientY);
      wireLive.x = pt.x;
      wireLive.y = pt.y;
      scheduleGraphRaf();
      return;
    }
    if (panLive) {
      const dx = e.clientX - panLive.startX;
      const dy = e.clientY - panLive.startY;
      if (!panLive.moved && Math.hypot(dx, dy) > 4) {
        panLive.moved = true;
      }
      panLive.curPanX = Math.round(panLive.origPanX + dx);
      panLive.curPanY = Math.round(panLive.origPanY + dy);
      scheduleGraphRaf();
    }
  }

  function onCanvasPointerUp(isLeave = false) {
    if (marqueeBox) {
      marqueeBox = null;
      return;
    }
    if (graphRafId) {
      cancelAnimationFrame(graphRafId);
      graphRafId = 0;
    }
    if (frameLive) {
      const fl = frameLive;
      frameLive = null;
      if (fl.mode === "move" && (fl.nx !== fl.origX || fl.ny !== fl.origY)) {
        const ddx = fl.nx - fl.origX;
        const ddy = fl.ny - fl.origY;
        mutatePipe((p) => ({
          ...p,
          frames: (p.frames ?? []).map((f) => (f.id === fl.frameId ? { ...f, x: fl.nx, y: fl.ny } : f)),
          nodes: p.nodes.map((n) => {
            const orig = fl.memberOrig.get(n.uid);
            return orig ? { ...n, x: Math.round(orig.x + ddx), y: Math.round(orig.y + ddy) } : n;
          }),
        }));
      } else if (fl.mode === "resize" && (fl.nw !== fl.origW || fl.nh !== fl.origH)) {
        updateCommentFrame(fl.frameId, { w: fl.nw, h: fl.nh });
      }
      return;
    }
    if (rerouteLive) {
      const rl = rerouteLive;
      rerouteLive = null;
      if (rl.nx !== rl.origX || rl.ny !== rl.origY) {
        mutatePipe((p) => {
          const prev = p.reroutes ?? {};
          const list = prev[rl.edgeId] ?? [];
          return {
            ...p,
            reroutes: {
              ...prev,
              [rl.edgeId]: list.map((d) => (d.id === rl.dotId ? { ...d, x: rl.nx, y: rl.ny } : d)),
            },
          };
        });
      }
      return;
    }
    if (dragLive) {
      const { uid, origX, origY, nx, ny } = dragLive;
      dragLive = null;
      if (nx !== origX || ny !== origY) {
        mutateActiveCanvas((nodes, edges) => ({
          nodes: nodes.map((n) => (n.uid === uid ? { ...n, x: nx, y: ny } : n)),
          edges,
        }));
      }
    }
    if (panLive) {
      const pl = panLive;
      panLive = null;
      if (pl.moved) {
        panX = pl.curPanX;
        panY = pl.curPanY;
      } else if (!isLeave) {
        selectedNodeUid = "";
        selectedNodeUids = [];
      }
    }
    wireLive = null;
    wiring = null;
  }

  function onCanvasWheel(e: WheelEvent) {
    e.preventDefault();
    const cur = livePanZoom ?? { panX, panY, zoom };
    const factor = e.deltaY < 0 ? 1.07 : 0.93;
    const nextZoom = Math.max(0.45, Math.min(2.0, Number((cur.zoom * factor).toFixed(2))));
    livePanZoom = { panX: cur.panX, panY: cur.panY, zoom: nextZoom };
    applyPanZoomDom(cur.panX, cur.panY, nextZoom);
    if (wheelCommitTimer) clearTimeout(wheelCommitTimer);
    wheelCommitTimer = setTimeout(() => {
      wheelCommitTimer = null;
      if (livePanZoom) {
        const committed = livePanZoom;
        livePanZoom = null;
        zoom = committed.zoom;
        panX = committed.panX;
        panY = committed.panY;
      }
    }, 90);
  }

  function openNodeCtxMenu(e: MouseEvent, node: GraphNode) {
    e.preventDefault();
    e.stopPropagation();
    selectedNodeUid = node.uid;
    if (!selectedNodeUids.includes(node.uid)) selectedNodeUids = [node.uid];
    ctxMenu = { kind: "node", x: e.clientX, y: e.clientY, uid: node.uid };
  }

  function openWireCtxMenu(e: MouseEvent, edgeId: string) {
    e.preventDefault();
    e.stopPropagation();
    ctxMenu = { kind: "wire", x: e.clientX, y: e.clientY, edgeId };
  }

  function openCanvasCtxMenu(e: MouseEvent) {
    const target = e.target as HTMLElement | null;
    if (target?.closest(".g-node, .wire-g, .float-preview, .minimap")) return;
    e.preventDefault();
    const pt = toGraphCoords(e.clientX, e.clientY);
    ctxMenu = { kind: "canvas", x: e.clientX, y: e.clientY, graphX: pt.x, graphY: pt.y };
  }

  $effect(() => {
    if (viewMode !== "graph" || typeof window === "undefined") return;
    const onKey = (e: KeyboardEvent) => {
      const tag = (e.target as HTMLElement | null)?.tagName;
      if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return;
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "f") {
        e.preventDefault();
        showGraphSearch = true;
        graphSearchQuery = "";
        requestAnimationFrame(() => graphSearchInputEl?.focus());
      } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "g") {
        e.preventDefault();
        groupSelectedNodes();
      } else if (e.key === "Escape") {
        if (showGraphSearch) showGraphSearch = false;
        else if (ctxMenu) ctxMenu = null;
        else if (nodeInfoTarget) nodeInfoTarget = null;
        else if (tappedStage) tappedStage = null;
        else if (groupBreadcrumb.length > 0) exitToRootGraph();
      }
    };
    const onDown = (e: PointerEvent) => {
      if (!ctxMenu) return;
      if ((e.target as HTMLElement | null)?.closest("[data-graph-context-menu]")) return;
      ctxMenu = null;
    };
    window.addEventListener("keydown", onKey);
    window.addEventListener("pointerdown", onDown, true);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("pointerdown", onDown, true);
    };
  });

  // Minimap strictly tracks the currently visible canvas scope (`canvasNodes` / `canvasEdges`: root OR open Node Group!)
  const miniBounds = $derived.by(() => {
    const xs = canvasNodes.map((n) => n.x);
    const ys = canvasNodes.map((n) => n.y);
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

  function computeMinimapPan(clientX: number, clientY: number): { panX: number; panY: number } | null {
    if (!minimapSvgEl) return null;
    const rect = minimapSvgEl.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) return null;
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
    return {
      panX: Math.round(cw / 2 - gx * zoom),
      panY: Math.round(ch / 2 - gy * zoom),
    };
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
    const next = computeMinimapPan(e.clientX, e.clientY);
    if (next) {
      miniPanLive = next;
      scheduleGraphRaf();
    }
  }

  function onMinimapPointerMove(e: PointerEvent) {
    if (!minimapDragging) return;
    e.stopPropagation();
    const next = computeMinimapPan(e.clientX, e.clientY);
    if (next) {
      miniPanLive = next;
      scheduleGraphRaf();
    }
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
    if (miniPanLive) {
      panX = miniPanLive.panX;
      panY = miniPanLive.panY;
      miniPanLive = null;
    }
  }

  const graphGridStyle = $derived(
    `grid-template-columns: minmax(0, 1fr)${showInspector ? " 236px" : ""}`,
  );
</script>

{#snippet socketSvg(type: SocketType, size?: number)}
  {@const meta = SOCKET_META[type] ?? SOCKET_META.Any}
  {@const s = size ?? 12}
  <svg width={s} height={s} viewBox="0 0 14 14" aria-hidden="true" style="display:block;flex-shrink:0">
    {#if meta.shape === "ring"}
      <polygon points="7,1.8 12.2,7 7,12.2 1.8,7" fill="#0d1117" stroke={meta.color} stroke-width="2" />
    {:else if meta.shape === "circle"}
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

{#snippet groupedCamOptions()}
  {#if localCameraOptions.length > 0}
    <optgroup label="This Board">
      {#each localCameraOptions as cam (cam.id)}
        <option value={cam.id}>{cam.label}</option>
      {/each}
    </optgroup>
  {/if}
  {#if fleetCameraOptions.length > 0}
    <optgroup label="Other Boards (Orion Fleet)">
      {#each fleetCameraOptions as cam (cam.id)}
        <option value={cam.id}>{cam.label}</option>
      {/each}
    </optgroup>
  {/if}
{/snippet}

{#snippet paramEditor(node: GraphNode, param: CatalogParam, showExpose = false)}
  {@const fallbackOpts = !param.options?.length ? PARAM_FALLBACK_OPTIONS[param.key.toLowerCase()] : undefined}
  {@const effectiveOpts = param.options && param.options.length > 0 ? param.options : fallbackOpts}
  {@const isExposed = Boolean(node.exposedParams?.includes(param.key))}
  {#snippet exposeBtn()}
    {#if showExpose}
      <button
        type="button"
        class="expose-pin-btn"
        class:active={isExposed}
        data-expose-param={param.key}
        aria-pressed={isExposed}
        title={isExposed ? "Remove input socket from node" : "Expose as input socket on node"}
        onclick={(e) => {
          e.preventDefault();
          e.stopPropagation();
          toggleExposeParam(node, param);
        }}
      >
        <Icon name="plug" />
      </button>
    {/if}
  {/snippet}
  {#if param.readonly}
    <div class="param-sel-row" data-param={param.key} data-param-readonly>
      <span class="param-sel-lbl">{param.label}</span>
      {@render exposeBtn()}
      <span class="param-ro mono">{yesNo(param) ? (param.choice === "true" ? "On" : "Off") : (param.choice ?? (param.text === undefined ? undefined : param.text || "—") ?? (param.step < 1 ? param.value.toFixed(4).replace(/0+$/, "").replace(/\.$/, "") : String(param.value)))}</span>
    </div>
  {:else if yesNo(param)}
    <!-- A yes/no setting is a switch, as elsewhere in Atlas; it is sent as the board's word for it. -->
    {@const on = param.choice === "true"}
    <div class="param-sel-row param-sw-row" data-param={param.key} data-param-switch>
      <span class="param-sel-lbl">{param.label}</span>
      {@render exposeBtn()}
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
  {:else if effectiveOpts && effectiveOpts.length > 0}
    <div class="param-sel-row" data-param={param.key}>
      <span class="param-sel-lbl">{param.label}</span>
      {@render exposeBtn()}
      <select
        class="sel param-sel"
        aria-label={param.label}
        value={param.choice ?? param.text ?? effectiveOpts[0]}
        onchange={(e) => {
          const val = (e.currentTarget as HTMLSelectElement).value;
          param.options = [...effectiveOpts];
          param.choice = val;
          param.value = Math.max(0, effectiveOpts.indexOf(val));
          schedulePipelinePatch(node, param, val, true);
        }}
      >
        {#each effectiveOpts as opt (opt)}
          <option value={opt}>{opt}</option>
        {/each}
      </select>
    </div>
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
    <div class="param-sel-row" data-param={param.key}>
      <span class="param-sel-lbl">{param.label}</span>
      {@render exposeBtn()}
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
    </div>
  {:else if param.unranged}
    <!-- A number with no range a slider can set: typed, within its declared limits, shown beside it. -->
    <div class="param-sel-row" data-param={param.key} data-param-number>
      <span class="param-sel-lbl">{param.label}</span>
      {@render exposeBtn()}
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
    </div>
  {:else}
    <div class="param-slider-wrap" data-param={param.key}>
      <div style="flex:1;min-width:0">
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
      {@render exposeBtn()}
    </div>
  {/if}
{/snippet}

{#snippet renderCamStdControl(ctl: StyxStandardControl)}
  {@const resettable = canResetCamStandard(ctl)}
  {#if ctl.controlType === "enum" && ctl.options && isSegmentedStyxControl(ctl.name)}
    <div class="cam-ctl-row">
      <div class="cam-ctl-sel-wrap" style="gap:6px">
        <span class="param-sel-lbl ell" title={ctl.range_text ? `${ctl.label} (${ctl.range_text})` : ctl.label}>{ctl.label}</span>
        <div class="seg" role="radiogroup" aria-label={ctl.label}>
          {#each ctl.options as opt (opt)}
            <button
              type="button"
              class:on={String(ctl.value ?? "").toLowerCase() === opt.toLowerCase()}
              disabled={ctl.access === "ro"}
              onclick={() => {
                ctl.value = opt;
                ctl.auto = opt.toLowerCase() === "auto";
                void pushCamStandardControl(ctl, opt);
              }}
            >
              {styxOptionLabel(ctl, opt)}
            </button>
          {/each}
        </div>
      </div>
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
  {:else if ctl.controlType === "enum" && ctl.options}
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
            <option value={opt}>{styxOptionLabel(ctl, opt)}</option>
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
          {#if paletteCatalog.length > 0}
            <span class="d-cnt mono" data-node-count>{paletteCatalog.length}</span>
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

          <div class="pipe-list" data-pipeline-list>
            {#each cameraSidebarGroups as camGrp (camGrp.key)}
              {@const isCamOpen = !collapsedCamGroups[camGrp.key]}
              <div class="cam-pipe-group" data-cam-group={camGrp.key}>
                <button
                  type="button"
                  class="cam-group-hdr"
                  aria-expanded={isCamOpen}
                  data-cam-group-toggle={camGrp.key}
                  onclick={() => toggleCamGroup(camGrp.key)}
                >
                  <span class="cam-group-chev" class:open={isCamOpen}>▾</span>
                  <Icon name={camGrp.key === "fusion-localization" ? "locate" : "camera"} />
                  <span class="ell">{camGrp.label}</span>
                  <span class="sp"></span>
                  <span class="cam-group-cnt mono">{camGrp.pipes.length}</span>
                </button>
                {#if isCamOpen}
                  <div class="cam-group-body">
            {#each camGrp.pipes as pipe (pipe.id)}
              {@const isRunning = runningPipeIds.includes(pipe.id)}
              {@const isSelected = pipe.id === activePipe.id}
              {@const isEditing = editingPipeId === pipe.id}
              <div class="pipe-wrap" class:on={isSelected} data-pipe-card={pipe.id}>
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

                {#if confirmDeletePipeId === pipe.id}
                  <div class="pipe-del-confirm" data-confirm-delete-pipe={pipe.id}>
                    <span class="ell">Delete <b>{pipe.name}</b>?</span>
                    <span class="sp"></span>
                    <button
                      type="button"
                      class="btn sm quiet"
                      data-cancel-delete-pipe
                      onclick={(e) => {
                        e.stopPropagation();
                        confirmDeletePipeId = null;
                      }}
                    >
                      Cancel
                    </button>
                    <button
                      type="button"
                      class="btn sm danger"
                      data-confirm-delete-btn
                      onclick={(e) => {
                        e.stopPropagation();
                        confirmDeletePipeId = null;
                        deletePipeline(pipe.id);
                      }}
                    >
                      Delete
                    </button>
                  </div>
                {:else}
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
                      data-delete-pipe={pipe.id}
                      onclick={(e) => {
                        e.stopPropagation();
                        confirmDeletePipeId = pipe.id;
                      }}
                    >
                      <Icon name="trash" />
                    </button>
                  {/if}
                </div>
                {/if}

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
            {#if allCatalog.length > 0 || customGroups.length > 0}
              {@const qGrp = libQuery.trim().toLowerCase()}
              {@const matchedBuiltin = BUILTIN_NODE_GROUPS.filter((g) => !qGrp || g.name.toLowerCase().includes(qGrp) || (g.desc ?? "").toLowerCase().includes(qGrp))}
              {@const matchedCustom = customGroups.filter((g) => !qGrp || g.name.toLowerCase().includes(qGrp) || (g.desc ?? "").toLowerCase().includes(qGrp))}
              {@const groupsOpen = Boolean(qGrp) || Boolean(openCategories["__node_groups__"])}
              {#if matchedBuiltin.length > 0 || matchedCustom.length > 0}
                <div class="grp-sec" data-node-groups-section>
                  <button
                    type="button"
                    class="grp-hdr-btn"
                    data-toggle-node-groups
                    aria-expanded={groupsOpen}
                    onclick={() => toggleCategory("__node_groups__")}
                  >
                    <span class="cat-swatch" style="background:#a855f7"></span>
                    <span class="grp-title ell">Node Groups</span>
                    <span class="grp-cnt mono">{matchedBuiltin.length + matchedCustom.length}</span>
                    <span class="cat-chev" class:open={groupsOpen}>▸</span>
                  </button>
                  {#if groupsOpen}
                    <div class="grp-nodes">
                      {#each matchedBuiltin as grp (grp.id)}
                        <button
                          type="button"
                          class="grp-card"
                          data-insert-builtin-group={grp.name}
                          onclick={() => insertCustomGroup(grp)}
                        >
                          <div class="nc-top">
                            <span class="src-pill src-eidos">Eidos Group</span>
                            <b class="ell">{grp.name}</b>
                          </div>
                          <div class="nc-desc faint">{grp.nodes.length} atomic nodes · {grp.inputs.length} in / {grp.outputs.length} out</div>
                        </button>
                      {/each}
                      {#if matchedCustom.length > 0}
                        <div class="grp-sub-hdr mono faint" data-custom-groups-section>My Saved Groups ({matchedCustom.length})</div>
                        {#each matchedCustom as grp (grp.id)}
                          <div class="custom-grp-row">
                            <button
                              type="button"
                              class="grp-card"
                              style="flex:1"
                              data-insert-custom-group={grp.name}
                              onclick={() => insertCustomGroup(grp)}
                            >
                              <div class="nc-top">
                                <span class="src-pill src-daedalus">Saved</span>
                                <b class="ell">{grp.name}</b>
                              </div>
                              <div class="nc-desc faint">{grp.nodes.length} nodes · {grp.inputs.length} in / {grp.outputs.length} out</div>
                            </button>
                            <button
                              type="button"
                              class="btn sm quiet"
                              title="Delete from Custom Library"
                              aria-label="Delete custom group {grp.name}"
                              onclick={() => (customGroups = deleteCustomGroup(grp.id))}
                            >
                              <Icon name="trash" />
                            </button>
                          </div>
                        {/each}
                      {/if}
                    </div>
                  {/if}
                </div>
              {/if}
              {@const matchedOrionLogic = ORION_AND_LOGIC_NODES.filter(
                (n) => !qGrp || n.name.toLowerCase().includes(qGrp) || n.id.toLowerCase().includes(qGrp) || n.desc.toLowerCase().includes(qGrp),
              )}
              {@const orionOpen = Boolean(qGrp) || Boolean(openCategories["__orion_logic__"])}
              {#if matchedOrionLogic.length > 0}
                <div class="grp-sec orion-sec" data-orion-logic-section>
                  <button
                    type="button"
                    class="grp-hdr-btn"
                    data-toggle-orion-logic
                    aria-expanded={orionOpen}
                    onclick={() => toggleCategory("__orion_logic__")}
                  >
                    <span class="cat-swatch" style="background:#06b6d4"></span>
                    <span class="grp-title ell">Orion · Logic &amp; Data</span>
                    <span class="grp-cnt mono">{matchedOrionLogic.length}</span>
                    <span class="cat-chev" class:open={orionOpen}>▸</span>
                  </button>
                  {#if orionOpen}
                    <div class="grp-nodes">
                      {#each matchedOrionLogic as pNode (pNode.id)}
                        <button
                          type="button"
                          class="grp-card"
                          data-insert-orion-node={pNode.id}
                          onclick={() => addNodeFromCatalog(pNode)}
                        >
                          <div class="nc-top">
                            <span class="src-pill {isOrionSubscribe(pNode.id) ? 'src-orion' : isOrionPublish(pNode.id) ? 'src-orion-out' : isLogicNode(pNode.id) ? 'src-logic' : 'src-eidos'}">
                              {isOrionSubscribe(pNode.id) || isOrionPublish(pNode.id) ? "Orion" : isLogicNode(pNode.id) ? "Logic" : "Depth"}
                            </span>
                            <b class="ell">{pNode.name}</b>
                          </div>
                          <div class="nc-desc faint">{pNode.desc}</div>
                        </button>
                      {/each}
                    </div>
                  {/if}
                </div>
              {/if}
            {/if}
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
        {#if groupBreadcrumb.length === 0}
          {@const grpSelCount = selectedNodeUids.length || (selectedNodeUid ? 1 : 0)}
          <button
            type="button"
            class="btn sm {grpSelCount >= 2 ? 'pri' : 'quiet'}"
            data-group-selected
            title="Group selected nodes into a custom Node Group (Shift+Click / Shift+Drag, Ctrl+G)"
            onclick={() => groupSelectedNodes()}
          >
            <Icon name="layers" />{grpSelCount >= 2 ? `Group Selected (${grpSelCount})` : grpSelCount === 1 ? "Group (1)" : "Group"}
          </button>
        {/if}
        {#if orionTopicClashes.clashingTopics.size > 0}
          <span
            class="tb-clash-pill mono"
            data-toolbar-topic-clash={orionTopicClashes.clashingTopics.size}
            title="Multiple Orion Publish nodes share the same topic: {[...orionTopicClashes.clashingTopics].join(', ')}"
          >
            ⚠ {orionTopicClashes.clashingTopics.size} topic {orionTopicClashes.clashingTopics.size === 1 ? "clash" : "clashes"}
          </span>
        {/if}
        {#if selectedNodeUids.length >= 2}
          <button type="button" class="btn sm quiet" data-align-left title="Align selected nodes Left" onclick={() => applyAlign("left")}>Align L</button>
          <button type="button" class="btn sm quiet" data-align-top title="Align selected nodes Top" onclick={() => applyAlign("top")}>Align T</button>
          <button type="button" class="btn sm quiet" data-distribute-h title="Distribute selected nodes horizontally" onclick={() => applyAlign("distribute-h")}>Dist H</button>
        {/if}
        {#if groupBreadcrumb.length === 0 && activePoseFuseNode}
          <button
            type="button"
            class="btn sm pri"
            data-add-orion-input
            title="Add a new Orion Subscribe node wired into the next free pose input on Multi-Source Pose Fusion"
            onclick={() => addOrionPoseInput(activePoseFuseNode)}
          >
            <Icon name="plus" />Add Orion Input
          </button>
        {/if}
        {#if groupBreadcrumb.length === 0}
          <button
            type="button"
            class="btn sm quiet"
            data-add-frame
            title="Add a draggable labeled comment frame region"
            onclick={() => addCommentFrame()}
          >
            <Icon name="plus" />Frame
          </button>
        {/if}
        <button
          type="button"
          class="btn sm {snapToGrid ? 'pri' : 'quiet'}"
          data-snap-grid
          title="Snap dragged nodes and reroutes to 20 px grid"
          onclick={() => (snapToGrid = !snapToGrid)}
        >
          <Icon name="grid" />Snap
        </button>
        <button
          type="button"
          class="btn sm {showGraphSearch ? 'pri' : 'quiet'}"
          data-graph-search-btn
          title="Find & jump to a node in this graph (Ctrl+F)"
          onclick={() => {
            showGraphSearch = !showGraphSearch;
            if (showGraphSearch) {
              graphSearchQuery = "";
              requestAnimationFrame(() => graphSearchInputEl?.focus());
            }
          }}
        >
          <Icon name="search" />
        </button>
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

    <!-- Bottom-right non-overlapping toast pill: never covers headers, breadcrumbs, toolbars, or dropdowns. -->
    {#if notice}
      <div class="page-notice" data-page-notice>
        <Notice
          tone={notice.tone}
          text={notice.text}
          autoDismissMs={notice.tone === "ok" || notice.tone === "info" ? 4000 : 0}
          ondismiss={() => (notice = null)}
        />
      </div>
    {/if}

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
            {#if usingSyncedMjpeg && activePreviewSrc && !paused}
              <canvas
                bind:this={syncedCanvasEl}
                class="simple-img"
                data-synced-mjpeg-canvas
                data-frame-ts-ns={syncedFrameTsNs ?? ""}
              ></canvas>
            {:else if activePreviewSrc}
              {#key `${previewStreamKey}:${previewNonce}`}
                <img
                  bind:this={camImgEl}
                  class="simple-img"
                  src={activePreviewSrc}
                  alt="Live camera preview"
                  use:releaseMjpegImg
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
              {/key}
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

            <!-- Subtle Geometric Overlays ONLY (draws BOTH AprilTags & tracked 2D SLAM features when mapping runs!) -->
            {#if showOverlay && (tagsMatchActivePreview || isSelectedMappingPipe) && liveDetections.length > 0}
              {@render annotatedOverlaySvg(false)}
            {/if}
            {#if showOverlay && mlMatchesActivePreview}
              <MlOverlay ml={liveMlPayload} camera={activeCamera} />
            {/if}
            {#if showOverlay && (isSelectedFeaturesPipe || isSelectedDepthPipe || isSelectedMappingPipe) && liveFeatures && liveFeatures.length > 0 && featureFrame}
              <FeatureOverlay tracks={liveFeatures} frame={featureFrame} />
            {/if}

            <!-- Real Live 2D Turbo Depth Heatmap for `depth-live` (replaces fake blue tint box!) -->
            {#if isSelectedDepthPipe && isActiveRunning}
              {#if liveDepthGrid && depthPreviewMode !== "camera"}
                <canvas
                  bind:this={depthCanvasEl}
                  class="depth-live-canvas"
                  class:opaque={depthPreviewMode === "depth"}
                  data-depth-live-canvas
                ></canvas>
              {/if}
              <div class="depth-mode-bar" data-depth-preview-mode>
                <div class="seg">
                  <button type="button" class:on={depthPreviewMode === "depth"} onclick={() => (depthPreviewMode = "depth")}>Depth Map</button>
                  <button type="button" class:on={depthPreviewMode === "overlay"} onclick={() => (depthPreviewMode = "overlay")}>Overlay</button>
                  <button type="button" class:on={depthPreviewMode === "camera"} onclick={() => (depthPreviewMode = "camera")}>Camera</button>
                </div>
                {#if liveDepthGrid && depthPreviewMode !== "camera"}
                  <span class="depth-scale-pill mono">
                    <span>{liveDepthGrid.relative ? "Near" : `${liveDepthGrid.minM.toFixed(1)}m`}</span>
                    <span class="depth-turbo-bar"></span>
                    <span>{liveDepthGrid.relative ? "Far" : `${liveDepthGrid.maxM.toFixed(1)}m`}</span>
                  </span>
                {:else if !liveDepthGrid}
                  <span class="depth-scale-pill mono">{liveDepthStatus ?? "Waiting for depth frame…"}</span>
                {/if}
              </div>
            {/if}

            <!-- Clear inline callout when viewing a stopped pipeline -->
            {#if online && !isActiveRunning && realCameras.length > 0}
              <div class="stage-stopped-callout" data-pipeline-stopped-callout>
                <span>Pipeline stopped</span>
                <button
                  type="button"
                  class="btn sm pri"
                  onclick={() => void togglePipelineRuntime(activePipe.id)}
                >
                  <Icon name="play" />Start {activePipe.name}
                </button>
              </div>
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
          <!-- Honest separate Camera FPS (measured sensor rate), Pipeline/Results rate, and real latency_ms -->
          <div class="stage-rates" data-stage-rates>
            <span
              class="chip mono rate-chip cam"
              class:warn={paused}
              class:ok={!paused && honestCamFps !== null}
              title="Hardware camera capture rate (measured sensor FPS)"
              data-stream-fps
            >
              {paused ? "Paused" : honestCamFps !== null ? `camera ${Math.round(honestCamFps)} fps` : "camera — fps"}
            </span>
            <span
              class="chip mono rate-chip res"
              class:ok={!paused && isDetectionsLive && honestPipelineFps !== null}
              title="Pipeline results rate (processed frames per second)"
              data-result-rate
            >
              {!paused && isDetectionsLive && honestPipelineFps !== null ? `results ${Math.round(honestPipelineFps)}/s` : "results —/s"}
            </span>
            <span class="chip mono rate-chip lat" title="From capture on the board to this screen" data-stream-latency>
              {!paused && honestLatencyMs !== null ? `latency ${Math.round(honestLatencyMs)} ms` : "latency — ms"}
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
                      <div class="slam-live-grid mono" data-slam-live-output>
                        {#if liveSlamStats || isActiveRunning}
                          <div class="slam-live-row">
                            <span class="faint">State</span>
                            <b data-slam-state>
                              {liveSlamStats?.state === "bootstrapping"
                                ? "Initializing — move camera slowly"
                                : liveSlamStats?.state ?? (isActiveRunning ? "Running" : "Idle")}
                            </b>
                          </div>
                          <div class="slam-live-row">
                            <span class="faint">Features</span>
                            <b>{liveSlamStats?.trackedFeatures ?? liveFeatures?.length ?? 0}</b>
                          </div>
                          <div class="slam-live-row">
                            <span class="faint">Keyframes</span>
                            <b>{liveSlamStats?.keyframes ?? 0}</b>
                          </div>
                          <div class="slam-live-row">
                            <span class="faint">Map Points</span>
                            <b>{liveSlamStats?.mapPoints ?? 0}</b>
                          </div>
                          <div class="slam-live-row">
                            <span class="faint">Tags</span>
                            <b>{Math.max(liveSlamStats?.tags ?? 0, liveDetections.length)}</b>
                          </div>
                          {#if liveDepthStatus}
                            <div class="faint" style="grid-column:1/-1;font-size:10.5px">{liveDepthStatus}</div>
                          {:else if depthStreamLive && depthSourceCamera}
                            <div class="faint" style="grid-column:1/-1;font-size:10.5px">Depth active on <b>{depthSourceCamera}</b></div>
                          {/if}
                        {:else}
                          <div class="sec-empty" style="grid-column:1/-1">Start pipeline to view live SLAM &amp; depth outputs.</div>
                        {/if}
                      </div>
                      {#if onNavigate}
                        <button type="button" class="btn sm quiet" style="align-self:flex-start;margin-top:4px" onclick={() => onNavigate("results")}>
                          <Icon name="cube" />Open 3D Results →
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
                    {#if activeGraphTriggers.length > 0}
                      <div class="trigger-actions-bar" data-simple-triggers>
                        {#each activeGraphTriggers as trg (trg.key)}
                          <button
                            type="button"
                            class="btn sm"
                            data-simple-trigger={trg.topic}
                            disabled={!online || triggerBusyKey === trg.topic}
                            onclick={() => void firePipelineTrigger(trg.topic, trg.value, trg.label)}
                          >
                            <Icon name="bolt" />{triggerSentKey === trg.topic ? `${trg.label} ✓` : trg.label}
                          </button>
                        {/each}
                      </div>
                    {/if}
                    {#if isSelectedDepthPipe}
                      <div class="stereo-pair-box" data-depth-mode-box>
                        <label class="param-sel-row">
                          <span class="param-sel-lbl">Camera Input Mode</span>
                          <select
                            class="sel param-sel mono"
                            aria-label="Depth camera input mode"
                            data-depth-input-mode
                            value={currentDepthInputMode}
                            onchange={(e) => void applyDepthInputMode((e.currentTarget as HTMLSelectElement).value as DepthInputMode)}
                          >
                            <option value="mono">1 Camera (Mono Depth)</option>
                            <option value="stereo_dual">2 Separate Cameras (Dual-Cam Stereo)</option>
                            <option value="stereo_sbs">1 Side-by-Side Stereo Camera (SBS)</option>
                            <option value="adaptive">Adaptive Conditional (1-or-2 Cam Mono+Stereo)</option>
                          </select>
                        </label>
                      </div>
                    {/if}
                    {#if isSelectedStereoPipe || (isSelectedDepthPipe && (currentDepthInputMode === "stereo_dual" || currentDepthInputMode === "adaptive"))}
                      <div class="stereo-pair-box" data-stereo-camera-pickers>
                        <label class="param-sel-row">
                          <span class="param-sel-lbl">Left Camera</span>
                          <select
                            class="sel param-sel mono"
                            aria-label="Stereo left camera"
                            data-stereo-left-cam
                            value={activePipe.leftSocket ?? activePipe.cameraIds[0] ?? localCameraOptions[0]?.id ?? ""}
                            onchange={(e) => {
                              const left = (e.currentTarget as HTMLSelectElement).value;
                              const right = activePipe.rightSocket ?? activePipe.cameraIds[1] ?? localCameraOptions[1]?.id ?? localCameraOptions[0]?.id ?? "";
                              void setStereoSockets(activePipe.id, left, right);
                            }}
                          >
                            {@render groupedCamOptions()}
                          </select>
                        </label>
                        <label class="param-sel-row">
                          <span class="param-sel-lbl">Right Camera</span>
                          <select
                            class="sel param-sel mono"
                            aria-label="Stereo right camera"
                            data-stereo-right-cam
                            value={activePipe.rightSocket ?? activePipe.cameraIds[1] ?? localCameraOptions[1]?.id ?? localCameraOptions[0]?.id ?? ""}
                            onchange={(e) => {
                              const right = (e.currentTarget as HTMLSelectElement).value;
                              const left = activePipe.leftSocket ?? activePipe.cameraIds[0] ?? localCameraOptions[0]?.id ?? "";
                              void setStereoSockets(activePipe.id, left, right);
                            }}
                          >
                            {@render groupedCamOptions()}
                          </select>
                        </label>
                      </div>
                    {/if}

                    {#if (isSelectedMappingPipe || isSelectedStereoPipe || isSelectedDepthPipe) && availableAprilTagPipes.length > 0}
                      <div class="upstream-link-box" data-upstream-link-control>
                        <label class="param-sel-row param-sw-row">
                          <span class="param-sel-lbl">Link to active AprilTag pipeline</span>
                          <input
                            type="checkbox"
                            data-link-upstream-toggle
                            checked={Boolean(activePipe.upstreamPipeline)}
                            onchange={(e) => {
                              const checked = (e.currentTarget as HTMLInputElement).checked;
                              const target = checked ? (availableAprilTagPipes[0]?.id ?? "apriltag-live") : "";
                              void setPipelineUpstream(activePipe.id, target);
                            }}
                          />
                        </label>
                        {#if activePipe.upstreamPipeline}
                          <select
                            class="sel param-sel mono"
                            aria-label="Upstream AprilTag pipeline"
                            data-upstream-pipeline-select
                            value={activePipe.upstreamPipeline}
                            onchange={(e) => void setPipelineUpstream(activePipe.id, (e.currentTarget as HTMLSelectElement).value)}
                          >
                            {#each availableAprilTagPipes as ap (ap.id)}
                              <option value={ap.id}>{ap.name}</option>
                            {/each}
                          </select>
                        {/if}
                      </div>
                    {/if}

                    {#if selectedNode}
                      <div class="simple-node-card" data-simple-node-card={selectedNode.uid}>
                        <div class="snc-head">
                          <b class="ell">{selectedNode.name}</b>
                          <span class="sp"></span>
                          <button
                            type="button"
                            class="btn sm quiet"
                            data-edit-in-graph
                            onclick={() => {
                              viewMode = "graph";
                              previewExpanded = false;
                            }}
                          >
                            Edit in Graph
                          </button>
                        </div>
                        <div class="faint mono" style="font-size:10px">{selectedNode.catalogId} · {selectedNode.inputs.length} in / {selectedNode.outputs.length} out</div>
                      </div>
                    {/if}

                    {#if simpleParamSplit.primary.length > 0}
                      <div class="tune-params">
                        {#each simpleParamSplit.primary as item, idx (`${item.node.catalogId}-${item.param.key}-${idx}`)}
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
                          {#each simpleParamSplit.advanced as item, idx (`${item.node.catalogId}-${item.param.key}-${idx}`)}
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
          {#if groupBreadcrumb.length > 0}
            <div class="group-crumb-bar mono" data-group-breadcrumb>
              <button type="button" class="btn sm quiet" data-group-crumb-root onclick={exitToRootGraph}>Root</button>
              {#each groupBreadcrumb as crumb (crumb.uid)}
                <span class="faint">/</span>
                <b data-group-crumb-name>{crumb.name}</b>
              {/each}
              <span class="sp"></span>
              <span class="faint" style="font-size:10.5px">Editing group interior · Esc to return</span>
            </div>
          {/if}
          <!-- Full-Bleed Interactive Node Canvas -->
          <div
            bind:this={canvasEl}
            class="graph-canvas"
            class:wiring-active={Boolean(wiring)}
            data-graph-zoom={zoom}
            role="application"
            aria-label="Vision pipeline node graph canvas"
            onpointerdown={onCanvasPointerDown}
            onpointermove={onCanvasPointerMove}
            onpointerup={() => onCanvasPointerUp(false)}
            onpointerleave={() => onCanvasPointerUp(true)}
            oncontextmenu={openCanvasCtxMenu}
            onwheel={onCanvasWheel}
          >
            {#if canvasNodes.length === 0}
              <div class="faint mono" style="position:absolute;left:16px;top:14px;font-size:12px">
                {activePipe.id ? "Empty graph — right-click or use the Nodes drawer to add nodes." : "—"}
              </div>
            {/if}
            <div bind:this={panEl} class="graph-pan" style="transform:translate3d({Math.round(panX)}px, {Math.round(panY)}px, 0)">
            <div bind:this={worldEl} class="graph-world" style="zoom:{zoom}">
              <!-- Draggable Labeled Comment Frames / Regions (`metadata.frames`) -->
              {#each activeFrames as frm (frm.id)}
                <div
                  class="g-frame"
                  data-graph-frame={frm.id}
                  style="left:{frm.x}px; top:{frm.y}px; width:{frm.w}px; height:{frm.h}px; border-color:{frm.color}88; background:{frm.color}14;"
                >
                  <div
                    class="g-frame-head"
                    style="background:{frm.color}28; border-bottom-color:{frm.color}44;"
                    role="button"
                    tabindex="-1"
                    onpointerdown={(e) => startFrameDrag(e, frm, "move")}
                  >
                    {#if editingFrameId === frm.id}
                      <input
                        class="g-frame-inp mono"
                        data-frame-title-input={frm.id}
                        value={frm.title}
                        onpointerdown={(e) => e.stopPropagation()}
                        onchange={(e) => updateCommentFrame(frm.id, { title: (e.currentTarget as HTMLInputElement).value.trim() || "Frame" })}
                        onblur={() => (editingFrameId = null)}
                        onkeydown={(e) => {
                          if (e.key === "Enter" || e.key === "Escape") editingFrameId = null;
                        }}
                      />
                    {:else}
                      <span
                        class="g-frame-title ell"
                        role="button"
                        tabindex="-1"
                        data-frame-title={frm.id}
                        ondblclick={(e) => {
                          e.stopPropagation();
                          editingFrameId = frm.id;
                        }}
                      >
                        {frm.title}
                      </span>
                    {/if}
                    <span class="sp"></span>
                    <div class="g-frame-swatches" role="presentation" onpointerdown={(e) => e.stopPropagation()}>
                      {#each FRAME_COLORS as fc (fc.id)}
                        <button
                          type="button"
                          class="g-frame-sw"
                          class:on={frm.color === fc.color}
                          style="background:{fc.color}"
                          aria-label="Frame color {fc.label}"
                          onclick={() => updateCommentFrame(frm.id, { color: fc.color })}
                        ></button>
                      {/each}
                    </div>
                    <button
                      type="button"
                      class="g-frame-del"
                      data-delete-frame={frm.id}
                      title="Delete frame (keeps nodes)"
                      aria-label="Delete frame"
                      onpointerdown={(e) => e.stopPropagation()}
                      onclick={() => deleteCommentFrame(frm.id)}
                    >
                      <Icon name="x" />
                    </button>
                  </div>
                  <div
                    class="g-frame-resize"
                    role="presentation"
                    title="Resize comment frame"
                    onpointerdown={(e) => startFrameDrag(e, frm, "resize")}
                  ></div>
                </div>
              {/each}

              <!-- Wires SVG Layer (static zero-CPU Bezier paths + draggable Reroute dots) -->
              <svg class="wires-svg" width="2800" height="1800">
                {#each canvasEdges as ed (ed.id)}
                  {@const fn = canvasNodes.find((n) => n.uid === ed.fromNode)}
                  {@const tn = canvasNodes.find((n) => n.uid === ed.toNode)}
                  {#if fn && tn}
                    {@const p1 = portPos(fn, "out", ed.fromPort)}
                    {@const p2 = portPos(tn, "in", ed.toPort)}
                    {@const wireType = ed.type !== "Any" ? ed.type : effectivePortType(fn, "out", ed.fromPort)}
                    {@const col = (SOCKET_META[wireType] ?? SOCKET_META.Any).color}
                    {@const dots = activeReroutes[ed.id] ?? []}
                    {@const routed = buildRoutedPath(p1, p2, dots)}
                    {@const dPath = routed.d}
                    {@const edgeHi = hoveredEdgeId === ed.id}
                    {@const inactiveBranch =
                      (tn.catalogId === "logic.switch" &&
                        ((tn.inputs[ed.toPort]?.name === "if_false" && nodeStringParam(tn, "active_branch", "true") === "true") ||
                          (tn.inputs[ed.toPort]?.name === "if_true" && nodeStringParam(tn, "active_branch", "true") === "false"))) ||
                      (tn.catalogId === "logic.gate" && nodeStringParam(tn, "invert", "false") === "true" && tn.inputs[ed.toPort]?.name === "input")}
                    <g
                      data-edge="{fn.name} → {tn.name}"
                      data-edge-id={ed.id}
                      class="wire-g"
                      class:is-branch-inactive={inactiveBranch}
                      role="button"
                      tabindex="0"
                      aria-label="Wire {fn.name} to {tn.name}"
                      onpointerdown={(e) => e.stopPropagation()}
                      onpointerenter={() => (hoveredEdgeId = ed.id)}
                      onpointerleave={() => {
                        if (hoveredEdgeId === ed.id) hoveredEdgeId = null;
                      }}
                      oncontextmenu={(e) => openWireCtxMenu(e, ed.id)}
                      onclick={(e) => {
                        e.stopPropagation();
                        hoveredEdgeId = ed.id;
                      }}
                      ondblclick={(e) => {
                        e.stopPropagation();
                        const pt = toGraphCoords(e.clientX, e.clientY);
                        insertRerouteDot(ed.id, pt.x, pt.y);
                      }}
                      onkeydown={(e) => {
                        if (e.key === "Delete" || e.key === "Backspace") {
                          mutateActiveCanvas((nodes, edges) => ({ nodes, edges: edges.filter((x) => x.id !== ed.id) }));
                        }
                      }}
                    >
                      <path d={dPath} fill="none" stroke="transparent" stroke-width="14" />
                      <path
                        d={dPath}
                        fill="none"
                        stroke={col}
                        stroke-width={edgeHi ? "3.2" : "2.4"}
                        stroke-dasharray={inactiveBranch ? "5 5" : undefined}
                        stroke-linecap="round"
                        opacity={wiring ? 0.35 : inactiveBranch ? 0.36 : 0.92}
                      />
                      {#if isActiveRunning && !wiring && !inactiveBranch && groupBreadcrumb.length === 0 && boardWires.has(wireKey(activePipe.nodes, ed))}
                        <path
                          class="wire-flow"
                          d={dPath}
                          fill="none"
                          stroke="#ffffff"
                          stroke-width="1.6"
                          stroke-linecap="round"
                        />
                      {/if}
                      {#if ed.inserted && ed.inserted.length > 0}
                        <!-- What the board's planner put on this wire (a copy between workers), by its own ids. -->
                        {@const text = ed.inserted.join(" · ")}
                        {@const w = text.length * 6.1 + 12}
                        <g class="wire-inserted" data-edge-inserted={text} transform="translate({routed.mid.x} {routed.mid.y})">
                          <rect x={-w / 2} y="-9" width={w} height="18" rx="3" />
                          <text x="0" y="4" text-anchor="middle">{text}</text>
                        </g>
                      {/if}
                      {#if edgeHi && !wiring}
                        <g
                          class="wire-tap-btn"
                          data-wire-tap={ed.id}
                          transform="translate({routed.mid.x} {ed.inserted && ed.inserted.length > 0 ? routed.mid.y - 22 : routed.mid.y})"
                          role="button"
                          tabindex="-1"
                          aria-label="Inspect live signal on wire {fn.name} to {tn.name}"
                          onpointerdown={(e) => e.stopPropagation()}
                          onclick={(e) => {
                            e.stopPropagation();
                            openStagePreview(fn, fn.outputs[ed.fromPort]?.name);
                          }}
                          onkeydown={(e) => {
                            if (e.key === "Enter" || e.key === " ") {
                              e.preventDefault();
                              e.stopPropagation();
                              openStagePreview(fn, fn.outputs[ed.fromPort]?.name);
                            }
                          }}
                        >
                          <circle r="10" fill="#111620" stroke="#38bdf8" stroke-width="1.6" />
                          <path d="M-5.5 0 C-3.2 -3.4 3.2 -3.4 5.5 0 C3.2 3.4 -3.2 3.4 -5.5 0 Z" fill="none" stroke="#e2e8f0" stroke-width="1.2" />
                          <circle r="1.7" fill="#38bdf8" />
                        </g>
                      {/if}
                    </g>
                    {#each dots as dot (dot.id)}
                      <g
                        class="reroute-dot"
                        data-reroute-dot={dot.id}
                        data-reroute-edge={ed.id}
                        transform="translate({dot.x} {dot.y})"
                        role="button"
                        tabindex="0"
                        aria-label="Drag reroute junction (double-click to remove)"
                        onpointerdown={(e) => startRerouteDrag(e, ed.id, dot)}
                        ondblclick={(e) => {
                          e.stopPropagation();
                          removeRerouteDot(ed.id, dot.id);
                        }}
                        oncontextmenu={(e) => {
                          e.preventDefault();
                          e.stopPropagation();
                          removeRerouteDot(ed.id, dot.id);
                        }}
                      >
                        <circle r="10" fill="transparent" />
                        <circle r="5.5" fill="#111620" stroke={col} stroke-width="2.4" />
                        <circle r="2.2" fill={col} />
                      </g>
                    {/each}
                  {/if}
                {/each}

                {#if wiring}
                  {@const fn = canvasNodes.find((n) => n.uid === wiring!.fromNode)}
                  {#if fn}
                    {@const p1 = portPos(fn, "out", wiring.fromPort)}
                    <path
                      bind:this={liveWirePathEl}
                      d={edgePath(p1.x, p1.y, wiring.x, wiring.y)}
                      fill="none"
                      stroke={(SOCKET_META[wiring.type] ?? SOCKET_META.Any).color}
                      stroke-width="2.8"
                      stroke-dasharray="6 4"
                      stroke-linecap="round"
                    />
                  {/if}
                {/if}
              </svg>

              <!-- Draggable Graph Node Cards -->
              {#if marqueeBox}
                <div
                  class="graph-marquee"
                  data-graph-marquee
                  style="left:{Math.min(marqueeBox.x1, marqueeBox.x2)}px;top:{Math.min(marqueeBox.y1, marqueeBox.y2)}px;width:{Math.abs(marqueeBox.x2 - marqueeBox.x1)}px;height:{Math.abs(marqueeBox.y2 - marqueeBox.y1)}px"
                ></div>
              {/if}
              {#each canvasNodes as node (node.uid)}
                {@const isSel = node.uid === selectedNodeUid || selectedNodeUids.includes(node.uid)}
                {@const isMultiSel = selectedNodeUids.length >= 2 && selectedNodeUids.includes(node.uid)}
                {@const isGroup = node.catalogId === NODE_GROUP_CATALOG_ID}
                {@const isGroupIn = node.uid === GROUP_INPUT_UID}
                {@const isGroupOut = node.uid === GROUP_OUTPUT_UID}
                {@const isOrionSub = isOrionSubscribe(node.catalogId)}
                {@const isOrionPub = isOrionPublish(node.catalogId)}
                {@const isLogic = isLogicNode(node.catalogId)}
                {@const isMultiCam = isMultiCamDepthNode(node.catalogId)}
                {@const isTapped = tappedStage?.nodeUid === node.uid}
                {@const isWireSource = wiring?.fromNode === node.uid}
                {@const hasCompat = wiring ? nodeHasCompatibleInput(node, wiring.fromNode, wiring.type, wiring.rawType) : true}
                {@const t = timingByUid.get(node.uid)}
                {@const isWait = isBlockingWaitNode(node)}
                {@const pct = !isWait && t && computeTotalUs !== null && computeTotalUs > 0 ? Math.min(100, Math.round((t.avg / computeTotalUs) * 100)) : 0}
                {@const heat = heatMeta(pct, isWait)}
                {@const catCol = isGroupIn ? "#14b8a6" : isGroupOut ? "#a855f7" : isGroup ? "#a855f7" : isOrionSub ? "#06b6d4" : isOrionPub ? "#6366f1" : isLogic ? "#f59e0b" : (CATEGORY_COLOR[node.category] ?? "#64748b")}
                <div
                  class="g-node"
                  class:selected={isSel}
                  class:multi-sel={isMultiSel}
                  class:is-group={isGroup}
                  class:is-group-in={isGroupIn}
                  class:is-group-out={isGroupOut}
                  class:is-orion-sub={isOrionSub}
                  class:is-orion-pub={isOrionPub}
                  class:is-logic={isLogic}
                  class:is-tapped={isTapped}
                  class:bypassed={Boolean(node.bypassed)}
                  class:heat-on={showHeatmap}
                  class:wire-dim={Boolean(wiring && !isWireSource && !hasCompat)}
                  style="left:{node.x}px; top:{node.y}px; width:{NODE_W}px; {showHeatmap && t && !isSel ? `border-color:${heat.color};box-shadow:0 0 0 1px ${heat.color}66, 0 10px 24px rgba(0,0,0,0.48);` : ''}"
                  data-graph-node={node.uid}
                  data-node-kind={node.catalogId}
                  data-node-group={isGroup ? "1" : undefined}
                  data-group-boundary={isGroupIn ? "input" : isGroupOut ? "output" : undefined}
                  role="button"
                  tabindex="0"
                  onpointerdown={(e) => startNodeDrag(e, node)}
                  ondblclick={(e) => {
                    e.stopPropagation();
                    if (isGroup) openNodeGroup(node);
                  }}
                  oncontextmenu={(e) => openNodeCtxMenu(e, node)}
                  onkeydown={(e) => {
                    if (e.key === "Enter" || e.key === " ") {
                      selectedNodeUid = node.uid;
                      if (e.key === "Enter" && isGroup) openNodeGroup(node);
                    }
                  }}
                >
                  <div
                    class="g-node-head"
                    style="border-top:3px solid {showHeatmap && t ? heat.color : catCol}; {showHeatmap && t ? `background:${heat.bg};` : ''}"
                  >
                    {#if isGroupIn}
                      <span class="src-pill" style="background:#14b8a626;color:#2dd4bf;border-color:#14b8a655">In</span>
                    {:else if isGroupOut}
                      <span class="src-pill" style="background:#a855f726;color:#c084fc;border-color:#a855f755">Out</span>
                    {:else if isGroup}
                      <span class="src-pill src-daedalus" data-badge>Group</span>
                    {:else if isOrionSub}
                      <span class="src-pill src-orion">Orion</span>
                    {:else if isOrionPub}
                      <span class="src-pill src-orion-out">Orion</span>
                    {:else if isLogic}
                      <span class="src-pill src-logic">Logic</span>
                    {:else if badgeOf(node.catalogId)}
                      <span class="src-pill src-{badgeOf(node.catalogId)!.toLowerCase()}" data-badge>{badgeOf(node.catalogId)}</span>
                    {/if}
                    <b class="ell">{isOrionSub ? "Orion Subscribe" : isOrionPub ? "Orion Publish" : node.name}</b>
                    {#if !isGroupIn && !isGroupOut}
                      <button
                        type="button"
                        class="node-tap-btn"
                        class:on={isTapped}
                        data-node-tap={node.uid}
                        title="Preview live output of {node.name}"
                        aria-label="Preview live output of {node.name}"
                        onpointerdown={(e) => e.stopPropagation()}
                        onclick={(e) => {
                          e.stopPropagation();
                          if (isTapped) tappedStage = null;
                          else openStagePreview(node);
                        }}
                      >
                        <Icon name="eye" />
                      </button>
                    {/if}
                    {#if node.bypassed}
                      <span class="ms-pill mono" style="color:var(--warn-fg)">BYP</span>
                    {:else if isGroupIn}
                      <span class="ms-pill mono">{node.outputs.length} in</span>
                    {:else if isGroupOut}
                      <span class="ms-pill mono">{node.inputs.length} out</span>
                    {:else if isGroup}
                      <span class="ms-pill mono">{t ? fmtTimingUs(t.avg) : `${node.groupDef?.nodes.length ?? 0}n`}</span>
                    {:else}
                      <span class="ms-pill mono">{fmtTimingUs(t?.avg)}</span>
                    {/if}
                  </div>

                  <div class="node-heat-strip mono" class:open={showHeatmap} aria-hidden={!showHeatmap}>
                    <div class="heat-bar-row">
                      <div class="heat-track">
                        <div class="heat-fill" style="width:{isWait ? 100 : Math.min(100, pct)}%;background:{heat.color};opacity:{isWait ? 0.35 : 1}"></div>
                      </div>
                      <span style="color:{heat.color};font-weight:700" data-heat-pct={isWait ? "wait" : String(pct)}>{t ? (isWait ? "wait" : `${pct}%`) : "—"}</span>
                    </div>
                    <div class="heat-stats">
                      <span>a:{fmtTimingUs(t?.avg)}</span>
                      <span>p50:{fmtTimingUs(t?.p50)}</span>
                      <span>p90:{fmtTimingUs(t?.p90)}</span>
                      <span>max:{fmtTimingUs(t?.max)}</span>
                    </div>
                  </div>

                  <div class="g-ports">
                    <div class="g-col-in">
                      {#each node.inputs as port, pIdx (`in-${pIdx}`)}
                        {@const dispType = effectivePortType(node, "in", pIdx)}
                        {@const compat = Boolean(wiring && wiring.fromNode !== node.uid && (isSocketCompatible(wiring.type, port.type) || isSocketCompatible(wiring.rawType, port.type)))}
                        {@const incompat = Boolean(wiring && !compat)}
                        {@const isParamSock = Boolean(node.exposedParams?.includes(port.name))}
                        {@const isEditingOutPort = isGroupOut && editingBoundaryPort?.side === "out" && editingBoundaryPort.idx === pIdx}
                        <div
                          class="g-port-row in"
                          class:compat
                          class:incompat
                          class:param-sock={isParamSock}
                          data-socket="in"
                          data-socket-name={port.name}
                          data-socket-type={dispType}
                          data-exposed-socket={isParamSock ? port.name : undefined}
                          role="button"
                          tabindex="-1"
                          onpointerup={(e) => finishWire(e, node, pIdx, port.type)}
                        >
                          <span class="sock-dot" class:compat-glow={compat}>
                            {@render socketSvg(dispType, 13)}
                          </span>
                          {#if isEditingOutPort}
                            <input
                              class="bp-rename-inp mono"
                              data-boundary-port-rename="out:{pIdx}"
                              value={port.name}
                              onpointerdown={(e) => e.stopPropagation()}
                              onchange={(e) => {
                                renameGroupBoundaryPort("out", pIdx, (e.currentTarget as HTMLInputElement).value);
                                editingBoundaryPort = null;
                              }}
                              onblur={() => (editingBoundaryPort = null)}
                              onkeydown={(e) => {
                                if (e.key === "Enter") {
                                  renameGroupBoundaryPort("out", pIdx, (e.currentTarget as HTMLInputElement).value);
                                  editingBoundaryPort = null;
                                } else if (e.key === "Escape") {
                                  editingBoundaryPort = null;
                                }
                              }}
                            />
                          {:else if isGroupOut}
                            <button
                              type="button"
                              class="mono bp-name ell"
                              title="Click to rename output port"
                              data-boundary-port-label="out:{pIdx}"
                              onpointerdown={(e) => e.stopPropagation()}
                              onclick={(e) => {
                                e.stopPropagation();
                                editingBoundaryPort = { side: "out", idx: pIdx };
                              }}
                            >
                              {port.name}
                            </button>
                            <button
                              type="button"
                              class="bp-rm-btn"
                              data-boundary-port-remove="out:{pIdx}"
                              title="Remove output port {port.name}"
                              aria-label="Remove output port {port.name}"
                              onpointerdown={(e) => e.stopPropagation()}
                              onclick={(e) => {
                                e.stopPropagation();
                                removeGroupBoundaryPort("out", pIdx);
                              }}
                            >×</button>
                          {:else}
                            <span class="mono">{port.name}</span>
                          {/if}
                        </div>
                      {/each}
                    </div>
                    <div class="g-col-out">
                      {#each node.outputs as port, pIdx (`out-${pIdx}`)}
                        {@const dispType = effectivePortType(node, "out", pIdx)}
                        {@const isEditingInPort = isGroupIn && editingBoundaryPort?.side === "in" && editingBoundaryPort.idx === pIdx}
                        <div
                          class="g-port-row out"
                          data-socket="out"
                          data-socket-name={port.name}
                          data-socket-type={dispType}
                          role="button"
                          tabindex="-1"
                          onpointerdown={(e) => startWire(e, node, pIdx, dispType)}
                        >
                          {#if isEditingInPort}
                            <input
                              class="bp-rename-inp mono"
                              data-boundary-port-rename="in:{pIdx}"
                              value={port.name}
                              onpointerdown={(e) => e.stopPropagation()}
                              onchange={(e) => {
                                renameGroupBoundaryPort("in", pIdx, (e.currentTarget as HTMLInputElement).value);
                                editingBoundaryPort = null;
                              }}
                              onblur={() => (editingBoundaryPort = null)}
                              onkeydown={(e) => {
                                if (e.key === "Enter") {
                                  renameGroupBoundaryPort("in", pIdx, (e.currentTarget as HTMLInputElement).value);
                                  editingBoundaryPort = null;
                                } else if (e.key === "Escape") {
                                  editingBoundaryPort = null;
                                }
                              }}
                            />
                          {:else if isGroupIn}
                            <button
                              type="button"
                              class="bp-rm-btn"
                              data-boundary-port-remove="in:{pIdx}"
                              title="Remove input port {port.name}"
                              aria-label="Remove input port {port.name}"
                              onpointerdown={(e) => e.stopPropagation()}
                              onclick={(e) => {
                                e.stopPropagation();
                                removeGroupBoundaryPort("in", pIdx);
                              }}
                            >×</button>
                            <button
                              type="button"
                              class="mono bp-name ell"
                              title="Click to rename input port"
                              data-boundary-port-label="in:{pIdx}"
                              onpointerdown={(e) => e.stopPropagation()}
                              onclick={(e) => {
                                e.stopPropagation();
                                editingBoundaryPort = { side: "in", idx: pIdx };
                              }}
                            >
                              {port.name}
                            </button>
                          {:else}
                            <span class="mono">{port.name}</span>
                          {/if}
                          <span class="sock-dot">
                            {@render socketSvg(dispType, 13)}
                          </span>
                        </div>
                      {/each}
                    </div>
                  </div>

                  {#if isGroupIn}
                    <div class="g-node-bind" role="presentation" onpointerdown={(e) => e.stopPropagation()}>
                      <button type="button" class="btn sm quiet group-add-port-btn" data-group-add-input onclick={() => addGroupBoundaryPort("in", "Any")}>
                        + Add Input
                      </button>
                    </div>
                  {:else if isGroupOut}
                    <div class="g-node-bind" role="presentation" onpointerdown={(e) => e.stopPropagation()}>
                      <button type="button" class="btn sm quiet group-add-port-btn" data-group-add-output onclick={() => addGroupBoundaryPort("out", "Any")}>
                        + Add Output
                      </button>
                    </div>
                  {:else if isGroup}
                    <div class="g-node-bind" role="presentation" onpointerdown={(e) => e.stopPropagation()}>
                      <span class="faint mono" style="font-size:10px">Double-click to open</span>
                    </div>
                  {:else if isOrionSub}
                    {@const peerVal = nodeStringParam(node, "peer", "local")}
                    {@const topicVal = resolveOrionTopic(node, orionTopicChoices[0]?.topic ?? "vision.apriltag-live.detections")}
                    {@const isKnownPeer = orionPeers.some((p) => p.value === peerVal)}
                    <div class="g-node-bind orion-bind" role="presentation" onpointerdown={(e) => e.stopPropagation()}>
                      <select
                        class="sel node-bind-sel mono"
                        aria-label="Orion peer board"
                        data-orion-peer={node.uid}
                        value={isKnownPeer ? peerVal : "__custom__"}
                        onchange={(e) => {
                          const v = (e.currentTarget as HTMLSelectElement).value;
                          setOrionSubscribeBinding(node, v === "__custom__" ? "10.0.0.2:5800" : v, topicVal);
                        }}
                      >
                        {#each orionPeers as pr (pr.value)}
                          <option value={pr.value}>{pr.label}</option>
                        {/each}
                        <option value="__custom__">Custom host:port…</option>
                      </select>
                      {#if !isKnownPeer}
                        <input
                          class="inp mono"
                          style="height:20px;font-size:10px;width:100%"
                          aria-label="Custom Orion peer host:port"
                          data-orion-peer-custom={node.uid}
                          value={peerVal}
                          placeholder="host:port"
                          onchange={(e) => setOrionSubscribeBinding(node, (e.currentTarget as HTMLInputElement).value.trim() || "local", topicVal)}
                        />
                      {/if}
                      <OrionTopicCombobox
                        value={topicVal}
                        options={orionComboOptions}
                        variant="node"
                        testId={node.uid}
                        ariaLabel="Orion subscribe topic"
                        placeholder="Search or enter Orion topic…"
                        onChange={(nextTopic) => setOrionSubscribeBinding(node, peerVal, nextTopic)}
                      />
                      {#if topicVal.startsWith("trigger.")}
                        {@const trigLbl = triggerLabelForNode(node, topicVal)}
                        <button
                          type="button"
                          class="btn sm pri graph-trig-btn"
                          data-graph-trigger-btn={node.uid}
                          disabled={!online || triggerBusyKey === topicVal}
                          onclick={() => void firePipelineTrigger(topicVal, true, trigLbl)}
                        >
                          <Icon name="bolt" />{triggerSentKey === topicVal ? `${trigLbl} ✓` : trigLbl}
                        </button>
                      {/if}
                    </div>
                  {:else if isOrionPub}
                    {@const pubTopic = resolveOrionTopic(node, `vision.${activePipe.id || "pipeline"}.output`)}
                    {@const hasClash = orionTopicClashes.clashingNodeUids.has(node.uid)}
                    <div class="g-node-bind orion-bind" role="presentation" onpointerdown={(e) => e.stopPropagation()}>
                      <div class="orion-lbl-row mono">
                        <span class="orion-lbl">ORION TOPIC</span>
                        {#if hasClash}
                          <span class="orion-clash-badge" data-orion-topic-clash={node.uid} title="Another Orion Publish node also publishes to '{pubTopic}'">⚠ Topic clash</span>
                        {/if}
                      </div>
                      <input
                        class="inp mono"
                        class:orion-clash-inp={hasClash}
                        style="height:20px;font-size:10px;width:100%"
                        aria-label="Published Orion topic"
                        data-orion-publish-input={node.uid}
                        value={pubTopic}
                        placeholder="vision.pipeline.topic"
                        onchange={(e) => setOrionPublishTopic(node, (e.currentTarget as HTMLInputElement).value)}
                      />
                    </div>
                  {:else if isMultiCam}
                    {@const camSocketCount = node.inputs.filter((i) => /^cam_\d+$|^left$|^right$/.test(i.name)).length}
                    <div class="g-node-bind multicam-bind" role="presentation" onpointerdown={(e) => e.stopPropagation()}>
                      <span class="faint mono" style="font-size:10px">{camSocketCount <= 1 ? "Mono" : camSocketCount === 2 ? "Stereo" : `${camSocketCount}-Cam`}</span>
                      <span class="sp"></span>
                      {#if camSocketCount > 1}
                        <button
                          type="button"
                          class="btn sm quiet"
                          style="height:18px;padding:0 5px;font-size:9.5px"
                          data-remove-cam-socket={node.uid}
                          onclick={() => removeDepthCameraSocket(node)}
                        >
                          - Cam
                        </button>
                      {/if}
                      <button
                        type="button"
                        class="btn sm quiet"
                        style="height:18px;padding:0 5px;font-size:9.5px"
                        data-add-cam-socket={node.uid}
                        onclick={() => addDepthCameraSocket(node)}
                      >
                        + Add Camera
                      </button>
                    </div>
                  {:else if node.catalogId === "eidos:localization.multi_pose_fuse"}
                    <div class="g-node-bind multicam-bind" role="presentation" onpointerdown={(e) => e.stopPropagation()}>
                      <button
                        type="button"
                        class="btn sm quiet"
                        style="height:20px;font-size:10px;width:100%;justify-content:center"
                        data-node-add-orion-input={node.uid}
                        onclick={() => addOrionPoseInput(node)}
                      >
                        + Add Orion Input
                      </button>
                    </div>
                  {:else if isSingleCamNode(node.catalogId)}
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
                        {@render groupedCamOptions()}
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
                          onchange={(e) => {
                            const nextLeft = (e.currentTarget as HTMLSelectElement).value;
                            const curRight = nodeStringParam(node, "right_camera", liveCameraOptions[1]?.id ?? liveCameraOptions[0]?.id ?? "");
                            setNodeBindingParam(
                              node,
                              "left_camera",
                              "Left Camera",
                              nextLeft,
                              liveCameraOptions.map((c) => c.id),
                            );
                            if (isSelectedDepthPipe || isSelectedStereoPipe) {
                              void setStereoSockets(activePipe.id, nextLeft, curRight);
                            }
                          }}
                        >
                          {@render groupedCamOptions()}
                        </select>
                      </label>
                      <label class="bind-pair">
                        <span class="faint mono">R</span>
                        <select
                          class="sel node-bind-sel mono"
                          aria-label="Right stereo camera"
                          value={nodeStringParam(node, "right_camera", liveCameraOptions[1]?.id ?? liveCameraOptions[0]?.id ?? "")}
                          onchange={(e) => {
                            const nextRight = (e.currentTarget as HTMLSelectElement).value;
                            const curLeft = nodeStringParam(node, "left_camera", liveCameraOptions[0]?.id ?? "");
                            setNodeBindingParam(
                              node,
                              "right_camera",
                              "Right Camera",
                              nextRight,
                              liveCameraOptions.map((c) => c.id),
                            );
                            if (isSelectedDepthPipe || isSelectedStereoPipe) {
                              void setStereoSockets(activePipe.id, curLeft, nextRight);
                            }
                          }}
                        >
                          {@render groupedCamOptions()}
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
            </div>

            <!-- Live Per-Stage Preview / Tap Panel (`👁` on any node or output port) -->
            {#if tappedStageNode && tappedStage}
              <StagePreviewPane
                {boardId}
                graphId={activePipe.id}
                node={tappedStageNode}
                nodeIndex={tappedStageNodeIndex}
                portName={tappedStage.portName}
                isRunning={isActiveRunning}
                timing={timingByUid.get(tappedStageNode.uid) ? {
                  avg: timingByUid.get(tappedStageNode.uid)!.avg,
                  p50: timingByUid.get(tappedStageNode.uid)!.p50 ?? timingByUid.get(tappedStageNode.uid)!.avg,
                  p90: timingByUid.get(tappedStageNode.uid)!.p90 ?? timingByUid.get(tappedStageNode.uid)!.avg,
                  p99: timingByUid.get(tappedStageNode.uid)!.p99 ?? timingByUid.get(tappedStageNode.uid)!.avg,
                  max: timingByUid.get(tappedStageNode.uid)!.max ?? timingByUid.get(tappedStageNode.uid)!.avg,
                } : null}
                liveCameraSrc={activePreviewSrc}
                {liveDetections}
                {liveFeatures}
                liveDepthStatus={liveDepthStatus || null}
                {streamFps}
                onSelectPort={(p) => {
                  if (tappedStage) tappedStage = { ...tappedStage, portName: p };
                }}
                onClose={() => (tappedStage = null)}
              />
            {/if}

            <!-- Ctrl+F Instant Graph Node Search & Jump Popup -->
            {#if showGraphSearch}
              <div
                class="graph-search-box"
                data-graph-search
                role="dialog"
                tabindex="-1"
                aria-label="Find node in graph"
                onpointerdown={(e) => e.stopPropagation()}
              >
                <div class="gs-top">
                  <Icon name="search" />
                  <input
                    bind:this={graphSearchInputEl}
                    class="gs-inp mono"
                    data-graph-search-input
                    placeholder="Jump to node or group…"
                    bind:value={graphSearchQuery}
                    onkeydown={(e) => {
                      if (e.key === "Escape") showGraphSearch = false;
                      if (e.key === "Enter" && graphSearchMatches.length > 0) jumpToGraphNode(graphSearchMatches[0]!);
                    }}
                  />
                  <span class="faint mono" style="font-size:10px">{graphSearchMatches.length}</span>
                  <button type="button" class="btn sm quiet" style="height:20px;padding:0 5px" onclick={() => (showGraphSearch = false)}>
                    <Icon name="x" />
                  </button>
                </div>
                <div class="gs-list">
                  {#each graphSearchMatches.slice(0, 10) as match (match.uid)}
                    <button
                      type="button"
                      class="gs-item"
                      data-graph-search-hit={match.uid}
                      onclick={() => jumpToGraphNode(match)}
                    >
                      <b class="ell">{match.name}</b>
                      <span class="faint mono ell">{match.catalogId}</span>
                    </button>
                  {:else}
                    <div class="faint mono" style="padding:8px;font-size:10.5px">No matching nodes.</div>
                  {/each}
                </div>
              </div>
            {/if}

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
                {#each canvasEdges as ed (ed.id)}
                  {@const fn = canvasNodes.find((n) => n.uid === ed.fromNode)}
                  {@const tn = canvasNodes.find((n) => n.uid === ed.toNode)}
                  {#if fn && tn}
                    <line
                      x1={fn.x + NODE_W}
                      y1={fn.y + 44}
                      x2={tn.x}
                      y2={tn.y + 44}
                      stroke={(SOCKET_META[ed.type] ?? SOCKET_META.Any).color}
                      stroke-width="11"
                      opacity="0.72"
                    />
                  {/if}
                {/each}
                {#each canvasNodes as n (n.uid)}
                  {@const t = timingByUid.get(n.uid)}
                  {@const isWait = isBlockingWaitNode(n)}
                  {@const pct = !isWait && t && computeTotalUs !== null && computeTotalUs > 0 ? Math.min(100, Math.round((t.avg / computeTotalUs) * 100)) : 0}
                  <rect
                    data-minimap-node={n.uid}
                    x={n.x}
                    y={n.y}
                    width={NODE_W}
                    height="96"
                    rx="14"
                    fill={n.uid === selectedNodeUid ? "#e5484d" : n.uid === GROUP_INPUT_UID ? "#14b8a6" : n.uid === GROUP_OUTPUT_UID ? "#a855f7" : showHeatmap && t ? heatMeta(pct, isWait).color : "#64748b"}
                  />
                {/each}
                <!-- Exact Live Viewport Rectangle synced 1:1 to panX, panY, zoom & canvasEl size -->
                <rect
                  bind:this={miniVpRectEl}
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
                  <b class="ell" style="font-size:11px;flex-shrink:1;min-width:44px">Live Preview</b>
                  <span class="chip {isDetectionsLive ? 'ok' : 'neu'} mono" style="font-size:10px;flex-shrink:0">
                    {liveDetections.length} {liveDetections.length === 1 ? "tag" : "tags"}
                  </span>
                  <span class="faint mono" style="font-size:10px;white-space:nowrap;flex-shrink:0" data-pipeline-rates>
                    {camStatus === "live" && streamFps > 0 ? `camera ${streamFps} fps` : "camera — fps"}{resultRateText ? ` · ${resultRateText}` : ""}
                  </span>
                  <span class="sp"></span>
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
                      {#key `${previewStreamKey}:${previewNonce}`}
                        <img
                          class="simple-img"
                          src={activePreviewSrc}
                          alt="Live pipeline preview"
                          use:releaseMjpegImg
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
                      {/key}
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
                    {#if showOverlay && (isSelectedFeaturesPipe || isSelectedDepthPipe || isSelectedMappingPipe) && liveFeatures && liveFeatures.length > 0 && featureFrame}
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
              {@const isWait = isBlockingWaitNode(selectedNode)}
              {@const pct = !isWait && t && computeTotalUs !== null && computeTotalUs > 0 ? Math.min(100, Math.round((t.avg / computeTotalUs) * 100)) : 0}
              {@const heat = heatMeta(pct, isWait)}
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
                <!-- Per-Node Execution Timing Card (honest µs / ms units — never uppercase µ into M!) -->
                <div class="insp-timing-card" data-insp-timing-card>
                  <div class="insp-timing-top">
                    <span class="sec-lbl" data-insp-timing-header>Execution Timing{isHeatmapLive ? " · LIVE" : ""}</span>
                    <span class="mono" style="font-size:10.5px;font-weight:700;color:{heat.color}">{t ? (isWait ? "frame wait" : `${pct}% compute`) : "—"}</span>
                  </div>
                  <div class="heat-track" style="margin:4px 0 6px">
                    <div class="heat-fill" style="width:{isWait ? 100 : Math.min(100, pct)}%;background:{heat.color};opacity:{isWait ? 0.35 : 1}"></div>
                  </div>
                  <div class="timing-grid mono" data-insp-timing-values>
                    <div><span class="faint">avg</span><b>{fmtTimingUs(t?.avg)}</b></div>
                    <div><span class="faint">p50</span><b>{fmtTimingUs(t?.p50)}</b></div>
                    <div><span class="faint">p90</span><b>{fmtTimingUs(t?.p90)}</b></div>
                    <div><span class="faint">p99</span><b>{fmtTimingUs(t?.p99)}</b></div>
                    <div><span class="faint">max</span><b>{fmtTimingUs(t?.max)}</b></div>
                  </div>
                </div>

                {#if orionTopicClashes.clashingNodeUids.has(selectedNode.uid)}
                  {@const clashTopic = nodeStringParam(selectedNode, "topic", "")}
                  <div class="insp-clash-banner mono" data-insp-topic-clash>
                    ⚠ Topic clash: <b>{clashTopic}</b> is published by multiple Orion Publish nodes in this graph. Give each publish node a distinct topic.
                  </div>
                {/if}

                {#if selectedNode.catalogId === NODE_GROUP_CATALOG_ID && selectedNode.groupDef}
                  <div class="group-insp-acts">
                    <label class="param-sel-row">
                      <span class="param-sel-lbl">Group Name</span>
                      <input
                        class="inp mono"
                        value={selectedNode.name}
                        aria-label="Group name"
                        data-insp-group-name
                        oninput={(e) => {
                          const v = (e.currentTarget as HTMLInputElement).value;
                          mutatePipe((p) => ({
                            ...p,
                            nodes: p.nodes.map((n) =>
                              n.uid === selectedNode.uid && n.groupDef
                                ? { ...n, name: v, groupDef: { ...n.groupDef, name: v } }
                                : n,
                            ),
                          }));
                        }}
                      />
                    </label>
                    <label class="param-sel-row">
                      <span class="param-sel-lbl">Description</span>
                      <input
                        class="inp mono"
                        value={selectedNode.groupDef.desc ?? ""}
                        aria-label="Group description"
                        data-insp-group-desc
                        placeholder="Describe what this group computes…"
                        oninput={(e) => {
                          const v = (e.currentTarget as HTMLInputElement).value;
                          mutatePipe((p) => ({
                            ...p,
                            nodes: p.nodes.map((n) =>
                              n.uid === selectedNode.uid && n.groupDef
                                ? { ...n, groupDef: { ...n.groupDef, desc: v } }
                                : n,
                            ),
                          }));
                        }}
                      />
                    </label>
                    <button type="button" class="btn sm pri" data-insp-open-group onclick={() => openNodeGroup(selectedNode)}>
                      <Icon name="layers" />Open Group ({selectedNode.groupDef.nodes.length} nodes)
                    </button>
                    <button type="button" class="btn sm" data-insp-ungroup onclick={() => ungroupNode(selectedNode)}>
                      <Icon name="grid" />Ungroup Nodes
                    </button>
                    <button type="button" class="btn sm quiet" data-insp-save-group onclick={() => saveNodeGroupToLibrary(selectedNode)}>
                      <Icon name="star" />Save to Custom Library
                    </button>
                  </div>
                {:else if isOrionSubscribe(selectedNode.catalogId)}
                  {@const inspPeerVal = nodeStringParam(selectedNode, "peer", "local")}
                  {@const inspTopicVal = resolveOrionTopic(selectedNode, orionTopicChoices[0]?.topic ?? "vision.apriltag-live.detections")}
                  {@const inspKnownPeer = orionPeers.some((p) => p.value === inspPeerVal)}
                  <div class="group-insp-acts" data-insp-orion-sub>
                    <label class="param-sel-row">
                      <span class="param-sel-lbl">Board / Peer</span>
                      <select
                        class="sel param-sel mono"
                        aria-label="Inspector Orion peer"
                        data-insp-orion-peer
                        value={inspKnownPeer ? inspPeerVal : "__custom__"}
                        onchange={(e) => {
                          const v = (e.currentTarget as HTMLSelectElement).value;
                          setOrionSubscribeBinding(selectedNode, v === "__custom__" ? "10.0.0.2:5800" : v, inspTopicVal);
                        }}
                      >
                        {#each orionPeers as pr (pr.value)}
                          <option value={pr.value}>{pr.label}</option>
                        {/each}
                        <option value="__custom__">Custom host:port…</option>
                      </select>
                    </label>
                    {#if !inspKnownPeer}
                      <label class="param-sel-row">
                        <span class="param-sel-lbl">Custom Peer Host:Port</span>
                        <input
                          class="inp mono"
                          value={inspPeerVal}
                          placeholder="host:port"
                          onchange={(e) => setOrionSubscribeBinding(selectedNode, (e.currentTarget as HTMLInputElement).value.trim() || "local", inspTopicVal)}
                        />
                      </label>
                    {/if}
                    <div class="param-sel-row">
                      <span class="param-sel-lbl">Orion Topic</span>
                      <OrionTopicCombobox
                        value={inspTopicVal}
                        options={orionComboOptions}
                        variant="inspector"
                        testId="insp"
                        ariaLabel="Inspector Orion subscribe topic"
                        onChange={(nextTopic) => setOrionSubscribeBinding(selectedNode, inspPeerVal, nextTopic)}
                      />
                    </div>
                  </div>
                {:else if selectedNode.uid === GROUP_INPUT_UID || selectedNode.uid === GROUP_OUTPUT_UID}
                  {@const bpSide = selectedNode.uid === GROUP_INPUT_UID ? "in" : "out"}
                  {@const bpList = bpSide === "in" ? (activeOpenGroupNode?.groupDef?.inputs ?? []) : (activeOpenGroupNode?.groupDef?.outputs ?? [])}
                  <div class="group-insp-acts" data-insp-boundary-ports={bpSide}>
                    <div class="faint" style="font-size:11px">
                      {bpSide === "in"
                        ? "Add, rename, remove, or type-pin Group Input sockets. Auto (Any) inherits the connected wire type."
                        : "Add, rename, remove, or type-pin Group Output sockets. Auto (Any) inherits the plugged output type."}
                    </div>
                    <div class="bp-insp-list">
                      {#each bpList as bp, bIdx (`${bpSide}-${bIdx}`)}
                        <div class="bp-insp-row" data-insp-port-row="{bpSide}:{bIdx}">
                          <input
                            class="inp mono bp-insp-name"
                            aria-label="Port name"
                            data-insp-port-name="{bpSide}:{bIdx}"
                            value={bp.name}
                            onchange={(e) => renameGroupBoundaryPort(bpSide, bIdx, (e.currentTarget as HTMLInputElement).value)}
                          />
                          <select
                            class="sel mono bp-insp-type"
                            aria-label="Port type"
                            data-insp-port-type="{bpSide}:{bIdx}"
                            value={bp.pinnedType ? bp.type : "Any"}
                            onchange={(e) => setGroupBoundaryPortType(bpSide, bIdx, (e.currentTarget as HTMLSelectElement).value as SocketType)}
                          >
                            <option value="Any">Auto ({bp.type})</option>
                            {#each ALL_SOCKET_TYPES.filter((t) => t !== "Any") as st (st)}
                              <option value={st}>{st}</option>
                            {/each}
                          </select>
                          <button
                            type="button"
                            class="btn sm quiet bp-insp-rm"
                            data-insp-port-remove="{bpSide}:{bIdx}"
                            title="Remove port {bp.name}"
                            aria-label="Remove port {bp.name}"
                            onclick={() => removeGroupBoundaryPort(bpSide, bIdx)}
                          >×</button>
                        </div>
                      {/each}
                    </div>
                    <button
                      type="button"
                      class="btn sm pri"
                      data-insp-add-boundary-port={bpSide}
                      onclick={() => addGroupBoundaryPort(bpSide, "Any")}
                    >
                      <Icon name="plus" />{bpSide === "in" ? "Add Group Input (Any)" : "Add Group Output (Any)"}
                    </button>
                  </div>
                {:else if selectedNode.catalogId === "eidos:localization.multi_pose_fuse"}
                  <div class="group-insp-acts">
                    <div class="faint" style="font-size:11px">
                      Combine poses from multiple local cameras, peer Razes, or 3D Mapping pipelines over Orion.
                    </div>
                    <button
                      type="button"
                      class="btn sm pri"
                      data-insp-add-orion-input
                      onclick={() => addOrionPoseInput(selectedNode)}
                    >
                      <Icon name="plus" />Add Orion Input
                    </button>
                  </div>
                {:else if isSelectedDepthPipe && isMultiCamDepthNode(selectedNode.catalogId)}
                  <label class="param-sel-row">
                    <span class="param-sel-lbl">Camera Input Mode</span>
                    <select
                      class="sel param-sel mono"
                      aria-label="Inspector depth camera input mode"
                      data-insp-depth-input-mode
                      value={currentDepthInputMode}
                      onchange={(e) => void applyDepthInputMode((e.currentTarget as HTMLSelectElement).value as DepthInputMode)}
                    >
                      <option value="mono">1 Camera (Mono Depth)</option>
                      <option value="stereo_dual">2 Separate Cameras (Dual-Cam Stereo)</option>
                      <option value="stereo_sbs">1 Side-by-Side Stereo Camera (SBS)</option>
                      <option value="adaptive">Adaptive Conditional (1-or-2 Cam Mono+Stereo)</option>
                    </select>
                  </label>
                {:else if isSingleCamNode(selectedNode.catalogId)}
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
                      {@render groupedCamOptions()}
                    </select>
                  </label>
                {:else if isStereoCamNode(selectedNode.catalogId)}
                  <label class="param-sel-row">
                    <span class="param-sel-lbl">Left Camera</span>
                    <select
                      class="sel param-sel mono"
                      aria-label="Inspector left camera"
                      value={nodeStringParam(selectedNode, "left_camera", liveCameraOptions[0]?.id ?? "")}
                      onchange={(e) => {
                        const nextLeft = (e.currentTarget as HTMLSelectElement).value;
                        const curRight = nodeStringParam(selectedNode, "right_camera", liveCameraOptions[1]?.id ?? liveCameraOptions[0]?.id ?? "");
                        setNodeBindingParam(
                          selectedNode,
                          "left_camera",
                          "Left Camera",
                          nextLeft,
                          liveCameraOptions.map((c) => c.id),
                        );
                        if (isSelectedDepthPipe || isSelectedStereoPipe) {
                          void setStereoSockets(activePipe.id, nextLeft, curRight);
                        }
                      }}
                    >
                      {@render groupedCamOptions()}
                    </select>
                  </label>
                  <label class="param-sel-row">
                    <span class="param-sel-lbl">Right Camera</span>
                    <select
                      class="sel param-sel mono"
                      aria-label="Inspector right camera"
                      value={nodeStringParam(selectedNode, "right_camera", liveCameraOptions[1]?.id ?? liveCameraOptions[0]?.id ?? "")}
                      onchange={(e) => {
                        const nextRight = (e.currentTarget as HTMLSelectElement).value;
                        const curLeft = nodeStringParam(selectedNode, "left_camera", liveCameraOptions[0]?.id ?? "");
                        setNodeBindingParam(
                          selectedNode,
                          "right_camera",
                          "Right Camera",
                          nextRight,
                          liveCameraOptions.map((c) => c.id),
                        );
                        if (isSelectedDepthPipe || isSelectedStereoPipe) {
                          void setStereoSockets(activePipe.id, curLeft, nextRight);
                        }
                      }}
                    >
                      {@render groupedCamOptions()}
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

                {#if selectedNode.catalogId === "eidos:led.play"}
                  {@const animVal = nodeStringParam(selectedNode, "animation", "target")}
                  {@const elseAnimVal = nodeStringParam(selectedNode, "else_animation", "")}
                  <div class="insp-tagmap-card" data-insp-led-play>
                    <div class="insp-timing-top">
                      <span class="sec-lbl">LED Studio Animation</span>
                      <span class="chip acc mono">{boardLedAnimations.length} available</span>
                    </div>
                    <div class="param-sel-row" style="margin-top:4px">
                      <span class="param-sel-lbl">Animation (when active)</span>
                      <OrionTopicCombobox
                        value={animVal}
                        options={ledAnimComboOptions}
                        placeholder="target"
                        ariaLabel="LED Play animation"
                        variant="inspector"
                        onChange={(nextName) => {
                          setParamText(selectedNode, "animation", nextName);
                        }}
                      />
                    </div>
                    <div class="param-sel-row" style="margin-top:4px">
                      <span class="param-sel-lbl">Else Animation (optional)</span>
                      <OrionTopicCombobox
                        value={elseAnimVal}
                        options={[{ topic: "", type: "none", peer: "release ring" }, ...ledAnimComboOptions]}
                        placeholder="none (release when inactive)"
                        ariaLabel="LED Play else animation"
                        variant="inspector"
                        onChange={(nextName) => {
                          setParamText(selectedNode, "else_animation", nextName);
                        }}
                      />
                    </div>
                    <div class="faint" style="font-size:10px;line-height:1.35">
                      Pick any shipped or custom animation saved in <b>LED Studio</b>.
                    </div>
                  </div>
                {/if}

                {#if selectedNode.catalogId === "eidos:aruco.tag_map" || selectedNode.catalogId === "eidos:aruco.multi_tag_pose" || (isOrionSubscribe(selectedNode.catalogId) && resolveOrionTopic(selectedNode, "") === "field.tag_map")}
                  {@const activeMapId = boardTagMap?.id ?? "2026-rebuilt-welded"}
                  {@const mapPresets = boardTagMap?.presets ?? DEFAULT_BOARD_TAG_MAP_PRESETS}
                  <div class="insp-tagmap-card" data-insp-tag-map>
                    <div class="insp-timing-top">
                      <span class="sec-lbl">Board Tag Map (field.tag_map)</span>
                      <span class="chip ok mono" data-insp-tag-map-count>
                        {boardTagMap ? `${boardTagMap.tag_count} tags` : "32 tags"}
                      </span>
                    </div>
                    <label class="param-sel-row" style="margin-top:4px">
                      <select
                        class="sel param-sel mono"
                        aria-label="Active board Tag Map"
                        data-insp-tag-map-select
                        disabled={tagMapBusy}
                        value={mapPresets.some((p) => p.id === activeMapId) ? activeMapId : "custom"}
                        onchange={(e) => void applyBoardTagMapPreset((e.currentTarget as HTMLSelectElement).value)}
                      >
                        {#each mapPresets as pr (pr.id)}
                          <option value={pr.id}>{pr.name} ({pr.tag_count} tags)</option>
                        {/each}
                        {#if activeMapId === "custom" || !mapPresets.some((p) => p.id === activeMapId)}
                          <option value="custom">{boardTagMap?.name ?? "Custom Tag Map"} ({boardTagMap?.tag_count ?? 0} tags)</option>
                        {/if}
                      </select>
                    </label>
                    <div class="faint" style="font-size:10px;line-height:1.35">
                      Pushes the active AprilTag layout directly onto the board's Orion <code>field.tag_map</code> topic.
                    </div>
                  </div>
                {/if}

                {#if selectedNode.params.filter((p) => !(isOrionSubscribe(selectedNode.catalogId) ? ["camera", "left_camera", "right_camera", "resource", "peer", "topic", "source_pipeline", "channel"] : selectedNode.catalogId === "eidos:aruco.tag_map" ? ["camera", "left_camera", "right_camera", "resource", "preset"] : ["camera", "left_camera", "right_camera", "resource"]).includes(p.key)).length > 0}
                  {#each selectedNode.params.filter((p) => !(isOrionSubscribe(selectedNode.catalogId) ? ["camera", "left_camera", "right_camera", "resource", "peer", "topic", "source_pipeline", "channel"] : selectedNode.catalogId === "eidos:aruco.tag_map" ? ["camera", "left_camera", "right_camera", "resource", "preset"] : ["camera", "left_camera", "right_camera", "resource"]).includes(p.key)) as param (param.key)}
                    {@render paramEditor(selectedNode, param, true)}
                  {/each}
                  {#if selectedNode.params.some((p) => p.readonly)}
                    <div class="faint" style="font-size:11px;padding:4px 0" data-readonly-hint>Edit the graph and Apply to change.</div>
                  {/if}
                {:else if !isSingleCamNode(selectedNode.catalogId) && !isStereoCamNode(selectedNode.catalogId) && !isDynamicLemnosNode(selectedNode.catalogId) && !isOrionSubscribe(selectedNode.catalogId) && selectedNode.catalogId !== "eidos:aruco.tag_map"}
                  <div class="faint" style="font-size:11px;padding:6px 0">
                    This node runs with automatic defaults and no manual parameters.
                  </div>
                {/if}

                <div class="io-summary">
                  {#if (isSelectedMappingPipe || isSelectedStereoPipe || isSelectedDepthPipe) && availableAprilTagPipes.length > 0}
                    <label class="param-sel-row" style="margin-bottom:8px" data-graph-upstream-select>
                      <span class="param-sel-lbl">Upstream / Share Tags From</span>
                      <select
                        class="sel param-sel mono"
                        aria-label="Graph upstream AprilTag pipeline"
                        value={activePipe.upstreamPipeline ?? ""}
                        onchange={(e) => void setPipelineUpstream(activePipe.id, (e.currentTarget as HTMLSelectElement).value)}
                      >
                        <option value="">None (standalone)</option>
                        {#each availableAprilTagPipes as up (up.id)}
                          <option value={up.id}>{up.name}</option>
                        {/each}
                      </select>
                    </label>
                  {/if}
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
                      <button
                        type="button"
                        class="node-tap-btn"
                        class:on={tappedStage?.nodeUid === selectedNode.uid && tappedStage?.portName === p.name}
                        data-insp-tap-port={p.name}
                        title="Preview output port {p.name}"
                        aria-label="Preview output port {p.name}"
                        onclick={() => openStagePreview(selectedNode, p.name)}
                      >
                        <Icon name="eye" />
                      </button>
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

      <!-- 3 Crisp Creation Source Tabs (De-duped Clone groups This Board + Other Devices!) -->
      <div class="src-tabs" role="tablist" aria-label="Pipeline creation source" data-new-pipeline-tabs>
        <button
          type="button"
          role="tab"
          aria-selected={newSource === "template"}
          class="src-tab"
          class:on={newSource === "template"}
          data-new-src="template"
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
          data-new-src="blank"
          onclick={() => (newSource = "blank")}
        >
          <Icon name="plus" />
          <span>Blank Graph</span>
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={newSource === "clone"}
          class="src-tab"
          class:on={newSource === "clone"}
          data-new-src="clone"
          onclick={() => (newSource = "clone")}
        >
          <Icon name="copy" />
          <span>Clone</span>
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
        {:else}
          <!-- Unified Grouped Device -> Pipelines Clone Picker (This Board + Other Connected Devices) -->
          <div class="remote-grid" data-unified-clone-picker>
            <div class="remote-col">
              <div class="sec-lbl" style="margin-bottom:6px">1. Source Device</div>
              <div class="clone-list">
                <button
                  type="button"
                  class="clone-row"
                  class:on={cloneSourceBoardId === "__local__"}
                  data-clone-device="__local__"
                  onclick={() => (cloneSourceBoardId = "__local__")}
                >
                  <span class="live-dot-sm" style="background:var(--ok)"></span>
                  <div style="min-width:0;flex:1;text-align:left">
                    <b class="ell" style="display:block">{boardName} (This Board)</b>
                    <span class="faint mono" style="font-size:10px">{pipelines.length} pipeline{pipelines.length === 1 ? "" : "s"}</span>
                  </div>
                  <span class="chip ok">Local</span>
                </button>
                {#each otherDevices as dev (dev.id)}
                  <button
                    type="button"
                    class="clone-row"
                    class:on={cloneSourceBoardId === dev.id}
                    data-clone-device={dev.id}
                    onclick={() => {
                      cloneSourceBoardId = dev.id;
                      cloneDeviceId = dev.id;
                      cloneDevicePipe = "";
                    }}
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
              <div class="sec-lbl" style="margin-bottom:6px">2. Pipeline to Clone</div>
              {#if cloneSourceBoardId === "__local__"}
                <div class="clone-list">
                  {#each pipelines as pipe (pipe.id)}
                    <button
                      type="button"
                      class="clone-row"
                      class:on={cloneLocalId === pipe.id}
                      data-clone-pipe={pipe.id}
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
              {:else if selectedRemoteDevice}
                <div class="clone-list">
                  {#each selectedRemoteRows as rp (rp.id)}
                    <button
                      type="button"
                      class="clone-row"
                      class:on={cloneDevicePipe === rp.id}
                      data-clone-pipe={rp.id}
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
          disabled={newSource === "clone" && cloneSourceBoardId !== "__local__" && (selectedRemotePipe === null || selectedRemotePipe.def.nodes.length === 0)}
          onclick={createPipeline}
        >
          <Icon name="plus" />Create Pipeline
        </button>
      </div>
    </div>
  </div>
{/if}

<!-- Graph Editor Right-Click Context Menu (Nodes, Wires, Canvas) -->
{#if ctxMenu}
  {@const cm = ctxMenu}
  {@const cmNode = cm.kind === "node" ? canvasNodes.find((n) => n.uid === cm.uid) ?? null : null}
  <div
    class="graph-ctx-menu"
    role="menu"
    aria-label="Graph context menu"
    data-graph-context-menu={cm.kind}
    style="left:{Math.min(typeof window !== 'undefined' ? window.innerWidth - 220 : cm.x, cm.x)}px; top:{Math.min(typeof window !== 'undefined' ? window.innerHeight - 280 : cm.y, cm.y)}px"
  >
    {#if cm.kind === "node" && cmNode}
      <button
        type="button"
        class="gctx-item"
        role="menuitem"
        data-ctx-action="preview-stage"
        onclick={() => {
          openStagePreview(cmNode);
          ctxMenu = null;
        }}
      >
        <Icon name="eye" /><span>Preview Stage</span>
      </button>
      <button
        type="button"
        class="gctx-item"
        role="menuitem"
        data-ctx-action="info"
        onclick={() => {
          nodeInfoTarget = cmNode;
          ctxMenu = null;
        }}
      >
        <Icon name="search" /><span>Node Info</span>
      </button>
      <button
        type="button"
        class="gctx-item"
        role="menuitem"
        data-ctx-action="duplicate"
        onclick={() => {
          duplicateNode(cmNode.uid);
          ctxMenu = null;
        }}
      >
        <Icon name="copy" /><span>Duplicate</span>
      </button>
      {#if groupBreadcrumb.length === 0 && cmNode.catalogId !== NODE_GROUP_CATALOG_ID}
        <button
          type="button"
          class="gctx-item"
          role="menuitem"
          data-ctx-action="group"
          onclick={() => {
            const targets = selectedNodeUids.includes(cmNode.uid) ? selectedNodeUids : [cmNode.uid];
            groupSelectedNodes(targets);
            ctxMenu = null;
          }}
        >
          <Icon name="layers" /><span>Group Selected</span><span class="sp"></span><kbd class="mono faint">Ctrl+G</kbd>
        </button>
      {/if}
      {#if cmNode.catalogId === NODE_GROUP_CATALOG_ID && cmNode.groupDef}
        <button
          type="button"
          class="gctx-item"
          role="menuitem"
          data-ctx-action="open-group"
          onclick={() => {
            openNodeGroup(cmNode);
            ctxMenu = null;
          }}
        >
          <Icon name="layers" /><span>Open Group</span>
        </button>
        <button
          type="button"
          class="gctx-item"
          role="menuitem"
          data-ctx-action="rename-group"
          onclick={() => {
            selectedNodeUid = cmNode.uid;
            showInspector = true;
            ctxMenu = null;
            requestAnimationFrame(() => {
              const el = document.querySelector<HTMLInputElement>("[data-insp-group-name]");
              el?.focus();
              el?.select();
            });
          }}
        >
          <Icon name="edit" /><span>Rename Group</span>
        </button>
        <button
          type="button"
          class="gctx-item"
          role="menuitem"
          data-ctx-action="ungroup"
          onclick={() => {
            ungroupNode(cmNode);
            ctxMenu = null;
          }}
        >
          <Icon name="grid" /><span>Ungroup</span>
        </button>
        <button
          type="button"
          class="gctx-item"
          role="menuitem"
          data-ctx-action="save-group"
          onclick={() => {
            saveNodeGroupToLibrary(cmNode);
            ctxMenu = null;
          }}
        >
          <Icon name="star" /><span>Save to Custom Library</span>
        </button>
      {/if}
      <button
        type="button"
        class="gctx-item"
        role="menuitem"
        data-ctx-action="bypass"
        onclick={() => {
          toggleBypassNode(cmNode.uid);
          ctxMenu = null;
        }}
      >
        <Icon name="eyeOff" /><span>{cmNode.bypassed ? "Un-bypass" : "Bypass"}</span>
      </button>
      <div class="gctx-sep"></div>
      <button
        type="button"
        class="gctx-item danger"
        role="menuitem"
        data-ctx-action="delete"
        onclick={() => {
          deleteNodeByUid(cmNode.uid);
          ctxMenu = null;
        }}
      >
        <Icon name="trash" /><span>Delete</span>
      </button>
    {:else if cm.kind === "wire"}
      <button
        type="button"
        class="gctx-item"
        role="menuitem"
        data-ctx-action="tap-wire"
        onclick={() => {
          const ed = canvasEdges.find((x) => x.id === cm.edgeId);
          const fn = ed ? canvasNodes.find((n) => n.uid === ed.fromNode) : null;
          if (ed && fn) openStagePreview(fn, fn.outputs[ed.fromPort]?.name);
          ctxMenu = null;
        }}
      >
        <Icon name="eye" /><span>Tap Live Signal</span>
      </button>
      <button
        type="button"
        class="gctx-item"
        role="menuitem"
        data-ctx-action="insert-reroute"
        onclick={() => {
          insertRerouteDot(cm.edgeId);
          ctxMenu = null;
        }}
      >
        <Icon name="plus" /><span>Insert Reroute</span>
      </button>
      <button
        type="button"
        class="gctx-item danger"
        role="menuitem"
        data-ctx-action="delete-wire"
        onclick={() => {
          mutateActiveCanvas((nodes, edges) => ({ nodes, edges: edges.filter((x) => x.id !== cm.edgeId) }));
          ctxMenu = null;
        }}
      >
        <Icon name="trash" /><span>Delete Wire</span>
      </button>
    {:else if cm.kind === "canvas"}
      <button
        type="button"
        class="gctx-item"
        role="menuitem"
        data-ctx-action="add-node"
        onclick={() => {
          showLeftPanel = true;
          leftTab = "palette";
          ctxMenu = null;
        }}
      >
        <Icon name="plus" /><span>Add Node…</span>
      </button>
      {#if groupBreadcrumb.length === 0}
        <button
          type="button"
          class="gctx-item"
          role="menuitem"
          data-ctx-action="add-frame"
          onclick={() => {
            addCommentFrame(cm.graphX, cm.graphY);
            ctxMenu = null;
          }}
        >
          <Icon name="layers" /><span>Add Frame</span>
        </button>
      {/if}
      {#if customGroups.length > 0 && groupBreadcrumb.length === 0}
        <div class="gctx-lbl">Insert Custom Group</div>
        {#each customGroups.slice(0, 6) as cg (cg.id)}
          <button
            type="button"
            class="gctx-item"
            role="menuitem"
            data-ctx-insert-group={cg.name}
            onclick={() => {
              insertCustomGroup(cg, cm.graphX, cm.graphY);
              ctxMenu = null;
            }}
          >
            <Icon name="layers" /><span class="ell">{cg.name}</span>
          </button>
        {/each}
      {/if}
      <div class="gctx-sep"></div>
      <button
        type="button"
        class="gctx-item"
        role="menuitem"
        data-ctx-action="auto-arrange"
        onclick={() => {
          autoArrange();
          ctxMenu = null;
        }}
      >
        <Icon name="grid" /><span>Auto-Arrange</span>
      </button>
      <button
        type="button"
        class="gctx-item"
        role="menuitem"
        data-ctx-action="fit-view"
        onclick={() => {
          fitGraphView();
          ctxMenu = null;
        }}
      >
        <Icon name="maximize" /><span>Fit View</span>
      </button>
    {/if}
  </div>
{/if}

<!-- Node Info Modal (from right-click "Node Info") -->
{#if nodeInfoTarget}
  {@const infoNode = nodeInfoTarget}
  {@const infoCat = allCatalog.find((c) => c.id === infoNode.catalogId) ?? EIDOS_CATALOG.find((c) => c.id === infoNode.catalogId)}
  <div
    class="modal-backdrop"
    role="presentation"
    onclick={(e) => {
      if (e.target === e.currentTarget) nodeInfoTarget = null;
    }}
  >
    <div class="modal-card" style="max-width:440px" role="dialog" aria-modal="true" aria-label="Node Info" data-node-info-modal>
      <div class="modal-hdr">
        <div>
          <h3>{infoNode.name}</h3>
          <p class="faint mono" style="margin:2px 0 0;font-size:11px">{infoNode.catalogId} · {infoNode.source}</p>
        </div>
        <button type="button" class="btn sm quiet" onclick={() => (nodeInfoTarget = null)}><Icon name="x" /></button>
      </div>
      <div class="modal-body" style="padding:12px 16px;display:flex;flex-direction:column;gap:8px">
        <div class="muted" style="font-size:12px">{infoCat?.desc ?? infoNode.groupDef?.desc ?? "Graph processing node."}</div>
        <div class="mono" style="font-size:11px">
          <b>Inputs:</b> {infoNode.inputs.map((p) => `${p.name} (${p.type})`).join(", ") || "None"}
        </div>
        <div class="mono" style="font-size:11px">
          <b>Outputs:</b> {infoNode.outputs.map((p) => `${p.name} (${p.type})`).join(", ") || "None"}
        </div>
      </div>
      <div class="modal-ftr">
        <span class="sp"></span>
        <button type="button" class="btn sm pri" onclick={() => (nodeInfoTarget = null)}>Close</button>
      </div>
    </div>
  </div>
{/if}

<style>
  .pipe-shell {
    position: relative;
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
  .page-notice {
    position: absolute;
    bottom: 12px;
    right: 12px;
    max-width: min(460px, calc(100% - 24px));
    z-index: 40;
    pointer-events: auto;
    border-radius: var(--r);
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.24);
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
  .depth-live-canvas {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: contain;
    pointer-events: none;
    z-index: 3;
    image-rendering: auto;
  }
  .depth-live-canvas.opaque {
    background: #0b0e14;
  }
  .depth-mode-bar {
    position: absolute;
    top: 8px;
    left: 8px;
    z-index: 6;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 3px 5px;
    border-radius: 6px;
    background: rgba(11, 15, 22, 0.84);
    border: 1px solid rgba(255, 255, 255, 0.14);
    backdrop-filter: blur(6px);
  }
  .depth-scale-pill {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: 10px;
    color: #e2e8f0;
    padding: 0 4px;
  }
  .depth-turbo-bar {
    width: 54px;
    height: 7px;
    border-radius: 999px;
    background: linear-gradient(90deg, #30123b, #4145ab, #2ab07f, #f4e61e, #f98e09, #7a0403);
  }
  .stage-stopped-callout {
    position: absolute;
    bottom: 12px;
    left: 50%;
    transform: translateX(-50%);
    z-index: 7;
    display: inline-flex;
    align-items: center;
    gap: 8px;
    padding: 5px 8px 5px 12px;
    border-radius: 999px;
    background: var(--glass);
    border: 1px solid var(--glass-border-strong);
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.28);
    font-size: 11.5px;
    font-weight: 600;
    color: var(--fg);
  }
  .trigger-actions-bar {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
    margin-bottom: 6px;
  }
  .graph-trig-btn {
    width: 100%;
    margin-top: 4px;
    justify-content: center;
    height: 22px;
    font-size: 10.5px;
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
    background: rgba(11, 15, 22, 0.92);
    color: #f8fafc;
    font-size: 11.5px;
    font-weight: 600;
    cursor: pointer;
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
    border-radius: var(--r);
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
    border-radius: var(--r);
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
  .graph-pan {
    position: absolute;
    inset: 0;
    will-change: transform;
  }
  .graph-world {
    position: absolute;
    inset: 0;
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
    fill: #111620;
    stroke: rgba(148, 163, 184, 0.32);
  }
  .wire-inserted text {
    font: 10px var(--font-code);
    fill: #cbd5e1;
  }
  /* Static highlight overlay on live board wires (zero CSS animation / zero CPU burn) */
  .wire-flow {
    pointer-events: none;
    stroke-dasharray: 5 15;
    opacity: 0.36;
  }

  /* Graph Nodes: zero transform/box-shadow/opacity transitions so WebKitGTK never promotes to a blurry 1x layer */
  .g-node {
    position: absolute;
    box-sizing: border-box;
    border-radius: var(--r);
    border: 1.5px solid #2b3340;
    background: linear-gradient(180deg, #171e2a 0%, #111620 100%);
    box-shadow: 0 8px 22px rgba(0, 0, 0, 0.45);
    cursor: grab;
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
    min-width: 0;
  }
  .g-node-head b {
    min-width: 0;
    flex: 1;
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
    background: #0c1118;
    color: #e2e8f0;
    border-color: rgba(148, 163, 184, 0.28);
  }
  .node-bind-sel option {
    background: #0c1118;
    color: #e2e8f0;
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
    background: rgba(12, 16, 23, 0.96);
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
    border-radius: var(--r);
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
    background: rgba(11, 14, 19, 0.95);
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
  .cam-pipe-group {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin-bottom: 6px;
  }
  .cam-group-hdr {
    display: flex;
    align-items: center;
    gap: 5px;
    width: 100%;
    padding: 5px 7px;
    border-radius: var(--r);
    border: 1px solid var(--hairline);
    background: var(--glass);
    color: var(--fg);
    font-size: 11px;
    font-weight: 600;
    cursor: pointer;
    text-align: left;
  }
  .cam-group-hdr:hover {
    background: var(--glass-hover);
  }
  .cam-group-chev {
    display: inline-block;
    font-size: 10px;
    transition: transform 110ms ease;
    transform: rotate(-90deg);
  }
  .cam-group-chev.open {
    transform: rotate(0deg);
  }
  .cam-group-cnt {
    font-size: 10px;
    padding: 1px 5px;
    border-radius: 99px;
    background: var(--inset);
    color: var(--fg-muted);
  }
  .cam-group-body {
    display: flex;
    flex-direction: column;
    gap: 5px;
    padding-left: 6px;
    border-left: 1px solid var(--hairline);
    margin-left: 5px;
  }
  .linked-flow-pill {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    margin-top: 3px;
    padding: 1px 6px;
    border-radius: 99px;
    font-size: 9.5px;
    background: var(--accent-tint);
    color: var(--accent-text);
    max-width: 100%;
    overflow: hidden;
  }
  .lf-arrow {
    opacity: 0.7;
  }
  .pipe-del-confirm {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 6px 8px;
    border-top: 1px solid var(--err);
    background: var(--err-bg);
    color: var(--err-fg);
    font-size: 11px;
  }
  .custom-grp-row {
    display: flex;
    align-items: stretch;
    gap: 4px;
  }
  .expose-pin-btn {
    width: 22px;
    height: 22px;
    flex: none;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border-radius: 4px;
    border: 1px solid var(--hairline);
    background: var(--inset);
    color: var(--fg-muted);
    cursor: pointer;
    padding: 0;
  }
  .expose-pin-btn:hover {
    border-color: var(--accent);
    color: var(--fg);
  }
  .expose-pin-btn.active {
    background: var(--accent-tint);
    border-color: var(--accent);
    color: var(--accent-text);
  }
  .param-slider-wrap {
    display: flex;
    align-items: center;
    gap: 5px;
  }
  .slam-live-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 4px 8px;
    font-size: 11px;
  }
  .slam-live-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    padding: 2px 5px;
    border-radius: 4px;
    background: var(--inset);
  }
  .stereo-pair-box,
  .upstream-link-box,
  .simple-node-card {
    display: flex;
    flex-direction: column;
    gap: 5px;
    padding: 7px 8px;
    border-radius: var(--r);
    border: 1px solid var(--hairline);
    background: var(--inset);
    margin-bottom: 6px;
  }
  .snc-head {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 11.5px;
  }
  .group-crumb-bar {
    position: relative;
    z-index: 35;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 5px 10px;
    border-bottom: 1px solid var(--hairline);
    background: var(--glass);
    font-size: 11.5px;
    flex: none;
  }
  .grp-sec {
    flex: none;
    margin-bottom: 4px;
    border: 1px solid rgba(168, 85, 247, 0.28);
    border-radius: var(--r);
    background: rgba(168, 85, 247, 0.06);
    overflow: hidden;
  }
  .grp-title {
    flex: 1;
    min-width: 0;
    font-size: 11px;
    font-weight: 600;
    color: var(--fg);
  }
  .grp-hdr-btn {
    width: 100%;
    border: 0;
    background: transparent;
    color: var(--fg);
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 6px 8px;
    font-size: 11px;
    font-weight: 600;
    cursor: pointer;
    text-align: left;
  }
  .grp-hdr-btn:hover {
    background: var(--glass-hover);
  }
  .grp-hdr-btn[aria-expanded="true"] {
    border-bottom: 1px solid rgba(168, 85, 247, 0.18);
  }
  .grp-cnt {
    margin-left: auto;
    font-size: 10px;
    color: var(--fg-muted);
  }
  .grp-nodes {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 6px;
  }
  .grp-sub-hdr {
    font-size: 10px;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    margin-top: 4px;
    padding: 0 2px;
  }
  .grp-card {
    display: flex;
    flex-direction: column;
    gap: 2px;
    text-align: left;
    padding: 6px 8px;
    border-radius: calc(var(--r) - 2px);
    border: 1px solid var(--hairline);
    background: var(--bg);
    color: var(--fg);
    cursor: pointer;
    font-size: 11.5px;
  }
  .grp-card:hover {
    border-color: #a855f7;
    background: var(--glass);
  }
  .g-node.is-group-in {
    border-color: rgba(20, 184, 166, 0.55);
  }
  .g-node.is-group-out {
    border-color: rgba(168, 85, 247, 0.55);
  }
  .group-add-port-btn {
    width: 100%;
    justify-content: center;
    font-size: 10.5px;
    height: 22px;
  }
  .pipe-wrap.is-downstream {
    margin-left: 12px;
    border-left: 2px solid rgba(168, 85, 247, 0.55);
    padding-left: 4px;
  }
  .group-insp-acts {
    display: flex;
    flex-direction: column;
    gap: 5px;
    margin-bottom: 8px;
  }
  .g-node.is-group {
    border-style: dashed;
    border-color: rgba(168, 85, 247, 0.72);
  }
  .g-node.bypassed {
    opacity: 0.56;
  }
  .g-port-row.param-sock {
    color: var(--accent-text);
  }
  .graph-ctx-menu {
    position: fixed;
    z-index: 9600;
    min-width: 196px;
    padding: 4px;
    border-radius: var(--r);
    border: 1px solid var(--glass-border-strong);
    background: var(--bg);
    color: var(--fg);
    box-shadow: 0 14px 36px rgba(0, 0, 0, 0.5);
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .gctx-item {
    display: flex;
    align-items: center;
    gap: 7px;
    width: 100%;
    padding: 6px 9px;
    border: 0;
    border-radius: var(--r);
    background: transparent;
    color: var(--fg);
    font-size: 11.5px;
    text-align: left;
    cursor: pointer;
  }
  .gctx-item:hover {
    background: var(--glass-hover);
  }
  .gctx-item.danger {
    color: var(--err-fg);
  }
  .gctx-item.danger:hover {
    background: var(--err-bg);
  }
  .gctx-sep {
    height: 1px;
    background: var(--hairline);
    margin: 3px 4px;
  }
  .gctx-lbl {
    padding: 3px 9px 1px;
    font-size: 10px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--fg-muted);
  }

  /* ── Graph Architecture Overhaul: Frames, Reroutes, Orion & Logic, Tap & Search ── */
  .g-frame {
    position: absolute;
    z-index: 1;
    border: 1.5px dashed;
    border-radius: calc(var(--r) + 2px);
    display: flex;
    flex-direction: column;
    pointer-events: none;
  }
  .g-frame-head {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 4px 8px;
    border-bottom: 1px solid;
    border-radius: var(--r) var(--r) 0 0;
    font-size: 11px;
    cursor: grab;
    pointer-events: auto;
    user-select: none;
  }
  .g-frame-head:active {
    cursor: grabbing;
  }
  .g-frame-title {
    font-weight: 600;
  }
  .g-frame-inp {
    height: 20px;
    min-width: 90px;
    max-width: 180px;
    padding: 0 5px;
    border-radius: 3px;
    border: 1px solid var(--accent);
    background: var(--bg);
    color: var(--fg);
    font-size: 11px;
  }
  .g-frame-swatches {
    display: inline-flex;
    align-items: center;
    gap: 3px;
  }
  .g-frame-sw {
    width: 10px;
    height: 10px;
    border-radius: 99px;
    border: 1.5px solid transparent;
    padding: 0;
    cursor: pointer;
  }
  .g-frame-sw.on {
    border-color: #ffffff;
    transform: scale(1.15);
  }
  .g-frame-del {
    width: 18px;
    height: 18px;
    border: 0;
    border-radius: 3px;
    background: transparent;
    color: var(--fg-muted);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    padding: 0;
  }
  .g-frame-del:hover {
    background: var(--err-bg);
    color: var(--err-fg);
  }
  .g-frame-resize {
    position: absolute;
    right: 0;
    bottom: 0;
    width: 14px;
    height: 14px;
    cursor: nwse-resize;
    pointer-events: auto;
    background: linear-gradient(135deg, transparent 50%, rgba(148, 163, 184, 0.55) 50%);
    border-radius: 0 0 var(--r) 0;
  }
  .reroute-dot {
    pointer-events: all;
    cursor: grab;
  }
  .reroute-dot:active {
    cursor: grabbing;
  }
  .g-node.is-tapped {
    box-shadow: 0 0 0 2px #38bdf8, 0 10px 24px rgba(0, 0, 0, 0.45);
  }
  .g-node.is-orion-sub {
    border-color: rgba(6, 182, 212, 0.72);
    background: linear-gradient(180deg, rgba(6, 182, 212, 0.14), #111620 52px);
  }
  .g-node.is-orion-pub {
    border-color: rgba(99, 102, 241, 0.72);
    background: linear-gradient(180deg, rgba(99, 102, 241, 0.16), #111620 52px);
  }
  .g-node.is-logic {
    border-color: rgba(245, 158, 11, 0.65);
  }
  .node-tap-btn {
    width: 18px;
    height: 18px;
    border: 0;
    border-radius: 3px;
    background: transparent;
    color: #94a3b8;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    padding: 0;
    cursor: pointer;
    flex: none;
    opacity: 0.85;
  }
  .node-tap-btn:hover,
  .node-tap-btn.on {
    opacity: 1;
    background: rgba(56, 189, 248, 0.18);
    color: #38bdf8;
  }
  .src-pill.src-orion {
    background: rgba(6, 182, 212, 0.16);
    color: #22d3ee;
    border-color: rgba(6, 182, 212, 0.45);
  }
  .src-pill.src-orion-out {
    background: rgba(99, 102, 241, 0.18);
    color: #a5b4fc;
    border-color: rgba(99, 102, 241, 0.48);
  }
  .src-pill.src-logic {
    background: rgba(245, 158, 11, 0.16);
    color: #fbbf24;
    border-color: rgba(245, 158, 11, 0.45);
  }
  .orion-sec {
    border-color: rgba(6, 182, 212, 0.28);
    background: rgba(6, 182, 212, 0.05);
  }
  .orion-bind {
    flex-direction: column;
    align-items: stretch;
    gap: 4px;
  }
  .orion-bind .inp,
  .orion-bind .node-bind-sel {
    background: #0c1118;
    color: #e2e8f0;
    border-color: rgba(148, 163, 184, 0.28);
  }
  .orion-bind .node-bind-sel option {
    background: #0c1118;
    color: #e2e8f0;
  }
  .orion-badge {
    font-size: 10px;
    color: #22d3ee;
    background: rgba(6, 182, 212, 0.12);
    border: 1px solid rgba(6, 182, 212, 0.32);
    border-radius: 3px;
    padding: 2px 6px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .orion-badge.out {
    color: #a5b4fc;
    background: rgba(99, 102, 241, 0.12);
    border-color: rgba(99, 102, 241, 0.34);
  }
  .multicam-bind {
    gap: 4px;
  }
  .bp-name {
    appearance: none;
    background: transparent;
    border: 0;
    padding: 0;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: text;
    border-bottom: 1px dashed rgba(148, 163, 184, 0.35);
    max-width: 112px;
  }
  .bp-name:hover {
    color: #ffffff;
    border-bottom-color: #38bdf8;
  }
  .bp-rename-inp {
    width: 96px;
    height: 18px;
    font-size: 10px;
    padding: 0 4px;
    border-radius: 3px;
    border: 1px solid #38bdf8;
    background: #0c1118;
    color: #ffffff;
  }
  .bp-rm-btn {
    width: 15px;
    height: 15px;
    border: 0;
    border-radius: 3px;
    background: transparent;
    color: #94a3b8;
    font-size: 12px;
    line-height: 1;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    padding: 0;
    flex: none;
  }
  .bp-rm-btn:hover {
    background: rgba(229, 72, 77, 0.22);
    color: #fda4af;
  }
  .bp-insp-list {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .bp-insp-row {
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .bp-insp-name {
    flex: 1;
    min-width: 0;
    height: 22px;
    font-size: 10.5px;
    padding: 0 5px;
  }
  .bp-insp-type {
    width: 82px;
    flex: none;
    height: 22px;
    font-size: 10px;
    padding: 0 3px;
  }
  .bp-insp-rm {
    width: 22px;
    height: 22px;
    padding: 0;
    flex: none;
    justify-content: center;
  }
  .graph-search-box {
    position: absolute;
    top: 12px;
    left: 50%;
    transform: translateX(-50%);
    z-index: 48;
    width: 320px;
    max-width: calc(100% - 24px);
    border-radius: var(--r);
    border: 1px solid var(--glass-border-strong);
    background: var(--bg);
    box-shadow: 0 14px 36px rgba(0, 0, 0, 0.5);
    overflow: hidden;
  }
  .gs-top {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 6px 8px;
    border-bottom: 1px solid var(--hairline);
    background: var(--rail);
  }
  .gs-inp {
    flex: 1;
    min-width: 0;
    border: 0;
    background: transparent;
    color: var(--fg);
    font-size: 11.5px;
    outline: none;
  }
  .gs-list {
    max-height: 220px;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    padding: 4px;
    gap: 2px;
  }
  .gs-item {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 5px 8px;
    border: 0;
    border-radius: 4px;
    background: transparent;
    color: var(--fg);
    font-size: 11px;
    text-align: left;
    cursor: pointer;
  }
  .gs-item:hover {
    background: var(--glass-hover);
  }
  .orion-lbl-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
  }
  .orion-lbl {
    font-size: 9px;
    font-weight: 700;
    letter-spacing: 0.05em;
    color: #94a3b8;
  }
  .orion-clash-badge {
    font-size: 9.5px;
    font-weight: 700;
    color: #fbbf24;
    background: rgba(245, 158, 11, 0.16);
    border: 1px solid rgba(245, 158, 11, 0.48);
    border-radius: 3px;
    padding: 0 5px;
    line-height: 15px;
    white-space: nowrap;
  }
  .orion-bind .orion-clash-inp {
    border-color: #f59e0b;
    box-shadow: 0 0 0 1px rgba(245, 158, 11, 0.35);
  }
  .tb-clash-pill {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: 22px;
    padding: 0 7px;
    border-radius: 999px;
    border: 1px solid rgba(245, 158, 11, 0.5);
    background: rgba(245, 158, 11, 0.14);
    color: #fbbf24;
    font-size: 10.5px;
    font-weight: 600;
    white-space: nowrap;
    flex-shrink: 0;
  }
  .insp-clash-banner {
    padding: 7px 9px;
    border-radius: var(--r);
    border: 1px solid rgba(245, 158, 11, 0.45);
    background: rgba(245, 158, 11, 0.12);
    color: #fbbf24;
    font-size: 10.5px;
    line-height: 1.4;
  }
  .wire-tap-btn {
    width: 24px;
    height: 24px;
    border-radius: 999px;
    border: 1px solid rgba(56, 189, 248, 0.65);
    background: rgba(11, 15, 22, 0.94);
    color: #38bdf8;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    padding: 0;
    box-shadow: 0 2px 10px rgba(0, 0, 0, 0.55);
  }
  .wire-tap-btn:hover {
    background: #0ea5e9;
    color: #0b0f16;
  }
  .graph-marquee {
    position: absolute;
    pointer-events: none;
    z-index: 30;
    border: 1.5px dashed #38bdf8;
    background: rgba(56, 189, 248, 0.14);
    border-radius: 4px;
  }
  .g-node.multi-sel {
    border-color: #38bdf8;
    box-shadow: 0 0 0 2px rgba(56, 189, 248, 0.45), 0 8px 20px rgba(0, 0, 0, 0.45);
  }
  .insp-tagmap-card {
    flex: none;
    padding: 8px 10px;
    border-radius: var(--r);
    border: 1px solid rgba(16, 185, 129, 0.35);
    background: rgba(16, 185, 129, 0.08);
    display: flex;
    flex-direction: column;
    gap: 5px;
  }
</style>
