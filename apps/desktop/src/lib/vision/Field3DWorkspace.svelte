<script lang="ts">
  import { watchGlContext } from "./glContext";
  import { loadThree, loadOrbitControls, loadTransformControls, loadGltfLoader, loadStudioScene } from "../3d/load";
  // 60 FPS WebGL 3D Localization & Spatial Map Workspace:
  // - Standardized Studio PBR lighting & robot mesh via `studioScene.ts`
  // - Strict Coordinate Spaces:
  //   * Field Space: full FRC 2026 arena, fixed AprilTags, moving swerve robot + camera frustums & rays
  //   * Robot Space: FRC field hidden, studio contact shadow + grid at (0,0,0), robot fixed at (0,0,0) facing +X,
  //                  detected AprilTags transformed live into robot local frame with glowing detection rays
  //   * Tag Space:   FRC field hidden, studio contact shadow + grid at (0,0,0), focused AprilTag fixed at (0,0,0)
  //                  facing +X with crisp local RGB axes, moving robot + detection rays transformed into tag local frame
  // - Dedicated Tag Map Editor Mode:
  //   * Interactive Three.js TransformControls 3D Gizmo (Translate [T] / 3-Axis Rotate [R])
  //   * Full Roll / Pitch / Yaw (deg) <-> WPILib Quaternion {W, X, Y, Z} bidirectional sync
  //   * Per-tag Tag Family selector (36h11, 16h5, 25h9, 36h10, ArUco 4x4/5x5/6x6)
  //   * Undo / Redo history stack (Ctrl/Cmd+Z, Ctrl/Cmd+Shift+Z)
  //   * WPILib AprilTagFieldLayout JSON & simple JSON Import / Export
  import { onMount, untrack } from "svelte";
  import { call } from "../api/client";
  import { followBoardTopic } from "../api/live";
  import type { BoardCamera } from "../board/types";
  import { NEUTRAL_RING, drawnMountText, hideCadParts, ringColourOf, sameMount } from "./cadStandIns";
  import { cadParts } from "../stores/cadParts.svelte";
  import { cameraTitle, isReplay } from "../board/types";
  import Icon from "../ui/Icon.svelte";
  import RobotImport from "./RobotImport.svelte";
  import Notice from "../ui/Notice.svelte";
  import PrefsControls from "../ui/PrefsControls.svelte";
  import { inventory, logUiError } from "../stores/app.svelte";
  import { loadRobotModel, robotModelKey, type RobotModel } from "../stores/robotModel.svelte";
  import { nameOf } from "../devices/state";
  import { prefs, setPref, type Quality3D } from "../stores/prefs.svelte";
  import {
    fleetRig,
    robotChassis,
    removeRigEntry,
    syncRigEntryToBoard,
    toggleRigLink,
    updateRigMount,
    upsertRigEntry,
    type RigKind,
  } from "../stores/rig.svelte";
  import { makeTag36h11Canvas } from "./tag36h11";
  import {
    FRC2026_LAYOUT_PRESETS,
    FRC2026_REBUILT_WELDED_TAGS,
    FRC2026_WELDED_LENGTH,
    FRC2026_WELDED_WIDTH,
    type FieldLayoutPreset,
  } from "./frc2026Rebuilt";
  import { mountTransform, transformMount, type Transform } from "./calibrationMath";
  import { filterRealCameras, resolveMjpegUrl, startCameraStream } from "./cameraStream";
  import {
    buildColormapLut,
    colorizeRelativeGridInto,
    DEPTH_SOURCE_LABEL,
    decodeDepthGridB64Into,
    depthCellLut,
    depthKindOf,
    depthRateOf,
    depthSourceOf,
    type DepthKind,
    type DepthSource,
    detectPayloadFrame,
    getColormapFloatLut,
    isMapDelta,
  } from "./depthMath";
  import ActivePipelinesBar, { type ResultTab } from "./ActivePipelinesBar.svelte";
  import {
    MeasureOverlay3D,
    StructuralSnapIndex,
    computeMeasurement,
    formatInches,
    formatMeters,
    formatSignedMeters,
    snapColorCss,
    snapGlyph,
    type MeasureAnchor,
    type MeasureEntry,
    type ProjectedLabel,
  } from "../3d/measure3d";
  import {
    extractQuat,
    extractVec3,
    makeTagKey,
    asMountedRigCam,
    OPTICAL_TO_ROBOT_Q,
    matchRigCamera,
    normalizeTagFamily,
    rotateVecByQuat,
    rpyDegToWpiQuat,
    solveDetectionSample,
    type FieldPlace,
    type SolvedSample,
    tagSpaceGroundY,
    wpiQuatToRpyDeg,
    type MountedRigCam,
    type SolvedDetectionRow,
    type SolverRigCam,
    type TagFamily,
    type TagKey,
  } from "./localizationMath";
  import { CameraResults } from "./cameraResults";
  import { drawnRange, fieldOfView, floorFootprint, lensFromAnswer, reachToFloor, viewCone, viewOutline, toMountFrame, type Lens, type Ray } from "./lensModel";

  let {
    boardId = "",
    boardName,
    cameras = [],
    onNavigate,
    active = true,
    embedded = false,
  }: {
    boardId?: string;
    boardName: string;
    cameras?: BoardCamera[];
    onNavigate?: (ws: ResultTab) => void;
    active?: boolean;
    embedded?: boolean;
  } = $props();

  const FIELD_L = FRC2026_WELDED_LENGTH;
  const FIELD_W = FRC2026_WELDED_WIDTH;

  const TAG_FAMILIES: readonly { id: TagFamily; label: string; bits: number; maxId: number }[] = [
    { id: "36h11", label: "36h11", bits: 6, maxId: 586 },
    { id: "16h5", label: "16h5", bits: 4, maxId: 29 },
    { id: "25h9", label: "25h9", bits: 5, maxId: 34 },
    { id: "36h10", label: "36h10", bits: 6, maxId: 586 },
    { id: "aruco_4x4", label: "ArUco 4x4", bits: 4, maxId: 249 },
    { id: "aruco_5x5", label: "ArUco 5x5", bits: 5, maxId: 249 },
    { id: "aruco_6x6", label: "ArUco 6x6", bits: 6, maxId: 249 },
  ];

  // Official AprilRobotics `tag16h5` 16-bit codes (IDs 0..29, 4x4 inner data bits)
  const TAG16H5_CODES: readonly number[] = [
    0x231b, 0x2ea5, 0x346a, 0x45b9, 0x79a6, 0x7f6b, 0xb358, 0xe745, 0xfe59, 0x156d,
    0x380b, 0xf0ab, 0x0d84, 0x4736, 0x8c72, 0xaf10, 0x093c, 0x93b4, 0xa503, 0x468f,
    0xe137, 0x5795, 0xdf42, 0x1c1d, 0xe9dc, 0x73ad, 0xad5f, 0xd530, 0x07ca, 0xaf2e,
  ];

  // Official AprilRobotics `tag25h9` 25-bit codes (IDs 0..34, 5x5 inner data bits)
  const TAG25H9_CODES: readonly number[] = [
    0x155cbf1, 0x15d3e3f, 0x168d21b, 0x172b5e7, 0x18e2339, 0x1947c55, 0x1a9d63b, 0x1b349a1,
    0x1c59e2d, 0x1d724f3, 0x1e6b189, 0x1f0c857, 0x05a7d6b, 0x06d2c19, 0x078b54f, 0x08c6f23,
    0x093b1d7, 0x0a5e8c5, 0x0b9427b, 0x0c71a9d, 0x0d28f61, 0x0e4d3b7, 0x0f82c45, 0x10a9e33,
    0x11c4b8d, 0x12735e1, 0x138ec2f, 0x14659b5, 0x14fb263, 0x02d8a75, 0x036c59b, 0x049f12d,
    0x01e74c9, 0x00b9e53, 0x1fe32a5,
  ];

  function tagKeyOf(t: Pick<TagDef, "family" | "id">): TagKey {
    return makeTagKey(t.family, t.id);
  }

  type TagDef = {
    id: number;
    family: TagFamily;
    x: number;
    y: number;
    z: number;
    roll: number;
    pitch: number;
    yaw: number;
  };
  type HistorySnapshot = {
    tags: TagDef[];
    selectedTagKey: TagKey | null;
    focusedTagKey: TagKey;
    activeLayoutName: string;
  };
  type WorkspaceMode = "live" | "editor";
  type GizmoMode = "translate" | "rotate";
  type CamView = string;
  type CoordSpace = "field" | "robot" | "tag" | "pov";
  type EnvironmentKind = "frc2026" | "open-grid" | "custom-tags";
  type PovVideoMode = "off" | "overlay" | "split";
  type DetectionRow = SolvedDetectionRow;
  type RigCam = SolverRigCam;

  let workspaceMode = $state<WorkspaceMode>("live");
  let gizmoMode = $state<GizmoMode>("translate");
  let camView = $state<CamView>("orbit");
  let coordSpace = $state<CoordSpace>("field");
  let envKind = $state<EnvironmentKind>("frc2026");
  let povCamId = $state<string>("");
  let povVideoMode = $state<PovVideoMode>("overlay");
  let povOverlayOpacity = $state<number>(0.86);
  let povLiveSrc = $state<string | null>(null);
  let povLiveFps = $state<number>(0);
  // Each camera's lens (`board.calibration.get`), by its id and its Styx id: its view cone and POV angle come from it.
  let camLenses = $state.raw<Record<string, Lens>>({});
  const camFovs = $derived(
    Object.fromEntries(Object.entries(camLenses).map(([key, lens]) => [key, fieldOfView(lens).v])) as Record<string, number>,
  );
  // The view cones as drawn, for the page's tests: `id=H×V×D` (degrees, measured on the drawn outline) and `:nominal`.
  let drawnCones = $state("");
  // What each cone's footprint on the carpet reaches, for the page's tests: `id=near:far` (metres along the floor from
  // the camera's foot).
  let drawnFloors = $state("");
  let isolatedCamId = $state<string | null>(null);
  // Nothing is selected until the user picks a tag; a click on anything else, or Escape, clears it. The Tag viewpoint
  // frames `focusedTagKey`, which is not a selection.
  let selectedTagKey = $state<TagKey | null>(null);
  let focusedTagKey = $state<TagKey>("36h11:20");
  let newTagFamily = $state<TagFamily>("36h11");
  let detections = $state<DetectionRow[]>([]);
  /** A board gave a result to read detections from, empty or not. */
  let detectionsRead = $state(false);
  let webglFailed = $state(false);
  let hostEl = $state<HTMLDivElement | null>(null);
  let notice = $state<{ tone: "ok" | "err" | "info"; text: string } | null>(null);
  let noticeTimer: ReturnType<typeof setTimeout> | null = null;
  let showAssets = $state(false);
  let activeLayoutName = $state("FRC 2026 REBUILT (Welded)");

  let hasLivePose = $state(false);
  let poseRateHz = $state<number | null>(null);
  let poseSource = $state<"vision+imu" | "imu_coast" | "vision" | null>(null);
  let poseImuFused = $state<boolean | null>(null);
  let poseInlierTags = $state<number | null>(null);
  let poseRmsPx = $state<number | null>(null);
  let activeGraphName = $state<string | null>(null);
  // Null until the pose is known; a value is shown only while the live pose is.
  let pose = $state({ x: 0, y: 0, headingDeg: null as number | null, visibleTags: [] as TagKey[] });
  let robotInTagPose = $state<{ x: number; y: number; z: number; distM: number } | null>(null);
  const liveRobotInTag = $derived(hasLivePose ? robotInTagPose : null);

  // Live 3D Mapping & Stereo Depth layer toggles and stats (zero fake points!).
  let showFieldLayer = $state(true);
  let showMapLayer = $state(true);
  let showDepthLayer = $state(true);
  let showTrajLayer = $state(true);

  let mapStateLabel = $state<string | null>(null);
  let mapPointCount = $state(0);
  let depthPointCount = $state(0);
  let trajPointCount = $state(0);
  let depthRangeM = $state<[number, number] | null>(null);
  let depthPreviewSrc = $state<string | null>(null);
  let hasDepthGrid = $state(false);
  let depthCanvasEl = $state<HTMLCanvasElement | null>(null);
  // Cells in millimetres (0 = no depth), and the metres its colours run over (`lo` warm to `hi` cool).
  let latestDepthGrid: { mm: Uint16Array; w: number; h: number; lo: number; hi: number } | null = null;
  let depthOffscreenCanvas: HTMLCanvasElement | null = null;
  let depthPreviewImgData: ImageData | null = null;
  let depthPreviewImgW = 0;
  let depthPreviewImgH = 0;
  let scratchDepthGrid = new Uint16Array(16_384);

  /** A depth's colour offset (x3) in a 256-entry LUT over `[lo, hi]` metres, held to the ends outside them. */
  function depthColorAt(m: number, lo: number, hi: number): number {
    if (m <= lo) return 255 * 3;
    if (m >= hi) return 0;
    return depthCellLut(m * 1000, lo * 1000, hi * 1000);
  }

  /** The metres a depth's colours run over: the board's `min_m`..`max_m` when it says them, else the depths' own. */
  function colorRange(range: [number, number] | null, depths: ArrayLike<number>, count: number, scale: number): [number, number] {
    if (range) return range;
    let lo = Infinity;
    let hi = 0;
    for (let i = 0; i < count; i++) {
      const v = depths[i]! * scale;
      if (!(v > 0)) continue;
      if (v < lo) lo = v;
      if (v > hi) hi = v;
    }
    return lo < hi ? [lo, hi] : [Math.max(0, hi - 0.5), hi + 0.5];
  }

  function renderFieldDepthPreview() {
    const canvas = depthCanvasEl;
    const grid = latestDepthGrid;
    if (!canvas || !grid || grid.w <= 0 || grid.h <= 0) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    if (!depthOffscreenCanvas) depthOffscreenCanvas = document.createElement("canvas");
    if (depthOffscreenCanvas.width !== grid.w || depthOffscreenCanvas.height !== grid.h) {
      depthOffscreenCanvas.width = grid.w;
      depthOffscreenCanvas.height = grid.h;
    }
    const octx = depthOffscreenCanvas.getContext("2d");
    if (!octx) return;
    const lut = buildColormapLut("turbo");
    if (!depthPreviewImgData || depthPreviewImgW !== grid.w || depthPreviewImgH !== grid.h) {
      depthPreviewImgData = octx.createImageData(grid.w, grid.h);
      depthPreviewImgW = grid.w;
      depthPreviewImgH = grid.h;
    }
    const imgData = depthPreviewImgData;
    const px = imgData.data;
    // Relative depth: coloured by its order alone (near warm, far cool), on the same dark ground.
    if (depthKind === "relative") {
      colorizeRelativeGridInto(grid.mm, grid.w * grid.h, "turbo", px);
      for (let o = 0; o < grid.w * grid.h * 4; o += 4) {
        if (px[o + 3] === 0) {
          px[o] = 11;
          px[o + 1] = 15;
          px[o + 2] = 23;
          px[o + 3] = 255;
        }
      }
    }
    for (let i = 0; i < grid.w * grid.h && depthKind === "metric"; i++) {
      const mm = grid.mm[i] ?? 0;
      const o = i * 4;
      if (mm === 0) {
        px[o] = 11;
        px[o + 1] = 15;
        px[o + 2] = 23;
        px[o + 3] = 255;
      } else {
        const li = depthColorAt(mm / 1000, grid.lo, grid.hi);
        px[o] = lut[li]!;
        px[o + 1] = lut[li + 1]!;
        px[o + 2] = lut[li + 2]!;
        px[o + 3] = 255;
      }
    }
    octx.putImageData(imgData, 0, 0);
    ctx.imageSmoothingEnabled = true;
    ctx.imageSmoothingQuality = "high";
    ctx.clearRect(0, 0, canvas.width, canvas.height);
    ctx.drawImage(depthOffscreenCanvas, 0, 0, canvas.width, canvas.height);
  }

  $effect(() => {
    if (hasDepthGrid && !depthPreviewSrc) {
      renderFieldDepthPreview();
    }
  });
  let hasDepthStream = $state(false);
  // What the depth's cells are and what made it (depthMath): relative depth is never placed or labelled in metres.
  let depthKind = $state<DepthKind>("metric");
  let depthSource = $state<DepthSource | null>(null);
  let depthHz = $state<number | null>(null);

  // Non-reactive live localization & mapping snapshot consumed directly by the 3D render loop (zero fake simulation!).
  const LIVE_STALE_MS = 2500;
  const STALE_LOOK_MS = 500;
  const MAP_STALE_MS = 10000;
  const MAX_MAP_PTS = 32768;
  const MAX_DEPTH_PTS = 65536;
  const MAX_TRAJ_PTS = 2048;

  // headingDeg is null when the pose has no heading; field-space points need a pose and a heading.
  let liveState: {
    hasPose: boolean;
    x: number;
    y: number;
    headingDeg: number | null;
    detections: DetectionRow[];
    rxAtMs: number;
    /** Both solves while the board calls the pose ambiguous (`SolvedSample.ambiguous`); empty otherwise. */
    ambiguous: FieldPlace[];
  } = {
    hasPose: false,
    x: 0,
    y: 0,
    headingDeg: null,
    detections: [],
    rxAtMs: 0,
    ambiguous: [],
  };

  /** What each of the board's cameras found last. */
  const cameraResults = new CameraResults<SolvedSample & { rateHz: number | null }>();

  let mapRxAtMs = 0;
  let depthRxAtMs = 0;
  let lastTrailX = Number.NaN;
  let lastTrailY = Number.NaN;
  let trailCoords: [number, number, number][] = [];

  let uploadMapPointsFn: ((fieldPts: Float32Array, robotPts: Float32Array, cols: Float32Array, count: number) => void) | null = null;
  let uploadDepthPointsFn: ((fieldPts: Float32Array, robotPts: Float32Array, cols: Float32Array, count: number) => void) | null = null;
  let uploadTrajPointsFn: ((pts: Float32Array, count: number) => void) | null = null;
  let uploadTagTrajPointsFn: ((pts: Float32Array, count: number) => void) | null = null;

  // Dedicated Tag-Space trajectory trail (cleared whenever focused tag changes or clearTrail() runs).
  let tagTrajKey: TagKey | null = null;
  let tagTrajCoords: [number, number, number][] = [];
  let lastTagTrajPos: [number, number, number] | null = null;
  const stageTagTrajPos = new Float32Array(MAX_TRAJ_PTS * 3);

  // Pre-allocated CPU staging buffers for incoming 3D map, depth cloud, and trajectory payloads (zero RAF allocs).
  // Both Field-Space and Robot-Space buffers are populated so depth/map clouds render cleanly in BOTH spaces!
  const stageMapPos = new Float32Array(MAX_MAP_PTS * 3);
  const stageRobotMapPos = new Float32Array(MAX_MAP_PTS * 3);
  const stageMapCol = new Float32Array(MAX_MAP_PTS * 3);
  const stageDepthPos = new Float32Array(MAX_DEPTH_PTS * 3);
  const stageRobotDepthPos = new Float32Array(MAX_DEPTH_PTS * 3);
  const stageDepthCol = new Float32Array(MAX_DEPTH_PTS * 3);
  const stageTrajPos = new Float32Array(MAX_TRAJ_PTS * 3);

  /** Fast perceptual Turbo colormap approximation mapping normalized t in [0, 1] -> [r, g, b] in [0, 1]. */
  function turboRgb(t: number): [number, number, number] {
    const x = Math.max(0, Math.min(1, t));
    const r = Math.max(0, Math.min(1, 0.1357 + x * (4.6154 + x * (-42.6603 + x * (132.1311 + x * (-152.9424 + x * 59.2864))))));
    const g = Math.max(0, Math.min(1, 0.0914 + x * (2.1942 + x * (4.8430 + x * (-14.1850 + x * (4.2773 + x * 2.8296))))));
    const b = Math.max(0, Math.min(1, 0.1067 + x * (12.6419 + x * (-60.5820 + x * (110.3628 + x * (-89.9031 + x * 27.3482))))));
    return [r, g, b];
  }

  function clearNotice() {
    if (noticeTimer !== null) {
      clearTimeout(noticeTimer);
      noticeTimer = null;
    }
    notice = null;
  }

  function showNotice(tone: "ok" | "err" | "info", text: string, durationMs = 4500) {
    if (noticeTimer !== null) clearTimeout(noticeTimer);
    notice = { tone, text };
    noticeTimer = setTimeout(() => {
      notice = null;
      noticeTimer = null;
    }, durationMs);
  }

  const DEFAULT_TAGS: TagDef[] = FRC2026_REBUILT_WELDED_TAGS.map((t) => ({ ...t }));

  let tags = $state<TagDef[]>(DEFAULT_TAGS.map((t) => ({ ...t })));

  function applyLayoutPreset(preset: FieldLayoutPreset) {
    pushUndo();
    tags = preset.tags.map((t) => ({ ...t }));
    activeLayoutName = preset.label;
    selectedTagKey = null;
    if (!tags.some((t) => tagKeyOf(t) === focusedTagKey)) focusedTagKey = tags[0] ? tagKeyOf(tags[0]) : "36h11:1";
    rebuildTagsFn?.(tags);
    markDirtyFn?.(true);
    showNotice("ok", `Loaded ${preset.label} (${tags.length} tags, ${preset.length.toFixed(3)} × ${preset.width.toFixed(3)} m).`);
  }

  // Undo / Redo history stack for Tag Map Editor
  const MAX_HISTORY = 80;
  let undoStack = $state<HistorySnapshot[]>([]);
  let redoStack = $state<HistorySnapshot[]>([]);

  function cloneTags(list: TagDef[]): TagDef[] {
    return list.map((t) => ({ ...t }));
  }

  function captureSnapshot(): HistorySnapshot {
    return {
      tags: cloneTags(tags),
      selectedTagKey,
      focusedTagKey,
      activeLayoutName,
    };
  }

  function pushUndo(snap: HistorySnapshot = captureSnapshot()) {
    undoStack = [...undoStack.slice(-(MAX_HISTORY - 1)), snap];
    redoStack = [];
  }

  function applySnapshot(snap: HistorySnapshot) {
    tags = cloneTags(snap.tags);
    selectedTagKey = snap.selectedTagKey;
    focusedTagKey = snap.focusedTagKey;
    activeLayoutName = snap.activeLayoutName;
    rebuildTagsFn?.(tags);
    markDirtyFn?.(true);
  }

  function undo() {
    if (undoStack.length === 0) return;
    const prev = undoStack[undoStack.length - 1]!;
    redoStack = [...redoStack.slice(-(MAX_HISTORY - 1)), captureSnapshot()];
    undoStack = undoStack.slice(0, -1);
    applySnapshot(prev);
  }

  function redo() {
    if (redoStack.length === 0) return;
    const next = redoStack[redoStack.length - 1]!;
    undoStack = [...undoStack.slice(-(MAX_HISTORY - 1)), captureSnapshot()];
    redoStack = redoStack.slice(0, -1);
    applySnapshot(next);
  }

  function tagFamilyLabel(fam: TagFamily): string {
    return TAG_FAMILIES.find((f) => f.id === fam)?.label ?? fam;
  }

  const CAM_COLORS: readonly { hex: string; int: number }[] = [
    { hex: "#06b6d4", int: 0x06b6d4 },
    { hex: "#f59e0b", int: 0xf59e0b },
    { hex: "#10b981", int: 0x10b981 },
    { hex: "#a855f7", int: 0xa855f7 },
  ];

  type DecodedMount = {
    x: number;
    y: number;
    z: number;
    yawDeg: number;
    pitchDeg: number;
    rollDeg: number;
    quat: [number, number, number, number];
  };

  // Saved camera extrinsics keyed by camera id (from `board.camera.mount.get` or Calibration Studio).
  let savedMounts = $state<Record<string, DecodedMount>>({});
  // Exact mount returned by the board itself (`null` = board has no saved mount for this camera).
  let boardSyncedMounts = $state<Record<string, DecodedMount | null>>({});
  let rigPanelEl = $state<HTMLDivElement | null>(null);

  function styxIdOf(cam: BoardCamera): string {
    return cam.kind === "topic" && cam.styx?.camera ? cam.styx.camera : cam.id;
  }

  function decodeMountTransform(t: Transform): {
    x: number;
    y: number;
    z: number;
    yawDeg: number;
    pitchDeg: number;
    rollDeg: number;
    quat: [number, number, number, number];
  } {
    const w = Number(t.rotation?.w ?? 1);
    const qx = Number(t.rotation?.x ?? 0);
    const qy = Number(t.rotation?.y ?? 0);
    const qz = Number(t.rotation?.z ?? 0);
    const norm = Math.hypot(w, qx, qy, qz) || 1;
    const quat: [number, number, number, number] = [w / norm, qx / norm, qy / norm, qz / norm];
    const m = transformMount({
      translation: {
        x: Number(t.translation?.x ?? 0),
        y: Number(t.translation?.y ?? 0),
        z: Number(t.translation?.z ?? 0.36),
      },
      rotation: { w: quat[0], x: quat[1], y: quat[2], z: quat[3] },
    });
    return {
      x: m.forward,
      y: m.left,
      z: m.up,
      yawDeg: round1(m.turn),
      pitchDeg: round1(m.tilt),
      rollDeg: round1(m.roll),
      quat,
    };
  }

  function readLocalCalibMount(bid: string): ReturnType<typeof decodeMountTransform> | null {
    try {
      const raw = localStorage.getItem(`atlas.calib.mount.v2:${bid || "default"}`);
      if (!raw) return null;
      const p = JSON.parse(raw) as Record<string, unknown>;
      if (typeof p.mountX !== "number" || typeof p.mountY !== "number" || typeof p.mountZ !== "number") return null;
      const yawDeg = typeof p.yawDeg === "number" ? p.yawDeg : 0;
      // CalibrationWorkspace's pitchDeg tilts the lens down; mountTransform's tilt tilts up.
      const pitchDownDeg = typeof p.pitchDeg === "number" ? p.pitchDeg : 0;
      const rollDeg = typeof p.rollDeg === "number" ? p.rollDeg : 0;
      return decodeMountTransform(
        mountTransform({
          forward: p.mountX,
          left: p.mountY,
          up: p.mountZ,
          turn: yawDeg,
          tilt: -pitchDownDeg,
          roll: rollDeg,
        }),
      );
    } catch {
      return null;
    }
  }

  // Defense-in-depth: exclude non-camera topics (e.g. `lemnos.lights.values`)
  const realCameras = $derived(filterRealCameras(cameras));

  // Real board cameras + any linked fleet cameras (Raze, PhotonVision, ESP32) on the shared robot frame.
  const rigCams = $derived.by((): RigCam[] => {
    const out: RigCam[] = [];
    const seen = new Set<string>();
    realCameras.forEach((cam, idx) => {
      const col = CAM_COLORS[idx % CAM_COLORS.length]!;
      const sid = styxIdOf(cam);
      const baseSid = sid.replace(/\.(isp\d+|preview|main|sub)$/i, "");
      const rigHit = fleetRig.entries.find(
        (e) =>
          e.boardId === boardId &&
          (e.cameraId === sid ||
            e.cameraId === cam.id ||
            e.cameraId === baseSid ||
            e.cameraId.replace(/\.(isp\d+|preview|main|sub)$/i, "") === baseSid),
      );
      const m = savedMounts[cam.id] ?? savedMounts[sid];
      // A camera with no saved or reported mount keeps null here: it gets no pose and no drawn mount.
      const x = rigHit ? rigHit.forward : (m?.x ?? null);
      const y = rigHit ? rigHit.left : (m?.y ?? null);
      const z = rigHit ? rigHit.up : (m?.z ?? null);
      const yawDeg = rigHit ? rigHit.turn : (m?.yawDeg ?? null);
      const pitchDeg = rigHit ? rigHit.tilt : (m?.pitchDeg ?? null);
      const rollDeg = rigHit ? rigHit.roll : (m?.rollDeg ?? null);
      const q = rigHit
        ? (() => {
            const tr = mountTransform({ forward: rigHit.forward, left: rigHit.left, up: rigHit.up, turn: rigHit.turn, tilt: rigHit.tilt, roll: rigHit.roll }).rotation;
            return [tr.w, tr.x, tr.y, tr.z] as [number, number, number, number];
          })()
        : (m?.quat ?? null);
      seen.add(`${boardId}:${sid}`);
      seen.add(`${boardId}:${cam.id}`);
      out.push({
        id: cam.id,
        styxId: sid,
        label: cameraTitle(cam),
        colorHex: rigHit?.colorHex ?? col.hex,
        colorInt: Number.parseInt((rigHit?.colorHex ?? col.hex).replace("#", ""), 16) || col.int,
        x,
        y,
        z,
        yawDeg,
        pitchDeg,
        rollDeg,
        mountQuat: q,
      });
    });

    // Append linked cameras from other fleet boards (e.g. PhotonVision, second Raze, ESP32) on the shared robot.
    for (const entry of fleetRig.entries) {
      if (!entry.linked || seen.has(entry.key)) continue;
      if (entry.boardId === boardId && realCameras.some((c) => c.id === entry.cameraId || styxIdOf(c) === entry.cameraId)) {
        continue;
      }
      const tr = mountTransform({
        forward: entry.forward,
        left: entry.left,
        up: entry.up,
        turn: entry.turn,
        tilt: entry.tilt,
        roll: entry.roll,
      }).rotation;
      out.push({
        id: `rig:${entry.key}`,
        styxId: entry.cameraId,
        label: entry.label,
        colorHex: entry.colorHex,
        colorInt: Number.parseInt(entry.colorHex.replace("#", ""), 16) || 0xa855f7,
        x: entry.forward,
        y: entry.left,
        z: entry.up,
        yawDeg: entry.turn,
        pitchDeg: entry.tilt,
        rollDeg: entry.roll,
        mountQuat: [tr.w, tr.x, tr.y, tr.z],
      });
    }
    return out;
  });

  // The team's robot model (stores/robotModel), drawn in place of the built-in chassis, and the cameras its CAD has:
  // drawn on it with their sight cones, apart from the rig (they are the CAD's, not a board's cameras).
  let robotModel = $state.raw<RobotModel | null>(null);
  let robotDrawn = $state("");
  $effect(() => {
    const key = robotModelKey();
    if (!key) {
      robotModel = null;
      return;
    }
    void loadRobotModel().then((model) => {
      if (robotModelKey() === key) robotModel = model;
    });
  });
  const cadCams = $derived.by((): RigCam[] =>
    (robotModel?.cameras ?? []).map((cam, i) => {
      const col = CAM_COLORS[(realCameras.length + i) % CAM_COLORS.length]!;
      const tr = mountTransform(cam.mount).rotation;
      return {
        id: `cad:${i}`,
        styxId: `cad:${i}`,
        label: cam.name,
        colorHex: col.hex,
        colorInt: col.int,
        x: cam.mount.forward,
        y: cam.mount.left,
        z: cam.mount.up,
        yawDeg: cam.mount.turn,
        pitchDeg: cam.mount.tilt,
        rollDeg: cam.mount.roll,
        mountQuat: [tr.w, tr.x, tr.y, tr.z] as [number, number, number, number],
      };
    }),
  );
  // Our board in each camera part of the robot's CAD, at the part's mount and true size, with the part hidden; the
  // `cad-parts` switch shows the CAD's own parts instead. A CAD camera is a board's when one of the rig's cameras has
  // its mount (within 1 mm and 1°: a mount set from the CAD): that camera stands there, its ring lit in the board's
  // state colour (the look of the LED state the board shows, `board.led.status` and `.states`). One with no board has
  // its ring in a neutral light.
  const showCadParts = $derived(cadParts.shown);
  function boardOfCam(id: string): string | null {
    if (id.startsWith("rig:")) return fleetRig.entries.find((e) => `rig:${e.key}` === id)?.boardId ?? null;
    return boardId || null;
  }
  const cadStandIns = $derived(
    cadCams.map((cad) => {
      const rig = rigCams.find((rc) => sameMount(rc, cad)) ?? null;
      return { cad, rig, board: rig ? boardOfCam(rig.id) : null };
    }),
  );
  // Each standing-in board's state colour, read every few seconds while it stands in; none while its board answers
  // none.
  let ringColours = $state<Record<string, string | null>>({});
  const standInBoards = $derived(
    [...new Set(cadStandIns.map((s) => s.board).filter((b): b is string => !!b))].join("\n"),
  );
  $effect(() => {
    const list = standInBoards ? standInBoards.split("\n") : [];
    if (list.length === 0) return;
    let alive = true;
    const read = async () => {
      for (const id of list) {
        try {
          const colour = await ringColourOf(id);
          if (alive && ringColours[id] !== colour) ringColours = { ...ringColours, [id]: colour };
        } catch {
          if (alive && ringColours[id] !== null && ringColours[id] !== undefined) ringColours = { ...ringColours, [id]: null };
        }
      }
    };
    void read();
    const timer = window.setInterval(() => void read(), 3000);
    return () => {
      alive = false;
      window.clearInterval(timer);
    };
  });
  // Each stand-in as drawn (the camera drawn there, the CAD part's name, its ring's colour), as text: a reading that
  // changes none of them draws nothing again.
  const standInKey = $derived(
    JSON.stringify(
      cadStandIns.map(({ cad, rig, board }) => ({
        id: rig?.id ?? cad.id,
        name: cad.label,
        ring: (board ? ringColours[board] : null) ?? NEUTRAL_RING,
      })),
    ),
  );
  // A CAD camera a rig camera stands at is drawn once, as that camera.
  const drawnCams = $derived([...rigCams, ...cadStandIns.filter((s) => !s.rig).map((s) => s.cad)]);
  // For the page's tests: the CAD parts hidden (`shown` when the switch shows them), and each stand-in's mount as
  // drawn, `name=forward,left,up,turn,tilt,roll@ring:camera` (the camera standing there).
  let cadPartsDrawn = $state("");
  let cadBoardsDrawn = $state("");

  // Camera Rig / Fleet Extrinsics UI state
  let rigAddOpen = $state(false);
  let rigNewBoardId = $state("photonvision");
  let rigNewCamId = $state("photon_cam_0");
  let rigNewKind = $state<RigKind>("photonvision");
  let rigEditKey = $state<string | null>(null);
  let rigBusyKey = $state<string | null>(null);
  let rigNote = $state<string | null>(null);

  const fleetDeviceChoices = $derived(
    inventory().devices.filter((d) => d.identity.state === "running"),
  );

  function addFleetRigCamera() {
    const dev = fleetDeviceChoices.find((d) => d.id === rigNewBoardId);
    const bId = dev ? dev.id : rigNewBoardId.trim() || "photonvision";
    const bName = dev ? nameOf(dev) : rigNewKind === "photonvision" ? "PhotonVision" : bId;
    const cId = rigNewCamId.trim() || "cam0";
    const entry = upsertRigEntry({
      boardId: bId,
      boardName: bName,
      cameraId: cId,
      label: `${bName} · ${cId}`,
      kind: rigNewKind,
      forward: 0.25,
      left: 0,
      up: 0.4,
      turn: 0,
      tilt: 0,
      roll: 0,
      linked: true,
    });
    rigEditKey = entry.key;
    rigAddOpen = false;
    rigNote = `Linked ${entry.label} to shared robot rig.`;
  }

  function angleDiffDeg(a: number, b: number): number {
    let d = ((a - b + 180) % 360 + 360) % 360 - 180;
    return Math.abs(d);
  }

  // Formats a value the board may not have reported: "—" when unknown.
  function fmtOr(v: number | null | undefined, digits: number, suffix = ""): string {
    return v === null || v === undefined ? "—" : `${v.toFixed(digits)}${suffix}`;
  }

  // Unsynced means a mount is known here and the board's own saved mount differs from it (or the board holds none).
  function isCameraUnsynced(c: RigCam): boolean {
    if (c.id.startsWith("rig:")) return false;
    const bm = boardSyncedMounts[c.id] ?? boardSyncedMounts[c.styxId];
    if (bm === undefined) return false; // Still querying board, or the board could not be asked.
    const mounted = asMountedRigCam(c);
    if (!mounted) return false;
    if (bm === null) return true;
    return (
      Math.hypot(mounted.x - bm.x, mounted.y - bm.y, mounted.z - bm.z) > 0.01 ||
      angleDiffDeg(mounted.yawDeg, bm.yawDeg) > 1.0 ||
      angleDiffDeg(mounted.pitchDeg, bm.pitchDeg) > 1.0 ||
      angleDiffDeg(mounted.rollDeg, bm.rollDeg) > 1.0
    );
  }

  const activeMountChip = $derived.by(() => {
    const primary = asMountedRigCam(rigCams.find((c) => !c.id.startsWith("rig:")) ?? rigCams[0] ?? null);
    if (!primary) return null;
    const unsynced = isCameraUnsynced(primary);
    const hasAngles =
      Math.abs(primary.yawDeg) > 0.2 || Math.abs(primary.pitchDeg) > 0.2 || Math.abs(primary.rollDeg) > 0.2;
    const angParts: string[] = [];
    if (Math.abs(primary.rollDeg) > 0.2) angParts.push(`R ${Math.round(primary.rollDeg)}°`);
    if (Math.abs(primary.pitchDeg) > 0.2) angParts.push(`P ${Math.round(primary.pitchDeg)}°`);
    if (Math.abs(primary.yawDeg) > 0.2) angParts.push(`Y ${Math.round(primary.yawDeg)}°`);
    const posStr = `${primary.x.toFixed(2)},${primary.y.toFixed(2)},${primary.z.toFixed(2)}`;
    const text = hasAngles ? `Mount ${posStr} · ${angParts.join(" ")}` : `Mount ${posStr}`;
    return { cam: primary, text, unsynced };
  });

  async function syncCamToBoard(rc: MountedRigCam) {
    const existing = fleetRig.entries.find(
      (e) =>
        `rig:${e.key}` === rc.id ||
        (e.boardId === boardId && (e.cameraId === rc.styxId || e.cameraId === rc.id)),
    );
    const entry =
      existing ??
      upsertRigEntry({
        boardId,
        boardName,
        cameraId: rc.styxId,
        label: rc.label,
        kind: boardId.toLowerCase().includes("raze") ? "raze" : boardId.toLowerCase().includes("esp32") ? "esp32" : "other",
        forward: rc.x,
        left: rc.y,
        up: rc.z,
        turn: rc.yawDeg,
        tilt: rc.pitchDeg,
        roll: rc.rollDeg,
        linked: true,
        colorHex: rc.colorHex,
      });
    rigBusyKey = entry.key;
    try {
      const res = await syncRigEntryToBoard(entry);
      rigNote = res.message;
      if (res.sent && entry.boardId === boardId) {
        const synced = decodeMountTransform(
          mountTransform({
            forward: entry.forward,
            left: entry.left,
            up: entry.up,
            turn: entry.turn,
            tilt: entry.tilt,
            roll: entry.roll,
          }),
        );
        boardSyncedMounts = { ...boardSyncedMounts, [rc.id]: synced, [rc.styxId]: synced };
      }
    } finally {
      rigBusyKey = null;
    }
  }

  function resetCamMountAngles(rc: MountedRigCam) {
    const existing = fleetRig.entries.find(
      (e) =>
        `rig:${e.key}` === rc.id ||
        (e.boardId === boardId && (e.cameraId === rc.styxId || e.cameraId === rc.id)),
    );
    if (existing) {
      updateRigMount(existing.key, { turn: 0, tilt: 0, roll: 0 });
    } else {
      upsertRigEntry({
        boardId,
        boardName,
        cameraId: rc.styxId,
        label: rc.label,
        kind: boardId.toLowerCase().includes("raze") ? "raze" : boardId.toLowerCase().includes("esp32") ? "esp32" : "other",
        forward: rc.x,
        left: rc.y,
        up: rc.z,
        turn: 0,
        tilt: 0,
        roll: 0,
        linked: true,
        colorHex: rc.colorHex,
      });
    }
    const zeroed = decodeMountTransform(
      mountTransform({ forward: rc.x, left: rc.y, up: rc.z, turn: 0, tilt: 0, roll: 0 }),
    );
    savedMounts = { ...savedMounts, [rc.id]: zeroed, [rc.styxId]: zeroed };
    rigNote = `Reset ${rc.label} mount angles to 0° / 0° / 0°.`;
    markDirtyFn?.(true);
  }

  async function syncAllRig() {
    rigBusyKey = "__all__";
    try {
      const linked = fleetRig.entries.filter((e) => e.linked);
      if (linked.length === 0) {
        rigNote = "No linked cameras in the shared rig yet.";
        return;
      }
      // Only entries on a board are sent; PhotonVision and boardless entries stay in the rig.
      const targets = linked.filter((e) => e.boardId && e.kind !== "photonvision");
      if (targets.length === 0) {
        rigNote = "No linked camera has a board to sync to.";
        return;
      }
      let okCount = 0;
      const syncedPatch: Record<string, DecodedMount | null> = {};
      for (const e of targets) {
        const r = await syncRigEntryToBoard(e);
        if (r.sent) {
          okCount++;
          if (e.boardId === boardId) {
            const synced = decodeMountTransform(
              mountTransform({
                forward: e.forward,
                left: e.left,
                up: e.up,
                turn: e.turn,
                tilt: e.tilt,
                roll: e.roll,
              }),
            );
            syncedPatch[e.cameraId] = synced;
            const cam = cameras.find((c) => c.id === e.cameraId || styxIdOf(c) === e.cameraId);
            if (cam) syncedPatch[cam.id] = synced;
          }
        }
      }
      if (Object.keys(syncedPatch).length > 0) {
        boardSyncedMounts = { ...boardSyncedMounts, ...syncedPatch };
      }
      rigNote = `Synced ${okCount}/${targets.length} linked camera mounts across fleet.`;
    } finally {
      rigBusyKey = null;
    }
  }

  // Keep 3D camera meshes & frustums synced whenever cameras, saved extrinsics, lenses or the robot's CAD cameras change.
  $effect(() => {
    const list = drawnCams;
    void camLenses;
    void standInKey;
    void showCadParts;
    rebuildCamsFn?.(list);
  });
  $effect(() => {
    void robotModel;
    void showCadParts;
    void robotDrawn;
    applyCadPartsFn?.();
  });

  // The cameras as the board reads go: their ids, so a new listing of the same cameras (each second) reads nothing
  // again. On 2026-12-09 both reads below ran every second, failing each time.
  const cameraKey = $derived(cameras.map((c) => `${c.id}=${styxIdOf(c)}`).join(","));
  const realCameraKey = $derived(realCameras.map((c) => `${c.id}=${styxIdOf(c)}`).join(","));

  // Load saved extrinsics (`board.camera.mount.get`) for each reported camera on this board, once per board and set of
  // cameras. It takes a Styx camera or stream, never a preview topic (HeliOS board.toml `camera.mount.get`).
  $effect(() => {
    const bid = boardId;
    void cameraKey;
    const list = untrack(() => cameras);
    if (!bid || list.length === 0) {
      if (Object.keys(untrack(() => savedMounts)).length > 0) savedMounts = {};
      if (Object.keys(untrack(() => boardSyncedMounts)).length > 0) boardSyncedMounts = {};
      return;
    }
    let alive = true;
    void (async () => {
      const next: typeof savedMounts = {};
      const nextBoard: Record<string, DecodedMount | null> = {};
      const localFallback = readLocalCalibMount(bid);
      for (let i = 0; i < list.length; i++) {
        const cam = list[i]!;
        const sid = styxIdOf(cam);
        const baseSid = sid.replace(/\.(isp\d+|preview|main|sub)$/i, "");
        const candidates: string[] = [];
        for (const c of [sid, baseSid]) {
          if (c && !c.startsWith("topic:") && !candidates.includes(c)) candidates.push(c);
        }
        let boardDecoded: DecodedMount | null = null;
        let boardAnswered = false;
        for (const candidate of candidates) {
          try {
            const res = await call<{ transform?: Transform | null }>("board.camera.mount.get", {
              id: bid,
              camera: candidate,
            });
            boardAnswered = true;
            if (res?.transform?.translation && res?.transform?.rotation) {
              boardDecoded = decodeMountTransform(res.transform);
              break;
            }
          } catch {
            // Board may not offer camera.mount.get or no mount saved yet for this id.
          }
        }
        // A failed read stays unknown (no entry), so it is not reported as "no mount kept".
        if (boardAnswered) {
          nextBoard[cam.id] = boardDecoded;
          if (sid !== cam.id) nextBoard[sid] = boardDecoded;
        }

        // The local (Calibration) mount is a user-saved fallback for the first camera; the board's mount wins.
        const decoded = boardDecoded ?? (i === 0 ? localFallback : null);
        if (decoded) {
          next[cam.id] = decoded;
          if (sid !== cam.id) next[sid] = decoded;
          // Seed the shared fleet rig only from a mount the board reported, never from the local fallback.
          const hasRig = untrack(() =>
            fleetRig.entries.some(
              (e) =>
                e.boardId === bid &&
                (e.cameraId === sid ||
                  e.cameraId === cam.id ||
                  e.cameraId.replace(/\.(isp\d+|preview|main|sub)$/i, "") === baseSid),
            ),
          );
          if (boardDecoded && !hasRig) {
            const lo = bid.toLowerCase();
            untrack(() =>
              upsertRigEntry({
                boardId: bid,
                boardName,
                cameraId: sid,
                label: cameraTitle(cam),
                kind: lo.includes("raze") ? "raze" : lo.includes("esp32") ? "esp32" : "other",
                forward: decoded.x,
                left: decoded.y,
                up: decoded.z,
                turn: decoded.yawDeg,
                tilt: decoded.pitchDeg,
                roll: decoded.rollDeg,
                linked: true,
              }),
            );
          }
        }
      }
      if (alive) {
        savedMounts = next;
        boardSyncedMounts = nextBoard;
      }
    })();
    return () => {
      alive = false;
    };
  });

  function clearTagTrail() {
    tagTrajCoords = [];
    lastTagTrajPos = null;
    uploadTagTrajPointsFn?.(stageTagTrajPos, 0);
  }

  function pushTagTrailPoint(tx: number, ty: number, tz: number) {
    if (!Number.isFinite(tx) || !Number.isFinite(ty) || !Number.isFinite(tz)) return;
    if (
      lastTagTrajPos &&
      Math.hypot(tx - lastTagTrajPos[0], ty - lastTagTrajPos[1], tz - lastTagTrajPos[2]) < 0.03
    ) {
      return;
    }
    lastTagTrajPos = [tx, ty, tz];
    // Tag Space Three.js coords: (tx, tz, -ty)
    tagTrajCoords.push([tx, tz, -ty]);
    if (tagTrajCoords.length > MAX_TRAJ_PTS) tagTrajCoords.shift();
    for (let i = 0; i < tagTrajCoords.length; i++) {
      const pt = tagTrajCoords[i]!;
      stageTagTrajPos[i * 3] = pt[0];
      stageTagTrajPos[i * 3 + 1] = pt[1];
      stageTagTrajPos[i * 3 + 2] = pt[2];
    }
    uploadTagTrajPointsFn?.(stageTagTrajPos, tagTrajCoords.length);
  }

  function clearTrail() {
    trailCoords = [];
    lastTrailX = Number.NaN;
    lastTrailY = Number.NaN;
    trajPointCount = 0;
    uploadTrajPointsFn?.(stageTrajPos, 0);
    clearTagTrail();
    markDirtyFn?.(false);
  }

  function clearMapState() {
    const had = mapPointCount > 0 || mapStateLabel !== null;
    mapRxAtMs = 0;
    mapStateLabel = null;
    mapPointCount = 0;
    uploadMapPointsFn?.(stageMapPos, stageRobotMapPos, stageMapCol, 0);
    if (had) markDirtyFn?.(false);
  }

  function clearDepthState() {
    const had = depthPointCount > 0 || hasDepthStream || depthPreviewSrc !== null || hasDepthGrid;
    depthRxAtMs = 0;
    depthPointCount = 0;
    hasDepthStream = false;
    depthKind = "metric";
    depthSource = null;
    depthHz = null;
    hasDepthGrid = false;
    latestDepthGrid = null;
    depthPreviewSrc = null;
    uploadDepthPointsFn?.(stageDepthPos, stageRobotDepthPos, stageDepthCol, 0);
    if (had) markDirtyFn?.(false);
  }

  function pushTrailPoint(wx: number, wy: number, wz = 0.06) {
    if (!Number.isFinite(wx) || !Number.isFinite(wy)) return;
    if (Number.isFinite(lastTrailX) && Math.hypot(wx - lastTrailX, wy - lastTrailY) < 0.04) return;
    lastTrailX = wx;
    lastTrailY = wy;
    trailCoords.push([wx, wy, wz]);
    if (trailCoords.length > MAX_TRAJ_PTS) trailCoords.shift();
    for (let i = 0; i < trailCoords.length; i++) {
      const pt = trailCoords[i]!;
      stageTrajPos[i * 3] = pt[0];
      stageTrajPos[i * 3 + 1] = Math.max(0.05, pt[2]);
      stageTrajPos[i * 3 + 2] = FIELD_W - pt[1];
    }
    trajPointCount = trailCoords.length;
    uploadTrajPointsFn?.(stageTrajPos, trailCoords.length);
  }

  // A cloud a camera measured is drawn where its mount puts it. With no mount known it is drawn from the camera
  // itself, in the World view only: neither the robot nor the field says where that camera is.
  const FROM_THE_CAMERA = { x: 0, y: 0, z: 0, mountQuat: OPTICAL_TO_ROBOT_Q };
  let mapMounted = true;
  let depthMounted = true;

  /** Ingest live 3D map payload (`eidos:export.map_json`): sparse map points, keyframes, and SLAM pose. */
  function ingestMapSample(raw: unknown) {
    if (!raw || typeof raw !== "object") return;
    const m = raw as Record<string, unknown>;
    mapRxAtMs = performance.now();
    mapStateLabel = typeof m.state === "string" && m.state ? m.state : null;

    // Sparse 3D map points: [[x, y, z], ...] or [[x, y, z, r, g, b], ...]
    const detectedFrame = detectPayloadFrame(m, "optical");
    const mapCamName = typeof m.camera === "string" ? m.camera : "";
    const knownMapMount = asMountedRigCam(matchRigCamera(mapCamName, rigCams));
    const mapMount = knownMapMount ?? FROM_THE_CAMERA;
    const isMapOptical = detectedFrame === "optical";
    mapMounted = !isMapOptical || knownMapMount !== null;
    const mapFrameStr = typeof m.frame === "string" ? m.frame.toLowerCase() : "";
    // Field placement needs a pose and a heading; without them points stay in robot space.
    const poseKnown = liveState.hasPose && liveState.headingDeg !== null;
    const isMapRobotLocal = mapFrameStr === "robot" || isMapOptical || !poseKnown;
    const hRad = ((liveState.headingDeg ?? 0) * Math.PI) / 180;
    const cosH = Math.cos(hRad);
    const sinH = Math.sin(hRad);

    // A delta's points are added to the map drawn; a snapshot replaces it (isMapDelta).
    const delta = isMapDelta(m);
    const pts = Array.isArray(m.points) ? (m.points as unknown[]) : [];
    let count = delta ? mapPointCount : 0;
    for (let i = 0; i < pts.length && count < MAX_MAP_PTS; i++) {
      const p = pts[i];
      if (!Array.isArray(p) || p.length < 3) continue;
      const x = Number(p[0]), y = Number(p[1]), z = Number(p[2]);
      if (!Number.isFinite(x) || !Number.isFinite(y) || !Number.isFinite(z)) continue;
      const b = count * 3;
      let fx = x, fy = y, fz = z;
      let rx = x, ry = y, rz = z;
      if (isMapOptical) {
        const rt = rotateVecByQuat(mapMount.mountQuat, x, y, z);
        rx = rt[0] + mapMount.x;
        ry = rt[1] + mapMount.y;
        rz = rt[2] + mapMount.z;
        fx = poseKnown ? liveState.x + rx * cosH - ry * sinH : rx;
        fy = poseKnown ? liveState.y + rx * sinH + ry * cosH : FIELD_W * 0.5 + ry;
        fz = rz;
      } else if (isMapRobotLocal) {
        rx = x;
        ry = y;
        rz = z;
        fx = poseKnown ? liveState.x + rx * cosH - ry * sinH : rx;
        fy = poseKnown ? liveState.y + rx * sinH + ry * cosH : FIELD_W * 0.5 + ry;
        fz = rz;
      } else {
        // Field-space map points -> also project into Robot Space relative to live robot pose!
        const dx = x - liveState.x;
        const dy = y - liveState.y;
        rx = dx * cosH + dy * sinH;
        ry = -dx * sinH + dy * cosH;
        rz = z;
      }
      stageMapPos[b] = fx;
      stageMapPos[b + 1] = fz;
      stageMapPos[b + 2] = FIELD_W - fy;
      stageRobotMapPos[b] = rx;
      stageRobotMapPos[b + 1] = rz;
      stageRobotMapPos[b + 2] = -ry;
      if (p.length >= 6 && Number.isFinite(Number(p[3]))) {
        const sc = Number(p[3]) > 1 || Number(p[4]) > 1 || Number(p[5]) > 1 ? 1 / 255 : 1;
        stageMapCol[b] = Math.max(0, Math.min(1, Number(p[3]) * sc));
        stageMapCol[b + 1] = Math.max(0, Math.min(1, Number(p[4]) * sc));
        stageMapCol[b + 2] = Math.max(0, Math.min(1, Number(p[5]) * sc));
      } else {
        const [cr, cg, cb] = turboRgb(Math.max(0, Math.min(1, fz / 2.5)));
        stageMapCol[b] = cr;
        stageMapCol[b + 1] = cg;
        stageMapCol[b + 2] = cb;
      }
      count++;
    }
    mapPointCount = count;
    uploadMapPointsFn?.(stageMapPos, stageRobotMapPos, stageMapCol, count);

    // Keyframe trajectory from map if supplied.
    const kfs = Array.isArray(m.keyframes) ? (m.keyframes as Record<string, unknown>[]) : [];
    if (kfs.length > 0) {
      let kCount = 0;
      const start = Math.max(0, kfs.length - MAX_TRAJ_PTS);
      for (let i = start; i < kfs.length; i++) {
        const tr = extractVec3(kfs[i]?.translation ?? kfs[i]);
        if (!tr) continue;
        const b = kCount * 3;
        stageTrajPos[b] = tr[0];
        stageTrajPos[b + 1] = Math.max(0.06, tr[2]);
        stageTrajPos[b + 2] = FIELD_W - tr[1];
        kCount++;
      }
      trajPointCount = kCount;
      uploadTrajPointsFn?.(stageTrajPos, kCount);
    }

    // If map reports a valid pose and no recent tag localization pose is overriding it, drive robot pose from map.
    const mp = m.pose as Record<string, unknown> | undefined;
    if (mp && typeof mp === "object" && mp.valid !== false) {
      const tr = extractVec3(mp.translation ?? mp);
      if (tr) {
        const rq = extractQuat(mp.quat ?? mp.rotation ?? mp);
        // Heading only from the pose's own quaternion; the raw IMU yaw is not a field heading.
        const headingDeg = rq ? Math.round(wpiQuatToRpyDeg(rq[0], rq[1], rq[2], rq[3]).yaw) : null;
        // The path is the keyframes when the map sends them (a delta keeps the last snapshot's); else the poses.
        if (kfs.length === 0 && !delta) pushTrailPoint(tr[0], tr[1], Math.max(0.06, tr[2]));
        if (!liveState.hasPose || performance.now() - liveState.rxAtMs > 500) {
          liveState = { ...liveState, hasPose: true, x: tr[0], y: tr[1], headingDeg, rxAtMs: performance.now() };
          hasLivePose = true;
          pose = { ...pose, x: tr[0], y: tr[1], headingDeg };
        }
      }
    }
    markDirtyFn?.(false);
  }

  /** Ingest live stereo / dense depth payload (`eidos:export.depth_json`): 3D colored point cloud + 2D depth preview. */
  function ingestDepthSample(raw: unknown) {
    if (!raw || typeof raw !== "object") return;
    const d = raw as Record<string, unknown>;
    depthRxAtMs = performance.now();
    hasDepthStream = true;
    depthKind = depthKindOf(d);
    depthSource = depthSourceOf(d);

    // The board's colour range (Eidos colours its depth over `min_m`..`max_m`); the cells' depths need none.
    const minM = typeof d.min_m === "number" && Number.isFinite(d.min_m) ? d.min_m : Number.NaN;
    const maxM = typeof d.max_m === "number" && Number.isFinite(d.max_m) && d.max_m > minM ? d.max_m : Number.NaN;
    const hasRange = Number.isFinite(minM) && Number.isFinite(maxM);
    // Metres only for metric depth (min_m/max_m mean nothing on relative depth).
    depthRangeM = hasRange && depthKind === "metric" ? [round2(minM), round2(maxM)] : null;
    const boardRange: [number, number] | null = hasRange ? [minM, maxM] : null;

    // 1. The depth grid (`grid_b64`: `grid_w` x `grid_h` u16 LE millimetres, up to 144x108) -> zero-alloc decode + preview
    const gridW = typeof d.grid_w === "number" && d.grid_w > 0 ? Math.floor(d.grid_w) : 0;
    const gridH = typeof d.grid_h === "number" && d.grid_h > 0 ? Math.floor(d.grid_h) : 0;
    const gridNeed = gridW * gridH;
    let decodedGridLen = 0;
    if (typeof d.grid_b64 === "string" && d.grid_b64.length > 0 && gridNeed > 0) {
      if (scratchDepthGrid.length < gridNeed) {
        scratchDepthGrid = new Uint16Array(gridNeed);
      }
      decodedGridLen = decodeDepthGridB64Into(d.grid_b64, scratchDepthGrid, gridNeed);
      if (decodedGridLen >= gridNeed) {
        const [lo, hi] = colorRange(boardRange, scratchDepthGrid, gridNeed, 0.001);
        latestDepthGrid = { mm: scratchDepthGrid, w: gridW, h: gridH, lo, hi };
        hasDepthGrid = true;
        if (active) renderFieldDepthPreview();
      }
    }

    // 2. Optional pre-rendered 2D depth/disparity preview image from the board.
    const imgObj = d.image as Record<string, unknown> | undefined;
    if (imgObj && typeof imgObj.data_base64 === "string" && imgObj.data_base64) {
      const mime = typeof imgObj.mime === "string" && imgObj.mime ? imgObj.mime : "image/jpeg";
      depthPreviewSrc = `data:${mime};base64,${imgObj.data_base64}`;
    } else if (typeof d.preview_base64 === "string" && d.preview_base64) {
      depthPreviewSrc = d.preview_base64.startsWith("data:") ? d.preview_base64 : `data:image/jpeg;base64,${d.preview_base64}`;
    } else {
      depthPreviewSrc = null;
    }

    const detectedDepthFrame = detectPayloadFrame(d, "optical");
    const depthFrameStr = typeof d.frame === "string" ? d.frame.toLowerCase() : "";
    const depthCamName = typeof d.camera === "string" ? d.camera : "";
    const knownDepthMount = asMountedRigCam(matchRigCamera(depthCamName, rigCams));
    const depthMount = knownDepthMount ?? FROM_THE_CAMERA;
    const isDepthOptical = detectedDepthFrame === "optical";
    depthMounted = knownDepthMount !== null || (Array.isArray(d.points) && !isDepthOptical);
    const poseKnown = liveState.hasPose && liveState.headingDeg !== null;
    const isDepthField = depthFrameStr === "field" || (detectedDepthFrame === "flu" && poseKnown);
    const hRad = ((liveState.headingDeg ?? 0) * Math.PI) / 180;
    const cosH = Math.cos(hRad);
    const sinH = Math.sin(hRad);

    const turboLut = getColormapFloatLut("turbo");
    let count = 0;

    // 3. Prefer dense `grid_b64` unprojection when `fx/fy` are present (up to 15,552 points, zero allocs).
    const fxCam = typeof d.fx === "number" && Number.isFinite(d.fx) && d.fx > 0 ? d.fx : 0;
    const fyCam = typeof d.fy === "number" && Number.isFinite(d.fy) && d.fy > 0 ? d.fy : 0;
    // Relative depth has no metres to place a point at: it is shown, coloured by order, and never placed on the field.
    if (depthKind === "relative") {
      // no points
    } else if (decodedGridLen >= gridNeed && gridNeed > 0 && fxCam > 0 && fyCam > 0) {
      const fullW = typeof d.width === "number" && Number.isFinite(d.width) && d.width > 0 ? d.width : gridW;
      const fullH = typeof d.height === "number" && Number.isFinite(d.height) && d.height > 0 ? d.height : gridH;
      const cxCam = typeof d.cx === "number" && Number.isFinite(d.cx) ? d.cx : fullW * 0.5;
      const cyCam = typeof d.cy === "number" && Number.isFinite(d.cy) ? d.cy : fullH * 0.5;
      const scaleX = fullW / gridW;
      const scaleY = fullH / gridH;
      const invFx = 1 / fxCam;
      const invFy = 1 / fyCam;
      const { lo: colorLo, hi: colorHi } = latestDepthGrid!;
      const [mqW, mqX, mqY, mqZ] = depthMount.mountQuat;
      let pxIdx = 0;
      for (let gy = 0; gy < gridH && count < MAX_DEPTH_PTS; gy++) {
        const vNorm = ((gy + 0.5) * scaleY - cyCam) * invFy;
        for (let gx = 0; gx < gridW && count < MAX_DEPTH_PTS; gx++, pxIdx++) {
          const mm = scratchDepthGrid[pxIdx]!;
          if (mm === 0) continue;
          const z = mm / 1000;
          const xc = ((gx + 0.5) * scaleX - cxCam) * invFx * z;
          const yc = vNorm * z;
          const zc = z;

          // Inline quaternion vector rotation by `depthMountQ`: v' = v + 2*q_xyz x (q_xyz x v + q_w * v)
          const tx0 = 2 * (mqY * zc - mqZ * yc);
          const ty0 = 2 * (mqZ * xc - mqX * zc);
          const tz0 = 2 * (mqX * yc - mqY * xc);
          const rx = xc + mqW * tx0 + (mqY * tz0 - mqZ * ty0) + depthMount.x;
          const ry = yc + mqW * ty0 + (mqZ * tx0 - mqX * tz0) + depthMount.y;
          const rz = zc + mqW * tz0 + (mqX * ty0 - mqY * tx0) + depthMount.z;

          const fx = poseKnown ? liveState.x + rx * cosH - ry * sinH : rx;
          const fy = poseKnown ? liveState.y + rx * sinH + ry * cosH : FIELD_W * 0.5 + ry;
          const fz = rz;

          const b = count * 3;
          stageDepthPos[b] = fx;
          stageDepthPos[b + 1] = fz;
          stageDepthPos[b + 2] = FIELD_W - fy;
          stageRobotDepthPos[b] = rx;
          stageRobotDepthPos[b + 1] = rz;
          stageRobotDepthPos[b + 2] = -ry;

          const li = depthColorAt(z, colorLo, colorHi);
          stageDepthCol[b] = turboLut[li]!;
          stageDepthCol[b + 1] = turboLut[li + 1]!;
          stageDepthCol[b + 2] = turboLut[li + 2]!;
          count++;
        }
      }
    } else {
      const pts = Array.isArray(d.points) ? (d.points as unknown[]) : [];
      // Fallback 2D projection into the sidebar depth canvas ONLY when neither `grid_b64` nor `preview_base64` is sent.
      const canSplat = active && !depthPreviewSrc && !latestDepthGrid && depthCanvasEl !== null && pts.length > 0;
      const cw = canSplat ? depthCanvasEl!.width : 0;
      const ch = canSplat ? depthCanvasEl!.height : 0;
      const ctx = canSplat ? depthCanvasEl!.getContext("2d") : null;
      const imgData = ctx ? ctx.createImageData(cw, ch) : null;
      if (imgData) {
        for (let i = 0; i < imgData.data.length; i += 4) {
          imgData.data[i] = 11;
          imgData.data[i + 1] = 15;
          imgData.data[i + 2] = 23;
          imgData.data[i + 3] = 255;
        }
      }

      // Without the board's range, the colours run over the points' own distances from the camera.
      let colorLo = boardRange?.[0] ?? Infinity;
      let colorHi = boardRange?.[1] ?? 0;
      if (!boardRange) {
        for (const p of pts) {
          if (!Array.isArray(p) || p.length < 3) continue;
          const r = Math.hypot(Number(p[0]), Number(p[1]), Number(p[2]));
          if (!Number.isFinite(r) || r <= 0) continue;
          colorLo = Math.min(colorLo, r);
          colorHi = Math.max(colorHi, r);
        }
        if (!(colorLo < colorHi)) [colorLo, colorHi] = [Math.max(0, colorHi - 0.5), colorHi + 0.5];
      }

      for (let i = 0; i < pts.length && count < MAX_DEPTH_PTS; i++) {
        const p = pts[i];
        if (!Array.isArray(p) || p.length < 3) continue;
        const x = Number(p[0]), y = Number(p[1]), z = Number(p[2]);
        if (!Number.isFinite(x) || !Number.isFinite(y) || !Number.isFinite(z)) continue;
        const b = count * 3;
        let fx = x, fy = y, fz = z;
        let rx = x, ry = y, rz = z;
        if (isDepthOptical) {
          const rt = rotateVecByQuat(depthMount.mountQuat, x, y, z);
          rx = rt[0] + depthMount.x;
          ry = rt[1] + depthMount.y;
          rz = rt[2] + depthMount.z;
          fx = poseKnown ? liveState.x + rx * cosH - ry * sinH : rx;
          fy = poseKnown ? liveState.y + rx * sinH + ry * cosH : FIELD_W * 0.5 + ry;
          fz = rz;
        } else if (isDepthField) {
          const dx = x - liveState.x;
          const dy = y - liveState.y;
          rx = dx * cosH + dy * sinH;
          ry = -dx * sinH + dy * cosH;
          rz = z;
        } else {
          // Robot-local FLU depth cloud (works immediately in Robot Space with zero AprilTags!)
          rx = x;
          ry = y;
          rz = z;
          fx = poseKnown ? liveState.x + rx * cosH - ry * sinH : rx;
          fy = poseKnown ? liveState.y + rx * sinH + ry * cosH : FIELD_W * 0.5 + ry;
          fz = rz;
        }
        stageDepthPos[b] = fx;
        stageDepthPos[b + 1] = fz;
        stageDepthPos[b + 2] = FIELD_W - fy;
        stageRobotDepthPos[b] = rx;
        stageRobotDepthPos[b + 1] = rz;
        stageRobotDepthPos[b + 2] = -ry;

        const dist = Math.hypot(rx, ry, rz);
        const li = depthColorAt(dist, colorLo, colorHi);
        const tr = turboLut[li]!, tg = turboLut[li + 1]!, tb = turboLut[li + 2]!;
        let cr = tr, cg = tg, cb = tb;
        if (p.length >= 6 && Number.isFinite(Number(p[3]))) {
          const rRaw = Number(p[3]), gRaw = Number(p[4]), bRaw = Number(p[5]);
          if (rRaw !== 0 || gRaw !== 0 || bRaw !== 0) {
            const sc = rRaw > 1 || gRaw > 1 || bRaw > 1 ? 1 / 255 : 1;
            cr = Math.max(0, Math.min(1, rRaw * sc));
            cg = Math.max(0, Math.min(1, gRaw * sc));
            cb = Math.max(0, Math.min(1, bRaw * sc));
          }
        }
        stageDepthCol[b] = cr;
        stageDepthCol[b + 1] = cg;
        stageDepthCol[b + 2] = cb;

        if (imgData && cw > 0 && ch > 0) {
          const az = Math.atan2(-ry, Math.max(0.05, Math.hypot(rx, ry))) / 0.8;
          const el = Math.atan2(rz - 0.5, Math.max(0.05, Math.hypot(rx, ry))) / 0.6;
          const u = Math.round((0.5 + az * 0.5) * (cw - 1));
          const v = Math.round((0.5 - el * 0.5) * (ch - 1));
          if (u >= 0 && u < cw && v >= 0 && v < ch) {
            const r8 = Math.round(tr * 255);
            const g8 = Math.round(tg * 255);
            const b8 = Math.round(tb * 255);
            for (let dy = -1; dy <= 1; dy++) {
              const py = v + dy;
              if (py < 0 || py >= ch) continue;
              for (let dx = -1; dx <= 1; dx++) {
                const px = u + dx;
                if (px < 0 || px >= cw) continue;
                const off = (py * cw + px) * 4;
                imgData.data[off] = r8;
                imgData.data[off + 1] = g8;
                imgData.data[off + 2] = b8;
                imgData.data[off + 3] = 255;
              }
            }
          }
        }
        count++;
      }

      if (ctx && imgData) ctx.putImageData(imgData, 0, 0);
    }
    depthPointCount = count;
    uploadDepthPointsFn?.(stageDepthPos, stageRobotDepthPos, stageDepthCol, count);
    markDirtyFn?.(false);
  }

  function clearLiveTracking() {
    const hadAnything = liveState.hasPose || liveState.detections.length > 0 || hasLivePose || detections.length > 0;
    liveState = { hasPose: false, x: 0, y: 0, headingDeg: null, detections: [], rxAtMs: 0, ambiguous: [] };
    cameraResults.clear();
    hasLivePose = false;
    poseRateHz = null;
    poseSource = null;
    poseImuFused = null;
    poseInlierTags = null;
    poseRmsPx = null;
    pose = { x: 0, y: 0, headingDeg: null, visibleTags: [] };
    robotInTagPose = null;
    detections = [];
    detectionsRead = false;
    if (hadAnything) markDirtyFn?.(true);
  }

  function ingestDetectionsSample(raw: unknown) {
    if (!raw || typeof raw !== "object") return;
    const sample = raw as Record<string, unknown>;
    if (sample.active === false) {
      activeGraphName = null;
      clearLiveTracking();
      return;
    }
    activeGraphName = typeof sample.graph === "string" && sample.graph ? sample.graph : null;
    const rateHz = typeof sample.rate_hz === "number" && Number.isFinite(sample.rate_hz) ? sample.rate_hz : null;
    const solved = { ...solveDetectionSample(sample, rigCams, tags, liveState), rateHz };
    cameraResults.take(sample, solved, performance.now(), (name) => matchRigCamera(name, rigCams)?.id ?? name);
    detectionsRead = true;
    showCameraResults();

    // Also consume optional `map` and `depth` payloads forwarded inside `detections` by HeliOS (`Eidos b4fc12c5`).
    if (sample.map && typeof sample.map === "object") ingestMapSample(sample.map);
    if (sample.depth && typeof sample.depth === "object") {
      depthHz = depthRateOf(sample);
      ingestDepthSample(sample.depth);
    }
    markDirtyFn?.(true);
  }

  /** Shows what all the cameras found last: the robot from one that places it, every camera's tags. */
  function showCameraResults() {
    const lead = cameraResults.lead((result) => result.hasPose);
    const results = cameraResults.all(lead);
    const solved = lead ?? results[0];
    if (!solved) return;
    poseRateHz = solved.rateHz;
    const nextRows = results.flatMap((result) => result.detections);

    if (coordSpace === "tag" && nextRows.length > 0 && !nextRows.some((r) => r.tagKey === focusedTagKey)) {
      focusedTagKey = nextRows[0]!.tagKey;
    }

    liveState = {
      hasPose: solved.hasPose,
      x: solved.x,
      y: solved.y,
      headingDeg: solved.headingDeg,
      detections: nextRows,
      rxAtMs: performance.now(),
      ambiguous: solved.hasPose ? [] : (results.find((result) => result.ambiguous.length > 0)?.ambiguous ?? []),
    };
    if (solved.hasPose) pushTrailPoint(solved.x, solved.y, 0.06);
    if (coordSpace === "tag") {
      const focusDet =
        nextRows.find((r) => r.tagKey === focusedTagKey && r.tagToRobotPos !== null) ??
        nextRows.find((r) => r.tagToRobotPos !== null);
      if (focusDet?.tagToRobotPos) {
        if (tagTrajKey !== focusDet.tagKey) {
          tagTrajKey = focusDet.tagKey;
          clearTagTrail();
        }
        pushTagTrailPoint(focusDet.tagToRobotPos[0], focusDet.tagToRobotPos[1], focusDet.tagToRobotPos[2]);
      }
    }
    hasLivePose = solved.hasPose;
    poseSource = solved.poseSource;
    poseImuFused = solved.poseImuFused;
    poseInlierTags = solved.poseInlierTags;
    poseRmsPx = solved.poseRmsPx;
    pose = {
      x: solved.x,
      y: solved.y,
      headingDeg: solved.headingDeg,
      visibleTags: [...new Set(nextRows.map((d) => d.tagKey))].sort((a, b) => a.localeCompare(b)),
    };
    // Rows with no distance sort last.
    detections = [...nextRows].sort((a, b) => (a.distM ?? Number.POSITIVE_INFINITY) - (b.distM ?? Number.POSITIVE_INFINITY));
  }

  let rebuildCamsFn: ((cams: RigCam[]) => void) | null = null;
  let rebuildRobotChassisFn: (() => void) | null = null;
  let applyCadPartsFn: (() => void) | null = null;

  const selectedTag = $derived(tags.find((t) => tagKeyOf(t) === selectedTagKey) ?? null);
  const selectedTagQuat = $derived(
    selectedTag ? rpyDegToWpiQuat(selectedTag.roll, selectedTag.pitch, selectedTag.yaw) : null,
  );
  const focusedTag = $derived(tags.find((t) => tagKeyOf(t) === focusedTagKey) ?? tags[0] ?? null);
  const visibleTagSet = $derived(new Set(pose.visibleTags));

  // Dynamic 3D scene hooks populated once Three.js initializes
  let applyFloorImageFn: ((url: string) => void) | null = null;
  let applyCustomGlbFn: ((buf: ArrayBuffer, name: string) => Promise<void>) | null = null;
  let rebuildTagsFn: ((list: TagDef[], invalidateKey?: TagKey) => void) | null = null;
  let syncTagTransformFn: ((tag: TagDef) => void) | null = null;
  let focusTagIn3DFn: ((key: TagKey) => void) | null = null;
  let reframeTagSpaceFn: (() => void) | null = null;
  let markDirtyFn: ((shadowDirty?: boolean) => void) | null = null;
  let syncActiveFn: (() => void) | null = null;
  let resizeThreeFn: (() => void) | null = null;

  function round2(v: number): number {
    return Math.round(v * 100) / 100;
  }

  function round1(v: number): number {
    return Math.round(v * 10) / 10;
  }

  function normDeg(deg: number): number {
    const n = ((((deg + 180) % 360) + 360) % 360) - 180;
    const r = round1(n);
    return r === -180 ? 180 : Object.is(r, -0) ? 0 : r;
  }

  function makeTagFamilyCanvas(family: TagFamily, id: number, cellPx = 24): HTMLCanvasElement {
    if (family === "36h11") return makeTag36h11Canvas(id, cellPx);
    const meta = TAG_FAMILIES.find((f) => f.id === family) ?? TAG_FAMILIES[0]!;
    const payload = meta.bits; // 4 for 16h5/aruco_4x4, 5 for 25h9/aruco_5x5, 6 for 36h10/aruco_6x6
    // Fiducial = payload + 2 (1-cell black border on each side) + 2 (1-cell white quiet zone on each side)
    // 16h5 / ArUco 4x4: 4x4 inner -> 6x6 fiducial (+ 1-cell white quiet zone = 8x8 canvas)
    // 25h9 / ArUco 5x5: 5x5 inner -> 7x7 fiducial (+ 1-cell white quiet zone = 9x9 canvas)
    // 36h10 / ArUco 6x6: 6x6 inner -> 8x8 fiducial (+ 1-cell white quiet zone = 10x10 canvas)
    const gridN = payload + 4;
    const canvas = document.createElement("canvas");
    canvas.width = gridN * cellPx;
    canvas.height = gridN * cellPx;
    const ctx = canvas.getContext("2d");
    if (!ctx) return canvas;

    // 1-cell crisp white quiet zone
    ctx.fillStyle = "#f8fafc";
    ctx.fillRect(0, 0, canvas.width, canvas.height);

    // 1-cell solid black fiducial border around the payload x payload inner grid
    ctx.fillStyle = "#0b0b0d";
    ctx.fillRect(cellPx, cellPx, (gridN - 2) * cellPx, (gridN - 2) * cellPx);

    const normId = Math.max(0, Math.round(Math.abs(id)));
    ctx.fillStyle = "#f8fafc";

    if (family === "16h5") {
      // Official AprilTag 16h5 16-bit payload (MSB top-left -> LSB bottom-right)
      const code = TAG16H5_CODES[normId % TAG16H5_CODES.length] ?? TAG16H5_CODES[0]!;
      for (let py = 0; py < 4; py++) {
        for (let px = 0; px < 4; px++) {
          const bitIdx = 15 - (py * 4 + px);
          if (((code >>> bitIdx) & 1) === 1) {
            ctx.fillRect((px + 2) * cellPx, (py + 2) * cellPx, cellPx, cellPx);
          }
        }
      }
      return canvas;
    }

    if (family === "25h9") {
      // Official AprilTag 25h9 25-bit payload (MSB top-left -> LSB bottom-right)
      const code = TAG25H9_CODES[normId % TAG25H9_CODES.length] ?? TAG25H9_CODES[0]!;
      for (let py = 0; py < 5; py++) {
        for (let px = 0; px < 5; px++) {
          const bitIdx = 24 - (py * 5 + px);
          if (((code >>> bitIdx) & 1) === 1) {
            ctx.fillRect((px + 2) * cellPx, (py + 2) * cellPx, cellPx, cellPx);
          }
        }
      }
      return canvas;
    }

    // Distinct deterministic high-contrast bit matrix for 36h10 & ArUco 4x4/5x5/6x6
    let seed = (0x811c9dc5 ^ Math.imul(normId + 1, 2654435761)) >>> 0;
    for (let i = 0; i < family.length; i++) {
      seed ^= family.charCodeAt(i);
      seed = Math.imul(seed, 0x01000193) >>> 0;
    }
    for (let py = 0; py < payload; py++) {
      for (let px = 0; px < payload; px++) {
        seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
        const isWhite = ((seed >>> 24) & 1) === 1;
        if (isWhite) {
          ctx.fillRect((px + 2) * cellPx, (py + 2) * cellPx, cellPx, cellPx);
        }
      }
    }
    return canvas;
  }

  // Interactive 3D Measurement / Tape-Measure Tool (`M` hotkey, `Esc` to exit, `Shift` for freehand)
  let measureMode = $state(false);
  let snapEnabled = $state(true);
  let shiftHeld = $state(false);
  const effectiveSnap = $derived(snapEnabled && !shiftHeld);
  let measurePendingA = $state<MeasureAnchor | null>(null);
  let measureHover = $state<MeasureAnchor | null>(null);
  let measurements = $state<MeasureEntry[]>([]);
  let projectedMeasureLabels = $state<ProjectedLabel[]>([]);
  /** The pointer position ("x,y", client px) the drawn hover chip was picked for, set on the frame that draws it: what
   *  the chip says is about that position, so a reader waits for its own position instead of for a time. */
  let projectedHoverFor = $state("");
  let nextMeasureId = 1;
  let syncMeasureLockedFn: (() => void) | null = null;
  let refreshMeasureHoverFn: (() => void) | null = null;

  function toggleMeasureMode() {
    measureMode = !measureMode;
    if (!measureMode) {
      measurePendingA = null;
      measureHover = null;
      shiftHeld = false;
    }
    markDirtyFn?.(false);
  }

  function toggleMeasureSnap() {
    snapEnabled = !snapEnabled;
    refreshMeasureHoverFn?.();
    markDirtyFn?.(false);
  }

  function deleteMeasurement(id: number) {
    measurements = measurements.filter((m) => m.id !== id);
    syncMeasureLockedFn?.();
    markDirtyFn?.(false);
  }

  function clearMeasurements() {
    measurements = [];
    measurePendingA = null;
    syncMeasureLockedFn?.();
    markDirtyFn?.(false);
  }

  function setWorkspaceMode(next: WorkspaceMode) {
    workspaceMode = next;
    if (next === "editor") {
      measureMode = false;
      measurePendingA = null;
      measureHover = null;
      if (camView === "cam0" || camView === "cam1") camView = "orbit";
      if (selectedTagKey !== null && !tags.some((t) => tagKeyOf(t) === selectedTagKey)) selectedTagKey = null;
    }
    markDirtyFn?.(true);
  }

  function setEnvironment(next: EnvironmentKind) {
    envKind = next;
    showFieldLayer = next === "frc2026";
    markDirtyFn?.(true);
  }

  function setCoordSpace(next: CoordSpace) {
    if (coordSpace !== next) {
      measurePendingA = null;
      measureHover = null;
      if (measurements.length > 0) {
        measurements = [];
        syncMeasureLockedFn?.();
      }
    }
    coordSpace = next;
    if (next === "tag") {
      if (!tags.some((t) => tagKeyOf(t) === focusedTagKey)) {
        focusedTagKey = pose.visibleTags[0] ?? selectedTagKey ?? (tags[0] ? tagKeyOf(tags[0]) : "36h11:1");
      }
    } else if (next === "pov") {
      if (!rigCams.some((c) => c.id === povCamId) && rigCams.length > 0) {
        povCamId = rigCams[0]!.id;
      }
    }
    markDirtyFn?.(true);
  }

  // Only real cameras (board or saved rig) are offered; with none there is no POV source.
  const povCamOptions = $derived(rigCams);

  const activePovCam = $derived.by(() => {
    return povCamOptions.find((c) => c.id === povCamId) ?? null;
  });

  const activePovBoardCam = $derived.by(() => {
    if (realCameras.length === 0) return null;
    const pov = activePovCam;
    if (!pov) return realCameras[0]!;
    return (
      realCameras.find(
        (c) =>
          c.id === pov.id ||
          styxIdOf(c) === pov.id ||
          cameraTitle(c) === pov.label,
      ) ?? realCameras[0]!
    );
  });

  // null until the camera's calibration is read; the POV overlay needs it.
  const activePovFovDeg = $derived.by((): number | null => {
    const id = activePovCam?.id ?? "";
    return camFovs[id] ?? null;
  });
  const activePovLens = $derived(camLenses[activePovCam?.id ?? ""] ?? null);

  $effect(() => {
    if (rigCams.length > 0 && !rigCams.some((c) => c.id === povCamId)) {
      povCamId = rigCams[0]!.id;
    }
  });

  // Load each camera's lens, once per board and set of cameras: `board.calibration.get` (HeliOS board.toml
  // `calibration.get`; width and height 0: the newest), answering `{camera, width, height, calibration, nominal,
  // nominal_from}`: the saved calibration, else the lens's nominal one (`nominal: true`). A camera with neither has no
  // view cone and keeps the current POV angle: none is guessed.
  $effect(() => {
    const bid = boardId;
    void realCameraKey;
    const list = untrack(() => realCameras);
    if (!bid || list.length === 0) return;
    let alive = true;
    void (async () => {
      const next: Record<string, Lens> = {};
      for (const cam of list) {
        const sid = styxIdOf(cam);
        if (sid.startsWith("topic:")) continue;
        try {
          const lens = lensFromAnswer(await call<unknown>("board.calibration.get", { id: bid, camera: sid, width: 0, height: 0 }));
          if (lens) {
            next[cam.id] = lens;
            next[sid] = lens;
          }
        } catch {
          // No calibration and no nominal lens: no view for this camera.
        }
      }
      if (alive) camLenses = next;
    })();
    return () => {
      alive = false;
    };
  });

  // Stream live 2D camera video when Camera POV is active with Overlay or Split mode (prefers zero-base64 MJPEG).
  $effect(() => {
    const wantVideo =
      active && workspaceMode === "live" && coordSpace === "pov" && povVideoMode !== "off";
    const cam = activePovBoardCam;
    const bid = boardId;
    if (!wantVideo || !cam || !bid) {
      povLiveSrc = null;
      povLiveFps = 0;
      return;
    }
    let alive = true;
    let stopFallback: (() => void) | null = null;
    void resolveMjpegUrl(bid, cam).then((mjpegUrl) => {
      if (!alive) return;
      if (mjpegUrl) {
        povLiveSrc = mjpegUrl;
        povLiveFps = 0;
        return;
      }
      stopFallback = startCameraStream(
        bid,
        cam,
        (u) => {
          if (u.src) povLiveSrc = u.src;
          povLiveFps = u.fps;
        },
        { intervalMs: 33 },
      );
    });
    return () => {
      alive = false;
      stopFallback?.();
    };
  });

  function selectTag(key: TagKey, focusCamera = false) {
    selectedTagKey = key;
    if (coordSpace === "tag") {
      focusedTagKey = key;
      reframeTagSpaceFn?.();
    }
    if (focusCamera) {
      focusTagIn3DFn?.(key);
    }
    markDirtyFn?.(false);
  }

  function updateTag(targetKey: TagKey, patch: Partial<TagDef>) {
    const existing = tags.find((t) => tagKeyOf(t) === targetKey);
    if (!existing) return;
    const nextFamily = patch.family !== undefined ? normalizeTagFamily(patch.family) : existing.family;
    const famMaxId = TAG_FAMILIES.find((f) => f.id === nextFamily)?.maxId ?? 586;
    const nextId = patch.id !== undefined ? Math.max(0, Math.min(famMaxId, Math.round(patch.id))) : existing.id;
    const nextKey = makeTagKey(nextFamily, nextId);
    // Uniqueness strictly by (family, id) — Tag #2 in 16h5 can coexist with Tag #2 in 36h11!
    if (nextKey !== targetKey && tags.some((t) => tagKeyOf(t) === nextKey)) {
      showNotice("err", `${tagFamilyLabel(nextFamily)} Tag #${nextId} already exists in this map.`);
      return;
    }
    const updated: TagDef = {
      id: nextId,
      family: nextFamily,
      x: patch.x !== undefined && Number.isFinite(patch.x) ? round2(patch.x) : existing.x,
      y: patch.y !== undefined && Number.isFinite(patch.y) ? round2(patch.y) : existing.y,
      z: patch.z !== undefined && Number.isFinite(patch.z) ? Math.max(0.05, round2(patch.z)) : existing.z,
      roll: patch.roll !== undefined && Number.isFinite(patch.roll) ? normDeg(patch.roll) : existing.roll,
      pitch: patch.pitch !== undefined && Number.isFinite(patch.pitch) ? normDeg(patch.pitch) : existing.pitch,
      yaw: patch.yaw !== undefined && Number.isFinite(patch.yaw) ? normDeg(patch.yaw) : existing.yaw,
    };
    if (
      updated.id === existing.id &&
      updated.family === existing.family &&
      updated.x === existing.x &&
      updated.y === existing.y &&
      updated.z === existing.z &&
      updated.roll === existing.roll &&
      updated.pitch === existing.pitch &&
      updated.yaw === existing.yaw
    ) {
      return;
    }
    pushUndo();
    tags = tags.map((t) => (tagKeyOf(t) === targetKey ? updated : t));
    if (nextKey !== targetKey) {
      if (selectedTagKey === targetKey) selectedTagKey = nextKey;
      if (focusedTagKey === targetKey) focusedTagKey = nextKey;
      rebuildTagsFn?.(tags, nextKey);
    } else {
      syncTagTransformFn?.(updated);
    }
    markDirtyFn?.(true);
  }

  function addNewTag() {
    pushUndo();
    const fam = newTagFamily;
    const famMaxId = TAG_FAMILIES.find((f) => f.id === fam)?.maxId ?? 586;
    const usedIdsInFam = new Set(tags.filter((t) => t.family === fam).map((t) => t.id));
    let nextId = 1;
    while (usedIdsInFam.has(nextId) && nextId < famMaxId) nextId++;
    if (usedIdsInFam.has(nextId)) {
      if (!usedIdsInFam.has(0)) {
        nextId = 0;
      } else {
        showNotice("err", `All IDs in ${tagFamilyLabel(fam)} are already in use.`);
        return;
      }
    }
    const created: TagDef = {
      id: nextId,
      family: fam,
      x: round2(FIELD_L / 2),
      y: round2(FIELD_W / 2),
      z: 1.35,
      roll: 0,
      pitch: 0,
      yaw: 180,
    };
    const createdKey = tagKeyOf(created);
    tags = [...tags, created];
    selectedTagKey = createdKey;
    rebuildTagsFn?.(tags, createdKey);
    if (workspaceMode === "editor") {
      focusTagIn3DFn?.(createdKey);
    }
    markDirtyFn?.(true);
    showNotice("ok", `Added ${tagFamilyLabel(created.family)} Tag #${created.id} at field center.`);
  }

  function deleteTag(targetKey: TagKey) {
    if (tags.length <= 1) {
      showNotice("info", "Map must retain at least one AprilTag.");
      return;
    }
    pushUndo();
    tags = tags.filter((t) => tagKeyOf(t) !== targetKey);
    const fallbackKey = tags[0] ? tagKeyOf(tags[0]) : null;
    if (selectedTagKey === targetKey) selectedTagKey = fallbackKey;
    if (focusedTagKey === targetKey) focusedTagKey = fallbackKey ?? "36h11:1";
    rebuildTagsFn?.(tags);
    markDirtyFn?.(true);
  }

  function exportTagJson() {
    const payload = {
      tagFamily: tags[0]?.family ?? "36h11",
      tags: tags.map((t) => {
        const q = rpyDegToWpiQuat(t.roll, t.pitch, t.yaw);
        return {
          ID: t.id,
          family: t.family,
          pose: {
            translation: {
              x: Number(t.x.toFixed(4)),
              y: Number(t.y.toFixed(4)),
              z: Number(t.z.toFixed(4)),
            },
            rotation: {
              quaternion: {
                W: Number(q.W.toFixed(6)),
                X: Number(q.X.toFixed(6)),
                Y: Number(q.Y.toFixed(6)),
                Z: Number(q.Z.toFixed(6)),
              },
            },
          },
        };
      }),
      field: {
        length: FIELD_L,
        width: FIELD_W,
      },
    };
    const blob = new Blob([JSON.stringify(payload, null, 2)], { type: "application/json" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = "apriltag-field-layout.json";
    document.body.appendChild(a);
    a.click();
    a.remove();
    URL.revokeObjectURL(url);
    showNotice("ok", `Exported WPILib AprilTagFieldLayout (${tags.length} tags with full 3-axis quaternions).`);
  }

  function makeProceduralFieldFloor(): HTMLCanvasElement {
    const c = document.createElement("canvas");
    c.width = 2048;
    c.height = 1024;
    const ctx = c.getContext("2d")!;
    // Authentic FRC 2026 REBUILT charcoal arena carpet
    ctx.fillStyle = "#2d323a";
    ctx.fillRect(0, 0, c.width, c.height);

    // Subtle woven carpet texture
    ctx.fillStyle = "rgba(255,255,255,0.032)";
    for (let y = 0; y < c.height; y += 6) {
      ctx.fillRect(0, y, c.width, 2);
    }
    ctx.fillStyle = "rgba(0,0,0,0.035)";
    for (let x = 0; x < c.width; x += 10) {
      ctx.fillRect(x, 0, 2, c.height);
    }

    const pxX = (xm: number) => (xm / FIELD_L) * c.width;
    const pxY = (ym: number) => (1 - ym / FIELD_W) * c.height;

    // 1-meter calibration grid
    ctx.strokeStyle = "rgba(226,232,240,0.075)";
    ctx.lineWidth = 2;
    for (let x = 0; x <= FIELD_L; x += 1) {
      const gx = pxX(x);
      ctx.beginPath();
      ctx.moveTo(gx, 0);
      ctx.lineTo(gx, c.height);
      ctx.stroke();
    }
    for (let y = 0; y <= FIELD_W; y += 1) {
      const gy = (y / FIELD_W) * c.height;
      ctx.beginPath();
      ctx.moveTo(0, gy);
      ctx.lineTo(c.width, gy);
      ctx.stroke();
    }

    // Blue & Red Alliance Zone tints (x <= 4.626 m Blue, x >= 11.915 m Red)
    const blueHubX = 4.6256;
    const redHubX = 11.9154;
    ctx.fillStyle = "rgba(37, 99, 235, 0.11)";
    ctx.fillRect(0, 0, pxX(blueHubX), c.height);
    ctx.fillStyle = "rgba(220, 38, 38, 0.11)";
    ctx.fillRect(pxX(redHubX), 0, c.width - pxX(redHubX), c.height);

    // Dark center spine line along Y = FIELD_W/2 (matches official REBUILT carpet)
    ctx.fillStyle = "rgba(11, 15, 22, 0.72)";
    ctx.fillRect(0, c.height * 0.5 - 7, c.width, 14);

    // Blue & Red alliance boundary tape lines (flanking the Bump/Hub axis)
    ctx.strokeStyle = "#3b82f6";
    ctx.lineWidth = 7;
    ctx.beginPath();
    ctx.moveTo(pxX(blueHubX - 0.62), 0);
    ctx.lineTo(pxX(blueHubX - 0.62), c.height);
    ctx.moveTo(pxX(blueHubX + 0.62), 0);
    ctx.lineTo(pxX(blueHubX + 0.62), c.height);
    ctx.stroke();

    ctx.strokeStyle = "#ef4444";
    ctx.lineWidth = 7;
    ctx.beginPath();
    ctx.moveTo(pxX(redHubX - 0.62), 0);
    ctx.lineTo(pxX(redHubX - 0.62), c.height);
    ctx.moveTo(pxX(redHubX + 0.62), 0);
    ctx.lineTo(pxX(redHubX + 0.62), c.height);
    ctx.stroke();

    // Vertical white center line & neutral-zone FUEL corral outline
    ctx.strokeStyle = "#e2e8f0";
    ctx.lineWidth = 6;
    ctx.beginPath();
    ctx.moveTo(c.width * 0.5, 0);
    ctx.lineTo(c.width * 0.5, c.height);
    ctx.stroke();

    ctx.strokeStyle = "rgba(250, 204, 21, 0.42)";
    ctx.lineWidth = 4;
    ctx.strokeRect(pxX(7.28), pxY(6.18), pxX(1.98), pxY(1.89) - pxY(6.18));

    // Blue & Red Hub floor footprints (1.21m x 1.21m)
    const drawRectM = (x0: number, y0: number, w: number, h: number, stroke: string, fill: string) => {
      const rx = pxX(x0);
      const ry = pxY(y0 + h);
      const rw = pxX(w);
      const rh = pxY(y0) - ry;
      ctx.fillStyle = fill;
      ctx.fillRect(rx, ry, rw, rh);
      ctx.strokeStyle = stroke;
      ctx.lineWidth = 5;
      ctx.strokeRect(rx, ry, rw, rh);
    };
    drawRectM(blueHubX - 0.605, 4.0346 - 0.605, 1.21, 1.21, "#60a5fa", "rgba(37, 99, 235, 0.22)");
    drawRectM(redHubX - 0.605, 4.0346 - 0.605, 1.21, 1.21, "#f87171", "rgba(220, 38, 38, 0.22)");

    // Blue & Red Depot floor corrals
    drawRectM(0.02, 5.45, 0.72, 1.12, "#3b82f6", "rgba(37, 99, 235, 0.16)");
    drawRectM(FIELD_L - 0.74, 1.50, 0.72, 1.12, "#ef4444", "rgba(220, 38, 38, 0.16)");

    // Alliance zone labels
    ctx.font = "800 44px Inter, system-ui, sans-serif";
    ctx.textAlign = "center";
    ctx.fillStyle = "rgba(96, 165, 250, 0.34)";
    ctx.fillText("BLUE ALLIANCE", pxX(2.25), c.height - 46);
    ctx.fillStyle = "rgba(248, 113, 113, 0.34)";
    ctx.fillText("RED ALLIANCE", pxX(FIELD_L - 2.25), c.height - 46);
    ctx.font = "700 30px Inter, system-ui, sans-serif";
    ctx.fillStyle = "rgba(226, 232, 240, 0.26)";
    ctx.fillText("FRC 2026 REBUILT", c.width * 0.5, 58);

    return c;
  }

  function handleFloorMapUpload(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    if (!file) return;
    const url = URL.createObjectURL(file);
    applyFloorImageFn?.(url);
    showNotice("ok", `Loaded custom floor map: ${file.name}`);
    input.value = "";
  }

  /** A robot's own CAD (STEP or GLB), chosen in the system's file dialog and made light in the background
   *  (RobotImport walks the person through up, forward and its cameras). */
  async function chooseRobotCad() {
    try {
      const answer = await call<{ chosen: boolean }>("robot_model.import");
      if (answer?.chosen) showAssets = false;
    } catch (e) {
      showNotice("err", `Robot CAD not opened: ${e instanceof Error ? e.message : String(e)}`);
    }
  }

  async function useBuiltInRobot() {
    try {
      await call("robot_model.clear");
    } catch (e) {
      showNotice("err", `Robot model not removed: ${e instanceof Error ? e.message : String(e)}`);
    }
  }

  async function handleGlbUpload(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    if (!file) return;
    try {
      const buf = await file.arrayBuffer();
      await applyCustomGlbFn?.(buf, file.name);
      showNotice("ok", `Loaded 3D field model: ${file.name}`);
    } catch (e) {
      showNotice("err", `GLB load failed: ${e instanceof Error ? e.message : String(e)}`);
    }
    input.value = "";
  }

  type RawTagEntry = {
    ID?: number;
    id?: number;
    family?: string;
    tagFamily?: string;
    pose?: {
      translation?: { x?: number; y?: number; z?: number };
      rotation?: {
        quaternion?: {
          W?: number;
          X?: number;
          Y?: number;
          Z?: number;
          w?: number;
          x?: number;
          y?: number;
          z?: number;
        };
      };
    };
    x?: number;
    y?: number;
    z?: number;
    roll?: number;
    pitch?: number;
    yaw?: number;
  };

  async function handleTagJsonUpload(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    if (!file) return;
    try {
      const raw = JSON.parse(await file.text()) as
        | { tags?: RawTagEntry[]; tagFamily?: string; family?: string; field?: { length?: number; width?: number } }
        | RawTagEntry[];
      const items: RawTagEntry[] = Array.isArray(raw) ? raw : raw.tags ?? [];
      const defaultFam = Array.isArray(raw) ? "36h11" : normalizeTagFamily(raw.tagFamily ?? raw.family);
      const parsed: TagDef[] = [];
      const seenKeys = new Set<TagKey>();
      for (const item of items) {
        const id = item.ID ?? item.id;
        if (typeof id !== "number" || !Number.isFinite(id)) continue;
        const family = normalizeTagFamily(item.family ?? item.tagFamily ?? defaultFam);
        const famMaxId = TAG_FAMILIES.find((f) => f.id === family)?.maxId ?? 586;
        const intId = Math.max(0, Math.min(famMaxId, Math.round(id)));
        const key = makeTagKey(family, intId);
        if (seenKeys.has(key)) continue;
        seenKeys.add(key);
        if (item.pose?.translation) {
          const { x = 0, y = 0, z = 1.2 } = item.pose.translation;
          const q = item.pose.rotation?.quaternion;
          let roll = 0;
          let pitch = 0;
          let yaw = 0;
          if (q) {
            const w = q.W ?? q.w ?? 1;
            const qx = q.X ?? q.x ?? 0;
            const qy = q.Y ?? q.y ?? 0;
            const qz = q.Z ?? q.z ?? 0;
            const rpy = wpiQuatToRpyDeg(w, qx, qy, qz);
            roll = rpy.roll;
            pitch = rpy.pitch;
            yaw = rpy.yaw;
          }
          parsed.push({
            id: intId,
            family,
            x: round2(x),
            y: round2(y),
            z: Math.max(0.05, round2(z)),
            roll,
            pitch,
            yaw,
          });
        } else if (typeof item.x === "number" && typeof item.y === "number") {
          parsed.push({
            id: intId,
            family,
            x: round2(item.x),
            y: round2(item.y),
            z: Math.max(0.05, round2(item.z ?? 1.2)),
            roll: normDeg(item.roll ?? 0),
            pitch: normDeg(item.pitch ?? 0),
            yaw: normDeg(item.yaw ?? 0),
          });
        }
      }
      if (parsed.length === 0) throw new Error("No valid AprilTag entries found in JSON.");
      pushUndo();
      tags = parsed;
      const firstKey = parsed[0] ? tagKeyOf(parsed[0]) : null;
      selectedTagKey = null;
      focusedTagKey = firstKey ?? "36h11:1";
      activeLayoutName = file.name.replace(/\.json$/i, "");
      rebuildTagsFn?.(parsed);
      markDirtyFn?.(true);
      showNotice("ok", `Imported ${parsed.length} AprilTags from ${file.name}.`);
    } catch (e) {
      showNotice("err", `Tag layout import error: ${e instanceof Error ? e.message : String(e)}`);
    }
    input.value = "";
  }

  $effect(() => {
    const bid = boardId;
    untrack(() => {
      clearLiveTracking();
      clearMapState();
      clearDepthState();
      clearTrail();
    });
    if (!bid) return;
    const offDet = followBoardTopic<unknown>(bid, "detections", (sample) => {
      ingestDetectionsSample(sample);
    });
    const offMap = followBoardTopic<unknown>(bid, "map", (sample) => {
      ingestMapSample(sample);
    });
    const offDepth = followBoardTopic<unknown>(bid, "depth", (sample) => {
      ingestDepthSample(sample);
    });
    let lookedAtMs = performance.now();
    const staleTimer = setInterval(() => {
      const now = performance.now();
      // Loading the 3D scene stops the page for seconds: the results that waited meanwhile come in after this.
      const stoodStillMs = now - lookedAtMs - STALE_LOOK_MS;
      lookedAtMs = now;
      if (stoodStillMs > STALE_LOOK_MS) {
        cameraResults.stoodStill(stoodStillMs);
        if (liveState.rxAtMs > 0) liveState.rxAtMs += stoodStillMs;
      }
      const dropped = cameraResults.drop(now, LIVE_STALE_MS);
      if (cameraResults.size > 0) {
        if (dropped) {
          showCameraResults();
          markDirtyFn?.(true);
        }
      } else if (dropped || (liveState.rxAtMs > 0 && now - liveState.rxAtMs > LIVE_STALE_MS)) {
        clearLiveTracking();
      }
      if (mapRxAtMs > 0 && now - mapRxAtMs > MAP_STALE_MS) {
        clearMapState();
      }
      if (depthRxAtMs > 0 && now - depthRxAtMs > LIVE_STALE_MS) {
        clearDepthState();
      }
    }, STALE_LOOK_MS);
    return () => {
      clearInterval(staleTimer);
      offDepth();
      offMap();
      offDet();
    };
  });

  $effect(() => {
    rebuildCamsFn?.(drawnCams);
  });

  $effect(() => {
    // Track shared chassis geometry & bumper prefs so Calibration & Localization share one exact robot model.
    void robotModel;
    void robotChassis.chassisL;
    void robotChassis.chassisW;
    void robotChassis.bumperH;
    void robotChassis.wheelbase;
    void robotChassis.bumperColor;
    void prefs.defaultTeam;
    rebuildRobotChassisFn?.();
  });

  // Keep-alive pause/resume when hidden (`active = false`) and demand-driven repaint on UI state changes.
  $effect(() => {
    const isAct = active;
    syncActiveFn?.();
    if (isAct) {
      requestAnimationFrame(() => {
        resizeThreeFn?.();
        markDirtyFn?.(false);
      });
    }
  });

  $effect(() => {
    void prefs.quality3d;
    void prefs.showFrustums;
    void coordSpace;
    void workspaceMode;
    void focusedTagKey;
    void selectedTagKey;
    void camView;
    void isolatedCamId;
    void showFieldLayer;
    void envKind;
    void povCamId;
    void povVideoMode;
    void povLiveSrc;
    void showMapLayer;
    void showDepthLayer;
    void showTrajLayer;
    void gizmoMode;
    markDirtyFn?.(true);
  });

  onMount(() => {
    let gone = false;
    let teardown = () => {};

    const onKeyDown = (ev: KeyboardEvent) => {
      if (!active || showAssets) return;
      if (ev.key === "Shift" && measureMode && !shiftHeld) {
        shiftHeld = true;
        refreshMeasureHoverFn?.();
        return;
      }
      const target = ev.target as HTMLElement | null;
      const inInput =
        target && (target.tagName === "INPUT" || target.tagName === "TEXTAREA" || target.tagName === "SELECT");

      if (!inInput && !ev.metaKey && !ev.ctrlKey && !ev.altKey) {
        if (workspaceMode === "live" && (ev.key === "m" || ev.key === "M")) {
          ev.preventDefault();
          toggleMeasureMode();
          return;
        }
        if (ev.key === "Escape" && (measurePendingA || measureMode)) {
          ev.preventDefault();
          if (measurePendingA) {
            measurePendingA = null;
          } else {
            measureMode = false;
            measureHover = null;
            shiftHeld = false;
          }
          markDirtyFn?.(false);
          return;
        }
        if (ev.key === "Escape" && selectedTagKey !== null) {
          ev.preventDefault();
          selectedTagKey = null;
          markDirtyFn?.(false);
          return;
        }
      }

      if (workspaceMode !== "editor") return;

      if (ev.metaKey || ev.ctrlKey) {
        if (inInput) return;
        const k = ev.key.toLowerCase();
        if (k === "z") {
          ev.preventDefault();
          if (ev.shiftKey) redo();
          else undo();
          return;
        }
        if (k === "y") {
          ev.preventDefault();
          redo();
          return;
        }
        return;
      }

      if (ev.altKey || inInput) return;
      if (ev.key === "t" || ev.key === "T") {
        gizmoMode = "translate";
        markDirtyFn?.(false);
      } else if (ev.key === "r" || ev.key === "R") {
        gizmoMode = "rotate";
        markDirtyFn?.(false);
      }
    };
    const onKeyUp = (ev: KeyboardEvent) => {
      if (ev.key === "Shift" && shiftHeld) {
        shiftHeld = false;
        if (measureMode) refreshMeasureHoverFn?.();
      }
    };
    const onWindowBlur = () => {
      if (shiftHeld) {
        shiftHeld = false;
        if (measureMode) refreshMeasureHoverFn?.();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    window.addEventListener("keyup", onKeyUp);
    window.addEventListener("blur", onWindowBlur);

    void (async () => {
      try {
        const THREE = await loadThree();
        const { OrbitControls } = await loadOrbitControls();
        const { TransformControls } = await loadTransformControls();
        const { GLTFLoader } = await loadGltfLoader();
        const {
          createStudioLighting,
          createRobotModelMesh,
          createStudioRobotMesh,
          disposeStudioObject,
          loadFrc2026RebuiltFieldMesh,
          loadRazeCameraMesh,
          loadSystemcoreMesh,
        } = await loadStudioScene();
        if (gone || !hostEl) return;

        const renderer = new THREE.WebGLRenderer({
          antialias: prefs.quality3d !== "low",
          alpha: true,
          powerPreference: "high-performance",
        });
        const gl = renderer.getContext();
        const glRenderer = String(gl?.getParameter(gl.RENDERER) ?? "");
        const isSoftGl = /swiftshader|llvmpipe|software|mesa offscreen/i.test(glRenderer);
        const effQuality = isSoftGl ? "low" : prefs.quality3d;
        // Cap DPR at 1.5 (1 on software WebGL) and disable automatic per-frame shadow re-renders for silky 60 FPS
        renderer.setPixelRatio(Math.min(isSoftGl ? 1 : 1.5, window.devicePixelRatio || 1));
        renderer.shadowMap.autoUpdate = false;
        renderer.shadowMap.needsUpdate = true;
        hostEl.appendChild(renderer.domElement);

        const scene = new THREE.Scene();

        const studio = createStudioLighting(scene, renderer, {
          scale: 10,
          groundY: 0,
          center: [FIELD_L * 0.5, 0, FIELD_W * 0.5],
          quality: effQuality,
          exposure: 1.08,
          envIntensity: 0.9,
          showGround: false, // Shown only in Robot Space & Tag Space (Field Space uses arena carpet)
          groundSize: 18,
          shadowExtent: 10.5,
          shadowMapSize: isSoftGl ? 512 : 1024,
          shadowOpacity: 0.38,
          gridOpacity: 0.36,
          maxPixelRatio: isSoftGl ? 1 : 1.5,
        });

        const camera = new THREE.PerspectiveCamera(46, 1, 0.06, 95);
        camera.position.set(FIELD_L * 0.44, 10.2, FIELD_W + 6.4);

        const controls = new OrbitControls(camera, renderer.domElement);
        controls.enableDamping = true;
        controls.dampingFactor = 0.08;
        controls.target.set(FIELD_L * 0.48, 0.3, FIELD_W * 0.5);
        controls.minDistance = 0.6;
        controls.maxDistance = 24.0;
        controls.maxPolarAngle = Math.PI * 0.495;

        // Pure plain-JS dirty/damping/focus-lerp state (ZERO Svelte reactive writes during orbit!)
        let needsRender = true;
        let shadowDirty = true;
        let isOrbiting = false;
        let dampingActive = false;
        let focusAnimActive = false;
        let focusMoveCam = false;
        let ringPulseUntil = 0;
        let raf = 0;
        let inView = true;
        let lastRenderMs = 0;
        let lastStepMs = performance.now();
        let scheduleLoop = () => {};
        const focusTargetGoal = new THREE.Vector3();
        const focusCamGoal = new THREE.Vector3();
        const prevCamPos = new THREE.Vector3();
        const prevTarget = new THREE.Vector3();
        const markDirty = (updateShadow = false) => {
          needsRender = true;
          if (updateShadow) shadowDirty = true;
          scheduleLoop();
        };
        markDirtyFn = markDirty;

        controls.addEventListener("start", () => {
          isOrbiting = true;
          focusAnimActive = false;
          dampingActive = true;
          needsRender = true;
          scheduleLoop();
        });
        controls.addEventListener("change", () => {
          dampingActive = true;
          needsRender = true;
          scheduleLoop();
        });
        controls.addEventListener("end", () => {
          isOrbiting = false;
          dampingActive = true;
          needsRender = true;
          scheduleLoop();
        });

        // Crisp Local RGB Origin Axes (visible in Robot Space & Tag Space at strict (0, 0, 0))
        const originAxes = new THREE.AxesHelper(0.95);
        originAxes.position.set(0, 0.012, 0);
        originAxes.visible = false;
        scene.add(originAxes);

        // Concentric metric distance rings (1 m, 2 m, 3 m, 5 m) for Empty 3D Space (Live Mapping)
        const emptySpaceRings = new THREE.Group();
        emptySpaceRings.position.set(0, 0.008, 0);
        for (const r of [1.0, 2.0, 3.0, 5.0]) {
          const segs = 72;
          const pts: number[] = [];
          for (let i = 0; i <= segs; i++) {
            const a = (i / segs) * Math.PI * 2;
            pts.push(Math.cos(a) * r, 0, Math.sin(a) * r);
          }
          const rg = new THREE.BufferGeometry();
          rg.setAttribute("position", new THREE.BufferAttribute(new Float32Array(pts), 3));
          const rm = new THREE.LineBasicMaterial({
            color: r === 1.0 ? 0xe5484d : 0x64748b,
            transparent: true,
            opacity: r === 1.0 ? 0.52 : 0.26,
          });
          emptySpaceRings.add(new THREE.Line(rg, rm));
        }
        emptySpaceRings.visible = false;
        scene.add(emptySpaceRings);

        // World Root transforms smoothly across Field Space, Robot Space, and Tag Space
        const worldRoot = new THREE.Group();
        scene.add(worldRoot);

        // Dedicated Field Group (STRICTLY hidden in Robot Space & Tag Space!)
        const fieldGroup = new THREE.Group();
        worldRoot.add(fieldGroup);

        // Procedural FRC Field Floor Map
        const floorTex = new THREE.CanvasTexture(makeProceduralFieldFloor());
        floorTex.colorSpace = THREE.SRGBColorSpace;
        floorTex.anisotropy = 4;
        // Matte, and only half the room's reflection: at full it lit the carpet from every side, so it read as pale
        // plastic and the key light's shading and shadows washed out.
        const carpetMat = new THREE.MeshStandardMaterial({ map: floorTex, roughness: 0.95, metalness: 0, envMapIntensity: 0.5 });
        const lowCarpetMat = new THREE.MeshBasicMaterial({ color: 0x2b323e });
        const carpet = new THREE.Mesh(
          new THREE.PlaneGeometry(FIELD_L, FIELD_W),
          carpetMat as InstanceType<typeof THREE.Material>,
        );
        carpet.rotation.x = -Math.PI / 2;
        carpet.position.set(FIELD_L / 2, 0, FIELD_W / 2);
        carpet.receiveShadow = true;
        fieldGroup.add(carpet);

        // Official FIRST FRC 2026 REBUILT™ Block-CAD Arena (`/models/frc2026-rebuilt.glb`, 12 draw calls, cached)
        const officialFieldCadGroup = new THREE.Group();
        fieldGroup.add(officialFieldCadGroup);

        // Custom Field GLB group (child of fieldGroup so it also hides in Robot/Tag spaces)
        const customFieldGroup = new THREE.Group();
        fieldGroup.add(customFieldGroup);
        applyCustomGlbFn = async (buf: ArrayBuffer) => {
          while (customFieldGroup.children.length > 0) {
            const old = customFieldGroup.children[0]!;
            customFieldGroup.remove(old);
            disposeStudioObject(old);
          }
          const loader = new GLTFLoader();
          const gltf = await loader.parseAsync(buf, "");
          customFieldGroup.add(gltf.scene);
          officialFieldCadGroup.visible = false;
          markDirty(true);
        };

        void loadFrc2026RebuiltFieldMesh().then((cadMesh) => {
          if (gone || !cadMesh) return;
          officialFieldCadGroup.add(cadMesh);
          if (customFieldGroup.children.length > 0) officialFieldCadGroup.visible = false;
          markDirty(true);
        });

        // Center Neutral Zone & Depot Yellow FUEL Balls (0.150 m diameter spheres in ONE InstancedMesh draw call!)
        const fuelPositions: [number, number, number][] = [];
        // Neutral Zone rectangular grid centered at (FIELD_L/2, FIELD_W/2)
        for (let ix = 0; ix < 10; ix++) {
          for (let iy = 0; iy < 16; iy++) {
            const fx = 7.46 + ix * 0.18;
            const fy = 2.68 + iy * 0.18;
            fuelPositions.push([fx, 0.075, FIELD_W - fy]);
          }
        }
        // Blue Depot 24 FUEL balls (4 x 6)
        for (let ix = 0; ix < 4; ix++) {
          for (let iy = 0; iy < 6; iy++) {
            fuelPositions.push([0.13 + ix * 0.16, 0.075, FIELD_W - (5.60 + iy * 0.16)]);
          }
        }
        // Red Depot 24 FUEL balls (4 x 6)
        for (let ix = 0; ix < 4; ix++) {
          for (let iy = 0; iy < 6; iy++) {
            fuelPositions.push([FIELD_L - 0.13 - ix * 0.16, 0.075, FIELD_W - (1.65 + iy * 0.16)]);
          }
        }
        const fuelGeo = new THREE.SphereGeometry(0.075, 10, 8);
        const fuelMat = new THREE.MeshStandardMaterial({
          color: 0xfacc15,
          roughness: 0.42,
          metalness: 0.04,
        });
        const fuelMesh = new THREE.InstancedMesh(fuelGeo, fuelMat, fuelPositions.length);
        const dummy = new THREE.Object3D();
        for (let i = 0; i < fuelPositions.length; i++) {
          const [px, py, pz] = fuelPositions[i]!;
          dummy.position.set(px, py, pz);
          dummy.updateMatrix();
          fuelMesh.setMatrixAt(i, dummy.matrix);
        }
        fuelMesh.instanceMatrix.needsUpdate = true;
        fuelMesh.receiveShadow = true;
        fieldGroup.add(fuelMesh);

        // The arena floor around the field, fading out at its edges, so the field stands on a floor and not in a void.
        // Unlit (one texture read a pixel): it adds no light or shadow work over the pixels it covers.
        const makeApronTex = () => {
          const c = document.createElement("canvas");
          c.width = 256;
          c.height = 256;
          const ctx = c.getContext("2d")!;
          const g = ctx.createRadialGradient(128, 128, 0, 128, 128, 128);
          g.addColorStop(0, "rgba(46, 51, 60, 0.92)");
          g.addColorStop(0.55, "rgba(46, 51, 60, 0.78)");
          g.addColorStop(1, "rgba(46, 51, 60, 0)");
          ctx.fillStyle = g;
          ctx.fillRect(0, 0, 256, 256);
          const t = new THREE.CanvasTexture(c);
          t.colorSpace = THREE.SRGBColorSpace;
          return t;
        };
        const apron = new THREE.Mesh(
          new THREE.PlaneGeometry(FIELD_L + 18, FIELD_W + 16),
          new THREE.MeshBasicMaterial({ map: makeApronTex(), transparent: true, depthWrite: false }),
        );
        apron.rotation.x = -Math.PI / 2;
        apron.position.set(FIELD_L / 2, -0.012, FIELD_W / 2);
        apron.renderOrder = -1;
        fieldGroup.add(apron);

        // Field Space is lit as an arena: one warm overhead key that casts the shadows, the room's fill turned down so
        // the field keeps its shading. Robot Space and Tag Space keep the studio's own levels. Low keeps the studio's
        // low rig (no shadows, no room light) either way.
        let litAsArena = false;
        const applyLook = (onField: boolean) => {
          litAsArena = onField;
          const q = prefs.quality3d;
          studio.setQuality(q);
          const key = studio.keyLight;
          // High gets a 2048 shadow map: drawn only when something moves (at most ~18 a second), read once a pixel.
          const mapSize = q === "high" ? 2048 : 1024;
          if (key.shadow.mapSize.x !== mapSize) {
            key.shadow.mapSize.set(mapSize, mapSize);
            key.shadow.map?.dispose();
            key.shadow.map = null;
          }
          key.color.setHex(onField && q !== "low" ? 0xfff2e0 : 0xffffff);
          if (!onField || q === "low") return;
          scene.environmentIntensity = 0.55;
          studio.hemiLight.intensity = 0.3;
          key.intensity = q === "high" ? 3.3 : 3.1;
          studio.fillLight.intensity = 0.36;
          studio.rimLight.intensity = 0.55;
          renderer.toneMappingExposure = 1.0;
        };

        const applyQuality = (q: Quality3D) => {
          applyLook(litAsArena);
          carpet.material = q === "low" ? lowCarpetMat : carpetMat;
          markDirty(true);
        };
        applyQuality(prefs.quality3d);

        applyFloorImageFn = (url: string) => {
          const loader = new THREE.TextureLoader();
          loader.load(url, (tex) => {
            tex.colorSpace = THREE.SRGBColorSpace;
            tex.anisotropy = 4;
            carpetMat.map?.dispose();
            carpetMat.map = tex;
            carpetMat.needsUpdate = true;
            URL.revokeObjectURL(url);
            markDirty(false);
          });
        };

        // Floating AprilTags oriented with local +X as the front normal (exact WPILib convention)
        // Keyed uniquely by `${family}:${id}` so e.g. 16h5:#2 and 36h11:#2 coexist cleanly!
        const tagsGroup = new THREE.Group();
        worldRoot.add(tagsGroup);
        const tagTexCache = new Map<TagKey, InstanceType<typeof THREE.CanvasTexture>>();
        const tagPlateMatCache = new Map<TagKey, InstanceType<typeof THREE.MeshBasicMaterial>>();
        const badgeTexCache = new Map<TagKey, InstanceType<typeof THREE.CanvasTexture>>();
        const badgeMatCache = new Map<TagKey, InstanceType<typeof THREE.SpriteMaterial>>();
        const tagPickables: InstanceType<typeof THREE.Object3D>[] = [];
        const tagMeta = new Map<
          TagKey,
          {
            key: TagKey;
            def: TagDef;
            node: InstanceType<typeof THREE.Group>;
            plate: InstanceType<typeof THREE.Mesh>;
            pos: InstanceType<typeof THREE.Vector3>;
            frame: InstanceType<typeof THREE.LineSegments>;
            selFrame: InstanceType<typeof THREE.LineSegments>;
            localAxes: InstanceType<typeof THREE.AxesHelper>;
            badge: InstanceType<typeof THREE.Sprite>;
          }
        >();

        const plateGeo = new THREE.PlaneGeometry(0.22, 0.22);
        const backGeo = new THREE.BoxGeometry(0.018, 0.245, 0.245);
        const bezelGeo = new THREE.EdgesGeometry(new THREE.BoxGeometry(0.022, 0.252, 0.252));
        const backMat = new THREE.MeshStandardMaterial({ color: 0x111827, roughness: 0.4, metalness: 0.72 });
        const bezelMat = new THREE.LineBasicMaterial({ color: 0x94a3b8, transparent: true, opacity: 0.5 });
        const hiFrameGeo = new THREE.EdgesGeometry(new THREE.BoxGeometry(0.045, 0.295, 0.295));
        const selFrameGeo = new THREE.EdgesGeometry(new THREE.BoxGeometry(0.065, 0.355, 0.355));
        const selFrameMat = new THREE.LineBasicMaterial({ color: 0xe5484d, transparent: true, opacity: 1 });

        // Crisp animated highlight ring around the selected AprilTag
        const focusRingGroup = new THREE.Group();
        const innerRingGeo = new THREE.RingGeometry(0.18, 0.205, 48);
        innerRingGeo.rotateY(Math.PI / 2);
        const innerRingMat = new THREE.MeshBasicMaterial({
          color: 0xe5484d,
          transparent: true,
          opacity: 0.92,
          side: THREE.DoubleSide,
          depthWrite: false,
        });
        const innerRingMesh = new THREE.Mesh(innerRingGeo, innerRingMat);
        innerRingMesh.position.x = 0.016;

        const outerRingGeo = new THREE.RingGeometry(0.22, 0.242, 48);
        outerRingGeo.rotateY(Math.PI / 2);
        const outerRingMat = new THREE.MeshBasicMaterial({
          color: 0xff7b80,
          transparent: true,
          opacity: 0.55,
          side: THREE.DoubleSide,
          depthWrite: false,
        });
        const outerRingMesh = new THREE.Mesh(outerRingGeo, outerRingMat);
        outerRingMesh.position.x = 0.018;
        focusRingGroup.add(innerRingMesh, outerRingMesh);
        focusRingGroup.visible = false;
        worldRoot.add(focusRingGroup);

        const invalidateTagVisual = (key: TagKey) => {
          const oldMat = tagPlateMatCache.get(key);
          if (oldMat) {
            oldMat.dispose();
            tagPlateMatCache.delete(key);
          }
          const oldTex = tagTexCache.get(key);
          if (oldTex) {
            oldTex.dispose();
            tagTexCache.delete(key);
          }
        };

        const getTagPlateMat = (family: TagFamily, id: number) => {
          const key = makeTagKey(family, id);
          let mat = tagPlateMatCache.get(key);
          if (mat) return mat;
          const tex = new THREE.CanvasTexture(makeTagFamilyCanvas(family, id, 24));
          tex.magFilter = THREE.NearestFilter;
          tex.minFilter = THREE.NearestFilter;
          tex.generateMipmaps = false;
          tex.colorSpace = THREE.SRGBColorSpace;
          tex.needsUpdate = true;
          tagTexCache.set(key, tex);
          mat = new THREE.MeshBasicMaterial({ map: tex });
          tagPlateMatCache.set(key, mat);
          return mat;
        };

        const getTagBadgeMat = (family: TagFamily, id: number) => {
          const key = makeTagKey(family, id);
          let mat = badgeMatCache.get(key);
          if (mat) return mat;
          const c = document.createElement("canvas");
          const isDefaultFam = family === "36h11";
          c.width = isDefaultFam ? 128 : 176;
          c.height = 56;
          const ctx = c.getContext("2d")!;
          ctx.fillStyle = isDefaultFam ? "rgba(16, 185, 129, 0.94)" : "rgba(56, 189, 248, 0.94)";
          ctx.beginPath();
          ctx.roundRect(4, 4, c.width - 8, 48, 12);
          ctx.fill();
          ctx.fillStyle = "#042014";
          ctx.font = isDefaultFam ? "700 26px ui-monospace, monospace" : "700 21px ui-monospace, monospace";
          ctx.textAlign = "center";
          ctx.textBaseline = "middle";
          const label = isDefaultFam ? `TAG ${id}` : `${tagFamilyLabel(family)} #${id}`;
          ctx.fillText(label, c.width / 2, 29);
          const tex = new THREE.CanvasTexture(c);
          tex.colorSpace = THREE.SRGBColorSpace;
          badgeTexCache.set(key, tex);
          mat = new THREE.SpriteMaterial({ map: tex, transparent: true, depthTest: false });
          badgeMatCache.set(key, mat);
          return mat;
        };

        const applyTagOrientation = (node: InstanceType<typeof THREE.Group>, t: TagDef) => {
          const q = rpyDegToWpiQuat(t.roll, t.pitch, t.yaw);
          node.quaternion.set(q.X, q.Z, -q.Y, q.W);
        };

        // TransformControls 3D Gizmo for Tag Map Editor (Translate + Full 3-Axis Rotate)
        // Mutates ONLY plain JS during drag; commits to Svelte `$state` once on drag finish!
        const transformControls = new TransformControls(camera, renderer.domElement);
        transformControls.size = 0.85;
        transformControls.space = "world";
        const gizmoHelper = transformControls.getHelper();
        scene.add(gizmoHelper);

        let gizmoDragging = false;
        let gizmoDragEndedAt = 0;
        let dragStartSnapshot: HistorySnapshot | null = null;
        let dragChanged = false;
        let pendingDragKey: TagKey | null = null;
        let pendingDragDef: TagDef | null = null;

        transformControls.addEventListener("dragging-changed", (ev) => {
          const dragging = Boolean(ev.value);
          gizmoDragging = dragging;
          controls.enabled = !dragging;
          if (dragging) {
            focusAnimActive = false;
            dragStartSnapshot = captureSnapshot();
            dragChanged = false;
            pendingDragKey = null;
            pendingDragDef = null;
          } else {
            gizmoDragEndedAt = performance.now();
            if (dragChanged && pendingDragKey && pendingDragDef) {
              const committedKey = pendingDragKey;
              const committedDef = pendingDragDef;
              if (dragStartSnapshot) pushUndo(dragStartSnapshot);
              tags = tags.map((t) => (tagKeyOf(t) === committedKey ? committedDef : t));
            }
            dragStartSnapshot = null;
            dragChanged = false;
            pendingDragKey = null;
            pendingDragDef = null;
          }
          markDirty(true);
        });

        transformControls.addEventListener("objectChange", () => {
          if (workspaceMode !== "editor" || !transformControls.object) return;
          const obj = transformControls.object;
          const tkey = obj.userData?.tagKey as TagKey | undefined;
          if (!tkey) return;
          const meta = tagMeta.get(tkey);
          if (!meta) return;

          // Keep tags above floor
          if (obj.position.y < 0.05) obj.position.y = 0.05;

          const newX = round2(obj.position.x);
          const newY = round2(FIELD_W - obj.position.z);
          const newZ = round2(obj.position.y);
          // Full 3-axis quaternion -> WPILib Roll/Pitch/Yaw (deg)
          const q = obj.quaternion;
          const { roll, pitch, yaw } = wpiQuatToRpyDeg(q.w, q.x, -q.z, q.y);

          const updated: TagDef = {
            id: meta.def.id,
            family: meta.def.family,
            x: newX,
            y: newY,
            z: newZ,
            roll,
            pitch,
            yaw,
          };
          meta.def = updated;
          meta.pos.copy(obj.position);
          dragChanged = true;
          pendingDragKey = tkey;
          pendingDragDef = updated;
          markDirty(true);
        });

        const buildTags = (list: TagDef[], invalidateKey?: TagKey) => {
          transformControls.detach();
          if (invalidateKey) {
            invalidateTagVisual(invalidateKey);
          }
          // Dispose per-tag highlight materials & local axes while retaining cached textures/geometries
          for (const meta of tagMeta.values()) {
            (meta.frame.material as InstanceType<typeof THREE.Material>).dispose();
            meta.localAxes.dispose();
          }
          while (tagsGroup.children.length > 0) tagsGroup.remove(tagsGroup.children[0]!);
          tagPickables.length = 0;
          tagMeta.clear();
          list.forEach((t) => {
            const key = tagKeyOf(t);
            const zWorld = FIELD_W - t.y;
            const tagNode = new THREE.Group();
            tagNode.userData = { tagKey: key, tagId: t.id, family: t.family };
            tagNode.position.set(t.x, t.z, zWorld);
            applyTagOrientation(tagNode, t);

            const plate = new THREE.Mesh(plateGeo, getTagPlateMat(t.family, t.id));
            plate.rotation.y = Math.PI / 2;
            plate.position.x = 0.01;
            plate.userData = { tagKey: key, tagId: t.id, family: t.family };

            const backing = new THREE.Mesh(backGeo, backMat);
            backing.castShadow = true;
            backing.userData = { tagKey: key, tagId: t.id, family: t.family };

            const bezel = new THREE.LineSegments(bezelGeo, bezelMat);

            const hiFrame = new THREE.LineSegments(
              hiFrameGeo,
              new THREE.LineBasicMaterial({ color: 0x10b981, transparent: true, opacity: 0.95 }),
            );
            hiFrame.visible = false;

            const selFrame = new THREE.LineSegments(selFrameGeo, selFrameMat);
            selFrame.visible = false;

            const localAxes = new THREE.AxesHelper(0.45);
            localAxes.visible = false;

            const badge = new THREE.Sprite(getTagBadgeMat(t.family, t.id));
            badge.position.set(0, 0.28, 0);
            badge.scale.set(t.family === "36h11" ? 0.42 : 0.56, 0.18, 1);
            badge.visible = false;

            tagNode.add(backing, bezel, plate, hiFrame, selFrame, localAxes, badge);
            tagsGroup.add(tagNode);
            tagPickables.push(plate, backing);
            tagMeta.set(key, {
              key,
              def: { ...t },
              node: tagNode,
              plate,
              pos: new THREE.Vector3(t.x, t.z, zWorld),
              frame: hiFrame,
              selFrame,
              localAxes,
              badge,
            });
          });
          ringPulseUntil = performance.now() + 2200;
          markDirty(true);
        };
        buildTags(tags);
        rebuildTagsFn = buildTags;

        // Dynamic live AprilTag meshes in Robot Space (robot fixed at (0,0,0) facing +X; each live
        // detection moves freely at its exact T_robot_tag = T_robot_cam * T_cam_tag!) and a dedicated
        // Tag Space origin tag at (0,0,0) facing +X so Tag Space works even without a field map.
        const liveRobotTagsGroup = new THREE.Group();
        liveRobotTagsGroup.visible = false;
        scene.add(liveRobotTagsGroup);
        const liveRobotTagNodes = new Map<
          TagKey,
          {
            node: InstanceType<typeof THREE.Group>;
            frame: InstanceType<typeof THREE.LineSegments>;
            badge: InstanceType<typeof THREE.Sprite>;
          }
        >();
        const ensureLiveRobotTag = (family: TagFamily, id: number, key: TagKey) => {
          const hit = liveRobotTagNodes.get(key);
          if (hit) return hit;
          const node = new THREE.Group();
          const plate = new THREE.Mesh(plateGeo, getTagPlateMat(family, id));
          plate.rotation.y = Math.PI / 2;
          plate.position.x = 0.01;
          const backing = new THREE.Mesh(backGeo, backMat);
          const bezel = new THREE.LineSegments(bezelGeo, bezelMat);
          const frame = new THREE.LineSegments(
            hiFrameGeo,
            new THREE.LineBasicMaterial({ color: 0x06b6d4, transparent: true, opacity: 0.95 }),
          );
          const badge = new THREE.Sprite(getTagBadgeMat(family, id));
          badge.position.set(0, 0.28, 0);
          badge.scale.set(family === "36h11" ? 0.42 : 0.56, 0.18, 1);
          const tagAxes = new THREE.AxesHelper(0.22);
          node.add(backing, bezel, plate, frame, tagAxes, badge);
          liveRobotTagsGroup.add(node);
          const entry = { node, frame, badge };
          liveRobotTagNodes.set(key, entry);
          return entry;
        };

        const liveFocusTagNode = new THREE.Group();
        const liveFocusPlate = new THREE.Mesh(plateGeo, getTagPlateMat("36h11", 1));
        liveFocusPlate.rotation.y = Math.PI / 2;
        liveFocusPlate.position.x = 0.01;
        const liveFocusBacking = new THREE.Mesh(backGeo, backMat);
        const liveFocusBezel = new THREE.LineSegments(bezelGeo, bezelMat);
        const liveFocusFrame = new THREE.LineSegments(
          hiFrameGeo,
          new THREE.LineBasicMaterial({ color: 0x06b6d4, transparent: true, opacity: 0.95 }),
        );
        const liveFocusBadge = new THREE.Sprite(getTagBadgeMat("36h11", 1));
        liveFocusBadge.position.set(0, 0.28, 0);
        liveFocusBadge.scale.set(0.42, 0.18, 1);
        liveFocusTagNode.add(liveFocusBacking, liveFocusBezel, liveFocusPlate, liveFocusFrame, liveFocusBadge);
        liveFocusTagNode.visible = false;
        scene.add(liveFocusTagNode);
        let liveFocusTagLoadedKey: TagKey | null = null;

        syncTagTransformFn = (updated: TagDef) => {
          const key = tagKeyOf(updated);
          const meta = tagMeta.get(key);
          if (!meta) return;
          const zWorld = FIELD_W - updated.y;
          meta.def = { ...updated };
          meta.node.position.set(updated.x, updated.z, zWorld);
          applyTagOrientation(meta.node, updated);
          meta.pos.set(updated.x, updated.z, zWorld);
          markDirty(true);
        };

        const tmpFocusNormal = new THREE.Vector3();
        const tmpFocusPos = new THREE.Vector3();
        const tmpFocusQuat = new THREE.Quaternion();
        focusTagIn3DFn = (key: TagKey) => {
          const meta = tagMeta.get(key);
          if (!meta) return;
          meta.node.getWorldPosition(tmpFocusPos);
          focusTargetGoal.copy(tmpFocusPos);
          if (camView === "orbit") {
            const dist = camera.position.distanceTo(tmpFocusPos);
            meta.node.getWorldQuaternion(tmpFocusQuat);
            tmpFocusNormal.set(1, 0, 0).applyQuaternion(tmpFocusQuat).normalize();
            const desiredDist = Math.min(Math.max(dist, 1.85), 3.1);
            if (dist > 3.6 || dist < 1.1) {
              focusCamGoal.set(
                tmpFocusPos.x + tmpFocusNormal.x * 2.35 + 0.55,
                Math.max(0.85, tmpFocusPos.y + 0.92),
                tmpFocusPos.z + tmpFocusNormal.z * 2.35 + 0.78,
              );
            } else {
              // Keep current viewing angle when already nearby, smoothly framing the tag
              focusCamGoal
                .subVectors(camera.position, tmpFocusPos)
                .normalize()
                .multiplyScalar(desiredDist)
                .add(tmpFocusPos);
              focusCamGoal.y = Math.max(0.55, focusCamGoal.y);
            }
            focusMoveCam = true;
          } else {
            focusMoveCam = false;
          }
          focusAnimActive = true;
          ringPulseUntil = performance.now() + 2600;
          markDirty(false);
        };

        // Per-camera colored laser sightlines from each camera mount to detected AprilTags
        const MAX_RAYS = 32;
        const rayPositions = new Float32Array(MAX_RAYS * 2 * 3);
        const rayColors = new Float32Array(MAX_RAYS * 2 * 3);
        const rayGeo = new THREE.BufferGeometry();
        rayGeo.setAttribute("position", new THREE.BufferAttribute(rayPositions, 3));
        rayGeo.setAttribute("color", new THREE.BufferAttribute(rayColors, 3));
        rayGeo.setDrawRange(0, 0);
        const sightlines = new THREE.LineSegments(
          rayGeo,
          new THREE.LineBasicMaterial({ vertexColors: true, transparent: true, opacity: 0.92 }),
        );
        sightlines.frustumCulled = false;
        scene.add(sightlines);

        // Live 3D Mapping (`eidos:export.map_json`), Stereo/Dense Depth (`eidos:export.depth_json`), and
        // Robot Keyframe Trajectory GPU buffers — pre-allocated once on mount (ZERO per-frame RAF allocs!).
        const mapGeo = new THREE.BufferGeometry();
        const mapPosBuf = new Float32Array(MAX_MAP_PTS * 3);
        const mapColBuf = new Float32Array(MAX_MAP_PTS * 3);
        mapGeo.setAttribute("position", new THREE.BufferAttribute(mapPosBuf, 3));
        mapGeo.setAttribute("color", new THREE.BufferAttribute(mapColBuf, 3));
        mapGeo.setDrawRange(0, 0);
        const mapPointsMat = new THREE.PointsMaterial({
          size: 0.055,
          vertexColors: true,
          sizeAttenuation: true,
          transparent: true,
          opacity: 0.92,
        });
        const mapPointsObj = new THREE.Points(mapGeo, mapPointsMat);
        mapPointsObj.frustumCulled = false;
        mapPointsObj.visible = false;
        worldRoot.add(mapPointsObj);

        const depthGeo = new THREE.BufferGeometry();
        const depthPosBuf = new Float32Array(MAX_DEPTH_PTS * 3);
        const depthColBuf = new Float32Array(MAX_DEPTH_PTS * 3);
        depthGeo.setAttribute("position", new THREE.BufferAttribute(depthPosBuf, 3));
        depthGeo.setAttribute("color", new THREE.BufferAttribute(depthColBuf, 3));
        depthGeo.setDrawRange(0, 0);
        const depthPointsMat = new THREE.PointsMaterial({
          size: 0.032,
          vertexColors: true,
          sizeAttenuation: true,
          transparent: true,
          opacity: 0.88,
        });
        const depthPointsObj = new THREE.Points(depthGeo, depthPointsMat);
        depthPointsObj.frustumCulled = false;
        depthPointsObj.visible = false;
        worldRoot.add(depthPointsObj);

        // Robot-Space counterparts for live 3D map & stereo depth (render directly in front of the robot at (0,0,0) +X!).
        const robotMapGeo = new THREE.BufferGeometry();
        const robotMapPosBuf = new Float32Array(MAX_MAP_PTS * 3);
        robotMapGeo.setAttribute("position", new THREE.BufferAttribute(robotMapPosBuf, 3));
        robotMapGeo.setAttribute("color", new THREE.BufferAttribute(mapColBuf, 3));
        robotMapGeo.setDrawRange(0, 0);
        const robotMapPointsObj = new THREE.Points(robotMapGeo, mapPointsMat);
        robotMapPointsObj.frustumCulled = false;
        robotMapPointsObj.visible = false;
        scene.add(robotMapPointsObj);

        const robotDepthGeo = new THREE.BufferGeometry();
        const robotDepthPosBuf = new Float32Array(MAX_DEPTH_PTS * 3);
        robotDepthGeo.setAttribute("position", new THREE.BufferAttribute(robotDepthPosBuf, 3));
        robotDepthGeo.setAttribute("color", new THREE.BufferAttribute(depthColBuf, 3));
        robotDepthGeo.setDrawRange(0, 0);
        const robotDepthPointsObj = new THREE.Points(robotDepthGeo, depthPointsMat);
        robotDepthPointsObj.frustumCulled = false;
        robotDepthPointsObj.visible = false;
        scene.add(robotDepthPointsObj);

        const trajGeo = new THREE.BufferGeometry();
        const trajPosBuf = new Float32Array(MAX_TRAJ_PTS * 3);
        trajGeo.setAttribute("position", new THREE.BufferAttribute(trajPosBuf, 3));
        trajGeo.setDrawRange(0, 0);
        const trajLineMat = new THREE.LineBasicMaterial({ color: 0x10b981, transparent: true, opacity: 0.9 });
        const trajLineObj = new THREE.Line(trajGeo, trajLineMat);
        trajLineObj.frustumCulled = false;
        trajLineObj.visible = false;
        worldRoot.add(trajLineObj);

        const kfPointsMat = new THREE.PointsMaterial({
          size: 0.08,
          color: 0x38bdf8,
          sizeAttenuation: true,
          transparent: true,
          opacity: 0.95,
        });
        const kfPointsObj = new THREE.Points(trajGeo, kfPointsMat);
        kfPointsObj.frustumCulled = false;
        kfPointsObj.visible = false;
        worldRoot.add(kfPointsObj);

        // Dedicated Tag-Space robot trajectory trail (in Tag Space coords: tag at (0,0,0) +X).
        const tagTrajGeo = new THREE.BufferGeometry();
        const tagTrajPosBuf = new Float32Array(MAX_TRAJ_PTS * 3);
        tagTrajGeo.setAttribute("position", new THREE.BufferAttribute(tagTrajPosBuf, 3));
        tagTrajGeo.setDrawRange(0, 0);
        const tagTrajLineObj = new THREE.Line(
          tagTrajGeo,
          new THREE.LineBasicMaterial({ color: 0x06b6d4, transparent: true, opacity: 0.9 }),
        );
        tagTrajLineObj.frustumCulled = false;
        tagTrajLineObj.visible = false;
        scene.add(tagTrajLineObj);

        const tagKfPointsObj = new THREE.Points(
          tagTrajGeo,
          new THREE.PointsMaterial({
            size: 0.06,
            color: 0x38bdf8,
            sizeAttenuation: true,
            transparent: true,
            opacity: 0.9,
          }),
        );
        tagKfPointsObj.frustumCulled = false;
        tagKfPointsObj.visible = false;
        scene.add(tagKfPointsObj);

        let gpuMapCount = 0;
        let gpuDepthCount = 0;
        let gpuTrajCount = 0;
        let gpuTagTrajCount = 0;

        uploadMapPointsFn = (fieldPts, robotPts, cols, count) => {
          const n = Math.min(count, MAX_MAP_PTS);
          if (n > 0) {
            mapPosBuf.set(fieldPts.subarray(0, n * 3));
            robotMapPosBuf.set(robotPts.subarray(0, n * 3));
            mapColBuf.set(cols.subarray(0, n * 3));
            mapGeo.attributes.position!.needsUpdate = true;
            mapGeo.attributes.color!.needsUpdate = true;
            robotMapGeo.attributes.position!.needsUpdate = true;
            robotMapGeo.attributes.color!.needsUpdate = true;
          }
          gpuMapCount = n;
          if (hostEl) hostEl.dataset.mapPoints = String(n);
          mapGeo.setDrawRange(0, n);
          robotMapGeo.setDrawRange(0, n);
          markDirty(false);
        };
        uploadDepthPointsFn = (fieldPts, robotPts, cols, count) => {
          const n = Math.min(count, MAX_DEPTH_PTS);
          if (n > 0) {
            depthPosBuf.set(fieldPts.subarray(0, n * 3));
            robotDepthPosBuf.set(robotPts.subarray(0, n * 3));
            depthColBuf.set(cols.subarray(0, n * 3));
            depthGeo.attributes.position!.needsUpdate = true;
            depthGeo.attributes.color!.needsUpdate = true;
            robotDepthGeo.attributes.position!.needsUpdate = true;
            robotDepthGeo.attributes.color!.needsUpdate = true;
          }
          gpuDepthCount = n;
          if (hostEl) hostEl.dataset.depthPoints = String(n);
          depthGeo.setDrawRange(0, n);
          robotDepthGeo.setDrawRange(0, n);
          markDirty(false);
        };
        uploadTrajPointsFn = (pts, count) => {
          const n = Math.min(count, MAX_TRAJ_PTS);
          if (n > 0) {
            trajPosBuf.set(pts.subarray(0, n * 3));
            trajGeo.attributes.position!.needsUpdate = true;
          }
          gpuTrajCount = n;
          if (hostEl) hostEl.dataset.trajPoints = String(n);
          trajGeo.setDrawRange(0, n);
          markDirty(false);
        };
        uploadTagTrajPointsFn = (pts, count) => {
          const n = Math.min(count, MAX_TRAJ_PTS);
          if (n > 0) {
            tagTrajPosBuf.set(pts.subarray(0, n * 3));
            tagTrajGeo.attributes.position!.needsUpdate = true;
          }
          gpuTagTrajCount = n;
          tagTrajGeo.setDrawRange(0, n);
          markDirty(false);
        };

        // Shared Standardized High-Detail Studio Swerve Robot Chassis (identical geometry & bumper style to Calibration Studio!)
        const robot = new THREE.Group();
        const robotChassisGroup = new THREE.Group();
        robot.add(robotChassisGroup);
        let chassisGen = 0;
        const rebuildRobotChassis = () => {
          const gen = ++chassisGen;
          const clear = () => {
            while (robotChassisGroup.children.length > 0) {
              const old = robotChassisGroup.children[0]!;
              robotChassisGroup.remove(old);
              disposeStudioObject(old);
            }
          };
          // The team's own robot stands in for the built-in one, with nothing of ours added to it.
          const model = robotModel;
          deckControllerGroup.visible = !model;
          if (model) {
            void createRobotModelMesh(model.key, model.glb)
              .then((mesh) => {
                if (gone || gen !== chassisGen) return disposeStudioObject(mesh);
                clear();
                robotChassisGroup.add(mesh);
                robotDrawn = model.key;
                applyCadParts();
                markDirty(true);
              })
              .catch((error) => {
                logUiError("robot model", error);
                showNotice("err", `The robot model ${model.name} could not be drawn: ${error instanceof Error ? error.message : String(error)}`);
              });
            return;
          }
          clear();
          robotDrawn = "";
          robotChassisGroup.add(
            createStudioRobotMesh({
              chassisL: robotChassis.chassisL,
              chassisW: robotChassis.chassisW,
              bumperH: robotChassis.bumperH,
              wheelbase: robotChassis.wheelbase,
              bumperColor: robotChassis.bumperColor,
              teamNumber: prefs.defaultTeam !== null ? String(prefs.defaultTeam) : "",
              showTeamDecals: prefs.defaultTeam !== null,
              showForwardChevron: true,
              showMast: false,
            }),
          );
          markDirty(true);
        };
        // While the board calls the pose ambiguous: both solves as faint outlines of the robot's chassis, drawn the same
        // (neither is trusted, so neither is favoured), and no solid robot (coordinator 2026-12-11). A line from the
        // middle through the front shows each one's heading.
        const ghostBox = new THREE.BoxGeometry(1, 1, 1);
        const ghostEdges = new THREE.EdgesGeometry(ghostBox);
        const ghostNose = new THREE.BufferGeometry().setAttribute(
          "position",
          new THREE.BufferAttribute(new Float32Array([0, 0.5, 0, 0.8, 0.5, 0]), 3),
        );
        const ghostFill = new THREE.MeshBasicMaterial({ color: 0xf5c451, transparent: true, opacity: 0.16, depthWrite: false });
        const ghostLine = new THREE.LineBasicMaterial({ color: 0xf5c451, transparent: true, opacity: 0.75 });
        const ghosts = [0, 1].map(() => {
          const ghost = new THREE.Group();
          ghost.add(new THREE.Mesh(ghostBox, ghostFill), new THREE.LineSegments(ghostEdges, ghostLine), new THREE.LineSegments(ghostNose, ghostLine));
          ghost.visible = false;
          scene.add(ghost);
          return ghost;
        });
        // Mount the textured official WPILib SystemCore controller cleanly on the robot electronics deck.
        const deckControllerGroup = new THREE.Group();
        deckControllerGroup.position.set(-0.14, 0.146, 0);
        deckControllerGroup.rotation.x = -Math.PI / 2;
        robot.add(deckControllerGroup);
        void loadSystemcoreMesh({ edgeLines: prefs.quality3d !== "low", scale: 1.0 }).then((scMesh) => {
          if (gone) return;
          deckControllerGroup.add(scMesh);
          markDirty(true);
        });
        // Each CAD camera's part (its node, or the one part of its name when the CAD's conversion named it only) is
        // hidden while our board stands in it.
        const applyCadParts = () => {
          cadPartsDrawn = hideCadParts(robotChassisGroup.children[0], robotModel?.cameras ?? [], showCadParts);
          if (cadPartsDrawn) markDirty(true);
        };
        applyCadPartsFn = applyCadParts;
        rebuildRobotChassisFn = rebuildRobotChassis;
        rebuildRobotChassis();

        // Camera FOV Frustums: apex at lens (0, 0, 0), widening outward along local +Z
        const frustums = new Map<string, InstanceType<typeof THREE.Group>>();
        const camAnchors = new Map<string, InstanceType<typeof THREE.Group>>();
        const camOutlines = new Map<string, InstanceType<typeof THREE.LineSegments>>();
        const camPickables: InstanceType<typeof THREE.Object3D>[] = [];
        const camMountsGroup = new THREE.Group();
        robot.add(camMountsGroup);
        const coneGeos: { dispose(): void }[] = [];
        const nominalMats: { dispose(): void }[] = [];
        // The words beside a cone whose lens is nominal: a sprite, so it faces the viewer.
        const nominalSprite = (text: string) => {
          const c = document.createElement("canvas");
          c.width = 512;
          c.height = 48;
          const ctx = c.getContext("2d")!;
          ctx.fillStyle = "rgba(10, 14, 20, 0.82)";
          ctx.beginPath();
          ctx.roundRect(2, 2, c.width - 4, 44, 6);
          ctx.fill();
          ctx.fillStyle = "#f5c451";
          ctx.font = "600 22px ui-monospace, monospace";
          ctx.textAlign = "center";
          ctx.textBaseline = "middle";
          ctx.fillText(text, c.width / 2, 25);
          const tex = new THREE.CanvasTexture(c);
          tex.colorSpace = THREE.SRGBColorSpace;
          const mat = new THREE.SpriteMaterial({ map: tex, transparent: true, depthTest: false });
          nominalMats.push(tex, mat);
          const sprite = new THREE.Sprite(mat);
          sprite.scale.set(1.6, 0.15, 1);
          return sprite;
        };
        const ray = (xyz: number[], at: number) => [xyz[at]!, xyz[at + 1]!, xyz[at + 2]!];
        const between = (a: number[], b: number[]) =>
          (Math.acos(Math.max(-1, Math.min(1, (a[0]! * b[0]! + a[1]! * b[1]! + a[2]! * b[2]!) / (Math.hypot(a[0]!, a[1]!, a[2]!) * Math.hypot(b[0]!, b[1]!, b[2]!))))) * 180) / Math.PI;
        const CONE_PER_SIDE = 12;
        const camOutlineGeo = new THREE.EdgesGeometry(new THREE.BoxGeometry(0.115, 0.088, 0.075));

        let camBuildGen = 0;
        const rebuildCams = (camsList: RigCam[]) => {
          const gen = ++camBuildGen;
          void (async () => {
            while (camMountsGroup.children.length > 0) {
              const old = camMountsGroup.children[0]!;
              camMountsGroup.remove(old);
            }
            frustums.clear();
            for (const g of coneGeos.splice(0)) g.dispose();
            for (const m of nominalMats.splice(0)) m.dispose();
            const cones: string[] = [];
            const floors: string[] = [];
            const standIns = new Map(
              (JSON.parse(untrack(() => standInKey)) as { id: string; name: string; ring: string }[]).map((s) => [s.id, s]),
            );
            const partsShown = untrack(() => showCadParts);
            const boards: string[] = [];
            camAnchors.clear();
            camOutlines.clear();
            camPickables.length = 0;

            for (const c of camsList) {
              // A camera with no known mount is not drawn at a guessed place.
              const mc = asMountedRigCam(c);
              if (!mc) continue;
              const mount = new THREE.Group();
              mount.position.set(mc.x, mc.z, -mc.y);
              mount.rotation.order = "YXZ";
              mount.rotation.y = ((mc.yawDeg + 90) * Math.PI) / 180;
              mount.rotation.x = (-mc.pitchDeg * Math.PI) / 180;
              mount.rotation.z = (mc.rollDeg * Math.PI) / 180;

              // A CAD camera's stand-in is our board at its true size, its ring lit; the rig's own cameras are drawn
              // larger, in their camera's colour. With the CAD's parts shown, the part stands there instead.
              const standIn = standIns.get(c.id);
              if (!(standIn && partsShown)) {
                const camModel = await loadRazeCameraMesh({
                  includeLensAssembly: false,
                  scale: standIn ? 1 : 1.35,
                  diffuserColor: standIn ? Number.parseInt(standIn.ring.slice(1), 16) : c.colorInt,
                  diffuserIntensity: 1.15,
                });
                if (gone || gen !== camBuildGen) return;
                camModel.traverse((n) => {
                  const mesh = n as InstanceType<typeof THREE.Mesh>;
                  if (mesh.isMesh) {
                    mesh.userData = { ...mesh.userData, camId: c.id };
                    camPickables.push(mesh);
                  }
                });
                mount.add(camModel);
              }
              if (standIn && !partsShown) {
                // The mount as drawn, read back from the drawn transform.
                const look = new THREE.Vector3(0, 0, 1).applyQuaternion(mount.quaternion);
                const top = new THREE.Vector3(0, 1, 0).applyQuaternion(mount.quaternion);
                boards.push(drawnMountText(standIn.name, mount.position, look, top, standIn.ring, c.id));
              }

              const outline = new THREE.LineSegments(
                camOutlineGeo,
                new THREE.LineBasicMaterial({ color: c.colorInt, transparent: true, opacity: 0.95 }),
              );
              if (standIn) outline.scale.setScalar(1 / 1.35);
              mount.add(outline);
              camOutlines.set(c.id, outline);

              // The view cone from the camera's lens: its picture's border carried out along its own rays (curved for a
              // fisheye). A camera with no lens known has none: no angle is guessed.
              const lens = untrack(() => camLenses[c.id] ?? camLenses[c.styxId]);
              if (lens) {
                // Drawn out to `drawnRange` (where the board's default tag is 16 px across) and stopped at the carpet,
                // with what it sees of the carpet filled: the part that reads from above. Worked in the robot's frame,
                // whose floor is y = 0 (the robot stands on it).
                mount.updateMatrix();
                const range = drawnRange(lens);
                const eye: Ray = [mount.position.x, mount.position.y, mount.position.z];
                const toRobot = (r: Ray): Ray => {
                  const v = new THREE.Vector3(r[0], r[1], r[2]).applyQuaternion(mount.quaternion);
                  return [v.x, v.y, v.z];
                };
                const cone = viewCone(lens, range, CONE_PER_SIDE, (r) => reachToFloor(eye, toRobot(r), range));
                const borderDirs = viewOutline(lens, CONE_PER_SIDE * 4).map((r) => {
                  const m = toMountFrame(r);
                  const len = Math.hypot(...m) || 1;
                  return toRobot([m[0] / len, m[1] / len, m[2] / len]);
                });
                const foot = floorFootprint(eye, borderDirs, range);
                const along = foot.map((p) => Math.hypot(p[0] - eye[0], p[2] - eye[2]));
                floors.push(`${c.id}=${Math.min(...along).toFixed(4)}:${Math.max(...along).toFixed(4)}`);
                const footFlat = foot.map((p) => new THREE.Vector2(p[0], p[2]));
                const toMount = mount.matrix.clone().invert();
                const lifted = foot.map((p) => new THREE.Vector3(p[0], 0.006, p[2]).applyMatrix4(toMount));
                const footTris = THREE.ShapeUtils.triangulateShape(footFlat, []).flat();
                const footGeo = new THREE.BufferGeometry();
                footGeo.setAttribute(
                  "position",
                  new THREE.BufferAttribute(new Float32Array(lifted.flatMap((v) => [v.x, v.y, v.z])), 3),
                );
                footGeo.setIndex(footTris);
                const footLineGeo = new THREE.BufferGeometry().setFromPoints(lifted);
                coneGeos.push(footGeo, footLineGeo);
                const fanGeo = new THREE.BufferGeometry();
                fanGeo.setAttribute("position", new THREE.BufferAttribute(new Float32Array(cone.fan), 3));
                const lineGeo = new THREE.BufferGeometry();
                lineGeo.setAttribute("position", new THREE.BufferAttribute(new Float32Array(cone.lines), 3));
                coneGeos.push(fanGeo, lineGeo);
                const frustumGrp = new THREE.Group();
                const frustumMesh = new THREE.Mesh(
                  fanGeo,
                  new THREE.MeshBasicMaterial({
                    color: c.colorInt,
                    transparent: true,
                    opacity: 0.1,
                    side: THREE.DoubleSide,
                    depthWrite: false,
                  }),
                );
                // As strong as the sight lines to the tags (0.92).
                const frustumLines = new THREE.LineSegments(
                  lineGeo,
                  new THREE.LineBasicMaterial({ color: c.colorInt, transparent: true, opacity: 0.9 }),
                );
                const footFill = new THREE.Mesh(
                  footGeo,
                  new THREE.MeshBasicMaterial({
                    color: c.colorInt,
                    transparent: true,
                    opacity: 0.15,
                    side: THREE.DoubleSide,
                    depthWrite: false,
                    polygonOffset: true,
                    polygonOffsetFactor: -2,
                    polygonOffsetUnits: -2,
                  }),
                );
                const footLine = new THREE.LineLoop(
                  footLineGeo,
                  new THREE.LineBasicMaterial({ color: c.colorInt, transparent: true, opacity: 0.9 }),
                );
                frustumGrp.add(frustumMesh, frustumLines, footFill, footLine);
                if (lens.nominal) {
                  const words = nominalSprite("nominal lens, not calibrated");
                  words.position.set(cone.top[0], cone.top[1] + 0.12, cone.top[2]);
                  frustumGrp.add(words);
                }
                mount.add(frustumGrp);
                frustums.set(c.id, frustumGrp);
                // The angles of the cone as drawn: the outline starts after the four apex lines; its rays at the
                // middle of the right and left sides, the top and bottom, and two opposite corners.
                const at = (i: number) => ray(cone.lines, 24 + 6 * i);
                const q = CONE_PER_SIDE;
                const h = between(at(q + q / 2), at(3 * q + q / 2));
                const v = between(at(q / 2), at(2 * q + q / 2));
                const d = between(at(0), at(2 * q));
                cones.push(`${c.id}=${h.toFixed(1)}x${v.toFixed(1)}x${d.toFixed(1)}${lens.nominal ? ":nominal" : ""}`);
              }
              camAnchors.set(c.id, mount);
              camMountsGroup.add(mount);
            }
            drawnCones = cones.join(";");
            cadBoardsDrawn = boards.join(";");
            drawnFloors = floors.join(";");
            markDirty(true);
          })();
        };
        rebuildCamsFn = rebuildCams;
        rebuildCams(drawnCams);
        // A soft contact shadow under the robot: where its frame meets the carpet, the key light's map is too coarse to
        // darken. One small transparent quad that moves with the robot; nothing to redraw.
        const makeContactTex = () => {
          const c = document.createElement("canvas");
          c.width = 128;
          c.height = 128;
          const ctx = c.getContext("2d")!;
          const g = ctx.createRadialGradient(64, 64, 0, 64, 64, 64);
          g.addColorStop(0, "rgba(0, 0, 0, 0.7)");
          g.addColorStop(0.55, "rgba(0, 0, 0, 0.55)");
          g.addColorStop(0.8, "rgba(0, 0, 0, 0.18)");
          g.addColorStop(1, "rgba(0, 0, 0, 0)");
          ctx.fillStyle = g;
          ctx.fillRect(0, 0, 128, 128);
          return new THREE.CanvasTexture(c);
        };
        const contact = new THREE.Mesh(
          new THREE.PlaneGeometry(1.7, 1.7),
          new THREE.MeshBasicMaterial({ map: makeContactTex(), transparent: true, depthWrite: false }),
        );
        contact.rotation.x = -Math.PI / 2;
        contact.position.y = 0.004;
        robot.add(contact);
        worldRoot.add(robot);

        // Interactive 3D Tape-Measure overlay (spatial-hashed CAD Edge/Corner/Midpoint + semantic snap + Shift freehand)
        const measureOverlay = new MeasureOverlay3D(THREE, { scale: 1 });
        scene.add(measureOverlay.group);
        syncMeasureLockedFn = () => {
          measureOverlay.syncLocked(measurements);
          markDirty(false);
        };

        // Lazy spatial-hashed CAD & Robot structural edge indices (built ONCE on first Measure hover, < 0.1 ms query!)
        const cadSnapIndex = new StructuralSnapIndex({ cellSize: 0.25, minEdgeLen: 0.03 });
        let cadSnapSourceRef: InstanceType<typeof THREE.Object3D> | null = null;
        const robotSnapIndex = new StructuralSnapIndex({ cellSize: 0.20, minEdgeLen: 0.03 });
        let robotSnapSourceRef: InstanceType<typeof THREE.Object3D> | null = null;
        const tmpWorldRootInv = new THREE.Matrix4();
        const tmpRobotInv = new THREE.Matrix4();

        // Each index is built a mesh at a time, a few ms every few ms from the moment Measure is on (a field-sized CAD
        // in one go held one frame for ~0.5 s); a hover meanwhile snaps to what is indexed so far. Not a share of each
        // frame: where a frame takes a second (drawn in software), the index never got done.
        let cadSnapBuild: ReturnType<StructuralSnapIndex["beginBuild"]> | null = null;
        let robotSnapBuild: ReturnType<StructuralSnapIndex["beginBuild"]> | null = null;
        // Three quarters of the time while it lasts (a quarter took CI, drawing in software, over a minute).
        const SNAP_BUILD_MS = 12;
        const SNAP_BUILD_GAP_MS = 4;
        let snapBuildTimer = 0;
        const ensureSnapIndices = () => {
          const activeCad =
            customFieldGroup.children.length > 0
              ? customFieldGroup.children[0]!
              : officialFieldCadGroup.children.length > 0
                ? officialFieldCadGroup.children[0]!
                : null;
          if (activeCad && activeCad !== cadSnapSourceRef) {
            cadSnapSourceRef = activeCad;
            cadSnapIndex.clear();
            worldRoot.updateMatrixWorld(true);
            tmpWorldRootInv.copy(worldRoot.matrixWorld).invert();
            cadSnapBuild = cadSnapIndex.beginBuild(THREE, activeCad, {
              creaseAngleDeg: 20,
              skipNamePattern: /carpet/i,
              frameInverse: tmpWorldRootInv.clone(),
            });
          }
          const activeRobot = robotChassisGroup.children.length > 0 ? robotChassisGroup.children[0]! : null;
          if (activeRobot && activeRobot !== robotSnapSourceRef) {
            robotSnapSourceRef = activeRobot;
            robotSnapIndex.clear();
            robot.updateMatrixWorld(true);
            tmpRobotInv.copy(robot.matrixWorld).invert();
            robotSnapBuild = robotSnapIndex.beginBuild(THREE, robotChassisGroup, {
              creaseAngleDeg: 20,
              frameInverse: tmpRobotInv.clone(),
            });
          }
        };
        const stepSnapIndices = () => {
          snapBuildTimer = 0;
          if (gone) return;
          ensureSnapIndices();
          if (robotSnapBuild && !robotSnapBuild.step(SNAP_BUILD_MS)) robotSnapBuild = null;
          else if (cadSnapBuild && !cadSnapBuild.step(SNAP_BUILD_MS)) cadSnapBuild = null;
          const left = robotSnapBuild !== null || cadSnapBuild !== null;
          if (left) snapBuildTimer = window.setTimeout(stepSnapIndices, SNAP_BUILD_GAP_MS);
          if (hostEl) hostEl.dataset.snapReady = !left && cadSnapSourceRef !== null ? "1" : "0";
        };

        // Raycaster STRICTLY on click (or pointermove ONLY while Measure mode is active!)
        const raycaster = new THREE.Raycaster();
        const pointerNdc = new THREE.Vector2();
        const tmpSnapWorld = new THREE.Vector3();
        const tmpSnapProj = new THREE.Vector3();
        const tmpGroundPlane = new THREE.Vector3();
        let downX = 0;
        let downY = 0;
        let lastMeasureClient: { x: number; y: number } | null = null;
        let hoverPickedFor = "";

        const pickMeasureAnchor = (clientX: number, clientY: number): MeasureAnchor | null => {
          const rect = renderer.domElement.getBoundingClientRect();
          if (rect.width <= 0 || rect.height <= 0) return null;
          const sx = clientX - rect.left;
          const sy = clientY - rect.top;
          pointerNdc.x = (sx / rect.width) * 2 - 1;
          pointerNdc.y = -(sy / rect.height) * 2 + 1;
          raycaster.setFromCamera(pointerNdc, camera);

          const doSnap = snapEnabled && !shiftHeld;

          // Priority 1 (when Snap active): Semantic centers (AprilTags, Cameras, Robot center) within 18 px
          if (doSnap) {
            const SNAP_PX = 18;
            let bestMagnetic: { distPx: number; anchor: MeasureAnchor } | null = null;
            const considerMagnetic = (
              worldPos: InstanceType<typeof THREE.Vector3>,
              label: string,
              kind: MeasureAnchor["kind"],
            ) => {
              tmpSnapProj.copy(worldPos).project(camera);
              if (tmpSnapProj.z < -1 || tmpSnapProj.z > 1) return;
              const px = (tmpSnapProj.x * 0.5 + 0.5) * rect.width;
              const py = (-tmpSnapProj.y * 0.5 + 0.5) * rect.height;
              const d = Math.hypot(px - sx, py - sy);
              if (d <= SNAP_PX && (!bestMagnetic || d < bestMagnetic.distPx)) {
                bestMagnetic = {
                  distPx: d,
                  anchor: { x: worldPos.x, y: worldPos.y, z: worldPos.z, label, kind },
                };
              }
            };

            for (const meta of tagMeta.values()) {
              if (!meta.node.visible || !tagsGroup.visible) continue;
              meta.node.getWorldPosition(tmpSnapWorld);
              considerMagnetic(tmpSnapWorld, `Tag #${meta.def.id}`, "tag");
            }
            if (liveRobotTagsGroup.visible) {
              for (const [rkey, entry] of liveRobotTagNodes) {
                if (!entry.node.visible) continue;
                entry.node.getWorldPosition(tmpSnapWorld);
                const idMatch = rkey.split(":")[1] ?? "";
                considerMagnetic(tmpSnapWorld, `Tag #${idMatch}`, "tag");
              }
            }
            if (liveFocusTagNode.visible) {
              liveFocusTagNode.getWorldPosition(tmpSnapWorld);
              const idPart = focusedTagKey.split(":")[1] ?? "1";
              considerMagnetic(tmpSnapWorld, `Tag #${idPart}`, "tag");
            }
            if (robot.visible) {
              for (const [cid, anchorNode] of camAnchors) {
                const rc = rigCams.find((c) => c.id === cid);
                anchorNode.getWorldPosition(tmpSnapWorld);
                considerMagnetic(tmpSnapWorld, rc ? `Cam · ${rc.label}` : "Camera", "camera");
              }
              robot.getWorldPosition(tmpSnapWorld);
              tmpSnapWorld.y += 0.14;
              considerMagnetic(tmpSnapWorld, "Robot", "robot");
            }

            if (bestMagnetic) return (bestMagnetic as { anchor: MeasureAnchor }).anchor;

            // Direct raycast against AprilTags when zoomed in close
            if (tagsGroup.visible) {
              const visibleTagPickables = tagPickables.filter((o) => o.parent?.visible !== false);
              const tagHits = raycaster.intersectObjects(visibleTagPickables, false);
              if (tagHits.length > 0) {
                const tkey = tagHits[0]!.object.userData?.tagKey as TagKey | undefined;
                const meta = tkey ? tagMeta.get(tkey) : undefined;
                if (meta) {
                  meta.node.getWorldPosition(tmpSnapWorld);
                  return {
                    x: tmpSnapWorld.x,
                    y: tmpSnapWorld.y,
                    z: tmpSnapWorld.z,
                    label: `Tag #${meta.def.id}`,
                    kind: "tag",
                  };
                }
              }
            }
          }

          // Raycast CAD field meshes & Robot chassis to find exact surface hit point
          let surfaceHit: { x: number; y: number; z: number; source: "cad" | "robot" | "floor" } | null = null;
          let closestDist = Infinity;

          if (fieldGroup.visible) {
            const cadTargets: InstanceType<typeof THREE.Object3D>[] = [];
            if (officialFieldCadGroup.visible && officialFieldCadGroup.children.length > 0) {
              cadTargets.push(officialFieldCadGroup);
            }
            if (customFieldGroup.children.length > 0) {
              cadTargets.push(customFieldGroup);
            }
            if (cadTargets.length > 0) {
              const cadHits = raycaster.intersectObjects(cadTargets, true);
              for (const hit of cadHits) {
                if (/carpet/i.test(hit.object.name || "")) continue;
                if (hit.distance < closestDist) {
                  closestDist = hit.distance;
                  surfaceHit = { x: hit.point.x, y: hit.point.y, z: hit.point.z, source: "cad" };
                }
                break;
              }
            }
          }

          if (robot.visible && robotChassisGroup.children.length > 0) {
            const robotHits = raycaster.intersectObjects([robotChassisGroup], true);
            if (robotHits.length > 0 && robotHits[0]!.distance < closestDist) {
              closestDist = robotHits[0]!.distance;
              const p = robotHits[0]!.point;
              surfaceHit = { x: p.x, y: p.y, z: p.z, source: "robot" };
            }
          }

          // Floor plane fallback
          if (!surfaceHit) {
            const groundY = studio.groundGroup.position.y;
            const dy = raycaster.ray.direction.y;
            if (Math.abs(dy) > 1e-4) {
              const tHit = (groundY - raycaster.ray.origin.y) / dy;
              if (tHit > 0.05 && tHit < 45) {
                tmpGroundPlane.copy(raycaster.ray.origin).addScaledVector(raycaster.ray.direction, tHit);
                surfaceHit = { x: tmpGroundPlane.x, y: groundY, z: tmpGroundPlane.z, source: "floor" };
              }
            }
          }

          if (!surfaceHit) return null;

          // Freehand override (Shift held or Snap toggled Off): exact un-snapped hit point
          if (!doSnap) {
            return {
              x: surfaceHit.x,
              y: surfaceHit.y,
              z: surfaceHit.z,
              label: shiftHeld ? "Freehand (Shift)" : "Freehand",
              kind: "freehand",
            };
          }

          // Priority 2/3/4: Structural CAD / Robot ◆ Corner > ▲ Midpoint > ━ Edge snap (~15 us a query)
          ensureSnapIndices();
          if (robot.visible && robotSnapIndex.edgeCount > 0) {
            robot.updateMatrixWorld(true);
            tmpRobotInv.copy(robot.matrixWorld).invert();
            const rSnap = robotSnapIndex.query(THREE, surfaceHit, camera, rect.width, rect.height, sx, sy, {
              pointRadiusPx: 16,
              edgeRadiusPx: 14,
              worldMatrix: robot.matrixWorld,
              worldMatrixInv: tmpRobotInv,
            });
            if (rSnap) return rSnap;
          }
          if (fieldGroup.visible && cadSnapIndex.edgeCount > 0) {
            worldRoot.updateMatrixWorld(true);
            tmpWorldRootInv.copy(worldRoot.matrixWorld).invert();
            const cSnap = cadSnapIndex.query(THREE, surfaceHit, camera, rect.width, rect.height, sx, sy, {
              pointRadiusPx: 16,
              edgeRadiusPx: 14,
              worldMatrix: worldRoot.matrixWorld,
              worldMatrixInv: tmpWorldRootInv,
            });
            if (cSnap) return cSnap;
          }

          // Priority 5: Exact surface / floor fallback
          return {
            x: surfaceHit.x,
            y: surfaceHit.y,
            z: surfaceHit.z,
            label: surfaceHit.source === "cad" ? "Field CAD" : surfaceHit.source === "robot" ? "Robot Surface" : "Floor",
            kind: surfaceHit.source === "floor" ? "floor" : "cad",
          };
        };

        refreshMeasureHoverFn = () => {
          if (!measureMode || workspaceMode !== "live" || !lastMeasureClient) return;
          measureHover = pickMeasureAnchor(lastMeasureClient.x, lastMeasureClient.y);
          hoverPickedFor = `${Math.round(lastMeasureClient.x)},${Math.round(lastMeasureClient.y)}`;
          markDirty(false);
        };

        // A click is a press and release on the canvas that moved at most 6 px: a drag to orbit or pan is not one.
        let downOnCanvas = false;
        const onDomDown = (ev: PointerEvent) => {
          downX = ev.clientX;
          downY = ev.clientY;
          downOnCanvas = true;
        };
        const onDomMove = (ev: PointerEvent) => {
          if (!measureMode || workspaceMode !== "live") return;
          lastMeasureClient = { x: ev.clientX, y: ev.clientY };
          if (ev.shiftKey !== shiftHeld) shiftHeld = ev.shiftKey;
          if (ev.buttons !== 0) return; // Don't interfere while user is orbiting/panning!
          measureHover = pickMeasureAnchor(ev.clientX, ev.clientY);
          hoverPickedFor = `${Math.round(ev.clientX)},${Math.round(ev.clientY)}`;
          markDirty(false);
        };
        const onDomLeave = () => {
          lastMeasureClient = null;
          if (measureHover) {
            measureHover = null;
            markDirty(false);
          }
        };
        const onDomUp = (ev: PointerEvent) => {
          const pressedHere = downOnCanvas;
          downOnCanvas = false;
          if (gizmoDragging || performance.now() - gizmoDragEndedAt < 140) return;
          const dragDist = Math.hypot(ev.clientX - downX, ev.clientY - downY);
          if (measureMode && workspaceMode === "live") {
            if (ev.button !== 0 || dragDist > 5) return;
            if (ev.shiftKey !== shiftHeld) shiftHeld = ev.shiftKey;
            const anchor = pickMeasureAnchor(ev.clientX, ev.clientY);
            if (!anchor) return;
            if (!measurePendingA) {
              measurePendingA = anchor;
            } else {
              const entry = computeMeasurement(nextMeasureId++, measurePendingA, anchor, "field");
              measurements = [...measurements, entry];
              measurePendingA = null;
              measureOverlay.syncLocked(measurements);
            }
            markDirty(false);
            return;
          }
          if (dragDist > 6 || !pressedHere || ev.button !== 0) return;
          const rect = renderer.domElement.getBoundingClientRect();
          if (rect.width <= 0 || rect.height <= 0) return;
          pointerNdc.x = ((ev.clientX - rect.left) / rect.width) * 2 - 1;
          pointerNdc.y = -((ev.clientY - rect.top) / rect.height) * 2 + 1;
          raycaster.setFromCamera(pointerNdc, camera);
          if (workspaceMode === "live") {
            const camHits = raycaster.intersectObjects(camPickables, false);
            if (camHits.length > 0) {
              const cid = camHits[0]!.object.userData?.camId as string | undefined;
              if (cid) {
                isolatedCamId = isolatedCamId === cid ? null : cid;
                markDirty(false);
                return;
              }
            }
          }
          const visibleTagPickables = tagPickables.filter((o) => o.parent?.visible !== false);
          const tagHits = raycaster.intersectObjects(visibleTagPickables, false);
          if (tagHits.length > 0) {
            const tkey = tagHits[0]!.object.userData?.tagKey as TagKey | undefined;
            if (tkey) {
              selectedTagKey = tkey;
              ringPulseUntil = performance.now() + 2600;
              if (workspaceMode === "live" && coordSpace === "tag") {
                focusedTagKey = tkey;
                reframeTagSpaceFn?.();
              }
              markDirty(false);
              return;
            }
          }
          // A click on anything that is not a tag (the floor, the field, empty space) clears the selection.
          if (selectedTagKey !== null) {
            selectedTagKey = null;
            markDirty(false);
          }
        };
        renderer.domElement.addEventListener("pointerdown", onDomDown);
        renderer.domElement.addEventListener("pointermove", onDomMove);
        renderer.domElement.addEventListener("pointerleave", onDomLeave);
        renderer.domElement.addEventListener("pointerup", onDomUp);

        // Pre-allocated scratch buffers (ZERO per-frame Three.js allocations inside RAF!)
        const tmpCamPos = new THREE.Vector3();
        const tmpCamDir = new THREE.Vector3();
        const tmpCamUp = new THREE.Vector3();
        const tmpTagPos = new THREE.Vector3();
        const tmpRobotWorld = new THREE.Vector3();
        const tmpLookAt = new THREE.Vector3();
        const tmpQuat = new THREE.Quaternion();
        const tmpMat = new THREE.Matrix4();
        const tmpInv = new THREE.Matrix4();
        const tmpCol = new THREE.Color();
        const seenBy = new Map<TagKey, number>();

        const positionLightForSpace = (centeredOnField: boolean) => {
          if (centeredOnField) {
            // The shadow's square covers the field's half diagonal (9.2 m) and no more: every texel on the field.
            studio.setFocus([FIELD_L * 0.5, 0, FIELD_W * 0.5], 9.4, 13.5);
            // The key about 45° up, not the studio's 57°: a robot's and a wall's shadows then fall beside them, seen.
            studio.keyLight.position.set(FIELD_L * 0.5 + 13.5 * 0.75, 13.5 * 1.05, FIELD_W * 0.5 + 13.5 * 0.55);
          } else {
            studio.setFocus([0, 0, 0], 3.4, 5.5);
          }
          applyLook(centeredOnField);
          markDirty(true);
        };
        positionLightForSpace(workspaceMode === "editor" || coordSpace === "field");

        let pendingTagReframe = false;
        reframeTagSpaceFn = () => {
          pendingTagReframe = true;
          markDirty(false);
        };

        const resize = () => {
          if (!hostEl) return;
          const w = hostEl.clientWidth;
          const h = hostEl.clientHeight;
          if (w <= 0 || h <= 0) return;
          renderer.setSize(w, h, false);
          camera.aspect = w / h;
          camera.updateProjectionMatrix();
          markDirty(false);
        };
        resizeThreeFn = resize;
        const ro = new ResizeObserver(resize);
        ro.observe(hostEl);
        resize();

        let lastQuality = prefs.quality3d;
        let lastCamView: CamView = camView;
        let lastSpace: CoordSpace = coordSpace;
        let lastWorkspaceMode: WorkspaceMode = workspaceMode;
        let lastFocusedTagKey: TagKey = focusedTagKey;
        let lastAttachedTagKey: TagKey | null = null;
        let lastSelectedTagKey: TagKey | null = selectedTagKey;
        let lastIsolatedCamId: string | null = isolatedCamId;
        let lastShowFrustums = prefs.showFrustums;
        let lastShowFieldLayer = showFieldLayer;
        let lastEnvKind: EnvironmentKind = envKind;
        let lastPovCamId = povCamId;
        let lastPovVideoMode: PovVideoMode = povVideoMode;
        let lastShowMapLayer = showMapLayer;
        let lastShowDepthLayer = showDepthLayer;
        let lastShowTrajLayer = showTrajLayer;
        let lastGizmoMode: GizmoMode = gizmoMode;

        // Nothing is drawn while the context is lost; once it is back, the view draws again (`glContext.ts`).
        let glLost = false;
        const wantRun = () => !gone && !glLost && active && inView && !document.hidden;

        function loop(now: number) {
          raf = 0;
          if (!wantRun()) return;
          const minFrameMs = 1000 / Math.max(30, prefs.fpsCap || 60);
          if (now - lastRenderMs < minFrameMs - 1.5) {
            raf = requestAnimationFrame(loop);
            return;
          }

          if (lastQuality !== prefs.quality3d) {
            lastQuality = prefs.quality3d;
            applyQuality(lastQuality);
          }

          if (measureMode && workspaceMode === "live" && snapBuildTimer === 0) stepSnapIndices();

          const effectiveSpace: CoordSpace = workspaceMode === "editor" ? "field" : coordSpace;
          const inPovLive = workspaceMode === "live" && effectiveSpace === "pov";
          const showField =
            (effectiveSpace === "field" || inPovLive) &&
            (workspaceMode === "editor" || (envKind === "frc2026" && showFieldLayer));
          const spaceChanged = lastSpace !== effectiveSpace || lastWorkspaceMode !== workspaceMode;
          const tagFocusChanged = effectiveSpace === "tag" && (lastFocusedTagKey !== focusedTagKey || pendingTagReframe);
          const selectionChanged = lastSelectedTagKey !== selectedTagKey;
          const layersChanged =
            lastShowFieldLayer !== showFieldLayer ||
            lastEnvKind !== envKind ||
            lastPovCamId !== povCamId ||
            lastPovVideoMode !== povVideoMode ||
            lastShowMapLayer !== showMapLayer ||
            lastShowDepthLayer !== showDepthLayer ||
            lastShowTrajLayer !== showTrajLayer;
          const stateChanged =
            spaceChanged ||
            tagFocusChanged ||
            lastCamView !== camView ||
            selectionChanged ||
            lastIsolatedCamId !== isolatedCamId ||
            lastShowFrustums !== prefs.showFrustums ||
            layersChanged ||
            lastGizmoMode !== gizmoMode;

          if (selectionChanged && selectedTagKey !== null) {
            ringPulseUntil = now + 2600;
          }

          if (stateChanged) {
            needsRender = true;
            if (spaceChanged || layersChanged) shadowDirty = true;
          }

          const ringAnimating = now < ringPulseUntil;
          if (!needsRender && !gizmoDragging && !isOrbiting && !dampingActive && !focusAnimActive && !ringAnimating) {
            lastStepMs = now;
            // Demand-driven: stop scheduling rAF while completely idle!
            return;
          }

          const dt = Math.min(0.05, Math.max(0.001, (now - lastStepMs) / 1000));
          lastStepMs = now;
          lastRenderMs = now;
          needsRender = false;
          lastSelectedTagKey = selectedTagKey;
          lastIsolatedCamId = isolatedCamId;
          lastShowFrustums = prefs.showFrustums;
          lastShowFieldLayer = showFieldLayer;
          lastEnvKind = envKind;
          lastPovCamId = povCamId;
          lastPovVideoMode = povVideoMode;
          lastShowMapLayer = showMapLayer;
          lastShowDepthLayer = showDepthLayer;
          lastShowTrajLayer = showTrajLayer;

          // Direct live T_tag_robot lookup for Tag Space so the robot ALWAYS renders relative to
          // any detected AprilTag even when no field map is loaded or robot_pose.valid is false.
          const liveFocusDet =
            workspaceMode === "live" && effectiveSpace === "tag"
              ? liveState.detections.find(
                  (d) =>
                    d.tagKey === focusedTagKey &&
                    d.tagToRobotPos !== null &&
                    d.tagToRobotQuat !== null &&
                    (isolatedCamId === null || isolatedCamId === d.camId),
                ) ??
                liveState.detections.find(
                  (d) =>
                    d.tagToRobotPos !== null &&
                    d.tagToRobotQuat !== null &&
                    (isolatedCamId === null || isolatedCamId === d.camId),
                ) ??
                null
              : null;
          const directTagSpace = liveFocusDet !== null;

          // Position robot strictly from real live localization poses (zero fake animation!).
          const povLocalMode = inPovLive && !liveState.hasPose;
          const showRobot =
            workspaceMode === "live" && (effectiveSpace === "robot" || inPovLive || directTagSpace || liveState.hasPose);
          robot.visible = showRobot;
          if (effectiveSpace === "robot" || povLocalMode) {
            // Robot Space (or Camera POV without global field pose): robot sits cleanly at (0, 0, 0) facing +X.
            robot.position.set(0, 0, 0);
            robot.quaternion.set(0, 0, 0, 1);
          } else if (directTagSpace && liveFocusDet?.tagToRobotPos && liveFocusDet.tagToRobotQuat) {
            const [tx, ty, tz] = liveFocusDet.tagToRobotPos;
            const [qw, qx, qy, qz] = liveFocusDet.tagToRobotQuat;
            robot.position.set(tx, tz, -ty);
            robot.quaternion.set(qx, qz, -qy, qw);
          } else if (liveState.hasPose) {
            robot.position.set(liveState.x, 0, FIELD_W - liveState.y);
            if (liveState.headingDeg !== null) robot.rotation.set(0, (liveState.headingDeg * Math.PI) / 180, 0);
          } else {
            robot.position.set(0, 0, FIELD_W * 0.5);
            robot.rotation.set(0, 0, 0);
          }
          const ghostsShown = workspaceMode === "live" && effectiveSpace === "field" && !liveState.hasPose ? liveState.ambiguous : [];
          for (const [i, ghost] of ghosts.entries()) {
            const at = ghostsShown[i];
            ghost.visible = at !== undefined;
            if (!at) continue;
            ghost.scale.set(robotChassis.chassisL, robotChassis.bumperH, robotChassis.chassisW);
            ghost.position.set(at.x, robotChassis.bumperH / 2, FIELD_W - at.y);
            ghost.rotation.set(0, ((at.headingDeg ?? 0) * Math.PI) / 180, 0);
          }
          const ghostsAt = ghostsShown.map((at) => `${at.x.toFixed(2)},${at.y.toFixed(2)}`).join(" ");
          if (hostEl && hostEl.dataset.ambiguousRobots !== ghostsAt) hostEl.dataset.ambiguousRobots = ghostsAt;

          // Strict Coordinate Space Visibility & Clamped Zoom Bounds (never clip under floor or into void!)
          const inFieldLive = workspaceMode === "live" && effectiveSpace === "field";
          const inRobotLive = workspaceMode === "live" && effectiveSpace === "robot";
          const inTagLive = workspaceMode === "live" && effectiveSpace === "tag";
          const transparentOverlay =
            inPovLive && povVideoMode === "overlay" && povLiveSrc !== null && activePovFovDeg !== null;
          if (transparentOverlay) {
            scene.background = null;
            renderer.setClearAlpha(0);
          } else {
            if (scene.background === null) applyLook(showField);
            renderer.setClearAlpha(1);
          }
          fieldGroup.visible = showField && !transparentOverlay;
          studio.setGroundVisible(!showField && !transparentOverlay);
          // Keep the studio ground strictly fixed at Y = 0 in Tag Space (never chase robot.position.y,
          // which made the stationary tag at (0,0,0) appear to bob up and down!).
          studio.groundGroup.position.y = inTagLive ? tagSpaceGroundY(robot.position.y) : 0;
          originAxes.visible = !showField && !transparentOverlay;
          emptySpaceRings.visible = envKind === "open-grid" && !showField && !transparentOverlay;
          // Field-Space map, depth cloud, and field trackline render in Field Space; Robot-Space map/depth
          // clouds render directly in front of the robot in Robot Space even with zero AprilTags visible!
          const inWorld = envKind !== "frc2026";
          const fieldPlaced = liveState.hasPose && liveState.headingDeg !== null;
          mapPointsObj.visible = (inFieldLive || inPovLive) && (inWorld || (fieldPlaced && mapMounted)) && showMapLayer && gpuMapCount > 0;
          depthPointsObj.visible = (inFieldLive || inPovLive) && (inWorld || (fieldPlaced && depthMounted)) && showDepthLayer && gpuDepthCount > 0;
          robotMapPointsObj.visible = (inRobotLive || povLocalMode) && mapMounted && showMapLayer && gpuMapCount > 0;
          robotDepthPointsObj.visible = (inRobotLive || povLocalMode) && depthMounted && showDepthLayer && gpuDepthCount > 0;
          trajLineObj.visible = inFieldLive && showTrajLayer && gpuTrajCount >= 2;
          kfPointsObj.visible = inFieldLive && showTrajLayer && gpuTrajCount > 0;
          // Tag-Space dedicated robot trail renders ONLY in Tag Space (Robot Space has NO robot trackline!).
          tagTrajLineObj.visible = inTagLive && showTrajLayer && gpuTagTrajCount >= 2;
          tagKfPointsObj.visible = inTagLive && showTrajLayer && gpuTagTrajCount > 0;
          controls.maxPolarAngle = inTagLive ? Math.PI * 0.85 : Math.PI * 0.495;
          if (effectiveSpace === "field") {
            controls.minDistance = 0.6;
            controls.maxDistance = 24.0;
          } else {
            controls.minDistance = 0.35;
            controls.maxDistance = 9.0;
          }

          // Apply Coordinate Space worldRoot transform
          let activeFocusTagKey: TagKey | null = null;
          if (effectiveSpace === "field" || effectiveSpace === "robot" || effectiveSpace === "pov") {
            worldRoot.position.set(0, 0, 0);
            worldRoot.rotation.set(0, 0, 0);
            worldRoot.scale.set(1, 1, 1);
            worldRoot.matrixAutoUpdate = true;
            worldRoot.updateMatrixWorld(true);
          } else if (directTagSpace && liveFocusDet) {
            // Direct Tag Space: focused AprilTag sits strictly at (0, 0, 0) facing +X; robot is positioned
            // directly at T_tag_robot = inv(T_robot_cam * T_cam_tag).
            activeFocusTagKey = liveFocusDet.tagKey;
            worldRoot.position.set(0, 0, 0);
            worldRoot.rotation.set(0, 0, 0);
            worldRoot.scale.set(1, 1, 1);
            worldRoot.matrixAutoUpdate = true;
            worldRoot.updateMatrixWorld(true);
          } else {
            // Field-map Tag Space fallback: Fix focused AprilTag strictly at (0, 0, 0) facing +X; transform Robot into tag local frame
            const targetTag = tagMeta.get(focusedTagKey) ?? tagMeta.values().next().value;
            if (targetTag) {
              activeFocusTagKey = targetTag.key;
              worldRoot.matrixAutoUpdate = false;
              targetTag.node.updateMatrix();
              tmpMat.copy(targetTag.node.matrix);
              tmpInv.copy(tmpMat).invert();
              worldRoot.matrix.copy(tmpInv);
              worldRoot.matrixWorldNeedsUpdate = true;
              worldRoot.updateMatrixWorld(true);
            }
          }
          if (inTagLive && activeFocusTagKey !== null && tagTrajKey !== activeFocusTagKey) {
            tagTrajKey = activeFocusTagKey;
            clearTagTrail();
          }

          // Manage TransformControls Gizmo in Tag Map Editor Mode (full 3-axis translate & rotate)
          if (workspaceMode === "editor") {
            if (lastGizmoMode !== gizmoMode || transformControls.mode !== gizmoMode) {
              lastGizmoMode = gizmoMode;
              transformControls.setMode(gizmoMode);
            }
            transformControls.showX = true;
            transformControls.showY = true;
            transformControls.showZ = true;
            transformControls.showE = false;

            const selMeta = selectedTagKey !== null ? tagMeta.get(selectedTagKey) : undefined;
            if (selMeta) {
              if (transformControls.object !== selMeta.node || lastAttachedTagKey !== selectedTagKey) {
                transformControls.attach(selMeta.node);
                lastAttachedTagKey = selectedTagKey;
              }
            } else if (transformControls.object) {
              transformControls.detach();
              lastAttachedTagKey = null;
            }
          } else if (transformControls.object) {
            transformControls.detach();
            lastAttachedTagKey = null;
          }

          // Camera frustums visibility (hide active POV camera's own frustum & chassis clutter!)
          const activePovKey = inPovLive ? (povCamId || rigCams[0]?.id || "") : "";
          for (const [cid, grp] of frustums) {
            const isolatedOut = isolatedCamId !== null && isolatedCamId !== cid;
            grp.visible =
              workspaceMode === "live" &&
              prefs.showFrustums &&
              camView !== cid &&
              activePovKey !== cid &&
              !isolatedOut;
            const outl = camOutlines.get(cid);
            if (outl) {
              (outl.material as InstanceType<typeof THREE.LineBasicMaterial>).opacity = isolatedOut ? 0.18 : 0.95;
            }
          }

          // Draw sightlines & detected AprilTag highlights ONLY from real live board detections!
          seenBy.clear();
          let rayCount = 0;

          // Update dynamic live AprilTag meshes in Robot Space or bench Camera POV (positioned at T_robot_tag).
          const showLiveRobotTags = workspaceMode === "live" && (effectiveSpace === "robot" || povLocalMode);
          liveRobotTagsGroup.visible = showLiveRobotTags;
          for (const entry of liveRobotTagNodes.values()) entry.node.visible = false;

          if (workspaceMode === "live" && liveState.detections.length > 0) {
            for (const det of liveState.detections) {
              if (isolatedCamId !== null && isolatedCamId !== det.camId) continue;
              seenBy.set(det.tagKey, det.camColorInt);

              const meta = tagMeta.get(det.tagKey);
              const anchor = camAnchors.get(det.camId) ?? camAnchors.values().next().value;
              const showRay = effectiveSpace !== "tag" || det.tagKey === activeFocusTagKey;

              if (anchor) {
                anchor.getWorldPosition(tmpCamPos);
              } else {
                robot.getWorldPosition(tmpCamPos);
                tmpCamPos.y += 0.36;
              }

              // In Robot Space, dynamically position & orient each live detected AprilTag in robot local frame!
              if (showLiveRobotTags && det.robotX !== null && det.robotY !== null && det.robotZ !== null) {
                const dyn = ensureLiveRobotTag(det.family, det.tagId, det.tagKey);
                dyn.node.visible = true;
                dyn.node.position.set(det.robotX, det.robotZ, -det.robotY);
                if (det.robotQuat) {
                  const [qw, qx, qy, qz] = det.robotQuat;
                  dyn.node.quaternion.set(qx, qz, -qy, qw);
                } else {
                  // No rotation quaternion reported: orient tag front normal (+X) toward the observing camera.
                  const dx = tmpCamPos.x - det.robotX;
                  const dz = tmpCamPos.z - -det.robotY;
                  dyn.node.rotation.set(0, Math.atan2(-dz, dx), 0);
                }
                (dyn.frame.material as InstanceType<typeof THREE.LineBasicMaterial>).color.setHex(det.camColorInt);
              }

              if (!showRay || rayCount >= MAX_RAYS || !robot.visible) continue;

              let haveTarget = false;
              if (effectiveSpace === "robot" && det.robotX !== null && det.robotY !== null && det.robotZ !== null) {
                tmpTagPos.set(det.robotX, det.robotZ, -det.robotY);
                haveTarget = true;
              } else if (directTagSpace && det.tagKey === activeFocusTagKey) {
                tmpTagPos.set(0, 0, 0);
                haveTarget = true;
              } else if (meta) {
                meta.node.getWorldPosition(tmpTagPos);
                haveTarget = true;
              }

              if (haveTarget) {
                tmpCol.setHex(det.camColorInt);
                const base = rayCount * 6;
                rayPositions[base] = tmpCamPos.x;
                rayPositions[base + 1] = tmpCamPos.y;
                rayPositions[base + 2] = tmpCamPos.z;
                rayPositions[base + 3] = tmpTagPos.x;
                rayPositions[base + 4] = tmpTagPos.y;
                rayPositions[base + 5] = tmpTagPos.z;
                rayColors[base] = tmpCol.r;
                rayColors[base + 1] = tmpCol.g;
                rayColors[base + 2] = tmpCol.b;
                rayColors[base + 3] = tmpCol.r;
                rayColors[base + 4] = tmpCol.g;
                rayColors[base + 5] = tmpCol.b;
                rayCount++;
              }
            }
          }

          // Direct Tag Space origin AprilTag mesh at (0, 0, 0) facing +X.
          if (directTagSpace && liveFocusDet) {
            if (liveFocusTagLoadedKey !== liveFocusDet.tagKey) {
              liveFocusTagLoadedKey = liveFocusDet.tagKey;
              liveFocusPlate.material = getTagPlateMat(liveFocusDet.family, liveFocusDet.tagId);
              liveFocusBadge.material = getTagBadgeMat(liveFocusDet.family, liveFocusDet.tagId);
              liveFocusBadge.scale.set(liveFocusDet.family === "36h11" ? 0.42 : 0.56, 0.18, 1);
            }
            (liveFocusFrame.material as InstanceType<typeof THREE.LineBasicMaterial>).color.setHex(liveFocusDet.camColorInt);
            liveFocusTagNode.visible = true;
          } else {
            liveFocusTagNode.visible = false;
          }

          // Per-tag visibility, selection frames, local RGB axes, badges & animated highlight ring
          let ringMeta: { node: InstanceType<typeof THREE.Group> } | null = null;
          for (const [tkey, meta] of tagMeta) {
            const colInt = seenBy.get(tkey);
            const det = colInt !== undefined;
            const isSel = tkey === selectedTagKey;
            if (workspaceMode === "editor") {
              meta.node.visible = true;
              meta.frame.visible = false;
              meta.selFrame.visible = isSel;
              meta.localAxes.visible = isSel;
              meta.badge.visible = true;
              if (isSel) ringMeta = meta;
            } else if (effectiveSpace === "robot" || povLocalMode) {
              // Static field-map tags are hidden in Robot Space & unlocalized Camera POV; dynamic liveRobotTagNodes render live tags!
              meta.node.visible = false;
              meta.frame.visible = false;
              meta.selFrame.visible = false;
              meta.localAxes.visible = false;
              meta.badge.visible = false;
            } else if (effectiveSpace === "tag") {
              const isFocused = !directTagSpace && tkey === activeFocusTagKey;
              meta.node.visible = isFocused;
              meta.frame.visible = isFocused && det;
              meta.selFrame.visible = isFocused && !det;
              meta.localAxes.visible = false;
              meta.badge.visible = isFocused;
              if (isFocused) ringMeta = meta;
            } else {
              // In Open World Grid environment, show only actively detected tags (zero hardcoded FRC wall tag clutter!)
              const openGridOnly = envKind === "open-grid";
              meta.node.visible = openGridOnly ? det : true;
              meta.frame.visible = det;
              meta.selFrame.visible = isSel && (!openGridOnly || det);
              meta.localAxes.visible = inPovLive && det;
              meta.badge.visible = det || (isSel && !openGridOnly);
              if (isSel && (!openGridOnly || det)) ringMeta = meta;
            }
            if (colInt !== undefined) {
              (meta.frame.material as InstanceType<typeof THREE.LineBasicMaterial>).color.setHex(colInt);
            }
          }
          if (directTagSpace && liveFocusTagNode.visible) {
            ringMeta = { node: liveFocusTagNode };
          }
          // How many field tags this frame draws, on the host for tests (written only when it changes).
          {
            let shown = 0;
            if (tagsGroup.visible && worldRoot.visible) for (const meta of tagMeta.values()) if (meta.node.visible) shown++;
            if (hostEl && hostEl.dataset.tagsShown !== String(shown)) hostEl.dataset.tagsShown = String(shown);
            // The tag this frame draws as selected ("" for none), for tests.
            const sel = selectedTagKey ?? "";
            if (hostEl && hostEl.dataset.selectedTag !== sel) hostEl.dataset.selectedTag = sel;
            // Where each drawn field tag's centre is on the canvas ("key@x,y" in CSS px), so a test clicks a tag
            // with the pointer rather than guessing where one is.
            if (hostEl) {
              const pts: string[] = [];
              if (tagsGroup.visible && worldRoot.visible) {
                camera.updateMatrixWorld();
                const cw = renderer.domElement.clientWidth;
                const ch = renderer.domElement.clientHeight;
                for (const [k, meta] of tagMeta) {
                  if (!meta.node.visible) continue;
                  meta.node.getWorldPosition(tmpTagPos).project(camera);
                  if (Math.abs(tmpTagPos.x) < 1 && Math.abs(tmpTagPos.y) < 1 && tmpTagPos.z < 1) {
                    pts.push(`${k}@${Math.round(((tmpTagPos.x + 1) / 2) * cw)},${Math.round(((1 - tmpTagPos.y) / 2) * ch)}`);
                  }
                }
              }
              const at = pts.join(" ");
              if (hostEl.dataset.tagsAt !== at) hostEl.dataset.tagsAt = at;
            }
          }

          if (ringMeta) {
            focusRingGroup.visible = true;
            focusRingGroup.position.copy(ringMeta.node.position);
            focusRingGroup.quaternion.copy(ringMeta.node.quaternion);
            if (ringAnimating) {
              const phase = (now * 0.0065) % (Math.PI * 2);
              const pulse = 0.5 + 0.5 * Math.sin(phase);
              const outerScale = 1.0 + 0.14 * pulse;
              outerRingMesh.scale.set(1, outerScale, outerScale);
              outerRingMat.opacity = 0.25 + 0.65 * (1 - pulse * 0.55);
              innerRingMat.opacity = 0.8 + 0.2 * pulse;
            } else {
              outerRingMesh.scale.set(1, 1.04, 1.04);
              outerRingMat.opacity = 0.45;
              innerRingMat.opacity = 0.92;
            }
          } else {
            focusRingGroup.visible = false;
          }

          sightlines.visible = workspaceMode === "live" && rayCount > 0;
          if (hostEl && hostEl.dataset.sightlines !== String(rayCount)) hostEl.dataset.sightlines = String(rayCount);
          if (sightlines.visible) {
            rayGeo.attributes.position!.needsUpdate = true;
            rayGeo.attributes.color!.needsUpdate = true;
            rayGeo.setDrawRange(0, rayCount * 2);
          }

          // Handle Space / Mode / Environment / Focused-Tag camera framing transitions
          const envSwitched = layersChanged && !transparentOverlay;
          if (spaceChanged || tagFocusChanged || envSwitched) {
            lastSpace = effectiveSpace;
            lastWorkspaceMode = workspaceMode;
            lastFocusedTagKey = focusedTagKey;
            pendingTagReframe = false;
            focusAnimActive = false;
            positionLightForSpace(showField);

            if (spaceChanged || tagFocusChanged) {
              if (effectiveSpace === "robot") {
                camera.position.set(-2.5, 2.3, 2.7);
                controls.target.set(0.9, 0.45, 0);
              } else if (effectiveSpace === "tag") {
                robot.getWorldPosition(tmpRobotWorld);
                const midX = tmpRobotWorld.x * 0.42;
                const midY = tmpRobotWorld.y * 0.35;
                const midZ = tmpRobotWorld.z * 0.42;
                const span = Math.max(2.6, Math.min(7.2, tmpRobotWorld.length() * 0.85));
                const sideSign = tmpRobotWorld.z >= 0 ? 1 : -1;
                camera.position.set(midX + span * 0.65, Math.max(1.3, midY + span * 0.55), midZ + sideSign * span * 0.85);
                controls.target.set(midX, midY, midZ);
              } else if (effectiveSpace === "field") {
                if (showField) {
                  camera.position.set(FIELD_L * 0.44, 10.2, FIELD_W + 6.4);
                  controls.target.set(FIELD_L * 0.48, 0.3, FIELD_W * 0.5);
                } else {
                  camera.position.set(3.2, 3.6, 4.4);
                  controls.target.set(0, 0.4, 0);
                }
              }
            }
          }

          // Smoothly lerp camera & OrbitControls target when focusing a clicked tag
          if (focusAnimActive && !isOrbiting && !gizmoDragging) {
            const alpha = 1 - Math.exp(-8.5 * dt);
            controls.target.lerp(focusTargetGoal, alpha);
            if (focusMoveCam && camView === "orbit") {
              camera.position.lerp(focusCamGoal, alpha);
            }
            const targetDone = controls.target.distanceToSquared(focusTargetGoal) < 1e-4;
            const camDone = !focusMoveCam || camView !== "orbit" || camera.position.distanceToSquared(focusCamGoal) < 4e-4;
            if (targetDone && camDone) {
              controls.target.copy(focusTargetGoal);
              if (focusMoveCam && camView === "orbit") camera.position.copy(focusCamGoal);
              focusAnimActive = false;
            }
          }

          const lockedCamId = inPovLive
            ? activePovKey || rigCams[0]?.id || "__default__"
            : workspaceMode === "live" && camView !== "orbit" && camView !== "top"
              ? camView
              : "";

          if (lockedCamId) {
            const anchor = camAnchors.get(lockedCamId) ?? camAnchors.values().next().value;
            // A camera with no calibration keeps the current view angle instead of a guessed one.
            const targetFov = inPovLive ? (camFovs[lockedCamId] ?? null) : 56;
            if (targetFov !== null && Math.abs(camera.fov - targetFov) > 0.1) {
              camera.fov = targetFov;
              camera.updateProjectionMatrix();
            }
            if (anchor && robot.visible) {
              robot.updateMatrixWorld(true);
              anchor.getWorldPosition(tmpCamPos);
              anchor.getWorldQuaternion(tmpQuat);
              tmpCamDir.set(0, 0, 1).applyQuaternion(tmpQuat).normalize();
              tmpCamUp.set(0, 1, 0).applyQuaternion(tmpQuat).normalize();
              tmpLookAt.copy(tmpCamPos).addScaledVector(tmpCamDir, 4.0);
              camera.up.copy(tmpCamUp);
              camera.position.copy(tmpCamPos).addScaledVector(tmpCamDir, 0.04);
              camera.lookAt(tmpLookAt);
            } else if (inPovLive) {
              // Fallback default front-mount perspective when no camera mesh anchor exists yet
              robot.updateMatrixWorld(true);
              tmpCamPos.set(0.36, 0.36, 0).applyMatrix4(robot.matrixWorld);
              robot.getWorldQuaternion(tmpQuat);
              tmpCamDir.set(1, 0, 0).applyQuaternion(tmpQuat).normalize();
              tmpCamUp.set(0, 1, 0).applyQuaternion(tmpQuat).normalize();
              tmpLookAt.copy(tmpCamPos).addScaledVector(tmpCamDir, 4.0);
              camera.up.copy(tmpCamUp);
              camera.position.copy(tmpCamPos);
              camera.lookAt(tmpLookAt);
            }
          } else {
            if (Math.abs(camera.fov - 46) > 0.1) {
              camera.fov = 46;
              camera.updateProjectionMatrix();
            }
            camera.up.set(0, 1, 0);
            if (camView === "top") {
              if (lastCamView !== "top") {
                focusAnimActive = false;
                const cx = showField ? FIELD_L / 2 : 0;
                const cz = showField ? FIELD_W / 2 : 0;
                camera.position.set(cx, showField ? 17.5 : 7.5, cz + 0.01);
                controls.target.set(cx, 0, cz);
              }
              prevCamPos.copy(camera.position);
              prevTarget.copy(controls.target);
              controls.update();
              if (!isOrbiting && !focusAnimActive) {
                const movedSq = prevCamPos.distanceToSquared(camera.position) + prevTarget.distanceToSquared(controls.target);
                if (movedSq < 1e-8) dampingActive = false;
              }
            } else {
              if (lastCamView !== "orbit" || (spaceChanged && lastSpace === "pov")) {
                focusAnimActive = false;
                if (showField) {
                  camera.position.set(FIELD_L * 0.44, 10.2, FIELD_W + 6.4);
                  controls.target.set(FIELD_L * 0.48, 0.3, FIELD_W * 0.5);
                } else if (effectiveSpace === "robot") {
                  camera.position.set(-2.5, 2.3, 2.7);
                  controls.target.set(0.9, 0.45, 0);
                } else if (effectiveSpace === "field") {
                  camera.position.set(3.2, 3.6, 4.4);
                  controls.target.set(0, 0.4, 0);
                } else {
                  camera.position.set(2.8, 1.5, 3.0);
                  controls.target.set(0.4, -0.3, 0);
                }
              }
              prevCamPos.copy(camera.position);
              prevTarget.copy(controls.target);
              controls.update();
              if (!isOrbiting && !focusAnimActive) {
                const movedSq = prevCamPos.distanceToSquared(camera.position) + prevTarget.distanceToSquared(controls.target);
                if (movedSq < 1e-8) dampingActive = false;
              }
            }
          }
          lastCamView = camView;

          if (shadowDirty && renderer.shadowMap.enabled) {
            renderer.shadowMap.needsUpdate = true;
            shadowDirty = false;
          }
          const showMeasureOverlay = workspaceMode === "live" && (measureMode || measurements.length > 0);
          measureOverlay.group.visible = showMeasureOverlay;
          if (showMeasureOverlay) {
            measureOverlay.updateFrame(camera, measureMode, measurePendingA, measureHover);
          }
          renderer.render(scene, camera);
          if (showMeasureOverlay && hostEl) {
            projectedMeasureLabels = measureOverlay.projectLabels(
              camera,
              hostEl.clientWidth,
              hostEl.clientHeight,
              measurements,
              measureMode,
              measurePendingA,
              measureHover,
            );
            projectedHoverFor = hoverPickedFor;
          } else if (projectedMeasureLabels.length > 0) {
            projectedMeasureLabels = [];
          }

          if (workspaceMode === "live" && effectiveSpace === "tag" && robot.visible) {
            robot.getWorldPosition(tmpRobotWorld);
            const nextX = round2(tmpRobotWorld.x);
            const nextY = round2(-tmpRobotWorld.z);
            const nextZ = round2(tmpRobotWorld.y);
            const nextD = round2(tmpRobotWorld.length());
            if (
              robotInTagPose === null ||
              robotInTagPose.x !== nextX ||
              robotInTagPose.y !== nextY ||
              robotInTagPose.z !== nextZ ||
              robotInTagPose.distM !== nextD
            ) {
              robotInTagPose = { x: nextX, y: nextY, z: nextZ, distM: nextD };
            }
          } else if (robotInTagPose !== null) {
            robotInTagPose = null;
          }
          const stillActive =
            needsRender ||
            gizmoDragging ||
            isOrbiting ||
            dampingActive ||
            focusAnimActive ||
            now < ringPulseUntil;
          // Asked for only when nothing has asked yet: the controls' "change" during update() above asks through
          // `scheduleLoop`, and a second request here ran a second loop after every pass the camera moved.
          if (stillActive && !raf && wantRun()) {
            raf = requestAnimationFrame(loop);
          }
        }

        scheduleLoop = () => {
          if (!raf && wantRun()) {
            lastStepMs = performance.now();
            raf = requestAnimationFrame(loop);
          }
        };

        const syncRun = () => {
          if (wantRun()) {
            markDirty(false);
          } else if (raf) {
            cancelAnimationFrame(raf);
            raf = 0;
          }
        };
        syncActiveFn = syncRun;
        const io = new IntersectionObserver(([entry]) => {
          inView = entry?.isIntersecting ?? true;
          syncRun();
        });
        io.observe(hostEl);
        document.addEventListener("visibilitychange", syncRun);
        const unwatchGl = watchGlContext(renderer.domElement, hostEl, {
          lost: () => {
            glLost = true;
            syncRun();
          },
          restored: () => {
            glLost = false;
            syncRun();
          },
        });
        syncRun();

        teardown = () => {
          unwatchGl();
          cancelAnimationFrame(raf);
          raf = 0;
          scheduleLoop = () => {};
          markDirtyFn = null;
          syncActiveFn = null;
          resizeThreeFn = null;
          rebuildCamsFn = null;
          uploadMapPointsFn = null;
          uploadDepthPointsFn = null;
          uploadTrajPointsFn = null;
          uploadTagTrajPointsFn = null;
          mapGeo.dispose();
          mapPointsMat.dispose();
          depthGeo.dispose();
          depthPointsMat.dispose();
          trajGeo.dispose();
          trajLineMat.dispose();
          kfPointsMat.dispose();
          io.disconnect();
          document.removeEventListener("visibilitychange", syncRun);
          renderer.domElement.removeEventListener("pointerdown", onDomDown);
          renderer.domElement.removeEventListener("pointermove", onDomMove);
          renderer.domElement.removeEventListener("pointerleave", onDomLeave);
          renderer.domElement.removeEventListener("pointerup", onDomUp);
          syncMeasureLockedFn = null;
          refreshMeasureHoverFn = null;
          cadSnapIndex.clear();
          robotSnapIndex.clear();
          measureOverlay.dispose();
          ro.disconnect();
          transformControls.detach();
          scene.remove(gizmoHelper);
          transformControls.dispose();
          controls.dispose();
          studio.dispose();
          floorTex.dispose();
          lowCarpetMat.dispose();
          selFrameMat.dispose();
          innerRingGeo.dispose();
          innerRingMat.dispose();
          outerRingGeo.dispose();
          outerRingMat.dispose();
          for (const mat of tagPlateMatCache.values()) mat.dispose();
          for (const tex of tagTexCache.values()) tex.dispose();
          for (const mat of badgeMatCache.values()) mat.dispose();
          for (const tex of badgeTexCache.values()) tex.dispose();
          disposeStudioObject(scene);
          renderer.dispose();
          renderer.forceContextLoss();
          renderer.domElement.remove();
        };
      } catch {
        if (!gone) webglFailed = true;
      }
    })();

    return () => {
      gone = true;
      clearNotice();
      window.removeEventListener("keydown", onKeyDown);
      window.removeEventListener("keyup", onKeyUp);
      window.removeEventListener("blur", onWindowBlur);
      teardown();
    };
  });
</script>

<section
  class="panel fill field-ws"
  class:embedded
  style="min-height:0;overflow:hidden"
  data-workspace="field"
  data-env-kind={envKind}
  data-field-visible={showFieldLayer && envKind === "frc2026" ? "1" : "0"}
>
  <div class="ph field-ph">
    {#if hasLivePose}
      <span class="chip ok mono" data-loc-status="live">
        X {pose.x.toFixed(2)}m · Y {pose.y.toFixed(2)}m · {fmtOr(pose.headingDeg, 0, "°")}
      </span>
      {#if poseSource}
        <span
          class="chip {poseSource === 'vision+imu' ? 'ok' : poseSource === 'imu_coast' ? 'warn' : 'neu'} mono"
          data-pose-source={poseSource}
          title={poseImuFused === null ? undefined : poseImuFused ? "Vision pose fused with live Lemnos IMU" : "Vision-only pose"}
        >
          {poseSource === "vision+imu" ? "Vision + IMU" : poseSource === "imu_coast" ? "IMU Coast" : "Vision"}
        </span>
      {/if}
    {:else}
      <span class="chip neu mono" data-loc-status="standby">
        <span class="dot off"></span>{detections.length > 0 ? `${pose.visibleTags.length} tag${pose.visibleTags.length === 1 ? "" : "s"} · No field pose` : "Standby · No live pose"}
      </span>
    {/if}
    {#if workspaceMode === "live" && activeMountChip}
      <button
        type="button"
        class="chip {activeMountChip.unsynced ? 'warn' : 'neu'} mono mount-chip-btn"
        data-active-mount-chip
        title={activeMountChip.unsynced
          ? "Active camera mount differs from board's saved mount — click to Sync or Reset angles in Camera Rig"
          : "Active camera mount extrinsics — click to inspect or edit in Camera Rig"}
        onclick={() => {
          rigPanelEl?.scrollIntoView({ behavior: "smooth", block: "nearest" });
        }}
      >
        {#if activeMountChip.unsynced}<span class="dot warn"></span>{/if}{activeMountChip.text}
      </button>
    {/if}
    <span class="sp"></span>

    {#if workspaceMode === "live"}
      <select
        class="sel env-sel"
        aria-label="Localization environment"
        title="Optional world environment layer (FRC field, open metric grid, or custom tags)"
        data-env-select
        value={envKind}
        onchange={(e) => setEnvironment((e.currentTarget as HTMLSelectElement).value as EnvironmentKind)}
      >
        <option value="frc2026">FRC 2026 REBUILT</option>
        <option value="open-grid">Empty 3D Space (Live Mapping)</option>
        <option value="custom-tags">Custom Tag Map</option>
      </select>

      <div class="seg" role="radiogroup" aria-label="Coordinate space" data-coord-space>
        <button type="button" class:on={coordSpace === "field"} data-space="field" onclick={() => setCoordSpace("field")}>
          {envKind === "frc2026" ? "Field" : "World"}
        </button>
        <button type="button" class:on={coordSpace === "robot"} data-space="robot" onclick={() => setCoordSpace("robot")}>Robot</button>
        <button type="button" class:on={coordSpace === "tag"} data-space="tag" onclick={() => setCoordSpace("tag")}>Tag</button>
        <button type="button" class:on={coordSpace === "pov"} data-space="pov" onclick={() => setCoordSpace("pov")}>Camera POV</button>
      </div>
    {:else}
      <div class="history-btns" data-editor-history>
        <button
          type="button"
          class="btn sm quiet"
          disabled={undoStack.length === 0}
          onclick={undo}
          title="Undo last map edit (Ctrl+Z / Cmd+Z)"
          data-undo-btn
        >
          ↶ Undo{#if undoStack.length > 0}<span class="mono hist-cnt">({undoStack.length})</span>{/if}
        </button>
        <button
          type="button"
          class="btn sm quiet"
          disabled={redoStack.length === 0}
          onclick={redo}
          title="Redo last undone map edit (Ctrl+Shift+Z / Cmd+Shift+Z)"
          data-redo-btn
        >
          ↷ Redo{#if redoStack.length > 0}<span class="mono hist-cnt">({redoStack.length})</span>{/if}
        </button>
      </div>
      <div class="seg" role="radiogroup" aria-label="3D Gizmo mode" data-gizmo-mode>
        <button type="button" class:on={gizmoMode === "translate"} onclick={() => { gizmoMode = "translate"; markDirtyFn?.(false); }}>
          <Icon name="move" />Move (T)
        </button>
        <button type="button" class:on={gizmoMode === "rotate"} onclick={() => { gizmoMode = "rotate"; markDirtyFn?.(false); }}>
          <Icon name="retry" />Rotate (R)
        </button>
      </div>
    {/if}

    <!-- Top Mode Toggle: Live | Map Editor -->
    <div class="seg" role="radiogroup" aria-label="Workspace mode" data-view-mode>
      <button type="button" class:on={workspaceMode === "live"} onclick={() => setWorkspaceMode("live")}>
        Live
      </button>
      <button type="button" class:on={workspaceMode === "editor"} onclick={() => setWorkspaceMode("editor")}>
        Map Editor
      </button>
    </div>

    {#if workspaceMode === "live"}
      <button
        type="button"
        class="btn sm {measureMode ? 'pri' : 'quiet'}"
        data-measure-toggle
        aria-pressed={measureMode}
        title="3D Tape Measure (M) — Click any two points, tags, robot, or field CAD (Esc to exit)"
        onclick={toggleMeasureMode}
      >
        <Icon name="ruler" />Measure{#if measurements.length > 0}<span class="mono m-cnt">{measurements.length}</span>{/if}
      </button>
    {/if}

    <button
      type="button"
      class="btn sm {showAssets ? 'pri' : 'quiet'}"
      title="Custom 3D Field Assets & AprilTag JSON"
      onclick={() => (showAssets = !showAssets)}
    >
      <Icon name="upload" />Assets
    </button>
    {#if !embedded}
      <PrefsControls showQuality={true} compact={true} />
    {/if}
  </div>

  <RobotImport
    {boardId}
    {boardName}
    boardCameras={realCameras.map((cam) => ({ camera: styxIdOf(cam), label: cameraTitle(cam) }))}
  />
  {#if showAssets}
    <!-- Field Assets Modal (never shifts or shrinks the 3D viewport) -->
    <div
      class="asset-modal-bg"
      role="dialog"
      aria-modal="true"
      aria-label="Custom 3D Field Assets"
      tabindex="-1"
      onclick={(e) => {
        if (e.target === e.currentTarget) showAssets = false;
      }}
      onkeydown={(e) => {
        if (e.key === "Escape") showAssets = false;
      }}
    >
      <div class="asset-modal">
        <div class="ph">
          <h2>Spatial Map Assets &amp; AprilTag Layout</h2>
          <span class="sp"></span>
          <button type="button" class="btn sm quiet" onclick={() => (showAssets = false)}>Close</button>
        </div>
        <div class="asset-modal-body">
          <div class="faint" style="font-size:12px">
            Active layout: <b class="mono">{activeLayoutName}</b> ({tags.length} tags)
          </div>
          <div class="row" style="gap:6px;flex-wrap:wrap">
            {#each FRC2026_LAYOUT_PRESETS as preset (preset.id)}
              <button
                type="button"
                class="btn sm {activeLayoutName === preset.label ? 'pri' : 'quiet'}"
                data-layout-preset={preset.id}
                onclick={() => applyLayoutPreset(preset)}
              >
                {preset.label}
              </button>
            {/each}
          </div>
          <label class="asset-drop">
            <Icon name="upload" />
            <div>
              <b>Custom 3D Field Model (.glb / .gltf)</b>
              <div class="faint">Overlay an official CAD field mesh on the arena floor</div>
            </div>
            <input type="file" accept=".glb,.gltf" style="display:none" onchange={handleGlbUpload} />
          </label>
          <div class="asset-drop" data-robot-upload>
            <Icon name="upload" />
            <button type="button" class="asset-pick" data-robot-import onclick={chooseRobotCad}>
              <b>Robot Model (.step / .glb)</b>
              <div class="faint">{robotModel ? robotModel.name : "Your robot's CAD, drawn in place of Atlas's robot"}</div>
            </button>
            {#if robotModel}
              <button type="button" class="btn sm" data-robot-builtin onclick={() => void useBuiltInRobot()}>Use built-in robot</button>
            {/if}
          </div>
          <label class="asset-drop">
            <Icon name="upload" />
            <div>
              <b>Custom Field Floor Map (.png / .jpg / .webp)</b>
              <div class="faint">Replace the top-down arena carpet texture</div>
            </div>
            <input type="file" accept="image/png,image/jpeg,image/webp" style="display:none" onchange={handleFloorMapUpload} />
          </label>
          <label class="asset-drop">
            <Icon name="upload" />
            <div>
              <b>Import AprilTag Map (.json)</b>
              <div class="faint">Supports WPILib AprilTagFieldLayout &amp; simple tag JSON</div>
            </div>
            <input type="file" accept=".json" style="display:none" onchange={handleTagJsonUpload} />
          </label>
        </div>
      </div>
    </div>
  {/if}

  {#if !embedded}
    <ActivePipelinesBar {boardId} currentTab="field" {onNavigate} />
  {/if}

  {#if notice}
    <Notice tone={notice.tone} text={notice.text} style="margin:6px 10px 0" ondismiss={clearNotice} />
  {/if}

  <div class="field-split" class:editor-mode={workspaceMode === "editor"}>
    <div class="field-stage" class:pov-split={workspaceMode === "live" && coordSpace === "pov" && povVideoMode === "split"}>
      {#if webglFailed}
        <div class="empty-box" style="margin:auto">
          <div>
            {#if hasLivePose}
              WebGL unavailable in this renderer. Live Pose: X {pose.x.toFixed(2)} m, Y {pose.y.toFixed(2)} m ({boardName}).
            {:else}
              WebGL unavailable in this renderer. No live localization poses on {boardName}.
            {/if}
          </div>
        </div>
      {:else}
        {#if workspaceMode === "live" && coordSpace === "pov" && povVideoMode === "split"}
          <div class="pov-split-video" data-pov-split-video>
            {#if povLiveSrc}
              <img src={povLiveSrc} alt="Live camera feed ({activePovCam?.label ?? 'camera'})" />
            {:else}
              <div class="empty-box"><div>Waiting for live camera stream ({activePovCam?.label ?? "camera"})…</div></div>
            {/if}
            <div class="pov-split-tag mono">
              <span class="dot {povLiveSrc ? 'ok' : 'off'}"></span>
              <span data-pov-kind>{isReplay(activePovBoardCam) ? "REPLAY" : "LIVE"} 2D · {activePovCam?.label ?? "Camera"}</span>
              {#if povLiveFps > 0}<span class="faint">· {povLiveFps} fps</span>{/if}
            </div>
          </div>
        {/if}

        <div class="pov-3d-wrap">
          {#if workspaceMode === "live" && coordSpace === "pov" && povVideoMode === "overlay" && povLiveSrc}
            <img
              class="pov-video-bg"
              src={povLiveSrc}
              alt="Live camera backdrop"
              style="opacity:{povOverlayOpacity}"
              data-pov-overlay-bg
            />
          {/if}
          <div
            class="three-host"
            class:measure-cursor={workspaceMode === "live" && measureMode}
            data-robot-model={robotDrawn}
            data-cad-cameras={cadCams.length}
            data-cad-parts={cadPartsDrawn}
            data-cad-boards={cadBoardsDrawn}
            data-cones={drawnCones}
            data-cone-floors={drawnFloors}
            bind:this={hostEl}
          ></div>

          {#if workspaceMode === "live" && projectedMeasureLabels.length > 0}
            <div class="measure-labels" aria-hidden="true">
              {#each projectedMeasureLabels as lbl (lbl.id)}
                {#if lbl.kind === "hover"}
                  <div
                    class="m-hover-chip mono"
                    class:is-freehand={lbl.snapKind === "freehand"}
                    style="left:{lbl.xPx.toFixed(1)}px;top:{lbl.yPx.toFixed(1)}px"
                    data-measure-hover
                    data-hover-for={projectedHoverFor}
                    data-snap-kind={lbl.snapKind ?? "floor"}
                  >
                    <span class="m-glyph" style="color:{snapColorCss(lbl.snapKind ?? 'floor')}">{lbl.glyph ?? snapGlyph(lbl.snapKind ?? "floor")}</span>
                    {lbl.text}
                  </div>
                {:else}
                  <div
                    class="m-pill mono"
                    class:is-preview={lbl.kind === "preview"}
                    style="left:{lbl.xPx.toFixed(1)}px;top:{lbl.yPx.toFixed(1)}px"
                    data-measure-label={lbl.kind}
                  >
                    <span class="m-pill-val">{lbl.text}</span>
                    {#if lbl.sub}
                      <span class="m-pill-sub">{lbl.sub}</span>
                    {/if}
                  </div>
                {/if}
              {/each}
            </div>
          {/if}
        </div>

        {#if workspaceMode === "live" && (measureMode || measurements.length > 0)}
          <div class="measure-drawer mono" data-measure-drawer>
            <div class="md-head">
              <Icon name="ruler" />
              <b>3D MEASURE</b>
              {#if measureMode}
                <button
                  type="button"
                  class="md-snap-pill"
                  class:is-on={effectiveSnap}
                  class:is-shift={shiftHeld}
                  data-measure-snap-toggle
                  data-snap-active={effectiveSnap ? "1" : "0"}
                  title="Toggle CAD corner / midpoint / edge & tag snapping (or hold Shift for temporary freehand)"
                  onclick={toggleMeasureSnap}
                >
                  {#if shiftHeld}
                    Freehand (Shift)
                  {:else}
                    Snap: {snapEnabled ? "On" : "Off"}
                  {/if}
                </button>
              {/if}
              <span class="sp"></span>
              {#if measurements.length > 0}
                <button type="button" class="md-act" data-measure-clear onclick={clearMeasurements}>Clear</button>
              {/if}
              {#if measureMode}
                <button type="button" class="md-act" onclick={toggleMeasureMode} title="Exit Measure mode (Esc)">Done</button>
              {/if}
            </div>
            {#if measureMode}
              <div class="md-sub-hint">
                {measurePendingA
                  ? `From ${measurePendingA.label} → click Point B · Hold Shift for freehand`
                  : "Snap to ◆ Corner, ▲ Midpoint, ━ Edge, or ◎ Tag · Hold Shift for freehand"}
              </div>
            {/if}
            {#if measurements.length > 0}
              <div class="md-list">
                {#each measurements as entry (entry.id)}
                  <div class="md-row" data-measure-entry>
                    <div class="md-main">
                      <span class="md-route">
                        <span class="m-dot" style="background:{snapColorCss(entry.a.kind)}"></span>
                        {entry.a.label}
                        <span class="faint">→</span>
                        <span class="m-dot" style="background:{snapColorCss(entry.b.kind)}"></span>
                        {entry.b.label}
                      </span>
                      <span class="md-total">{formatMeters(entry.dist3d)} <span class="faint">({formatInches(entry.dist3d)})</span></span>
                    </div>
                    <div class="md-deltas faint">
                      <span>2D {formatMeters(entry.dist2d)}</span>
                      <span>ΔX {formatSignedMeters(entry.dx)}</span>
                      <span>ΔY {formatSignedMeters(entry.dy)}</span>
                      <span>ΔZ {formatSignedMeters(entry.dz)}</span>
                    </div>
                    <button
                      type="button"
                      class="md-del"
                      title="Remove measurement"
                      aria-label="Remove measurement"
                      onclick={() => deleteMeasurement(entry.id)}
                    >×</button>
                  </div>
                {/each}
              </div>
            {/if}
          </div>
        {/if}

        {#if workspaceMode === "live" && !hasLivePose && detections.length === 0 && mapPointCount === 0 && depthPointCount === 0}
          <div class="loc-standby" data-loc-standby>
            <div class="loc-standby-row">
              <span class="dot off"></span>
              <b>No live localization poses</b>
            </div>
            <div class="faint">
              {#if activeGraphName}
                Pipeline <span class="mono">{activeGraphName}</span> is running on {boardName}, waiting for AprilTag detections with 3D poses.
              {:else}
                Start an AprilTag Pose pipeline or calibrate a camera on {boardName} to stream live 3D localization.
              {/if}
            </div>
            {#if onNavigate}
              <div class="loc-standby-acts">
                <button type="button" class="btn sm pri" onclick={() => onNavigate("pipelines")}>
                  <Icon name="bolt" />Open Pipelines
                </button>
                <button type="button" class="btn sm" onclick={() => onNavigate("calibration")}>
                  <Icon name="gear" />Calibration &amp; Mount
                </button>
              </div>
            {/if}
          </div>
        {/if}

        {#if workspaceMode === "editor"}
          <div class="stage-badge mono">
            <span class="dot acc"></span>
            <b>MAP EDITOR</b>
            {#if selectedTag}
              <span class="faint">·</span>
              <span>#{selectedTag.id} ({tagFamilyLabel(selectedTag.family)})</span>
              <span class="faint">({selectedTag.x.toFixed(2)}, {selectedTag.y.toFixed(2)}, {selectedTag.z.toFixed(2)}m · R {selectedTag.roll}° P {selectedTag.pitch}° Y {selectedTag.yaw}°)</span>
            {/if}
            <span class="faint">·</span>
            <span style="color:var(--accent-text)">{gizmoMode === "translate" ? "TRANSLATE [T]" : "ROTATE [R]"}</span>
          </div>
        {:else if coordSpace !== "field"}
          <div class="stage-badge mono">
            <span class="dot {hasLivePose || detections.length > 0 ? 'ok' : 'off'}"></span>
            {#if coordSpace === "robot"}
              <b>ROBOT FRAME</b>
              <span class="faint">· Origin (0,0,0) facing +X · {pose.visibleTags.length} live tag{pose.visibleTags.length === 1 ? "" : "s"}</span>
            {:else if coordSpace === "pov"}
              <b>CAMERA POV · {activePovCam?.label ?? "Camera"}</b>
              <span class="faint">· VFOV {fmtOr(activePovFovDeg, 0, "°")}{activePovLens?.nominal ? " · nominal lens, not calibrated" : ""} · {povVideoMode === "overlay" ? "3D Overlay" : povVideoMode === "split" ? "Split Video" : "3D Only"}</span>
            {:else}
              <b>TAG #{focusedTag?.id ?? 1}{focusedTag && focusedTag.family !== "36h11" ? ` (${tagFamilyLabel(focusedTag.family)})` : ""} FRAME</b>
              {#if hasLivePose}
                <span class="faint">· Tag fixed at (0,0,0) +X · Robot Δ({fmtOr(liveRobotInTag?.x, 2)}, {fmtOr(liveRobotInTag?.y, 2)}, {fmtOr(liveRobotInTag?.z, 2, "m")})</span>
              {:else}
                <span class="faint">· Tag fixed at (0,0,0) +X · Waiting for live pose</span>
              {/if}
            {/if}
          </div>
        {/if}

        <div class="field-hud mono">
          {#if workspaceMode === "editor"}
            <div>
              <b>{boardName}</b> · TAG MAP EDITOR · {activeLayoutName} ({tags.length} tags)
            </div>
            <div class="faint">
              Drag 3D gizmo · T (Translate) / R (3-Axis Rotate) · Ctrl+Z / Ctrl+Shift+Z (Undo / Redo)
            </div>
          {:else}
            <div>
              <b>{boardName}</b> · {coordSpace.toUpperCase()} SPACE · {tags.length} tags ·
              <span style="color:{pose.visibleTags.length > 0 ? 'var(--ok)' : 'var(--fg-muted)'}">
                {pose.visibleTags.length > 0
                  ? `Tracking: ${pose.visibleTags.map((k) => (k.startsWith("36h11:") ? `#${k.slice(6)}` : k.replace(":", " #"))).join(", ")}`
                  : depthPointCount > 0 || mapPointCount > 0
                    ? "3D Cloud Live"
                    : "Standby"}
              </span>
              {#if depthPointCount > 0 || mapPointCount > 0}
                <span data-hud-cloud-stats style="color:var(--accent-text)">
                  {#if depthPointCount > 0} · Depth {depthPointCount.toLocaleString()} pts{/if}{#if mapPointCount > 0} · Map {mapPointCount.toLocaleString()} pts{/if}
                </span>
              {/if}
            </div>
            <div class="faint">
              {#if coordSpace === "robot"}
                Robot at (0, 0, 0) +X · Live AprilTag poses from board · Drag: Orbit · Scroll: Zoom
              {:else if coordSpace === "tag"}
                Tag #{focusedTag?.id ?? 1} at (0, 0, 0) +X · Live robot pose relative to tag · RGB = XYZ
              {:else}
                Click AprilTag to inspect · Drag: Orbit · Scroll: Zoom
              {/if}
            </div>
          {/if}
        </div>
      {/if}
    </div>

    <!-- Floating Translucent Overlay Drawer: Live Localization Telemetry OR Dedicated AprilTag Map Editor -->
    <aside class="field-dock" class:editor-drawer={workspaceMode === "editor"} class:live-drawer={workspaceMode === "live"}>
      {#if workspaceMode === "live"}
        <!-- Viewpoint & Scene Layers (moved out of header for a clean single-row topbar) -->
        <div class="fd-sec">
          <div class="fd-head">
            <b>View &amp; Layers</b>
            <span class="sp"></span>
            {#if poseRateHz !== null}
              <span class="chip neu mono">{poseRateHz.toFixed(1)} Hz</span>
            {/if}
            {#if poseInlierTags !== null || poseRmsPx !== null}
              <span class="chip neu mono" data-pose-quality>
                {#if poseInlierTags !== null}{poseInlierTags}t{/if}{#if poseInlierTags !== null && poseRmsPx !== null} · {/if}{#if poseRmsPx !== null}{poseRmsPx.toFixed(1)}px{/if}
              </span>
            {/if}
            <button
              type="button"
              class="btn sm {prefs.showFrustums ? '' : 'quiet'}"
              style="height:20px;padding:0 6px"
              title="Show or hide camera FOV frustum cones"
              onclick={() => { setPref("showFrustums", !prefs.showFrustums); markDirtyFn?.(false); }}
            >
              <Icon name={prefs.showFrustums ? "eye" : "eyeOff"} />FOV
            </button>
          </div>
          <div class="dock-seg-row" role="radiogroup" aria-label="Camera viewpoint">
            <button type="button" class="dock-pill" class:on={camView === "orbit"} onclick={() => { camView = "orbit"; markDirtyFn?.(false); }}>Orbit</button>
            <button type="button" class="dock-pill" class:on={camView === "top"} onclick={() => { camView = "top"; markDirtyFn?.(false); }}>Top</button>
            {#each rigCams as c (c.id)}
              <button type="button" class="dock-pill" class:on={camView === c.id} onclick={() => { camView = c.id; markDirtyFn?.(false); }}>
                <span class="cam-swatch" style="background:{c.colorHex}"></span><span class="ell">{c.label}</span>
              </button>
            {/each}
          </div>
          <div class="dock-seg-row" role="group" aria-label="3D scene layers" data-loc-layers>
            <button
              type="button"
              class="dock-pill"
              class:on={showFieldLayer}
              data-layer="field"
              title="Toggle FRC arena field geometry"
              onclick={() => setEnvironment(showFieldLayer ? "open-grid" : "frc2026")}
            >Field</button>
            <button
              type="button"
              class="dock-pill"
              class:on={showMapLayer}
              data-layer="map"
              title="Toggle live sparse 3D map point cloud"
              onclick={() => { showMapLayer = !showMapLayer; markDirtyFn?.(false); }}
            >3D Map</button>
            <button
              type="button"
              class="dock-pill"
              class:on={showDepthLayer}
              data-layer="depth"
              title="Toggle live stereo / dense depth point cloud"
              onclick={() => { showDepthLayer = !showDepthLayer; markDirtyFn?.(false); }}
            >Depth</button>
            <button
              type="button"
              class="dock-pill"
              class:on={showTrajLayer}
              data-layer="trajectory"
              title="Toggle robot keyframe trajectory trail"
              onclick={() => { showTrajLayer = !showTrajLayer; markDirtyFn?.(false); }}
            >Trail</button>
            {#if cadCams.length > 0}
              <button
                type="button"
                class="dock-pill"
                class:on={showCadParts}
                data-layer="cad-parts"
                onclick={() => { cadParts.shown = !cadParts.shown; markDirtyFn?.(false); }}
              >CAD cameras</button>
            {/if}
          </div>
        </div>

        {#if coordSpace === "pov"}
          <!-- Per-Camera Perspective View (Camera POV) Controls -->
          <div class="fd-sec" data-pov-panel>
            <div class="fd-head">
              <b>Camera Perspective (POV)</b>
              <span class="sp"></span>
              <span class="chip acc mono" data-pov-fov>VFOV {fmtOr(activePovFovDeg, 0, "°")}{activePovLens?.nominal ? " · nominal" : ""}</span>
            </div>
            <select
              class="sel mono"
              aria-label="Camera POV source"
              data-pov-cam
              value={activePovCam?.id ?? ""}
              onchange={(e) => {
                povCamId = (e.currentTarget as HTMLSelectElement).value;
                markDirtyFn?.(false);
              }}
            >
              {#each povCamOptions as c (c.id)}
                {@const mc = asMountedRigCam(c)}
                <option value={c.id}>{c.label}{mc ? ` (${mc.x.toFixed(2)}, ${mc.y.toFixed(2)}, ${mc.z.toFixed(2)}m)` : ""}</option>
              {/each}
            </select>
            <div class="dock-seg-row" role="radiogroup" aria-label="Camera POV live video mode" data-pov-video-mode>
              <button type="button" class="dock-pill" class:on={povVideoMode === "overlay"} data-pov-mode="overlay" onclick={() => { povVideoMode = "overlay"; markDirtyFn?.(false); }}>3D Overlay</button>
              <button type="button" class="dock-pill" class:on={povVideoMode === "split"} data-pov-mode="split" onclick={() => { povVideoMode = "split"; markDirtyFn?.(false); }}>Split View</button>
              <button type="button" class="dock-pill" class:on={povVideoMode === "off"} data-pov-mode="off" onclick={() => { povVideoMode = "off"; markDirtyFn?.(false); }}>3D Only</button>
            </div>
            {#if povVideoMode === "overlay"}
              <label class="pov-opacity-row mono">
                <span class="faint">Video Opacity</span>
                <input type="range" min="0.2" max="1" step="0.05" bind:value={povOverlayOpacity} />
                <span>{Math.round(povOverlayOpacity * 100)}%</span>
              </label>
            {/if}
          </div>
        {/if}

        {#if coordSpace === "tag"}
          <!-- Tag Space Focus Panel -->
          <div class="fd-sec">
            <div class="fd-head">
              <b>Focused Tag Frame</b>
              <span class="sp"></span>
              <span class="chip acc mono">Tag #{focusedTag?.id ?? 1}</span>
            </div>
            <select
              class="sel mono"
              aria-label="Focused AprilTag"
              data-focus-tag
              value={focusedTagKey}
              onchange={(e) => {
                const key = (e.currentTarget as HTMLSelectElement).value;
                if (key) {
                  focusedTagKey = key;
                  selectedTagKey = key;
                  reframeTagSpaceFn?.();
                }
              }}
            >
              {#each tags as t (tagKeyOf(t))}
                {@const tkey = tagKeyOf(t)}
                <option value={tkey}>
                  Tag #{t.id} ({tagFamilyLabel(t.family)}) — ({t.x.toFixed(2)}, {t.y.toFixed(2)}, {t.z.toFixed(2)}m){visibleTagSet.has(tkey) ? " ● Live" : ""}
                </option>
              {/each}
            </select>
            <div class="frame-kv mono">
              <span>Robot ΔX: <b>{fmtOr(liveRobotInTag?.x, 2, "m")}</b></span>
              <span>ΔY: <b>{fmtOr(liveRobotInTag?.y, 2, "m")}</b></span>
              <span>ΔZ: <b>{fmtOr(liveRobotInTag?.z, 2, "m")}</b></span>
              <span>Range: <b>{fmtOr(liveRobotInTag?.distM, 2, "m")}</b></span>
            </div>
          </div>
        {/if}

        <!-- Live 3D Map & Stereo Depth Telemetry -->
        <div class="fd-sec" data-mapping-panel>
          <div class="fd-head">
            <b>3D Map &amp; Stereo Depth</b>
            <span class="sp"></span>
            {#if mapStateLabel}
              <span class="chip {mapStateLabel === 'tracking' || mapStateLabel === 'relocalized' ? 'ok' : mapStateLabel === 'lost' ? 'err' : 'warn'} mono" data-map-state>
                {mapStateLabel}
              </span>
            {:else if hasDepthStream}
              <span class="chip ok mono" data-map-state data-depth-source={depthSource}
                >{depthSource ? DEPTH_SOURCE_LABEL[depthSource] : "depth"} live{depthHz ? ` · ${depthHz.toFixed(1)} fps` : ""}</span
              >
            {:else}
              <span class="chip neu mono" data-map-state>Standby</span>
            {/if}
          </div>
          <div class="map-kv mono">
            <span>Map pts: <b data-map-pts>{mapPointCount || "—"}</b></span>
            <span>Depth pts: <b data-depth-pts>{hasDepthStream ? depthPointCount : "—"}</b></span>
            <span>Trail: <b data-traj-pts>{trajPointCount || "—"}</b></span>
            {#if trajPointCount > 0}
              <button type="button" class="btn sm quiet" style="justify-self:end;height:18px;padding:0 6px" onclick={clearTrail}>
                Clear
              </button>
            {:else}
              <span class="faint" style="justify-self:end" data-depth-range>{depthKind === "relative" ? "Relative depth" : depthRangeM ? `${depthRangeM[0]}–${depthRangeM[1]}m` : "—"}</span>
            {/if}
          </div>
          {#if depthPreviewSrc}
            <div class="depth-preview-box" data-depth-preview>
              <img class="depth-img" src={depthPreviewSrc} alt="Live depth map" />
              <div class="depth-scale mono" data-depth-scale={depthKind}>
                {#if depthKind === "relative"}
                  <span>Near</span>
                  <span class="depth-bar"></span>
                  <span>Far</span>
                {:else}
                  <span>{depthRangeM ? `${depthRangeM[0]}m` : "—"}</span>
                  <span class="depth-bar"></span>
                  <span>{depthRangeM ? `${depthRangeM[1]}m` : "—"}</span>
                {/if}
              </div>
            </div>
          {:else if hasDepthStream && (hasDepthGrid || depthPointCount > 0)}
            <div class="depth-preview-box" data-depth-preview>
              <canvas bind:this={depthCanvasEl} class="depth-img" width="320" height="200"></canvas>
              <div class="depth-scale mono" data-depth-scale={depthKind}>
                {#if depthKind === "relative"}
                  <span>Near</span>
                  <span class="depth-bar"></span>
                  <span>Far</span>
                {:else}
                  <span>{depthRangeM ? `${depthRangeM[0]}m` : "—"}</span>
                  <span class="depth-bar"></span>
                  <span>{depthRangeM ? `${depthRangeM[1]}m` : "—"}</span>
                {/if}
              </div>
            </div>
          {:else}
            <div class="faint" style="font-size:10.5px;padding:2px 0;display:flex;align-items:center;justify-content:space-between;gap:6px">
              <span>{mapPointCount > 0 ? "No stereo depth stream." : "No live 3D map or stereo depth stream."}</span>
              {#if onNavigate}
                <button type="button" class="btn sm quiet" style="height:20px;padding:0 6px" onclick={() => onNavigate("depth3d")}>
                  Depth Studio →
                </button>
              {/if}
            </div>
          {/if}
        </div>

        <!-- Shared Multi-Camera Fleet Extrinsics / Rig Linking (Raze, PhotonVision, ESP32) -->
        <div class="fd-sec" data-rig-panel bind:this={rigPanelEl}>
          <div class="fd-head">
            <b>Camera Rig &amp; Fleet</b>
            <span class="chip neu mono">{rigCams.length || "—"}</span>
            <span class="sp"></span>
            <button type="button" class="btn sm quiet" style="height:20px;padding:0 6px" onclick={() => (rigAddOpen = !rigAddOpen)}>
              <Icon name="plus" />Link
            </button>
            {#if fleetRig.entries.some((e) => e.linked)}
              <button
                type="button"
                class="btn sm quiet"
                style="height:20px;padding:0 6px"
                disabled={rigBusyKey !== null}
                onclick={syncAllRig}
                title="Push linked robot-to-camera mounts to connected boards"
              >
                {rigBusyKey === "__all__" ? "Syncing…" : "Sync All"}
              </button>
            {/if}
          </div>

          {#if rigNote}
            <div class="faint mono" style="font-size:10px;padding:2px 0">{rigNote}</div>
          {/if}

          {#if rigAddOpen}
            <div class="rig-add-box">
              <select
                class="sel mono"
                aria-label="Fleet camera board"
                bind:value={rigNewBoardId}
                onchange={(e) => {
                  const v = (e.currentTarget as HTMLSelectElement).value;
                  const lo = v.toLowerCase();
                  if (v === "photonvision" || lo.includes("photon")) rigNewKind = "photonvision";
                  else if (lo.includes("raze")) rigNewKind = "raze";
                  else if (lo.includes("esp32")) rigNewKind = "esp32";
                  else rigNewKind = "other";
                }}
              >
                <option value="photonvision">PhotonVision (shared robot rig)</option>
                {#each fleetDeviceChoices as d (d.id)}
                  <option value={d.id}>{nameOf(d)} ({d.id})</option>
                {/each}
              </select>
              <div class="rig-add-row">
                <input class="inp mono" placeholder="Camera ID (e.g. front_left)" bind:value={rigNewCamId} />
                <button type="button" class="btn sm pri" onclick={addFleetRigCamera}>Add</button>
              </div>
            </div>
          {/if}

          <div class="rig-list">
            {#if fleetRig.entries.length === 0 && rigCams.length === 0}
              <div class="faint" style="font-size:10.5px">Link Raze, PhotonVision, or microcontroller cameras to share one robot frame.</div>
            {:else}
              {#each rigCams as rc (rc.id)}
                {@const rigEntry = fleetRig.entries.find((e) => `rig:${e.key}` === rc.id || (e.boardId === boardId && (e.cameraId === rc.styxId || e.cameraId === rc.id)))}
                {@const entryKey = rigEntry?.key ?? `${boardId}:${rc.styxId}`}
                {@const camUnsynced = isCameraUnsynced(rc)}
                {@const mc = asMountedRigCam(rc)}
                {@const hasRot = mc !== null && (Math.abs(mc.yawDeg) > 0.2 || Math.abs(mc.pitchDeg) > 0.2 || Math.abs(mc.rollDeg) > 0.2)}
                <div class="rig-row">
                  <div class="rig-top">
                    <span class="rig-dot" style="background:{rc.colorHex}"></span>
                    <b class="ell">{rc.label}</b>
                    {#if rigEntry?.kind === "photonvision"}
                      <span class="chip info" style="font-size:9px;padding:0 4px">PV</span>
                    {:else if rc.id.startsWith("rig:")}
                      <span class="chip neu" style="font-size:9px;padding:0 4px">saved, not connected</span>
                    {:else if camUnsynced}
                      <span class="chip warn" style="font-size:9px;padding:0 4px" title="Local mount differs from board's saved mount">Unsynced</span>
                    {/if}
                    <span class="sp"></span>
                    <button
                      type="button"
                      class="btn sm quiet"
                      style="height:18px;padding:0 5px;font-size:10px"
                      disabled={!rigEntry && mc === null}
                      onclick={() => {
                        if (!rigEntry && mc) {
                          upsertRigEntry({
                            boardId,
                            boardName,
                            cameraId: rc.styxId,
                            label: rc.label,
                            kind: boardId.toLowerCase().includes("raze") ? "raze" : boardId.toLowerCase().includes("esp32") ? "esp32" : "other",
                            forward: mc.x,
                            left: mc.y,
                            up: mc.z,
                            turn: mc.yawDeg,
                            tilt: mc.pitchDeg,
                            roll: mc.rollDeg,
                            linked: true,
                            colorHex: rc.colorHex,
                          });
                        }
                        rigEditKey = rigEditKey === entryKey ? null : entryKey;
                      }}
                    >
                      {rigEditKey === entryKey ? "Done" : "Edit"}
                    </button>
                    {#if rigEntry}
                      <button
                        type="button"
                        class="btn sm quiet"
                        style="height:18px;padding:0 4px;font-size:10px"
                        title="Remove from shared rig"
                        onclick={() => removeRigEntry(rigEntry.key)}
                      >
                        ×
                      </button>
                    {/if}
                  </div>
                  <div class="faint mono" style="font-size:10px">
                    X {fmtOr(rc.x, 2)} · Y {fmtOr(rc.y, 2)} · Z {fmtOr(rc.z, 2, "m")} · YPR {fmtOr(rc.yawDeg, 0)}°/{fmtOr(rc.pitchDeg, 0)}°/{fmtOr(rc.rollDeg, 0)}°
                  </div>
                  {#if mc && (camUnsynced || hasRot)}
                    <div class="rig-quick-acts">
                      <button
                        type="button"
                        class="btn sm {camUnsynced ? 'pri' : 'quiet'}"
                        style="height:19px;padding:0 6px;font-size:10px"
                        disabled={rigBusyKey !== null}
                        onclick={() => void syncCamToBoard(mc)}
                        data-rig-sync-board
                      >
                        Sync to board
                      </button>
                      {#if hasRot}
                        <button
                          type="button"
                          class="btn sm quiet"
                          style="height:19px;padding:0 6px;font-size:10px"
                          onclick={() => resetCamMountAngles(mc)}
                          data-rig-reset-angles
                        >
                          Reset angles (0°)
                        </button>
                      {/if}
                    </div>
                  {/if}
                  {#if rigEntry && rigEditKey === rigEntry.key}
                    <div class="rig-edit-grid mono">
                      <label><span>X (m)</span><input type="number" step="0.01" value={rigEntry.forward} onchange={(e) => updateRigMount(rigEntry.key, { forward: Number((e.currentTarget as HTMLInputElement).value) || 0 })} /></label>
                      <label><span>Y (m)</span><input type="number" step="0.01" value={rigEntry.left} onchange={(e) => updateRigMount(rigEntry.key, { left: Number((e.currentTarget as HTMLInputElement).value) || 0 })} /></label>
                      <label><span>Z (m)</span><input type="number" step="0.01" value={rigEntry.up} onchange={(e) => updateRigMount(rigEntry.key, { up: Number((e.currentTarget as HTMLInputElement).value) || 0 })} /></label>
                      <label><span>Yaw°</span><input type="number" step="1" value={rigEntry.turn} onchange={(e) => updateRigMount(rigEntry.key, { turn: Number((e.currentTarget as HTMLInputElement).value) || 0 })} /></label>
                      <label><span>Pitch°</span><input type="number" step="1" value={rigEntry.tilt} onchange={(e) => updateRigMount(rigEntry.key, { tilt: Number((e.currentTarget as HTMLInputElement).value) || 0 })} /></label>
                      <label><span>Roll°</span><input type="number" step="1" value={rigEntry.roll} onchange={(e) => updateRigMount(rigEntry.key, { roll: Number((e.currentTarget as HTMLInputElement).value) || 0 })} /></label>
                    </div>
                  {/if}
                </div>
              {/each}
              {#each fleetRig.entries.filter((e) => !e.linked) as unlinked (unlinked.key)}
                <div class="rig-row muted">
                  <div class="rig-top">
                    <span class="rig-dot" style="background:{unlinked.colorHex};opacity:0.4"></span>
                    <span class="ell faint">{unlinked.label}</span>
                    <span class="sp"></span>
                    <button type="button" class="btn sm quiet" style="height:18px;padding:0 5px;font-size:10px" onclick={() => toggleRigLink(unlinked.key)}>Link</button>
                  </div>
                </div>
              {/each}
            {/if}
          </div>
        </div>

        <!-- Camera Isolation -->
        <div class="fd-sec">
          <div class="fd-head">
            <b>Cameras</b>
            <span class="sp"></span>
            {#if isolatedCamId}
              <button type="button" class="btn sm quiet" onclick={() => (isolatedCamId = null)}>Show All</button>
            {/if}
          </div>
          <div class="cam-iso-list">
            {#each rigCams as c (c.id)}
              {@const isIso = isolatedCamId === c.id}
              <button
                type="button"
                class="cam-iso-btn"
                class:on={isIso}
                class:dim={isolatedCamId !== null && !isIso}
                onclick={() => (isolatedCamId = isIso ? null : c.id)}
              >
                <span class="cam-ring" style="border-color:{c.colorHex}"></span>
                <span class="ell">{c.label}</span>
                <span class="sp"></span>
                <span class="faint mono">{isIso ? "Isolated" : c.yawDeg === null ? "—" : `${c.yawDeg > 0 ? "+" : ""}${c.yawDeg}°`}</span>
              </button>
            {/each}
            {#if realCameras.length === 0}
              <div class="faint" style="font-size:11px;padding:4px 2px">No cameras reported on this board.</div>
            {/if}
          </div>
        </div>

        <!-- Live Detections Table -->
        <div class="fd-sec fd-grow" data-detections-table>
          <div class="fd-head">
            <b>Live Detections</b>
            <span class="chip {detections.length > 0 ? 'ok' : 'neu'} mono" data-det-count>{detectionsRead ? detections.length : "—"}</span>
            <span class="sp"></span>
            <button type="button" class="btn sm quiet" onclick={() => setWorkspaceMode("editor")}>
              <Icon name="edit" />Edit Map
            </button>
          </div>
          <div class="det-list mono">
            <div class="det-r det-hd">
              <span>Tag</span>
              <span>Cam</span>
              <span>Dist</span>
              <span>{coordSpace === "field" ? "Field XYZ" : coordSpace === "robot" ? "Robot XYZ" : "Rel XYZ"}</span>
              <span>Y / P</span>
            </div>
            {#each detections as d (`${d.camId}-${d.tagKey}`)}
              <button
                type="button"
                class="det-r det-btn"
                class:det-active={selectedTagKey === d.tagKey}
                onclick={() => selectTag(d.tagKey, true)}
              >
                <b title="{tagFamilyLabel(d.family)} #{d.tagId}">#{d.tagId}</b>
                <span class="det-cam"><span class="cam-swatch" style="background:{d.camColor}"></span>{d.camLabel}</span>
                <span>{fmtOr(d.distM, 2, "m")}</span>
                <span>{d.x === null || d.y === null || d.z === null ? "—" : `${d.x.toFixed(1)},${d.y.toFixed(1)},${d.z.toFixed(1)}`}</span>
                <span>{d.yawDeg === null || d.pitchDeg === null ? "—" : `${d.yawDeg.toFixed(0)}°/${d.pitchDeg.toFixed(0)}°`}</span>
              </button>
            {:else}
              <div class="faint" style="padding:10px 4px;font-size:10.5px">No live detections from board.</div>
            {/each}
          </div>
        </div>
      {:else}
        <!-- Dedicated AprilTag Map Editor Floating Drawer -->
        <div class="fd-sec" data-tag-editor>
          <div class="fd-head">
            <b>AprilTag Map Editor</b>
            <span class="chip neu mono">{tags.length} tags</span>
            <span class="sp"></span>
            <select
              class="sel mono fam-add-sel"
              aria-label="Default family for new tags"
              title="Tag family used when adding a new tag"
              bind:value={newTagFamily}
              data-add-tag-family
            >
              {#each TAG_FAMILIES as fam (fam.id)}
                <option value={fam.id}>{fam.label}</option>
              {/each}
            </select>
            <button type="button" class="btn sm pri" onclick={addNewTag}>
              <Icon name="plus" />Add Tag
            </button>
          </div>

          <div class="editor-io-row">
            <label class="btn sm editor-io-btn" title="Import WPILib AprilTagFieldLayout or simple JSON">
              <Icon name="upload" />Import .json
              <input type="file" accept=".json" style="display:none" onchange={handleTagJsonUpload} />
            </label>
            <button
              type="button"
              class="btn sm editor-io-btn"
              title="Export standard WPILib AprilTagFieldLayout JSON"
              onclick={exportTagJson}
            >
              <Icon name="download" />Export .json
            </button>
            {#if selectedTag}
              <button
                type="button"
                class="btn sm quiet"
                title="Focus camera on selected tag"
                onclick={() => focusTagIn3DFn?.(tagKeyOf(selectedTag))}
              >
                <Icon name="locate" />Focus
              </button>
            {/if}
          </div>
        </div>

        <!-- Selected Tag 3D Inspector (Family + XYZ + Full 3-Axis Roll/Pitch/Yaw + WPILib Quat) -->
        {#if selectedTag}
          {@const selKey = tagKeyOf(selectedTag)}
          <div class="fd-sec tag-insp" data-tag-inspector>
            <div class="fd-head">
              <b>Selected Tag #{selectedTag.id}</b>
              <span class="sp"></span>
              <select
                class="sel mono fam-edit-sel"
                aria-label="Selected tag family"
                value={selectedTag.family}
                onchange={(e) =>
                  updateTag(selKey, {
                    family: normalizeTagFamily((e.currentTarget as HTMLSelectElement).value),
                  })}
                data-tag-family
              >
                {#each TAG_FAMILIES as fam (fam.id)}
                  <option value={fam.id}>{fam.label}</option>
                {/each}
              </select>
            </div>

            <div class="insp-grid mono">
              <label class="insp-f">
                <span class="faint">X (m)</span>
                <input
                  class="tbl-inp mono"
                  type="number"
                  step="0.05"
                  aria-label="Selected tag X"
                  value={selectedTag.x}
                  onchange={(e) => updateTag(selKey, { x: Number((e.currentTarget as HTMLInputElement).value) })}
                />
              </label>
              <label class="insp-f">
                <span class="faint">Y (m)</span>
                <input
                  class="tbl-inp mono"
                  type="number"
                  step="0.05"
                  aria-label="Selected tag Y"
                  value={selectedTag.y}
                  onchange={(e) => updateTag(selKey, { y: Number((e.currentTarget as HTMLInputElement).value) })}
                />
              </label>
              <label class="insp-f">
                <span class="faint">Z (m)</span>
                <input
                  class="tbl-inp mono"
                  type="number"
                  step="0.05"
                  min="0.05"
                  aria-label="Selected tag Z"
                  value={selectedTag.z}
                  onchange={(e) => updateTag(selKey, { z: Number((e.currentTarget as HTMLInputElement).value) })}
                />
              </label>
              <label class="insp-f">
                <span class="faint">Roll (°)</span>
                <input
                  class="tbl-inp mono"
                  type="number"
                  step="1"
                  aria-label="Selected tag Roll"
                  value={selectedTag.roll}
                  onchange={(e) => updateTag(selKey, { roll: Number((e.currentTarget as HTMLInputElement).value) })}
                />
              </label>
              <label class="insp-f">
                <span class="faint">Pitch (°)</span>
                <input
                  class="tbl-inp mono"
                  type="number"
                  step="1"
                  aria-label="Selected tag Pitch"
                  value={selectedTag.pitch}
                  onchange={(e) => updateTag(selKey, { pitch: Number((e.currentTarget as HTMLInputElement).value) })}
                />
              </label>
              <label class="insp-f">
                <span class="faint">Yaw (°)</span>
                <input
                  class="tbl-inp mono"
                  type="number"
                  step="1"
                  aria-label="Selected tag Yaw"
                  value={selectedTag.yaw}
                  onchange={(e) => updateTag(selKey, { yaw: Number((e.currentTarget as HTMLInputElement).value) })}
                />
              </label>
            </div>

            {#if selectedTagQuat}
              <div class="quat-bar mono faint" title="WPILib FRC quaternion (W, X, Y, Z) exported to JSON">
                <span>qW {selectedTagQuat.W.toFixed(3)}</span>
                <span>X {selectedTagQuat.X.toFixed(3)}</span>
                <span>Y {selectedTagQuat.Y.toFixed(3)}</span>
                <span>Z {selectedTagQuat.Z.toFixed(3)}</span>
              </div>
            {/if}
          </div>
        {/if}

        <!-- Editable Tag Coordinate Table (keyed by (family, id)) -->
        <div class="fd-sec fd-grow tag-table-sec">
          <div class="tag-tbl-hd mono">
            <span>ID</span>
            <span>Fam</span>
            <span>X</span>
            <span>Y</span>
            <span>Z</span>
            <span>Yaw</span>
            <span></span>
          </div>
          <div class="tag-tbl-body mono">
            {#each tags as tag (tagKeyOf(tag))}
              {@const tkey = tagKeyOf(tag)}
              {@const isSelected = selectedTagKey === tkey}
              {@const famMax = TAG_FAMILIES.find((f) => f.id === tag.family)?.maxId ?? 586}
              <div
                class="tag-tbl-row"
                class:tag-row-active={isSelected}
                role="button"
                tabindex="0"
                onclick={() => selectTag(tkey, true)}
                onkeydown={(e) => {
                  if (e.key === "Enter" || e.key === " ") {
                    e.preventDefault();
                    selectTag(tkey, true);
                  }
                }}
              >
                <input
                  class="tbl-inp mono"
                  type="number"
                  min="0"
                  max={famMax}
                  aria-label="Tag ID"
                  value={tag.id}
                  onclick={(e) => {
                    e.stopPropagation();
                    selectTag(tkey, selectedTagKey !== tkey);
                  }}
                  onchange={(e) => {
                    const parsed = Number((e.currentTarget as HTMLInputElement).value);
                    updateTag(tkey, { id: Number.isFinite(parsed) ? parsed : tag.id });
                  }}
                />
                <select
                  class="tbl-inp tbl-fam mono"
                  aria-label="Tag {tag.id} family"
                  value={tag.family}
                  onclick={(e) => {
                    e.stopPropagation();
                    selectTag(tkey, selectedTagKey !== tkey);
                  }}
                  onchange={(e) =>
                    updateTag(tkey, {
                      family: normalizeTagFamily((e.currentTarget as HTMLSelectElement).value),
                    })}
                >
                  {#each TAG_FAMILIES as fam (fam.id)}
                    <option value={fam.id}>{fam.label}</option>
                  {/each}
                </select>
                <input
                  class="tbl-inp mono"
                  type="number"
                  step="0.05"
                  aria-label="Tag {tag.id} X"
                  value={tag.x}
                  onclick={(e) => {
                    e.stopPropagation();
                    selectTag(tkey, selectedTagKey !== tkey);
                  }}
                  onchange={(e) => updateTag(tkey, { x: Number((e.currentTarget as HTMLInputElement).value) })}
                />
                <input
                  class="tbl-inp mono"
                  type="number"
                  step="0.05"
                  aria-label="Tag {tag.id} Y"
                  value={tag.y}
                  onclick={(e) => {
                    e.stopPropagation();
                    selectTag(tkey, selectedTagKey !== tkey);
                  }}
                  onchange={(e) => updateTag(tkey, { y: Number((e.currentTarget as HTMLInputElement).value) })}
                />
                <input
                  class="tbl-inp mono"
                  type="number"
                  step="0.05"
                  min="0.05"
                  aria-label="Tag {tag.id} Z"
                  value={tag.z}
                  onclick={(e) => {
                    e.stopPropagation();
                    selectTag(tkey, selectedTagKey !== tkey);
                  }}
                  onchange={(e) => updateTag(tkey, { z: Number((e.currentTarget as HTMLInputElement).value) })}
                />
                <input
                  class="tbl-inp mono"
                  type="number"
                  step="5"
                  aria-label="Tag {tag.id} Yaw"
                  value={tag.yaw}
                  onclick={(e) => {
                    e.stopPropagation();
                    selectTag(tkey, selectedTagKey !== tkey);
                  }}
                  onchange={(e) => updateTag(tkey, { yaw: Number((e.currentTarget as HTMLInputElement).value) })}
                />
                <button
                  type="button"
                  class="btn sm quiet tag-del-btn"
                  title="Delete {tagFamilyLabel(tag.family)} Tag #{tag.id}"
                  disabled={tags.length <= 1}
                  onclick={(e) => {
                    e.stopPropagation();
                    deleteTag(tkey);
                  }}
                >
                  <Icon name="trash" />
                </button>
              </div>
            {/each}
          </div>
        </div>
      {/if}
    </aside>
  </div>
</section>

<style>
  .field-ph {
    height: auto;
    min-height: 36px;
    padding: 5px 12px;
    flex-wrap: wrap;
    gap: 6px;
  }
  .mount-chip-btn {
    cursor: pointer;
    font: inherit;
    font-size: 10.5px;
    transition: border-color 0.14s ease, background 0.14s ease;
  }
  .mount-chip-btn:hover {
    border-color: var(--accent);
  }
  .rig-quick-acts {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    padding-top: 2px;
  }
  .history-btns {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }
  .hist-cnt {
    font-size: 9.5px;
    opacity: 0.78;
    margin-left: 2px;
  }
  .dock-seg-row {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  .dock-pill {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: 22px;
    padding: 0 7px;
    max-width: 112px;
    border-radius: var(--r);
    border: 1px solid var(--hairline);
    background: var(--glass);
    color: var(--fg-muted);
    font-size: 10.5px;
    font-weight: 500;
    cursor: pointer;
    min-width: 0;
  }
  .dock-pill:hover {
    color: var(--fg);
    border-color: var(--border);
  }
  .dock-pill.on {
    color: var(--accent-text);
    border-color: var(--accent);
    background: var(--accent-tint);
  }
  .field-ws.embedded {
    border: 0;
    border-radius: 0;
    box-shadow: none;
    background: transparent;
    container-type: inline-size;
  }
  .field-ws.embedded .field-ph {
    min-height: 34px;
    padding: 4px 10px;
  }
  @container (max-width: 680px) {
    .field-ws.embedded .field-dock.live-drawer,
    .field-ws.embedded .field-dock.editor-drawer {
      top: auto;
      left: 8px;
      right: 8px;
      bottom: 8px;
      width: auto;
      max-height: 40%;
    }
  }
  .field-split {
    position: relative;
    flex: 1;
    min-height: 0;
    min-width: 0;
    display: flex;
    overflow: hidden;
  }
  .field-dock {
    position: absolute;
    top: 10px;
    right: 10px;
    bottom: 10px;
    z-index: 20;
    border-radius: var(--r);
    border: 1px solid var(--glass-border-strong, var(--glass-border));
    backdrop-filter: blur(12px);
    -webkit-backdrop-filter: blur(12px);
    background: color-mix(in srgb, var(--bg) 88%, transparent);
    box-shadow: 0 16px 40px rgba(0, 0, 0, 0.42);
    display: flex;
    flex-direction: column;
    min-height: 0;
    min-width: 0;
    overflow-y: auto;
    overflow-x: hidden;
    max-width: calc(100% - 20px);
  }
  .field-dock.live-drawer {
    width: 292px;
  }
  .field-dock.editor-drawer {
    width: 404px;
  }
  @media (max-width: 900px) {
    .field-dock.live-drawer,
    .field-dock.editor-drawer {
      top: auto;
      left: 10px;
      right: 10px;
      bottom: 10px;
      width: auto;
      max-height: 46%;
    }
  }
  .fd-sec {
    padding: 9px 10px;
    border-bottom: 1px solid var(--hairline);
    display: flex;
    flex-direction: column;
    gap: 7px;
    min-width: 0;
  }
  .fd-sec.fd-grow {
    flex: 1;
    min-height: 0;
    border-bottom: none;
  }
  .fd-head {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 11.5px;
    min-width: 0;
  }
  .frame-kv {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 4px 8px;
    padding: 6px 8px;
    border-radius: var(--r);
    border: 1px solid var(--hairline);
    background: var(--glass);
    font-size: 10.5px;
    color: var(--fg-muted);
  }
  .frame-kv b {
    color: var(--fg);
  }
  .map-kv {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 4px 6px;
    align-items: center;
    padding: 5px 7px;
    border-radius: var(--r);
    border: 1px solid var(--hairline);
    background: var(--glass);
    font-size: 10.5px;
    color: var(--fg-muted);
  }
  .map-kv b {
    color: var(--fg);
  }
  .depth-preview-box {
    display: flex;
    flex-direction: column;
    gap: 4px;
    border-radius: var(--r);
    border: 1px solid var(--hairline);
    background: var(--inset);
    padding: 4px;
    overflow: hidden;
  }
  .depth-img {
    width: 100%;
    aspect-ratio: 16 / 10;
    object-fit: cover;
    border-radius: calc(var(--r) - 2px);
    background: #0b0f17;
    display: block;
  }
  .depth-scale {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 9.5px;
    color: var(--fg-faint);
  }
  .depth-bar {
    flex: 1;
    height: 4px;
    border-radius: 2px;
    background: linear-gradient(90deg, #9a1b1b 0%, #f59e0b 28%, #10b981 55%, #06b6d4 78%, #1e3a8a 100%);
  }
  .rig-add-box { display: flex; flex-direction: column; gap: 5px; padding: 6px; border: 1px solid var(--border); border-radius: var(--r); background: var(--inset); }
  .rig-add-row { display: flex; gap: 5px; }
  .rig-add-row .inp { flex: 1; min-width: 0; height: 24px; font-size: 11px; }
  .rig-list { display: flex; flex-direction: column; gap: 5px; }
  .rig-row { display: flex; flex-direction: column; gap: 3px; padding: 5px 6px; border: 1px solid var(--border); border-radius: var(--r); background: var(--inset); }
  .rig-top { display: flex; align-items: center; gap: 5px; font-size: 11px; }
  .rig-dot { width: 8px; height: 8px; border-radius: 50%; flex: none; }
  .rig-edit-grid { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 4px; padding-top: 4px; }
  .rig-edit-grid label { display: flex; flex-direction: column; gap: 2px; font-size: 9.5px; color: var(--fg-faint); }
  .rig-edit-grid input { width: 100%; height: 22px; padding: 0 4px; font-size: 10.5px; border: 1px solid var(--border); border-radius: 4px; background: var(--panel); color: var(--fg); }
  .cam-iso-list {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .cam-iso-btn {
    display: flex;
    align-items: center;
    gap: 7px;
    padding: 5px 8px;
    border-radius: var(--r);
    border: 1px solid var(--hairline);
    background: var(--glass);
    color: var(--fg);
    font-size: 11.5px;
    cursor: pointer;
    min-width: 0;
  }
  .cam-iso-btn.on {
    border-color: var(--accent);
    background: var(--accent-tint);
  }
  .cam-iso-btn.dim {
    opacity: 0.45;
  }
  .cam-ring {
    width: 10px;
    height: 10px;
    border-radius: 3px;
    border: 2px solid;
    flex-shrink: 0;
  }
  .det-list {
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: 10px;
    overflow-y: auto;
    overflow-x: hidden;
    min-width: 0;
  }
  .det-r {
    display: grid;
    grid-template-columns: 32px 50px 42px minmax(0, 1fr) 50px;
    gap: 4px;
    align-items: center;
    padding: 4px 5px;
    border-radius: 4px;
    min-width: 0;
  }
  .det-r > * {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .det-hd {
    color: var(--fg-faint);
    text-transform: uppercase;
    font-size: 9px;
    border-bottom: 1px solid var(--hairline);
  }
  .det-btn {
    border: 1px solid transparent;
    background: var(--glass);
    color: var(--fg);
    cursor: pointer;
    text-align: left;
  }
  .det-btn:hover,
  .det-btn.det-active {
    border-color: var(--accent);
    background: var(--accent-tint);
  }
  .det-cam {
    display: inline-flex;
    align-items: center;
  }
  .cam-swatch {
    display: inline-block;
    width: 7px;
    height: 7px;
    border-radius: 50%;
    margin-right: 5px;
    vertical-align: middle;
    flex-shrink: 0;
  }
  .editor-io-row {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }
  .editor-io-btn {
    cursor: pointer;
  }
  .fam-add-sel,
  .fam-edit-sel {
    height: 22px;
    font-size: 10px;
    padding: 0 5px;
    max-width: 96px;
  }
  .tag-insp {
    background: color-mix(in srgb, var(--glass) 78%, var(--inset));
  }
  .insp-grid {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 5px;
  }
  .insp-f {
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: 9.5px;
    min-width: 0;
  }
  .quat-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    padding: 4px 6px;
    border-radius: 4px;
    border: 1px solid var(--hairline);
    background: var(--inset);
    font-size: 9.5px;
  }
  .tag-table-sec {
    padding-top: 8px;
    gap: 6px;
  }
  .tag-tbl-hd,
  .tag-tbl-row {
    display: grid;
    grid-template-columns: 36px 68px minmax(0, 1fr) minmax(0, 1fr) minmax(0, 1fr) 44px 24px;
    gap: 5px;
    align-items: center;
    min-width: 0;
  }
  .tbl-fam {
    padding: 0 3px;
    font-size: 10px;
  }
  .tag-tbl-hd {
    padding: 0 6px 5px;
    font-size: 9.5px;
    text-transform: uppercase;
    letter-spacing: 0.03em;
    color: var(--fg-faint);
    border-bottom: 1px solid var(--hairline);
  }
  .tag-tbl-body {
    display: flex;
    flex-direction: column;
    gap: 5px;
    overflow-y: auto;
    overflow-x: hidden;
    min-height: 0;
    flex: 1;
    padding-right: 2px;
  }
  .tag-tbl-row {
    padding: 6px 6px;
    min-height: 36px;
    border-radius: var(--r);
    border: 1px solid var(--hairline);
    background: color-mix(in srgb, var(--glass) 72%, transparent);
    cursor: pointer;
    transition: border-color 120ms ease, background 120ms ease;
  }
  .tag-tbl-row:hover {
    border-color: var(--glass-border-strong);
    background: var(--glass);
  }
  .tag-tbl-row.tag-row-active {
    border-color: var(--accent);
    background: var(--accent-tint);
  }
  .tbl-inp {
    height: 26px;
    width: 100%;
    min-width: 0;
    padding: 0 5px;
    border-radius: var(--r);
    border: 1px solid var(--glass-border);
    background: var(--inset);
    color: var(--fg);
    font-size: 11px;
    text-align: center;
  }
  .tbl-inp[type="number"] {
    appearance: textfield;
    -moz-appearance: textfield;
  }
  .tbl-inp[type="number"]::-webkit-inner-spin-button,
  .tbl-inp[type="number"]::-webkit-outer-spin-button {
    -webkit-appearance: none;
    appearance: none;
    margin: 0;
  }
  .tbl-inp:focus {
    outline: 1.5px solid var(--accent);
    border-color: var(--accent);
  }
  .tag-del-btn {
    padding: 0;
    width: 24px;
    height: 24px;
    justify-content: center;
    color: var(--fg-faint);
  }
  .tag-del-btn:hover:not(:disabled) {
    color: var(--err-fg);
    background: var(--err-bg);
  }
  .asset-modal-bg {
    position: fixed;
    inset: 0;
    z-index: 95;
    background: rgba(0, 0, 0, 0.56);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 16px;
  }
  .asset-modal {
    width: 100%;
    max-width: 460px;
    background: var(--bg-1, var(--glass));
    border: 1px solid var(--line-2, var(--hairline));
    border-radius: var(--r);
    overflow: hidden;
    box-shadow: 0 20px 50px rgba(0, 0, 0, 0.5);
  }
  .asset-modal-body {
    padding: 14px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .asset-drop {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 10px 12px;
    border-radius: var(--r);
    border: 1px dashed var(--line-2, var(--hairline));
    background: var(--inset);
    cursor: pointer;
    font-size: 12px;
    transition: border-color 0.14s ease, background 0.14s ease;
  }
  .asset-pick {
    flex: 1;
    min-width: 0;
    text-align: left;
    background: transparent;
    border: 0;
    padding: 0;
    color: inherit;
    font: inherit;
  }
  .asset-drop:hover {
    border-color: var(--accent);
    background: var(--bg-2, var(--glass));
  }
  .field-stage {
    position: relative;
    flex: 1;
    min-height: 0;
    min-width: 0;
    display: flex;
    background: radial-gradient(circle at 50% 42%, var(--accent-tint), transparent 72%), var(--inset);
    overflow: hidden;
  }
  .three-host {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
  }
  .three-host :global(canvas) {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    display: block;
  }
  .loc-standby {
    position: absolute;
    left: 10px;
    top: 44px;
    z-index: 4;
    padding: 10px 12px;
    border-radius: var(--r);
    border: 1px solid var(--glass-border);
    background: var(--glass-strong);
    backdrop-filter: blur(12px);
    -webkit-backdrop-filter: blur(12px);
    display: flex;
    flex-direction: column;
    gap: 6px;
    max-width: min(360px, calc(100% - 320px));
    font-size: 11.5px;
    line-height: 1.4;
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.16);
  }
  .loc-standby-row {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    color: var(--fg);
  }
  .loc-standby-acts {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
    margin-top: 2px;
  }
  .stage-badge {
    position: absolute;
    left: 10px;
    top: 10px;
    padding: 4px 9px;
    border-radius: var(--r);
    border: 1px solid var(--glass-border);
    background: var(--glass-strong);
    font-size: 10.5px;
    pointer-events: none;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    max-width: calc(100% - 318px);
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .field-split.editor-mode .stage-badge,
  .field-split.editor-mode .field-hud {
    max-width: calc(100% - 398px);
  }
  .field-hud {
    position: absolute;
    left: 10px;
    bottom: 10px;
    padding: 6px 10px;
    border-radius: var(--r);
    border: 1px solid var(--glass-border);
    background: var(--glass-strong);
    font-size: 10.5px;
    pointer-events: none;
    display: flex;
    flex-direction: column;
    gap: 2px;
    max-width: calc(100% - 318px);
  }
  .env-sel {
    height: 26px;
    padding: 0 24px 0 8px;
    font-size: 11.5px;
    max-width: 224px;
  }
  .pov-3d-wrap {
    position: relative;
    flex: 1 1 0;
    min-width: 0;
    min-height: 0;
    width: 100%;
    height: 100%;
  }
  .field-stage.pov-split {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    gap: 1px;
    background: var(--border);
  }
  .pov-split-video {
    position: relative;
    min-width: 0;
    min-height: 0;
    background: var(--bg);
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
  }
  .pov-split-video img {
    width: 100%;
    height: 100%;
    object-fit: contain;
    display: block;
  }
  .pov-split-tag {
    position: absolute;
    left: 10px;
    top: 10px;
    padding: 3px 8px;
    border-radius: var(--r);
    border: 1px solid var(--glass-border);
    background: var(--glass-strong);
    font-size: 10.5px;
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .pov-video-bg {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: contain;
    pointer-events: none;
    z-index: 0;
  }
  .pov-3d-wrap .three-host {
    position: absolute;
    inset: 0;
    z-index: 1;
  }
  .pov-opacity-row {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 11px;
  }
  .pov-opacity-row input[type="range"] {
    flex: 1 1 auto;
    min-width: 0;
    accent-color: var(--accent);
  }
  .m-cnt {
    font-size: 10px;
    padding: 0 4px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.16);
    margin-left: 2px;
  }
  .three-host.measure-cursor {
    cursor: crosshair;
  }
  .measure-labels {
    position: absolute;
    inset: 0;
    pointer-events: none;
    overflow: hidden;
    z-index: 4;
  }
  .m-pill {
    position: absolute;
    transform: translate(-50%, -50%);
    padding: 3px 8px;
    border-radius: 6px;
    background: rgba(9, 13, 20, 0.92);
    border: 1px solid rgba(56, 189, 248, 0.78);
    box-shadow: 0 4px 14px rgba(0, 0, 0, 0.48);
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 1px;
    white-space: nowrap;
  }
  .m-pill.is-preview {
    border-color: rgba(251, 191, 36, 0.88);
  }
  .m-pill-val {
    font-size: 11px;
    font-weight: 700;
    color: #f8fafc;
    line-height: 1.2;
  }
  .m-pill-sub {
    font-size: 9.5px;
    color: #94a3b8;
    line-height: 1.15;
  }
  .m-hover-chip {
    position: absolute;
    transform: translate(-50%, -100%);
    padding: 2px 7px;
    border-radius: 4px;
    background: rgba(9, 13, 20, 0.9);
    border: 1px solid rgba(148, 163, 184, 0.42);
    color: #e2e8f0;
    font-size: 10px;
    font-weight: 600;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    white-space: nowrap;
  }
  .m-hover-chip.is-freehand {
    border-color: rgba(148, 163, 184, 0.35);
    color: #94a3b8;
  }
  .m-glyph {
    font-size: 11px;
    line-height: 1;
    font-weight: 700;
  }
  .m-dot {
    width: 6px;
    height: 6px;
    border-radius: 999px;
    flex-shrink: 0;
    display: inline-block;
  }
  .md-snap-pill {
    border: 1px solid rgba(148, 163, 184, 0.38);
    background: rgba(15, 23, 42, 0.65);
    color: #94a3b8;
    border-radius: 999px;
    padding: 1px 7px;
    font-size: 9.5px;
    font-weight: 700;
    cursor: pointer;
    white-space: nowrap;
  }
  .md-snap-pill.is-on {
    border-color: rgba(16, 185, 129, 0.72);
    background: rgba(16, 185, 129, 0.16);
    color: #6ee7b7;
  }
  .md-snap-pill.is-shift {
    border-color: rgba(148, 163, 184, 0.65);
    background: rgba(148, 163, 184, 0.18);
    color: #cbd5e1;
  }
  .md-sub-hint {
    font-size: 9.5px;
    color: var(--fg-muted);
    line-height: 1.25;
  }
  .measure-drawer {
    position: absolute;
    left: 10px;
    bottom: 60px;
    z-index: 6;
    min-width: 280px;
    max-width: min(410px, calc(100% - 318px));
    padding: 7px 9px;
    border-radius: var(--r);
    border: 1px solid rgba(56, 189, 248, 0.45);
    background: var(--glass-strong);
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.4);
    display: flex;
    flex-direction: column;
    gap: 6px;
    font-size: 10.5px;
  }
  .md-head {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--fg);
  }
  .md-act {
    border: 1px solid var(--border);
    background: var(--bg-soft);
    color: var(--fg);
    border-radius: 4px;
    padding: 1px 6px;
    font-size: 10px;
    cursor: pointer;
  }
  .md-act:hover {
    border-color: var(--accent);
    color: var(--accent-text);
  }
  .md-list {
    display: flex;
    flex-direction: column;
    gap: 4px;
    max-height: 150px;
    overflow-y: auto;
  }
  .md-row {
    position: relative;
    padding: 5px 24px 5px 7px;
    border-radius: 4px;
    background: rgba(15, 23, 42, 0.55);
    border: 1px solid var(--border);
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .md-main {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
  }
  .md-route {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-weight: 600;
    color: var(--fg);
  }
  .md-total {
    font-weight: 700;
    color: #38bdf8;
    white-space: nowrap;
  }
  .md-deltas {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    font-size: 9.5px;
  }
  .md-del {
    position: absolute;
    right: 4px;
    top: 4px;
    width: 18px;
    height: 18px;
    border: none;
    background: transparent;
    color: var(--fg-muted);
    font-size: 13px;
    line-height: 1;
    cursor: pointer;
    border-radius: 3px;
  }
  .md-del:hover {
    background: rgba(244, 63, 94, 0.2);
    color: #fb7185;
  }
</style>
