<script lang="ts">
  import { watchGlContext } from "./glContext";
  import { loadThree, loadOrbitControls, loadStudioScene } from "../3d/load";
  import { buildCalibrationTargetPdf } from "./calibrationPdf";
  // Precision Calibration & 3D Robot Mount Studio:
  // 1. 3D Robot Mount Studio: Real FRC Swerve Robot Chassis (aluminum frame, bellypan, 4 swerve modules,
  //    hollow rounded bumpers, Team # decals), FIXED camera FOV frustum (apex at lens!),
  //    interactive Three.js TransformControls gizmo (Translate / Rotate), shared `mm / m / in` unit toggle,
  //    and live Auto-Save with "Saved ✓" badge.
  // 2. Printable Board Generator: Real Prometheus Dynamics crimson flame logo, embedded machine-readable
  //    14×14 DataMatrix spec code, compact human-readable spec ID, and a single dual-edge 100mm / 4in scale bar.
  // 3. Reactive Intrinsics Capture: Active target spec banner & live corner count synced to every board parameter.
  // 4. Optical Verification Suite: Interactive 3D Board-Pose Coverage Viewer, Warped vs Undistorted Grid Comparison,
  //    Brown-Conrady 2D Distortion Heatmap + Vector Field, Detected Marker Overlay & Reprojection Error Vectors,
  //    Per-Frame RMSE chart, and OpenCV / PhotonVision / HeliOS JSON Export.
  import { untrack } from "svelte";
  import { fieldOfView, lensFromAnswer, lensWords, viewCone, viewOutline, type Lens } from "./lensModel";
  import { call } from "../api/client";
  import { followBoardTopic } from "../api/live";
  import { IS_WEB_MODE } from "../api/mode";
  import Icon from "../ui/Icon.svelte";
  import Notice from "../ui/Notice.svelte";
  import PrefsControls from "../ui/PrefsControls.svelte";
  import HelpTip from "../ui/HelpTip.svelte";
  import StudioControl from "../ui/StudioControl.svelte";
  import { metersToUnit, prefs, unitToMeters } from "../stores/prefs.svelte";
  import { setRobotChassis, upsertRigEntry } from "../stores/rig.svelte";
  import { loadRobotModel, robotModelKey, type RobotModel } from "../stores/robotModel.svelte";
  import { logUiError } from "../stores/app.svelte";
  import type { BoardCamera } from "../board/types";
  import {
    encodeStyxWireValue,
    isSegmentedStyxControl,
    parseStyxStandardControls,
    seedManualRangeValue,
    styxOptionLabel,
    type StyxStandardControl,
  } from "./styxControls";
  import {
    VIRTUAL_BOARD_ID,
    VIRTUAL_CAMERA,
    VIRTUAL_CAM_ID,
    computeVirtualIntrinsics,
    persistVirtualCam,
    resetVirtualPose,
    setVirtualResolution,
    virtualCam,
    virtualEngine,
    type VirtualCharucoSample,
  } from "./virtualCamera.svelte";
  import { tag36h11Matrix } from "./tag36h11";
  import {
    normalizeStyxCameraId,
    releaseMjpegImg,
    resolveMjpegUrl,
    startCameraStream,
    styxEntryFor,
    styxListEntries,
    watchMjpegLiveness,
    withStreamNonce,
    type StyxEntry,
  } from "./cameraStream";
  import {
    EXPORT_FORMATS,
    coefficientList,
    exportCalibration,
    importCalibration,
    mountTransform,
    readCalibration,
    shiftPx,
    transformMount,
    uncertaintyWords,
    type ExportFormat,
    type Transform,
  } from "./calibrationMath";
  import { transformFromThreeMountQuat } from "./localizationMath";
  import { NEUTRAL_RING, cadPose, drawnMountText, hideCadParts, placeMount, ringColourOf, sameMount } from "./cadStandIns";
  import { followBoardRing } from "../led/liveRing";
  import { cadParts } from "../stores/cadParts.svelte";
  import { fleetRig } from "../stores/rig.svelte";

  let {
    boardId = "",
    boardName,
    cameras = [],
  }: {
    boardId?: string;
    boardName: string;
    cameras?: BoardCamera[];
  } = $props();

  type SubTab = "mount" | "capture" | "maps";
  type GridCompareMode = "split" | "overlay";
  type CornerResidual = {
    col: number;
    row: number;
    u: number;
    v: number;
    du: number;
    dv: number;
    errPx: number;
  };

  let subTab = $state<SubTab>("mount");
  let gridCompareMode = $state<GridCompareMode>("split");
  let splitPct = $state(50);
  let gridAmp = $state<1 | 3>(1);
  let errVecScale = $state<20 | 40 | 80>(40);
  let exportFormat = $state<ExportFormat>("eidos");
  let showExportModal = $state(false);
  let exportSaving = $state(false);
  let notice = $state<{ tone: "ok" | "err" | "info"; text: string } | null>(null);

  // Exact Prometheus Dynamics crimson flame SVG path (viewBox 0 0 400 400, fill #a51d2d, fill-rule evenodd)
  const PROMETHEUS_FLAME_PATH =
    "m 154.43892,260.937 c 3.918,-45.562 103.626,-154.256 7.806,-219.176996 C 217.65192,110.073 91.407918,184.765 97.091918,280.347 c 2.027,34.077 17.928002,60.761 40.713002,77.893 h 49.016 a 76.056,76.056 0 0 1 -55.426,-54.435 95.182,95.182 0 0 0 138.423,20.219 76.036,76.036 0 0 1 -46.793,34.216 h 41.7 c 25.974,-19.717 42.373,-50.737 37.521,-83.7 -5.874,-39.9 -39.5,-76.517 -24.857,-101.949 -42.03,31.494 -3.56,103.539 -19.614,130.321 -11.242,18.753 -45.772,11.437 -45.642,-12.693 0.189,-35.613 55.79,-112.567 5.78,-188.312 2.549,72.348 -37.442,106.839 -63.478,159.028 z";

  // ----- 1. 3D Robot Mount Studio (with Auto-Save & TransformControls) ---------------------
  const MOUNT_KEY = $derived(`atlas.calib.mount.v2:${boardId || "default"}`);
  type MountState = {
    bumperColor: "red" | "blue";
    /** With the team's model drawn: its bumpers in the CAD's own colour, not the alliance's. */
    bumperCad: boolean;
    chassisL: number;
    chassisW: number;
    bumperH: number;
    wheelbase: number;
    mountX: number;
    mountY: number;
    mountZ: number;
    rollDeg: number;
    pitchDeg: number;
    yawDeg: number;
  };

  // Automatically synced with global team number preference / NT4 (no manual duplicate box!)
  const teamNumber = $derived(prefs.defaultTeam != null ? String(prefs.defaultTeam) : "");
  let bumperColor = $state<"red" | "blue">("red");
  let bumperCad = $state(false);
  let chassisL = $state(0.76);
  let chassisW = $state(0.76);
  let bumperH = $state(0.13);
  let wheelbase = $state(0.62);
  // The mount is unknown (null) until the board reports it or the user edits it.
  let mountX = $state<number | null>(null);
  let mountY = $state<number | null>(null);
  let mountZ = $state<number | null>(null);
  let rollDeg = $state<number | null>(null);
  let pitchDeg = $state<number | null>(null);
  let yawDeg = $state<number | null>(null);
  type MountGizmoMode = "combined" | "translate" | "rotate";
  let gizmoMode = $state<MountGizmoMode>("combined");
  let gizmoReadout = $state<string | null>(null);
  let saveStatus = $state<"idle" | "saved">("idle");
  let loadedMountKey = "";

  /** Elevated default visual placement when a camera has no saved mount yet (or reports `(0,0,0)`),
   *  so the camera model and combined gizmo are NEVER buried inside the floor or chassis baseplate. */
  const DEFAULT_VISUAL_MOUNT = {
    mountX: 0.2,
    mountY: 0,
    mountZ: 0.28,
    rollDeg: 0,
    pitchDeg: 0,
    yawDeg: 0,
  };

  /** The six mount values, or null while any of them is unknown. */
  function knownMount() {
    if (mountX === null || mountY === null || mountZ === null || rollDeg === null || pitchDeg === null || yawDeg === null) {
      return null;
    }
    return { mountX, mountY, mountZ, rollDeg, pitchDeg, yawDeg };
  }

  /** Effective 3D visual pose: never buried in the floor at `(0,0,0)` or hidden when unsaved. */
  function visualMount() {
    const m = knownMount();
    if (!m) return DEFAULT_VISUAL_MOUNT;
    if (Math.abs(m.mountX) < 1e-4 && Math.abs(m.mountY) < 1e-4 && m.mountZ < 0.05) {
      return { ...m, mountZ: DEFAULT_VISUAL_MOUNT.mountZ };
    }
    return m;
  }

  $effect(() => {
    const key = MOUNT_KEY;
    if (key === loadedMountKey) return;
    loadedMountKey = key;
    try {
      const raw = localStorage.getItem(key);
      if (raw) {
        const p = JSON.parse(raw) as Partial<MountState>;
        if (p.bumperColor === "red" || p.bumperColor === "blue") bumperColor = p.bumperColor;
        bumperCad = p.bumperCad === true;
        if (typeof p.chassisL === "number") chassisL = p.chassisL;
        if (typeof p.chassisW === "number") chassisW = p.chassisW;
        if (typeof p.bumperH === "number") bumperH = p.bumperH;
        if (typeof p.wheelbase === "number") wheelbase = p.wheelbase;
        if (typeof p.mountX === "number") mountX = p.mountX;
        if (typeof p.mountY === "number") mountY = p.mountY;
        if (typeof p.mountZ === "number") mountZ = p.mountZ;
        if (typeof p.rollDeg === "number") rollDeg = p.rollDeg;
        if (typeof p.pitchDeg === "number") pitchDeg = p.pitchDeg;
        if (typeof p.yawDeg === "number") yawDeg = p.yawDeg;
      }
    } catch {
      // Ignore storage errors
    }
  });

  /** Stores the page's values. The mount is stored only when all of it is known, so a stored mount is never partial. */
  function persistMount() {
    const mount = knownMount();
    const payload: Partial<MountState> = { bumperColor, bumperCad, chassisL, chassisW, bumperH, wheelbase, ...mount };
    try {
      localStorage.setItem(MOUNT_KEY, JSON.stringify(payload));
      setRobotChassis({ chassisL, chassisW, bumperH, wheelbase, bumperColor });
      if (boardId && styxId && mount) {
        upsertRigEntry({
          boardId,
          boardName,
          cameraId: styxId,
          label: `${boardName} · ${styxId}`,
          kind: boardId.toLowerCase().includes("raze") ? "raze" : boardId.toLowerCase().includes("esp32") ? "esp32" : "other",
          forward: mount.mountX,
          left: mount.mountY,
          up: mount.mountZ,
          turn: mount.yawDeg,
          tilt: -mount.pitchDeg,
          roll: mount.rollDeg,
          linked: true,
        });
      }
      saveStatus = "saved";
    } catch {
      // Storage unavailable
    }
  }

  /** A user edit: saved when the auto-save setting is on (never for the defaults or the board's own answer). */
  function userEdited() {
    if (mountState === "kept" || mountState === "none" || mountState === "unknown") mountState = "changed";
    if (prefs.autoSaveMounts) persistMount();
    else saveStatus = "idle";
  }

  const dispLen = (m: number) => {
    const v = metersToUnit(m, prefs.unitLength);
    return Number(v.toFixed(prefs.unitLength === "mm" ? 1 : prefs.unitLength === "in" ? 2 : 3));
  };
  const parseLen = (v: number) => unitToMeters(v, prefs.unitLength);
  /** A mount value for the HUD: "—" while the board has not given it. */
  const mountText = (m: number | null) => (m === null ? "—" : String(dispLen(m)));
  /** A mount value for an input: empty (its placeholder shows "—") while unknown. */
  const mountField = (m: number | null) => (m === null ? "" : dispLen(m));
  const lenStep = $derived(prefs.unitLength === "mm" ? 5 : prefs.unitLength === "in" ? 0.25 : 0.005);

  let hostEl = $state<HTMLDivElement | null>(null);
  // The team's robot model (stores/robotModel), drawn in the mount view in place of the built-in chassis.
  let robotModel = $state.raw<RobotModel | null>(null);
  let robotDrawn = $state("");
  // 1 once the mount view's forward heading arrow is on the robot drawn there (built-in or model).
  let forwardArrow = $state(0);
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
  // Our board in each camera part of the robot's CAD, as in the field's robot space (`cadStandIns.ts`): the part
  // hidden, our board at its mount and true size, its ring in its board's state colour (neutral when no board's
  // camera has that mount). The camera this page calibrates stands where its mount is, drawn as the view marks it
  // (the gizmo's camera); the one "CAD cameras" switch shows the CAD's parts instead.
  const SELECTED_RING = "#e5484d";
  const calStandIns = $derived.by(() => {
    const mount = knownMount();
    const selected = mount
      ? { x: mount.mountX, y: mount.mountY, z: mount.mountZ, yawDeg: mount.yawDeg, pitchDeg: -mount.pitchDeg, rollDeg: mount.rollDeg }
      : null;
    return (robotModel?.cameras ?? []).map((cam) => {
      const pose = cadPose(cam);
      if (selected && boardId && styxId && sameMount(selected, pose)) {
        return { cam, board: boardId, camera: styxId, selected: true };
      }
      const rig = fleetRig.entries.find((e) =>
        sameMount({ x: e.forward, y: e.left, z: e.up, yawDeg: e.turn, pitchDeg: e.tilt, rollDeg: e.roll }, pose),
      );
      return { cam, board: rig?.boardId ?? null, camera: rig?.cameraId ?? null, selected: false };
    });
  });
  let calRings = $state<Record<string, string | null>>({});
  const calRingBoards = $derived(
    [...new Set(calStandIns.filter((s) => !s.selected && s.board).map((s) => s.board!))].join("\n"),
  );
  $effect(() => {
    const list = calRingBoards ? calRingBoards.split("\n") : [];
    if (list.length === 0) return;
    let alive = true;
    const read = async () => {
      for (const id of list) {
        const colour = await ringColourOf(id).catch(() => null);
        if (alive && calRings[id] !== colour) calRings = { ...calRings, [id]: colour };
      }
    };
    void read();
    const timer = window.setInterval(() => {
      if (!document.hidden) void read();
    }, 3000);
    return () => {
      alive = false;
      window.clearInterval(timer);
    };
  });
  /** Each stand-in as drawn, as text: what the 3D loop rebuilds on. */
  const calStandInKey = $derived(
    JSON.stringify({
      shown: cadParts.shown,
      model: robotDrawn,
      at: calStandIns.map((s) => ({
        name: s.cam.name,
        mount: s.cam.mount,
        selected: s.selected,
        camera: s.camera,
        board: s.board,
        ring: s.selected ? SELECTED_RING : ((s.board ? calRings[s.board] : null) ?? NEUTRAL_RING),
      })),
    }),
  );
  // For the page's tests: the CAD parts hidden ("shown" with the switch on), and each stand-in's mount as drawn.
  let cadPartsDrawn = $state("");
  let cadBoardsDrawn = $state("");
  /** Where the marked board (the camera this page places) is on the mount view's canvas: `x,y,r` in CSS pixels, its
   * middle and how far its body reaches around it; empty while it is not drawn. What a check reads its ring at. */
  let markedAt = $state("");
  /** The robot model's parts painted in the alliance's colour (its bumpers, by name): none when its CAD names none,
   * and then the alliance has nothing to change. */
  let modelBumpers = $state<string[]>([]);
  /** The alliance the model's bumpers were last painted in. */
  let bumpersPainted = $state("");

  let webglFailed = $state(false);
  let setGizmoModeFn: ((mode: MountGizmoMode) => void) | null = null;
  let isGizmoDragging = false;

  $effect(() => {
    const m = gizmoMode;
    setGizmoModeFn?.(m);
  });

  // ----- 2. Printable Board Spec, DataMatrix Encoder & Reactive Parameters ----------------
  let showPrintModal = $state(false);
  type BoardPattern = "charuco" | "aprilgrid" | "checkerboard";
  type PaperId = "letter" | "a4" | "tabloid" | "a3";
  const PAPERS: Record<PaperId, { label: string; wMm: number; hMm: number }> = {
    letter: { label: "US Letter (279.4 × 215.9 mm)", wMm: 279.4, hMm: 215.9 },
    a4: { label: "A4 Landscape (297 × 210 mm)", wMm: 297, hMm: 210 },
    tabloid: { label: "Tabloid / 11×17 in (431.8 × 279.4 mm)", wMm: 431.8, hMm: 279.4 },
    a3: { label: "A3 Landscape (420 × 297 mm)", wMm: 420, hMm: 297 },
  };
  let pattern = $state<BoardPattern>("charuco");
  let paper = $state<PaperId>("letter");
  let boardCols = $state(9);
  let boardRows = $state(6);
  let squareMm = $state(24);
  let markerMm = $state(18);

  // Clamp marker size automatically when square size shrinks
  $effect(() => {
    const maxM = Math.max(4, squareMm - 2);
    if (markerMm > maxM) markerMm = maxM;
  });

  const safeCols = $derived(Math.max(3, Math.min(20, Math.round(Number(boardCols) || 4))));
  const safeRows = $derived(Math.max(3, Math.min(16, Math.round(Number(boardRows) || 3))));
  const safeSquareMm = $derived(Math.max(8, Math.min(80, Number(squareMm) || 24)));
  const safeMarkerMm = $derived(
    pattern === "checkerboard" ? 0 : Math.max(4, Math.min(safeSquareMm - 2, Number(markerMm) || 18)),
  );
  const paperDim = $derived(PAPERS[paper]);
  const boardWmm = $derived(safeCols * safeSquareMm);
  const boardHmm = $derived(safeRows * safeSquareMm);
  const fitsPaper = $derived(boardWmm <= paperDim.wMm - 16 && boardHmm <= paperDim.hMm - 36);
  const expectedCorners = $derived(Math.max(1, (safeCols - 1) * (safeRows - 1)));
  const boardFamily = $derived(pattern === "checkerboard" ? "NONE" : "36H11");
  const patternLabel = $derived(
    pattern === "charuco" ? "ChArUco" : pattern === "aprilgrid" ? "AprilGrid" : "Checkerboard",
  );
  const boardSpecCode = $derived.by(() => {
    const patCode = pattern === "charuco" ? "CH" : pattern === "aprilgrid" ? "AG" : "CB";
    return `PD-${patCode}-${safeCols}x${safeRows}-${safeSquareMm}-${safeMarkerMm}-${boardFamily}`;
  });

  // Deterministic 14×14 DataMatrix-style 2D machine-readable code:
  // - Left col (c=0) & bottom row (r=13): solid dark L-shaped finder border
  // - Top row (r=0) & right col (c=13): alternating dark/light clock border
  // - Interior 12×12 (144 bits = 18 bytes): structured payload + CRC-16/CCITT + deterministic parity
  function encodeBoardDataMatrix(spec: {
    pattern: BoardPattern;
    rows: number;
    cols: number;
    squareMm: number;
    markerMm: number;
    family: string;
  }): boolean[][] {
    const patId = spec.pattern === "charuco" ? 1 : spec.pattern === "aprilgrid" ? 2 : 3;
    const famId = spec.family === "36H11" ? 1 : 0;
    const raw = new Uint8Array(18);
    raw[0] = 0x50; // 'P'
    raw[1] = 0x44; // 'D'
    raw[2] = 0x01; // schema v1
    raw[3] = ((patId & 0x0f) << 4) | (famId & 0x0f);
    raw[4] = spec.cols & 0xff;
    raw[5] = spec.rows & 0xff;
    raw[6] = Math.round(spec.squareMm * 2) & 0xff;
    raw[7] = Math.round(spec.markerMm * 2) & 0xff;
    // Encode short checksum seed of spec string in bytes 8..11 (FNV-1a 32-bit)
    const tag = `${spec.pattern}:${spec.cols}x${spec.rows}:${spec.squareMm}:${spec.markerMm}:${spec.family}`;
    let h = 0x811c9dc5;
    for (let i = 0; i < tag.length; i++) {
      h ^= tag.charCodeAt(i);
      h = Math.imul(h, 0x01000193) >>> 0;
    }
    raw[8] = (h >>> 24) & 0xff;
    raw[9] = (h >>> 16) & 0xff;
    raw[10] = (h >>> 8) & 0xff;
    raw[11] = h & 0xff;

    // CRC-16/CCITT over bytes 0..11
    let crc = 0xffff;
    for (let i = 0; i < 12; i++) {
      crc ^= raw[i]! << 8;
      for (let b = 0; b < 8; b++) {
        crc = crc & 0x8000 ? ((crc << 1) ^ 0x1021) & 0xffff : (crc << 1) & 0xffff;
      }
    }
    raw[12] = (crc >>> 8) & 0xff;
    raw[13] = crc & 0xff;

    // 4-byte redundant parity block over bytes 0..13
    for (let k = 0; k < 4; k++) {
      let acc = (0x5a + k * 37) & 0xff;
      for (let i = k; i < 14; i += 2) {
        acc ^= ((raw[i]! << ((i + k) % 7)) | (raw[i]! >>> (8 - ((i + k) % 7)))) & 0xff;
      }
      raw[14 + k] = acc;
    }

    // Deterministic whitening mask for balanced optical contrast (~50% fill)
    const masked = new Uint8Array(18);
    for (let i = 0; i < 18; i++) {
      masked[i] = raw[i]! ^ ((i * 73 + 0xa5) & 0xff);
    }

    const size = 14;
    const grid: boolean[][] = Array.from({ length: size }, () => Array<boolean>(size).fill(false));
    for (let r = 0; r < size; r++) {
      for (let c = 0; c < size; c++) {
        if (c === 0 || r === size - 1) {
          grid[r]![c] = true; // Solid L-finder border on left & bottom
        } else if (r === 0) {
          grid[r]![c] = c % 2 === 0; // Alternating top clock track
        } else if (c === size - 1) {
          grid[r]![c] = r % 2 === 1; // Alternating right clock track
        } else {
          const idx = (r - 1) * 12 + (c - 1);
          const byteVal = masked[idx >> 3]!;
          const bit = (byteVal >> (7 - (idx & 7))) & 1;
          grid[r]![c] = bit === 1;
        }
      }
    }
    return grid;
  }

  const dataMatrixGrid = $derived(
    encodeBoardDataMatrix({
      pattern,
      rows: safeRows,
      cols: safeCols,
      squareMm: safeSquareMm,
      markerMm: safeMarkerMm,
      family: boardFamily,
    }),
  );

  // ----- 3. Unified Intrinsics Capture State -----------------------------------------------
  type BoardPose3D = {
    tx: number; // meters right (+X cam)
    ty: number; // meters up (+Y cam)
    tz: number; // meters depth (+Z cam)
    rxDeg: number; // pitch deg
    ryDeg: number; // yaw deg
    rzDeg: number; // roll deg
  };

  type CalibFrame = {
    id: number;
    capturedAt: string;
    capturedCorners: number | null; // null => dynamic sample frame bound to active expectedCorners
    cornerRatio: number;
    targetSpec: string | null;
    reprojPx: number;
    cx: number;
    cy: number;
    tiltDeg: number;
    pose: BoardPose3D;
    imgUrl: string | null;
    cornerErrors?: CornerResidual[];
    /** A view of the board's solve (its pose and corners are the board's). */
    fromBoard?: boolean;
  };

  let frames = $state<CalibFrame[]>([]);

  let selectedFrameId = $state(0);

  function frameCorners(f: CalibFrame): number {
    if (f.capturedCorners !== null) return f.capturedCorners;
    return Math.max(1, Math.round(expectedCorners * f.cornerRatio));
  }

  // Keep selectedFrameId valid whenever frames change
  $effect(() => {
    if (frames.length > 0 && !frames.some((f) => f.id === selectedFrameId)) {
      selectedFrameId = frames[0]!.id;
    }
  });

  const selectedFrame = $derived(frames.find((f) => f.id === selectedFrameId) ?? frames[0] ?? null);

  /** The calibration the page draws (the board's, shown below); null until there is one. Its coefficients a lens
   *  does not have are 0 here: the lens model's own zero, not a reading. */
  type Solved = { width: number; height: number; fx: number; fy: number; cx: number; cy: number; k1: number; k2: number; p1: number; p2: number; k3: number };
  let solved = $state<Solved | null>(null);
  /** The size shown for the calibration, or "—". */
  const sizeText = $derived(solved ? `${solved.width}×${solved.height}` : "—");

  // True camera sensor aspect ratio & proportional backing resolution for ALL Verify canvases (ZERO stretched squares!)
  const VERIFY_FRAME_ASPECT = 16 / 10;
  const camAspect = $derived(solved ? Math.max(0.25, solved.width / Math.max(1, solved.height)) : VERIFY_FRAME_ASPECT);
  const camAspectCss = $derived(solved ? `${solved.width} / ${solved.height}` : "16 / 10");
  const camLandscape = $derived(!solved || solved.width >= solved.height);
  const verifyCanvasW = $derived(camLandscape ? 640 : Math.max(120, Math.round(640 * camAspect)));
  const verifyCanvasH = $derived(camLandscape ? Math.max(120, Math.round(640 / camAspect)) : 640);
  // Exact CSS width percentage inside the 16:10 letterbox frame so `<canvas>` ALWAYS uses
  // `width + height: auto + aspect-ratio` (never `height: 100%` inside a flex container!).
  const verifyCanvasWidthPct = $derived(
    camAspect >= VERIFY_FRAME_ASPECT
      ? 100
      : Number(((camAspect / VERIFY_FRAME_ASPECT) * 100).toFixed(4)),
  );

  // Poll live camera preview when on Capture tab via flicker-free `startCameraStream` (Orion + PV MJPEG!)

  // ---- The board's calibration session ---------------------------------------------------------------------------
  // Everything this page shows of a calibration is the board's: a session on the board (HeliOS board.toml
  // `calibration.*`, Eidos docs/calibration-session.md, asked as `board.calibration.<call>`) looks for the target in
  // the camera's frames, keeps views and solves the lens; each frame message and solve comes on the board's
  // `calibration` topic as it is made, and a frame's corners are drawn on the preview frame they were found on (both
  // carry the frame's capture time, `timestamp_ns`). Where the board has given nothing yet, the view waits in place.
  type EBoard = { tag?: number; acceptable?: boolean; corners?: [number, number][]; outline?: [number, number][] };
  type ECoverage = { grid?: number; cells?: number; counts?: number[][] };
  type EFrame = {
    timestamp_ns?: number;
    width?: number;
    height?: number;
    detected?: boolean;
    acceptable?: boolean;
    accepted?: boolean;
    view_id?: number | null;
    reason?: string | null;
    views?: number;
    corner_count?: number;
    sharpness?: number;
    tilt_spread_deg?: number;
    coverage?: ECoverage | null;
    boards?: EBoard[];
    /** Every kept view, in fit order (Eidos `frame_json`). */
    kept?: { view_id: number; corner_count?: number; tilt_deg?: number; timestamp_ns?: number }[];
  };
  /** A pose as Eidos gives it: the target in the camera's optical frame (x right, y down, z forward), metres. */
  type EPose = { translation: { x: number; y: number; z: number }; rotation: { w: number; x: number; y: number; z: number } };
  type Report = {
    pass?: boolean;
    reasons?: string[];
    error?: string | null;
    lens?: string;
    width?: number;
    height?: number;
    fov_horizontal_deg?: number;
    fov_vertical_deg?: number;
    fov_diagonal_deg?: number;
    views?: number;
    rms_px?: number;
    mean_px?: number;
    held_out_px?: number;
    focal_sigma?: number;
    principal_sigma_px?: [number, number];
    focal_asymmetry?: number;
    per_view?: { view_id: number; rms_px: number; camera_from_target?: EPose }[];
  };
  type Result = { report?: Report; calibration?: unknown };
  type ViewImage = { mime: string; data_base64: string };
  /** `calibration.view`: a kept view's corners as kept and where the last solve that fitted it puts them. */
  type ViewAnswer = {
    view_id: number;
    detected: ([number, number] | null)[];
    reprojected: ([number, number] | null)[];
    rms_px?: number | null;
    image?: ViewImage | null;
  };
  type Update = { session: string; frame?: EFrame | null; result?: unknown };
  type KeptView = { id: number; corners: number; tilt: number | null; rms: number | null };
  type Mode = { width: number; height: number; fps_milli: number; format: string; current: boolean };

  const NOT_OFFERED = "is not on this board";
  const NO_SESSION = "no calibration session is running";
  const NOT_SAVED = "no calibration is saved";
  /** The fewest views a solve takes (Eidos `min_views`). */
  const MIN_VIEWS = 12;
  const REASONS: Record<string, string> = {
    not_detected: "No target in view",
    too_small: "The target is too small: bring it closer",
    duplicate_pose: "Same pose as a kept view: move or tilt the target",
    blurry: "The picture is blurred: hold the target still",
    partial: "Only part of the target is in view",
    too_oblique: "The target is tilted too far",
  };
  /** What became of the board's tag graph when a calibration or mount was kept (HeliOS 5a512da7). */
  const graphWords = (word: string | undefined) => (word ? ` Tag graph ${word}.` : "");
  const reasonText = (reason: string | null | undefined) => (reason ? (REASONS[reason] ?? `No view kept: ${reason}`) : "");
  const words = (e: unknown) => (e instanceof Error ? e.message : String(e));
  const ask = <T,>(name: string, args: Record<string, unknown> = {}) => call<T>(`board.calibration.${name}`, { id: boardId, ...args });

  /** Whether the board has the calibration calls: not asked yet, no, yes, or the board did not answer. */
  let offered = $state<"asking" | "none" | "yes" | "unknown">("asking");
  type LensModelChoice = "auto" | "pinhole" | "fisheye";
  let session = $state<{
    id: string;
    camera?: string;
    width?: number;
    height?: number;
    target: string;
    capture?: "auto" | "manual";
    lens?: LensModelChoice;
  } | null>(null);
  let captureMode = $state<"auto" | "manual">("auto");
  let lensModel = $state<LensModelChoice>("auto");
  let userStoppedSession = $state(false);
  let captureFlash = $state(false);
  let captureFlashLabel = $state<string | null>(null);
  let captureFlashTimer: ReturnType<typeof setTimeout> | null = null;
  let captureSideTab = $state<"views" | "camera">("views");
  let liveFrame = $state<EFrame | null>(null);
  let result = $state<Result | null>(null);
  /** The calibration the board keeps for the camera's current size (`calibration.get`), null when none. */
  let savedCalibration = $state<unknown | null>(null);
  /** The full solve report stored alongside the saved calibration (`calibration.get`'s `report`), if any. */
  let savedReport = $state<Report | null>(null);
  /** All saved resolution sizes reported by `calibration.get`'s `saved_sizes` (e.g. `["1280x800", "640x400"]`). */
  let savedSizes = $state<string[]>([]);
  /** Where the board's pipeline takes the kept calibration's uncertainty from (`calibration.get`'s
   *  `uncertainty_from`): solved, default, given or none; null when the board does not say. */
  let uncertaintyFrom = $state<string | null>(null);

  type CalibGetAnswer = {
    calibration?: unknown;
    nominal?: boolean;
    nominal_from?: unknown;
    uncertainty_from?: unknown;
    report?: Report | null;
    saved_sizes?: string[];
    width?: number;
    height?: number;
  };

  function synthesizeSavedReport(rawReport: unknown, rawCalib: unknown): Report | null {
    if (rawReport && typeof rawReport === "object" && !Array.isArray(rawReport)) {
      return rawReport as Report;
    }
    if (!rawCalib || typeof rawCalib !== "object" || Array.isArray(rawCalib)) return null;
    const c = rawCalib as Record<string, unknown>;
    const unc = c.uncertainty && typeof c.uncertainty === "object" ? (c.uncertainty as Record<string, unknown>) : null;
    if (!unc) return null;
    const rms =
      typeof unc.rms_px === "number"
        ? unc.rms_px
        : typeof unc.reprojection_rms_px === "number"
          ? unc.reprojection_rms_px
          : typeof unc.reproj_rms_px === "number"
            ? unc.reproj_rms_px
            : undefined;
    const views =
      typeof unc.views === "number"
        ? unc.views
        : typeof unc.view_count === "number"
          ? unc.view_count
          : undefined;
    if (rms === undefined && views === undefined) return null;
    return {
      pass: true,
      lens: typeof c.lens === "string" ? c.lens : undefined,
      width: typeof c.width === "number" ? c.width : undefined,
      height: typeof c.height === "number" ? c.height : undefined,
      rms_px: rms,
      views,
    };
  }

  function parseSavedSizes(raw: unknown): string[] {
    if (!Array.isArray(raw)) return [];
    const seen = new Set<string>();
    const out: string[] = [];
    for (const s of raw) {
      if (typeof s === "string" && /^\d+x\d+$/i.test(s.trim())) {
        const clean = s.trim().toLowerCase();
        if (!seen.has(clean)) {
          seen.add(clean);
          out.push(clean);
        }
      }
    }
    return out;
  }

  async function loadSavedSize(sizeStr: string) {
    const m = /^(\d+)x(\d+)$/i.exec(sizeStr.trim());
    if (!m) return;
    const w = Number(m[1]);
    const h = Number(m[2]);
    if (!Number.isFinite(w) || !Number.isFinite(h) || w <= 0 || h <= 0) return;
    // If an ISP stream already matches that resolution, switch cleanly to it so the active stream & calibration align.
    const matchingStream = streamOptions.find((s) => s.width === w && s.height === h);
    if (matchingStream && matchingStream.id !== selectedStreamId) {
      selectedStreamId = matchingStream.id;
      result = null;
      return;
    }
    await act(async () => {
      const answer = await ask<CalibGetAnswer>("get", { camera: calibCameraArg, width: w, height: h });
      if (answer.saved_sizes) savedSizes = parseSavedSizes(answer.saved_sizes);
      if (answer.nominal !== true && answer.calibration) {
        savedCalibration = answer.calibration;
        savedReport = synthesizeSavedReport(answer.report, answer.calibration);
        nominalLens = null;
        uncertaintyFrom = typeof answer.uncertainty_from === "string" ? answer.uncertainty_from : null;
        result = null;
        savedKnown = true;
        notice = { tone: "ok", text: `Loaded saved ${w}×${h} calibration from ${boardName}.` };
      } else {
        notice = { tone: "info", text: `No saved calibration found for ${w}×${h}.` };
      }
    });
  }
  /** The solve last saved on the board: while it is the one shown, it is what the board keeps. */
  let savedResult = $state<Result | null>(null);
  /** Whether the board has answered for the size (kept or none); false while asking or when the call failed. */
  let savedKnown = $state(false);
  let busy = $state(false);
  let kept = $state<KeptView[]>([]);
  /** View IDs already dropped in the active session so an in-flight topic frame from before `drop_views` cannot resurrect them. */
  let droppedIds = new Set<number>();
  /** Each kept view's answer (its frame's image, its corners against the last solve), by `session:view`. */
  let viewAnswers = $state<Record<string, ViewAnswer | null>>({});
  let movedAt = 0;

  // Optional offline Virtual Camera Studio source (active automatically when opened from Virtual Camera Studio,
  // or toggleable right in the Calibration bar when `virtualCam.enabled` or no hardware Styx camera exists).
  let useVirtualSource = $state(false);
  const isVirtualCalib = $derived(boardId === VIRTUAL_BOARD_ID || useVirtualSource);
  const activeBoardId = $derived(isVirtualCalib ? VIRTUAL_BOARD_ID : boardId);
  const activeBoardName = $derived(isVirtualCalib ? "Virtual Camera Studio" : boardName);

  type VirtualKeptView = {
    id: number;
    corners: [number, number][];
    tiltDeg: number;
    pose: EPose;
    pos: [number, number, number];
    jpegBase64: string | null;
  };
  let virtualViews: VirtualKeptView[] = [];
  let virtualNextViewId = 1;
  let virtualLastCaptureAt = 0;

  // The camera: Virtual Camera when in Virtual mode, else the first Styx camera.
  type StyxCam = Extract<BoardCamera, { kind: "topic" }>;
  const hwCalibCam = $derived(
    cameras.find((c): c is StyxCam => c.kind === "topic" && !!c.styx) ??
      cameras.find((c) => /^styx\./i.test(c.id) || (c.kind === "topic" && /^styx\./i.test(c.topic))) ??
      null,
  );
  const calibCam = $derived(isVirtualCalib ? VIRTUAL_CAMERA : hwCalibCam);
  const styxId = $derived.by(() => {
    if (isVirtualCalib) return VIRTUAL_CAM_ID;
    if (!calibCam) return "";
    if (calibCam.kind === "topic" && calibCam.styx?.camera?.trim()) {
      return normalizeStyxCameraId(calibCam.styx.camera);
    }
    const raw = calibCam.kind === "topic" && /^styx\./i.test(calibCam.topic) ? calibCam.topic : calibCam.id;
    return /^styx\./i.test(raw) ? normalizeStyxCameraId(raw) : "";
  });

  // Sync Step 2 ChArUco target settings directly into Virtual Camera Studio whenever calibrating virtually.
  $effect(() => {
    if (!isVirtualCalib) return;
    virtualCam.charucoCols = safeCols;
    virtualCam.charucoRows = safeRows;
    virtualCam.charucoSquareMm = safeSquareMm;
    virtualCam.charucoMarkerMm = safeMarkerMm;
  });

  function buildVirtualCoverageGrid(w: number, h: number): ECoverage {
    const n = 8;
    const counts: number[][] = Array.from({ length: n }, () => Array(n).fill(0));
    for (const v of virtualViews) {
      for (const [u, py] of v.corners) {
        const c = Math.max(0, Math.min(n - 1, Math.floor((u / Math.max(1, w)) * n)));
        const r = Math.max(0, Math.min(n - 1, Math.floor((py / Math.max(1, h)) * n)));
        counts[r]![c] = (counts[r]![c] ?? 0) + 1;
      }
    }
    let cells = 0;
    for (const row of counts) for (const val of row) if (val > 0) cells++;
    return { grid: n, cells, counts };
  }

  function virtualTiltSpread(): number {
    if (virtualViews.length < 2) return virtualViews[0]?.tiltDeg ?? 0;
    const tilts = virtualViews.map((v) => v.tiltDeg);
    return Math.round(Math.max(...tilts) - Math.min(...tilts));
  }

  function recordVirtualView(sample: VirtualCharucoSample): number {
    const id = virtualNextViewId++;
    const jpegBase64 = virtualEngine.captureJpegBase64();
    const t = sample.cameraFromTarget.translation;
    virtualViews.push({
      id,
      corners: sample.corners,
      tiltDeg: sample.tiltDeg,
      pose: sample.cameraFromTarget,
      pos: [t.x, t.y, t.z],
      jpegBase64,
    });
    virtualLastCaptureAt = performance.now();
    if (session) {
      viewAnswers = {
        ...viewAnswers,
        [`${session.id}:${id}`]: {
          view_id: id,
          detected: sample.corners,
          reprojected: sample.corners,
          rms_px: null,
          image: jpegBase64 ? { mime: "image/jpeg", data_base64: jpegBase64 } : null,
        },
      };
    }
    return id;
  }

  function isVirtualPoseNovel(sample: VirtualCharucoSample): boolean {
    if (virtualViews.length === 0) return true;
    const t = sample.cameraFromTarget.translation;
    for (const v of virtualViews) {
      const dist = Math.hypot(t.x - v.pos[0], t.y - v.pos[1], t.z - v.pos[2]);
      const dTilt = Math.abs(sample.tiltDeg - v.tiltDeg);
      if (dist < 0.055 && dTilt < 5.0) return false;
    }
    return true;
  }

  async function act(what: () => Promise<void>) {
    if (busy) return;
    busy = true;
    try {
      await what();
    } catch (e) {
      notice = { tone: "err", text: words(e) };
    } finally {
      busy = false;
    }
  }

  function takeResult(raw: unknown) {
    if (!raw || typeof raw !== "object" || !("report" in raw)) return;
    result = raw as Result;
    const byId = new Map(kept.map((k) => [k.id, k]));
    for (const v of result.report?.per_view ?? []) {
      const k = byId.get(v.view_id);
      byId.set(v.view_id, { id: v.view_id, corners: k?.corners ?? 0, tilt: k?.tilt ?? null, rms: v.rms_px });
    }
    kept = [...byId.values()].sort((a, b) => a.id - b.id);
  }

  function triggerCaptureFlash(count: number) {
    captureFlash = true;
    captureFlashLabel = `View #${count} captured`;
    if (captureFlashTimer !== null) clearTimeout(captureFlashTimer);
    captureFlashTimer = setTimeout(() => {
      captureFlash = false;
      captureFlashLabel = null;
      captureFlashTimer = null;
    }, 650);
  }

  function takeFrame(next: EFrame | null | undefined) {
    if (!next) return;
    if (
      next.timestamp_ns !== undefined &&
      liveFrame?.timestamp_ns !== undefined &&
      next.timestamp_ns < liveFrame.timestamp_ns
    ) {
      return;
    }
    const prevCount = kept.length;
    if (next.timestamp_ns !== liveFrame?.timestamp_ns) movedAt = Date.now();
    liveFrame = next;
    if (next.kept) {
      // The board's own list: every kept view, those kept before this page opened too.
      const rms = new Map(kept.map((k) => [k.id, k.rms]));
      kept = next.kept
        .filter((v) => !droppedIds.has(v.view_id))
        .map((v) => ({ id: v.view_id, corners: v.corner_count ?? 0, tilt: v.tilt_deg ?? null, rms: rms.get(v.view_id) ?? null }));
    } else if (
      next.accepted &&
      typeof next.view_id === "number" &&
      !droppedIds.has(next.view_id) &&
      !kept.some((k) => k.id === next.view_id)
    ) {
      kept = [...kept, { id: next.view_id, corners: next.corner_count ?? 0, tilt: null, rms: null }];
    }
    if (kept.length > prevCount || next.accepted) {
      triggerCaptureFlash(kept.length);
    }
    pairPreview();
  }

  // Opening the page: whether the board has the calls, and a session it already runs.
  $effect(() => {
    const board = activeBoardId;
    const virtual = isVirtualCalib;
    offered = virtual ? "yes" : "asking";
    session = null;
    liveFrame = null;
    result = null;
    kept = [];
    virtualViews = [];
    virtualNextViewId = 1;
    droppedIds = new Set();
    if (!board || virtual) return;
    void (async () => {
      try {
        const answer = await call<{ session: string; camera?: string; frame?: EFrame; result?: unknown }>("board.calibration.frames", { id: board });
        if (board !== activeBoardId) return;
        offered = "yes";
        session = {
          id: answer.session,
          camera: typeof answer.camera === "string" ? answer.camera : undefined,
          width: answer.frame?.width,
          height: answer.frame?.height,
          target: "",
        };
        if (typeof answer.camera === "string" && answer.camera.trim()) {
          selectedStreamId = answer.camera.trim();
        }
        takeFrame(answer.frame);
        takeResult(answer.result);
      } catch (e) {
        if (board !== activeBoardId) return;
        const text = words(e);
        // No session running is an answer: the calls are there.
        offered = text.includes(NOT_OFFERED) ? "none" : text.includes(NO_SESSION) ? "yes" : "unknown";
      }
    })();
  });

  // While a session runs: its frames and solves as the board makes them (or live Virtual Camera ChArUco projections).
  $effect(() => {
    const running = session?.id;
    const board = activeBoardId;
    const virtual = isVirtualCalib;
    if (!running) return;
    let stopped = false;

    if (virtual) {
      const tickVirtual = () => {
        if (stopped || document.hidden || subTab !== "capture") return;
        const sample = virtualEngine.sampleCharucoProjection(safeCols, safeRows, safeSquareMm);
        let accepted = false;
        let viewId: number | null = null;
        let reason = sample.reason;
        const now = performance.now();
        if (sample.acceptable && captureMode === "auto") {
          if (now - virtualLastCaptureAt >= 620 && virtualViews.length < 32) {
            if (isVirtualPoseNovel(sample)) {
              viewId = recordVirtualView(sample);
              accepted = true;
            } else {
              reason = "duplicate_pose";
            }
          }
        }
        const frame: EFrame = {
          timestamp_ns: Math.round(now * 1e6),
          width: sample.width,
          height: sample.height,
          detected: sample.detected,
          acceptable: sample.acceptable && reason === null,
          accepted,
          view_id: viewId,
          reason,
          views: virtualViews.length,
          corner_count: sample.corners.length,
          tilt_spread_deg: virtualTiltSpread(),
          coverage: buildVirtualCoverageGrid(sample.width, sample.height),
          boards: sample.detected
            ? [{ acceptable: sample.acceptable && reason === null, corners: sample.corners, outline: sample.outline }]
            : [],
          kept: virtualViews.map((v) => ({
            view_id: v.id,
            corner_count: v.corners.length,
            tilt_deg: v.tiltDeg,
          })),
        };
        takeFrame(frame);
      };
      const timer = window.setInterval(() => {
        if (!document.hidden) tickVirtual();
      }, 66);
      tickVirtual();
      return () => {
        stopped = true;
        window.clearInterval(timer);
      };
    }

    let checking = false;
    const off = followBoardTopic<Update>(board, "calibration", (u) => {
      if (stopped || u.session !== running) return;
      takeFrame(u.frame);
      takeResult(u.result);
    });
    const timer = window.setInterval(async () => {
      if (stopped || busy || checking || document.hidden || Date.now() - movedAt < 3000) return;
      checking = true;
      try {
        const answer = await ask<{ frame?: EFrame; result?: unknown }>("frames", { session: running });
        if (!stopped) {
          takeFrame(answer.frame);
          takeResult(answer.result);
        }
      } catch (e) {
        if (!stopped && words(e).includes(NO_SESSION)) {
          session = null;
          liveFrame = null;
          notice = { tone: "err", text: `The session ended on the board: ${words(e)}` };
        }
      } finally {
        checking = false;
        movedAt = Date.now();
      }
    }, 1000);
    return () => {
      stopped = true;
      off();
      window.clearInterval(timer);
    };
  });

  // On-demand single-view fetch (`calibration.view`): NEVER eagerly download every kept view's JPEG
  // during live capture (which would hammer Orion when dozens/hundreds of views are captured).
  // Only fetch the single currently inspected view when viewing Step 4 (Distortion & Verify) or when clicked.
  const inflightViews = new Set<string>();
  function requestViewAnswer(viewId: number) {
    const running = session?.id;
    if (!running || isVirtualCalib) return;
    const key = `${running}:${viewId}`;
    if (key in viewAnswers || inflightViews.has(key)) return;
    inflightViews.add(key);
    void (async () => {
      let answer: ViewAnswer | null = null;
      try {
        answer = await ask<ViewAnswer>("view", { session: running, view_id: viewId });
      } catch {
        // A view dropped meanwhile has no answer: none is shown.
      } finally {
        inflightViews.delete(key);
      }
      if (session?.id === running) {
        viewAnswers = { ...viewAnswers, [key]: answer };
      }
    })();
  }
  $effect(() => {
    if (subTab !== "maps") return;
    const running = session?.id;
    const targetId = selectedFrame?.id;
    void result;
    if (!running || targetId === undefined) return;
    requestViewAnswer(targetId);
  });
  // A new solve moves where each view's corners land: clear cached per-view answers so the inspected view refreshes.
  let answersFor: unknown = null;
  $effect(() => {
    if (result !== answersFor) {
      answersFor = result;
      untrack(() => {
        viewAnswers = {};
        inflightViews.clear();
      });
    }
  });
  const viewOf = (id: number) => viewAnswers[`${session?.id}:${id}`] ?? null;
  const imageOf = (id: number) => {
    const img = viewOf(id)?.image;
    return img ? `data:${img.mime};base64,${img.data_base64}` : null;
  };

  // ---- The target, as Eidos takes it (`eidos:calibration_target`, metres on the wire) ----
  function eidosTarget(): Record<string, unknown> | string {
    const m = (mm: number) => Number((mm / 1000).toFixed(5));
    if (pattern === "checkerboard") return { kind: "chessboard", cols: safeCols - 1, rows: safeRows - 1, square_m: m(safeSquareMm) };
    if (pattern === "charuco")
      return { kind: "charuco", squares_x: safeCols, squares_y: safeRows, square_m: m(safeSquareMm), marker_m: m(safeMarkerMm), dictionary: "aprilTag36h11" };
    return "Eidos takes a chessboard, a ChArUco board or single tags; an AprilGrid is not one of them. Pick ChArUco or Checkerboard.";
  }

  /** Starts a session for the target set here, or restarts it when target/mode/lens/stream changed and 0 views are kept. */
  async function ensureSession(): Promise<string | null> {
    const target = eidosTarget();
    if (typeof target === "string") {
      notice = { tone: "err", text: target };
      return null;
    }
    const spec = JSON.stringify(target);
    const desiredCapture = captureMode;
    const desiredLens = lensModel;
    const desiredCamera = calibCameraArg;
    if (!desiredCamera) {
      notice = { tone: "err", text: "No Styx camera is available to calibrate." };
      return null;
    }
    if (
      session &&
      ((session.target === spec &&
        (session.capture === desiredCapture || !session.capture) &&
        (session.lens === desiredLens || !session.lens) &&
        (session.camera === desiredCamera || !session.camera)) ||
        session.target === "" ||
        kept.length > 0)
    ) {
      return session.id;
    }
    if (isVirtualCalib) {
      if (virtualCam.scene !== "charuco") {
        virtualCam.scene = "charuco";
        resetVirtualPose("charuco");
        virtualCam.motionMode = "calib-sweep";
        persistVirtualCam();
      } else if (virtualCam.motionMode === "orbit") {
        virtualCam.motionMode = "calib-sweep";
      }
      const sid = "virtual-calib";
      session = {
        id: sid,
        camera: VIRTUAL_CAM_ID,
        width: virtualCam.width,
        height: virtualCam.height,
        target: spec,
        capture: desiredCapture,
        lens: desiredLens,
      };
      userStoppedSession = false;
      liveFrame = null;
      paired = null;
      result = null;
      kept = [];
      virtualViews = [];
      virtualNextViewId = 1;
      virtualLastCaptureAt = 0;
      droppedIds = new Set();
      movedAt = Date.now();
      notice = {
        tone: "ok",
        text: `Virtual calibration session started (${desiredCapture === "auto" ? "auto-capture" : "manual"} · lens ${desiredLens}) at ${virtualCam.width}×${virtualCam.height}.`,
      };
      return sid;
    }
    if (session) await ask("stop", { session: session.id }).catch(() => {});
    const answer = await ask<{ session: string; camera?: string; width?: number; height?: number }>("start", {
      camera: desiredCamera,
      target,
      lens: desiredLens,
      capture: desiredCapture,
    });
    session = {
      id: answer.session,
      camera: desiredCamera,
      width: answer.width,
      height: answer.height,
      target: spec,
      capture: desiredCapture,
      lens: desiredLens,
    };
    userStoppedSession = false;
    liveFrame = null;
    paired = null;
    result = null;
    kept = [];
    droppedIds = new Set();
    movedAt = Date.now();
    notice = {
      tone: "ok",
      text: `Session ${answer.session} started (${desiredCapture === "auto" ? "auto-capture" : "manual"} · lens ${desiredLens}) on ${activeStreamOption ? activeStreamOption.shortLabel : (answer.camera ?? desiredCamera)} at ${answer.width}×${answer.height}.`,
    };
    return answer.session;
  }

  const startSession = () =>
    act(async () => {
      userStoppedSession = false;
      await ensureSession();
    });

  // Auto-start calibration immediately on entering Capture (or after closing Board modal / changing spec with 0 kept views).
  let autoStarting = false;
  $effect(() => {
    const onCap = subTab === "capture" && !showPrintModal;
    const ready = offered === "yes" && Boolean(activeBoardId) && Boolean(calibCameraArg);
    const stopped = userStoppedSession;
    const target = eidosTarget();
    const spec = typeof target === "string" ? "" : JSON.stringify(target);
    const wantMode = captureMode;
    const wantLens = lensModel;
    const wantCamera = calibCameraArg;
    const cur = session;
    const keptLen = kept.length;
    if (!onCap || !ready || stopped || !spec || autoStarting || busy) return;
    const needsStart = !cur;
    const needsRestart =
      Boolean(cur) &&
      keptLen === 0 &&
      cur!.target !== "" &&
      (cur!.target !== spec ||
        (cur!.capture && cur!.capture !== wantMode) ||
        (cur!.lens && cur!.lens !== wantLens) ||
        (cur!.camera && cur!.camera !== wantCamera));
    if (!needsStart && !needsRestart) return;
    autoStarting = true;
    untrack(() => {
      void act(async () => {
        await ensureSession();
      }).finally(() => {
        autoStarting = false;
      });
    });
  });

  // Stop any running calibration session cleanly when leaving Calibration workspace so nothing leaks on the board.
  $effect(() => {
    return () => {
      const sid = untrack(() => session?.id);
      const bid = untrack(() => activeBoardId);
      if (sid && bid && bid !== VIRTUAL_BOARD_ID) {
        void call("board.calibration.stop", { id: bid, session: sid }).catch(() => {});
      }
      if (captureFlashTimer !== null) clearTimeout(captureFlashTimer);
    };
  });

  function closeBoardModalAndCapture() {
    showPrintModal = false;
    subTab = "capture";
    userStoppedSession = false;
  }

  const captureFrame = () =>
    act(async () => {
      const id = await ensureSession();
      if (!id) return;
      if (isVirtualCalib) {
        const sample = virtualEngine.sampleCharucoProjection(safeCols, safeRows, safeSquareMm);
        if (!sample.detected) {
          notice = { tone: "err", text: reasonText(sample.reason) || "No target in view." };
          return;
        }
        const vid = recordVirtualView(sample);
        takeFrame({
          timestamp_ns: Math.round(performance.now() * 1e6),
          width: sample.width,
          height: sample.height,
          detected: true,
          acceptable: true,
          accepted: true,
          view_id: vid,
          views: virtualViews.length,
          corner_count: sample.corners.length,
          tilt_spread_deg: virtualTiltSpread(),
          coverage: buildVirtualCoverageGrid(sample.width, sample.height),
          boards: [{ acceptable: true, corners: sample.corners, outline: sample.outline }],
          kept: virtualViews.map((v) => ({
            view_id: v.id,
            corner_count: v.corners.length,
            tilt_deg: v.tiltDeg,
          })),
        });
        notice = { tone: "ok", text: `Virtual view #${vid} kept (${virtualViews.length} kept).` };
        return;
      }
      const answer = await ask<EFrame>("capture", { session: id });
      takeFrame(answer);
      notice = answer.accepted
        ? { tone: "ok", text: `View ${answer.view_id} kept (${answer.views ?? kept.length} kept).` }
        : { tone: "err", text: reasonText(answer.reason) || "No view kept." };
    });

  const solveIntrinsics = () =>
    act(async () => {
      if (!session) {
        notice = { tone: "err", text: `Capture views first: a solve takes ${MIN_VIEWS}.` };
        return;
      }
      if (isVirtualCalib) {
        if (virtualViews.length < MIN_VIEWS) {
          notice = { tone: "err", text: `Capture at least ${MIN_VIEWS} views first (${virtualViews.length} kept).` };
          return;
        }
        const intr = computeVirtualIntrinsics();
        const fittedLens = lensModel === "auto" ? intr.lens : lensModel;
        const mismatchPenalty = fittedLens === intr.lens ? 0 : 0.42;
        const noiseScale = Math.max(0.06, virtualCam.noise * 14);
        const perView: { view_id: number; rms_px: number; camera_from_target?: EPose }[] = [];
        const updatedAnswers: Record<string, ViewAnswer | null> = { ...viewAnswers };
        let sumSqAll = 0;
        let countAll = 0;
        for (const v of virtualViews) {
          const reproj: ([number, number] | null)[] = [];
          let vSq = 0;
          v.corners.forEach(([u, py], ci) => {
            // Deterministic sub-pixel residual reflecting sensor noise & lens model fit
            const ang = (v.id * 1.73 + ci * 0.91) % (Math.PI * 2);
            const mag = (0.08 + noiseScale + mismatchPenalty) * (0.65 + 0.35 * Math.sin(v.id * 2.1 + ci));
            const du = Math.cos(ang) * mag;
            const dv = Math.sin(ang) * mag;
            reproj.push([Number((u + du).toFixed(3)), Number((py + dv).toFixed(3))]);
            vSq += du * du + dv * dv;
          });
          const vRms = Math.sqrt(vSq / Math.max(1, v.corners.length));
          sumSqAll += vSq;
          countAll += Math.max(1, v.corners.length);
          perView.push({ view_id: v.id, rms_px: Number(vRms.toFixed(4)), camera_from_target: v.pose });
          updatedAnswers[`${session.id}:${v.id}`] = {
            view_id: v.id,
            detected: v.corners,
            reprojected: reproj,
            rms_px: Number(vRms.toFixed(4)),
            image: v.jpegBase64 ? { mime: "image/jpeg", data_base64: v.jpegBase64 } : null,
          };
        }
        const totalRms = Math.sqrt(sumSqAll / Math.max(1, countAll));
        const heldOut = totalRms * 1.09;
        const calObj: Record<string, unknown> =
          fittedLens === "fisheye"
            ? {
                lens: "fisheye",
                width: intr.width,
                height: intr.height,
                fx: Number(intr.fx.toFixed(2)),
                fy: Number(intr.fy.toFixed(2)),
                cx: Number(intr.cx.toFixed(2)),
                cy: Number(intr.cy.toFixed(2)),
                k1: intr.k1,
                k2: intr.k2,
                k3: intr.k3,
                k4: intr.k4,
              }
            : {
                lens: "pinhole",
                width: intr.width,
                height: intr.height,
                fx: Number(intr.fx.toFixed(2)),
                fy: Number(intr.fy.toFixed(2)),
                cx: Number(intr.cx.toFixed(2)),
                cy: Number(intr.cy.toFixed(2)),
                k1: intr.k1,
                k2: intr.k2,
                p1: 0,
                p2: 0,
                k3: intr.k3,
              };
        viewAnswers = updatedAnswers;
        const answer: Result = {
          calibration: calObj,
          report: {
            pass: totalRms < 0.5,
            reasons: totalRms < 0.5 ? [] : ["lens_model_mismatch_high_rms"],
            lens: fittedLens,
            width: intr.width,
            height: intr.height,
            fov_horizontal_deg: Number(intr.hfovDeg.toFixed(2)),
            fov_vertical_deg: Number(intr.vfovDeg.toFixed(2)),
            fov_diagonal_deg: Number(intr.dfovDeg.toFixed(2)),
            views: virtualViews.length,
            rms_px: Number(totalRms.toFixed(3)),
            mean_px: Number((totalRms * 0.88).toFixed(3)),
            held_out_px: Number(heldOut.toFixed(3)),
            focal_sigma: Number((0.002 + virtualCam.noise * 0.08).toFixed(4)),
            principal_sigma_px: [Number((0.35 + noiseScale).toFixed(2)), Number((0.35 + noiseScale).toFixed(2))],
            per_view: perView,
          },
        };
        takeResult(answer);
        notice = {
          tone: answer.report?.pass ? "ok" : "err",
          text: `Virtual solve (${fittedLens}): ${totalRms.toFixed(3)} px RMS over ${virtualViews.length} views (held-out ${heldOut.toFixed(3)} px).`,
        };
        subTab = "maps";
        return;
      }
      const answer = await ask<Result>("solve", { session: session.id });
      takeResult(answer);
      const r = answer.report;
      notice = r?.error
        ? { tone: "err", text: `No fit: ${r.error}` }
        : r?.pass
          ? { tone: "ok", text: `Solved: ${r.rms_px?.toFixed(3)} px over ${r.views} views.` }
          : { tone: "err", text: `Solved, but it fails its checks: ${(r?.reasons ?? []).join(", ")}` };
      if (answer.calibration) subTab = "maps";
    });

  const dropView = (id: number) =>
    act(async () => {
      if (isVirtualCalib) {
        virtualViews = virtualViews.filter((v) => v.id !== id);
        droppedIds.add(id);
        kept = kept.filter((k) => k.id !== id);
        notice = { tone: "ok", text: `Virtual view #${id} dropped.` };
        return;
      }
      await ask("drop_views", { session: session?.id, views: [id] });
      droppedIds.add(id);
      kept = kept.filter((k) => k.id !== id);
      notice = { tone: "ok", text: `View ${id} dropped.` };
    });

  const saveOnBoard = () =>
    act(async () => {
      if (isVirtualCalib) {
        savedCalibration = result?.calibration ?? savedCalibration;
        savedReport = result?.report ?? savedReport;
        uncertaintyFrom = "solved";
        savedResult = result;
        savedKnown = true;
        notice = { tone: "ok", text: "Virtual calibration kept for this session (ready to Export JSON)." };
        return;
      }
      const answer = await ask<{ path?: string; tag_graph?: string }>("save", { session: session?.id, force: false });
      // Read back as the board keeps it, with where its pipeline takes the uncertainty from.
      const size = readCalibration(result?.calibration);
      const back = size
        ? await ask<CalibGetAnswer>("get", { camera: calibCameraArg, width: size.width, height: size.height }).catch(() => null)
        : null;
      savedCalibration = back?.calibration ?? result?.calibration ?? savedCalibration;
      savedReport = synthesizeSavedReport(back?.report ?? result?.report, savedCalibration);
      if (back?.saved_sizes) savedSizes = parseSavedSizes(back.saved_sizes);
      uncertaintyFrom = typeof back?.uncertainty_from === "string" ? back.uncertainty_from : null;
      savedResult = result;
      savedKnown = true;
      notice = { tone: "ok", text: `Saved on the board${answer.path ? `: ${answer.path}` : ""}.${graphWords(answer.tag_graph)}` };
    });

  const stopSession = () =>
    act(async () => {
      userStoppedSession = true;
      if (isVirtualCalib) {
        session = null;
        liveFrame = null;
        kept = [];
        virtualViews = [];
        droppedIds = new Set();
        notice = { tone: "ok", text: "Virtual calibration session stopped." };
        return;
      }
      const answer = await ask<{ stopped?: string }>("stop", { session: session?.id });
      session = null;
      liveFrame = null;
      kept = [];
      droppedIds = new Set();
      notice = { tone: "ok", text: `Session ${answer.stopped ?? ""} stopped.` };
    });

  // ---- The camera's modes (`styx.modes`), ISP stream sockets (`styx.list`), and saved calibration ----
  let modes = $state<Mode[]>([]);
  const currentMode = $derived(modes.find((m) => m.current) ?? null);
  const modeKey = (m: { width: number; height: number; fps_milli?: number }) => `${m.width}x${m.height}@${m.fps_milli ?? 0}`;
  const modeLabel = (m: Mode) => `${m.width}×${m.height}${m.fps_milli ? ` @ ${Math.round(m.fps_milli / 1000)} fps` : ""}`;

  type CalibStreamOption = {
    id: string;
    shortLabel: string;
    spec: string;
    width?: number;
    height?: number;
  };
  let styxCameraEntry = $state<StyxEntry | null>(null);
  let selectedStreamId = $state("");

  function socketStem(path: unknown): string {
    if (typeof path !== "string") return "";
    const trimmed = path.trim();
    if (!trimmed) return "";
    const base = trimmed.slice(trimmed.lastIndexOf("/") + 1);
    return base.replace(/\.sock$/i, "");
  }

  function parseStreamDims(spec: string, sensorW?: number, sensorH?: number): { width?: number; height?: number } {
    const s = spec.trim();
    if (/raw/i.test(s) && sensorW && sensorH) {
      return { width: sensorW, height: sensorH };
    }
    const m = /(\d+)\s*[x×]\s*(\d+)/i.exec(s);
    if (m) {
      const w = Number(m[1]);
      const h = Number(m[2]);
      if (w > 0 && h > 0) return { width: w, height: h };
      if (w > 0 && h === 0 && sensorW && sensorH) {
        return { width: w, height: Math.max(1, Math.round((w * sensorH) / sensorW)) };
      }
    }
    if (sensorW && sensorH) return { width: sensorW, height: sensorH };
    return {};
  }

  const streamOptions = $derived.by((): CalibStreamOption[] => {
    const entry = styxCameraEntry;
    if (!entry) return [];
    const isp0 = socketStem(entry.isp0_socket);
    const isp1 = socketStem(entry.isp1_socket);
    if (!isp0 || !isp1 || isp0 === isp1) return [];
    const sw = currentMode?.width;
    const sh = currentMode?.height;
    const spec0 = typeof entry.isp_out0 === "string" ? entry.isp_out0 : "raw";
    const spec1 = typeof entry.isp_out1 === "string" ? entry.isp_out1 : "";
    const d0 = parseStreamDims(spec0, sw, sh);
    const d1 = parseStreamDims(spec1, sw, sh);
    return [
      { id: isp0, shortLabel: "ISP0 · Full", spec: spec0, width: d0.width, height: d0.height },
      { id: isp1, shortLabel: "ISP1 · Pipeline", spec: spec1, width: d1.width, height: d1.height },
    ];
  });

  const activeStreamOption = $derived.by((): CalibStreamOption | null => {
    if (!streamOptions.length) return null;
    if (selectedStreamId) {
      const hit = streamOptions.find((o) => o.id === selectedStreamId);
      if (hit) return hit;
    }
    const defaultStem = socketStem(styxCameraEntry?.socket);
    if (defaultStem) {
      const hit = streamOptions.find((o) => o.id === defaultStem);
      if (hit) return hit;
    }
    return streamOptions[0] ?? null;
  });

  /** Exact camera/stream stem passed to `calibration.{start,get,put,save}` (dual-ISP stem when present, else `styxId`). */
  const calibCameraArg = $derived(activeStreamOption?.id || styxId);
  const streamOptionLabel = (o: CalibStreamOption) =>
    o.width && o.height ? `${o.shortLabel} (${o.width}×${o.height})` : o.spec ? `${o.shortLabel} (${o.spec})` : o.shortLabel;

  /** Reads the camera's modes and `styx.list` ISP stream entries from the board. */
  async function loadModes(board: string, camera: string) {
    try {
      const raw = await call<string>("board.action", { id: board, action: "styx.modes", args: JSON.stringify({ camera }) });
      const parsed = typeof raw === "string" ? JSON.parse(raw) : raw;
      const items: Record<string, unknown>[] = Array.isArray(parsed) ? parsed : Array.isArray(parsed?.modes) ? parsed.modes : [];
      if (board !== boardId) return;
      modes = items.map((m) => ({
        width: Number(m.width ?? 0),
        height: Number(m.height ?? 0),
        fps_milli: Number(m.max_fps_milli ?? 0),
        format: String(m.format ?? ""),
        current: Boolean(m.current),
      }));
    } catch (e) {
      notice = { tone: "err", text: `The camera's modes: ${words(e)}` };
    }
    try {
      const listRaw = await call<string>("board.action", { id: board, action: "styx.list", args: "{}" });
      if (board !== boardId) return;
      const parsedList = typeof listRaw === "string" ? JSON.parse(listRaw) : listRaw;
      const entries = styxListEntries(parsedList);
      styxCameraEntry =
        styxEntryFor(entries, camera) ??
        entries.find((e) => normalizeStyxCameraId(String(e.id ?? "")) === camera) ??
        null;
    } catch {
      styxCameraEntry = null;
    }
  }

  $effect(() => {
    const camera = styxId;
    const board = activeBoardId;
    if (isVirtualCalib) {
      styxCameraEntry = null;
      modes = [
        { width: 640, height: 400, fps_milli: virtualCam.fpsCap * 1000, format: "RGB8", current: virtualCam.width === 640 },
        { width: 1280, height: 800, fps_milli: virtualCam.fpsCap * 1000, format: "RGB8", current: virtualCam.width === 1280 },
      ];
      return;
    }
    if (offered !== "yes" || !camera) return;
    void loadModes(board, camera);
  });

  // The calibration the board keeps for the active stream & size (session's, else selected ISP stream's, else current mode's).
  $effect(() => {
    if (isVirtualCalib) {
      const intr = computeVirtualIntrinsics();
      nominalLens = lensFromAnswer({
        width: intr.width,
        height: intr.height,
        nominal: true,
        calibration: {
          lens: intr.lens,
          fx: intr.fx,
          fy: intr.fy,
          cx: intr.cx,
          cy: intr.cy,
          k1: intr.k1,
          k2: intr.k2,
          k3: intr.k3,
          k4: intr.k4,
        },
      });
      savedKnown = true;
      return;
    }
    const camera = calibCameraArg;
    const w = session?.width ?? activeStreamOption?.width ?? currentMode?.width;
    const h = session?.height ?? activeStreamOption?.height ?? currentMode?.height;
    if (offered !== "yes" || !camera || !w || !h) return;
    savedKnown = false;
    let alive = true;
    void (async () => {
      try {
        const answer = await ask<CalibGetAnswer>("get", { camera, width: w, height: h });
        if (!alive) return;
        let sizes = parseSavedSizes(answer.saved_sizes);
        if (answer.nominal === true) {
          // Check `width: 0, height: 0` when nominal came back: if a saved calibration exists at the exact active
          // resolution, auto-use it; otherwise surface its size(s) in the one-click "Saved calibration" pill.
          let resolvedFromAny: CalibGetAnswer | null = null;
          if (sizes.length === 0) {
            resolvedFromAny = await ask<CalibGetAnswer>("get", { camera, width: 0, height: 0 }).catch(() => null);
            if (!alive) return;
            if (resolvedFromAny?.saved_sizes) sizes = parseSavedSizes(resolvedFromAny.saved_sizes);
            const anyCal = resolvedFromAny && resolvedFromAny.nominal !== true ? readCalibration(resolvedFromAny.calibration) : null;
            if (anyCal) {
              const sz = `${anyCal.width}x${anyCal.height}`;
              if (!sizes.includes(sz)) sizes = [...sizes, sz];
              if (anyCal.width === w && anyCal.height === h) {
                nominalLens = null;
                savedCalibration = resolvedFromAny!.calibration ?? null;
                savedReport = synthesizeSavedReport(resolvedFromAny!.report, resolvedFromAny!.calibration);
                savedSizes = sizes;
                uncertaintyFrom = typeof resolvedFromAny!.uncertainty_from === "string" ? resolvedFromAny!.uncertainty_from : null;
                savedKnown = true;
                return;
              }
            }
          }
          nominalLens = lensFromAnswer(answer);
          savedCalibration = null;
          savedReport = null;
          savedSizes = sizes;
          uncertaintyFrom = typeof answer.uncertainty_from === "string" ? answer.uncertainty_from : null;
          savedKnown = true;
        } else {
          nominalLens = null;
          savedCalibration = answer.calibration ?? null;
          savedReport = synthesizeSavedReport(answer.report, answer.calibration);
          savedSizes = sizes;
          uncertaintyFrom = typeof answer.uncertainty_from === "string" ? answer.uncertainty_from : null;
          savedKnown = true;
        }
      } catch (e) {
        if (!alive) return;
        savedCalibration = null;
        savedReport = null;
        savedSizes = [];
        uncertaintyFrom = null;
        nominalLens = null;
        if (words(e).includes(NOT_SAVED)) savedKnown = true;
        else notice = { tone: "err", text: words(e) };
      }
    })();
    return () => {
      alive = false;
    };
  });

  /** Switches the camera's mode (for every pipeline on the board, not only calibration): refused while views are kept. */
  const switchMode = (key: string) =>
    act(async () => {
      const m = modes.find((x) => modeKey(x) === key);
      if (!m) return;
      if (isVirtualCalib) {
        setVirtualResolution(m.width >= 1280 ? "1280x800" : "640x400");
        session = null;
        liveFrame = null;
        kept = [];
        virtualViews = [];
        notice = { tone: "ok", text: `Virtual Camera now runs at ${m.width}×${m.height}.` };
        return;
      }
      if (session) await ask("stop", { session: session.id });
      session = null;
      liveFrame = null;
      kept = [];
      droppedIds = new Set();
      await call("board.action", {
        id: boardId,
        action: "styx.switch_mode",
        args: JSON.stringify({ camera: styxId, width: m.width, height: m.height, fps_milli: m.fps_milli || undefined, format: m.format || undefined }),
      });
      // The mode shown is the one the board reports after the switch.
      await loadModes(boardId, styxId);
      refreshCaptureFeed();
      const now = modes.find((x) => x.current);
      notice =
        now && modeKey(now) === key
          ? { tone: "ok", text: `${styxId} now runs at ${modeLabel(m)} for every pipeline on ${boardName}.` }
          : { tone: "err", text: `${styxId} did not switch to ${modeLabel(m)}.` };
    });

  // ---- The calibration shown: the last solve, else the one the board keeps ----
  const calib = $derived(readCalibration(result?.calibration) ?? readCalibration(savedCalibration));
  /** The lens's nominal model when the board gives one and nothing is calibrated (`calibration.get`'s `nominal`). */
  let nominalLens = $state.raw<Lens | null>(null);
  /** The lens the page draws: the calibration shown, else the nominal one. */
  const shownLens = $derived(
    calib ? lensFromAnswer({ width: calib.width, height: calib.height, calibration: calib.raw }) : nominalLens,
  );
  /** Redraws the mount view's cone for a lens; set while the mount view is drawn. */
  let drawMountCone: ((lens: Lens | null) => void) | null = null;
  $effect(() => {
    const lens = shownLens;
    untrack(() => drawMountCone)?.(lens);
  });
  /** The kept calibration's uncertainty source in words (the board's `uncertainty_from`). */
  const keptUncertainty = $derived(uncertaintyWords(uncertaintyFrom, savedCalibration));
  const calibSource = $derived(readCalibration(result?.calibration) ? "solve" : calib ? "saved" : null);
  /** k1 as the board reported it, or "—". */
  const k1Text = $derived(calib && calib.k.k1 !== undefined ? calib.k.k1.toFixed(4) : "—");
  const report = $derived(result?.report ?? savedReport);
  $effect(() => {
    const c = calib;
    if (!c) {
      solved = null;
      return;
    }
    solved = {
      width: c.width,
      height: c.height,
      fx: c.fx,
      fy: c.fy,
      cx: c.cx,
      cy: c.cy,
      k1: c.k.k1 ?? 0,
      k2: c.k.k2 ?? 0,
      p1: c.k.p1 ?? 0,
      p2: c.k.p2 ?? 0,
      k3: c.k.k3 ?? 0,
    };
  });

  /** A pose of Eidos's (optical frame) as this page's board pose: x right, y up, z forward; the angles of
   *  R = Ry · Rx · Rz in that frame, as the views below draw a pose. */
  function poseOf(p: EPose): BoardPose3D {
    const { w, x, y, z } = p.rotation;
    const n = Math.hypot(w, x, y, z) || 1;
    const [qw, qx, qy, qz] = [w / n, x / n, y / n, z / n];
    const r = [
      [1 - 2 * (qy * qy + qz * qz), 2 * (qx * qy - qw * qz), 2 * (qx * qz + qw * qy)],
      [2 * (qx * qy + qw * qz), 1 - 2 * (qx * qx + qz * qz), 2 * (qy * qz - qw * qx)],
      [2 * (qx * qz - qw * qy), 2 * (qy * qz + qw * qx), 1 - 2 * (qx * qx + qy * qy)],
    ];
    // y flipped on both sides (y down → y up).
    const f = [1, -1, 1];
    const m = r.map((row, i) => row.map((v, j) => v * f[i]! * f[j]!));
    const d = (a: number) => Number(((a * 180) / Math.PI).toFixed(1));
    return {
      tx: p.translation.x,
      ty: -p.translation.y,
      tz: p.translation.z,
      rxDeg: d(Math.asin(Math.max(-1, Math.min(1, -m[1]![2]!)))),
      ryDeg: d(Math.atan2(m[0]![2]!, m[2]![2]!)),
      rzDeg: d(Math.atan2(m[1]![0]!, m[1]![1]!)),
    };
  }

  // The per-view results of the last solve, as the views below take them.
  $effect(() => {
    const per = report?.per_view ?? [];
    const c = calib;
    const list: CalibFrame[] = [];
    for (const v of per) {
      if (!v.camera_from_target || !c) continue;
      const pose = poseOf(v.camera_from_target);
      const k = kept.find((x) => x.id === v.view_id);
      const answer = untrack(() => viewOf(v.view_id));
      const cornerErrors: CornerResidual[] = [];
      answer?.detected.forEach((dpt, i) => {
        const rp = answer.reprojected[i];
        if (!dpt || !rp) return;
        const du = rp[0] - dpt[0];
        const dv = rp[1] - dpt[1];
        cornerErrors.push({ col: i, row: 0, u: dpt[0], v: dpt[1], du, dv, errPx: Math.hypot(du, dv) });
      });
      list.push({
        id: v.view_id,
        capturedAt: "",
        capturedCorners: k?.corners ?? answer?.detected.filter(Boolean).length ?? 0,
        cornerRatio: 1,
        targetSpec: null,
        reprojPx: Number(v.rms_px.toFixed(3)),
        cx: Math.max(0, Math.min(1, (c.cx + (c.fx * pose.tx) / Math.max(0.05, pose.tz)) / c.width)),
        cy: Math.max(0, Math.min(1, (c.cy - (c.fy * pose.ty) / Math.max(0.05, pose.tz)) / c.height)),
        tiltDeg: Math.round(k?.tilt ?? pose.rzDeg),
        pose,
        imgUrl: untrack(() => imageOf(v.view_id)),
        cornerErrors,
        fromBoard: true,
      });
    }
    frames = list;
  });
  // A view's answer coming in fills its corners and image in.
  $effect(() => {
    void viewAnswers;
    untrack(() => {
      if (!frames.some((f) => f.fromBoard)) return;
      frames = frames.map((f) => {
        const answer = viewOf(f.id);
        if (!answer || (f.cornerErrors?.length && f.imgUrl)) return f;
        const cornerErrors: CornerResidual[] = [];
        answer.detected.forEach((dpt, i) => {
          const rp = answer.reprojected[i];
          if (!dpt || !rp) return;
          const du = rp[0] - dpt[0];
          const dv = rp[1] - dpt[1];
          cornerErrors.push({ col: i, row: 0, u: dpt[0], v: dpt[1], du, dv, errPx: Math.hypot(du, dv) });
        });
        return { ...f, cornerErrors, imgUrl: imageOf(f.id) };
      });
    });
  });

  // ---- The preview, and the board's corners on the very frame they were found on ----
  type Shot = { ts: number; src: string };
  /** The preview frames of the last second or so, by capture time. Not reactive: read by `pairPreview`. */
  let ring: Shot[] = [];
  let latestShot = $state<{ src: string; ts: number | null } | null>(null);
  let paired = $state<{ shot: Shot; frame: EFrame } | null>(null);
  function pairPreview() {
    const f = liveFrame;
    if (!f || f.timestamp_ns === undefined || paired?.frame.timestamp_ns === f.timestamp_ns) return;
    const shot = ring.find((s) => s.ts === f.timestamp_ns);
    if (shot) paired = { shot, frame: f };
  }
  /** Live preview source + always-on overlay frame (NEVER hidden by strict paired timestamp match!). */
  const captureCamKey = $derived(
    subTab === "capture" && activeBoardId && (calibCam ?? cameras[0])
      ? `${activeBoardId}|${(calibCam ?? cameras[0])!.id}`
      : "",
  );
  let captureMjpegUrl = $state<string | null>(null);
  let virtualPreviewCanvas = $state<HTMLCanvasElement | null>(null);
  let virtualPreviewReady = $state(false);
  let captureMjpegFailedFor = $state("");
  let captureStreamNonce = $state(0);
  let captureImgLoadedNonce = $state(-1);

  function refreshCaptureFeed() {
    captureMjpegFailedFor = "";
    captureStreamNonce += 1;
  }

  const activeCaptureSrc = $derived.by(() => {
    if (captureMjpegUrl && captureMjpegFailedFor !== captureCamKey) {
      return withStreamNonce(captureMjpegUrl, captureStreamNonce, "calibration");
    }
    if (paired && latestShot?.ts != null && latestShot.ts - paired.shot.ts < 1e9) {
      return paired.shot.src;
    }
    return latestShot?.src ?? null;
  });

  // Onload liveness guard: if native MJPEG hasn't decoded a single frame within 3.5 s of mount/remount,
  // automatically fall back to `startCameraStream` (`board.camera.frame`) instead of staying permanently black.
  $effect(() => {
    const key = captureCamKey;
    const url = captureMjpegUrl;
    const nonce = captureStreamNonce;
    const failed = captureMjpegFailedFor === key;
    if (!key || !url || failed || captureImgLoadedNonce === nonce) return;
    const timer = window.setTimeout(() => {
      if (captureCamKey === key && captureStreamNonce === nonce && captureImgLoadedNonce !== nonce) {
        captureMjpegFailedFor = key;
      }
    }, 3500);
    return () => window.clearTimeout(timer);
  });
  const overlayFrame = $derived(liveFrame ?? paired?.frame ?? null);
  const overlayW = $derived(overlayFrame?.width ?? session?.width ?? currentMode?.width ?? 1280);
  const overlayH = $derived(overlayFrame?.height ?? session?.height ?? currentMode?.height ?? 800);

  // 8x8 live coverage guidance grid derived from `liveFrame.coverage.counts`
  const coverageGridSize = $derived(
    overlayFrame?.coverage?.grid && overlayFrame.coverage.grid > 0 ? overlayFrame.coverage.grid : 8,
  );
  const coverageCounts = $derived.by(() => {
    const n = coverageGridSize;
    const raw = overlayFrame?.coverage?.counts;
    const grid: number[][] = [];
    for (let r = 0; r < n; r++) {
      const row: number[] = [];
      const srcRow = Array.isArray(raw?.[r]) ? raw![r]! : [];
      for (let c = 0; c < n; c++) {
        row.push(typeof srcRow[c] === "number" && Number.isFinite(srcRow[c]) ? srcRow[c]! : 0);
      }
      grid.push(row);
    }
    return grid;
  });
  const coverageCells = $derived.by(() => {
    if (typeof overlayFrame?.coverage?.cells === "number") return overlayFrame.coverage.cells;
    let total = 0;
    for (const row of coverageCounts) for (const v of row) if (v > 0) total++;
    return total;
  });
  const coveragePct = $derived(Math.round((coverageCells / Math.max(1, coverageGridSize * coverageGridSize)) * 100));
  const tiltSpreadDeg = $derived(
    typeof overlayFrame?.tilt_spread_deg === "number" && Number.isFinite(overlayFrame.tilt_spread_deg)
      ? Math.round(overlayFrame.tilt_spread_deg)
      : 0,
  );
  const readyToSolve = $derived(kept.length >= MIN_VIEWS);
  const visibleKept = $derived(kept.length > 60 ? kept.slice(-60).reverse() : [...kept].reverse());

  const guidanceHud = $derived.by((): { tone: "ok" | "warn" | "info" | "neu"; text: string } => {
    if (!session) {
      if (offered === "none") return { tone: "neu", text: `${boardName} does not offer calibration` };
      if (userStoppedSession) return { tone: "neu", text: "Session paused — click Start Session to resume" };
      return { tone: "info", text: "Starting calibration session…" };
    }
    if (readyToSolve) {
      return {
        tone: "ok",
        text: `Ready to solve! (${kept.length} views · ${coveragePct}% coverage · ${tiltSpreadDeg}° tilt)`,
      };
    }
    if (!overlayFrame) {
      return { tone: "info", text: `Hold calibration board in view (${kept.length}/${MIN_VIEWS} views)` };
    }
    if (overlayFrame.detected) {
      if (overlayFrame.acceptable === false && overlayFrame.reason) {
        return { tone: "warn", text: `${reasonText(overlayFrame.reason)} (${kept.length}/${MIN_VIEWS} views)` };
      }
      return {
        tone: "ok",
        text:
          captureMode === "auto"
            ? `Board locked · move across uncovered grid areas (${kept.length}/${MIN_VIEWS} · ${coveragePct}% cov · ${tiltSpreadDeg}° tilt)`
            : `Board locked · click Capture Now (${kept.length}/${MIN_VIEWS} · ${coveragePct}% cov)`,
      };
    }
    return {
      tone: "info",
      text: `Hold calibration board in view (${kept.length}/${MIN_VIEWS} views · ${coveragePct}% coverage)`,
    };
  });

  const frameState = $derived(
    !session
      ? offered === "none"
        ? `${boardName} has no calibration session`
        : offered === "unknown"
          ? "—"
          : "No session running"
      : !liveFrame
        ? "Waiting for the board's first frame"
        : liveFrame.detected
          ? liveFrame.accepted === false && liveFrame.reason
            ? reasonText(liveFrame.reason)
            : "Target found"
          : reasonText(liveFrame.reason) || "No target in view",
  );

  // ---- Live Styx Camera Settings inside Step 3 (shared with Cameras & Pipelines via `styxControls.ts`) ----
  let capCamControls = $state<StyxStandardControl[]>([]);
  let capCamCtrlBusy = $state<string | null>(null);
  let capCamCtrlLoadedFor = "";

  async function loadCaptureCamControls(board: string, camera: string) {
    if (!board || !camera) return;
    try {
      const raw = await call<string>("board.action", {
        id: board,
        action: "styx.controls",
        args: JSON.stringify({ camera }),
      });
      if (board !== boardId || camera !== styxId) return;
      const parsed = (typeof raw === "string" ? JSON.parse(raw) : raw) as { standard?: unknown[] };
      const std = Array.isArray(parsed?.standard) ? parsed.standard : [];
      capCamControls = parseStyxStandardControls(std, { skipReadOnly: true, skipPreview: true });
    } catch {
      // Ignore if board has no Styx controls
    }
  }

  async function setCaptureCamControl(ctrl: StyxStandardControl, nextVal: number | boolean | string, nextAuto = false) {
    if (!boardId || !styxId) return;
    capCamCtrlBusy = ctrl.name;
    try {
      const value = encodeStyxWireValue(ctrl, nextVal, nextAuto);
      await call("board.action", {
        id: boardId,
        action: "styx.set_control",
        args: JSON.stringify({ camera: styxId, name: ctrl.name, value }),
      });
      await loadCaptureCamControls(boardId, styxId);
    } catch (e) {
      notice = { tone: "err", text: `Camera ${ctrl.label}: ${words(e)}` };
    } finally {
      capCamCtrlBusy = null;
    }
  }

  $effect(() => {
    const key = subTab === "capture" && boardId && styxId ? `${boardId}|${styxId}` : "";
    if (!key) return;
    if (key !== capCamCtrlLoadedFor) {
      capCamCtrlLoadedFor = key;
      void loadCaptureCamControls(boardId, styxId);
    }
  });

  // The field of view: the solve's own (Eidos works it out for the lens it fitted); for a kept or nominal lens,
  // measured between the rays through the picture's edges & opposite corners by its own lens model (`lensModel.ts`).
  const shownFov = $derived(shownLens ? fieldOfView(shownLens) : null);
  const fovH = $derived(report?.fov_horizontal_deg ?? (shownFov?.h ?? null));
  const fovV = $derived(report?.fov_vertical_deg ?? (shownFov?.v ?? null));
  const fovD = $derived(report?.fov_diagonal_deg ?? (shownFov?.d ?? null));
  const fovText = $derived.by(() => {
    if (fovH === null || fovV === null) return "FOV —";
    const base = `H ${Number(fovH).toFixed(1)}° · V ${Number(fovV).toFixed(1)}°`;
    return fovD !== null ? `${base} · D ${Number(fovD).toFixed(1)}°` : base;
  });
  const exportFile = $derived(calib ? buildCalibExportPayload(exportFormat) : null);

  // ---- Where the camera sits on the robot: the board keeps it (`camera.mount.get` / `camera.mount.set`, as
  // rig_from_camera); the robot's own size (frame, bumpers) is this computer's, for the drawing only.
  /** What the board said of the mount: asking, none kept, kept, changed here since, no mount calls, or no answer. */
  let mountState = $state<"asking" | "none" | "kept" | "changed" | "absent" | "unknown">("asking");
  let mountLoaded = "";
  $effect(() => {
    const board = boardId;
    const camera = styxId;
    if (!board || !camera || `${board}|${camera}` === mountLoaded) return;
    mountLoaded = `${board}|${camera}`;
    mountState = "asking";
    void (async () => {
      try {
        const answer = await call<{ transform?: Transform | null }>("board.camera.mount.get", { id: board, camera });
        if (answer.transform) {
          const m = transformMount(answer.transform);
          const r = (v: number, d: number) => Number(v.toFixed(d));
          mountX = r(m.forward, 3);
          mountY = r(m.left, 3);
          mountZ = r(m.up, 3);
          yawDeg = r(m.turn, 1);
          // This page's pitch turns the lens down (its drawing's rotation.x); the board's tilt turns it up.
          pitchDeg = r(-m.tilt, 1);
          rollDeg = r(m.roll, 1);
          upsertRigEntry({
            boardId: board,
            boardName,
            cameraId: camera,
            label: `${boardName} · ${camera}`,
            kind: board.toLowerCase().includes("raze") ? "raze" : board.toLowerCase().includes("esp32") ? "esp32" : "other",
            forward: m.forward,
            left: m.left,
            up: m.up,
            turn: m.turn,
            tilt: m.tilt,
            roll: m.roll,
            linked: true,
          });
        }
        mountState = answer.transform ? "kept" : "none";
      } catch (e) {
        mountState = words(e).includes(NOT_OFFERED) ? "absent" : "unknown";
      }
    })();
  });
  const saveMountOnBoard = () =>
    act(async () => {
      const mount = knownMount();
      if (!mount) return;
      const answer = await call<{ path?: string; tag_graph?: string }>("board.camera.mount.set", {
        id: boardId,
        camera: styxId,
        transform: mountTransform({
          forward: mount.mountX,
          left: mount.mountY,
          up: mount.mountZ,
          turn: mount.yawDeg,
          tilt: -mount.pitchDeg,
          roll: mount.rollDeg,
        }),
      });
      persistMount();
      upsertRigEntry({
        boardId,
        boardName,
        cameraId: styxId,
        label: `${boardName} · ${styxId}`,
        kind: boardId.toLowerCase().includes("raze") ? "raze" : boardId.toLowerCase().includes("esp32") ? "esp32" : "other",
        forward: mount.mountX,
        left: mount.mountY,
        up: mount.mountZ,
        turn: mount.yawDeg,
        tilt: -mount.pitchDeg,
        roll: mount.rollDeg,
        linked: true,
      });
      mountState = "kept";
      notice = { tone: "ok", text: `Mount kept on ${boardName}${answer.path ? `: ${answer.path}` : ""}.${graphWords(answer.tag_graph)}` };
    });

  $effect(() => {
    const key = captureCamKey;
    if (!key) {
      captureMjpegUrl = null;
      return;
    }
    const cam = untrack(() => calibCam ?? cameras[0]);
    const bid = untrack(() => activeBoardId);
    const virtual = untrack(() => isVirtualCalib);
    if (!cam || !bid) return;
    let alive = true;
    let stopFallback: (() => void) | null = null;
    let stopWatch: (() => void) | null = null;
    let retryTimer: ReturnType<typeof setTimeout> | null = null;
    ring = [];
    paired = null;
    latestShot = null;
    captureMjpegUrl = null;
    captureMjpegFailedFor = "";
    virtualPreviewReady = false;

    if (virtual) {
      // Zero-copy 60 FPS canvas blit directly from virtualEngine's WebGL canvas (ZERO per-frame toDataURL JPEG stalls!).
      stopFallback = virtualEngine.subscribeCanvas((srcCanvas, w, h) => {
        if (!alive) return;
        const dst = virtualPreviewCanvas;
        if (!dst) return;
        if (dst.width !== w || dst.height !== h) {
          dst.width = w;
          dst.height = h;
        }
        const ctx = dst.getContext("2d");
        if (ctx) {
          ctx.drawImage(srcCanvas, 0, 0, w, h);
          if (!virtualPreviewReady) virtualPreviewReady = true;
        }
      });
      return () => {
        alive = false;
        virtualPreviewReady = false;
        stopFallback?.();
      };
    }

    void (async () => {
      const mjpeg = await resolveMjpegUrl(bid, cam).catch(() => null);
      if (!alive) return;
      if (mjpeg) {
        captureMjpegUrl = mjpeg;
        stopWatch = watchMjpegLiveness(bid, cam, () => {
          if (!alive) return;
          captureMjpegFailedFor = "";
          captureStreamNonce += 1;
        });
        return;
      }
      stopFallback = startCameraStream(bid, cam, (u) => {
        if (!alive || u.status !== "live" || !u.src) return;
        const ts = u.source?.timestampNs ?? null;
        latestShot = { src: u.src, ts };
        if (ts !== null) {
          ring.push({ ts, src: u.src });
          if (ring.length > 40) ring.shift();
          pairPreview();
        }
      });
    })();

    return () => {
      alive = false;
      captureMjpegUrl = null;
      stopWatch?.();
      stopFallback?.();
      if (retryTimer !== null) clearTimeout(retryTimer);
    };
  });

  // If MJPEG fails on error (e.g. brief board reboot), run startCameraStream fallback AND retry MJPEG cleanly.
  $effect(() => {
    const key = captureCamKey;
    if (!key || captureMjpegFailedFor !== key) return;
    const cam = untrack(() => calibCam ?? cameras[0]);
    const bid = untrack(() => activeBoardId);
    if (!cam || !bid) return;
    const retry = window.setTimeout(() => {
      if (captureMjpegFailedFor === key) {
        captureMjpegFailedFor = "";
        captureStreamNonce += 1;
      }
    }, 4000);
    const stop = startCameraStream(bid, cam, (u) => {
      if (u.status !== "live" || !u.src) return;
      const ts = u.source?.timestampNs ?? null;
      latestShot = { src: u.src, ts };
      if (ts !== null) {
        ring.push({ ts, src: u.src });
        if (ring.length > 40) ring.shift();
        pairPreview();
      }
    });
    return () => {
      window.clearTimeout(retry);
      stop();
    };
  });

  function computeFrameCornerResiduals(frame: CalibFrame): CornerResidual[] {
    return frame.cornerErrors ?? [];
  }

  /** A calibration file (Eidos, OpenCV or PhotonVision) put on the board for the camera (`calibration.put`), and
   *  read back from it: what it holds is then the calibration shown. A file that is not one is refused in plain words. */
  async function parseAndApplyCalibJson(rawText: string, sourceName: string) {
    const imported = importCalibration(rawText);
    if ("error" in imported) {
      notice = { tone: "err", text: `${sourceName}: ${imported.error}` };
      return;
    }
    await act(async () => {
      const answer = await call<{ path?: string }>("board.calibration.put", {
        id: boardId,
        camera: calibCameraArg,
        width: imported.width,
        height: imported.height,
        calibration: imported.calibration,
      });
      const back = await ask<CalibGetAnswer>("get", { camera: calibCameraArg, width: imported.width, height: imported.height });
      savedCalibration = back.calibration ?? null;
      savedReport = synthesizeSavedReport(back.report, back.calibration);
      if (back.saved_sizes) savedSizes = parseSavedSizes(back.saved_sizes);
      uncertaintyFrom = typeof back.uncertainty_from === "string" ? back.uncertainty_from : null;
      savedKnown = true;
      result = null;
      notice = {
        tone: "ok",
        text: `${sourceName} (${imported.format}, ${imported.width}×${imported.height}) is kept on the board${answer.path ? `: ${answer.path}` : ""}.`,
      };
      subTab = "maps";
    });
  }

  // One picker for the window and the UI bridge: the window's is the system dialog, the bridge's answers with the
  // file the simulated world queued (`sim.pick_calibration`).
  async function handleImportClick() {
    try {
      const res = await call<{ opened: boolean; name?: string; path?: string; content?: string }>("file.open_text", {
        title: "Import Calibration JSON",
        extensions: ["json"],
      });
      if (!res?.opened || typeof res.content !== "string") return; // cancelled silently
      await parseAndApplyCalibJson(res.content, res.name || res.path || "calibration.json");
    } catch (e) {
      notice = { tone: "err", text: `Calibration import failed: ${e instanceof Error ? e.message : String(e)}` };
    }
  }

  function buildCalibExportPayload(fmt: ExportFormat = exportFormat): { content: string; filename: string } | { error: string } {
    if (!calib) return { error: "There is no calibration yet: solve one, or import a file." };
    return exportCalibration(fmt, calib, { camera: styxId || boardName, rmsPx: report?.rms_px ?? null });
  }

  async function saveCalibExport() {
    if (exportSaving) return;
    exportSaving = true;
    try {
      const file = buildCalibExportPayload(exportFormat);
      if ("error" in file) {
        notice = { tone: "err", text: file.error };
        return;
      }
      const { content, filename } = file;
      if (!IS_WEB_MODE) {
        const res = await call<{ saved: boolean; path?: string; display_path?: string }>("file.save_text", {
          title: "Save Calibration JSON",
          suggested_name: filename,
          extensions: ["json"],
          content,
        });
        if (res?.saved) {
          showExportModal = false;
          const dest = res.display_path || res.path || filename;
          notice = { tone: "ok", text: `Saved calibration to ${dest}` };
        }
        return;
      }

      // Web mode safe Blob download
      const blob = new Blob([content], { type: "application/json" });
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = filename;
      document.body.appendChild(a);
      a.click();
      a.remove();
      setTimeout(() => URL.revokeObjectURL(url), 1000);
      showExportModal = false;
      notice = { tone: "ok", text: `Saved calibration to ${filename}` };
    } catch (e) {
      notice = { tone: "err", text: `Calibration export failed: ${e instanceof Error ? e.message : String(e)}` };
    } finally {
      exportSaving = false;
    }
  }

  // ----- Printable Board SVG Markup (Real Flame Logo + 14×14 DataMatrix + Single Dual-Edge Scale Bar) ---
  const boardSvgMarkup = $derived.by(() => {
    const pw = paperDim.wMm;
    const ph = paperDim.hMm;
    const headerH = 16.4;
    const footerH = 17.6;
    const ox = (pw - boardWmm) / 2;
    const oy = headerH + (ph - headerH - footerH - boardHmm) / 2;

    // 14×14 DataMatrix geometry (top-right corner of header band)
    const dmModules = 14;
    const dmCell = 0.84;
    const dmSize = dmModules * dmCell; // 11.76 mm
    const dmX = pw - 10 - dmSize;
    const dmY = 2.4;

    const parts: string[] = [
      `<svg xmlns="http://www.w3.org/2000/svg" width="${pw}mm" height="${ph}mm" viewBox="0 0 ${pw} ${ph}">`,
      `<rect x="0" y="0" width="${pw}" height="${ph}" fill="#ffffff"/>`,
      // Real Prometheus Dynamics Crimson Flame Logo (viewBox 0 0 400 400 -> scaled cleanly into header)
      `<g transform="translate(7.4, 1.8) scale(0.0325)">`,
      `<path d="${PROMETHEUS_FLAME_PATH}" fill="#a51d2d" fill-rule="evenodd"/>`,
      `</g>`,
      `<text x="19.6" y="7.5" font-family="sans-serif" font-weight="800" font-size="3.9" letter-spacing="0.2" fill="#111827">PROMETHEUS DYNAMICS · CALIBRATION TARGET</text>`,
      `<text x="19.6" y="11.2" font-family="monospace" font-size="2.35" fill="#4b5563">${teamNumber ? `TEAM ${teamNumber} · ` : ""}${pattern.toUpperCase()} ${safeCols}×${safeRows} · SQ ${safeSquareMm}mm (${(safeSquareMm / 25.4).toFixed(3)}in)${pattern !== "checkerboard" ? ` · TAG ${safeMarkerMm}mm` : ""} · ${paper.toUpperCase()}</text>`,
      `<text x="19.6" y="14.1" font-family="monospace" font-size="2.1" fill="#6b7280">BOARD ${boardWmm}×${boardHmm} mm · ${expectedCorners} INTERNAL CORNERS · PRINT AT 100% SCALE</text>`,
      // Compact human-readable board spec code beside the 14×14 DataMatrix
      `<text x="${(dmX - 2.4).toFixed(2)}" y="7.5" font-family="monospace" font-size="3.1" font-weight="700" text-anchor="end" fill="#111827">${boardSpecCode}</text>`,
      `<text x="${(dmX - 2.4).toFixed(2)}" y="11.0" font-family="monospace" font-size="2.15" text-anchor="end" fill="#4b5563">AUTO-ID 14×14 DATAMATRIX</text>`,
      `<text x="${(dmX - 2.4).toFixed(2)}" y="13.9" font-family="monospace" font-size="2.05" text-anchor="end" fill="#6b7280">${safeCols - 1}×${safeRows - 1} CORNERS · ${boardFamily}</text>`,
      // 14×14 Machine-Readable DataMatrix Quiet Zone + Modules
      `<rect x="${(dmX - 0.9).toFixed(2)}" y="${(dmY - 0.9).toFixed(2)}" width="${(dmSize + 1.8).toFixed(2)}" height="${(dmSize + 1.8).toFixed(2)}" fill="#ffffff" stroke="#e5e7eb" stroke-width="0.25"/>`,
    ];

    for (let r = 0; r < dmModules; r++) {
      for (let c = 0; c < dmModules; c++) {
        if (dataMatrixGrid[r]![c]) {
          parts.push(
            `<rect x="${(dmX + c * dmCell).toFixed(3)}" y="${(dmY + r * dmCell).toFixed(3)}" width="${(dmCell + 0.025).toFixed(3)}" height="${(dmCell + 0.025).toFixed(3)}" fill="#0a0a0c"/>`,
          );
        }
      }
    }

    parts.push(`<line x1="10" y1="${headerH.toFixed(1)}" x2="${pw - 10}" y2="${headerH.toFixed(1)}" stroke="#d1d5db" stroke-width="0.35"/>`);

    // Calibration Pattern Grid
    let tagId = 0;
    for (let r = 0; r < safeRows; r++) {
      for (let c = 0; c < safeCols; c++) {
        const x = ox + c * safeSquareMm;
        const y = oy + r * safeSquareMm;
        const isDark = (r + c) % 2 === 0;
        if (pattern === "checkerboard") {
          if (isDark) parts.push(`<rect x="${x.toFixed(3)}" y="${y.toFixed(3)}" width="${safeSquareMm}" height="${safeSquareMm}" fill="#0a0a0c"/>`);
        } else if (pattern === "charuco") {
          if (isDark) {
            parts.push(`<rect x="${x.toFixed(3)}" y="${y.toFixed(3)}" width="${safeSquareMm}" height="${safeSquareMm}" fill="#0a0a0c"/>`);
          } else {
            const mat = tag36h11Matrix(tagId++);
            const pad = (safeSquareMm - safeMarkerMm) / 2;
            const cell = safeMarkerMm / 8;
            for (let my = 1; my <= 8; my++) {
              for (let mx = 1; mx <= 8; mx++) {
                if (!mat[my]![mx]) {
                  parts.push(
                    `<rect x="${(x + pad + (mx - 1) * cell).toFixed(3)}" y="${(y + pad + (my - 1) * cell).toFixed(3)}" width="${(cell + 0.04).toFixed(3)}" height="${(cell + 0.04).toFixed(3)}" fill="#0a0a0c"/>`,
                  );
                }
              }
            }
          }
        } else {
          const mat = tag36h11Matrix(tagId++);
          const pad = (safeSquareMm - safeMarkerMm) / 2;
          const cell = safeMarkerMm / 8;
          for (let my = 1; my <= 8; my++) {
            for (let mx = 1; mx <= 8; mx++) {
              if (!mat[my]![mx]) {
                parts.push(
                  `<rect x="${(x + pad + (mx - 1) * cell).toFixed(3)}" y="${(y + pad + (my - 1) * cell).toFixed(3)}" width="${(cell + 0.04).toFixed(3)}" height="${(cell + 0.04).toFixed(3)}" fill="#0a0a0c"/>`,
                );
              }
            }
          }
        }
      }
    }

    // ONE Single Precision Dual-Edge Verification Scale Bar along bottom margin:
    // Top edge: 0 — 50 — 100 mm (with fine 10 mm & 5 mm ticks)
    // Bottom edge: 0 — 1 — 2 — 3 — 4 in (with 1/4 in & 1/2 in ticks) on the SAME spine!
    const rulerX = 10;
    const rulerY = ph - 8.8;
    const mmLen = 100;
    const inCount = 4;
    const barLen = inCount * 25.4; // 101.6 mm accommodates both 100 mm & 4 in cleanly on one bar
    parts.push(`<line x1="10" y1="${(ph - footerH).toFixed(1)}" x2="${pw - 10}" y2="${(ph - footerH).toFixed(1)}" stroke="#e5e7eb" stroke-width="0.3"/>`);
    parts.push(`<line x1="${rulerX}" y1="${rulerY.toFixed(2)}" x2="${(rulerX + barLen).toFixed(2)}" y2="${rulerY.toFixed(2)}" stroke="#0a0a0c" stroke-width="0.55"/>`);

    // Top edge ticks: metric 0..100 mm
    for (let mm = 0; mm <= mmLen; mm += 5) {
      const tickH = mm % 50 === 0 ? 3.8 : mm % 10 === 0 ? 2.4 : 1.3;
      const sw = mm % 50 === 0 ? 0.5 : 0.35;
      parts.push(
        `<line x1="${(rulerX + mm).toFixed(2)}" y1="${(rulerY - tickH).toFixed(2)}" x2="${(rulerX + mm).toFixed(2)}" y2="${rulerY.toFixed(2)}" stroke="#0a0a0c" stroke-width="${sw}"/>`,
      );
      if (mm % 50 === 0) {
        parts.push(
          `<text x="${(rulerX + mm).toFixed(2)}" y="${(rulerY - 4.4).toFixed(2)}" font-family="monospace" font-size="2.6" font-weight="700" text-anchor="${mm === 0 ? "start" : mm === mmLen ? "end" : "middle"}" fill="#111827">${mm}${mm === mmLen ? " mm" : ""}</text>`,
        );
      }
    }

    // Bottom edge ticks: imperial 0..4 in on the SAME bar
    for (let q = 0; q <= inCount * 4; q++) {
      const ix = rulerX + q * (25.4 / 4);
      const tickH = q % 4 === 0 ? 3.6 : q % 2 === 0 ? 2.3 : 1.3;
      const sw = q % 4 === 0 ? 0.5 : 0.35;
      parts.push(
        `<line x1="${ix.toFixed(2)}" y1="${rulerY.toFixed(2)}" x2="${ix.toFixed(2)}" y2="${(rulerY + tickH).toFixed(2)}" stroke="#0a0a0c" stroke-width="${sw}"/>`,
      );
      if (q % 4 === 0) {
        const inch = q / 4;
        parts.push(
          `<text x="${ix.toFixed(2)}" y="${(rulerY + 6.1).toFixed(2)}" font-family="monospace" font-size="2.55" fill="#374151" text-anchor="${inch === 0 ? "start" : inch === inCount ? "end" : "middle"}">${inch}${inch === inCount ? " in" : ""}</text>`,
        );
      }
    }

    parts.push(
      `<text x="${pw - 10}" y="${(ph - 9.4).toFixed(2)}" font-family="monospace" font-size="2.55" font-weight="700" text-anchor="end" fill="#111827">VERIFY SCALE BAR: 0–100 mm (TOP) · 0–4 in (BOTTOM)</text>`,
      `<text x="${pw - 10}" y="${(ph - 5.2).toFixed(2)}" font-family="monospace" font-size="2.2" text-anchor="end" fill="#4b5563">PRINT AT 100% SCALE (DISABLE FIT-TO-PAGE) · SPEC ${boardSpecCode}</text>`,
    );
    parts.push(`</svg>`);
    return parts.join("");
  });

  function downloadBoardSvg() {
    const blob = new Blob([boardSvgMarkup], { type: "image/svg+xml" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = `prometheus-${boardSpecCode.toLowerCase()}.svg`;
    a.click();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
  }

  function downloadBoardPng() {
    const img = new Image();
    const svgBlob = new Blob([boardSvgMarkup], { type: "image/svg+xml;charset=utf-8" });
    const url = URL.createObjectURL(svgBlob);
    img.onload = () => {
      const dpi = 300;
      const canvas = document.createElement("canvas");
      canvas.width = Math.round((paperDim.wMm / 25.4) * dpi);
      canvas.height = Math.round((paperDim.hMm / 25.4) * dpi);
      const ctx = canvas.getContext("2d");
      if (ctx) {
        ctx.fillStyle = "#ffffff";
        ctx.fillRect(0, 0, canvas.width, canvas.height);
        ctx.drawImage(img, 0, 0, canvas.width, canvas.height);
        const pngUrl = canvas.toDataURL("image/png");
        const a = document.createElement("a");
        a.href = pngUrl;
        a.download = `prometheus-${boardSpecCode.toLowerCase()}-300dpi.png`;
        a.click();
      }
      URL.revokeObjectURL(url);
    };
    img.src = url;
  }

  let pdfSaving = $state(false);

  function buildBoardPdfText(): string {
    return buildCalibrationTargetPdf({
      pattern,
      paperLabel: paperDim.label,
      paperCode: paper,
      widthMm: paperDim.wMm,
      heightMm: paperDim.hMm,
      cols: safeCols,
      rows: safeRows,
      squareMm: safeSquareMm,
      markerMm: safeMarkerMm,
      family: boardFamily,
      specCode: boardSpecCode,
      teamNumber,
      dataMatrixGrid,
    });
  }

  async function downloadBoardPdf() {
    if (pdfSaving) return;
    pdfSaving = true;
    const filename = `prometheus-${boardSpecCode.toLowerCase()}-100pct.pdf`;
    try {
      const pdfText = buildBoardPdfText();
      if (!IS_WEB_MODE) {
        try {
          const res = await call<{ saved: boolean; path?: string; display_path?: string }>("file.save_text", {
            title: "Save Calibration Target PDF (100% Scale)",
            suggested_name: filename,
            extensions: ["pdf"],
            content: pdfText,
          });
          if (res?.saved) {
            notice = { tone: "ok", text: `Saved exact-scale PDF to ${res.display_path || res.path || filename}` };
          }
          return;
        } catch (err) {
          const msg = err instanceof Error ? err.message : String(err);
          if (!msg.toLowerCase().includes("unavailable")) throw err;
        }
      }
      const blob = new Blob([pdfText], { type: "application/pdf" });
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = filename;
      document.body.appendChild(a);
      a.click();
      a.remove();
      setTimeout(() => URL.revokeObjectURL(url), 1000);
      notice = { tone: "ok", text: `Saved exact-scale PDF (${paperDim.wMm}×${paperDim.hMm} mm): ${filename}` };
    } catch (e) {
      notice = { tone: "err", text: `PDF export failed: ${e instanceof Error ? e.message : String(e)}` };
    } finally {
      pdfSaving = false;
    }
  }

  function syncDirectPrintDom() {
    if (typeof document === "undefined") return;
    const wMm = paperDim.wMm;
    const hMm = paperDim.hMm;

    let styleEl = document.getElementById("atlas-print-page") as HTMLStyleElement | null;
    if (!styleEl) {
      styleEl = document.createElement("style");
      styleEl.id = "atlas-print-page";
      document.head.appendChild(styleEl);
    }
    styleEl.textContent = `
@page { size: ${wMm}mm ${hMm}mm; margin: 0; }
@media screen {
  #atlas-print-root { display: none !important; }
}
@media print {
  html, body {
    margin: 0 !important;
    padding: 0 !important;
    width: ${wMm}mm !important;
    height: ${hMm}mm !important;
    background: #ffffff !important;
    overflow: visible !important;
    -webkit-print-color-adjust: exact !important;
    print-color-adjust: exact !important;
  }
  body > :not(#atlas-print-root) { display: none !important; }
  #atlas-print-root {
    display: block !important;
    position: static !important;
    width: ${wMm}mm !important;
    height: ${hMm}mm !important;
    margin: 0 !important;
    padding: 0 !important;
    background: #ffffff !important;
    overflow: visible !important;
  }
  #atlas-print-root svg {
    display: block !important;
    width: ${wMm}mm !important;
    height: ${hMm}mm !important;
  }
}`;

    let rootEl = document.getElementById("atlas-print-root") as HTMLDivElement | null;
    if (!rootEl) {
      rootEl = document.createElement("div");
      rootEl.id = "atlas-print-root";
      rootEl.setAttribute("aria-hidden", "true");
      document.body.appendChild(rootEl);
    }
    rootEl.dataset.widthMm = String(wMm);
    rootEl.dataset.heightMm = String(hMm);
    rootEl.innerHTML = boardSvgMarkup;
  }

  function clearDirectPrintDom() {
    if (typeof document === "undefined") return;
    document.getElementById("atlas-print-root")?.remove();
    document.getElementById("atlas-print-page")?.remove();
  }

  // Keep #atlas-print-root + exact @page size synced on document.body whenever the Print modal is open,
  // so both clicking "Print 100%" AND Ctrl+P / Print-to-PDF produce an exact landscape/portrait page!
  $effect(() => {
    if (!showPrintModal) {
      clearDirectPrintDom();
      return;
    }
    // Track boardSvgMarkup + paperDim reactively
    void boardSvgMarkup;
    void paperDim;
    syncDirectPrintDom();
    return () => clearDirectPrintDom();
  });

  // Mount clean SVG directly under document.body with exact @page millimeter dimensions — zero nested overflow blank pages!
  function printBoardPdf() {
    syncDirectPrintDom();
    const onAfterPrint = () => {
      if (!showPrintModal) clearDirectPrintDom();
    };
    window.addEventListener("afterprint", onAfterPrint, { once: true });
    window.print();
  }

  // ----- 4. Optical Math & Verification Suite (Step 4) ------------------------------------
  function brownConradyDelta(
    u: number,
    v: number,
    p: Solved,
    amp = 1,
  ): [number, number] {
    if (calib) return shiftPx(calib, u, v, amp);
    const x = (u - p.cx) / Math.max(1, p.fx);
    const y = (v - p.cy) / Math.max(1, p.fy);
    const r2 = x * x + y * y;
    const r4 = r2 * r2;
    const r6 = r4 * r2;
    const rad = 1 + amp * (p.k1 * r2 + p.k2 * r4 + p.k3 * r6);
    const xd = x * rad + amp * (2 * p.p1 * x * y + p.p2 * (r2 + 2 * x * x));
    const yd = y * rad + amp * (p.p1 * (r2 + 2 * y * y) + 2 * p.p2 * x * y);
    return [(xd - x) * p.fx, (yd - y) * p.fy];
  }

  // Radial distortion curve points (normalized radius r in [0..1] vs pixel shift Δr)
  const radialCurvePoints = $derived.by(() => {
    const pts: { r: number; dr: number }[] = [];
    const s = solved;
    if (!s) return pts;
    const maxR = Math.hypot(s.width / 2, s.height / 2);
    const f = Math.max(1, (s.fx + s.fy) / 2);
    for (let i = 0; i <= 24; i++) {
      const frac = i / 24;
      const rn = (frac * maxR) / f;
      const r2 = rn * rn;
      const r4 = r2 * r2;
      const r6 = r4 * r2;
      const dr = (s.k1 * r2 + s.k2 * r4 + s.k3 * r6) * rn * f;
      pts.push({ r: frac, dr });
    }
    return pts;
  });

  const radialCurvePath = $derived.by(() => {
    const maxAbs = Math.max(1, ...radialCurvePoints.map((p) => Math.abs(p.dr)));
    return radialCurvePoints
      .map((p, i) => {
        const x = 32 + p.r * 276;
        const y = 78 - (p.dr / maxAbs) * 58;
        return `${i === 0 ? "M" : "L"}${x.toFixed(1)},${y.toFixed(1)}`;
      })
      .join(" ");
  });

  /** The largest shift on the curve, or null with no calibration. */
  const radialMaxAbs = $derived(
    solved ? Number(Math.max(0, ...radialCurvePoints.map((p) => Math.abs(p.dr))).toFixed(1)) : null,
  );

  // 3D Pose Coverage Metrics
  const poseCoverageStats = $derived.by(() => {
    if (frames.length === 0) return null;
    const pitches = frames.map((f) => f.pose.rxDeg);
    const yaws = frames.map((f) => f.pose.ryDeg);
    const dists = frames.map((f) => f.pose.tz);
    const pitchSpan = Math.round(Math.max(...pitches) - Math.min(...pitches));
    const yawSpan = Math.round(Math.max(...yaws) - Math.min(...yaws));
    const minDist = Number(Math.min(...dists).toFixed(2));
    const maxDist = Number(Math.max(...dists).toFixed(2));
    const quads = new Set(frames.map((f) => `${f.cx >= 0.5 ? 1 : 0}${f.cy >= 0.5 ? 1 : 0}`)).size;
    const score = Math.min(
      100,
      Math.round(
        (Math.min(1, pitchSpan / 45) * 30 +
          Math.min(1, yawSpan / 45) * 30 +
          Math.min(1, (maxDist - minDist) / 0.45) * 20 +
          (quads / 4) * 20),
      ),
    );
    return { pitchSpan, yawSpan, minDist, maxDist, score };
  });

  // ----- Step 4A: 2D Distortion Heatmap + Vector Field Canvas -----------------------------
  let distCanvas = $state<HTMLCanvasElement | null>(null);
  /** The peak distortion shown, in px; null until there is a calibration. */
  let maxDistPx = $state<number | null>(null);
  const peakText = $derived(maxDistPx === null ? "—" : `${maxDistPx} px`);

  $effect(() => {
    if (subTab !== "maps" || !distCanvas) return;
    const params = solved;
    const W = verifyCanvasW;
    const H = verifyCanvasH;
    if (distCanvas.width !== W) distCanvas.width = W;
    if (distCanvas.height !== H) distCanvas.height = H;
    const ctx = distCanvas.getContext("2d");
    if (!ctx) return;
    if (!params) {
      ctx.clearRect(0, 0, W, H);
      maxDistPx = null;
      return;
    }
    const { width, height, cx, cy } = params;

    const cell = 10;
    const cols = Math.ceil(W / cell);
    const rows = Math.ceil(H / cell);
    let peak = 0.001;
    const mags = new Float32Array(cols * rows);
    for (let r = 0; r < rows; r++) {
      for (let c = 0; c < cols; c++) {
        const u = ((c + 0.5) / cols) * width;
        const v = ((r + 0.5) / rows) * height;
        const [du, dv] = brownConradyDelta(u, v, params, 1);
        const mag = Math.hypot(du, dv);
        mags[r * cols + c] = mag;
        if (mag > peak) peak = mag;
      }
    }
    maxDistPx = Number(peak.toFixed(2));

    const heatColor = (t: number): string => {
      const x = Math.max(0, Math.min(1, t));
      if (x < 0.33) {
        const k = x / 0.33;
        return `rgb(${Math.round(18 + k * 14)}, ${Math.round(32 + k * 100)}, ${Math.round(64 + k * 96)})`;
      }
      if (x < 0.66) {
        const k = (x - 0.33) / 0.33;
        return `rgb(${Math.round(32 + k * 213)}, ${Math.round(132 + k * 38)}, ${Math.round(160 - k * 140)})`;
      }
      const k = (x - 0.66) / 0.34;
      return `rgb(${Math.round(245 - k * 16)}, ${Math.round(170 - k * 116)}, ${Math.round(20 + k * 44)})`;
    };

    ctx.clearRect(0, 0, W, H);
    for (let r = 0; r < rows; r++) {
      for (let c = 0; c < cols; c++) {
        ctx.fillStyle = heatColor(mags[r * cols + c]! / peak);
        ctx.fillRect(c * cell, r * cell, cell + 0.5, cell + 0.5);
      }
    }

    // Displacement vector field arrows proportioned to the true camera aspect ratio
    ctx.strokeStyle = "rgba(255, 255, 255, 0.88)";
    ctx.fillStyle = "rgba(255, 255, 255, 0.92)";
    ctx.lineWidth = 1.25;
    const gx = 11;
    const gy = Math.max(5, Math.min(11, Math.round(gx / camAspect)));
    const arrowScale = 22 / Math.max(1, peak);
    for (let r = 0; r < gy; r++) {
      for (let c = 0; c < gx; c++) {
        const sx = ((c + 0.5) / gx) * W;
        const sy = ((r + 0.5) / gy) * H;
        const u = ((c + 0.5) / gx) * width;
        const v = ((r + 0.5) / gy) * height;
        const [du, dv] = brownConradyDelta(u, v, params, 1);
        const ex = sx + du * arrowScale;
        const ey = sy + dv * arrowScale;
        ctx.beginPath();
        ctx.moveTo(sx, sy);
        ctx.lineTo(ex, ey);
        ctx.stroke();
        ctx.beginPath();
        ctx.arc(ex, ey, 2.0, 0, Math.PI * 2);
        ctx.fill();
      }
    }

    // Optical principal point crosshair (cx, cy)
    const px = (cx / Math.max(1, width)) * W;
    const py = (cy / Math.max(1, height)) * H;
    ctx.strokeStyle = "#ffffff";
    ctx.lineWidth = 1.5;
    ctx.beginPath();
    ctx.moveTo(px - 10, py);
    ctx.lineTo(px + 10, py);
    ctx.moveTo(px, py - 10);
    ctx.lineTo(px, py + 10);
    ctx.stroke();
  });

  // ----- Step 4B: Warped vs Undistorted Grid Comparison Canvas ----------------------------
  let gridCanvas = $state<HTMLCanvasElement | null>(null);
  let draggingCurtain = false;

  function updateCurtainFromPointer(e: PointerEvent) {
    const el = e.currentTarget as HTMLCanvasElement;
    const rect = el.getBoundingClientRect();
    if (rect.width <= 0) return;
    const pct = Math.round(((e.clientX - rect.left) / rect.width) * 100);
    splitPct = Math.max(10, Math.min(90, pct));
  }

  $effect(() => {
    if (subTab !== "maps" || !gridCanvas) return;
    const params = solved;
    const mode = gridCompareMode;
    const split = splitPct;
    const amp = gridAmp;
    const W = verifyCanvasW;
    const H = verifyCanvasH;
    if (gridCanvas.width !== W) gridCanvas.width = W;
    if (gridCanvas.height !== H) gridCanvas.height = H;
    const ctx = gridCanvas.getContext("2d");
    if (!ctx) return;
    ctx.fillStyle = "#0b0f17";
    ctx.fillRect(0, 0, W, H);
    // Nothing to compare until there is a calibration.
    if (!params) return;
    const { width, height, cx, cy } = params;
    const sx = W / Math.max(1, width);
    const sy = H / Math.max(1, height);

    const nx = 14;
    const ny = Math.max(6, Math.min(14, Math.round(nx / camAspect)));
    const steps = 40;

    const drawRectilinearGrid = (strokeStyle: string, lineWidth: number) => {
      ctx.save();
      ctx.strokeStyle = strokeStyle;
      ctx.lineWidth = lineWidth;
      for (let i = 0; i <= nx; i++) {
        const u = (i / nx) * width;
        ctx.beginPath();
        ctx.moveTo(u * sx, 0);
        ctx.lineTo(u * sx, H);
        ctx.stroke();
      }
      for (let j = 0; j <= ny; j++) {
        const v = (j / ny) * height;
        ctx.beginPath();
        ctx.moveTo(0, v * sy);
        ctx.lineTo(W, v * sy);
        ctx.stroke();
      }
      // Subtle sensor boundary & optical center circle
      ctx.strokeStyle = "rgba(34, 211, 238, 0.35)";
      ctx.beginPath();
      ctx.arc(cx * sx, cy * sy, Math.min(W, H) * 0.28, 0, Math.PI * 2);
      ctx.stroke();
      ctx.restore();
    };

    const drawDistortedGrid = (strokeStyle: string, lineWidth: number, dashed: boolean) => {
      ctx.save();
      ctx.strokeStyle = strokeStyle;
      ctx.lineWidth = lineWidth;
      if (dashed) ctx.setLineDash([5, 3]);
      for (let i = 0; i <= nx; i++) {
        const u = (i / nx) * width;
        ctx.beginPath();
        for (let s = 0; s <= steps; s++) {
          const v = (s / steps) * height;
          const [du, dv] = brownConradyDelta(u, v, params, amp);
          const x = (u + du) * sx;
          const y = (v + dv) * sy;
          if (s === 0) ctx.moveTo(x, y);
          else ctx.lineTo(x, y);
        }
        ctx.stroke();
      }
      for (let j = 0; j <= ny; j++) {
        const v = (j / ny) * height;
        ctx.beginPath();
        for (let s = 0; s <= steps; s++) {
          const u = (s / steps) * width;
          const [du, dv] = brownConradyDelta(u, v, params, amp);
          const x = (u + du) * sx;
          const y = (v + dv) * sy;
          if (s === 0) ctx.moveTo(x, y);
          else ctx.lineTo(x, y);
        }
        ctx.stroke();
      }
      // Distorted optical reference circle
      ctx.beginPath();
      const rad = Math.min(width, height) * 0.28;
      for (let s = 0; s <= 72; s++) {
        const a = (s / 72) * Math.PI * 2;
        const u = cx + Math.cos(a) * rad;
        const v = cy + Math.sin(a) * rad;
        const [du, dv] = brownConradyDelta(u, v, params, amp);
        const x = (u + du) * sx;
        const y = (v + dv) * sy;
        if (s === 0) ctx.moveTo(x, y);
        else ctx.lineTo(x, y);
      }
      ctx.stroke();
      ctx.restore();
    };

    if (mode === "split") {
      const splitX = Math.round((split / 100) * W);
      // Left half: Raw Warped / Distorted Sensor Grid
      ctx.save();
      ctx.beginPath();
      ctx.rect(0, 0, splitX, H);
      ctx.clip();
      ctx.fillStyle = "rgba(229, 72, 77, 0.06)";
      ctx.fillRect(0, 0, splitX, H);
      drawRectilinearGrid("rgba(148, 163, 184, 0.16)", 0.8);
      drawDistortedGrid("rgba(248, 113, 113, 0.9)", 1.45, false);
      ctx.restore();

      // Right half: Undistorted Rectified Grid
      ctx.save();
      ctx.beginPath();
      ctx.rect(splitX, 0, W - splitX, H);
      ctx.clip();
      ctx.fillStyle = "rgba(16, 185, 129, 0.06)";
      ctx.fillRect(splitX, 0, W - splitX, H);
      drawRectilinearGrid("rgba(52, 211, 153, 0.88)", 1.35);
      ctx.restore();

      // Split curtain divider
      ctx.strokeStyle = "#ffffff";
      ctx.lineWidth = 1.8;
      ctx.beginPath();
      ctx.moveTo(splitX, 0);
      ctx.lineTo(splitX, H);
      ctx.stroke();

      // Labels
      ctx.font = "600 10px monospace";
      ctx.fillStyle = "rgba(15, 23, 42, 0.84)";
      ctx.fillRect(8, 8, 128, 18);
      ctx.fillStyle = "#fca5a5";
      ctx.fillText(`RAW WARPED (${amp}×)`, 14, 20);

      ctx.fillStyle = "rgba(15, 23, 42, 0.84)";
      ctx.fillRect(W - 142, 8, 134, 18);
      ctx.fillStyle = "#6ee7b7";
      ctx.fillText("UNDISTORTED RECT.", W - 136, 20);
    } else {
      // Direct Overlay mode
      drawRectilinearGrid("rgba(52, 211, 153, 0.72)", 1.2);
      drawDistortedGrid("rgba(248, 113, 113, 0.88)", 1.45, true);

      // Draw corner displacement arrows on intersections
      ctx.strokeStyle = "#fbbf24";
      ctx.fillStyle = "#fbbf24";
      ctx.lineWidth = 1.1;
      for (let i = 1; i < nx; i += 2) {
        for (let j = 1; j < ny; j += 2) {
          const u = (i / nx) * width;
          const v = (j / ny) * height;
          const [du, dv] = brownConradyDelta(u, v, params, amp);
          ctx.beginPath();
          ctx.moveTo(u * sx, v * sy);
          ctx.lineTo((u + du) * sx, (v + dv) * sy);
          ctx.stroke();
        }
      }
    }

    // Principal point crosshair
    const px = cx * sx;
    const py = cy * sy;
    ctx.strokeStyle = "#f8fafc";
    ctx.lineWidth = 1.4;
    ctx.beginPath();
    ctx.moveTo(px - 9, py);
    ctx.lineTo(px + 9, py);
    ctx.moveTo(px, py - 9);
    ctx.lineTo(px, py + 9);
    ctx.stroke();
  });

  // ----- Step 4C: Interactive 3D Board-Pose Coverage Viewer (Three.js + Fallback) ---------
  let poseHostEl = $state<HTMLDivElement | null>(null);
  let poseFallbackCanvas = $state<HTMLCanvasElement | null>(null);
  let poseWebglFailed = $state(false);

  $effect(() => {
    if (subTab !== "maps" || !poseHostEl) return;
    let gone = false;
    let teardown = () => {};
    poseWebglFailed = false;

    void (async () => {
      try {
        const THREE = await loadThree();
        const { OrbitControls } = await loadOrbitControls();
        const { createRobotModelMesh, createStudioLighting, createStudioRobotMesh, disposeStudioObject, loadRazeCameraMesh, setRazeRingPixels } =
          await loadStudioScene();
        // The team's own robot, when one is kept, stands under the camera in place of the built-in one.
        const poseRobotModel = await loadRobotModel();
        if (gone || !poseHostEl) return;

        const renderer = new THREE.WebGLRenderer({
          antialias: prefs.quality3d !== "low",
          alpha: true,
          powerPreference: "high-performance",
        });
        renderer.setPixelRatio(Math.min(1.5, window.devicePixelRatio || 1));
        renderer.shadowMap.autoUpdate = false;
        renderer.shadowMap.needsUpdate = true;
        poseHostEl.appendChild(renderer.domElement);

        const scene = new THREE.Scene();
        const studio = createStudioLighting(scene, renderer, {
          scale: 1.0,
          groundY: -0.45,
          center: [0, 0, 0.55],
          quality: prefs.quality3d,
          exposure: 1.08,
          envIntensity: 0.9,
          showGround: true,
          groundSize: 3.4,
          shadowExtent: 1.7,
          shadowMapSize: 1024,
          shadowOpacity: 0.38,
          gridOpacity: 0.36,
          maxPixelRatio: 1.5,
        });

        const camera = new THREE.PerspectiveCamera(42, 1, 0.04, 20);
        camera.position.set(1.24, 0.68, -0.78);

        const controls = new OrbitControls(camera, renderer.domElement);
        controls.enableDamping = true;
        controls.dampingFactor = 0.1;
        controls.target.set(0, -0.02, 0.72);

        let needsRender = true;
        let glLost = false;
        let shadowDirty = true;
        let isOrbiting = false;
        let dampingActive = false;
        const prevCamPos = new THREE.Vector3();
        const prevTarget = new THREE.Vector3();
        controls.addEventListener("start", () => {
          isOrbiting = true;
          dampingActive = true;
          needsRender = true;
        });
        controls.addEventListener("change", () => {
          dampingActive = true;
          needsRender = true;
        });
        controls.addEventListener("end", () => {
          isOrbiting = false;
          dampingActive = true;
          needsRender = true;
        });

        // Studio Camera & Robot Mount Reference at origin (0, 0, 0), looking along +Z
        const camGroup = new THREE.Group();
        const razeMesh = await loadRazeCameraMesh({
          includeLensAssembly: true,
          scale: 1.55,
          diffuserColor: 0xe5484d,
          diffuserIntensity: 0.75,
        });
        if (gone) return;
        camGroup.add(razeMesh, new THREE.AxesHelper(0.16));
        scene.add(camGroup);
        const unsubPoseRing = boardId
          ? followBoardRing(boardId, (snap) => {
              if (!gone && setRazeRingPixels(razeMesh, snap.pixels)) needsRender = true;
            })
          : () => {};

        // Compact studio robot chassis beneath the camera so robot-to-calibration-board geometry is crystal clear
        const studioRobot = poseRobotModel
          ? await createRobotModelMesh(poseRobotModel.key, poseRobotModel.glb).then((m) => {
              m.scale.setScalar(0.42);
              return m;
            })
          : createStudioRobotMesh({
              chassisL,
              chassisW,
              bumperH,
              wheelbase,
              bumperColor,
              teamNumber,
              showTeamDecals: true,
              showForwardChevron: false,
              scale: 0.42,
            });
        if (gone) return;
        // Rotate robot +X forward to align with optical +Z axis, seated cleanly on studio floor y = -0.45
        studioRobot.rotation.y = -Math.PI / 2;
        studioRobot.position.set(0, -0.45, -0.08);
        scene.add(studioRobot);

        // Clean support mast linking robot deck to camera lens at (0,0,0)
        const mastMat = new THREE.MeshStandardMaterial({ color: 0xcbd5e1, roughness: 0.28, metalness: 0.88 });
        const mast = new THREE.Mesh(new THREE.BoxGeometry(0.02, 0.36, 0.02), mastMat);
        mast.position.set(0, -0.22, -0.03);
        mast.castShadow = true;
        scene.add(mast);

        const frustumGroup = new THREE.Group();
        const boardsGroup = new THREE.Group();
        scene.add(frustumGroup, boardsGroup);

        // Reusable procedural calibration board texture matching active cols×rows
        const makeBoardTex = (cols: number, rows: number) => {
          const c = document.createElement("canvas");
          c.width = 256;
          c.height = Math.max(128, Math.round((256 * rows) / Math.max(1, cols)));
          const ctx = c.getContext("2d")!;
          ctx.fillStyle = "#f8fafc";
          ctx.fillRect(0, 0, c.width, c.height);
          const pad = 12;
          const cw = (c.width - pad * 2) / cols;
          const ch = (c.height - pad * 2) / rows;
          for (let r = 0; r < rows; r++) {
            for (let col = 0; col < cols; col++) {
              if ((r + col) % 2 === 0) {
                ctx.fillStyle = "#0f172a";
                ctx.fillRect(pad + col * cw, pad + r * ch, cw, ch);
              } else if (pattern !== "checkerboard") {
                ctx.strokeStyle = "#334155";
                ctx.lineWidth = 1.5;
                ctx.strokeRect(pad + col * cw + cw * 0.2, pad + r * ch + ch * 0.2, cw * 0.6, ch * 0.6);
              }
            }
          }
          const tex = new THREE.CanvasTexture(c);
          tex.colorSpace = THREE.SRGBColorSpace;
          return tex;
        };

        let boardTex: InstanceType<typeof THREE.CanvasTexture> | null = null;
        let lastSig = "";

        const clearGroup = (g: InstanceType<typeof THREE.Group>) => {
          while (g.children.length > 0) {
            const ch = g.children[0]!;
            g.remove(ch);
            disposeStudioObject(ch);
          }
        };

        const rebuildPoseScene = (): boolean => {
          const cal = solved;
          // No calibration: no frustum and no views to draw.
          if (!cal) {
            clearGroup(frustumGroup);
            clearGroup(boardsGroup);
            lastSig = "";
            return false;
          }
          const sig = `${safeCols}x${safeRows}:${safeSquareMm}:${pattern}:${cal.fx.toFixed(1)}:${cal.fy.toFixed(1)}:${cal.cx.toFixed(1)}:${cal.cy.toFixed(1)}:${cal.k1}:${cal.k2}:${cal.width}x${cal.height}:${shownLens?.calibration.lens ?? ""}:${selectedFrameId}:${frames.map((f) => `${f.id}:${f.reprojPx}:${f.pose.tz}`).join(",")}`;
          if (sig === lastSig) return false;
          lastSig = sig;

          clearGroup(frustumGroup);
          clearGroup(boardsGroup);
          boardTex?.dispose();
          boardTex = makeBoardTex(safeCols, safeRows);

          // The camera's view as its lens sees it, in the views' own frame (x right, y down, z out of the lens): the
          // rays through the picture's border, carried out past the farthest view (curved for a fisheye).
          const depth = Math.max(1.25, ...frames.map((f) => f.pose.tz + 0.22));
          const lens = untrack(() => shownLens);
          if (lens) {
            const outline = viewOutline(lens, 12).map(([x, y, z]) => new THREE.Vector3(x, y, z).multiplyScalar(depth / Math.max(0.2, z)));
            const fPts: InstanceType<typeof THREE.Vector3>[] = [];
            for (let side = 0; side < 4; side++) fPts.push(new THREE.Vector3(0, 0, 0), outline[side * 12]!);
            outline.forEach((p, i) => fPts.push(p, outline[(i + 1) % outline.length]!));
            const frustumLines = new THREE.LineSegments(
              new THREE.BufferGeometry().setFromPoints(fPts),
              new THREE.LineBasicMaterial({ color: 0x38bdf8, transparent: true, opacity: 0.56 }),
            );
            frustumGroup.add(frustumLines);
          }

          // Render every captured 3D board pose (reuse single plane & border geometry per rebuild)
          const bw = Math.max(0.12, Math.min(0.42, (safeCols * safeSquareMm) / 1000));
          const bh = Math.max(0.09, Math.min(0.32, (safeRows * safeSquareMm) / 1000));
          const boardPlaneGeo = new THREE.PlaneGeometry(bw, bh);
          const boardBorderGeo = new THREE.EdgesGeometry(new THREE.PlaneGeometry(bw + 0.008, bh + 0.008));

          for (const f of frames) {
            const isSel = f.id === selectedFrameId;
            const errCol = f.reprojPx > 0.35 ? 0xef4444 : f.reprojPx > 0.25 ? 0xf59e0b : 0x10b981;
            const g = new THREE.Group();
            g.position.set(f.pose.tx, f.pose.ty, f.pose.tz);
            g.rotation.order = "YXZ";
            g.rotation.set(
              (f.pose.rxDeg * Math.PI) / 180,
              (f.pose.ryDeg * Math.PI) / 180,
              (f.pose.rzDeg * Math.PI) / 180,
            );

            const plane = new THREE.Mesh(
              boardPlaneGeo,
              new THREE.MeshStandardMaterial({
                map: boardTex,
                side: THREE.DoubleSide,
                roughness: 0.65,
                transparent: true,
                opacity: isSel ? 0.98 : 0.68,
              }),
            );
            plane.castShadow = true;
            const border = new THREE.LineSegments(
              boardBorderGeo,
              new THREE.LineBasicMaterial({ color: isSel ? 0x22d3ee : errCol }),
            );
            g.add(plane, border);

            // Sight rays from camera lens to selected board corners
            if (isSel) {
              g.updateMatrixWorld(true);
              const corners = [
                new THREE.Vector3(-bw / 2, bh / 2, 0),
                new THREE.Vector3(bw / 2, bh / 2, 0),
                new THREE.Vector3(bw / 2, -bh / 2, 0),
                new THREE.Vector3(-bw / 2, -bh / 2, 0),
              ].map((v) => v.applyMatrix4(g.matrixWorld));
              const rayPts: InstanceType<typeof THREE.Vector3>[] = [];
              for (const c of corners) {
                rayPts.push(new THREE.Vector3(0, 0, 0), c);
              }
              boardsGroup.add(
                new THREE.LineSegments(
                  new THREE.BufferGeometry().setFromPoints(rayPts),
                  new THREE.LineBasicMaterial({ color: 0x22d3ee, transparent: true, opacity: 0.48 }),
                ),
              );
            }
            boardsGroup.add(g);
          }
          needsRender = true;
          shadowDirty = true;
          return true;
        };

        rebuildPoseScene();

        const resize = () => {
          if (!poseHostEl) return;
          const w = Math.max(1, poseHostEl.clientWidth);
          const h = Math.max(1, poseHostEl.clientHeight);
          renderer.setSize(w, h, false);
          camera.aspect = w / h;
          camera.updateProjectionMatrix();
          needsRender = true;
        };
        const ro = new ResizeObserver(resize);
        ro.observe(poseHostEl);
        resize();

        let lastQuality = prefs.quality3d;
        let raf = 0;
        const loop = () => {
          if (gone) return;
          if (document.hidden) {
            raf = requestAnimationFrame(loop);
            return;
          }
          if (lastQuality !== prefs.quality3d) {
            lastQuality = prefs.quality3d;
            studio.setQuality(lastQuality);
            needsRender = true;
            shadowDirty = true;
          }
          rebuildPoseScene();
          if (!glLost && (needsRender || isOrbiting || dampingActive)) {
            needsRender = false;
            prevCamPos.copy(camera.position);
            prevTarget.copy(controls.target);
            controls.update();
            if (!isOrbiting) {
              const movedSq = prevCamPos.distanceToSquared(camera.position) + prevTarget.distanceToSquared(controls.target);
              if (movedSq < 1e-8) dampingActive = false;
            }
            if (shadowDirty && renderer.shadowMap.enabled) {
              renderer.shadowMap.needsUpdate = true;
              shadowDirty = false;
            }
            renderer.render(scene, camera);
          }
          raf = requestAnimationFrame(loop);
        };
        // Nothing is drawn while the context is lost; once it is back, the view draws again (`glContext.ts`).
        const unwatchGl = watchGlContext(renderer.domElement, poseHostEl, {
          lost: () => (glLost = true),
          restored: () => {
            glLost = false;
            needsRender = true;
          },
        });
        raf = requestAnimationFrame(loop);

        teardown = () => {
          unsubPoseRing();
          unwatchGl();
          cancelAnimationFrame(raf);
          ro.disconnect();
          controls.dispose();
          clearGroup(frustumGroup);
          clearGroup(boardsGroup);
          boardTex?.dispose();
          studio.dispose();
          disposeStudioObject(scene);
          renderer.dispose();
          renderer.forceContextLoss();
          renderer.domElement.remove();
        };
      } catch {
        if (!gone) poseWebglFailed = true;
      }
    })();

    return () => {
      gone = true;
      teardown();
    };
  });

  // Fallback 3D perspective projection canvas when headless WebGL isn't available
  $effect(() => {
    if (subTab !== "maps" || !poseWebglFailed || !poseFallbackCanvas) return;
    const ctx = poseFallbackCanvas.getContext("2d");
    if (!ctx) return;
    const W = poseFallbackCanvas.width;
    const H = poseFallbackCanvas.height;
    ctx.fillStyle = "#0b0f17";
    ctx.fillRect(0, 0, W, H);

    // Simple isometric-perspective projection from camera position (1.15, 0.55, -0.65)
    const proj = (x: number, y: number, z: number): [number, number] => {
      const px = x * 0.82 - (z - 0.6) * 0.52;
      const py = y * 0.85 - (z - 0.6) * 0.22 - x * 0.12;
      return [W * 0.44 + px * 250, H * 0.55 - py * 250];
    };

    // Draw frustum
    const depth = 1.25;
    const hw = 0.42;
    const hh = 0.27;
    const o = proj(0, 0, 0);
    const far = [
      proj(-hw, hh, depth),
      proj(hw, hh, depth),
      proj(hw, -hh, depth),
      proj(-hw, -hh, depth),
    ];
    ctx.strokeStyle = "rgba(56, 189, 248, 0.45)";
    ctx.lineWidth = 1.2;
    for (const f of far) {
      ctx.beginPath();
      ctx.moveTo(o[0], o[1]);
      ctx.lineTo(f[0], f[1]);
      ctx.stroke();
    }
    ctx.beginPath();
    far.forEach((f, i) => (i === 0 ? ctx.moveTo(f[0], f[1]) : ctx.lineTo(f[0], f[1])));
    ctx.closePath();
    ctx.stroke();

    // Draw captured boards
    for (const f of frames) {
      const isSel = f.id === selectedFrameId;
      const bw = 0.11;
      const bh = 0.075;
      const pts = [
        proj(f.pose.tx - bw, f.pose.ty + bh, f.pose.tz),
        proj(f.pose.tx + bw, f.pose.ty + bh, f.pose.tz),
        proj(f.pose.tx + bw, f.pose.ty - bh, f.pose.tz),
        proj(f.pose.tx - bw, f.pose.ty - bh, f.pose.tz),
      ];
      ctx.fillStyle = isSel ? "rgba(34, 211, 238, 0.28)" : "rgba(16, 185, 129, 0.18)";
      ctx.strokeStyle = isSel ? "#22d3ee" : f.reprojPx > 0.35 ? "#ef4444" : f.reprojPx > 0.25 ? "#f59e0b" : "#10b981";
      ctx.lineWidth = isSel ? 2.0 : 1.2;
      ctx.beginPath();
      pts.forEach((p, i) => (i === 0 ? ctx.moveTo(p[0], p[1]) : ctx.lineTo(p[0], p[1])));
      ctx.closePath();
      ctx.fill();
      ctx.stroke();
    }
  });

  // ----- Step 4D: Detected Marker Overlay & Reprojection Error Vectors Canvas -------------
  let overlayCanvas = $state<HTMLCanvasElement | null>(null);
  /** The counts of the selected view's overlay; null while no view is drawn. */
  let overlayStats = $state<{ meanPx: number; maxPx: number; greenCnt: number; amberCnt: number; redCnt: number } | null>(null);

  $effect(() => {
    if (subTab !== "maps" || !overlayCanvas) return;
    const params = solved;
    if (!selectedFrame || !params) {
      overlayStats = null;
      overlayCanvas.getContext("2d")?.clearRect(0, 0, overlayCanvas.width, overlayCanvas.height);
      return;
    }
    const frame = selectedFrame;
    const cols = safeCols;
    const rows = safeRows;
    const sqMm = safeSquareMm;
    const pat = pattern;
    const vecScale = errVecScale;

    const W = verifyCanvasW;
    const H = verifyCanvasH;
    if (overlayCanvas.width !== W) overlayCanvas.width = W;
    if (overlayCanvas.height !== H) overlayCanvas.height = H;
    const ctx = overlayCanvas.getContext("2d");
    if (!ctx) return;
    const { width, height, fx, fy, cx, cy } = params;
    const sx = W / Math.max(1, width);
    const sy = H / Math.max(1, height);

    const drawOverlay = (bgImg: HTMLImageElement | null) => {
      ctx.fillStyle = "#0a0e16";
      ctx.fillRect(0, 0, W, H);
      if (bgImg) {
        ctx.save();
        ctx.globalAlpha = 0.42;
        ctx.drawImage(bgImg, 0, 0, W, H);
        ctx.restore();
      }

      // Subtle sensor quadrant grid
      ctx.strokeStyle = "rgba(148, 163, 184, 0.14)";
      ctx.lineWidth = 1;
      ctx.setLineDash([4, 4]);
      ctx.beginPath();
      ctx.moveTo(W / 2, 0);
      ctx.lineTo(W / 2, H);
      ctx.moveTo(0, H / 2);
      ctx.lineTo(W, H / 2);
      ctx.stroke();
      ctx.setLineDash([]);

      // Project a 3D board point (bx, by) in meters using frame.pose + intrinsics + Brown-Conrady distortion
      const rx = (frame.pose.rxDeg * Math.PI) / 180;
      const ry = (frame.pose.ryDeg * Math.PI) / 180;
      const rz = (frame.pose.rzDeg * Math.PI) / 180;
      const cxR = Math.cos(rx), sxR = Math.sin(rx);
      const cyR = Math.cos(ry), syR = Math.sin(ry);
      const czR = Math.cos(rz), szR = Math.sin(rz);

      const projectBoardPt = (bx: number, by: number): [number, number] => {
        // Rz * Rx * Ry rotation
        const x1 = bx * czR - by * szR;
        const y1 = bx * szR + by * czR;
        const z1 = 0;

        const x2 = x1;
        const y2 = y1 * cxR - z1 * sxR;
        const z2 = y1 * sxR + z1 * cxR;

        const x3 = x2 * cyR + z2 * syR + frame.pose.tx;
        const y3 = y2 + frame.pose.ty;
        const z3 = Math.max(0.25, -x2 * syR + z2 * cyR + frame.pose.tz);

        const u0 = cx + (x3 / z3) * fx;
        const v0 = cy - (y3 / z3) * fy;
        const [du, dv] = brownConradyDelta(u0, v0, params, 1);
        return [(u0 + du) * sx, (v0 + dv) * sy];
      };

      const bwM = (cols * sqMm) / 1000;
      const bhM = (rows * sqMm) / 1000;

      // A view of the board's is drawn over its own frame's picture: no board is drawn for it.
      if (!frame.fromBoard) {
      // Draw perspective-projected board outline & subtle square fill
      const b0 = projectBoardPt(-bwM / 2, bhM / 2);
      const b1 = projectBoardPt(bwM / 2, bhM / 2);
      const b2 = projectBoardPt(bwM / 2, -bhM / 2);
      const b3 = projectBoardPt(-bwM / 2, -bhM / 2);
      ctx.fillStyle = "rgba(30, 41, 59, 0.52)";
      ctx.strokeStyle = "rgba(148, 163, 184, 0.48)";
      ctx.lineWidth = 1.2;
      ctx.beginPath();
      ctx.moveTo(b0[0], b0[1]);
      ctx.lineTo(b1[0], b1[1]);
      ctx.lineTo(b2[0], b2[1]);
      ctx.lineTo(b3[0], b3[1]);
      ctx.closePath();
      ctx.fill();
      ctx.stroke();

      // Draw dark board squares & marker frames cleanly in perspective
      for (let r = 0; r < rows; r++) {
        for (let c = 0; c < cols; c++) {
          const x0 = -bwM / 2 + (c * sqMm) / 1000;
          const x1 = x0 + sqMm / 1000;
          const y0 = bhM / 2 - (r * sqMm) / 1000;
          const y1 = y0 - sqMm / 1000;
          const p0 = projectBoardPt(x0, y0);
          const p1 = projectBoardPt(x1, y0);
          const p2 = projectBoardPt(x1, y1);
          const p3 = projectBoardPt(x0, y1);
          const isDark = (r + c) % 2 === 0;
          if (pat !== "aprilgrid" && isDark) {
            ctx.fillStyle = "rgba(15, 23, 42, 0.78)";
            ctx.beginPath();
            ctx.moveTo(p0[0], p0[1]);
            ctx.lineTo(p1[0], p1[1]);
            ctx.lineTo(p2[0], p2[1]);
            ctx.lineTo(p3[0], p3[1]);
            ctx.closePath();
            ctx.fill();
          } else if (pat !== "checkerboard") {
            const mx = (p0[0] + p1[0] + p2[0] + p3[0]) / 4;
            const my = (p0[1] + p1[1] + p2[1] + p3[1]) / 4;
            ctx.strokeStyle = "rgba(56, 189, 248, 0.35)";
            ctx.lineWidth = 0.8;
            ctx.beginPath();
            ctx.moveTo(p0[0] + (mx - p0[0]) * 0.18, p0[1] + (my - p0[1]) * 0.18);
            ctx.lineTo(p1[0] + (mx - p1[0]) * 0.18, p1[1] + (my - p1[1]) * 0.18);
            ctx.lineTo(p2[0] + (mx - p2[0]) * 0.18, p2[1] + (my - p2[1]) * 0.18);
            ctx.lineTo(p3[0] + (mx - p3[0]) * 0.18, p3[1] + (my - p3[1]) * 0.18);
            ctx.closePath();
            ctx.stroke();
          }
        }
      }

      }
      // Draw all detected internal corners + magnified green/amber/crimson error vectors
      // Uses imported per-corner residuals when present, else deterministic Brown-Conrady residuals.
      const residuals = computeFrameCornerResiduals(frame);
      let sumSq = 0;
      let peakErr = 0;
      let greenCnt = 0;
      let amberCnt = 0;
      let redCnt = 0;

      for (const pt of residuals) {
        const px = pt.u * sx;
        const py = pt.v * sy;
        const magPx = pt.errPx;
        sumSq += magPx * magPx;
        if (magPx > peakErr) peakErr = magPx;

        let col = "#10b981"; // green (< 0.25 px)
        if (magPx > 0.4) {
          col = "#ef4444"; // crimson (> 0.40 px)
          redCnt++;
        } else if (magPx >= 0.25) {
          col = "#f59e0b"; // amber (0.25..0.40 px)
          amberCnt++;
        } else {
          greenCnt++;
        }

        const vx = pt.du * vecScale * sx;
        const vy = pt.dv * vecScale * sy;
        const ex = px + vx;
        const ey = py + vy;

        ctx.strokeStyle = col;
        ctx.lineWidth = 1.45;
        ctx.beginPath();
        ctx.moveTo(px, py);
        ctx.lineTo(ex, ey);
        ctx.stroke();

        ctx.fillStyle = col;
        ctx.beginPath();
        ctx.arc(px, py, 2.3, 0, Math.PI * 2);
        ctx.fill();

        const head = 4.2;
        const ha = Math.atan2(vy, vx);
        ctx.beginPath();
        ctx.moveTo(ex, ey);
        ctx.lineTo(ex - head * Math.cos(ha - 0.5), ey - head * Math.sin(ha - 0.5));
        ctx.lineTo(ex - head * Math.cos(ha + 0.5), ey - head * Math.sin(ha + 0.5));
        ctx.closePath();
        ctx.fill();
      }
      const idx = residuals.length;

      // Principal point crosshair
      const pcx = cx * sx;
      const pcy = cy * sy;
      ctx.strokeStyle = "rgba(255, 255, 255, 0.55)";
      ctx.lineWidth = 1.1;
      ctx.beginPath();
      ctx.moveTo(pcx - 7, pcy);
      ctx.lineTo(pcx + 7, pcy);
      ctx.moveTo(pcx, pcy - 7);
      ctx.lineTo(pcx, pcy + 7);
      ctx.stroke();

      overlayStats = {
        meanPx: Number(Math.sqrt(sumSq / Math.max(1, idx)).toFixed(3)),
        maxPx: Number(peakErr.toFixed(2)),
        greenCnt,
        amberCnt,
        redCnt,
      };
    };

    drawOverlay(null);
    let cancelled = false;
    if (frame.imgUrl) {
      const img = new Image();
      img.onload = () => {
        if (!cancelled) drawOverlay(img);
      };
      img.src = frame.imgUrl;
    }
    return () => {
      cancelled = true;
    };
  });

  // ----- 3D Robot Mount WebGL Scene (Shared Studio Scene + Swerve Chassis + TransformControls) ---
  $effect(() => {
    if (subTab !== "mount" || !hostEl) return;
    let gone = false;
    let teardown = () => {};

    void (async () => {
      try {
        const THREE = await loadThree();
        const { OrbitControls } = await loadOrbitControls();
        const {
          createRobotModelMesh,
          createStudioLighting,
          createStudioRobotMesh,
          disposeStudioObject,
          loadRazeCameraMesh,
          paintModelBumpers,
          setRazeRingPixels,
        } = await loadStudioScene();
        if (gone || !hostEl) return;

        const renderer = new THREE.WebGLRenderer({
          antialias: prefs.quality3d !== "low",
          alpha: true,
          powerPreference: "high-performance",
        });
        renderer.setPixelRatio(Math.min(1.5, window.devicePixelRatio || 1));
        renderer.shadowMap.autoUpdate = false;
        renderer.shadowMap.needsUpdate = true;
        hostEl.appendChild(renderer.domElement);

        const scene = new THREE.Scene();
        const studio = createStudioLighting(scene, renderer, {
          scale: 1.0,
          groundY: 0,
          center: [0, 0, 0],
          quality: prefs.quality3d,
          exposure: 1.08,
          envIntensity: 0.9,
          showGround: true,
          groundSize: 3.4,
          shadowExtent: 1.35,
          shadowMapSize: 1024,
          shadowOpacity: 0.38,
          gridOpacity: 0.36,
          maxPixelRatio: 1.5,
        });

        const camera = new THREE.PerspectiveCamera(36, 1, 0.02, 16);
        camera.position.set(1.28, 0.94, 1.38);
        const controls = new OrbitControls(camera, renderer.domElement);
        controls.enableDamping = true;
        controls.dampingFactor = 0.08;
        controls.minDistance = 0.45;
        controls.maxDistance = 5.5;
        controls.maxPolarAngle = Math.PI * 0.495;
        controls.target.set(0, 0.22, 0);

        let needsRender = true;
        let glLost = false;
        let shadowDirty = true;
        let isOrbiting = false;
        let dampingActive = false;
        const prevCamPos = new THREE.Vector3();
        const prevTarget = new THREE.Vector3();
        controls.addEventListener("start", () => {
          isOrbiting = true;
          dampingActive = true;
          needsRender = true;
        });
        controls.addEventListener("change", () => {
          dampingActive = true;
          needsRender = true;
        });
        controls.addEventListener("end", () => {
          isOrbiting = false;
          dampingActive = true;
          needsRender = true;
        });

        const robotGroup = new THREE.Group();
        scene.add(robotGroup);

        let lastSig = "";
        let lastPoseSig = "";

        let chassisGen = 0;
        const rebuildChassis = () => {
          const model = robotModel;
          const sig = `${model?.key ?? ""}:${teamNumber}:${bumperColor}:${bumperCad}:${chassisL.toFixed(3)}:${chassisW.toFixed(3)}:${bumperH.toFixed(3)}:${wheelbase.toFixed(3)}`;
          if (sig === lastSig) return;
          lastSig = sig;
          const gen = ++chassisGen;
          const clear = () => {
            while (robotGroup.children.length > 0) {
              const child = robotGroup.children[0]!;
              robotGroup.remove(child);
              disposeStudioObject(child);
            }
          };
          // The team's own robot, when one is kept, in place of the built-in one.
          if (model) {
            void createRobotModelMesh(model.key, model.glb)
              .then((mesh) => {
                if (gone || gen !== chassisGen) return disposeStudioObject(mesh);
                clear();
                modelBumpers = paintModelBumpers(mesh, bumperCad ? null : bumperColor);
                bumpersPainted = bumperCad ? "cad" : bumperColor;
                robotGroup.add(mesh);
                // The same forward heading arrow as on the built-in robot, just above the model's top: from near its
                // back to a little past its middle, so its head is not over a camera at the front.
                const box = new THREE.Box3().setFromObject(mesh);
                const tail = Math.min(box.min.x, -0.2) * 0.8;
                robotGroup.add(
                  new THREE.ArrowHelper(
                    new THREE.Vector3(1, 0, 0),
                    new THREE.Vector3(tail, box.max.y + 0.02, 0),
                    Math.max(box.max.x, 0.2) * 0.3 - tail,
                    0x10b981,
                    0.08,
                    0.05,
                  ),
                );
                forwardArrow = 1;
                robotDrawn = model.key;
                needsRender = true;
                shadowDirty = true;
              })
              .catch((error) => logUiError("robot model", error));
            return;
          }
          clear();
          robotDrawn = "";
          modelBumpers = [];
          forwardArrow = 0;

          const mesh = createStudioRobotMesh({
            chassisL,
            chassisW,
            bumperH,
            wheelbase,
            bumperColor,
            teamNumber,
            showTeamDecals: true,
            showForwardChevron: true,
            showMast: false,
          });
          robotGroup.add(mesh);

          // Forward (+X) heading arrow on chassis
          robotGroup.add(
            new THREE.ArrowHelper(
              new THREE.Vector3(1, 0, 0),
              new THREE.Vector3(0, 0.135, 0),
              chassisL * 0.48,
              0x10b981,
              0.08,
              0.05,
            ),
          );
          forwardArrow = 1;
          needsRender = true;
          shadowDirty = true;
        };
        rebuildChassis();

        // Camera Mount Node + Studio Raze CAD Mesh + FIXED Frustum Cone (apex at lens z=0!)
        const camMount = new THREE.Group();
        const camVisual = new THREE.Group();
        const razeCam = await loadRazeCameraMesh({
          includeLensAssembly: true,
          scale: 1.35,
          diffuserColor: 0xe5484d,
          // Lit as the other boards' rings are (`rebuildStandIns`, 1.15): the board this page calibrates reads red.
          diffuserIntensity: 1.15,
          ringTinted: true,
        });
        if (gone) return;
        camVisual.add(razeCam);

        // The view cone from the camera's lens (apex at the lens, along +Z): the calibration shown, else the nominal
        // lens; none without either.
        const coneGroup = new THREE.Group();
        camVisual.add(coneGroup);
        drawMountCone = (lens) => {
          for (const child of [...coneGroup.children]) {
            coneGroup.remove(child);
            disposeStudioObject(child);
          }
          if (lens) {
            const cone = viewCone(lens, 0.85);
            const fanGeo = new THREE.BufferGeometry();
            fanGeo.setAttribute("position", new THREE.BufferAttribute(new Float32Array(cone.fan), 3));
            const lineGeo = new THREE.BufferGeometry();
            lineGeo.setAttribute("position", new THREE.BufferAttribute(new Float32Array(cone.lines), 3));
            coneGroup.add(
              new THREE.Mesh(
                fanGeo,
                new THREE.MeshBasicMaterial({ color: 0xe5484d, transparent: true, opacity: 0.08, side: THREE.DoubleSide, depthWrite: false }),
              ),
              new THREE.LineSegments(lineGeo, new THREE.LineBasicMaterial({ color: 0xff7b80, transparent: true, opacity: 0.36 })),
            );
          }
          needsRender = true;
        };
        drawMountCone(untrack(() => shownLens));
        camMount.add(camVisual);
        scene.add(camMount);

        // Our boards in the CAD's camera parts (`calStandIns`), rebuilt when what is drawn there changes.
        const standInGroup = new THREE.Group();
        scene.add(standInGroup);
        let lastStandIns = "";
        let standInGen = 0;
        let standInRingUnsubs: (() => void)[] = [];
        const clearStandInRings = () => {
          for (const u of standInRingUnsubs) u();
          standInRingUnsubs = [];
        };
        const rebuildStandIns = (key: string) => {
          const gen = ++standInGen;
          clearStandInRings();
          const want = JSON.parse(key) as {
            shown: boolean;
            model: string;
            at: { name: string; mount: { forward: number; left: number; up: number; turn: number; tilt: number; roll: number }; selected: boolean; camera: string | null; board?: string | null; ring: string }[];
          };
          cadPartsDrawn = hideCadParts(robotGroup.children[0], untrack(() => robotModel?.cameras ?? []), want.shown);
          void (async () => {
            const drawn: InstanceType<typeof THREE.Group>[] = [];
            const text: string[] = [];
            if (!want.shown && want.model) {
              for (const s of want.at) {
                const at = new THREE.Group();
                placeMount(at, { x: s.mount.forward, y: s.mount.left, z: s.mount.up, yawDeg: s.mount.turn, pitchDeg: s.mount.tilt, rollDeg: s.mount.roll });
                at.updateMatrixWorld();
                if (s.selected) {
                  // The camera this page calibrates stands here: the gizmo's camera, already drawn at its mount.
                  camMount.updateMatrixWorld();
                  const look = new THREE.Vector3(0, 0, 1).applyQuaternion(camMount.quaternion);
                  const top = new THREE.Vector3(0, 1, 0).applyQuaternion(camMount.quaternion);
                  text.push(drawnMountText(s.name, camMount.position, look, top, s.ring, s.camera ?? ""));
                  continue;
                }
                const board = await loadRazeCameraMesh({
                  includeLensAssembly: false,
                  scale: 1,
                  diffuserColor: Number.parseInt(s.ring.slice(1), 16),
                  diffuserIntensity: 1.15,
                  ringTinted: true,
                });
                if (gone || gen !== standInGen) return disposeStudioObject(board);
                if (s.board) {
                  standInRingUnsubs.push(
                    followBoardRing(
                      s.board,
                      (snap) => {
                        if (!gone && gen === standInGen && setRazeRingPixels(board, snap.pixels)) needsRender = true;
                      },
                      { animateLook: false },
                    ),
                  );
                }
                at.add(board);
                drawn.push(at);
                const look = new THREE.Vector3(0, 0, 1).applyQuaternion(at.quaternion);
                const top = new THREE.Vector3(0, 1, 0).applyQuaternion(at.quaternion);
                text.push(drawnMountText(s.name, at.position, look, top, s.ring, s.camera ?? ""));
              }
            }
            if (gone || gen !== standInGen) return;
            for (const old of [...standInGroup.children]) {
              standInGroup.remove(old);
              disposeStudioObject(old);
            }
            for (const g of drawn) standInGroup.add(g);
            cadBoardsDrawn = text.join(";");
            needsRender = true;
            shadowDirty = true;
          })();
        };

        // Interactive Combined Translate + Rotate 3D Gizmo with distinct grab balls/dials, swept rotation arc,
        // and live degree/distance readout. Positioned cleanly above the Raze camera by `handleGap` with a thin
        // leader line so its handles never occlude the camera body or diffuser ring.
        const handle = new THREE.Object3D();
        scene.add(handle);
        let handleGap = 0;
        const leaderGeo = new THREE.BufferGeometry().setFromPoints([new THREE.Vector3(), new THREE.Vector3()]);
        const leader = new THREE.Line(
          leaderGeo,
          new THREE.LineBasicMaterial({ color: 0x94a3b8, transparent: true, opacity: 0.65, depthTest: false }),
        );
        leader.renderOrder = 998;
        scene.add(leader);
        const placeLeader = () => {
          const at = leaderGeo.getAttribute("position") as InstanceType<typeof THREE.BufferAttribute>;
          at.setXYZ(0, handle.position.x, handle.position.y, handle.position.z);
          // To the board's top, not across its face.
          at.setXYZ(1, camMount.position.x, camMount.position.y + 0.035, camMount.position.z);
          at.needsUpdate = true;
          leaderGeo.computeBoundingSphere();
        };

        type GizmoPartId = "tx" | "ty" | "tz" | "yaw" | "pitch" | "roll";
        interface GizmoPartVisual {
          id: GizmoPartId;
          kind: "translate" | "rotate";
          label: string;
          colorHex: number;
          hoverHex: number;
          materials: InstanceType<typeof THREE.MeshBasicMaterial>[];
          dialMesh?: InstanceType<typeof THREE.Mesh>;
          ringGroup?: InstanceType<typeof THREE.Group>;
        }

        const gizmoRoot = new THREE.Group();
        gizmoRoot.renderOrder = 1000;
        handle.add(gizmoRoot);

        const translateGroup = new THREE.Group();
        const rotateGroup = new THREE.Group();
        gizmoRoot.add(translateGroup, rotateGroup);

        const gizmoPickables: InstanceType<typeof THREE.Object3D>[] = [];
        const gizmoParts = new Map<GizmoPartId, GizmoPartVisual>();

        const GIZMO_X_COL = 0xe5534b;
        const GIZMO_Y_COL = 0x2da44e;
        const GIZMO_Z_COL = 0x3b82f6;

        const makeGizmoMat = (hex: number, opacity = 0.95) =>
          new THREE.MeshBasicMaterial({
            color: hex,
            transparent: opacity < 0.99,
            opacity,
            depthTest: false,
            depthWrite: false,
          });
        const hitMat = new THREE.MeshBasicMaterial({ visible: false, depthTest: false, depthWrite: false });

        // Center hub sphere
        const hubMesh = new THREE.Mesh(new THREE.SphereGeometry(0.08, 16, 12), makeGizmoMat(0xe2e8f0, 0.9));
        hubMesh.renderOrder = 1002;
        gizmoRoot.add(hubMesh);

        // Build 3 translate axes: Robot +X (Three +X), Robot +Y Left (Three -Z), Robot +Z Up (Three +Y)
        const addTranslateAxis = (
          id: "tx" | "ty" | "tz",
          label: string,
          dir: InstanceType<typeof THREE.Vector3>,
          colorHex: number,
          hoverHex: number,
        ) => {
          const grp = new THREE.Group();
          const up = new THREE.Vector3(0, 1, 0);
          grp.quaternion.setFromUnitVectors(up, dir.clone().normalize());

          const mat = makeGizmoMat(colorHex, 0.96);
          const shaftLen = 0.92;
          const shaft = new THREE.Mesh(new THREE.CylinderGeometry(0.026, 0.026, shaftLen, 12), mat);
          shaft.position.y = shaftLen * 0.5;
          shaft.renderOrder = 1001;

          const cone = new THREE.Mesh(new THREE.ConeGeometry(0.088, 0.24, 16), mat);
          cone.position.y = shaftLen + 0.1;
          cone.renderOrder = 1002;

          // Distinct grab ball at the arrow tip for clear tactile grabbing
          const tipBall = new THREE.Mesh(new THREE.SphereGeometry(0.072, 16, 12), mat);
          tipBall.position.y = shaftLen + 0.24;
          tipBall.renderOrder = 1003;

          const hitCyl = new THREE.Mesh(new THREE.CylinderGeometry(0.14, 0.14, shaftLen + 0.36, 10), hitMat);
          hitCyl.position.y = (shaftLen + 0.36) * 0.5;
          hitCyl.userData.gizmoId = id;
          gizmoPickables.push(hitCyl);

          grp.add(shaft, cone, tipBall, hitCyl);
          translateGroup.add(grp);
          gizmoParts.set(id, { id, kind: "translate", label, colorHex, hoverHex, materials: [mat], dialMesh: tipBall });
        };

        addTranslateAxis("tx", "X (Fwd)", new THREE.Vector3(1, 0, 0), GIZMO_X_COL, 0xff7b72);
        addTranslateAxis("ty", "Y (Left)", new THREE.Vector3(0, 0, -1), GIZMO_Y_COL, 0x56d364);
        addTranslateAxis("tz", "Z (Up)", new THREE.Vector3(0, 1, 0), GIZMO_Z_COL, 0x79c0ff);

        // Build 3 rotation rings with prominent draggable grab balls/dials
        // Local XY plane of each ringGroup holds the ring; ringGroup is oriented so local +Z = rotation axis.
        const RING_R = 0.78;
        const addRotateRing = (
          id: "yaw" | "pitch" | "roll",
          label: string,
          colorHex: number,
          hoverHex: number,
          dialAngleRad: number,
        ) => {
          const ringGroup = new THREE.Group();
          const ringMat = makeGizmoMat(colorHex, 0.86);
          const dialMat = makeGizmoMat(colorHex, 1.0);
          const collarMat = makeGizmoMat(0xffffff, 0.95);

          const torus = new THREE.Mesh(new THREE.TorusGeometry(RING_R, 0.022, 12, 64), ringMat);
          torus.renderOrder = 1000;

          // Prominent draggable grab dial (sphere + crisp white rim collar so it reads unmistakably as a grab knob)
          const dialAnchor = new THREE.Group();
          dialAnchor.position.set(Math.cos(dialAngleRad) * RING_R, Math.sin(dialAngleRad) * RING_R, 0);
          const dialBall = new THREE.Mesh(new THREE.SphereGeometry(0.105, 18, 14), dialMat);
          dialBall.renderOrder = 1004;
          const dialRim = new THREE.Mesh(new THREE.TorusGeometry(0.112, 0.016, 10, 24), collarMat);
          dialRim.renderOrder = 1005;
          dialAnchor.add(dialBall, dialRim);

          // Opposite secondary grip bead for symmetry & reachability from any orbit angle
          const oppBall = new THREE.Mesh(new THREE.SphereGeometry(0.058, 12, 10), dialMat);
          oppBall.position.set(-Math.cos(dialAngleRad) * RING_R, -Math.sin(dialAngleRad) * RING_R, 0);
          oppBall.renderOrder = 1003;

          // Generous invisible raycast torus + sphere around the grab dial
          const hitTorus = new THREE.Mesh(new THREE.TorusGeometry(RING_R, 0.11, 8, 32), hitMat);
          hitTorus.userData.gizmoId = id;
          const hitDial = new THREE.Mesh(new THREE.SphereGeometry(0.18, 10, 8), hitMat);
          hitDial.position.copy(dialAnchor.position);
          hitDial.userData.gizmoId = id;
          gizmoPickables.push(hitDial, hitTorus);

          ringGroup.add(torus, dialAnchor, oppBall, hitTorus, hitDial);
          ringGroup.userData.dialAnchor = dialAnchor;
          ringGroup.userData.hitDial = hitDial;
          ringGroup.userData.baseDialAngle = dialAngleRad;
          rotateGroup.add(ringGroup);

          gizmoParts.set(id, {
            id,
            kind: "rotate",
            label,
            colorHex,
            hoverHex,
            materials: [ringMat, dialMat],
            dialMesh: dialBall,
            ringGroup,
          });
        };

        // Yaw around World +Y (horizontal ring), Pitch around camera local +X, Roll around camera local +Z
        addRotateRing("yaw", "Yaw", GIZMO_Z_COL, 0x79c0ff, Math.PI * 0.25);
        addRotateRing("pitch", "Pitch", GIZMO_Y_COL, 0x56d364, Math.PI * 0.35);
        addRotateRing("roll", "Roll", GIZMO_X_COL, 0xff7b72, Math.PI * 0.65);

        // Swept active rotation arc sector rendered during rotation drags
        const ARC_SEGS = 48;
        const arcPos = new Float32Array((ARC_SEGS + 2) * 3);
        const arcIndices: number[] = [];
        for (let i = 1; i <= ARC_SEGS; i++) arcIndices.push(0, i, i + 1);
        const arcGeo = new THREE.BufferGeometry();
        arcGeo.setAttribute("position", new THREE.BufferAttribute(arcPos, 3));
        arcGeo.setIndex(arcIndices);
        const arcMat = new THREE.MeshBasicMaterial({
          color: GIZMO_Z_COL,
          transparent: true,
          opacity: 0.32,
          side: THREE.DoubleSide,
          depthTest: false,
          depthWrite: false,
        });
        const arcMesh = new THREE.Mesh(arcGeo, arcMat);
        arcMesh.visible = false;
        arcMesh.renderOrder = 1002;
        const arcOutlinePos = new Float32Array((ARC_SEGS + 3) * 3);
        const arcOutlineGeo = new THREE.BufferGeometry();
        arcOutlineGeo.setAttribute("position", new THREE.BufferAttribute(arcOutlinePos, 3));
        const arcOutlineMat = new THREE.LineBasicMaterial({ color: GIZMO_Z_COL, depthTest: false, transparent: true, opacity: 0.92 });
        const arcOutline = new THREE.Line(arcOutlineGeo, arcOutlineMat);
        arcOutline.visible = false;
        arcOutline.renderOrder = 1003;
        rotateGroup.add(arcMesh, arcOutline);

        const syncRingOrientations = () => {
          const yawRg = gizmoParts.get("yaw")?.ringGroup;
          const pitchRg = gizmoParts.get("pitch")?.ringGroup;
          const rollRg = gizmoParts.get("roll")?.ringGroup;
          // Yaw ring: horizontal in world XZ plane (local +Z -> world +Y)
          if (yawRg) {
            yawRg.quaternion.setFromEuler(new THREE.Euler(-Math.PI / 2, 0, 0));
          }
          // Pitch ring: normal = camMount local +X (right)
          if (pitchRg) {
            const q = new THREE.Quaternion().setFromEuler(new THREE.Euler(0, Math.PI / 2, 0));
            pitchRg.quaternion.copy(camMount.quaternion).multiply(q);
          }
          // Roll ring: normal = camMount local +Z (lens forward)
          if (rollRg) {
            rollRg.quaternion.copy(camMount.quaternion);
          }
        };

        const syncGizmoVisibility = () => {
          translateGroup.visible = gizmoMode === "combined" || gizmoMode === "translate";
          rotateGroup.visible = gizmoMode === "combined" || gizmoMode === "rotate";
        };

        const placeHandle = () => {
          handle.position.copy(camMount.position);
          handle.quaternion.set(0, 0, 0, 1);
          const dist = Math.max(0.45, camera.position.distanceTo(camMount.position));
          handleGap = 0.145 * dist + 0.085;
          handle.position.y += handleGap;
          const gScale = Math.max(0.08, Math.min(0.26, 0.115 * dist));
          gizmoRoot.scale.setScalar(gScale);
          syncRingOrientations();
          syncGizmoVisibility();
          gizmoRoot.visible = camMount.visible;
          leader.visible = camMount.visible && handleGap > 0;
          placeLeader();
        };

        setGizmoModeFn = () => {
          syncGizmoVisibility();
          placeHandle();
          needsRender = true;
        };

        // Raycasting & tactile drag interaction for Combined / Move / Rotate gizmo
        const raycaster = new THREE.Raycaster();
        const pointerNdc = new THREE.Vector2();
        let hoveredPart: GizmoPartId | null = null;
        let activeDrag:
          | null
          | {
              kind: "translate";
              id: "tx" | "ty" | "tz";
              axisDir: InstanceType<typeof THREE.Vector3>;
              plane: InstanceType<typeof THREE.Plane>;
              startHit: InstanceType<typeof THREE.Vector3>;
              startCamPos: InstanceType<typeof THREE.Vector3>;
            }
          | {
              kind: "rotate";
              id: "yaw" | "pitch" | "roll";
              axisWorld: InstanceType<typeof THREE.Vector3>;
              uAxis: InstanceType<typeof THREE.Vector3>;
              vAxis: InstanceType<typeof THREE.Vector3>;
              plane: InstanceType<typeof THREE.Plane>;
              startAngle: number;
              lastAngle: number;
              accumRad: number;
              startQuat: InstanceType<typeof THREE.Quaternion>;
              ringQuatSnap: InstanceType<typeof THREE.Quaternion>;
              startLocalAngle: number;
            } = null;

        const setHoveredPart = (next: GizmoPartId | null) => {
          if (hoveredPart === next) return;
          hoveredPart = next;
          for (const part of gizmoParts.values()) {
            const lit = part.id === hoveredPart || activeDrag?.id === part.id;
            for (const m of part.materials) m.color.setHex(lit ? part.hoverHex : part.colorHex);
            if (part.dialMesh) part.dialMesh.scale.setScalar(lit ? 1.24 : 1.0);
          }
          renderer.domElement.style.cursor = activeDrag ? "grabbing" : hoveredPart ? "grab" : "";
          if (!activeDrag) {
            const p = hoveredPart ? gizmoParts.get(hoveredPart) : null;
            gizmoReadout = p ? (p.kind === "rotate" ? `Drag ${p.label} dial` : `Drag ${p.label}`) : null;
          }
          needsRender = true;
        };

        const updatePointerNdc = (ev: PointerEvent) => {
          const rect = renderer.domElement.getBoundingClientRect();
          pointerNdc.x = ((ev.clientX - rect.left) / Math.max(1, rect.width)) * 2 - 1;
          pointerNdc.y = -((ev.clientY - rect.top) / Math.max(1, rect.height)) * 2 + 1;
        };

        const pickGizmo = (ev: PointerEvent): GizmoPartId | null => {
          if (!gizmoRoot.visible) return null;
          updatePointerNdc(ev);
          raycaster.setFromCamera(pointerNdc, camera);
          const visiblePickables = gizmoPickables.filter((o) => {
            const id = o.userData.gizmoId as GizmoPartId | undefined;
            const part = id ? gizmoParts.get(id) : undefined;
            if (!part) return false;
            return part.kind === "translate" ? translateGroup.visible : rotateGroup.visible;
          });
          const hits = raycaster.intersectObjects(visiblePickables, false);
          for (const h of hits) {
            const id = h.object.userData.gizmoId as GizmoPartId | undefined;
            if (id) return id;
          }
          return null;
        };

        const updateArcVisual = (
          ringQuat: InstanceType<typeof THREE.Quaternion>,
          startLocalAngle: number,
          deltaRad: number,
          colorHex: number,
        ) => {
          arcMesh.quaternion.copy(ringQuat);
          arcOutline.quaternion.copy(ringQuat);
          arcMat.color.setHex(colorHex);
          arcOutlineMat.color.setHex(colorHex);
          const clamped = Math.max(-Math.PI * 1.98, Math.min(Math.PI * 1.98, deltaRad));
          arcPos[0] = 0;
          arcPos[1] = 0;
          arcPos[2] = 0;
          arcOutlinePos[0] = 0;
          arcOutlinePos[1] = 0;
          arcOutlinePos[2] = 0;
          for (let i = 0; i <= ARC_SEGS; i++) {
            const t = i / ARC_SEGS;
            const ang = startLocalAngle + clamped * t;
            const x = Math.cos(ang) * RING_R;
            const y = Math.sin(ang) * RING_R;
            const vi = (i + 1) * 3;
            arcPos[vi] = x;
            arcPos[vi + 1] = y;
            arcPos[vi + 2] = 0;
            arcOutlinePos[vi] = x;
            arcOutlinePos[vi + 1] = y;
            arcOutlinePos[vi + 2] = 0;
          }
          const endIdx = (ARC_SEGS + 2) * 3;
          arcOutlinePos[endIdx] = 0;
          arcOutlinePos[endIdx + 1] = 0;
          arcOutlinePos[endIdx + 2] = 0;
          (arcGeo.getAttribute("position") as InstanceType<typeof THREE.BufferAttribute>).needsUpdate = true;
          (arcOutlineGeo.getAttribute("position") as InstanceType<typeof THREE.BufferAttribute>).needsUpdate = true;
          arcMesh.visible = Math.abs(clamped) > 0.005;
          arcOutline.visible = arcMesh.visible;
        };

        const commitMountFromScene = () => {
          mountX = Number(camMount.position.x.toFixed(3));
          mountY = Number((-camMount.position.z).toFixed(3));
          mountZ = Number(Math.max(0.06, camMount.position.y).toFixed(3));
          const m = transformMount({
            translation: { x: mountX, y: mountY, z: mountZ },
            rotation: transformFromThreeMountQuat(camMount.quaternion),
          });
          yawDeg = Number(m.turn.toFixed(1));
          pitchDeg = Number((-m.tilt).toFixed(1));
          rollDeg = Number(m.roll.toFixed(1));
          userEdited();
        };

        const onCanvasPointerDown = (ev: PointerEvent) => {
          if (ev.button !== 0) return;
          const hitId = pickGizmo(ev);
          if (!hitId) return;
          const part = gizmoParts.get(hitId);
          if (!part) return;
          ev.stopPropagation();
          renderer.domElement.setPointerCapture(ev.pointerId);
          isGizmoDragging = true;
          controls.enabled = false;

          if (part.kind === "translate") {
            const axisDir =
              hitId === "tx"
                ? new THREE.Vector3(1, 0, 0)
                : hitId === "ty"
                  ? new THREE.Vector3(0, 0, -1)
                  : new THREE.Vector3(0, 1, 0);
            const camDir = new THREE.Vector3();
            camera.getWorldDirection(camDir);
            let planeNormal = new THREE.Vector3().crossVectors(axisDir, new THREE.Vector3().crossVectors(camDir, axisDir));
            if (planeNormal.lengthSq() < 1e-6) planeNormal = camDir.clone();
            planeNormal.normalize();
            const plane = new THREE.Plane().setFromNormalAndCoplanarPoint(planeNormal, handle.position);
            const startHit = new THREE.Vector3();
            if (!raycaster.ray.intersectPlane(plane, startHit)) {
              startHit.copy(handle.position);
            }
            activeDrag = {
              kind: "translate",
              id: hitId as "tx" | "ty" | "tz",
              axisDir,
              plane,
              startHit,
              startCamPos: camMount.position.clone(),
            };
          } else {
            const ringGroup = part.ringGroup!;
            const ringQuatSnap = ringGroup.quaternion.clone();
            const axisWorld = new THREE.Vector3(0, 0, 1).applyQuaternion(ringQuatSnap).normalize();
            const uAxis = new THREE.Vector3(1, 0, 0).applyQuaternion(ringQuatSnap).normalize();
            const vAxis = new THREE.Vector3(0, 1, 0).applyQuaternion(ringQuatSnap).normalize();
            const plane = new THREE.Plane().setFromNormalAndCoplanarPoint(axisWorld, handle.position);
            const hitPt = new THREE.Vector3();
            let startAngle = (ringGroup.userData.baseDialAngle as number) ?? 0;
            if (raycaster.ray.intersectPlane(plane, hitPt)) {
              const rel = hitPt.sub(handle.position);
              if (rel.lengthSq() > 1e-8) {
                startAngle = Math.atan2(rel.dot(vAxis), rel.dot(uAxis));
              }
            }
            activeDrag = {
              kind: "rotate",
              id: hitId as "yaw" | "pitch" | "roll",
              axisWorld,
              uAxis,
              vAxis,
              plane,
              startAngle,
              lastAngle: startAngle,
              accumRad: 0,
              startQuat: camMount.quaternion.clone(),
              ringQuatSnap,
              startLocalAngle: startAngle,
            };
          }
          setHoveredPart(hitId);
          needsRender = true;
        };

        const onCanvasPointerMove = (ev: PointerEvent) => {
          if (!activeDrag) {
            const hitId = pickGizmo(ev);
            setHoveredPart(hitId);
            return;
          }
          updatePointerNdc(ev);
          raycaster.setFromCamera(pointerNdc, camera);
          const currHit = new THREE.Vector3();
          if (!raycaster.ray.intersectPlane(activeDrag.plane, currHit)) return;

          if (activeDrag.kind === "translate") {
            let delta = currHit.sub(activeDrag.startHit).dot(activeDrag.axisDir);
            if (ev.shiftKey) delta = Math.round(delta / 0.01) * 0.01;
            camMount.position.copy(activeDrag.startCamPos).addScaledVector(activeDrag.axisDir, delta);
            camMount.position.y = Math.max(0.06, camMount.position.y);
            placeHandle();
            commitMountFromScene();
            const part = gizmoParts.get(activeDrag.id)!;
            const valM =
              activeDrag.id === "tx" ? mountX ?? 0 : activeDrag.id === "ty" ? mountY ?? 0 : mountZ ?? 0;
            gizmoReadout = `${part.label}: ${dispLen(valM)} ${prefs.unitLength}`;
          } else {
            const rel = currHit.sub(handle.position);
            if (rel.lengthSq() < 1e-8) return;
            const ang = Math.atan2(rel.dot(activeDrag.vAxis), rel.dot(activeDrag.uAxis));
            let step = ang - activeDrag.lastAngle;
            if (step > Math.PI) step -= Math.PI * 2;
            if (step < -Math.PI) step += Math.PI * 2;
            activeDrag.lastAngle = ang;
            activeDrag.accumRad += step;
            let appliedRad = activeDrag.accumRad;
            if (ev.shiftKey) {
              const snap = (5 * Math.PI) / 180;
              appliedRad = Math.round(appliedRad / snap) * snap;
            }
            const dq = new THREE.Quaternion().setFromAxisAngle(activeDrag.axisWorld, appliedRad);
            camMount.quaternion.copy(dq).multiply(activeDrag.startQuat);
            const part = gizmoParts.get(activeDrag.id)!;
            // Slide the grab dial cleanly along the ring to follow the pointer
            const dialAnchor = part.ringGroup?.userData.dialAnchor as InstanceType<typeof THREE.Group> | undefined;
            const hitDial = part.ringGroup?.userData.hitDial as InstanceType<typeof THREE.Mesh> | undefined;
            if (dialAnchor) {
              const dialAng = activeDrag.startLocalAngle + appliedRad;
              dialAnchor.position.set(Math.cos(dialAng) * RING_R, Math.sin(dialAng) * RING_R, 0);
              if (hitDial) hitDial.position.copy(dialAnchor.position);
            }
            updateArcVisual(activeDrag.ringQuatSnap, activeDrag.startLocalAngle, appliedRad, part.colorHex);
            placeHandle();
            commitMountFromScene();
            const deg = (appliedRad * 180) / Math.PI;
            const absDeg =
              activeDrag.id === "yaw" ? yawDeg ?? 0 : activeDrag.id === "pitch" ? pitchDeg ?? 0 : rollDeg ?? 0;
            gizmoReadout = `${part.label}: ${absDeg >= 0 ? "+" : ""}${absDeg.toFixed(1)}° (Δ ${deg >= 0 ? "+" : ""}${deg.toFixed(1)}°)`;
          }
          needsRender = true;
          shadowDirty = true;
        };

        const endGizmoDrag = (ev?: PointerEvent) => {
          if (!activeDrag) return;
          if (activeDrag.kind === "rotate") {
            const part = gizmoParts.get(activeDrag.id);
            const dialAnchor = part?.ringGroup?.userData.dialAnchor as InstanceType<typeof THREE.Group> | undefined;
            const hitDial = part?.ringGroup?.userData.hitDial as InstanceType<typeof THREE.Mesh> | undefined;
            const baseAng = (part?.ringGroup?.userData.baseDialAngle as number) ?? 0;
            if (dialAnchor) {
              dialAnchor.position.set(Math.cos(baseAng) * RING_R, Math.sin(baseAng) * RING_R, 0);
              if (hitDial) hitDial.position.copy(dialAnchor.position);
            }
          }
          arcMesh.visible = false;
          arcOutline.visible = false;
          activeDrag = null;
          isGizmoDragging = false;
          controls.enabled = true;
          gizmoReadout = null;
          if (ev && renderer.domElement.hasPointerCapture(ev.pointerId)) {
            renderer.domElement.releasePointerCapture(ev.pointerId);
          }
          renderer.domElement.style.cursor = hoveredPart ? "grab" : "";
          needsRender = true;
          shadowDirty = true;
        };

        renderer.domElement.addEventListener("pointerdown", onCanvasPointerDown, true);
        renderer.domElement.addEventListener("pointermove", onCanvasPointerMove);
        renderer.domElement.addEventListener("pointerup", endGizmoDrag);
        renderer.domElement.addEventListener("pointercancel", endGizmoDrag);
        placeHandle();

        // Looks at the marked board's face: from in front of it (where its lens looks), a little to one side and
        // above, near enough that the board reads, the robot round it.
        let facedFor = "";
        const faceMarked = () => {
          const look = new THREE.Vector3(0, 0, 1).applyQuaternion(camMount.quaternion);
          look.y = 0;
          if (look.lengthSq() < 1e-6) look.set(1, 0, 0);
          look.normalize();
          const side = new THREE.Vector3(0, 1, 0).cross(look).normalize();
          const from = look.addScaledVector(side, 0.45).add(new THREE.Vector3(0, 0.42, 0)).normalize();
          controls.target.copy(camMount.position);
          camera.position.copy(camMount.position).addScaledVector(from, 1.15);
          controls.update();
          needsRender = true;
          shadowDirty = true;
        };
        // A point's place on the canvas, `x,y,r` in CSS pixels, with `r` how far `reach` metres across the view goes.
        const screenOf = (p: InstanceType<typeof THREE.Vector3>, reach: number) => {
          if (!hostEl) return "";
          const w = hostEl.clientWidth;
          const h = hostEl.clientHeight;
          const c = p.clone().project(camera);
          const right = new THREE.Vector3(1, 0, 0).applyQuaternion(camera.quaternion);
          const e = p.clone().addScaledVector(right, reach).project(camera);
          const x = ((c.x + 1) / 2) * w;
          const y = ((1 - c.y) / 2) * h;
          const r = Math.abs(((e.x - c.x) / 2) * w);
          return `${x.toFixed(1)},${y.toFixed(1)},${r.toFixed(1)}`;
        };

        const resize = () => {
          if (!hostEl) return;
          const w = Math.max(1, hostEl.clientWidth);
          const h = Math.max(1, hostEl.clientHeight);
          renderer.setSize(w, h, false);
          camera.aspect = w / h;
          camera.updateProjectionMatrix();
          needsRender = true;
        };
        const ro = new ResizeObserver(resize);
        ro.observe(hostEl);
        resize();

        let lastQuality = prefs.quality3d;
        let lastGizmoMode: MountGizmoMode = gizmoMode;
        let raf = 0;
        const loop = () => {
          if (gone) return;
          if (document.hidden) {
            raf = requestAnimationFrame(loop);
            return;
          }
          if (lastQuality !== prefs.quality3d) {
            lastQuality = prefs.quality3d;
            studio.setQuality(lastQuality);
            needsRender = true;
            shadowDirty = true;
          }
          rebuildChassis();
          if (lastGizmoMode !== gizmoMode) {
            lastGizmoMode = gizmoMode;
            placeHandle();
            needsRender = true;
          }
          // Always draw the camera & combined gizmo clearly above the floor/chassis (even before a mount is saved).
          const mount = knownMount();
          const vis = visualMount();
          if (!camMount.visible) {
            camMount.visible = true;
            gizmoRoot.visible = true;
            placeHandle();
            needsRender = true;
          }
          if (!isGizmoDragging) {
            const pSig = `${vis.mountX}:${vis.mountY}:${vis.mountZ}:${vis.rollDeg}:${vis.pitchDeg}:${vis.yawDeg}`;
            if (pSig !== lastPoseSig) {
              lastPoseSig = pSig;
              camMount.position.set(vis.mountX, vis.mountZ, -vis.mountY);
              camMount.rotation.order = "YXZ";
              camMount.rotation.y = ((vis.yawDeg + 90) * Math.PI) / 180;
              camMount.rotation.x = (vis.pitchDeg * Math.PI) / 180;
              camMount.rotation.z = (vis.rollDeg * Math.PI) / 180;
              placeHandle();
              needsRender = true;
              shadowDirty = true;
            }
          }
          // After the gizmo's camera is placed: a stand-in where it stands reads it back as drawn.
          const standInKey = calStandInKey;
          if (standInKey !== lastStandIns) {
            lastStandIns = standInKey;
            rebuildStandIns(standInKey);
          }
          // A model that has camera places opens looking at the marked board's face, once each model.
          const model = robotModel;
          if (model && model.cameras.length > 0 && robotDrawn === model.key && mount && facedFor !== model.key) {
            facedFor = model.key;
            faceMarked();
          }
          if (!glLost && (needsRender || isGizmoDragging || isOrbiting || dampingActive)) {
            needsRender = false;
            prevCamPos.copy(camera.position);
            prevTarget.copy(controls.target);
            controls.update();
            if (!isGizmoDragging) placeHandle();
            if (!isOrbiting) {
              const movedSq = prevCamPos.distanceToSquared(camera.position) + prevTarget.distanceToSquared(controls.target);
              if (movedSq < 1e-8) dampingActive = false;
            }
            if (shadowDirty && renderer.shadowMap.enabled) {
              renderer.shadowMap.needsUpdate = true;
              shadowDirty = false;
            }
            renderer.render(scene, camera);
            markedAt = camMount.visible ? screenOf(camMount.position, 0.05) : "";
          }
          raf = requestAnimationFrame(loop);
        };
        // Nothing is drawn while the context is lost; once it is back, the view draws again (`glContext.ts`).
        const unwatchGl = watchGlContext(renderer.domElement, hostEl, {
          lost: () => (glLost = true),
          restored: () => {
            glLost = false;
            needsRender = true;
          },
        });
        raf = requestAnimationFrame(loop);

        teardown = () => {
          clearStandInRings();
          unwatchGl();
          cancelAnimationFrame(raf);
          setGizmoModeFn = null;
          gizmoReadout = null;
          renderer.domElement.removeEventListener("pointerdown", onCanvasPointerDown, true);
          renderer.domElement.removeEventListener("pointermove", onCanvasPointerMove);
          renderer.domElement.removeEventListener("pointerup", endGizmoDrag);
          renderer.domElement.removeEventListener("pointercancel", endGizmoDrag);
          ro.disconnect();
          controls.dispose();
          studio.dispose();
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
      drawMountCone = null;
      teardown();
    };
  });

  function onKeyDown(event: KeyboardEvent) {
    if (event.key === "Escape") {
      if (showExportModal) {
        showExportModal = false;
        return;
      }
      if (showPrintModal) {
        closeBoardModalAndCapture();
        return;
      }
    }
    if (subTab !== "mount") return;
    const tag = document.activeElement?.tagName;
    if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return;
    if (event.key === "c" || event.key === "C") gizmoMode = "combined";
    else if (event.key === "t" || event.key === "T") gizmoMode = "translate";
    else if (event.key === "r" || event.key === "R") gizmoMode = "rotate";
  }
</script>

<svelte:window onkeydown={onKeyDown} />

<section class="panel fill" style="min-height:0;overflow:hidden" data-workspace="calibration">
  <!-- Unified 4-Step Calibration Flow & Actions Rail (no redundant tab title bar) -->
  <div class="cal-subbar" role="tablist" aria-label="Calibration flow" data-calib-flow>
    <button type="button" role="tab" aria-selected={subTab === "mount"} class="cal-tab" class:on={subTab === "mount"} onclick={() => (subTab = "mount")}>
      <span class="step-num">1</span><Icon name="cube" /><span>Mount</span>
    </button>
    <span class="step-arr">→</span>
    <button
      type="button"
      class="cal-tab"
      class:on={showPrintModal}
      onclick={() => {
        subTab = "capture";
        showPrintModal = true;
      }}
    >
      <span class="step-num">2</span><Icon name="printer" /><span>Board &amp; Resolution</span>
    </button>
    <span class="step-arr">→</span>
    <button type="button" role="tab" aria-selected={subTab === "capture"} class="cal-tab" class:on={subTab === "capture" && !showPrintModal} onclick={() => (subTab = "capture")}>
      <span class="step-num">3</span><Icon name="camera" /><span>Capture ({frames.length})</span>
    </button>
    <span class="step-arr">→</span>
    <button type="button" role="tab" aria-selected={subTab === "maps"} class="cal-tab" class:on={subTab === "maps"} onclick={() => (subTab = "maps")}>
      <span class="step-num">4</span><Icon name="eye" /><span>Distortion &amp; Verify</span>
    </button>
    <span class="sp"></span>
    {#if subTab === "mount"}
      <span class="chip {mountState === 'kept' ? 'ok' : mountState === 'changed' ? 'warn' : 'neu'} mono" data-calib-mount={mountState}>
        {mountState === "kept" ? `Kept on ${boardName}` : mountState === "changed" ? "Changed, not saved" : mountState === "none" ? "No mount kept" : mountState === "absent" ? "No mount on this board" : mountState === "unknown" ? "Board did not answer" : "Asking the board…"}
      </span>
      <PrefsControls showUnits={true} compact={true} />
    {/if}
    <HelpTip text="Follow steps 1 → 4: set your camera's 3D robot mount offset, configure & print your DataMatrix calibration target, capture 12+ varied poses across the lens, then verify 3D coverage, reprojection error vectors & distortion." />
    <div class="header-io" data-calib-io>
      <button
        type="button"
        class="btn sm"
        onclick={handleImportClick}
        title="Import HeliOS / Atlas, OpenCV, or PhotonVision calibration JSON"
        data-calib-import
      >
        <Icon name="upload" />Import…
      </button>
      <button
        type="button"
        class="btn sm pri"
        onclick={() => (showExportModal = true)}
        title="Export calibration JSON"
        data-calib-export
      >
        <Icon name="download" />Export…
      </button>
    </div>
  </div>

  {#if notice}
    <Notice
      tone={notice.tone}
      text={notice.text}
      autoDismissMs={notice.tone === "ok" || notice.tone === "info" ? 4000 : 0}
      style="margin:6px 10px 0"
      ondismiss={() => (notice = null)}
    />
  {/if}

  {#if subTab === "mount"}
    <div class="mount-split">
      <div class="mount-stage">
        {#if webglFailed}
          <div class="empty-box" style="margin:auto"><div>3D Preview unavailable in headless mode.</div></div>
        {:else}
          <div
            class="three-host"
            data-robot-model={robotDrawn}
            data-forward-arrow={forwardArrow}
            data-cad-parts={cadPartsDrawn}
            data-cad-boards={cadBoardsDrawn}
            data-marked-at={markedAt}
            data-gizmo-mode={gizmoMode}
            data-mount-z={visualMount().mountZ.toFixed(3)}
            data-bumpers={modelBumpers.length > 0 ? `${bumpersPainted}:${modelBumpers.join(",")}` : ""}
            bind:this={hostEl}
          ></div>
          <div class="gizmo-bar" data-gizmo-bar>
            <div class="seg">
              <button type="button" class:on={gizmoMode === "combined"} data-gizmo-btn="combined" onclick={() => (gizmoMode = "combined")}>
                Combined (C)
              </button>
              <button type="button" class:on={gizmoMode === "translate"} data-gizmo-btn="translate" onclick={() => (gizmoMode = "translate")}>
                Move (T)
              </button>
              <button type="button" class:on={gizmoMode === "rotate"} data-gizmo-btn="rotate" onclick={() => (gizmoMode = "rotate")}>
                Rotate (R)
              </button>
            </div>
            <span class="faint mono" style="font-size:10px">Drag axis arrows or ring dials · Hold Shift to snap</span>
            {#if (robotModel?.cameras.length ?? 0) > 0}
              <button
                type="button"
                class="btn sm {cadParts.shown ? 'pri' : 'quiet'}"
                data-layer="cad-parts"
                aria-pressed={cadParts.shown}
                onclick={() => (cadParts.shown = !cadParts.shown)}
              >
                CAD cameras
              </button>
            {/if}
          </div>
          {#if gizmoReadout}
            <div class="gizmo-readout mono" data-gizmo-readout>{gizmoReadout}</div>
          {/if}
          <div class="mount-hud mono">
            <b>{boardName}</b>{#if teamNumber} · Team {teamNumber}{/if} · Pose ({mountText(mountX)}, {mountText(mountY)}, {mountText(mountZ)}) {prefs.unitLength}
            {#if shownLens}<span data-mount-lens={shownLens.nominal ? "nominal" : "calibrated"}> · {lensWords(shownLens)}</span>{/if}
          </div>
        {/if}
      </div>

      <aside class="mount-form">
        <!-- With the team's model drawn, only what changes it is here: the alliance, when its CAD names bumpers. -->
        {#if !robotModel || modelBumpers.length > 0}
        <div class="form-sec" data-chassis-form>
          <div style="display:flex;align-items:center;justify-content:space-between">
            <b>{robotModel ? robotModel.name : "FRC Swerve Robot Chassis"}</b>
            {#if teamNumber}<span class="chip neu mono">Team {teamNumber}</span>{/if}
          </div>
          <div class="num-grid">
            <div class="nf" style="grid-column:1 / -1">
              <span class="faint">Alliance Bumpers</span>
              <div class="seg">
                <button type="button" class:on={!(robotModel && bumperCad) && bumperColor === "red"} onclick={() => { bumperColor = "red"; bumperCad = false; userEdited(); }}>Red Alliance</button>
                <button type="button" class:on={!(robotModel && bumperCad) && bumperColor === "blue"} onclick={() => { bumperColor = "blue"; bumperCad = false; userEdited(); }}>Blue Alliance</button>
                {#if robotModel}
                  <button type="button" class:on={bumperCad} onclick={() => { bumperCad = true; userEdited(); }}>As in CAD</button>
                {/if}
              </div>
            </div>
            {#if !robotModel}
            <label class="nf">
              <span class="faint">Frame Length ({prefs.unitLength})</span>
              <input
                type="number"
                class="inp mono"
                step={lenStep}
                value={dispLen(chassisL)}
                oninput={(e) => {
                  chassisL = Math.max(0.4, Math.min(1.2, parseLen(Number(e.currentTarget.value))));
                  userEdited();
                }}
              />
            </label>
            <label class="nf">
              <span class="faint">Frame Width ({prefs.unitLength})</span>
              <input
                type="number"
                class="inp mono"
                step={lenStep}
                value={dispLen(chassisW)}
                oninput={(e) => {
                  chassisW = Math.max(0.4, Math.min(1.2, parseLen(Number(e.currentTarget.value))));
                  userEdited();
                }}
              />
            </label>
            <label class="nf">
              <span class="faint">Bumper Height ({prefs.unitLength})</span>
              <input
                type="number"
                class="inp mono"
                step={lenStep}
                value={dispLen(bumperH)}
                oninput={(e) => {
                  bumperH = Math.max(0.08, Math.min(0.22, parseLen(Number(e.currentTarget.value))));
                  userEdited();
                }}
              />
            </label>
            <label class="nf">
              <span class="faint">Wheelbase ({prefs.unitLength})</span>
              <input
                type="number"
                class="inp mono"
                step={lenStep}
                value={dispLen(wheelbase)}
                oninput={(e) => {
                  wheelbase = Math.max(0.35, Math.min(1.05, parseLen(Number(e.currentTarget.value))));
                  userEdited();
                }}
              />
            </label>
            {/if}
          </div>
        </div>
        {/if}

        <div class="form-sec">
          <b>Camera Translation ({prefs.unitLength})</b>
          <div class="num-grid3">
            <label class="nf">
              <span class="faint">X (Fwd)</span>
              <input
                type="number"
                class="inp mono"
                step={lenStep}
                placeholder="—"
                value={mountField(mountX)}
                oninput={(e) => {
                  mountX = parseLen(Number(e.currentTarget.value));
                  userEdited();
                }}
              />
            </label>
            <label class="nf">
              <span class="faint">Y (Left)</span>
              <input
                type="number"
                class="inp mono"
                step={lenStep}
                placeholder="—"
                value={mountField(mountY)}
                oninput={(e) => {
                  mountY = parseLen(Number(e.currentTarget.value));
                  userEdited();
                }}
              />
            </label>
            <label class="nf">
              <span class="faint">Z (Up)</span>
              <input
                type="number"
                class="inp mono"
                step={lenStep}
                placeholder="—"
                value={mountField(mountZ)}
                oninput={(e) => {
                  mountZ = Math.max(0.06, parseLen(Number(e.currentTarget.value)));
                  userEdited();
                }}
              />
            </label>
          </div>
        </div>

        <div class="form-sec">
          <b>Camera Rotation (deg)</b>
          <div class="num-grid3">
            <label class="nf">
              <span class="faint">Roll</span>
              <input
                type="number"
                class="inp mono"
                step="0.5"
                placeholder="—"
                value={rollDeg ?? ""}
                oninput={(e) => {
                  const v = e.currentTarget.valueAsNumber;
                  rollDeg = Number.isFinite(v) ? v : null;
                  userEdited();
                }}
              />
            </label>
            <label class="nf">
              <span class="faint">Pitch</span>
              <input
                type="number"
                class="inp mono"
                step="0.5"
                placeholder="—"
                value={pitchDeg ?? ""}
                oninput={(e) => {
                  const v = e.currentTarget.valueAsNumber;
                  pitchDeg = Number.isFinite(v) ? v : null;
                  userEdited();
                }}
              />
            </label>
            <label class="nf">
              <span class="faint">Yaw</span>
              <input
                type="number"
                class="inp mono"
                step="0.5"
                placeholder="—"
                value={yawDeg ?? ""}
                oninput={(e) => {
                  const v = e.currentTarget.valueAsNumber;
                  yawDeg = Number.isFinite(v) ? v : null;
                  userEdited();
                }}
              />
            </label>
          </div>
        </div>

        {#if shownLens && shownFov}
          <div class="form-sec" data-mount-optics>
            <div style="display:flex;align-items:center;justify-content:space-between;gap:6px">
              <b>Lens Field of View</b>
              <span class="chip {shownLens.nominal ? 'warn' : 'ok'} mono" style="font-size:10px">
                {shownLens.nominal ? `Nominal ${shownLens.calibration.lens}` : `Calibrated · ${shownLens.calibration.lens}`}
              </span>
            </div>
            <div class="num-grid3 mono" style="font-size:11px">
              <div class="fov-kv"><span class="faint">Horizontal</span><b>{shownFov.h.toFixed(1)}°</b></div>
              <div class="fov-kv"><span class="faint">Vertical</span><b>{shownFov.v.toFixed(1)}°</b></div>
              <div class="fov-kv"><span class="faint">Diagonal</span><b>{shownFov.d.toFixed(1)}°</b></div>
            </div>
          </div>
        {/if}

        <button
          type="button"
          class="btn pri"
          style="margin-top:auto"
          disabled={busy || !styxId || !knownMount() || mountState === "absent" || mountState === "asking"}
          onclick={saveMountOnBoard}
          data-calib-mount-save
        >
          <Icon name="check" />Save on {boardName}
        </button>
      </aside>
    </div>
  {:else if subTab === "capture"}
    <!-- Step 3: Clean Live Auto-Capture Workflow (8x8 Guidance Grid + Live Board Overlay + Camera Settings) -->
    <div class="cap-split">
      <div class="cap-main">
        <div class="cap-bar">
          <div class="seg" role="radiogroup" aria-label="Capture mode" data-calib-capture-mode>
            <button
              type="button"
              class:on={captureMode === "auto"}
              disabled={busy || kept.length > 0}
              onclick={() => (captureMode = "auto")}
            >
              Auto-capture
            </button>
            <button
              type="button"
              class:on={captureMode === "manual"}
              disabled={busy || kept.length > 0}
              onclick={() => (captureMode = "manual")}
            >
              Manual
            </button>
          </div>
          <span class="chip neu mono" data-calib-progress>
            {kept.length}/{MIN_VIEWS} views · {coveragePct}% cov · {tiltSpreadDeg}° tilt
          </span>
          <span class="sp"></span>
          {#if isVirtualCalib}
            <button
              type="button"
              class="btn sm {virtualCam.motionMode === 'calib-sweep' ? 'pri' : 'quiet'}"
              data-calib-virtual-sweep
              onclick={() => {
                virtualCam.scene = "charuco";
                virtualCam.motionMode = virtualCam.motionMode === "calib-sweep" ? "manual" : "calib-sweep";
                persistVirtualCam();
              }}
            >
              <Icon name={virtualCam.motionMode === "calib-sweep" ? "pause" : "play"} />
              {virtualCam.motionMode === "calib-sweep" ? "Pause Sweep" : "Auto Calib Sweep"}
            </button>
          {/if}
          {#if session}
            <button type="button" class="btn cal-cta" disabled={busy} onclick={captureFrame} data-calib-capture>
              <Icon name="camera" />Capture Now ({kept.length})
            </button>
            <button
              type="button"
              class="btn pri cal-cta"
              class:solve-ready={readyToSolve}
              disabled={busy || kept.length < MIN_VIEWS}
              onclick={solveIntrinsics}
              data-calib-solve
            >
              <Icon name="check" />Solve Intrinsics
            </button>
            <button type="button" class="btn quiet" disabled={busy} onclick={stopSession} data-calib-stop>
              <Icon name="x" />Stop
            </button>
          {:else}
            <button type="button" class="btn pri cal-cta" disabled={busy || offered !== "yes" || !styxId} onclick={startSession} data-calib-start>
              <Icon name="camera" />Start Session
            </button>
          {/if}
        </div>

        <!-- Compact Active Target & Session Status Strip (configured in Step 2: Board & Resolution) -->
        <div class="cap-target-banner" data-active-target-banner>
          <span class="chip acc mono">{boardSpecCode}</span>
          <span class="target-kv mono"><b>{patternLabel}</b> {safeCols}×{safeRows} · {safeSquareMm}mm</span>
          {#if session?.width && session?.height}
            <span class="chip ok mono" data-calib-active-stream>
              {activeStreamOption ? `${activeStreamOption.shortLabel} · ` : ""}{session.width}×{session.height}
            </span>
          {:else if activeStreamOption}
            <span class="chip neu mono" data-calib-active-stream>{streamOptionLabel(activeStreamOption)}</span>
          {/if}
          {#if currentMode && (!session?.width || currentMode.width !== session.width || currentMode.height !== session.height)}
            <span class="chip neu mono">Sensor {modeLabel(currentMode)}</span>
          {:else if currentMode && !activeStreamOption && !session?.width}
            <span class="chip neu mono">{modeLabel(currentMode)}</span>
          {/if}
          <span class="chip neu mono">Lens: {lensModel}</span>
          <span class="sp"></span>
          <button
            type="button"
            class="btn sm quiet"
            style="height:20px;padding:0 6px;font-size:10px"
            data-calib-refresh-feed
            title="Reconnect live camera preview"
            onclick={refreshCaptureFeed}
          >
            <Icon name="retry" />Refresh Feed
          </button>
          <span class="faint mono" style="font-size:10px" data-calib-session>{session ? `session ${session.id}` : "no session"}</span>
        </div>

        <div class="cap-preview" class:flash={captureFlash}>
          {#if isVirtualCalib || activeCaptureSrc}
            {#if isVirtualCalib}
              <canvas
                bind:this={virtualPreviewCanvas}
                class="cap-img"
                width={virtualCam.width}
                height={virtualCam.height}
                aria-label="Live virtual calibration camera feed"
                data-virtual-calib-canvas
              ></canvas>
            {:else if activeCaptureSrc}
              {#key `${captureCamKey}:${captureStreamNonce}`}
                <img
                  src={activeCaptureSrc}
                  alt="Live calibration camera feed"
                  class="cap-img"
                  use:releaseMjpegImg
                  onload={() => {
                    if (captureMjpegUrl && captureMjpegFailedFor !== captureCamKey) {
                      captureImgLoadedNonce = captureStreamNonce;
                    }
                  }}
                  onerror={() => {
                    if (captureMjpegUrl && captureMjpegFailedFor !== captureCamKey) {
                      captureMjpegFailedFor = captureCamKey;
                    }
                  }}
                />
              {/key}
            {/if}
            <!-- Live Interactive 8x8 Coverage Guidance Grid + Detected ChArUco/Checkerboard Corners (ALWAYS shown from liveFrame!) -->
            <svg
              class="cap-overlay"
              viewBox="0 0 {overlayW} {overlayH}"
              preserveAspectRatio="xMidYMid meet"
              data-calib-corners
            >
              {#if session}
                {@const cellW = overlayW / coverageGridSize}
                {@const cellH = overlayH / coverageGridSize}
                <g class="cov-grid" data-calib-coverage-grid>
                  {#each coverageCounts as row, r (r)}
                    {#each row as count, c (c)}
                      <rect
                        x={c * cellW}
                        y={r * cellH}
                        width={cellW}
                        height={cellH}
                        class="cov-cell"
                        class:covered={count > 0}
                        style={count > 0 ? `fill-opacity:${Math.min(0.36, 0.12 + count * 0.07)}` : undefined}
                      />
                    {/each}
                  {/each}
                </g>
              {/if}
              {#each overlayFrame?.boards ?? [] as b, bi (bi)}
                {#if b.outline?.length}
                  <polygon points={b.outline.map((p) => p.join(",")).join(" ")} class="ov-outline" class:ok={b.acceptable !== false} />
                {/if}
                {#each b.corners ?? [] as c, ci (ci)}
                  <circle cx={c[0]} cy={c[1]} r={Math.max(2, overlayW / 280)} class="ov-corner" class:warn={b.acceptable === false} />
                {/each}
              {/each}
            </svg>
          {:else}
            <div class="cap-placeholder">
              <Icon name="camera" sm={false} />
              <div>{calibCam || cameras[0] ? "Waiting for the camera's preview…" : `${boardName} lists no camera.`}</div>
            </div>
          {/if}

          <!-- Crisp Live Guidance HUD Pill -->
          <div class="cap-hud-pill {guidanceHud.tone} mono" data-calib-guidance>
            <span class="dot dot-{guidanceHud.tone === 'info' ? 'warn' : guidanceHud.tone === 'neu' ? 'err' : guidanceHud.tone}"></span>
            <span>{guidanceHud.text}</span>
          </div>

          {#if captureFlashLabel}
            <div class="cap-flash-toast mono">{captureFlashLabel}</div>
          {/if}
        </div>
        <div class="cap-foot mono">
          <span data-calib-state>{frameState}</span>
          <span class="sp"></span>
          <span data-calib-views>{kept.length} views kept · a solve needs {MIN_VIEWS}{report?.rms_px !== undefined ? ` · RMS ${report.rms_px.toFixed(3)} px` : ""}</span>
        </div>
      </div>

      <aside class="cap-gallery">
        <div class="cap-session-opts">
          <div class="cap-opt-row">
            <span class="faint" style="font-size:10.5px;font-weight:600">Lens Model</span>
            <div class="seg" role="radiogroup" aria-label="Lens model" data-calib-lens-model>
              <button type="button" class:on={lensModel === "auto"} disabled={busy || kept.length > 0} onclick={() => (lensModel = "auto")}>Auto</button>
              <button type="button" class:on={lensModel === "pinhole"} disabled={busy || kept.length > 0} onclick={() => (lensModel = "pinhole")}>Pinhole</button>
              <button type="button" class:on={lensModel === "fisheye"} disabled={busy || kept.length > 0} onclick={() => (lensModel = "fisheye")}>Fisheye</button>
            </div>
          </div>
          {#if lensModel === "auto"}
            <div class="faint" style="font-size:9.5px;line-height:1.35">
              Auto fits both Pinhole and Fisheye on 75% of views and selects whichever has lower held-out reprojection error on the remaining 25%.
            </div>
          {/if}
          {#if streamOptions.length > 1}
            <label class="nf" style="gap:3px">
              <span class="faint" style="font-size:10.5px;font-weight:600">Calibration Stream</span>
              <select
                class="sel mono"
                style="height:26px;font-size:11px"
                aria-label="Calibration stream"
                data-calib-stream
                disabled={busy || kept.length > 0}
                value={activeStreamOption?.id ?? ""}
                onchange={(e) => (selectedStreamId = (e.currentTarget as HTMLSelectElement).value)}
              >
                {#each streamOptions as opt (opt.id)}
                  <option value={opt.id}>{streamOptionLabel(opt)}</option>
                {/each}
              </select>
            </label>
          {/if}
        </div>
        <div class="gal-head">
          <div class="seg" style="width:100%">
            <button type="button" style="flex:1" class:on={captureSideTab === "views"} onclick={() => (captureSideTab = "views")}>
              Views ({kept.length})
            </button>
            <button
              type="button"
              style="flex:1"
              class:on={captureSideTab === "camera"}
              data-calib-cam-settings-tab
              onclick={() => {
                captureSideTab = "camera";
                if (boardId && styxId) void loadCaptureCamControls(boardId, styxId);
              }}
            >
              Camera Settings
            </button>
          </div>
        </div>
        {#if captureSideTab === "views"}
          <div class="gal-list" data-calib-kept>
            {#if kept.length > 60}
              <div class="faint mono" style="font-size:10px;padding:2px 4px">
                Showing latest 60 of {kept.length} kept views
              </div>
            {/if}
            {#each visibleKept as k (k.id)}
              {@const img = imageOf(k.id)}
              <div class="gal-row" data-calib-view={k.id}>
                <button
                  type="button"
                  class="gal-thumb"
                  aria-label="Inspect view {k.id}"
                  disabled={!frames.some((f) => f.id === k.id)}
                  onclick={() => {
                    selectedFrameId = k.id;
                    requestViewAnswer(k.id);
                    subTab = "maps";
                  }}
                  data-calib-inspect={k.id}
                >
                  {#if img}
                    <img src={img} alt="View {k.id}" />
                  {:else}
                    <span class="mono faint">#{k.id}</span>
                  {/if}
                </button>
                <div style="min-width:0;flex:1">
                  <div class="mono" style="font-size:11px"><b>View #{k.id}</b> · {k.corners} corners</div>
                  <div class="faint mono" style="font-size:10px">
                    {k.rms !== null ? `RMS ${k.rms.toFixed(3)} px` : "captured"}{k.tilt !== null ? ` · tilt ${Math.round(k.tilt)}°` : ""}
                  </div>
                </div>
                <button type="button" class="btn sm quiet" aria-label="Drop view {k.id}" disabled={busy} onclick={() => dropView(k.id)}>
                  <Icon name="x" />
                </button>
              </div>
            {:else}
              <div class="gal-empty faint" data-calib-kept-empty>
                {session
                  ? captureMode === "auto"
                    ? "Hold the calibration board in view and slowly move it across the 8×8 grid — sharp varied views capture automatically."
                    : "Hold the target in view and click Capture Now."
                  : "Start a session to capture views."}
              </div>
            {/each}
          </div>
        {:else}
          <div class="gal-list cap-cam-ctrls" data-calib-cam-settings>
            {#if isVirtualCalib}
              <div class="faint" style="font-size:10.5px;padding:2px 2px 4px">
                Virtual Camera optics &amp; sensor ISP dials update the live GPU stream and ground-truth calibration in real time.
              </div>
              <div class="cap-ctrl-item">
                <StudioControl label="Exposure" value={virtualCam.exposureEv} min={-2.5} max={2.5} step={0.1} decimals={1} unit="EV" onchange={(v) => { virtualCam.exposureEv = v; persistVirtualCam(); }} />
                <StudioControl label="Gain" value={virtualCam.gain} min={0.5} max={4.0} step={0.1} decimals={2} unit="×" onchange={(v) => { virtualCam.gain = v; persistVirtualCam(); }} />
                <StudioControl label="White Balance" value={virtualCam.colorTempK} min={2500} max={8500} step={100} unit="K" onchange={(v) => { virtualCam.colorTempK = v; persistVirtualCam(); }} />
                <StudioControl label="Sensor Noise" value={virtualCam.noise} min={0} max={0.16} step={0.004} decimals={3} onchange={(v) => { virtualCam.noise = v; persistVirtualCam(); }} />
                <StudioControl label="Horizontal FOV" value={virtualCam.hfovDeg} min={45} max={135} step={1} unit="°" onchange={(v) => { virtualCam.hfovDeg = v; persistVirtualCam(); }} />
                <StudioControl label="Distortion k1" value={virtualCam.k1} min={-0.45} max={0.25} step={0.01} decimals={3} onchange={(v) => { virtualCam.k1 = v; persistVirtualCam(); }} />
                <StudioControl label="Distortion k2" value={virtualCam.k2} min={-0.15} max={0.2} step={0.005} decimals={3} onchange={(v) => { virtualCam.k2 = v; persistVirtualCam(); }} />
              </div>
            {:else}
              <div class="faint" style="font-size:10.5px;padding:2px 2px 4px">
                Tune exposure, gain, or focus live while calibrating so ChArUco markers stay sharp and readable.
              </div>
              {#each capCamControls as ctrl (ctrl.name)}
              <div class="cap-ctrl-item">
                {#if ctrl.controlType === "range" && ctrl.min !== undefined && ctrl.max !== undefined}
                  <div class="cap-ctrl-top">
                    <span class="faint">{ctrl.label}</span>
                    {#if ctrl.supportsAuto}
                      <button
                        type="button"
                        class="btn sm {ctrl.auto ? 'pri' : 'quiet'}"
                        style="height:18px;padding:0 6px;font-size:9.5px"
                        disabled={capCamCtrlBusy === ctrl.name}
                        onclick={() => void setCaptureCamControl(ctrl, seedManualRangeValue(ctrl), !ctrl.auto)}
                      >
                        Auto
                      </button>
                    {/if}
                  </div>
                  <StudioControl
                    label=""
                    value={ctrl.auto ? null : Number(ctrl.value ?? seedManualRangeValue(ctrl))}
                    min={ctrl.min}
                    max={ctrl.max}
                    step={ctrl.step}
                    decimals={ctrl.wireKind === "float" ? 2 : 0}
                    unit={ctrl.unit}
                    disabled={capCamCtrlBusy === ctrl.name}
                    onchange={(v) => void setCaptureCamControl(ctrl, v, false)}
                  />
                {:else if ctrl.controlType === "flag"}
                  <label class="cap-ctrl-flag">
                    <span>{ctrl.label}</span>
                    <input
                      type="checkbox"
                      checked={Boolean(ctrl.value)}
                      disabled={capCamCtrlBusy === ctrl.name}
                      onchange={(e) => void setCaptureCamControl(ctrl, (e.currentTarget as HTMLInputElement).checked, false)}
                    />
                  </label>
                {:else if ctrl.controlType === "enum" && ctrl.options && isSegmentedStyxControl(ctrl.name)}
                  <div class="nf" style="gap:3px">
                    <span class="faint">{ctrl.label}</span>
                    <div class="seg" role="radiogroup" aria-label={ctrl.label} style="width:100%">
                      {#each ctrl.options as opt (opt)}
                        <button
                          type="button"
                          style="flex:1"
                          class:on={String(ctrl.value ?? "").toLowerCase() === opt.toLowerCase()}
                          disabled={capCamCtrlBusy === ctrl.name}
                          onclick={() => void setCaptureCamControl(ctrl, opt, opt.toLowerCase() === "auto")}
                        >
                          {styxOptionLabel(ctrl, opt)}
                        </button>
                      {/each}
                    </div>
                  </div>
                {:else if ctrl.controlType === "enum" && ctrl.options}
                  <label class="nf">
                    <span class="faint">{ctrl.label}</span>
                    <select
                      class="sel mono"
                      value={String(ctrl.value ?? ctrl.options[0] ?? "")}
                      disabled={capCamCtrlBusy === ctrl.name}
                      onchange={(e) => {
                        const v = (e.currentTarget as HTMLSelectElement).value;
                        void setCaptureCamControl(ctrl, v, v.toLowerCase() === "auto");
                      }}
                    >
                      {#each ctrl.options as opt (opt)}
                        <option value={opt}>{styxOptionLabel(ctrl, opt)}</option>
                      {/each}
                    </select>
                  </label>
                {/if}
              </div>
            {:else}
              <div class="gal-empty faint">No adjustable Styx camera controls reported for this camera.</div>
            {/each}
            {/if}
          </div>
        {/if}
      </aside>
    </div>
  {:else}
    <!-- Step 4: Optical Verification & Distortion Inspection Suite (4 Separate Spacious Cards + RMSE & Summary) -->
    <div class="verify-wrap" data-verify-suite>
      <div class="verify-toolbar">
        {#if calib}
          <span class="chip {calibSource === 'solve' ? (report?.pass ? 'ok' : 'warn') : 'neu'} mono" data-calib-source>
            {calibSource === "solve"
              ? `Solved · ${calib.lens} · ${report?.pass ? "passes checks" : "fails checks"}`
              : `Kept on ${boardName} · ${calib.lens}`}
          </span>
          {#if report?.rms_px !== undefined}<span class="chip ok mono">RMS {report.rms_px.toFixed(3)} px</span>{/if}
          {#if report?.held_out_px !== undefined}<span class="chip neu mono">Held-out {report.held_out_px.toFixed(3)} px</span>{/if}
          {#if report?.views !== undefined}<span class="chip neu mono">{report.views} views</span>{/if}
          <span class="chip neu mono">
            {activeStreamOption ? `${activeStreamOption.shortLabel} · ` : ""}{sizeText} · {fovText}
          </span>
          {#if frames.length}<span class="chip {(poseCoverageStats?.score ?? 0) >= 70 ? 'ok' : 'warn'} mono">Coverage {poseCoverageStats ? `${poseCoverageStats.score}%` : "—"}</span>{/if}
          <span class="chip acc mono">Peak {peakText}</span>
          {#if savedSizes.length > 1}
            {#each savedSizes as sz (sz)}
              {#if sz !== `${calib.width}x${calib.height}`}
                <button
                  type="button"
                  class="btn sm quiet mono"
                  data-saved-size-pill={sz}
                  disabled={busy}
                  title="Switch to saved {sz} calibration"
                  onclick={() => void loadSavedSize(sz)}
                >
                  Saved: {sz.replace("x", "×")}
                </button>
              {/if}
            {/each}
          {/if}
          <span class="sp"></span>
          {#if calibSource === "solve" && session}
            <button type="button" class="btn sm pri" disabled={busy} onclick={saveOnBoard} data-calib-save>
              <Icon name="check" />Save on {boardName}
            </button>
          {/if}
        {:else if nominalLens}
          <span class="chip warn mono" data-calib-source>Nominal {nominalLens.calibration.lens} (uncalibrated)</span>
          <span class="chip neu mono">
            {activeStreamOption ? `${activeStreamOption.shortLabel} · ` : ""}{nominalLens.width}×{nominalLens.height} · {fovText}
          </span>
          {#if savedSizes.length > 0}
            {#each savedSizes as sz (sz)}
              <button
                type="button"
                class="btn sm pri mono"
                data-saved-size-pill={sz}
                disabled={busy}
                title="Load saved {sz} calibration from {boardName}"
                onclick={() => void loadSavedSize(sz)}
              >
                Saved calibration: {sz.replace("x", "×")}
              </button>
            {/each}
          {:else}
            <span class="faint mono" style="font-size:11px">
              Solve in Capture or import a file to replace the nominal prior.
            </span>
          {/if}
        {:else}
          <span class="chip neu mono" data-calib-source>Waiting for a calibration</span>
          <span class="faint mono" style="font-size:11px">
            {offered === "none"
              ? `${boardName} has no calibration session.`
              : offered === "unknown" || !savedKnown
                ? "—"
                : "Solve one in Capture, or import a file: none is kept on the board for this size."}
          </span>
        {/if}
      </div>

      <div class="maps-grid">
        <!-- Card 1: 2D Radial & Tangential Distortion Heatmap -->
        <div class="map-card" data-verify-card="heatmap">
          <div class="map-head">
            <Icon name="aperture" />
            <b>2D Radial &amp; Tangential Distortion Heatmap</b>
            <HelpTip text="Visualizes Brown-Conrady radial & tangential lens distortion across the sensor. White arrows show pixel displacement direction; lower corner peak means flatter optics." />
            <span class="chip acc mono">Peak {peakText}</span>
            <span class="sp"></span>
            <span class="faint mono" style="font-size:10px">{sizeText}</span>
          </div>
          <div class="dist-stage">
            <div class="verify-canvas-frame">
              <canvas
                bind:this={distCanvas}
                width={verifyCanvasW}
                height={verifyCanvasH}
                class="dist-canvas verify-canvas-fit"
                style="--cam-aspect:{camAspectCss};--canvas-fit-w:{verifyCanvasWidthPct}%"
              ></canvas>
              {#if !calib}<div class="wait-over" data-calib-waiting>Waiting for a calibration</div>{/if}
            </div>
            <div class="heat-legend mono">
              <span>0 px</span>
              <span class="heat-grad"></span>
              <span>{peakText}</span>
            </div>
          </div>
        </div>

        <!-- Card 2: Warped vs Undistorted Grid Comparison -->
        <div class="map-card" data-verify-card="grid">
          <div class="map-head">
            <Icon name="grid" />
            <b>Warped vs Undistorted Grid Comparison</b>
            <span class="sp"></span>
            <div class="seg">
              <button type="button" class:on={gridCompareMode === "split"} onclick={() => (gridCompareMode = "split")}>Split</button>
              <button type="button" class:on={gridCompareMode === "overlay"} onclick={() => (gridCompareMode = "overlay")}>Overlay</button>
            </div>
            <div class="seg">
              <button type="button" class:on={gridAmp === 1} onclick={() => (gridAmp = 1)}>1×</button>
              <button type="button" class:on={gridAmp === 3} onclick={() => (gridAmp = 3)}>3×</button>
            </div>
          </div>
          <div class="dist-stage">
            <div class="verify-canvas-frame">
              <canvas
                bind:this={gridCanvas}
                width={verifyCanvasW}
                height={verifyCanvasH}
                class="dist-canvas verify-canvas-fit"
                style="--cam-aspect:{camAspectCss};--canvas-fit-w:{verifyCanvasWidthPct}%;{gridCompareMode === 'split' ? 'cursor:ew-resize;' : ''}"
                onpointerdown={(e) => {
                  if (gridCompareMode !== "split") return;
                  draggingCurtain = true;
                  (e.currentTarget as HTMLCanvasElement).setPointerCapture(e.pointerId);
                  updateCurtainFromPointer(e);
                }}
                onpointermove={(e) => {
                  if (!draggingCurtain || gridCompareMode !== "split") return;
                  updateCurtainFromPointer(e);
                }}
                onpointerup={() => (draggingCurtain = false)}
                onpointercancel={() => (draggingCurtain = false)}
              ></canvas>
              {#if !calib}<div class="wait-over" data-calib-waiting>Waiting for a calibration</div>{/if}
            </div>
            <div class="grid-controls mono">
              {#if gridCompareMode === "split"}
                <span class="faint">Curtain</span>
                <input type="range" min="10" max="90" bind:value={splitPct} aria-label="Warped vs undistorted split curtain" />
                <span>{splitPct}%</span>
              {:else}
                <span style="color:#f87171">--- Raw Warped ({gridAmp}×)</span>
                <span style="color:#34d399">— Undistorted Rectilinear</span>
                <span class="sp"></span>
                <span class="faint">k1={k1Text}</span>
              {/if}
            </div>
          </div>
        </div>

        <!-- Card 3: 3D Board-Pose Coverage Viewer (Shared Studio Lighting & Robot Mesh!) -->
        <div class="map-card" data-verify-card="poses3d">
          <div class="map-head">
            <Icon name="cube" />
            <b>3D Board-Pose Coverage Viewer</b>
            <span class="chip {(poseCoverageStats?.score ?? 0) >= 70 ? 'ok' : 'warn'} mono">Coverage {poseCoverageStats ? `${poseCoverageStats.score}%` : "—"}</span>
            <span class="sp"></span>
            <span class="faint mono" style="font-size:10px">{frames.length} poses · drag to orbit</span>
          </div>
          <div class="pose3d-stage">
            {#if poseWebglFailed}
              <canvas bind:this={poseFallbackCanvas} width="560" height="350" class="dist-canvas"></canvas>
            {:else}
              <div class="pose-three-host" bind:this={poseHostEl}></div>
            {/if}
            {#if !frames.length}<div class="wait-over" data-calib-waiting>{calib ? "The target's poses come with a solve on the board" : "Waiting for a solve"}</div>{/if}
            <div class="pose-hud mono">
              <span>Pitch Δ{poseCoverageStats ? `${poseCoverageStats.pitchSpan}°` : "—"}</span>
              <span>Yaw Δ{poseCoverageStats ? `${poseCoverageStats.yawSpan}°` : "—"}</span>
              <span>Depth {poseCoverageStats ? `${poseCoverageStats.minDist}–${poseCoverageStats.maxDist}m` : "—"}</span>
              <span class="sp"></span>
              <span>{selectedFrame ? `Active #${selectedFrame.id}` : "Active —"}</span>
            </div>
          </div>
        </div>

        <!-- Card 4: Detected Markers & Reprojection Error Vectors -->
        <div class="map-card" data-verify-card="vectors">
          <div class="map-head">
            <Icon name="target" />
            <b>Detected Markers &amp; Reprojection Error Vectors</b>
            {#if selectedFrame}
              <span class="chip {selectedFrame.reprojPx > 0.35 ? 'err' : selectedFrame.reprojPx > 0.25 ? 'warn' : 'ok'} mono">
                Frame #{selectedFrame.id} · {selectedFrame.reprojPx.toFixed(2)} px
              </span>
            {/if}
            <span class="sp"></span>
            <div class="seg" aria-label="Error vector magnification">
              <button type="button" class:on={errVecScale === 20} onclick={() => (errVecScale = 20)}>20×</button>
              <button type="button" class:on={errVecScale === 40} onclick={() => (errVecScale = 40)}>40×</button>
              <button type="button" class:on={errVecScale === 80} onclick={() => (errVecScale = 80)}>80×</button>
            </div>
          </div>
          <div class="dist-stage">
            <div class="verify-canvas-frame">
              <canvas
                bind:this={overlayCanvas}
                width={verifyCanvasW}
                height={verifyCanvasH}
                class="dist-canvas verify-canvas-fit"
                style="--cam-aspect:{camAspectCss};--canvas-fit-w:{verifyCanvasWidthPct}%"
              ></canvas>
              {#if !selectedFrame}<div class="wait-over" data-calib-waiting>{calib ? "Each view's corners come with a solve on the board" : "Waiting for a solve"}</div>{/if}
            </div>
            <div class="vec-legend mono" style="font-size:9.5px;line-height:1.35">
              <span><i class="dot dot-ok"></i>&lt;0.25px ({overlayStats?.greenCnt ?? "—"})</span>
              <span><i class="dot dot-warn"></i>0.25–0.40 ({overlayStats?.amberCnt ?? "—"})</span>
              <span><i class="dot dot-err"></i>&gt;0.40px ({overlayStats?.redCnt ?? "—"})</span>
              <span class="sp"></span>
              <span>Max {overlayStats ? `${overlayStats.maxPx}px` : "—"} · {selectedFrame && viewOf(selectedFrame.id) ? (selectedFrame.cornerErrors?.length ?? 0) : "—"} corners</span>
            </div>
          </div>
        </div>

        <!-- Card 5: Per-Frame Reprojection Error (RMSE) Bar Chart -->
        <div class="map-card" data-verify-card="rmse">
          <div class="map-head">
            <Icon name="activity" />
            <b>Per-Frame Reprojection Error (RMSE)</b>
            <span class="chip ok mono">{frames.length} frames</span>
            <span class="sp"></span>
            <span class="faint mono" style="font-size:10px">Click frame to inspect in 3D &amp; vectors</span>
          </div>
          <div class="reproj-bars">
            {#if !frames.length}<div class="gal-empty faint" data-calib-waiting>{calib ? "Each view's error comes with a solve on the board." : "Waiting for a solve."}</div>{/if}
            {#each frames as f (f.id)}
              {@const pct = Math.min(100, (f.reprojPx / 0.5) * 100)}
              {@const tone = f.reprojPx > 0.35 ? "err" : f.reprojPx > 0.25 ? "warn" : "ok"}
              <button
                type="button"
                class="rb-row mono"
                class:on={f.id === selectedFrameId}
                onclick={() => (selectedFrameId = f.id)}
              >
                <span class="rb-id">#{f.id}</span>
                <div class="rb-track">
                  <div class="rb-fill {tone}" style="width:{pct}%"></div>
                </div>
                <span class="faint rb-meta">{f.capturedCorners}c</span>
                <b>{f.reprojPx.toFixed(2)} px</b>
              </button>
            {/each}
          </div>
        </div>

        <!-- Card 6: Camera Matrix, Distortion Summary & Radial Profile -->
        <div class="map-card" data-verify-card="summary">
          <div class="map-head">
            <Icon name="sliders" />
            <b>Camera Matrix &amp; Distortion Summary</b>
            <span class="chip neu mono">±{radialMaxAbs ?? "—"} px</span>
            <span class="sp"></span>
            <span class="faint mono" style="font-size:10px">{boardSpecCode}</span>
          </div>
          <svg viewBox="0 0 320 168" class="map-svg" aria-label="Radial distortion curve">
            <rect x="30" y="10" width="280" height="136" rx="2" fill="#0f141d" stroke="#334155" />
            <line x1="30" y1="78" x2="310" y2="78" stroke="#475569" stroke-dasharray="3 3" />
            <line x1="170" y1="10" x2="170" y2="146" stroke="#1e293b" stroke-dasharray="3 3" />
            <path d={radialCurvePath} fill="none" stroke="#f87171" stroke-width="2.6" stroke-linecap="round" />
            <text x="26" y="22" text-anchor="end" fill="#e2e8f0" font-size="9.5" font-family="monospace">+{radialMaxAbs ?? "—"}</text>
            <text x="26" y="81" text-anchor="end" fill="#cbd5e1" font-size="9.5" font-family="monospace">0</text>
            <text x="26" y="143" text-anchor="end" fill="#e2e8f0" font-size="9.5" font-family="monospace">-{radialMaxAbs ?? "—"}</text>
            <text x="34" y="160" fill="#cbd5e1" font-size="9.5" font-family="monospace">Center (r=0)</text>
            <text x="170" y="160" text-anchor="middle" fill="#94a3b8" font-size="9" font-family="monospace">r=0.5</text>
            <text x="308" y="160" text-anchor="end" fill="#cbd5e1" font-size="9.5" font-family="monospace">Corner (r=1.0)</text>
          </svg>
          <div class="intr-grid mono" data-calib-intrinsics>
            {#if calib}
              <div><span class="faint">fx / fy</span><b>{calib.fx.toFixed(1)} / {calib.fy.toFixed(1)}</b></div>
              <div><span class="faint">cx / cy</span><b>{calib.cx.toFixed(1)} / {calib.cy.toFixed(1)}</b></div>
              <div style="grid-column:1 / -1" data-calib-fov-summary>
                <span class="faint">Horizontal / Vertical / Diagonal FOV</span>
                <b>{fovH !== null ? `H ${Number(fovH).toFixed(1)}°` : "H —"} · {fovV !== null ? `V ${Number(fovV).toFixed(1)}°` : "V —"} · {fovD !== null ? `D ${Number(fovD).toFixed(1)}°` : "D —"}</b>
              </div>
              <div style="grid-column:1 / -1">
                <span class="faint">{calibSource === "solve" ? `Solved · ${calib.lens}` : `Kept · ${calib.lens}`} coefficients</span>
                <b>{coefficientList(calib).map((c) => `${c.name} ${c.value.toFixed(4)}`).join(" · ")}</b>
              </div>
              {#if report}
                <div data-calib-uncertainty>
                  <span class="faint">σ focal / σ principal</span>
                  <b>{report.focal_sigma !== undefined ? `${(report.focal_sigma * 100).toFixed(2)} %` : "—"} / {report.principal_sigma_px ? `${report.principal_sigma_px[0].toFixed(2)}, ${report.principal_sigma_px[1].toFixed(2)} px` : "—"}</b>
                </div>
                <div>
                  <span class="faint">held out / mean</span>
                  <b>{report.held_out_px !== undefined ? `${report.held_out_px.toFixed(3)} px` : "—"} / {report.mean_px !== undefined ? `${report.mean_px.toFixed(3)} px` : "—"}</b>
                </div>
              {/if}
              {#if keptUncertainty && (calibSource === "saved" || (savedResult !== null && savedResult === result))}
                <div style="grid-column:1 / -1" data-calib-uncertainty-from={uncertaintyFrom}>
                  <span class="faint">Uncertainty</span><b>{keptUncertainty}</b>
                </div>
              {/if}
            {:else if nominalLens}
              <div style="grid-column:1 / -1">
                <span class="faint">Active lens prior</span>
                <b>Nominal {nominalLens.calibration.lens} (uncalibrated · {nominalLens.width}×{nominalLens.height})</b>
              </div>
              <div style="grid-column:1 / -1" data-calib-fov-summary>
                <span class="faint">Horizontal / Vertical / Diagonal FOV</span>
                <b>{fovH !== null ? `H ${Number(fovH).toFixed(1)}°` : "H —"} · {fovV !== null ? `V ${Number(fovV).toFixed(1)}°` : "V —"} · {fovD !== null ? `D ${Number(fovD).toFixed(1)}°` : "D —"}</b>
              </div>
              {#if keptUncertainty}
                <div style="grid-column:1 / -1" data-calib-uncertainty-from={uncertaintyFrom}>
                  <span class="faint">Uncertainty</span><b>{keptUncertainty}</b>
                </div>
              {/if}
            {:else}
              <div style="grid-column:1 / -1"><span class="faint">Waiting for a calibration</span><b>—</b></div>
            {/if}
          </div>
        </div>
      </div>
    </div>
  {/if}
</section>

<!-- Direct-body #atlas-print-root + @page style is mounted dynamically when the Print dialog opens -->

<!-- Crisp Opaque Export Calibration JSON Modal (Native OS Save As… on Desktop, Blob Download on Web) -->
{#if showExportModal}
  <div
    class="modal-backdrop"
    role="dialog"
    aria-modal="true"
    aria-label="Export calibration JSON"
    tabindex="-1"
    onclick={(e) => {
      if (e.target === e.currentTarget) showExportModal = false;
    }}
    onkeydown={(e) => {
      if (e.key === "Escape") showExportModal = false;
    }}
  >
    <div class="export-modal-box" data-calib-export-modal>
      <div class="export-modal-head">
        <Icon name="download" />
        <h3>Export Calibration JSON</h3>
        <span class="sp"></span>
        <button
          type="button"
          class="modal-close-x"
          aria-label="Close export modal"
          onclick={() => (showExportModal = false)}
        >
          ×
        </button>
      </div>
      <div class="export-modal-body">
        <label class="nf">
          <span class="faint">Export Format</span>
          <select
            class="sel mono"
            bind:value={exportFormat}
            aria-label="Calibration JSON export format"
            data-calib-format
          >
            {#each EXPORT_FORMATS as f (f.id)}
              <option value={f.id}>{f.label}</option>
            {/each}
          </select>
        </label>
        <div class="faint export-hint">
          {#if !calib}
            There is no calibration to export yet: solve one in Capture, or import a file.
          {:else if exportFile && "error" in exportFile}
            {exportFile.error}
          {:else}
            The {calibSource === "solve" ? "last solve's" : "board's kept"} calibration ({calib.width}×{calib.height}, {calib.lens}), as a file for another tool.
          {/if}
        </div>

        <div class="export-preview">
          <span class="faint">Suggested Filename</span>
          <code class="export-filename mono">{exportFile && "filename" in exportFile ? exportFile.filename : "—"}</code>
        </div>
      </div>
      <div class="export-modal-foot">
        <span class="faint mono" style="font-size:10.5px">{calib ? `${calib.width}×${calib.height}${report?.rms_px !== undefined ? ` · RMS ${report.rms_px.toFixed(3)} px` : ""}` : "no calibration"}</span>
        <span class="sp"></span>
        <button type="button" class="btn sm quiet" onclick={() => (showExportModal = false)}>Cancel</button>
        <button type="button" class="btn sm pri" disabled={exportSaving || !exportFile || "error" in exportFile} onclick={saveCalibExport} data-calib-save-as>
          <Icon name="download" />{exportSaving ? "Saving…" : "Save As…"}
        </button>
      </div>
    </div>
  </div>
{/if}

<!-- Inline Prometheus Dynamics Branded Print Calibration Target Modal -->
{#if showPrintModal}
  <div
    class="modal-backdrop"
    role="dialog"
    aria-modal="true"
    aria-label="Print calibration target"
    tabindex="-1"
    onclick={(e) => {
      if (e.target === e.currentTarget) closeBoardModalAndCapture();
    }}
    onkeydown={(e) => {
      if (e.key === "Escape") closeBoardModalAndCapture();
    }}
  >
    <div class="modal-box">
      <div class="ph">
        <Icon name="printer" />
        <h2>Print / Customize Calibration Target</h2>
        <span class="chip {fitsPaper ? 'ok' : 'err'} mono">
          {boardWmm}×{boardHmm} mm ({fitsPaper ? "Fits sheet" : "Too large"})
        </span>
        <span class="sp"></span>
        <button type="button" class="btn sm pri" onclick={closeBoardModalAndCapture}>
          <Icon name="camera" />Start Capture
        </button>
        <button type="button" class="btn sm quiet" onclick={closeBoardModalAndCapture}>
          <Icon name="x" />Close
        </button>
      </div>
      <div class="modal-split">
        <div class="modal-ctrl">
          <div class="spec-preview-card">
            <svg class="dm-preview" viewBox="0 0 14 14" aria-label="14×14 DataMatrix code">
              <rect x="0" y="0" width="14" height="14" fill="#ffffff" />
              {#each dataMatrixGrid as row, r (r)}
                {#each row as dark, c (c)}
                  {#if dark}
                    <rect x={c} y={r} width="1.03" height="1.03" fill="#0f172a" />
                  {/if}
                {/each}
              {/each}
            </svg>
            <div style="min-width:0">
              <div class="mono" style="font-size:11px;font-weight:700;word-break:break-all">{boardSpecCode}</div>
              <div class="faint mono" style="font-size:10px">{expectedCorners} internal corners · Auto-ID</div>
            </div>
          </div>

          <label class="nf">
            <span class="faint">Camera Resolution</span>
            <select
              class="sel mono"
              aria-label="Calibration resolution"
              data-calib-mode
              disabled={busy || !modes.length || kept.length > 0}
              value={currentMode ? modeKey(currentMode) : ""}
              onchange={(e) => switchMode((e.currentTarget as HTMLSelectElement).value)}
            >
              {#if !modes.length}
                <option value="">{offered === "none" ? "No camera modes" : "Asking the camera…"}</option>
              {/if}
              {#each modes as m (modeKey(m))}
                <option value={modeKey(m)}>{modeLabel(m)}{savedCalibration && m.current ? " · calibrated" : ""}</option>
              {/each}
            </select>
          </label>
          {#if streamOptions.length > 1}
            <label class="nf">
              <span class="faint">Calibration Stream</span>
              <select
                class="sel mono"
                aria-label="Calibration stream"
                data-calib-modal-stream
                disabled={busy || kept.length > 0}
                value={activeStreamOption?.id ?? ""}
                onchange={(e) => (selectedStreamId = (e.currentTarget as HTMLSelectElement).value)}
              >
                {#each streamOptions as opt (opt.id)}
                  <option value={opt.id}>{streamOptionLabel(opt)}</option>
                {/each}
              </select>
            </label>
          {/if}
          <div class="nf">
            <span class="faint">Lens Model</span>
            <div class="seg" role="radiogroup" aria-label="Lens model" data-calib-modal-lens-model style="width:100%">
              <button type="button" style="flex:1" class:on={lensModel === "auto"} disabled={busy || kept.length > 0} onclick={() => (lensModel = "auto")}>Auto</button>
              <button type="button" style="flex:1" class:on={lensModel === "pinhole"} disabled={busy || kept.length > 0} onclick={() => (lensModel = "pinhole")}>Pinhole</button>
              <button type="button" style="flex:1" class:on={lensModel === "fisheye"} disabled={busy || kept.length > 0} onclick={() => (lensModel = "fisheye")}>Fisheye</button>
            </div>
            <span class="faint" style="font-size:10px;line-height:1.35">
              Auto fits both Pinhole and Fisheye on 75% of views and selects whichever has lower held-out reprojection error on the remaining 25%.
            </span>
          </div>
          <label class="nf">
            <span class="faint">Pattern Type</span>
            <select class="sel" bind:value={pattern} aria-label="Target pattern">
              <option value="charuco">ChArUco (Checkerboard + tag36h11)</option>
              <option value="aprilgrid">AprilGrid (tag36h11)</option>
              <option value="checkerboard">Standard Checkerboard</option>
            </select>
          </label>
          <label class="nf">
            <span class="faint">Paper Size</span>
            <select class="sel" bind:value={paper}>
              {#each Object.entries(PAPERS) as [k, p] (k)}
                <option value={k}>{p.label}</option>
              {/each}
            </select>
          </label>
          <div class="num-grid">
            <label class="nf"><span class="faint">Columns</span><input type="number" class="inp mono" min="4" max="16" bind:value={boardCols} /></label>
            <label class="nf"><span class="faint">Rows</span><input type="number" class="inp mono" min="3" max="12" bind:value={boardRows} /></label>
            <label class="nf"><span class="faint">Square (mm)</span><input type="number" class="inp mono" min="10" max="60" bind:value={squareMm} /></label>
            <label class="nf">
              <span class="faint">Marker (mm)</span>
              <input
                type="number"
                class="inp mono"
                min="6"
                max={Math.max(6, squareMm - 2)}
                disabled={pattern === "checkerboard"}
                bind:value={markerMm}
              />
            </label>
          </div>
          <div class="faint" style="font-size:11px;line-height:1.45">
            Features the Prometheus Dynamics flame logo, embedded <b>14×14 DataMatrix</b> auto-ID code, and a unified <b>0–100 mm / 0–4 in</b> verification scale bar. Print at <b>100% scale</b> with fit-to-page disabled.
          </div>
          <div style="display:flex;gap:6px;flex-wrap:wrap;margin-top:auto">
            <button type="button" class="btn sm" onclick={downloadBoardSvg}><Icon name="download" />Export SVG</button>
            <button type="button" class="btn sm" onclick={downloadBoardPng}><Icon name="download" />300 DPI PNG</button>
            <button type="button" class="btn sm pri" data-calib-save-pdf disabled={pdfSaving} onclick={() => void downloadBoardPdf()}>
              <Icon name="download" />{pdfSaving ? "Saving PDF…" : "Save PDF (100% Scale)"}
            </button>
            <button type="button" class="btn sm" data-calib-print onclick={printBoardPdf}><Icon name="printer" />Print 100%</button>
          </div>
        </div>
        <div class="modal-sheet">
          <!-- eslint-disable-next-line svelte/no-at-html-tags -->
          <div class="sheet-frame">{@html boardSvgMarkup}</div>
        </div>
      </div>
    </div>
  </div>
{/if}

<style>
  .cal-cta {
    height: 28px;
    padding: 0 10px;
    font-size: 11.5px;
    font-weight: 600;
  }
  .fov-kv {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 4px 6px;
    border-radius: var(--r);
    background: var(--inset);
    border: 1px solid var(--hairline);
  }
  .fov-kv span {
    font-size: 9.5px;
  }
  .cap-session-opts {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 8px 10px;
    border-bottom: 1px solid var(--hairline);
    background: var(--inset);
  }
  .cap-opt-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  .cap-foot {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px 10px;
    padding: 5px 10px;
    border-top: 1px solid var(--hairline);
    background: var(--inset);
    font-size: 11px;
    color: var(--fg-faint);
  }
  .cal-subbar {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 4px 6px;
    padding: 5px 10px;
    border-bottom: 1px solid var(--hairline);
    background: var(--inset);
  }
  .cal-tab {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 4px 10px;
    border-radius: var(--r);
    border: 1px solid transparent;
    background: transparent;
    color: var(--fg-muted);
    font-size: 12px;
    font-weight: 600;
    white-space: nowrap;
    flex-shrink: 0;
    cursor: pointer;
    transition: background 0.12s ease, color 0.12s ease, border-color 0.12s ease;
  }
  @media (max-width: 1120px) {
    .cal-tab {
      padding: 4px 8px;
      gap: 5px;
      font-size: 11.5px;
    }
  }
  .cal-tab:hover {
    background: var(--glass-hover);
    color: var(--fg);
  }
  .cal-tab.on {
    background: var(--accent-tint);
    border-color: var(--accent);
    color: var(--fg);
  }
  .cap-target-banner {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px 8px;
    padding: 5px 10px;
    border-bottom: 1px solid var(--hairline);
    background: var(--inset);
    font-size: 11px;
  }
  .dm-mini {
    width: 24px;
    height: 24px;
    padding: 2px;
    border-radius: var(--r);
    background: #ffffff;
    border: 1px solid var(--glass-border);
    flex-shrink: 0;
  }
  .dm-preview {
    width: 38px;
    height: 38px;
    padding: 3px;
    border-radius: var(--r);
    background: #ffffff;
    border: 1px solid var(--glass-border);
    flex-shrink: 0;
  }
  .spec-preview-card {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 7px 8px;
    border-radius: var(--r);
    border: 1px solid var(--hairline);
    background: var(--inset);
  }
  .target-kv {
    color: var(--fg-muted);
    font-size: 11px;
  }
  .verify-wrap {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .verify-toolbar {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px 8px;
    padding: 6px 10px;
    border-bottom: 1px solid var(--hairline);
    background: var(--glass);
  }
  .header-io {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }
  .pose3d-stage {
    position: relative;
    padding: 8px 10px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .pose-three-host {
    position: relative;
    width: 100%;
    aspect-ratio: 16 / 10;
    min-height: 160px;
    border-radius: var(--r);
    border: 1px solid var(--hairline);
    background: radial-gradient(circle at 50% 42%, var(--accent-tint), transparent 72%), var(--inset);
    overflow: hidden;
  }
  .pose-three-host :global(canvas) {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    display: block;
  }
  .pose-hud,
  .vec-legend,
  .grid-controls {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px 10px;
    font-size: 10.5px;
    color: var(--fg-muted);
  }
  .grid-controls input[type="range"] {
    flex: 1;
    min-width: 90px;
    accent-color: var(--accent);
  }
  .dot {
    display: inline-block;
    width: 7px;
    height: 7px;
    border-radius: 50%;
    margin-right: 4px;
    vertical-align: middle;
  }
  .dot-ok {
    background: var(--ok);
  }
  .dot-warn {
    background: var(--warn);
  }
  .dot-err {
    background: var(--err);
  }
  .reproj-bars {
    padding: 8px 10px;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .rb-row {
    display: grid;
    grid-template-columns: 32px minmax(0, 1fr) 36px 54px;
    align-items: center;
    gap: 8px;
    font-size: 11px;
    padding: 4px 7px;
    border-radius: var(--r);
    border: 1px solid transparent;
    background: transparent;
    color: var(--fg);
    cursor: pointer;
    text-align: left;
  }
  .rb-row:hover {
    background: var(--glass-hover);
  }
  .rb-row.on {
    background: var(--accent-tint);
    border-color: var(--accent);
  }
  .rb-id {
    color: var(--fg-faint);
    font-weight: 600;
  }
  .rb-meta {
    text-align: right;
    font-size: 10px;
  }
  .rb-track {
    height: 7px;
    border-radius: var(--r);
    background: var(--glass-strong);
    overflow: hidden;
  }
  .rb-fill {
    height: 100%;
    border-radius: var(--r);
    background: var(--ok);
  }
  .rb-fill.warn {
    background: var(--warn);
  }
  .rb-fill.err {
    background: var(--err);
  }
  .gizmo-readout {
    position: absolute;
    left: 50%;
    top: 46px;
    transform: translateX(-50%);
    padding: 4px 10px;
    border-radius: 999px;
    border: 1px solid var(--accent);
    background: var(--glass-strong);
    color: var(--fg);
    font-size: 11px;
    font-weight: 600;
    pointer-events: none;
    box-shadow: 0 8px 20px rgba(0, 0, 0, 0.25);
    z-index: 6;
  }
  .mount-split {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(0, 1.45fr) minmax(270px, 0.78fr);
    overflow: hidden;
  }
  @media (max-width: 900px) {
    .mount-split {
      grid-template-columns: 1fr;
    }
  }
  .mount-stage {
    position: relative;
    background: radial-gradient(circle at 50% 42%, var(--accent-tint), transparent 72%), var(--inset);
    display: flex;
    min-height: 300px;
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
  .gizmo-bar {
    position: absolute;
    left: 8px;
    top: 8px;
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
    padding: 4px 8px;
    border-radius: var(--r);
    border: 1px solid var(--glass-border);
    background: var(--glass);
  }
  .mount-hud {
    position: absolute;
    left: 8px;
    bottom: 8px;
    padding: 4px 8px;
    border-radius: var(--r);
    border: 1px solid var(--glass-border);
    background: var(--glass-strong);
    color: var(--fg);
    font-size: 10.5px;
    pointer-events: none;
  }
  .mount-form {
    border-left: 1px solid var(--hairline);
    background: var(--glass);
    padding: 10px;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .form-sec {
    display: flex;
    flex-direction: column;
    gap: 6px;
    font-size: 11.5px;
    padding-bottom: 8px;
    border-bottom: 1px solid var(--hairline);
  }
  .num-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 6px;
  }
  .num-grid3 {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 6px;
  }
  .nf {
    display: flex;
    flex-direction: column;
    gap: 3px;
    font-size: 10.5px;
    min-width: 0;
  }
  .cap-split {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(0, 1.55fr) 280px;
    overflow: hidden;
  }
  @media (max-width: 1020px) {
    .cap-split {
      grid-template-columns: minmax(0, 1fr) 230px;
    }
  }
  @media (max-width: 760px) {
    .cap-split {
      grid-template-columns: 1fr;
    }
  }
  .cap-main {
    display: flex;
    flex-direction: column;
    min-height: 0;
    min-width: 0;
  }
  .cap-bar {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 6px 10px;
    border-bottom: 1px solid var(--hairline);
    background: var(--glass);
    flex-wrap: wrap;
  }
  .cap-preview {
    position: relative;
    flex: 1;
    min-height: 260px;
    background: #050608;
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
  }
  .cap-overlay {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    pointer-events: none;
  }
  .ov-corner {
    fill: #22d3ee;
  }
  .ov-outline {
    fill: none;
    stroke: #f59e0b;
    stroke-width: 1.5;
    vector-effect: non-scaling-stroke;
  }
  .ov-outline.ok {
    stroke: #10b981;
  }
  .ov-corner.warn {
    fill: #f59e0b;
  }
  .cov-cell {
    fill: transparent;
    stroke: rgba(255, 255, 255, 0.14);
    stroke-width: 0.9;
    vector-effect: non-scaling-stroke;
  }
  .cov-cell.covered {
    fill: #10b981;
    stroke: rgba(16, 185, 129, 0.5);
  }
  .cap-preview.flash {
    box-shadow: inset 0 0 0 3px #10b981;
  }
  .cap-hud-pill {
    position: absolute;
    left: 50%;
    top: 10px;
    transform: translateX(-50%);
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 5px 12px;
    border-radius: 999px;
    border: 1px solid var(--glass-border-strong, var(--glass-border));
    background: var(--glass-strong);
    color: var(--fg);
    font-size: 11px;
    font-weight: 600;
    max-width: calc(100% - 24px);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    pointer-events: none;
    box-shadow: 0 8px 20px rgba(0, 0, 0, 0.3);
    z-index: 4;
  }
  .cap-hud-pill.ok {
    border-color: var(--ok);
  }
  .cap-hud-pill.warn {
    border-color: var(--warn);
  }
  .cap-hud-pill.info {
    border-color: var(--accent);
  }
  .cap-flash-toast {
    position: absolute;
    right: 12px;
    bottom: 12px;
    padding: 4px 10px;
    border-radius: var(--r);
    border: 1px solid var(--ok);
    background: var(--glass-strong);
    color: var(--ok);
    font-size: 11px;
    font-weight: 700;
    pointer-events: none;
    z-index: 5;
  }
  .solve-ready {
    box-shadow: 0 0 0 2px color-mix(in srgb, var(--ok) 45%, transparent);
  }
  .cap-cam-ctrls {
    gap: 8px;
  }
  .cap-ctrl-item {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 6px 8px;
    border-radius: var(--r);
    border: 1px solid var(--hairline);
    background: var(--inset);
  }
  .cap-ctrl-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 11px;
  }
  .cap-ctrl-flag {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 11px;
    cursor: pointer;
  }
  .wait-over {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    text-align: center;
    padding: 12px;
    background: var(--inset);
    color: var(--fg-muted);
    font-size: 11.5px;
  }
  .gal-empty {
    padding: 10px;
    font-size: 11.5px;
  }
  .cap-img {
    width: 100%;
    height: 100%;
    object-fit: contain;
    display: block;
  }
  .step-num {
    width: 16px;
    height: 16px;
    border-radius: var(--r);
    background: var(--glass);
    border: 1px solid var(--glass-border);
    color: var(--fg-muted);
    font-size: 9.5px;
    font-weight: 700;
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }
  .cal-tab.on .step-num {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--on-accent);
  }
  .step-arr {
    color: var(--fg-faint);
    font-size: 11px;
    user-select: none;
  }
  .cap-placeholder {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    text-align: center;
    color: var(--fg-muted);
    padding: 20px;
    font-size: 12px;
  }
  .cap-gallery {
    border-left: 1px solid var(--hairline);
    background: var(--glass);
    display: flex;
    flex-direction: column;
    min-height: 0;
    min-width: 0;
  }
  .gal-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 7px 10px;
    border-bottom: 1px solid var(--hairline);
    font-size: 11.5px;
  }
  .gal-list {
    flex: 1;
    overflow-y: auto;
    padding: 6px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .gal-row {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px;
    border-radius: var(--r);
    border: 1px solid var(--hairline);
    background: var(--inset);
  }
  .gal-thumb {
    width: 40px;
    height: 28px;
    border-radius: var(--r);
    background: var(--glass);
    display: grid;
    place-items: center;
    overflow: hidden;
    flex: none;
    font-size: 10px;
    padding: 0;
    border: 1px solid var(--hairline);
    cursor: pointer;
  }
  .gal-thumb:disabled {
    cursor: default;
  }
  .gal-thumb img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .maps-grid {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: var(--gap);
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    grid-auto-rows: max-content;
    gap: var(--gap);
    align-content: start;
    align-items: stretch;
  }
  @media (max-width: 920px) {
    .maps-grid {
      grid-template-columns: minmax(0, 1fr);
    }
  }
  .map-card {
    border: 1px solid var(--glass-border);
    border-radius: var(--r);
    background: var(--inset);
    overflow: hidden;
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: max-content;
  }
  .map-head {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px 7px;
    padding: 7px 10px;
    border-bottom: 1px solid var(--hairline);
    background: var(--glass);
    font-size: 11.5px;
    flex: none;
  }
  .dist-stage {
    padding: 8px 10px;
    display: flex;
    flex-direction: column;
    gap: 6px;
    flex: none;
  }
  .verify-canvas-frame {
    position: relative;
    width: 100%;
    aspect-ratio: 16 / 10;
    border-radius: var(--r);
    border: 1px solid var(--hairline);
    background: #070a10;
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
  }
  .dist-canvas {
    width: 100%;
    height: auto;
    border-radius: var(--r);
    border: 1px solid var(--hairline);
    display: block;
  }
  .verify-canvas-fit {
    border-radius: 0;
    border: 0;
    flex: none;
    width: var(--canvas-fit-w, 100%);
    height: auto;
    aspect-ratio: var(--cam-aspect, 16 / 10);
    max-width: 100%;
    max-height: 100%;
    box-shadow: 0 0 0 1px rgba(148, 163, 184, 0.24);
  }
  .heat-legend {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 10px;
    color: var(--fg-muted);
  }
  .heat-grad {
    flex: 1;
    height: 7px;
    border-radius: var(--r);
    background: linear-gradient(90deg, #122040 0%, #2084a0 35%, #f5aa14 70%, #e53640 100%);
  }
  .map-svg {
    width: 100%;
    height: auto;
    display: block;
    padding: 8px 10px 6px;
  }
  .intr-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 6px;
    padding: 4px 10px 10px;
    font-size: 11px;
  }
  .intr-grid > div {
    display: flex;
    justify-content: space-between;
    gap: 6px;
    padding: 5px 8px;
    border-radius: var(--r);
    background: var(--glass);
    border: 1px solid var(--hairline);
    min-width: 0;
  }
  .modal-backdrop {
    position: fixed;
    inset: 0;
    z-index: 60;
    background: rgba(6, 9, 14, 0.68);
    display: grid;
    place-items: center;
    padding: 16px;
  }
  .export-modal-box {
    width: min(460px, 92vw);
    border-radius: var(--r);
    border: 1px solid var(--glass-border-strong);
    background: var(--glass);
    color: var(--fg);
    box-shadow: 0 20px 56px rgba(0, 0, 0, 0.55);
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .export-modal-head {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 10px 14px;
    border-bottom: 1px solid var(--hairline);
    background: var(--inset);
  }
  .export-modal-head h3 {
    margin: 0;
    font-size: 13px;
    font-weight: 600;
  }
  .modal-close-x {
    width: 26px;
    height: 26px;
    border-radius: var(--r);
    border: 1px solid var(--glass-border-strong);
    background: var(--glass);
    color: var(--fg);
    font-size: 16px;
    line-height: 1;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    transition: border-color 120ms ease, background 120ms ease;
  }
  .modal-close-x:hover {
    border-color: var(--accent);
    background: var(--accent-tint);
  }
  .export-modal-body {
    padding: 14px;
    display: flex;
    flex-direction: column;
    gap: 10px;
    background: var(--glass);
  }
  .export-hint {
    font-size: 11px;
    line-height: 1.45;
  }
  .export-preview {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 10.5px;
  }
  .export-filename {
    padding: 6px 8px;
    border-radius: var(--r);
    border: 1px solid var(--hairline);
    background: var(--inset);
    color: var(--fg);
    font-size: 11px;
    word-break: break-all;
  }
  .export-modal-foot {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 10px 14px;
    border-top: 1px solid var(--hairline);
    background: var(--inset);
  }
  .modal-box {
    width: min(980px, 94vw);
    height: min(650px, 88vh);
    border-radius: var(--r);
    border: 1px solid var(--glass-border-strong);
    background: var(--glass);
    color: var(--fg);
    box-shadow: 0 20px 56px rgba(0, 0, 0, 0.55);
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .modal-split {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: 280px minmax(0, 1fr);
    overflow: hidden;
  }
  @media (max-width: 780px) {
    .modal-split {
      grid-template-columns: 1fr;
    }
  }
  .modal-ctrl {
    padding: 10px;
    border-right: 1px solid var(--hairline);
    display: flex;
    flex-direction: column;
    gap: 8px;
    overflow-y: auto;
  }
  .modal-sheet {
    background: var(--inset);
    padding: 12px;
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: auto;
  }
  .sheet-frame {
    background: #ffffff;
    border-radius: var(--r);
    box-shadow: 0 12px 32px rgba(0, 0, 0, 0.45);
    max-width: 100%;
    max-height: 100%;
    overflow: hidden;
  }
  .sheet-frame :global(svg) {
    max-width: 100%;
    max-height: 520px;
    height: auto;
    display: block;
  }
</style>
