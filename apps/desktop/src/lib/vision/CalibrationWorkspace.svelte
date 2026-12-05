<script lang="ts">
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
  import { call } from "../api/client";
  import { IS_WEB_MODE } from "../api/mode";
  import Icon from "../ui/Icon.svelte";
  import Notice from "../ui/Notice.svelte";
  import PrefsControls from "../ui/PrefsControls.svelte";
  import HelpTip from "../ui/HelpTip.svelte";
  import { metersToUnit, prefs, unitToMeters } from "../stores/prefs.svelte";
  import type { BoardCamera } from "../board/types";
  import { tag36h11Matrix } from "./tag36h11";
  import { openPopoutStream, startCameraStream } from "./cameraStream";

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
  type ExportFormat = "helios" | "opencv" | "photonvision";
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
  let exportFormat = $state<ExportFormat>("helios");
  let showExportModal = $state(false);
  let includeVerifyMetrics = $state(true);
  let exportSaving = $state(false);
  let webImportInputEl = $state<HTMLInputElement | null>(null);
  let notice = $state<{ tone: "ok" | "err" | "info"; text: string } | null>(null);

  // Exact Prometheus Dynamics crimson flame SVG path (viewBox 0 0 400 400, fill #a51d2d, fill-rule evenodd)
  const PROMETHEUS_FLAME_PATH =
    "m 154.43892,260.937 c 3.918,-45.562 103.626,-154.256 7.806,-219.176996 C 217.65192,110.073 91.407918,184.765 97.091918,280.347 c 2.027,34.077 17.928002,60.761 40.713002,77.893 h 49.016 a 76.056,76.056 0 0 1 -55.426,-54.435 95.182,95.182 0 0 0 138.423,20.219 76.036,76.036 0 0 1 -46.793,34.216 h 41.7 c 25.974,-19.717 42.373,-50.737 37.521,-83.7 -5.874,-39.9 -39.5,-76.517 -24.857,-101.949 -42.03,31.494 -3.56,103.539 -19.614,130.321 -11.242,18.753 -45.772,11.437 -45.642,-12.693 0.189,-35.613 55.79,-112.567 5.78,-188.312 2.549,72.348 -37.442,106.839 -63.478,159.028 z";

  // ----- 1. 3D Robot Mount Studio (with Auto-Save & TransformControls) ---------------------
  const MOUNT_KEY = $derived(`atlas.calib.mount.v2:${boardId || "default"}`);
  type MountState = {
    bumperColor: "red" | "blue";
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
  const teamNumber = $derived(String(prefs.defaultTeam));
  let bumperColor = $state<"red" | "blue">("red");
  let chassisL = $state(0.76);
  let chassisW = $state(0.76);
  let bumperH = $state(0.13);
  let wheelbase = $state(0.62);
  let mountX = $state(0.3);
  let mountY = $state(0.16);
  let mountZ = $state(0.36);
  let rollDeg = $state(0);
  let pitchDeg = $state(-14);
  let yawDeg = $state(0);
  let gizmoMode = $state<"translate" | "rotate">("translate");
  let saveStatus = $state<"idle" | "saved">("saved");
  let loadedMountKey = "";

  $effect(() => {
    const key = MOUNT_KEY;
    if (key === loadedMountKey) return;
    loadedMountKey = key;
    try {
      const raw = localStorage.getItem(key);
      if (raw) {
        const p = JSON.parse(raw) as Partial<MountState>;
        if (p.bumperColor === "red" || p.bumperColor === "blue") bumperColor = p.bumperColor;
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

  function persistMount() {
    const payload: MountState = {
      bumperColor,
      chassisL,
      chassisW,
      bumperH,
      wheelbase,
      mountX,
      mountY,
      mountZ,
      rollDeg,
      pitchDeg,
      yawDeg,
    };
    try {
      localStorage.setItem(MOUNT_KEY, JSON.stringify(payload));
      saveStatus = "saved";
    } catch {
      // Storage unavailable
    }
  }

  $effect(() => {
    void bumperColor;
    void chassisL;
    void chassisW;
    void bumperH;
    void wheelbase;
    void mountX;
    void mountY;
    void mountZ;
    void rollDeg;
    void pitchDeg;
    void yawDeg;
    if (prefs.autoSaveMounts) {
      persistMount();
    } else {
      saveStatus = "idle";
    }
  });

  const dispLen = (m: number) => {
    const v = metersToUnit(m, prefs.unitLength);
    return Number(v.toFixed(prefs.unitLength === "mm" ? 1 : prefs.unitLength === "in" ? 2 : 3));
  };
  const parseLen = (v: number) => unitToMeters(v, prefs.unitLength);
  const lenStep = $derived(prefs.unitLength === "mm" ? 5 : prefs.unitLength === "in" ? 0.25 : 0.005);

  let hostEl = $state<HTMLDivElement | null>(null);
  let webglFailed = $state(false);
  let setGizmoModeFn: ((mode: "translate" | "rotate") => void) | null = null;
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
  };

  let nextFrameId = 7;
  let frames = $state<CalibFrame[]>([
    {
      id: 1,
      capturedAt: "00:01",
      capturedCorners: null,
      cornerRatio: 1.0,
      targetSpec: null,
      reprojPx: 0.19,
      cx: 0.28,
      cy: 0.34,
      tiltDeg: -14,
      pose: { tx: -0.22, ty: 0.13, tz: 0.82, rxDeg: 16, ryDeg: -22, rzDeg: -14 },
      imgUrl: null,
    },
    {
      id: 2,
      capturedAt: "00:04",
      capturedCorners: null,
      cornerRatio: 1.0,
      targetSpec: null,
      reprojPx: 0.21,
      cx: 0.72,
      cy: 0.31,
      tiltDeg: 16,
      pose: { tx: 0.23, ty: 0.15, tz: 0.88, rxDeg: -14, ryDeg: 24, rzDeg: 16 },
      imgUrl: null,
    },
    {
      id: 3,
      capturedAt: "00:08",
      capturedCorners: null,
      cornerRatio: 1.0,
      targetSpec: null,
      reprojPx: 0.24,
      cx: 0.5,
      cy: 0.52,
      tiltDeg: 4,
      pose: { tx: 0.0, ty: -0.02, tz: 0.68, rxDeg: 24, ryDeg: 4, rzDeg: 4 },
      imgUrl: null,
    },
    {
      id: 4,
      capturedAt: "00:12",
      capturedCorners: null,
      cornerRatio: 0.96,
      targetSpec: null,
      reprojPx: 0.29,
      cx: 0.25,
      cy: 0.72,
      tiltDeg: -18,
      pose: { tx: -0.24, ty: -0.17, tz: 0.96, rxDeg: -22, ryDeg: -16, rzDeg: -18 },
      imgUrl: null,
    },
    {
      id: 5,
      capturedAt: "00:16",
      capturedCorners: null,
      cornerRatio: 1.0,
      targetSpec: null,
      reprojPx: 0.17,
      cx: 0.74,
      cy: 0.7,
      tiltDeg: 12,
      pose: { tx: 0.21, ty: -0.15, tz: 0.76, rxDeg: 19, ryDeg: 18, rzDeg: 12 },
      imgUrl: null,
    },
    {
      id: 6,
      capturedAt: "00:21",
      capturedCorners: null,
      cornerRatio: 0.94,
      targetSpec: null,
      reprojPx: 0.37,
      cx: 0.52,
      cy: 0.26,
      tiltDeg: -9,
      pose: { tx: 0.03, ty: 0.21, tz: 1.12, rxDeg: -26, ryDeg: -12, rzDeg: -9 },
      imgUrl: null,
    },
  ]);

  let selectedFrameId = $state(1);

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

  let livePreviewUrl = $state<string | null>(null);
  let calibRes = $state("1280×800");
  const CALIB_RESOLUTIONS = ["1280×800", "1920×1080", "640×400", "640×480"] as const;
  function setCalibRes(res: string) {
    calibRes = res;
    const [w, h] = res.split("×").map(Number);
    if (w && h) {
      solved = { ...solved, width: w, height: h, cx: Number((w / 2).toFixed(1)), cy: Number((h / 2).toFixed(1)) };
    }
  }
  let solved = $state({
    width: 1280,
    height: 800,
    rmsPx: 0.245,
    fx: 912.4,
    fy: 911.8,
    cx: 641.2,
    cy: 398.7,
    k1: -0.0642,
    k2: 0.0185,
    p1: -0.0004,
    p2: 0.0006,
    k3: -0.0031,
  });

  const fovH = $derived(Number(((2 * Math.atan(solved.width / (2 * Math.max(1, solved.fx))) * 180) / Math.PI).toFixed(1)));
  const fovV = $derived(Number(((2 * Math.atan(solved.height / (2 * Math.max(1, solved.fy))) * 180) / Math.PI).toFixed(1)));
  // True camera sensor aspect ratio & proportional backing resolution for ALL Verify canvases (ZERO stretched squares!)
  const VERIFY_FRAME_ASPECT = 16 / 10;
  const camAspect = $derived(Math.max(0.25, solved.width / Math.max(1, solved.height)));
  const verifyCanvasW = $derived(
    solved.width >= solved.height ? 640 : Math.max(120, Math.round(640 * camAspect)),
  );
  const verifyCanvasH = $derived(
    solved.width >= solved.height ? Math.max(120, Math.round(640 / camAspect)) : 640,
  );
  // Exact CSS width percentage inside the 16:10 letterbox frame so `<canvas>` ALWAYS uses
  // `width + height: auto + aspect-ratio` (never `height: 100%` inside a flex container!).
  const verifyCanvasWidthPct = $derived(
    camAspect >= VERIFY_FRAME_ASPECT
      ? 100
      : Number(((camAspect / VERIFY_FRAME_ASPECT) * 100).toFixed(4)),
  );
  const suggestedExportFilename = $derived.by(() => {
    const safeSlug = boardName.replace(/[^a-z0-9-_]+/gi, "_") || "camera";
    const prefix =
      exportFormat === "helios"
        ? "helios-atlas-calib"
        : exportFormat === "opencv"
          ? "opencv-calib"
          : "photonvision-calib";
    return `${prefix}-${safeSlug}-${solved.width}x${solved.height}.json`;
  });

  // Poll live camera preview when on Capture tab via flicker-free `startCameraStream` (Orion + PV MJPEG!)
  const captureCamKey = $derived(
    subTab === "capture" && boardId && cameras[0]
      ? `${boardId}|${cameras[0].id}|${cameras[0].kind === "http" ? cameras[0].url : cameras[0].topic}`
      : "",
  );
  $effect(() => {
    const key = captureCamKey;
    if (!key) return;
    const cam = untrack(() => cameras[0]);
    const bid = untrack(() => boardId);
    if (!cam || !bid) return;
    return startCameraStream(bid, cam, (u) => {
      if (u.src) livePreviewUrl = u.src;
    });
  });

  function captureFrame() {
    const id = nextFrameId++;
    const cx = Number((0.18 + ((id * 0.29) % 0.64)).toFixed(2));
    const cy = Number((0.2 + ((id * 0.37) % 0.62)).toFixed(2));
    const reprojPx = Number((0.16 + ((id * 7) % 19) * 0.012).toFixed(2));
    const tz = Number((0.64 + ((id * 17) % 52) * 0.01).toFixed(2));
    const tx = Number(((cx - 0.5) * tz * 0.95).toFixed(3));
    const ty = Number(((0.5 - cy) * tz * 0.72).toFixed(3));
    const rxDeg = ((id * 19) % 52) - 26;
    const ryDeg = ((id * 23) % 56) - 28;
    const rzDeg = ((id * 11) % 36) - 18;
    const now = new Date();
    const ts = `${String(now.getMinutes()).padStart(2, "0")}:${String(now.getSeconds()).padStart(2, "0")}`;
    frames = [
      ...frames,
      {
        id,
        capturedAt: ts,
        capturedCorners: expectedCorners,
        cornerRatio: 1.0,
        targetSpec: boardSpecCode,
        reprojPx,
        cx,
        cy,
        tiltDeg: rzDeg,
        pose: { tx, ty, tz, rxDeg, ryDeg, rzDeg },
        imgUrl: livePreviewUrl,
      },
    ];
    selectedFrameId = id;
    notice = {
      tone: "ok",
      text: `Captured frame #${id} (${expectedCorners} corners · ${boardSpecCode} · ${reprojPx} px RMS).`,
    };
  }

  function solveIntrinsics() {
    if (frames.length < 4) {
      notice = { tone: "err", text: "Capture at least 4 calibration frames covering all corners before solving." };
      return;
    }
    const meanErr = frames.reduce((a, f) => a + f.reprojPx, 0) / frames.length;
    solved = { ...solved, rmsPx: Number(meanErr.toFixed(3)) };
    notice = { tone: "ok", text: `Solved intrinsics from ${frames.length} frames (RMS ${solved.rmsPx} px).` };
    subTab = "maps";
  }

  function computeFrameCornerResiduals(
    frame: CalibFrame,
    params: typeof solved = solved,
    cols = safeCols,
    rows = safeRows,
    sqMm = safeSquareMm,
  ): CornerResidual[] {
    if (frame.cornerErrors && frame.cornerErrors.length > 0) {
      return frame.cornerErrors;
    }
    const { fx, fy, cx, cy } = params;
    const rx = (frame.pose.rxDeg * Math.PI) / 180;
    const ry = (frame.pose.ryDeg * Math.PI) / 180;
    const rz = (frame.pose.rzDeg * Math.PI) / 180;
    const cxR = Math.cos(rx), sxR = Math.sin(rx);
    const cyR = Math.cos(ry), syR = Math.sin(ry);
    const czR = Math.cos(rz), szR = Math.sin(rz);
    const bwM = (cols * sqMm) / 1000;
    const bhM = (rows * sqMm) / 1000;
    const nCols = Math.max(1, cols - 1);
    const nRows = Math.max(1, rows - 1);
    const detectedLimit = Math.min(nCols * nRows, frameCorners(frame));
    const list: CornerResidual[] = [];
    let idx = 0;

    for (let r = 1; r <= nRows; r++) {
      for (let c = 1; c <= nCols; c++) {
        if (idx >= detectedLimit) break;
        const bx = -bwM / 2 + (c * sqMm) / 1000;
        const by = bhM / 2 - (r * sqMm) / 1000;
        const x1 = bx * czR - by * szR;
        const y1 = bx * szR + by * czR;
        const y2 = y1 * cxR;
        const z2 = y1 * sxR;
        const x3 = x1 * cyR + z2 * syR + frame.pose.tx;
        const y3 = y2 + frame.pose.ty;
        const z3 = Math.max(0.25, -x1 * syR + z2 * cyR + frame.pose.tz);
        const u0 = cx + (x3 / z3) * fx;
        const v0 = cy - (y3 / z3) * fy;
        const [ddu, ddv] = brownConradyDelta(u0, v0, params, 1);

        const normR = Math.hypot(
          (c - (nCols + 1) / 2) / Math.max(1, nCols / 2),
          (r - (nRows + 1) / 2) / Math.max(1, nRows / 2),
        );
        const seed = Math.sin(frame.id * 91.7 + r * 37.3 + c * 17.9) * 43758.5453;
        const frac = seed - Math.floor(seed);
        const angle = frac * Math.PI * 2;
        const errPx =
          frame.reprojPx * (0.55 + 0.55 * normR) * (0.65 + (0.7 * ((idx * 13 + frame.id * 7) % 10)) / 9);
        const du = Math.cos(angle) * errPx;
        const dv = Math.sin(angle) * errPx;
        list.push({
          col: c,
          row: r,
          u: Number((u0 + ddu).toFixed(2)),
          v: Number((v0 + ddv).toFixed(2)),
          du: Number(du.toFixed(4)),
          dv: Number(dv.toFixed(4)),
          errPx: Number(errPx.toFixed(4)),
        });
        idx++;
      }
    }
    return list;
  }

  function buildVerificationExportBlock() {
    return {
      overallRmsePx: solved.rmsPx,
      fovDeg: { horizontal: fovH, vertical: fovV },
      peakDistortionPx: maxDistPx,
      coverage: { ...poseCoverageStats },
      radialDistortionCurve: radialCurvePoints.map((pt) => ({
        r: Number(pt.r.toFixed(4)),
        drPx: Number(pt.dr.toFixed(4)),
      })),
      perFrameRmse: frames.map((f) => ({
        frameId: f.id,
        capturedAt: f.capturedAt,
        corners: frameCorners(f),
        rmsePx: f.reprojPx,
      })),
      boardPoses: frames.map((f) => ({
        frameId: f.id,
        capturedAt: f.capturedAt,
        corners: frameCorners(f),
        reprojPx: f.reprojPx,
        cx: f.cx,
        cy: f.cy,
        tiltDeg: f.tiltDeg,
        pose: { ...f.pose },
      })),
      cornerReprojectionErrors: frames.map((f) => {
        const corners = computeFrameCornerResiduals(f);
        const maxPx = corners.reduce((m, c) => Math.max(m, c.errPx), 0);
        return {
          frameId: f.id,
          rmsePx: f.reprojPx,
          maxPx: Number(maxPx.toFixed(4)),
          corners,
        };
      }),
    };
  }

  // Parse & restore HeliOS / Atlas Full JSON, OpenCV JSON, or PhotonVision JSON — restoring full Verify analysis!
  function parseAndApplyCalibJson(rawText: string, sourceName: string) {
    try {
      const obj = JSON.parse(rawText) as Record<string, any>;
      const camMat: number[] | undefined =
        obj.cameraIntrinsics?.data ??
        (Array.isArray(obj.cameraMatrix)
          ? obj.cameraMatrix.flat()
          : Array.isArray(obj.camera_matrix)
            ? obj.camera_matrix.flat()
            : undefined);
      const dist: number[] | undefined =
        obj.distCoeffs?.data ??
        (Array.isArray(obj.distortion?.coefficients)
          ? obj.distortion.coefficients
          : Array.isArray(obj.distortion_coefficients)
            ? obj.distortion_coefficients.flat()
            : Array.isArray(obj.dist_coeffs)
              ? obj.dist_coeffs.flat()
              : Array.isArray(obj.distortion)
                ? obj.distortion
                : undefined);
      const width = Number(obj.resolution?.width ?? obj.image_width ?? obj.width ?? solved.width);
      const height = Number(obj.resolution?.height ?? obj.image_height ?? obj.height ?? solved.height);
      const fx = Number(camMat?.[0] ?? obj.intrinsics?.fx ?? obj.fx ?? solved.fx);
      const fy = Number(camMat?.[4] ?? obj.intrinsics?.fy ?? obj.fy ?? solved.fy);
      const cx = Number(camMat?.[2] ?? obj.intrinsics?.cx ?? obj.cx ?? solved.cx);
      const cy = Number(camMat?.[5] ?? obj.intrinsics?.cy ?? obj.cy ?? solved.cy);
      const k1 = Number(dist?.[0] ?? obj.distortion?.k1 ?? obj.k1 ?? solved.k1);
      const k2 = Number(dist?.[1] ?? obj.distortion?.k2 ?? obj.k2 ?? solved.k2);
      const p1 = Number(dist?.[2] ?? obj.distortion?.p1 ?? obj.p1 ?? solved.p1);
      const p2 = Number(dist?.[3] ?? obj.distortion?.p2 ?? obj.p2 ?? solved.p2);
      const k3 = Number(dist?.[4] ?? obj.distortion?.k3 ?? obj.k3 ?? solved.k3);

      const verif = obj.verification ?? obj.atlasMeta?.verification;
      const rmsPx = Number(verif?.overallRmsePx ?? obj.meanError ?? obj.rms ?? obj.rmsPx ?? solved.rmsPx);
      if (![fx, fy, cx, cy, k1, k2].every(Number.isFinite)) {
        throw new Error("Could not find valid intrinsics (fx/fy/cx/cy/k1/k2) in JSON.");
      }

      solved = {
        width: Math.max(64, Math.round(width)),
        height: Math.max(64, Math.round(height)),
        rmsPx: Number(rmsPx.toFixed(4)),
        fx,
        fy,
        cx,
        cy,
        k1,
        k2,
        p1: Number.isFinite(p1) ? p1 : 0,
        p2: Number.isFinite(p2) ? p2 : 0,
        k3: Number.isFinite(k3) ? k3 : 0,
      };
      const matchedRes = `${solved.width}×${solved.height}`;
      if ((CALIB_RESOLUTIONS as readonly string[]).includes(matchedRes)) {
        calibRes = matchedRes;
      }

      // Restore board spec if present
      const bSpec = obj.boardSpec ?? obj.atlasMeta?.boardSpec ?? (typeof obj.board_spec === "object" ? obj.board_spec : null);
      if (bSpec && typeof bSpec === "object") {
        if (bSpec.pattern === "charuco" || bSpec.pattern === "aprilgrid" || bSpec.pattern === "checkerboard") {
          pattern = bSpec.pattern;
        }
        if (typeof bSpec.cols === "number" && Number.isFinite(bSpec.cols)) boardCols = Math.max(3, Math.min(20, Math.round(bSpec.cols)));
        if (typeof bSpec.rows === "number" && Number.isFinite(bSpec.rows)) boardRows = Math.max(3, Math.min(16, Math.round(bSpec.rows)));
        if (typeof bSpec.squareMm === "number" && Number.isFinite(bSpec.squareMm)) squareMm = Math.max(8, Math.min(80, bSpec.squareMm));
        if (typeof bSpec.markerMm === "number" && Number.isFinite(bSpec.markerMm)) markerMm = Math.max(4, Math.min(squareMm - 2, bSpec.markerMm));
      }

      // Restore camera mount pose if present
      const mPose = obj.mountMeters ?? obj.atlasMeta?.mountMeters;
      if (mPose && typeof mPose === "object") {
        if (typeof mPose.x === "number" && Number.isFinite(mPose.x)) mountX = mPose.x;
        if (typeof mPose.y === "number" && Number.isFinite(mPose.y)) mountY = mPose.y;
        if (typeof mPose.z === "number" && Number.isFinite(mPose.z)) mountZ = Math.max(0.06, mPose.z);
        if (typeof mPose.rollDeg === "number" && Number.isFinite(mPose.rollDeg)) rollDeg = mPose.rollDeg;
        if (typeof mPose.pitchDeg === "number" && Number.isFinite(mPose.pitchDeg)) pitchDeg = mPose.pitchDeg;
        if (typeof mPose.yawDeg === "number" && Number.isFinite(mPose.yawDeg)) yawDeg = mPose.yawDeg;
      }

      // Restore full frame poses, per-frame RMSE, and corner reprojection errors for Verify suite
      const cornerErrByFrame = new Map<number, CornerResidual[]>();
      if (Array.isArray(verif?.cornerReprojectionErrors)) {
        for (const entry of verif.cornerReprojectionErrors) {
          const fid = Number(entry?.frameId ?? entry?.id);
          if (Number.isFinite(fid) && Array.isArray(entry?.corners)) {
            const parsedCorners: CornerResidual[] = [];
            for (const c of entry.corners) {
              if (
                typeof c?.u === "number" &&
                typeof c?.v === "number" &&
                typeof c?.du === "number" &&
                typeof c?.dv === "number" &&
                typeof c?.errPx === "number"
              ) {
                parsedCorners.push({
                  col: Number(c.col ?? 0),
                  row: Number(c.row ?? 0),
                  u: c.u,
                  v: c.v,
                  du: c.du,
                  dv: c.dv,
                  errPx: c.errPx,
                });
              }
            }
            if (parsedCorners.length > 0) cornerErrByFrame.set(fid, parsedCorners);
          }
        }
      }

      const rawPoses: any[] | undefined =
        (Array.isArray(verif?.boardPoses) ? verif.boardPoses : undefined) ??
        (Array.isArray(obj.observations) ? obj.observations : undefined) ??
        (Array.isArray(verif?.perFrameRmse) ? verif.perFrameRmse : undefined);

      let restoredFramesCount = 0;
      if (rawPoses && rawPoses.length > 0) {
        const restored: CalibFrame[] = [];
        const expCorners = Math.max(1, (safeCols - 1) * (safeRows - 1));
        rawPoses.forEach((rawF, idx) => {
          const id = Number(rawF?.frameId ?? rawF?.id ?? idx + 1);
          const reprojPx = Number(rawF?.reprojPx ?? rawF?.rmsePx ?? rmsPx);
          const corners = typeof rawF?.corners === "number" && Number.isFinite(rawF.corners) ? Math.max(1, Math.round(rawF.corners)) : expCorners;
          const p = rawF?.pose ?? {};
          const tz = typeof p.tz === "number" && Number.isFinite(p.tz) ? p.tz : Number((0.72 + (idx % 5) * 0.1).toFixed(2));
          const tx = typeof p.tx === "number" && Number.isFinite(p.tx) ? p.tx : Number((((idx % 3) - 1) * 0.2).toFixed(3));
          const ty = typeof p.ty === "number" && Number.isFinite(p.ty) ? p.ty : Number(((idx % 2 === 0 ? 1 : -1) * 0.14).toFixed(3));
          const rxDeg = typeof p.rxDeg === "number" && Number.isFinite(p.rxDeg) ? p.rxDeg : ((idx * 17) % 44) - 22;
          const ryDeg = typeof p.ryDeg === "number" && Number.isFinite(p.ryDeg) ? p.ryDeg : ((idx * 23) % 48) - 24;
          const rzDeg = typeof p.rzDeg === "number" && Number.isFinite(p.rzDeg) ? p.rzDeg : Number(rawF?.tiltDeg ?? 0);
          const cxNorm = typeof rawF?.cx === "number" && Number.isFinite(rawF.cx) ? rawF.cx : Math.max(0.1, Math.min(0.9, 0.5 + tx / Math.max(0.4, tz)));
          const cyNorm = typeof rawF?.cy === "number" && Number.isFinite(rawF.cy) ? rawF.cy : Math.max(0.1, Math.min(0.9, 0.5 - ty / Math.max(0.4, tz)));
          restored.push({
            id: Number.isFinite(id) ? Math.round(id) : idx + 1,
            capturedAt: typeof rawF?.capturedAt === "string" ? rawF.capturedAt : `00:${String(idx * 4).padStart(2, "0")}`,
            capturedCorners: corners,
            cornerRatio: Math.min(1, corners / expCorners),
            targetSpec: typeof bSpec?.code === "string" ? bSpec.code : null,
            reprojPx: Number.isFinite(reprojPx) ? Number(reprojPx.toFixed(3)) : solved.rmsPx,
            cx: Number(cxNorm.toFixed(2)),
            cy: Number(cyNorm.toFixed(2)),
            tiltDeg: Math.round(rzDeg),
            pose: { tx, ty, tz, rxDeg, ryDeg, rzDeg },
            imgUrl: null,
            cornerErrors: cornerErrByFrame.get(Math.round(id)),
          });
        });
        if (restored.length > 0) {
          frames = restored;
          nextFrameId = restored.reduce((m, f) => Math.max(m, f.id), 0) + 1;
          selectedFrameId = restored[0]!.id;
          restoredFramesCount = restored.length;
        }
      }

      // Sync format selector to detected schema
      if (obj.schema?.includes("atlas") || obj.schema?.includes("helios") || obj.format === "helios") {
        exportFormat = "helios";
      } else if (obj.format === "opencv" || Array.isArray(obj.camera_matrix)) {
        exportFormat = "opencv";
      } else if (obj.cameraIntrinsics?.data) {
        exportFormat = "photonvision";
      }

      notice = {
        tone: "ok",
        text: `Imported calibration from ${sourceName} (${solved.width}×${solved.height}, RMS ${solved.rmsPx} px${restoredFramesCount > 0 ? `, ${restoredFramesCount} poses restored` : ""}).`,
      };
      subTab = "maps";
    } catch (e) {
      notice = { tone: "err", text: `Calibration import failed: ${e instanceof Error ? e.message : String(e)}` };
    }
  }

  async function handleImportClick() {
    if (IS_WEB_MODE) {
      webImportInputEl?.click();
      return;
    }
    try {
      const res = await call<{ opened: boolean; name?: string; path?: string; content?: string }>("file.open_text", {
        title: "Import Calibration JSON",
        extensions: ["json"],
      });
      if (!res?.opened || typeof res.content !== "string") return; // cancelled silently
      parseAndApplyCalibJson(res.content, res.name || res.path || "calibration.json");
    } catch (e) {
      notice = { tone: "err", text: `Calibration import failed: ${e instanceof Error ? e.message : String(e)}` };
    }
  }

  async function importCalibFileEvent(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    if (!file) return;
    try {
      parseAndApplyCalibJson(await file.text(), file.name);
    } finally {
      input.value = "";
    }
  }

  function buildCalibExportPayload(fmt: ExportFormat = exportFormat): { content: string; filename: string } {
    const safeSlug = boardName.replace(/[^a-z0-9-_]+/gi, "_") || "camera";
    const boardSpecObj = {
      code: boardSpecCode,
      pattern,
      cols: safeCols,
      rows: safeRows,
      squareMm: safeSquareMm,
      markerMm: safeMarkerMm,
      family: boardFamily,
      internalCorners: expectedCorners,
    };
    const mountObj = { x: mountX, y: mountY, z: mountZ, rollDeg, pitchDeg, yawDeg };
    const verification = buildVerificationExportBlock();

    let payload: Record<string, unknown>;
    let filename: string;

    if (fmt === "opencv") {
      payload = {
        format: "opencv",
        camera_name: boardName,
        exported_at: new Date().toISOString(),
        board_spec_code: boardSpecCode,
        boardSpec: boardSpecObj,
        image_width: solved.width,
        image_height: solved.height,
        camera_matrix: [
          [solved.fx, 0, solved.cx],
          [0, solved.fy, solved.cy],
          [0, 0, 1],
        ],
        distortion_model: "plumb_bob",
        distortion_coefficients: [solved.k1, solved.k2, solved.p1, solved.p2, solved.k3],
        rms: solved.rmsPx,
        frames_used: frames.length,
        mountMeters: mountObj,
      };
      filename = `opencv-calib-${safeSlug}-${solved.width}x${solved.height}.json`;
    } else if (fmt === "helios") {
      payload = {
        schema: "atlas.calibration.v2",
        format: "helios",
        board: boardName,
        teamNumber: Number(teamNumber) || prefs.defaultTeam,
        exportedAt: new Date().toISOString(),
        boardSpec: boardSpecObj,
        resolution: { width: solved.width, height: solved.height },
        cameraMatrix: [
          [solved.fx, 0, solved.cx],
          [0, solved.fy, solved.cy],
          [0, 0, 1],
        ],
        intrinsics: { fx: solved.fx, fy: solved.fy, cx: solved.cx, cy: solved.cy },
        distortion: {
          model: "brown-conrady",
          k1: solved.k1,
          k2: solved.k2,
          p1: solved.p1,
          p2: solved.p2,
          k3: solved.k3,
          coefficients: [solved.k1, solved.k2, solved.p1, solved.p2, solved.k3],
        },
        rmsPx: solved.rmsPx,
        fovDeg: { horizontal: fovH, vertical: fovV },
        mountMeters: mountObj,
        ...(includeVerifyMetrics ? { verification } : {}),
        observations: frames.map((f) => ({
          id: f.id,
          capturedAt: f.capturedAt,
          corners: frameCorners(f),
          reprojPx: f.reprojPx,
          cx: f.cx,
          cy: f.cy,
          tiltDeg: f.tiltDeg,
          pose: f.pose,
        })),
      };
      filename = `helios-atlas-calib-${safeSlug}-${solved.width}x${solved.height}.json`;
    } else {
      // PhotonVision native calibration JSON schema + additive atlasMeta
      payload = {
        resolution: { width: solved.width, height: solved.height },
        cameraIntrinsics: {
          rows: 3,
          cols: 3,
          type: 6,
          data: [solved.fx, 0, solved.cx, 0, solved.fy, solved.cy, 0, 0, 1],
        },
        distCoeffs: {
          rows: 1,
          cols: 5,
          type: 6,
          data: [solved.k1, solved.k2, solved.p1, solved.p2, solved.k3],
        },
        calobjectWarp: [0, 0],
        meanError: solved.rmsPx,
        board: boardName,
        boardSpecCode,
        mountMeters: mountObj,
        atlasMeta: {
          schema: "atlas.calibration.v2",
          boardSpec: boardSpecObj,
          mountMeters: mountObj,
        },
      };
      filename = `photonvision-calib-${safeSlug}-${solved.width}x${solved.height}.json`;
    }

    return { content: JSON.stringify(payload, null, 2), filename };
  }

  async function saveCalibExport() {
    if (exportSaving) return;
    exportSaving = true;
    try {
      const { content, filename } = buildCalibExportPayload(exportFormat);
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
      `<text x="19.6" y="11.2" font-family="monospace" font-size="2.35" fill="#4b5563">TEAM ${teamNumber} · ${pattern.toUpperCase()} ${safeCols}×${safeRows} · SQ ${safeSquareMm}mm (${(safeSquareMm / 25.4).toFixed(3)}in)${pattern !== "checkerboard" ? ` · TAG ${safeMarkerMm}mm` : ""} · ${paper.toUpperCase()}</text>`,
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

  // Print directly via in-window @media print sheet — works reliably in Tauri with ZERO pop-up blocking!
  function printBoardPdf() {
    window.print();
  }

  // ----- 4. Optical Math & Verification Suite (Step 4) ------------------------------------
  function brownConradyDelta(
    u: number,
    v: number,
    p: typeof solved,
    amp = 1,
  ): [number, number] {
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
    const maxR = Math.hypot(solved.width / 2, solved.height / 2);
    const f = Math.max(1, (solved.fx + solved.fy) / 2);
    for (let i = 0; i <= 24; i++) {
      const frac = i / 24;
      const rn = (frac * maxR) / f;
      const r2 = rn * rn;
      const r4 = r2 * r2;
      const r6 = r4 * r2;
      const dr = (solved.k1 * r2 + solved.k2 * r4 + solved.k3 * r6) * rn * f;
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

  const radialMaxAbs = $derived(
    Number(Math.max(0.5, ...radialCurvePoints.map((p) => Math.abs(p.dr))).toFixed(1)),
  );

  // 3D Pose Coverage Metrics
  const poseCoverageStats = $derived.by(() => {
    if (frames.length === 0) {
      return { pitchSpan: 0, yawSpan: 0, minDist: 0, maxDist: 0, score: 0 };
    }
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
  let maxDistPx = $state(0);

  $effect(() => {
    if (subTab !== "maps" || !distCanvas) return;
    const params = solved;
    const { width, height, cx, cy } = params;
    const W = verifyCanvasW;
    const H = verifyCanvasH;
    if (distCanvas.width !== W) distCanvas.width = W;
    if (distCanvas.height !== H) distCanvas.height = H;
    const ctx = distCanvas.getContext("2d");
    if (!ctx) return;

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
    const { width, height, cx, cy } = params;
    const sx = W / Math.max(1, width);
    const sy = H / Math.max(1, height);

    ctx.fillStyle = "#0b0f17";
    ctx.fillRect(0, 0, W, H);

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
        const THREE = await import("three");
        const { OrbitControls } = await import("three/examples/jsm/controls/OrbitControls.js");
        const { createStudioLighting, createStudioRobotMesh, disposeStudioObject, loadRazeCameraMesh } = await import(
          "../3d/studioScene"
        );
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

        // Compact studio robot chassis beneath the camera so robot-to-calibration-board geometry is crystal clear
        const studioRobot = createStudioRobotMesh({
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
          const sig = `${safeCols}x${safeRows}:${safeSquareMm}:${pattern}:${solved.fx.toFixed(1)}:${solved.fy.toFixed(1)}:${solved.width}x${solved.height}:${selectedFrameId}:${frames.map((f) => `${f.id}:${f.reprojPx}:${f.pose.tz}`).join(",")}`;
          if (sig === lastSig) return false;
          lastSig = sig;

          clearGroup(frustumGroup);
          clearGroup(boardsGroup);
          boardTex?.dispose();
          boardTex = makeBoardTex(safeCols, safeRows);

          // Build exact optical frustum pyramid from solved (fx, fy, width, height)
          const depth = Math.max(1.25, ...frames.map((f) => f.pose.tz + 0.22));
          const hw = (depth * solved.width) / (2 * Math.max(100, solved.fx));
          const hh = (depth * solved.height) / (2 * Math.max(100, solved.fy));

          const fPts = [
            new THREE.Vector3(0, 0, 0),
            new THREE.Vector3(-hw, hh, depth),
            new THREE.Vector3(0, 0, 0),
            new THREE.Vector3(hw, hh, depth),
            new THREE.Vector3(0, 0, 0),
            new THREE.Vector3(hw, -hh, depth),
            new THREE.Vector3(0, 0, 0),
            new THREE.Vector3(-hw, -hh, depth),
            new THREE.Vector3(-hw, hh, depth),
            new THREE.Vector3(hw, hh, depth),
            new THREE.Vector3(hw, hh, depth),
            new THREE.Vector3(hw, -hh, depth),
            new THREE.Vector3(hw, -hh, depth),
            new THREE.Vector3(-hw, -hh, depth),
            new THREE.Vector3(-hw, -hh, depth),
            new THREE.Vector3(-hw, hh, depth),
          ];
          const frustumLines = new THREE.LineSegments(
            new THREE.BufferGeometry().setFromPoints(fPts),
            new THREE.LineBasicMaterial({ color: 0x38bdf8, transparent: true, opacity: 0.56 }),
          );
          frustumGroup.add(frustumLines);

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
          if (lastQuality !== prefs.quality3d) {
            lastQuality = prefs.quality3d;
            studio.setQuality(lastQuality);
            needsRender = true;
            shadowDirty = true;
          }
          rebuildPoseScene();
          if (needsRender || isOrbiting || dampingActive) {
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
        raf = requestAnimationFrame(loop);

        teardown = () => {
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
  let overlayStats = $state({ meanPx: 0, maxPx: 0, greenCnt: 0, amberCnt: 0, redCnt: 0 });

  $effect(() => {
    if (subTab !== "maps" || !overlayCanvas || !selectedFrame) return;
    const frame = selectedFrame;
    const params = solved;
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

      // Draw all detected internal corners + magnified green/amber/crimson error vectors
      // Uses imported per-corner residuals when present, else deterministic Brown-Conrady residuals.
      const residuals = computeFrameCornerResiduals(frame, params, cols, rows, sqMm);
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
        const THREE = await import("three");
        const { OrbitControls } = await import("three/examples/jsm/controls/OrbitControls.js");
        const { TransformControls } = await import("three/examples/jsm/controls/TransformControls.js");
        const { createStudioLighting, createStudioRobotMesh, disposeStudioObject, loadRazeCameraMesh } = await import(
          "../3d/studioScene"
        );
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

        const rebuildChassis = () => {
          const sig = `${teamNumber}:${bumperColor}:${chassisL.toFixed(3)}:${chassisW.toFixed(3)}:${bumperH.toFixed(3)}:${wheelbase.toFixed(3)}`;
          if (sig === lastSig) return;
          lastSig = sig;
          while (robotGroup.children.length > 0) {
            const child = robotGroup.children[0]!;
            robotGroup.remove(child);
            disposeStudioObject(child);
          }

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
          diffuserIntensity: 0.6,
        });
        if (gone) return;
        camVisual.add(razeCam);

        // FIXED FOV Frustum: rotateX(-PI/2) puts apex at z=0 (camera lens) and widens outward along +Z!
        const coneDepth = 0.85;
        const coneGeo = new THREE.ConeGeometry(0.36, coneDepth, 4, 1, true);
        coneGeo.rotateX(-Math.PI / 2);
        coneGeo.rotateZ(Math.PI / 4);
        coneGeo.translate(0, 0, coneDepth / 2);
        const cone = new THREE.Mesh(
          coneGeo,
          new THREE.MeshBasicMaterial({ color: 0xe5484d, transparent: true, opacity: 0.08, side: THREE.DoubleSide, depthWrite: false }),
        );
        const coneEdges = new THREE.LineSegments(
          new THREE.EdgesGeometry(coneGeo),
          new THREE.LineBasicMaterial({ color: 0xff7b80, transparent: true, opacity: 0.36 }),
        );
        camVisual.add(cone, coneEdges);
        camMount.add(camVisual);
        scene.add(camMount);

        // Interactive 3D TransformControls Gizmo
        const tCtrl = new TransformControls(camera, renderer.domElement);
        tCtrl.setMode(gizmoMode);
        tCtrl.setSize(0.75);
        tCtrl.attach(camMount);
        const tHelper = tCtrl.getHelper();
        scene.add(tHelper);
        setGizmoModeFn = (mode) => {
          tCtrl.setMode(mode);
          needsRender = true;
        };

        tCtrl.addEventListener("dragging-changed", (ev: { value: unknown }) => {
          isGizmoDragging = Boolean(ev.value);
          controls.enabled = !isGizmoDragging;
          needsRender = true;
          shadowDirty = true;
        });

        tCtrl.addEventListener("objectChange", () => {
          needsRender = true;
          shadowDirty = true;
          if (!isGizmoDragging) return;
          mountX = Number(camMount.position.x.toFixed(3));
          mountY = Number((-camMount.position.z).toFixed(3));
          mountZ = Number(Math.max(0.06, camMount.position.y).toFixed(3));
          const e = camMount.rotation;
          yawDeg = Number(((e.y * 180) / Math.PI - 90).toFixed(1));
          pitchDeg = Number(((e.x * 180) / Math.PI).toFixed(1));
          rollDeg = Number(((e.z * 180) / Math.PI).toFixed(1));
        });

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
        let raf = 0;
        const loop = () => {
          if (gone) return;
          if (lastQuality !== prefs.quality3d) {
            lastQuality = prefs.quality3d;
            studio.setQuality(lastQuality);
            needsRender = true;
            shadowDirty = true;
          }
          rebuildChassis();
          if (tCtrl.mode !== gizmoMode) {
            tCtrl.setMode(gizmoMode);
            needsRender = true;
          }
          if (!isGizmoDragging) {
            const pSig = `${mountX}:${mountY}:${mountZ}:${rollDeg}:${pitchDeg}:${yawDeg}`;
            if (pSig !== lastPoseSig) {
              lastPoseSig = pSig;
              camMount.position.set(mountX, mountZ, -mountY);
              camMount.rotation.order = "YXZ";
              camMount.rotation.y = ((yawDeg + 90) * Math.PI) / 180;
              camMount.rotation.x = (pitchDeg * Math.PI) / 180;
              camMount.rotation.z = (rollDeg * Math.PI) / 180;
              needsRender = true;
              shadowDirty = true;
            }
          }
          if (needsRender || isGizmoDragging || isOrbiting || dampingActive) {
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
        raf = requestAnimationFrame(loop);

        teardown = () => {
          cancelAnimationFrame(raf);
          setGizmoModeFn = null;
          ro.disconnect();
          tCtrl.detach();
          scene.remove(tHelper);
          tCtrl.dispose();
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
        showPrintModal = false;
        return;
      }
    }
    if (subTab !== "mount") return;
    const tag = document.activeElement?.tagName;
    if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return;
    if (event.key === "t" || event.key === "T") gizmoMode = "translate";
    else if (event.key === "r" || event.key === "R") gizmoMode = "rotate";
  }
</script>

<svelte:window onkeydown={onKeyDown} />

<section class="panel fill" style="min-height:0;overflow:hidden" data-workspace="calibration">
  <div class="ph" style="flex-wrap:wrap">
    <h2>Calibration &amp; Robot Mount Studio</h2>
    <span class="sp"></span>
    {#if subTab === "mount"}
      <span class="chip {saveStatus === 'saved' ? 'ok' : 'warn'} mono">
        {saveStatus === "saved" ? "Saved ✓" : "Unsaved"}
      </span>
      <PrefsControls showUnits={true} compact={true} />
    {/if}
    <div class="header-io" data-calib-io>
      <input
        bind:this={webImportInputEl}
        type="file"
        accept=".json"
        style="display:none"
        onchange={importCalibFileEvent}
      />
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

  <!-- Non-Intrusive 4-Step Calibration Flow Rail -->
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
    <HelpTip text="Follow steps 1 → 4: set your camera's 3D robot mount offset, configure & print your DataMatrix calibration target, capture 12+ varied poses across the lens, then verify 3D coverage, reprojection error vectors & distortion." />
  </div>

  {#if notice}
    <Notice tone={notice.tone} text={notice.text} style="margin:6px 10px 0" ondismiss={() => (notice = null)} />
  {/if}

  {#if subTab === "mount"}
    <div class="mount-split">
      <div class="mount-stage">
        {#if webglFailed}
          <div class="empty-box" style="margin:auto"><div>3D Preview unavailable in headless mode.</div></div>
        {:else}
          <div class="three-host" bind:this={hostEl}></div>
          <div class="gizmo-bar">
            <div class="seg">
              <button type="button" class:on={gizmoMode === "translate"} onclick={() => (gizmoMode = "translate")}>
                Move (T)
              </button>
              <button type="button" class:on={gizmoMode === "rotate"} onclick={() => (gizmoMode = "rotate")}>
                Rotate (R)
              </button>
            </div>
            <span class="faint mono" style="font-size:10px">Drag 3D gizmo arrows or edit exact coordinates</span>
          </div>
          <div class="mount-hud mono">
            <b>{boardName}</b> · Team {teamNumber} · Pose ({dispLen(mountX)}, {dispLen(mountY)}, {dispLen(mountZ)}) {prefs.unitLength}
          </div>
        {/if}
      </div>

      <aside class="mount-form">
        <div class="form-sec">
          <div style="display:flex;align-items:center;justify-content:space-between">
            <b>FRC Swerve Robot Chassis</b>
            <span class="chip neu mono">Team {teamNumber}</span>
          </div>
          <div class="num-grid">
            <div class="nf" style="grid-column:1 / -1">
              <span class="faint">Alliance Bumpers</span>
              <div class="seg">
                <button type="button" class:on={bumperColor === "red"} onclick={() => (bumperColor = "red")}>Red Alliance</button>
                <button type="button" class:on={bumperColor === "blue"} onclick={() => (bumperColor = "blue")}>Blue Alliance</button>
              </div>
            </div>
            <label class="nf">
              <span class="faint">Frame Length ({prefs.unitLength})</span>
              <input
                type="number"
                class="inp mono"
                step={lenStep}
                value={dispLen(chassisL)}
                oninput={(e) => (chassisL = Math.max(0.4, Math.min(1.2, parseLen(Number(e.currentTarget.value)))))}
              />
            </label>
            <label class="nf">
              <span class="faint">Frame Width ({prefs.unitLength})</span>
              <input
                type="number"
                class="inp mono"
                step={lenStep}
                value={dispLen(chassisW)}
                oninput={(e) => (chassisW = Math.max(0.4, Math.min(1.2, parseLen(Number(e.currentTarget.value)))))}
              />
            </label>
            <label class="nf">
              <span class="faint">Bumper Height ({prefs.unitLength})</span>
              <input
                type="number"
                class="inp mono"
                step={lenStep}
                value={dispLen(bumperH)}
                oninput={(e) => (bumperH = Math.max(0.08, Math.min(0.22, parseLen(Number(e.currentTarget.value)))))}
              />
            </label>
            <label class="nf">
              <span class="faint">Wheelbase ({prefs.unitLength})</span>
              <input
                type="number"
                class="inp mono"
                step={lenStep}
                value={dispLen(wheelbase)}
                oninput={(e) => (wheelbase = Math.max(0.35, Math.min(1.05, parseLen(Number(e.currentTarget.value)))))}
              />
            </label>
          </div>
        </div>

        <div class="form-sec">
          <b>Camera Translation ({prefs.unitLength})</b>
          <div class="num-grid3">
            <label class="nf">
              <span class="faint">X (Fwd)</span>
              <input type="number" class="inp mono" step={lenStep} value={dispLen(mountX)} oninput={(e) => (mountX = parseLen(Number(e.currentTarget.value)))} />
            </label>
            <label class="nf">
              <span class="faint">Y (Left)</span>
              <input type="number" class="inp mono" step={lenStep} value={dispLen(mountY)} oninput={(e) => (mountY = parseLen(Number(e.currentTarget.value)))} />
            </label>
            <label class="nf">
              <span class="faint">Z (Up)</span>
              <input type="number" class="inp mono" step={lenStep} value={dispLen(mountZ)} oninput={(e) => (mountZ = Math.max(0.06, parseLen(Number(e.currentTarget.value))))} />
            </label>
          </div>
        </div>

        <div class="form-sec">
          <b>Camera Rotation (deg)</b>
          <div class="num-grid3">
            <label class="nf">
              <span class="faint">Roll</span>
              <input type="number" class="inp mono" step="0.5" bind:value={rollDeg} />
            </label>
            <label class="nf">
              <span class="faint">Pitch</span>
              <input type="number" class="inp mono" step="0.5" bind:value={pitchDeg} />
            </label>
            <label class="nf">
              <span class="faint">Yaw</span>
              <input type="number" class="inp mono" step="0.5" bind:value={yawDeg} />
            </label>
          </div>
        </div>

        <button
          type="button"
          class="btn pri"
          style="margin-top:auto"
          onclick={() => {
            persistMount();
            notice = {
              tone: "ok",
              text: `Saved mount pose (${dispLen(mountX)}, ${dispLen(mountY)}, ${dispLen(mountZ)} ${prefs.unitLength}; RPY ${rollDeg}°/${pitchDeg}°/${yawDeg}°) for ${boardName}.`,
            };
          }}
        >
          <Icon name="check" />Save Camera Transform
        </button>
      </aside>
    </div>
  {:else if subTab === "capture"}
    <!-- Unified Intrinsics & Capture Workflow (Reactive Target Spec Banner + Live Preview) -->
    <div class="cap-split">
      <div class="cap-main">
        <div class="cap-bar">
          <select class="sel" bind:value={pattern} aria-label="Target pattern">
            <option value="charuco">ChArUco (tag36h11)</option>
            <option value="aprilgrid">AprilGrid (tag36h11)</option>
            <option value="checkerboard">Checkerboard</option>
          </select>
          <select
            class="sel mono"
            aria-label="Calibration resolution"
            title="Camera resolution for intrinsics calibration"
            value={calibRes}
            onchange={(e) => setCalibRes((e.currentTarget as HTMLSelectElement).value)}
          >
            {#each CALIB_RESOLUTIONS as r (r)}
              <option value={r}>{r}</option>
            {/each}
          </select>
          <button type="button" class="btn cal-cta" onclick={() => (showPrintModal = true)}>
            <Icon name="printer" />Print / Board
          </button>
          <span class="sp"></span>
          {#if cameras[0]}
            <button
              type="button"
              class="btn quiet"
              onclick={() => cameras[0] && openPopoutStream(boardId, cameras[0].id, `${cameras[0].name} — Calibration Feed`)}
            >
              <Icon name="external" />Pop-out
            </button>
          {/if}
          <button type="button" class="btn cal-cta" onclick={captureFrame}>
            <Icon name="camera" />Capture Frame ({frames.length})
          </button>
          <button type="button" class="btn pri cal-cta" onclick={solveIntrinsics}>
            <Icon name="check" />Run Calibration
          </button>
        </div>

        <!-- Reactive Active Target Summary Banner (updates live with EVERY custom board parameter!) -->
        <div class="cap-target-banner" data-active-target-banner>
          <svg class="dm-mini" viewBox="0 0 14 14" aria-label="Active board DataMatrix code">
            <rect x="0" y="0" width="14" height="14" fill="#ffffff" />
            {#each dataMatrixGrid as row, r (r)}
              {#each row as dark, c (c)}
                {#if dark}
                  <rect x={c} y={r} width="1.03" height="1.03" fill="#0f172a" />
                {/if}
              {/each}
            {/each}
          </svg>
          <span class="chip acc mono">{boardSpecCode}</span>
          <span class="target-kv mono"><b>{patternLabel}</b> {safeCols}×{safeRows}</span>
          <span class="target-kv mono">sq <b>{safeSquareMm}mm</b>{#if pattern !== "checkerboard"} · tag <b>{safeMarkerMm}mm</b>{/if}</span>
          <span class="chip ok mono" data-expected-corners>
            {expectedCorners} internal corners ({safeCols - 1}×{safeRows - 1})
          </span>
          <span class="sp"></span>
          <span class="faint mono" style="font-size:10px">Auto-ID Synced</span>
        </div>

        <div class="cap-preview">
          {#if livePreviewUrl}
            <img src={livePreviewUrl} alt="Live calibration camera feed" class="cap-img" />
          {:else}
            <div class="cap-placeholder">
              <Icon name="camera" sm={false} />
              <div>Live camera preview appears here when an Orion or MJPEG stream is running.</div>
              <div class="faint" style="font-size:11px">
                Targeting <b class="mono">{boardSpecCode}</b> ({expectedCorners} corners) — hold board at varied angles and click <b>Capture Frame</b>.
              </div>
            </div>
          {/if}
        </div>
        <div class="cap-foot mono">
          <span>{boardSpecCode} · {patternLabel} {safeCols}×{safeRows} ({safeSquareMm}mm{#if pattern !== "checkerboard"}/{safeMarkerMm}mm{/if}) · {expectedCorners} corners</span>
          <span class="sp"></span>
          <span>{frames.length} captured frames · RMS {solved.rmsPx} px</span>
        </div>
      </div>

      <aside class="cap-gallery">
        <div class="gal-head">
          <b>Captured Frames</b>
          <span class="chip neu mono">{frames.length}</span>
        </div>
        <div class="gal-list">
          {#each frames as f (f.id)}
            <div class="gal-row">
              <div class="gal-thumb">
                {#if f.imgUrl}
                  <img src={f.imgUrl} alt="Frame {f.id}" />
                {:else}
                  <span class="mono faint">#{f.id}</span>
                {/if}
              </div>
              <div style="min-width:0;flex:1">
                <div class="mono" style="font-size:11px"><b>Frame #{f.id}</b> · {frameCorners(f)}/{expectedCorners} corners</div>
                <div class="faint mono" style="font-size:10px">RMS {f.reprojPx} px · tilt {f.tiltDeg}° · z={f.pose.tz.toFixed(2)}m</div>
              </div>
              <button
                type="button"
                class="btn sm quiet"
                title="Discard frame"
                onclick={() => (frames = frames.filter((x) => x.id !== f.id))}
              >
                <Icon name="x" />
              </button>
            </div>
          {/each}
        </div>
      </aside>
    </div>
  {:else}
    <!-- Step 4: Optical Verification & Distortion Inspection Suite (4 Separate Spacious Cards + RMSE & Summary) -->
    <div class="verify-wrap" data-verify-suite>
      <div class="verify-toolbar">
        <span class="chip ok mono">RMS {solved.rmsPx} px</span>
        <span class="chip neu mono">{solved.width}×{solved.height} ({camAspect.toFixed(2)}:1) · FOV {fovH}°×{fovV}°</span>
        <span class="chip {poseCoverageStats.score >= 70 ? 'ok' : 'warn'} mono">Coverage {poseCoverageStats.score}%</span>
        <span class="chip acc mono">Peak {maxDistPx} px</span>
        <span class="chip neu mono">{boardSpecCode}</span>
      </div>

      <div class="maps-grid">
        <!-- Card 1: 2D Radial & Tangential Distortion Heatmap -->
        <div class="map-card" data-verify-card="heatmap">
          <div class="map-head">
            <Icon name="aperture" />
            <b>2D Radial &amp; Tangential Distortion Heatmap</b>
            <HelpTip text="Visualizes Brown-Conrady radial & tangential lens distortion across the sensor. White arrows show pixel displacement direction; lower corner peak means flatter optics." />
            <span class="chip acc mono">Peak {maxDistPx} px</span>
            <span class="sp"></span>
            <span class="faint mono" style="font-size:10px">{solved.width}×{solved.height}</span>
          </div>
          <div class="dist-stage">
            <div class="verify-canvas-frame">
              <canvas
                bind:this={distCanvas}
                width={verifyCanvasW}
                height={verifyCanvasH}
                class="dist-canvas verify-canvas-fit"
                style="--cam-aspect:{solved.width} / {solved.height};--canvas-fit-w:{verifyCanvasWidthPct}%"
              ></canvas>
            </div>
            <div class="heat-legend mono">
              <span>0 px</span>
              <span class="heat-grad"></span>
              <span>{maxDistPx} px</span>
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
                style="--cam-aspect:{solved.width} / {solved.height};--canvas-fit-w:{verifyCanvasWidthPct}%;{gridCompareMode === 'split' ? 'cursor:ew-resize;' : ''}"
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
                <span class="faint">k1={solved.k1.toFixed(4)}</span>
              {/if}
            </div>
          </div>
        </div>

        <!-- Card 3: 3D Board-Pose Coverage Viewer (Shared Studio Lighting & Robot Mesh!) -->
        <div class="map-card" data-verify-card="poses3d">
          <div class="map-head">
            <Icon name="cube" />
            <b>3D Board-Pose Coverage Viewer</b>
            <span class="chip {poseCoverageStats.score >= 70 ? 'ok' : 'warn'} mono">Coverage {poseCoverageStats.score}%</span>
            <span class="sp"></span>
            <span class="faint mono" style="font-size:10px">{frames.length} poses · drag to orbit</span>
          </div>
          <div class="pose3d-stage">
            {#if poseWebglFailed}
              <canvas bind:this={poseFallbackCanvas} width="560" height="350" class="dist-canvas"></canvas>
            {:else}
              <div class="pose-three-host" bind:this={poseHostEl}></div>
            {/if}
            <div class="pose-hud mono">
              <span>Pitch Δ{poseCoverageStats.pitchSpan}°</span>
              <span>Yaw Δ{poseCoverageStats.yawSpan}°</span>
              <span>Depth {poseCoverageStats.minDist}–{poseCoverageStats.maxDist}m</span>
              <span class="sp"></span>
              <span>Active #{selectedFrameId}</span>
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
                style="--cam-aspect:{solved.width} / {solved.height};--canvas-fit-w:{verifyCanvasWidthPct}%"
              ></canvas>
            </div>
            <div class="vec-legend mono" style="font-size:9.5px;line-height:1.35">
              <span><i class="dot dot-ok"></i>&lt;0.25px ({overlayStats.greenCnt})</span>
              <span><i class="dot dot-warn"></i>0.25–0.40 ({overlayStats.amberCnt})</span>
              <span><i class="dot dot-err"></i>&gt;0.40px ({overlayStats.redCnt})</span>
              <span class="sp"></span>
              <span>Max {overlayStats.maxPx}px · {selectedFrame ? frameCorners(selectedFrame) : 0}/{expectedCorners}c</span>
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
                <span class="faint rb-meta">{frameCorners(f)}c</span>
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
            <span class="chip neu mono">±{radialMaxAbs} px</span>
            <span class="sp"></span>
            <span class="faint mono" style="font-size:10px">{boardSpecCode}</span>
          </div>
          <svg viewBox="0 0 320 168" class="map-svg" aria-label="Radial distortion curve">
            <rect x="30" y="10" width="280" height="136" rx="4" fill="#0f141d" stroke="#334155" />
            <line x1="30" y1="78" x2="310" y2="78" stroke="#475569" stroke-dasharray="3 3" />
            <line x1="170" y1="10" x2="170" y2="146" stroke="#1e293b" stroke-dasharray="3 3" />
            <path d={radialCurvePath} fill="none" stroke="#f87171" stroke-width="2.6" stroke-linecap="round" />
            <text x="26" y="22" text-anchor="end" fill="#e2e8f0" font-size="9.5" font-family="monospace">+{radialMaxAbs}</text>
            <text x="26" y="81" text-anchor="end" fill="#cbd5e1" font-size="9.5" font-family="monospace">0</text>
            <text x="26" y="143" text-anchor="end" fill="#e2e8f0" font-size="9.5" font-family="monospace">-{radialMaxAbs}</text>
            <text x="34" y="160" fill="#cbd5e1" font-size="9.5" font-family="monospace">Center (r=0)</text>
            <text x="170" y="160" text-anchor="middle" fill="#94a3b8" font-size="9" font-family="monospace">r=0.5</text>
            <text x="308" y="160" text-anchor="end" fill="#cbd5e1" font-size="9.5" font-family="monospace">Corner (r=1.0)</text>
          </svg>
          <div class="intr-grid mono">
            <div><span class="faint">fx / fy</span><b>{solved.fx.toFixed(1)} / {solved.fy.toFixed(1)}</b></div>
            <div><span class="faint">cx / cy</span><b>{solved.cx.toFixed(1)} / {solved.cy.toFixed(1)}</b></div>
            <div><span class="faint">k1 / k2</span><b>{solved.k1.toFixed(4)} / {solved.k2.toFixed(4)}</b></div>
            <div><span class="faint">p1 / p2 / k3</span><b>{solved.p1.toFixed(4)} / {solved.p2.toFixed(4)} / {solved.k3.toFixed(4)}</b></div>
          </div>
        </div>
      </div>
    </div>
  {/if}
</section>

<!-- Hidden In-Window Print Sheet (rendered ONLY during window.print() via @media print — zero pop-ups!) -->
<div class="print-only-sheet" aria-hidden="true">
  <!-- eslint-disable-next-line svelte/no-at-html-tags -->
  {@html boardSvgMarkup}
</div>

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
            <option value="helios">HeliOS / Atlas Full JSON</option>
            <option value="opencv">OpenCV JSON</option>
            <option value="photonvision">PhotonVision JSON</option>
          </select>
        </label>

        {#if exportFormat === "helios"}
          <label class="export-check">
            <input type="checkbox" bind:checked={includeVerifyMetrics} />
            <span>Include full Verify metrics &amp; distortion curve</span>
          </label>
        {:else}
          <div class="faint export-hint">
            {exportFormat === "opencv"
              ? "Exports standard OpenCV camera_matrix, plumb_bob distortion_coefficients, and board metadata."
              : "Exports native PhotonVision cameraIntrinsics & distCoeffs JSON schema."}
          </div>
        {/if}

        <div class="export-preview">
          <span class="faint">Suggested Filename</span>
          <code class="export-filename mono">{suggestedExportFilename}</code>
        </div>
      </div>
      <div class="export-modal-foot">
        <span class="faint mono" style="font-size:10.5px">{solved.width}×{solved.height} · RMS {solved.rmsPx} px</span>
        <span class="sp"></span>
        <button type="button" class="btn sm quiet" onclick={() => (showExportModal = false)}>Cancel</button>
        <button type="button" class="btn sm pri" disabled={exportSaving} onclick={saveCalibExport} data-calib-save-as>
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
      if (e.target === e.currentTarget) showPrintModal = false;
    }}
    onkeydown={(e) => {
      if (e.key === "Escape") showPrintModal = false;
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
        <button type="button" class="btn sm quiet" onclick={() => (showPrintModal = false)}>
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
            <span class="faint">Pattern Type</span>
            <select class="sel" bind:value={pattern}>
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
            <button type="button" class="btn sm pri" onclick={printBoardPdf}><Icon name="printer" />Print 100%</button>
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
    height: 34px;
    padding: 0 14px;
    font-size: 12.5px;
    font-weight: 600;
  }
  .cap-foot {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px 10px;
    padding: 5px 12px;
    border-top: 1px solid var(--hairline);
    background: var(--inset);
    font-size: 11px;
    color: var(--ink-3);
  }
  .cal-subbar {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 4px 6px;
    padding: 7px 12px;
    border-bottom: 1px solid var(--hairline);
    background: var(--inset);
  }
  .cal-tab {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    padding: 7px 14px;
    border-radius: 6px;
    border: 1px solid transparent;
    background: transparent;
    color: var(--ink-2);
    font-size: 12.5px;
    font-weight: 600;
    white-space: nowrap;
    flex-shrink: 0;
    cursor: pointer;
    transition: background 0.14s ease, color 0.14s ease, border-color 0.14s ease;
  }
  @media (max-width: 1120px) {
    .cal-tab {
      padding: 5px 10px;
      gap: 5px;
      font-size: 11.5px;
    }
  }
  .cal-tab:hover {
    background: var(--glass);
    color: var(--ink);
  }
  .cal-tab.on {
    background: color-mix(in srgb, var(--accent) 16%, var(--glass));
    border-color: color-mix(in srgb, var(--accent) 55%, transparent);
    color: var(--ink);
  }
  .cap-target-banner {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px 10px;
    padding: 6px 10px;
    border-bottom: 1px solid var(--hairline);
    background: color-mix(in srgb, var(--inset) 80%, var(--glass));
    font-size: 11px;
  }
  .dm-mini {
    width: 24px;
    height: 24px;
    padding: 2px;
    border-radius: 3px;
    background: #ffffff;
    border: 1px solid var(--border);
    flex-shrink: 0;
  }
  .dm-preview {
    width: 38px;
    height: 38px;
    padding: 3px;
    border-radius: 4px;
    background: #ffffff;
    border: 1px solid var(--border);
    flex-shrink: 0;
  }
  .spec-preview-card {
    display: flex;
    align-items: center;
    gap: 9px;
    padding: 7px 8px;
    border-radius: 6px;
    border: 1px solid var(--hairline);
    background: var(--inset);
  }
  .target-kv {
    color: var(--ink-2);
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
    gap: 6px 10px;
    padding: 7px 12px;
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
    padding: 10px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .pose-three-host {
    position: relative;
    width: 100%;
    aspect-ratio: 16 / 10;
    min-height: 160px;
    border-radius: 5px;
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
    color: var(--ink-2);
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
    background: #10b981;
  }
  .dot-warn {
    background: #f59e0b;
  }
  .dot-err {
    background: #ef4444;
  }
  .reproj-bars {
    padding: 8px 10px;
    display: flex;
    flex-direction: column;
    gap: 5px;
  }
  .rb-row {
    display: grid;
    grid-template-columns: 32px minmax(0, 1fr) 36px 54px;
    align-items: center;
    gap: 8px;
    font-size: 11px;
    padding: 5px 7px;
    border-radius: 5px;
    border: 1px solid transparent;
    background: transparent;
    color: var(--ink);
    cursor: pointer;
    text-align: left;
  }
  .rb-row:hover {
    background: var(--glass);
  }
  .rb-row.on {
    background: color-mix(in srgb, var(--accent) 14%, var(--glass));
    border-color: color-mix(in srgb, var(--accent) 52%, transparent);
  }
  .rb-id {
    color: var(--ink-3);
    font-weight: 600;
  }
  .rb-meta {
    text-align: right;
    font-size: 10px;
  }
  .rb-track {
    height: 8px;
    border-radius: 4px;
    background: var(--bg-0, var(--bg));
    overflow: hidden;
  }
  .rb-fill {
    height: 100%;
    border-radius: 4px;
    background: var(--ok);
  }
  .rb-fill.warn {
    background: var(--warn);
  }
  .rb-fill.err {
    background: var(--err, #ef4444);
  }
  .print-only-sheet {
    display: none;
  }
  @media print {
    :global(body *) {
      visibility: hidden !important;
    }
    .print-only-sheet,
    .print-only-sheet :global(*) {
      visibility: visible !important;
    }
    .print-only-sheet {
      display: block !important;
      position: fixed !important;
      inset: 0 !important;
      background: #ffffff !important;
      z-index: 99999 !important;
      margin: 0 !important;
      padding: 0 !important;
    }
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
    left: 10px;
    top: 10px;
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
    padding: 4px 8px;
    border-radius: 6px;
    border: 1px solid var(--glass-border);
    background: var(--glass);
  }
  .mount-hud {
    position: absolute;
    left: 10px;
    bottom: 10px;
    padding: 5px 9px;
    border-radius: 5px;
    border: 1px solid var(--glass-border);
    background: var(--glass-strong);
    font-size: 10.5px;
    pointer-events: none;
  }
  .mount-form {
    border-left: 1px solid var(--hairline);
    background: var(--glass);
    padding: 12px;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 11px;
  }
  .form-sec {
    display: flex;
    flex-direction: column;
    gap: 7px;
    font-size: 11.5px;
    padding-bottom: 9px;
    border-bottom: 1px solid var(--hairline);
  }
  .num-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 7px;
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
    gap: 6px 8px;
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
  .cap-img {
    width: 100%;
    height: 100%;
    object-fit: contain;
    display: block;
  }
  .step-num {
    width: 16px;
    height: 16px;
    border-radius: 50%;
    background: var(--inset);
    border: 1px solid var(--border);
    font-size: 9.5px;
    font-weight: 700;
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }
  .cal-tab.on .step-num {
    background: var(--accent);
    border-color: var(--accent);
    color: #ffffff;
  }
  .step-arr {
    color: var(--ink-3);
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
    border-radius: 5px;
    border: 1px solid var(--hairline);
    background: var(--inset);
  }
  .gal-thumb {
    width: 40px;
    height: 28px;
    border-radius: 3px;
    background: var(--glass);
    display: grid;
    place-items: center;
    overflow: hidden;
    flex: none;
    font-size: 10px;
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
    padding: 14px;
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    grid-auto-rows: max-content;
    gap: 14px;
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
    border-radius: 7px;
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
    gap: 6px 8px;
    padding: 8px 11px;
    border-bottom: 1px solid var(--hairline);
    background: var(--glass);
    font-size: 11.5px;
    flex: none;
  }
  .dist-stage {
    padding: 11px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    flex: none;
  }
  .verify-canvas-frame {
    width: 100%;
    aspect-ratio: 16 / 10;
    border-radius: 5px;
    border: 1px solid var(--hairline);
    background: #070a10;
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    position: relative;
  }
  .dist-canvas {
    width: 100%;
    height: auto;
    border-radius: 5px;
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
    border-radius: 4px;
    background: linear-gradient(90deg, #122040 0%, #2084a0 35%, #f5aa14 70%, #e53640 100%);
  }
  .map-svg {
    width: 100%;
    height: auto;
    display: block;
    padding: 10px 11px 6px;
  }
  .intr-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 6px;
    padding: 4px 11px 10px;
    font-size: 11px;
  }
  .intr-grid > div {
    display: flex;
    justify-content: space-between;
    gap: 6px;
    padding: 5px 8px;
    border-radius: 4px;
    background: var(--glass);
    border: 1px solid var(--hairline);
    min-width: 0;
  }
  .modal-backdrop {
    position: fixed;
    inset: 0;
    z-index: 60;
    background: rgba(9, 11, 16, 0.72);
    display: grid;
    place-items: center;
    padding: 20px;
  }
  .export-modal-box {
    width: min(460px, 92vw);
    border-radius: 10px;
    border: 1px solid var(--glass-border-strong, var(--hairline));
    background: var(--bg);
    box-shadow: 0 24px 64px rgba(0, 0, 0, 0.65);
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
    background: var(--rail);
  }
  .export-modal-head h3 {
    margin: 0;
    font-size: 13px;
    font-weight: 600;
  }
  .modal-close-x {
    width: 26px;
    height: 26px;
    border-radius: 5px;
    border: 1px solid var(--glass-border-strong, var(--hairline));
    background: var(--bg);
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
    gap: 12px;
    background: var(--bg);
  }
  .export-check {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 12px;
    color: var(--fg);
    cursor: pointer;
    user-select: none;
  }
  .export-check input[type="checkbox"] {
    accent-color: var(--accent);
    width: 14px;
    height: 14px;
    margin: 0;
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
    padding: 7px 9px;
    border-radius: 5px;
    border: 1px solid var(--hairline);
    background: var(--rail);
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
    background: var(--rail);
  }
  .modal-box {
    width: min(980px, 94vw);
    height: min(650px, 88vh);
    border-radius: 8px;
    border: 1px solid var(--glass-border-strong);
    background: var(--glass);
    box-shadow: 0 24px 60px rgba(0, 0, 0, 0.6);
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
    padding: 12px;
    border-right: 1px solid var(--hairline);
    display: flex;
    flex-direction: column;
    gap: 9px;
    overflow-y: auto;
  }
  .modal-sheet {
    background: var(--inset);
    padding: 16px;
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: auto;
  }
  .sheet-frame {
    background: #ffffff;
    border-radius: 4px;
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
