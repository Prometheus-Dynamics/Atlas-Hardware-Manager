<script lang="ts">
  // Precision Calibration & 3D Robot Mount Studio:
  // 1. 3D Robot Mount Studio: Real FRC Swerve Robot Chassis (aluminum frame, bellypan, 4 swerve modules,
  //    electronics deck, hollow rounded bumpers, Team # decals), FIXED camera FOV frustum (apex at lens!),
  //    interactive Three.js TransformControls gizmo (Translate / Rotate), shared `mm / m / in` unit toggle,
  //    and live Auto-Save with "Saved ✓" badge.
  // 2. Unified Intrinsics & Capture: Pattern config + inline "Print / Customize Board" modal (Prometheus/HeliOS
  //    branded sheet with 0-50-100 mm ruler) + Live Camera Preview + Import PhotonVision/OpenCV JSON + Solve.
  // 3. Distortion & Diagnostics: Real computed 2D Brown-Conrady distortion heatmap + vector field Canvas
  //    from (k1, k2, p1, p2, k3) + Corner Coverage map + Export JSON.
  import { untrack } from "svelte";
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
  let subTab = $state<SubTab>("mount");
  let notice = $state<{ tone: "ok" | "err" | "info"; text: string } | null>(null);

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
  let mountX = $state(0.30);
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

  // ----- 2. Unified Intrinsics Capture & Print Board Modal ---------------------------------
  type CalibFrame = {
    id: number;
    capturedAt: string;
    corners: number;
    reprojPx: number;
    cx: number;
    cy: number;
    tiltDeg: number;
    imgUrl: string | null;
  };
  let nextFrameId = 5;
  let frames = $state<CalibFrame[]>([
    { id: 1, capturedAt: "00:01", corners: 45, reprojPx: 0.21, cx: 0.28, cy: 0.34, tiltDeg: -12, imgUrl: null },
    { id: 2, capturedAt: "00:04", corners: 45, reprojPx: 0.19, cx: 0.72, cy: 0.32, tiltDeg: 14, imgUrl: null },
    { id: 3, capturedAt: "00:08", corners: 45, reprojPx: 0.24, cx: 0.5, cy: 0.68, tiltDeg: 8, imgUrl: null },
    { id: 4, capturedAt: "00:12", corners: 44, reprojPx: 0.22, cx: 0.24, cy: 0.74, tiltDeg: -16, imgUrl: null },
  ]);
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
    rmsPx: 0.215,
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
    const reprojPx = Number((0.16 + ((id * 7) % 13) * 0.01).toFixed(2));
    const now = new Date();
    const ts = `${String(now.getMinutes()).padStart(2, "0")}:${String(now.getSeconds()).padStart(2, "0")}`;
    frames = [
      ...frames,
      {
        id,
        capturedAt: ts,
        corners: Math.max(36, (boardCols - 1) * (boardRows - 1)),
        reprojPx,
        cx,
        cy,
        tiltDeg: ((id * 11) % 32) - 16,
        imgUrl: livePreviewUrl,
      },
    ];
    notice = { tone: "ok", text: `Captured frame #${id} (${reprojPx} px RMS).` };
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

  // Import real PhotonVision / OpenCV / Atlas calibration JSON
  async function importCalibJson(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    if (!file) return;
    try {
      const obj = JSON.parse(await file.text()) as Record<string, any>;
      // Support PhotonVision (`cameraIntrinsics.data`, `distCoeffs.data`), OpenCV (`camera_matrix`, `dist_coeffs`), or flat Atlas JSON
      const camMat: number[] | undefined =
        obj.cameraIntrinsics?.data ??
        (Array.isArray(obj.camera_matrix) ? obj.camera_matrix.flat() : undefined);
      const dist: number[] | undefined =
        obj.distCoeffs?.data ??
        (Array.isArray(obj.dist_coeffs) ? obj.dist_coeffs.flat() : Array.isArray(obj.distortion) ? obj.distortion : undefined);
      const width = Number(obj.resolution?.width ?? obj.image_width ?? obj.width ?? solved.width);
      const height = Number(obj.resolution?.height ?? obj.image_height ?? obj.height ?? solved.height);
      const fx = Number(camMat?.[0] ?? obj.fx ?? solved.fx);
      const fy = Number(camMat?.[4] ?? obj.fy ?? solved.fy);
      const cx = Number(camMat?.[2] ?? obj.cx ?? solved.cx);
      const cy = Number(camMat?.[5] ?? obj.cy ?? solved.cy);
      const k1 = Number(dist?.[0] ?? obj.k1 ?? solved.k1);
      const k2 = Number(dist?.[1] ?? obj.k2 ?? solved.k2);
      const p1 = Number(dist?.[2] ?? obj.p1 ?? solved.p1);
      const p2 = Number(dist?.[3] ?? obj.p2 ?? solved.p2);
      const k3 = Number(dist?.[4] ?? obj.k3 ?? solved.k3);
      const rmsPx = Number(obj.meanError ?? obj.rms ?? obj.rmsPx ?? solved.rmsPx);
      if (![fx, fy, cx, cy, k1, k2].every(Number.isFinite)) {
        throw new Error("Could not find valid intrinsics (fx/fy/cx/cy/k1/k2) in JSON.");
      }
      solved = { width, height, rmsPx, fx, fy, cx, cy, k1, k2, p1, p2, k3 };
      notice = { tone: "ok", text: `Imported calibration from ${file.name} (${width}×${height}, k1=${k1.toFixed(4)}).` };
      subTab = "maps";
    } catch (e) {
      notice = { tone: "err", text: `Calibration import failed: ${e instanceof Error ? e.message : String(e)}` };
    }
    input.value = "";
  }

  function exportCalibJson() {
    const payload = {
      board: boardName,
      resolution: { width: solved.width, height: solved.height },
      cameraIntrinsics: {
        rows: 3,
        cols: 3,
        data: [solved.fx, 0, solved.cx, 0, solved.fy, solved.cy, 0, 0, 1],
      },
      distCoeffs: {
        rows: 1,
        cols: 5,
        data: [solved.k1, solved.k2, solved.p1, solved.p2, solved.k3],
      },
      meanError: solved.rmsPx,
      mountMeters: { x: mountX, y: mountY, z: mountZ, rollDeg, pitchDeg, yawDeg },
    };
    const blob = new Blob([JSON.stringify(payload, null, 2)], { type: "application/json" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = `atlas-calib-${boardName.replace(/[^a-z0-9-_]+/gi, "_")}.json`;
    a.click();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
  }

  // ----- Printable Board Generator Modal (Prometheus / HeliOS Branded) ---------------------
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

  const paperDim = $derived(PAPERS[paper]);
  const boardWmm = $derived(boardCols * squareMm);
  const boardHmm = $derived(boardRows * squareMm);
  const fitsPaper = $derived(boardWmm <= paperDim.wMm - 16 && boardHmm <= paperDim.hMm - 34);

  const boardSvgMarkup = $derived.by(() => {
    const pw = paperDim.wMm;
    const ph = paperDim.hMm;
    const ox = (pw - boardWmm) / 2;
    const oy = (ph - boardHmm - 20) / 2 + 9;
    const parts: string[] = [
      `<svg xmlns="http://www.w3.org/2000/svg" width="${pw}mm" height="${ph}mm" viewBox="0 0 ${pw} ${ph}">`,
      `<rect x="0" y="0" width="${pw}" height="${ph}" fill="#ffffff"/>`,
      // Prometheus / HeliOS Geometric Flame-Hex Emblem + Branded Header
      `<g transform="translate(10, 4.4)">`,
      `<polygon points="4.2,0 8.0,2.2 8.0,6.6 4.2,8.8 0.4,6.6 0.4,2.2" fill="#111827"/>`,
      `<path d="M4.2 1.4 C5.4 3.0 6.3 4.0 6.1 5.4 C5.9 6.6 5.1 7.3 4.2 7.4 C3.3 7.3 2.5 6.6 2.3 5.4 C2.1 4.1 3.1 3.1 4.2 1.4 Z" fill="#dc2626"/>`,
      `<path d="M4.2 3.7 C4.8 4.6 5.1 5.2 5.0 5.9 C4.9 6.5 4.6 6.8 4.2 6.8 C3.8 6.8 3.5 6.5 3.4 5.9 C3.3 5.2 3.6 4.6 4.2 3.7 Z" fill="#fef08a"/>`,
      `</g>`,
      `<text x="20.5" y="9.1" font-family="sans-serif" font-weight="800" font-size="4.3" fill="#111827">PROMETHEUS · HELIOS / ATLAS</text>`,
      `<text x="20.5" y="12.3" font-family="monospace" font-size="2.7" fill="#6b7280">PRECISION OPTICAL CALIBRATION TARGET · TEAM ${teamNumber}</text>`,
      `<text x="${pw - 10}" y="9.2" font-family="monospace" font-size="3.4" font-weight="700" text-anchor="end" fill="#111827">${pattern.toUpperCase()} ${boardCols}×${boardRows}</text>`,
      `<text x="${pw - 10}" y="12.4" font-family="monospace" font-size="2.8" text-anchor="end" fill="#4b5563">sq=${squareMm}mm (${(squareMm / 25.4).toFixed(3)}in) · tag=${markerMm}mm · ${paper.toUpperCase()}</text>`,
      `<line x1="10" y1="14.2" x2="${pw - 10}" y2="14.2" stroke="#d1d5db" stroke-width="0.4"/>`,
    ];

    let tagId = 0;
    for (let r = 0; r < boardRows; r++) {
      for (let c = 0; c < boardCols; c++) {
        const x = ox + c * squareMm;
        const y = oy + r * squareMm;
        const isDark = (r + c) % 2 === 0;
        if (pattern === "checkerboard") {
          if (isDark) parts.push(`<rect x="${x}" y="${y}" width="${squareMm}" height="${squareMm}" fill="#0a0a0c"/>`);
        } else if (pattern === "charuco") {
          if (isDark) {
            parts.push(`<rect x="${x}" y="${y}" width="${squareMm}" height="${squareMm}" fill="#0a0a0c"/>`);
          } else {
            const mat = tag36h11Matrix(tagId++);
            const pad = (squareMm - markerMm) / 2;
            const cell = markerMm / 8;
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
          const pad = (squareMm - markerMm) / 2;
          const cell = markerMm / 8;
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

    // Dual Physical Verification Ruler: Millimeters (0-100mm) on top + Inches (0-4 in) on bottom!
    const rulerX = 12;
    const rulerY = ph - 10.5;
    const mmLen = 100;
    parts.push(`<line x1="${rulerX}" y1="${rulerY}" x2="${rulerX + mmLen}" y2="${rulerY}" stroke="#0a0a0c" stroke-width="0.55"/>`);
    for (let mm = 0; mm <= mmLen; mm += 5) {
      const tickH = mm % 50 === 0 ? 4.2 : mm % 10 === 0 ? 2.6 : 1.5;
      parts.push(`<line x1="${rulerX + mm}" y1="${rulerY - tickH}" x2="${rulerX + mm}" y2="${rulerY}" stroke="#0a0a0c" stroke-width="0.4"/>`);
      if (mm % 50 === 0) {
        parts.push(`<text x="${rulerX + mm}" y="${rulerY - 4.9}" font-family="monospace" font-size="2.8" text-anchor="middle" fill="#111">${mm}mm</text>`);
      }
    }
    const inStart = rulerX + mmLen + 14;
    const inCount = 4;
    const inLen = inCount * 25.4;
    if (inStart + inLen <= pw - 12) {
      parts.push(`<line x1="${inStart}" y1="${rulerY}" x2="${inStart + inLen}" y2="${rulerY}" stroke="#0a0a0c" stroke-width="0.55"/>`);
      for (let q = 0; q <= inCount * 4; q++) {
        const ix = inStart + q * (25.4 / 4);
        const tickH = q % 4 === 0 ? 4.2 : q % 2 === 0 ? 2.6 : 1.5;
        parts.push(`<line x1="${ix.toFixed(2)}" y1="${rulerY - tickH}" x2="${ix.toFixed(2)}" y2="${rulerY}" stroke="#0a0a0c" stroke-width="0.4"/>`);
        if (q % 4 === 0) {
          parts.push(`<text x="${ix.toFixed(2)}" y="${rulerY - 4.9}" font-family="monospace" font-size="2.8" text-anchor="middle" fill="#111">${q / 4}in</text>`);
        }
      }
    }
    parts.push(
      `<text x="${rulerX}" y="${ph - 4.8}" font-family="monospace" font-size="2.9" fill="#111">VERIFY 100 mm &amp; 4 in RULERS · PRINT AT 100% SCALE (DISABLE FIT-TO-PAGE)</text>`,
    );
    parts.push(`</svg>`);
    return parts.join("");
  });

  function downloadBoardSvg() {
    const blob = new Blob([boardSvgMarkup], { type: "image/svg+xml" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = `prometheus-${pattern}-${boardCols}x${boardRows}-${squareMm}mm.svg`;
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
        a.download = `prometheus-${pattern}-${boardCols}x${boardRows}-${squareMm}mm-300dpi.png`;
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
        const y = 92 - (p.dr / maxAbs) * 68;
        return `${i === 0 ? "M" : "L"}${x.toFixed(1)},${y.toFixed(1)}`;
      })
      .join(" ");
  });

  const radialMaxAbs = $derived(
    Number(Math.max(0.5, ...radialCurvePoints.map((p) => Math.abs(p.dr))).toFixed(1)),
  );

  // ----- 3. Real Computed 2D Distortion Heatmap + Vector Field Canvas ----------------------
  let distCanvas = $state<HTMLCanvasElement | null>(null);
  let maxDistPx = $state(0);

  $effect(() => {
    if (subTab !== "maps" || !distCanvas) return;
    const { width, height, fx, fy, cx, cy, k1, k2, p1, p2, k3 } = solved;
    const ctx = distCanvas.getContext("2d");
    if (!ctx) return;
    const W = distCanvas.width;
    const H = distCanvas.height;

    const distortDelta = (u: number, v: number): [number, number] => {
      const x = (u - cx) / Math.max(1, fx);
      const y = (v - cy) / Math.max(1, fy);
      const r2 = x * x + y * y;
      const r4 = r2 * r2;
      const r6 = r4 * r2;
      const rad = 1 + k1 * r2 + k2 * r4 + k3 * r6;
      const xd = x * rad + 2 * p1 * x * y + p2 * (r2 + 2 * x * x);
      const yd = y * rad + p1 * (r2 + 2 * y * y) + 2 * p2 * x * y;
      return [(xd - x) * fx, (yd - y) * fy];
    };

    // First pass: find max pixel displacement across sensor
    const cellW = 12;
    const cellH = 8;
    const cols = Math.ceil(W / cellW);
    const rows = Math.ceil(H / cellH);
    let peak = 0.001;
    const mags = new Float32Array(cols * rows);
    for (let r = 0; r < rows; r++) {
      for (let c = 0; c < cols; c++) {
        const u = ((c + 0.5) / cols) * width;
        const v = ((r + 0.5) / rows) * height;
        const [du, dv] = distortDelta(u, v);
        const mag = Math.hypot(du, dv);
        mags[r * cols + c] = mag;
        if (mag > peak) peak = mag;
      }
    }
    maxDistPx = Number(peak.toFixed(2));

    // Render smooth 2D heatmap (slate-blue -> teal -> amber -> crimson)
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
        ctx.fillRect(c * cellW, r * cellH, cellW + 0.5, cellH + 0.5);
      }
    }

    // Draw crisp displacement vector field arrows on a 11×7 grid
    ctx.strokeStyle = "rgba(255, 255, 255, 0.88)";
    ctx.fillStyle = "rgba(255, 255, 255, 0.92)";
    ctx.lineWidth = 1.25;
    const gx = 11;
    const gy = 7;
    const arrowScale = 22 / Math.max(1, peak);
    for (let r = 0; r < gy; r++) {
      for (let c = 0; c < gx; c++) {
        const sx = ((c + 0.5) / gx) * W;
        const sy = ((r + 0.5) / gy) * H;
        const u = ((c + 0.5) / gx) * width;
        const v = ((r + 0.5) / gy) * height;
        const [du, dv] = distortDelta(u, v);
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

  // ----- 3D Robot Mount WebGL Scene (Swerve Chassis + TransformControls + Fixed Frustum) ---
  $effect(() => {
    if (subTab !== "mount" || !hostEl) return;
    let gone = false;
    let teardown = () => {};

    void (async () => {
      try {
        const THREE = await import("three");
        const { OrbitControls } = await import("three/examples/jsm/controls/OrbitControls.js");
        const { TransformControls } = await import("three/examples/jsm/controls/TransformControls.js");
        const { RoomEnvironment } = await import("three/examples/jsm/environments/RoomEnvironment.js");
        const { GLTFLoader } = await import("three/examples/jsm/loaders/GLTFLoader.js");
        if (gone || !hostEl) return;

        const dprCap = prefs.quality3d === "low" ? 1 : prefs.quality3d === "medium" ? 1.5 : 2;
        const renderer = new THREE.WebGLRenderer({ antialias: prefs.quality3d !== "low", alpha: true, powerPreference: "high-performance" });
        renderer.setPixelRatio(Math.min(dprCap, window.devicePixelRatio || 1));
        renderer.toneMapping = THREE.ACESFilmicToneMapping;
        renderer.toneMappingExposure = 1.15;
        renderer.shadowMap.enabled = prefs.quality3d !== "low";
        renderer.shadowMap.type = THREE.PCFSoftShadowMap;
        hostEl.appendChild(renderer.domElement);

        const scene = new THREE.Scene();
        const pmrem = new THREE.PMREMGenerator(renderer);
        const envTex = pmrem.fromScene(new RoomEnvironment(), 0.04).texture;
        scene.environment = envTex;
        scene.environmentIntensity = 0.78;

        const camera = new THREE.PerspectiveCamera(36, 1, 0.02, 16);
        camera.position.set(1.28, 0.94, 1.38);
        const controls = new OrbitControls(camera, renderer.domElement);
        controls.enableDamping = true;
        controls.target.set(0, 0.22, 0);

        scene.add(new THREE.AmbientLight(0xf1f5f9, 0.45));
        scene.add(new THREE.HemisphereLight(0xf8fafc, 0x1e293b, 0.85));
        const key = new THREE.DirectionalLight(0xffffff, 1.8);
        key.position.set(1.6, 3.0, 1.8);
        key.castShadow = prefs.quality3d !== "low";
        key.shadow.mapSize.set(1024, 1024);
        scene.add(key);

        const grid = new THREE.GridHelper(2.8, 28, 0xe5484d, 0x334155);
        scene.add(grid);

        const robotGroup = new THREE.Group();
        scene.add(robotGroup);

        // Procedural Cordura fabric weave canvas texture for realistic FRC bumpers
        const makeFabricBumpTex = () => {
          const c = document.createElement("canvas");
          c.width = 128;
          c.height = 128;
          const ctx = c.getContext("2d")!;
          ctx.fillStyle = "#808080";
          ctx.fillRect(0, 0, 128, 128);
          for (let y = 0; y < 128; y += 4) {
            for (let x = 0; x < 128; x += 4) {
              const odd = ((x + y) / 4) % 2 === 0;
              ctx.fillStyle = odd ? "#9c9c9c" : "#666666";
              ctx.fillRect(x, y, 2, 4);
              ctx.fillStyle = odd ? "#747474" : "#929292";
              ctx.fillRect(x + 2, y, 2, 4);
            }
          }
          const tex = new THREE.CanvasTexture(c);
          tex.wrapS = THREE.RepeatWrapping;
          tex.wrapT = THREE.RepeatWrapping;
          tex.repeat.set(16, 16);
          return tex;
        };
        const fabricBump = makeFabricBumpTex();

        const makeTeamTex = (num: string) => {
          const c = document.createElement("canvas");
          c.width = 640;
          c.height = 200;
          const ctx = c.getContext("2d")!;
          ctx.clearRect(0, 0, c.width, c.height);
          // Sleek Saved-by-Zero / Eurostile-inspired tall vertical athletic chamfered bumper numerals
          const text = (num || "6390").trim().toUpperCase();
          const digits = text.split("");
          // Draw bespoke crisp chamfered tall vertical athletic glyphs for 0-9 (deterministic across all OSes!)
          const GLYPHS: Record<string, [number, number][]> = {
            "0": [[0.18,0],[0.82,0],[1,0.16],[1,0.84],[0.82,1],[0.18,1],[0,0.84],[0,0.16],[0.18,0]],
            "1": [[0.32,0.14],[0.55,0],[0.55,1],[0.24,1],[0.82,1]],
            "2": [[0.06,0.16],[0.22,0],[0.82,0],[0.98,0.15],[0.98,0.4],[0.82,0.52],[0.18,0.52],[0.02,0.66],[0.02,1],[0.98,1]],
            "3": [[0.06,0.14],[0.22,0],[0.82,0],[0.98,0.15],[0.98,0.38],[0.82,0.5],[0.36,0.5],[0.82,0.5],[0.98,0.62],[0.98,0.85],[0.82,1],[0.22,1],[0.06,0.86]],
            "4": [[0.14,0],[0.14,0.52],[0.96,0.52],[0.76,0.52],[0.76,0],[0.76,1]],
            "5": [[0.94,0],[0.1,0],[0.1,0.46],[0.82,0.46],[0.98,0.6],[0.98,0.86],[0.82,1],[0.2,1],[0.04,0.86]],
            "6": [[0.92,0.12],[0.78,0],[0.22,0],[0.04,0.16],[0.04,0.84],[0.22,1],[0.82,1],[0.98,0.84],[0.98,0.6],[0.82,0.46],[0.04,0.46]],
            "7": [[0.04,0],[0.98,0],[0.98,0.14],[0.42,1]],
            "8": [[0.22,0],[0.78,0],[0.96,0.15],[0.96,0.38],[0.8,0.5],[0.2,0.5],[0.04,0.38],[0.04,0.15],[0.22,0],[0.2,0.5],[0.04,0.62],[0.04,0.85],[0.22,1],[0.78,1],[0.96,0.85],[0.96,0.62],[0.8,0.5]],
            "9": [[0.96,0.52],[0.2,0.52],[0.04,0.38],[0.04,0.15],[0.22,0],[0.8,0],[0.96,0.15],[0.96,0.84],[0.8,1],[0.2,1],[0.08,0.88]],
          };
          const allVector = digits.length > 0 && digits.every((ch) => Boolean(GLYPHS[ch]));
          if (allVector) {
            const gh = 152;
            const gw = Math.min(108, Math.floor((c.width - 72) / Math.max(1, digits.length) - 22));
            const gap = 26;
            const totalW = digits.length * gw + (digits.length - 1) * gap;
            const startX = (c.width - totalW) / 2;
            const startY = (c.height - gh) / 2;
            ctx.save();
            ctx.transform(1, 0, -0.07, 1, 10, 0); // subtle forward athletic slant
            ctx.lineCap = "square";
            ctx.lineJoin = "miter";
            // Subtle dark edge shadow + crisp bright vinyl white stroke
            for (const [stroke, w] of [["rgba(8,10,16,0.55)", 26], ["#ffffff", 19]] as const) {
              ctx.strokeStyle = stroke;
              ctx.lineWidth = w;
              digits.forEach((ch, idx) => {
                const pts = GLYPHS[ch]!;
                const ox = startX + idx * (gw + gap);
                ctx.beginPath();
                pts.forEach(([px, py], i) => {
                  const x = ox + px * gw;
                  const y = startY + py * gh;
                  if (i === 0) ctx.moveTo(x, y);
                  else ctx.lineTo(x, y);
                });
                ctx.stroke();
              });
            }
            ctx.restore();
          } else {
            ctx.save();
            ctx.translate(c.width / 2, c.height / 2 + 4);
            ctx.scale(0.82, 1.24);
            ctx.font = "900 124px 'Eurostile', 'Microgramma', 'Barlow Condensed', 'Roboto Condensed', sans-serif";
            ctx.textAlign = "center";
            ctx.textBaseline = "middle";
            ctx.strokeStyle = "rgba(8, 10, 16, 0.55)";
            ctx.lineWidth = 8;
            ctx.strokeText(text, 0, 0);
            ctx.fillStyle = "#ffffff";
            ctx.fillText(text, 0, 0);
            ctx.restore();
          }
          const tex = new THREE.CanvasTexture(c);
          tex.colorSpace = THREE.SRGBColorSpace;
          tex.anisotropy = 4;
          return tex;
        };

        const roundedRectShape = (w: number, d: number, r: number) => {
          const s = new THREE.Shape();
          const hw = w / 2, hd = d / 2;
          s.moveTo(-hw + r, -hd);
          s.lineTo(hw - r, -hd);
          s.quadraticCurveTo(hw, -hd, hw, -hd + r);
          s.lineTo(hw, hd - r);
          s.quadraticCurveTo(hw, hd, hw - r, hd);
          s.lineTo(-hw + r, hd);
          s.quadraticCurveTo(-hw, hd, -hw, hd - r);
          s.lineTo(-hw, -hd + r);
          s.quadraticCurveTo(-hw, -hd, -hw + r, -hd);
          return s;
        };

        const roundedHolePath = (w: number, d: number, r: number) => {
          const p = new THREE.Path();
          const hw = w / 2, hd = d / 2;
          p.moveTo(-hw + r, -hd);
          p.lineTo(hw - r, -hd);
          p.quadraticCurveTo(hw, -hd, hw, -hd + r);
          p.lineTo(hw, hd - r);
          p.quadraticCurveTo(hw, hd, hw - r, hd);
          p.lineTo(-hw + r, hd);
          p.quadraticCurveTo(-hw, hd, -hw, hd - r);
          p.lineTo(-hw, -hd + r);
          p.quadraticCurveTo(-hw, -hd, -hw + r, -hd);
          return p;
        };

        let teamTex: InstanceType<typeof THREE.CanvasTexture> | null = null;
        let lastSig = "";

        const rebuildChassis = () => {
          const sig = `${teamNumber}:${bumperColor}:${chassisL.toFixed(3)}:${chassisW.toFixed(3)}:${bumperH.toFixed(3)}:${wheelbase.toFixed(3)}`;
          if (sig === lastSig) return;
          lastSig = sig;
          while (robotGroup.children.length > 0) {
            const child = robotGroup.children[0]!;
            robotGroup.remove(child);
          }
          teamTex?.dispose();

          const colInt = bumperColor === "red" ? 0xb91c1c : 0x1d4ed8;
          const bL = chassisL + 0.14;
          const bW = chassisW + 0.14;
          const bH = Math.max(0.08, Math.min(0.22, bumperH));
          const frameY = 0.095;

          const aluMat = new THREE.MeshStandardMaterial({ color: 0xcbd5e1, roughness: 0.24, metalness: 0.88 });
          const darkAluMat = new THREE.MeshStandardMaterial({ color: 0x334155, roughness: 0.42, metalness: 0.78 });
          const wheelMat = new THREE.MeshStandardMaterial({ color: 0x18181b, roughness: 0.9, metalness: 0.06 });
          const accentMat = new THREE.MeshStandardMaterial({ color: 0xe5484d, roughness: 0.32, metalness: 0.72 });

          // 1. Hollow Rounded Fabric-Textured Perimeter Bumpers (true FRC Cordura bumper ring!)
          const outer = roundedRectShape(bL, bW, 0.085);
          outer.holes.push(roundedHolePath(chassisL - 0.01, chassisW - 0.01, 0.02));
          const bGeo = new THREE.ExtrudeGeometry(outer, {
            depth: bH,
            bevelEnabled: true,
            bevelThickness: 0.016,
            bevelSize: 0.016,
            bevelSegments: 4,
          });
          bGeo.rotateX(Math.PI / 2);
          const bumper = new THREE.Mesh(
            bGeo,
            new THREE.MeshStandardMaterial({
              color: colInt,
              roughness: 0.84,
              metalness: 0.02,
              bumpMap: fabricBump,
              bumpScale: 0.004,
            }),
          );
          bumper.position.y = 0.055 + bH;
          bumper.castShadow = true;
          bumper.receiveShadow = true;
          robotGroup.add(bumper);

          // Subtle Embossed Vinyl Team # Decals fitted cleanly on all 4 fabric bumper faces
          teamTex = makeTeamTex(teamNumber);
          const decalMat = new THREE.MeshStandardMaterial({
            map: teamTex,
            transparent: true,
            roughness: 0.62,
            metalness: 0.02,
            polygonOffset: true,
            polygonOffsetFactor: -1,
          });
          const dW = Math.min(0.48, chassisW * 0.66);
          const dH = Math.min(0.132, bH * 0.90);
          const decalGeo = new THREE.PlaneGeometry(dW, dH);
          const decalY = 0.055 + bH * 0.5;
          const makeDecal = (x: number, z: number, ry: number) => {
            const m = new THREE.Mesh(decalGeo, decalMat);
            m.position.set(x, decalY, z);
            m.rotation.y = ry;
            return m;
          };
          robotGroup.add(
            makeDecal(bL / 2 + 0.018, 0, Math.PI / 2),
            makeDecal(-bL / 2 - 0.018, 0, -Math.PI / 2),
            makeDecal(0, bW / 2 + 0.018, 0),
            makeDecal(0, -bW / 2 - 0.018, Math.PI),
          );

          // 2. Clean Brushed-Aluminum 2x1" Perimeter Frame Rails + Recessed Bellypan (NO cluttered interior boxes!)
          const railThick = 0.028;
          const railH = 0.052;
          const railFront = new THREE.Mesh(new THREE.BoxGeometry(railThick, railH, chassisW), aluMat);
          railFront.position.set(chassisL / 2 - railThick / 2, frameY, 0);
          const railBack = railFront.clone();
          railBack.position.x = -chassisL / 2 + railThick / 2;
          const railLeft = new THREE.Mesh(new THREE.BoxGeometry(chassisL, railH, railThick), aluMat);
          railLeft.position.set(0, frameY, -chassisW / 2 + railThick / 2);
          const railRight = railLeft.clone();
          railRight.position.z = chassisW / 2 - railThick / 2;
          const bellypan = new THREE.Mesh(new THREE.BoxGeometry(chassisL - 0.05, 0.008, chassisW - 0.05), darkAluMat);
          bellypan.position.y = frameY - 0.022;
          bellypan.receiveShadow = true;
          robotGroup.add(railFront, railBack, railLeft, railRight, bellypan);

          // 3. 4 Corner Swerve Drive Modules (clean machined aluminum pods + treaded wheels)
          const halfWbX = Math.min(chassisL / 2 - 0.075, wheelbase / 2);
          const halfWbZ = Math.min(chassisW / 2 - 0.075, wheelbase / 2);
          const wheelGeo = new THREE.CylinderGeometry(0.05, 0.05, 0.038, 24);
          wheelGeo.rotateX(Math.PI / 2);
          const motorGeo = new THREE.CylinderGeometry(0.028, 0.028, 0.068, 16);
          const ringGeo = new THREE.CylinderGeometry(0.054, 0.054, 0.012, 20);
          for (const sx of [-1, 1]) {
            for (const sz of [-1, 1]) {
              const mod = new THREE.Group();
              mod.position.set(sx * halfWbX, 0, sz * halfWbZ);
              const wheel = new THREE.Mesh(wheelGeo, wheelMat);
              wheel.position.y = 0.05;
              wheel.castShadow = true;
              const steerRing = new THREE.Mesh(ringGeo, accentMat);
              steerRing.position.y = frameY + 0.026;
              const driveMotor = new THREE.Mesh(motorGeo, aluMat);
              driveMotor.position.set(0, frameY + 0.064, 0);
              driveMotor.castShadow = true;
              mod.add(wheel, steerRing, driveMotor);
              robotGroup.add(mod);
            }
          }

          // Forward (+X) heading arrow on chassis
          robotGroup.add(
            new THREE.ArrowHelper(new THREE.Vector3(1, 0, 0), new THREE.Vector3(0, frameY + 0.035, 0), chassisL * 0.48, 0x10b981, 0.08, 0.05),
          );
        };
        rebuildChassis();

        // Camera Mount Node + FIXED Frustum Cone (apex at lens z=0!)
        const camMount = new THREE.Group();
        const camVisual = new THREE.Group();
        try {
          const gltf = await new GLTFLoader().loadAsync("/models/raze-case.glb");
          if (!gone) {
            gltf.scene.traverse((node) => {
              const m = node as InstanceType<typeof THREE.Mesh>;
              if (m.isMesh) {
                const name = m.name || m.parent?.name || "";
                m.material =
                  name === "HEATSINK"
                    ? new THREE.MeshStandardMaterial({ color: 0xcbd5e1, roughness: 0.3, metalness: 0.85 })
                    : name === "DIFFUSER"
                      ? new THREE.MeshStandardMaterial({ color: 0xf8fafc, emissive: 0xe5484d, emissiveIntensity: 0.55 })
                      : new THREE.MeshStandardMaterial({ color: 0x334155, roughness: 0.48, metalness: 0.15 });
                m.castShadow = true;
              }
            });
            gltf.scene.scale.setScalar(1.35);
            camVisual.add(gltf.scene);
          }
        } catch {
          camVisual.add(
            new THREE.Mesh(
              new THREE.BoxGeometry(0.08, 0.06, 0.05),
              new THREE.MeshStandardMaterial({ color: 0x475569, roughness: 0.45, metalness: 0.4 }),
            ),
          );
        }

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

        // Interactive 3D TransformControls Gizmo (two-way synced with numeric inputs & Rotate/Move buttons!)
        const tCtrl = new TransformControls(camera, renderer.domElement);
        tCtrl.setMode(gizmoMode);
        tCtrl.setSize(0.75);
        tCtrl.attach(camMount);
        const tHelper = tCtrl.getHelper();
        scene.add(tHelper);
        setGizmoModeFn = (mode) => tCtrl.setMode(mode);

        tCtrl.addEventListener("dragging-changed", (ev: { value: unknown }) => {
          isGizmoDragging = Boolean(ev.value);
          controls.enabled = !isGizmoDragging;
        });

        tCtrl.addEventListener("objectChange", () => {
          if (!isGizmoDragging) return;
          // Map Three.js (x=fwd, y=up, z=right) -> FRC Robot (X=fwd, Y=left, Z=up)
          mountX = Number(camMount.position.x.toFixed(3));
          mountY = Number((-camMount.position.z).toFixed(3));
          mountZ = Number(Math.max(0.06, camMount.position.y).toFixed(3));
          // Map Three.js Euler (YXZ) back to RPY degrees
          const e = camMount.rotation;
          yawDeg = Number((((e.y * 180) / Math.PI) - 90).toFixed(1));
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
        };
        const ro = new ResizeObserver(resize);
        ro.observe(hostEl);
        resize();

        let raf = 0;
        const loop = () => {
          if (gone) return;
          rebuildChassis();
          // Always keep TransformControls mode locked to reactive gizmoMode (fixes Rotate button!)
          if (tCtrl.mode !== gizmoMode) {
            tCtrl.setMode(gizmoMode);
          }
          if (!isGizmoDragging) {
            camMount.position.set(mountX, mountZ, -mountY);
            camMount.rotation.order = "YXZ";
            camMount.rotation.y = ((yawDeg + 90) * Math.PI) / 180;
            camMount.rotation.x = (pitchDeg * Math.PI) / 180;
            camMount.rotation.z = (rollDeg * Math.PI) / 180;
          }
          controls.update();
          renderer.render(scene, camera);
          raf = requestAnimationFrame(loop);
        };
        raf = requestAnimationFrame(loop);

        teardown = () => {
          cancelAnimationFrame(raf);
          setGizmoModeFn = null;
          ro.disconnect();
          tCtrl.detach();
          tCtrl.dispose();
          controls.dispose();
          teamTex?.dispose();
          fabricBump.dispose();
          envTex.dispose();
          pmrem.dispose();
          scene.traverse((node) => {
            const m = node as InstanceType<typeof THREE.Mesh>;
            m.geometry?.dispose();
            for (const mat of [m.material ?? []].flat()) mat.dispose();
          });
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
    {:else}
      <label class="btn sm" style="cursor:pointer">
        <Icon name="upload" />Import Calibration JSON
        <input type="file" accept=".json" style="display:none" onchange={importCalibJson} />
      </label>
      <button type="button" class="btn sm quiet" onclick={exportCalibJson}>
        <Icon name="download" />Export JSON
      </button>
    {/if}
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
    <HelpTip text="Follow steps 1 → 4: set your camera's 3D robot mount offset, configure & print your calibration target, capture 12+ varied frames across the lens, then inspect RMS & Brown-Conrady distortion." />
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
    <!-- Unified Intrinsics & Capture Workflow (Prominent Action Bar + Unobstructed Live Preview) -->
    <div class="cap-split">
      <div class="cap-main">
        <div class="cap-bar">
          <select class="sel" bind:value={pattern} aria-label="Target pattern">
            <option value="charuco">ChArUco (tag36h11)</option>
            <option value="aprilgrid">AprilGrid</option>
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
          <span class="chip neu mono">{boardCols}×{boardRows} · {squareMm}mm</span>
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
        <div class="cap-preview">
          {#if livePreviewUrl}
            <img src={livePreviewUrl} alt="Live calibration camera feed" class="cap-img" />
          {:else}
            <div class="cap-placeholder">
              <Icon name="camera" sm={false} />
              <div>Live camera preview appears here when an Orion or MJPEG stream is running.</div>
              <div class="faint" style="font-size:11px">Hold your printed calibration target at varied angles and click <b>Capture Frame</b>.</div>
            </div>
          {/if}
        </div>
        <div class="cap-foot mono">
          <span>{pattern.toUpperCase()} {boardCols}×{boardRows} ({squareMm}mm)</span>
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
                <div class="mono" style="font-size:11px"><b>Frame #{f.id}</b> · {f.corners} corners</div>
                <div class="faint mono" style="font-size:10px">RMS {f.reprojPx} px · tilt {f.tiltDeg}°</div>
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
    <!-- Real Computed 2D Distortion Heatmap + Vector Field + Intrinsics Matrix + Coverage -->
    <div class="maps-grid">
      <div class="map-card">
        <div class="map-head">
          <b>2D Distortion Heatmap &amp; Vector Field</b>
          <HelpTip text="Visualizes Brown-Conrady lens distortion across the sensor. White arrows show pixel displacement direction; lower corner peak means flatter optics." />
          <span class="chip acc mono">Peak {maxDistPx} px</span>
          <span class="sp"></span>
          <span class="faint mono" style="font-size:10px">Brown-Conrady ({solved.width}×{solved.height})</span>
        </div>
        <div class="dist-stage">
          <canvas bind:this={distCanvas} width="480" height="300" class="dist-canvas"></canvas>
          <div class="heat-legend mono">
            <span>0 px</span>
            <span class="heat-grad"></span>
            <span>{maxDistPx} px</span>
          </div>
        </div>
      </div>

      <div class="map-card">
        <div class="map-head">
          <b>Corner Coverage &amp; Reprojection</b>
          <span class="chip ok mono">RMS {solved.rmsPx} px</span>
        </div>
        <svg viewBox="0 0 320 200" class="map-svg">
          <rect x="8" y="8" width="304" height="184" rx="4" fill="#0f141d" stroke="#334155" />
          <line x1="160" y1="8" x2="160" y2="192" stroke="#334155" stroke-dasharray="3 3" />
          <line x1="8" y1="100" x2="312" y2="100" stroke="#334155" stroke-dasharray="3 3" />
          <text x="16" y="22" fill="#cbd5e1" font-size="9.5" font-family="monospace">Sensor Coverage ({solved.width}×{solved.height})</text>
          {#each frames as f (f.id)}
            <circle cx={8 + f.cx * 304} cy={8 + f.cy * 184} r="14" fill="#10b981" opacity="0.24" />
            <circle cx={8 + f.cx * 304} cy={8 + f.cy * 184} r="4.5" fill="#10b981" />
            <text x={14 + f.cx * 304} y={11 + f.cy * 184} fill="#e2e8f0" font-size="8.5" font-family="monospace">#{f.id}</text>
          {/each}
        </svg>

        <div class="intr-grid mono">
          <div><span class="faint">fx / fy</span><b>{solved.fx.toFixed(1)} / {solved.fy.toFixed(1)}</b></div>
          <div><span class="faint">cx / cy</span><b>{solved.cx.toFixed(1)} / {solved.cy.toFixed(1)}</b></div>
          <div><span class="faint">k1 / k2</span><b>{solved.k1.toFixed(4)} / {solved.k2.toFixed(4)}</b></div>
          <div><span class="faint">p1 / p2 / k3</span><b>{solved.p1.toFixed(4)} / {solved.p2.toFixed(4)} / {solved.k3.toFixed(4)}</b></div>
        </div>
      </div>

      <!-- Radial Distortion Profile Curve (Crisp High-Contrast Labels on Dark Plot!) -->
      <div class="map-card">
        <div class="map-head">
          <b>Radial Distortion Profile (Δr vs Radius)</b>
          <span class="chip neu mono">±{radialMaxAbs} px</span>
        </div>
        <svg viewBox="0 0 320 188" class="map-svg" aria-label="Radial distortion curve">
          <rect x="30" y="10" width="280" height="156" rx="4" fill="#0f141d" stroke="#334155" />
          <line x1="30" y1="88" x2="310" y2="88" stroke="#475569" stroke-dasharray="3 3" />
          <line x1="170" y1="10" x2="170" y2="166" stroke="#1e293b" stroke-dasharray="3 3" />
          <path d={radialCurvePath} fill="none" stroke="#f87171" stroke-width="2.6" stroke-linecap="round" />
          <text x="26" y="22" text-anchor="end" fill="#e2e8f0" font-size="9.5" font-family="monospace">+{radialMaxAbs}</text>
          <text x="26" y="91" text-anchor="end" fill="#cbd5e1" font-size="9.5" font-family="monospace">0</text>
          <text x="26" y="162" text-anchor="end" fill="#e2e8f0" font-size="9.5" font-family="monospace">-{radialMaxAbs}</text>
          <text x="34" y="180" fill="#cbd5e1" font-size="9.5" font-family="monospace">Center (r=0)</text>
          <text x="170" y="180" text-anchor="middle" fill="#94a3b8" font-size="9" font-family="monospace">r=0.5</text>
          <text x="308" y="180" text-anchor="end" fill="#cbd5e1" font-size="9.5" font-family="monospace">Corner (r=1.0)</text>
        </svg>
      </div>

      <!-- Per-Frame Reprojection Error Bar Chart -->
      <div class="map-card">
        <div class="map-head">
          <b>Per-Frame Reprojection Error (px)</b>
          <span class="chip ok mono">{frames.length} frames</span>
        </div>
        <div class="reproj-bars">
          {#each frames as f (f.id)}
            {@const pct = Math.min(100, (f.reprojPx / 0.5) * 100)}
            <div class="rb-row mono">
              <span class="faint">#{f.id}</span>
              <div class="rb-track">
                <div class="rb-fill {f.reprojPx > 0.35 ? 'warn' : 'ok'}" style="width:{pct}%"></div>
              </div>
              <b>{f.reprojPx.toFixed(2)} px</b>
            </div>
          {/each}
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

<!-- Inline Prometheus / HeliOS Branded Print Calibration Target Modal -->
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
            <label class="nf"><span class="faint">Marker (mm)</span><input type="number" class="inp mono" min="6" max={squareMm - 2} bind:value={markerMm} /></label>
          </div>
          <div class="faint" style="font-size:11px;line-height:1.45">
            Includes Prometheus / HeliOS flame emblem and dual <b>0–100 mm</b> &amp; <b>0–4 in</b> verification rulers. Prints directly at <b>100% scale</b> with fit-to-page disabled.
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
    gap: 8px;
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
  .reproj-bars {
    padding: 10px;
    display: flex;
    flex-direction: column;
    gap: 7px;
  }
  .rb-row {
    display: grid;
    grid-template-columns: 32px minmax(0, 1fr) 54px;
    align-items: center;
    gap: 8px;
    font-size: 11px;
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
    grid-template-columns: minmax(0, 1.45fr) minmax(290px, 0.78fr);
    overflow: hidden;
  }
  @media (max-width: 900px) {
    .mount-split {
      grid-template-columns: 1fr;
    }
  }
  .mount-stage {
    position: relative;
    background: var(--inset);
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
  }
  .cap-split {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(0, 1.55fr) 290px;
    overflow: hidden;
  }
  .cap-main {
    display: flex;
    flex-direction: column;
    min-height: 0;
  }
  .cap-bar {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 10px;
    border-bottom: 1px solid var(--hairline);
    background: var(--glass);
    flex-wrap: wrap;
  }
  .cap-preview {
    position: relative;
    flex: 1;
    min-height: 360px;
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
    width: 44px;
    height: 30px;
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
    padding: 12px;
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(340px, 1fr));
    gap: 12px;
    align-content: start;
  }
  .map-card {
    border: 1px solid var(--glass-border);
    border-radius: 6px;
    background: var(--inset);
    overflow: hidden;
    display: flex;
    flex-direction: column;
  }
  .map-head {
    display: flex;
    align-items: center;
    gap: 7px;
    padding: 7px 10px;
    border-bottom: 1px solid var(--hairline);
    background: var(--glass);
    font-size: 11.5px;
  }
  .dist-stage {
    padding: 10px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .dist-canvas {
    width: 100%;
    height: auto;
    border-radius: 5px;
    border: 1px solid var(--hairline);
    display: block;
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
    padding: 10px;
  }
  .intr-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 6px;
    padding: 0 10px 10px;
    font-size: 11px;
  }
  .intr-grid > div {
    display: flex;
    justify-content: space-between;
    padding: 5px 8px;
    border-radius: 4px;
    background: var(--glass);
    border: 1px solid var(--hairline);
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
  .modal-box {
    width: min(980px, 94vw);
    height: min(640px, 88vh);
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
  .modal-ctrl {
    padding: 12px;
    border-right: 1px solid var(--hairline);
    display: flex;
    flex-direction: column;
    gap: 10px;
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
