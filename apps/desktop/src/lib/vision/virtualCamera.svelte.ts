/**
 * GPU-accelerated Three.js Virtual Camera Studio engine & reactive state.
 *
 * Works 100% offline with zero external network fetches:
 * - 4 built-in test scenes: FRC 2026 REBUILT, FTC 2027 BIOBUZZ, ChArUco Target Studio,
 *   and Macbeth 24-Patch ColorChecker + 18% Neutral Gray Card Studio.
 * - Custom local `.glb`/`.gltf` model loading with live XYZ position, RPY rotation, and scale.
 * - Real GLSL post-process optical distortion shader (Brown-Conrady Pinhole k1..k3 AND
 *   Kannala-Brandt Fisheye k1..k4), Exposure EV, Gain, Kelvin White Balance + Tint, and Noise.
 * - Capped 30/60 FPS render loop that stops completely when hidden or when zero consumers are active.
 */
import type * as ThreeNS from "../3d/three";
import { loadGltfLoader, loadThree } from "../3d/load";
import { loadFrc2026RebuiltFieldMesh, loadFtc2027BiobuzzFieldMesh } from "../3d/studioScene";
import { MeshoptDecoder } from "three/examples/jsm/libs/meshopt_decoder.module.js";
import type { BoardCamera } from "../board/types";
import type { FrameUpdate } from "./cameraStream";
import {
  FRC2026_REBUILT_WELDED_TAGS,
  FRC2026_WELDED_LENGTH,
  FRC2026_WELDED_WIDTH,
  FTC2025_DECODE_TAGS,
  FTC_FIELD_LENGTH,
  FTC_FIELD_WIDTH,
} from "./frc2026Rebuilt";
import { rpyDegToWpiQuat } from "./localizationMath";
import { makeTag36h11Canvas, tag36h11Matrix } from "./tag36h11";

export const VIRTUAL_BOARD_ID = "virtual:studio";
export const VIRTUAL_CAM_ID = "virtual:cam0";

export const VIRTUAL_CAMERA: BoardCamera = {
  id: VIRTUAL_CAM_ID,
  name: "Virtual Camera Studio",
  kind: "topic",
  topic: "virtual.cam0.preview",
  field: "frame",
  live: true,
  styx: {
    camera: VIRTUAL_CAM_ID,
    processed: true,
    state: "running",
    label: "Virtual Camera Studio",
  },
};

export type VirtualSceneKind =
  | "frc2026"
  | "ftc2027"
  | "empty-frc"
  | "empty-ftc"
  | "open-grid"
  | "charuco"
  | "colorchecker";
export type VirtualMotionMode = "manual" | "orbit" | "calib-sweep" | "waypoints";
export type VirtualLensKind = "pinhole" | "fisheye";
export type VirtualLightingPreset = "arena" | "warm" | "cool" | "harsh";

/** Waypoint in WPILib field/world coordinates (x forward m, y left m, z height m, yawDeg heading, speedMps, dwellS). */
export type VirtualWaypoint = {
  id: string;
  x: number;
  y: number;
  z: number;
  yawDeg: number;
  speedMps: number;
  dwellS: number;
};

export type VirtualCamConfig = {
  /** Exposes Virtual Camera Studio as a selectable source across Cameras, Color, Calibration & Pipelines. */
  enabled: boolean;
  scene: VirtualSceneKind;
  width: 640 | 1280 | 1920;
  height: 400 | 800 | 1080;
  fpsCap: 30 | 60;
  // Camera pose in Three.js world (meters & degrees)
  x: number;
  y: number;
  z: number;
  yawDeg: number;
  pitchDeg: number;
  rollDeg: number;
  motionMode: VirtualMotionMode;
  waypoints: VirtualWaypoint[];
  waypointsLoop: boolean;
  waypointsPlaying: boolean;
  // Optical lens model & distortion coefficients
  lensModel: VirtualLensKind;
  hfovDeg: number;
  k1: number;
  k2: number;
  k3: number;
  k4: number;
  // Sensor ISP dials
  exposureEv: number;
  gain: number;
  colorTempK: number;
  tint: number;
  noise: number;
  lighting: VirtualLightingPreset;
  // ChArUco target studio parameters (synced cleanly with Calibration)
  charucoCols: number;
  charucoRows: number;
  charucoSquareMm: number;
  charucoMarkerMm: number;
  // Custom local GLB / GLTF prop
  customModelName: string;
  customModelUrl: string;
  customX: number;
  customY: number;
  customZ: number;
  customRxDeg: number;
  customRyDeg: number;
  customRzDeg: number;
  customScale: number;
};

const STORAGE_KEY = "atlas.virtual_cam.v2";

export const WAYPOINT_PRESETS: Record<"reef-orbit" | "field-diagonal" | "tag-approach", { label: string; points: Omit<VirtualWaypoint, "id">[] }> = {
  "reef-orbit": {
    label: "Reef Orbit",
    points: [
      { x: 2.8, y: 4.03, z: 0.75, yawDeg: 0, speedMps: 1.4, dwellS: 0.4 },
      { x: 4.5, y: 2.3, z: 0.75, yawDeg: 90, speedMps: 1.4, dwellS: 0.3 },
      { x: 6.2, y: 4.03, z: 0.75, yawDeg: 180, speedMps: 1.4, dwellS: 0.4 },
      { x: 4.5, y: 5.75, z: 0.75, yawDeg: -90, speedMps: 1.4, dwellS: 0.3 },
    ],
  },
  "field-diagonal": {
    label: "Field Diagonal",
    points: [
      { x: 2.2, y: 1.6, z: 0.85, yawDeg: 28, speedMps: 2.0, dwellS: 0.5 },
      { x: 8.27, y: 4.03, z: 1.05, yawDeg: 22, speedMps: 2.2, dwellS: 0.4 },
      { x: 14.3, y: 6.45, z: 0.85, yawDeg: -155, speedMps: 2.0, dwellS: 0.6 },
      { x: 8.27, y: 4.03, z: 1.05, yawDeg: -155, speedMps: 2.2, dwellS: 0.3 },
    ],
  },
  "tag-approach": {
    label: "Tag Approach",
    points: [
      { x: 5.2, y: 4.03, z: 0.72, yawDeg: 180, speedMps: 1.2, dwellS: 0.6 },
      { x: 3.1, y: 4.03, z: 0.72, yawDeg: 180, speedMps: 0.9, dwellS: 1.0 },
      { x: 2.1, y: 4.35, z: 0.72, yawDeg: 165, speedMps: 0.8, dwellS: 0.8 },
      { x: 3.4, y: 3.65, z: 0.72, yawDeg: -165, speedMps: 1.0, dwellS: 0.6 },
    ],
  },
};

function makePresetWaypoints(key: keyof typeof WAYPOINT_PRESETS): VirtualWaypoint[] {
  return WAYPOINT_PRESETS[key].points.map((p, i) => ({ ...p, id: `wp-${key}-${i + 1}` }));
}

const DEFAULT_CONFIG: VirtualCamConfig = {
  enabled: false,
  scene: "frc2026",
  width: 1280,
  height: 800,
  fpsCap: 60,
  x: 4.0,
  y: 1.35,
  z: FRC2026_WELDED_WIDTH * 0.5 + 1.8,
  yawDeg: -65,
  pitchDeg: -10,
  rollDeg: 0,
  motionMode: "orbit",
  waypoints: makePresetWaypoints("reef-orbit"),
  waypointsLoop: true,
  waypointsPlaying: true,
  lensModel: "pinhole",
  hfovDeg: 84,
  k1: -0.06,
  k2: 0.015,
  k3: 0,
  k4: 0,
  exposureEv: 0,
  gain: 1.0,
  colorTempK: 5600,
  tint: 0,
  noise: 0.008,
  lighting: "arena",
  charucoCols: 7,
  charucoRows: 5,
  charucoSquareMm: 34,
  charucoMarkerMm: 26,
  customModelName: "",
  customModelUrl: "",
  customX: 0,
  customY: 0,
  customZ: 0,
  customRxDeg: 0,
  customRyDeg: 0,
  customRzDeg: 0,
  customScale: 1.0,
};

function loadSavedConfig(): VirtualCamConfig {
  if (typeof localStorage === "undefined") return { ...DEFAULT_CONFIG };
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return { ...DEFAULT_CONFIG };
    const parsed = JSON.parse(raw) as Partial<VirtualCamConfig>;
    return {
      ...DEFAULT_CONFIG,
      ...parsed,
      // Never restore stale blob: URLs across sessions
      customModelUrl: "",
      customModelName: "",
    };
  } catch {
    return { ...DEFAULT_CONFIG };
  }
}

export const virtualCam = $state<VirtualCamConfig>(loadSavedConfig());

export const virtualRuntime = $state({
  active: false,
  fps: 0,
  webglFailed: false,
  modelLoading: false,
  modelError: "",
});

export function persistVirtualCam() {
  if (typeof localStorage === "undefined") return;
  try {
    const { customModelUrl: _u, customModelName: _n, ...saveable } = virtualCam;
    localStorage.setItem(STORAGE_KEY, JSON.stringify(saveable));
  } catch {
    // ignore quota errors
  }
}

export function resetVirtualPose(scene: VirtualSceneKind = virtualCam.scene) {
  if (scene === "frc2026" || scene === "empty-frc") {
    virtualCam.x = 4.0;
    virtualCam.y = 1.35;
    virtualCam.z = FRC2026_WELDED_WIDTH * 0.5 + 1.8;
    virtualCam.yawDeg = -65;
    virtualCam.pitchDeg = -10;
    virtualCam.rollDeg = 0;
  } else if (scene === "ftc2027" || scene === "empty-ftc") {
    virtualCam.x = FTC_FIELD_LENGTH * 0.25;
    virtualCam.y = 0.85;
    virtualCam.z = FTC_FIELD_WIDTH * 0.78;
    virtualCam.yawDeg = -45;
    virtualCam.pitchDeg = -16;
    virtualCam.rollDeg = 0;
  } else if (scene === "open-grid") {
    virtualCam.x = 0;
    virtualCam.y = 1.1;
    virtualCam.z = 2.8;
    virtualCam.yawDeg = 0;
    virtualCam.pitchDeg = -12;
    virtualCam.rollDeg = 0;
  } else if (scene === "charuco") {
    virtualCam.x = 0;
    virtualCam.y = 0.72;
    virtualCam.z = 0.82;
    virtualCam.yawDeg = 0;
    virtualCam.pitchDeg = -4;
    virtualCam.rollDeg = 0;
  } else {
    virtualCam.x = 0;
    virtualCam.y = 0.75;
    virtualCam.z = 0.72;
    virtualCam.yawDeg = 0;
    virtualCam.pitchDeg = 0;
    virtualCam.rollDeg = 0;
  }
  persistVirtualCam();
}

export function applyWaypointPreset(key: keyof typeof WAYPOINT_PRESETS) {
  virtualCam.waypoints = makePresetWaypoints(key);
  virtualCam.motionMode = "waypoints";
  virtualCam.waypointsPlaying = true;
  virtualEngine.resetWaypointClock();
  persistVirtualCam();
}

export function addCurrentPoseWaypoint() {
  const fieldW = virtualCam.scene === "ftc2027" || virtualCam.scene === "empty-ftc"
    ? FTC_FIELD_WIDTH
    : virtualCam.scene === "frc2026" || virtualCam.scene === "empty-frc"
      ? FRC2026_WELDED_WIDTH
      : 0;
  const wpiX = Number(virtualCam.x.toFixed(2));
  const wpiY = Number((fieldW > 0 ? fieldW - virtualCam.z : -virtualCam.z).toFixed(2));
  const wpiZ = Number(virtualCam.y.toFixed(2));
  const wpiYaw = Number((((virtualCam.yawDeg + 90 + 540) % 360) - 180).toFixed(1));
  const wp: VirtualWaypoint = {
    id: `wp-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
    x: wpiX,
    y: wpiY,
    z: wpiZ,
    yawDeg: wpiYaw,
    speedMps: 1.5,
    dwellS: 0.4,
  };
  virtualCam.waypoints = [...virtualCam.waypoints, wp];
  persistVirtualCam();
}

export function setVirtualResolution(res: "640x400" | "1280x800" | "1920x1080") {
  if (res === "1920x1080") {
    virtualCam.width = 1920;
    virtualCam.height = 1080;
  } else if (res === "1280x800") {
    virtualCam.width = 1280;
    virtualCam.height = 800;
  } else {
    virtualCam.width = 640;
    virtualCam.height = 400;
  }
  persistVirtualCam();
}

export function applyVirtualOpticsPreset(preset: "rectilinear" | "raze150" | "wide-barrel") {
  if (preset === "rectilinear") {
    virtualCam.lensModel = "pinhole";
    virtualCam.hfovDeg = 78;
    virtualCam.k1 = 0;
    virtualCam.k2 = 0;
    virtualCam.k3 = 0;
    virtualCam.k4 = 0;
  } else if (preset === "raze150") {
    virtualCam.lensModel = "fisheye";
    virtualCam.hfovDeg = 122;
    virtualCam.k1 = -0.04;
    virtualCam.k2 = 0.012;
    virtualCam.k3 = -0.002;
    virtualCam.k4 = 0;
  } else {
    virtualCam.lensModel = "pinhole";
    virtualCam.hfovDeg = 102;
    virtualCam.k1 = -0.22;
    virtualCam.k2 = 0.065;
    virtualCam.k3 = -0.01;
    virtualCam.k4 = 0;
  }
  persistVirtualCam();
}

export function loadCustomVirtualModelFile(file: File) {
  if (virtualCam.customModelUrl && virtualCam.customModelUrl.startsWith("blob:")) {
    URL.revokeObjectURL(virtualCam.customModelUrl);
  }
  virtualCam.customModelName = file.name;
  virtualCam.customModelUrl = URL.createObjectURL(file);
  virtualCam.customX = 0;
  virtualCam.customY = 0;
  virtualCam.customZ = 0;
  virtualCam.customRxDeg = 0;
  virtualCam.customRyDeg = 0;
  virtualCam.customRzDeg = 0;
  virtualCam.customScale = 1.0;
}

export function clearCustomVirtualModel() {
  if (virtualCam.customModelUrl && virtualCam.customModelUrl.startsWith("blob:")) {
    URL.revokeObjectURL(virtualCam.customModelUrl);
  }
  virtualCam.customModelName = "";
  virtualCam.customModelUrl = "";
}

/** Computes exact mathematical camera intrinsics & H/V/D FOV for the active Virtual Camera config. */
export function computeVirtualIntrinsics() {
  const w = virtualCam.width;
  const h = virtualCam.height;
  const hfovRad = (Math.max(25, Math.min(155, virtualCam.hfovDeg)) * Math.PI) / 180;
  const fx =
    virtualCam.lensModel === "fisheye"
      ? (w * 0.5) / Math.max(0.1, hfovRad * 0.5)
      : (w * 0.5) / Math.tan(hfovRad * 0.5);
  const fy = fx;
  const cx = w * 0.5;
  const cy = h * 0.5;
  const vfovDeg =
    virtualCam.lensModel === "fisheye"
      ? ((2 * (h * 0.5)) / fy) * (180 / Math.PI)
      : 2 * Math.atan((h * 0.5) / fy) * (180 / Math.PI);
  const dfovDeg =
    virtualCam.lensModel === "fisheye"
      ? ((2 * Math.hypot(w * 0.5, h * 0.5)) / fx) * (180 / Math.PI)
      : 2 * Math.atan(Math.hypot(w * 0.5, h * 0.5) / fx) * (180 / Math.PI);
  return {
    width: w,
    height: h,
    lens: virtualCam.lensModel,
    fx,
    fy,
    cx,
    cy,
    k1: virtualCam.k1,
    k2: virtualCam.k2,
    k3: virtualCam.k3,
    k4: virtualCam.k4,
    hfovDeg: virtualCam.hfovDeg,
    vfovDeg,
    dfovDeg,
  };
}

/** Exact Macbeth ColorChecker 24-Patch sRGB reference colors (6 cols x 4 rows, top-left to bottom-right). */
const MACBETH_24_SRGB: readonly string[] = [
  "#735244", "#c29682", "#627a9d", "#576c43", "#8580b1", "#67bdaa",
  "#d67e2c", "#505ba6", "#c15a63", "#5e3c6c", "#9dbc40", "#e0a32e",
  "#383d96", "#469449", "#af363c", "#e7c71f", "#bb5695", "#0885a1",
  "#f3f3f2", "#c8c8c8", "#a0a0a0", "#7a7a79", "#555555", "#343434",
];

/** Converts color temperature in Kelvin (2500..8500) to white-balance RGB multipliers relative to 5600K. */
function kelvinRgbGain(kelvin: number, tint: number): [number, number, number] {
  const k = Math.max(2000, Math.min(10000, kelvin)) / 100;
  let r: number, g: number, b: number;
  if (k <= 66) {
    r = 255;
    g = Math.max(0, Math.min(255, 99.4708025861 * Math.log(k) - 161.1195681661));
    b = k <= 19 ? 0 : Math.max(0, Math.min(255, 138.5177312231 * Math.log(k - 10) - 305.0447927307));
  } else {
    r = Math.max(0, Math.min(255, 329.698727446 * Math.pow(k - 60, -0.1332047592)));
    g = Math.max(0, Math.min(255, 288.1221695283 * Math.pow(k - 60, -0.0755148492)));
    b = 255;
  }
  // Normalize against D56 neutral white and apply green/magenta tint
  const nr = (r / 255) * (1 + tint * 0.08);
  const ng = (g / 255) * (1 - tint * 0.16);
  const nb = (b / 255) * (1 + tint * 0.08);
  const mean = (nr + ng + nb) / 3 || 1;
  return [nr / mean, ng / mean, nb / mean];
}

function makeCharucoCanvas(cols: number, rows: number, squareMm: number, markerMm: number): HTMLCanvasElement {
  const c = Math.max(4, Math.min(14, Math.round(cols)));
  const r = Math.max(3, Math.min(12, Math.round(rows)));
  const pad = 48;
  const cellPx = Math.floor(Math.min(1400 / c, 1000 / r));
  const cv = document.createElement("canvas");
  cv.width = c * cellPx + pad * 2;
  cv.height = r * cellPx + pad * 2;
  const ctx = cv.getContext("2d")!;
  ctx.fillStyle = "#f8fafc";
  ctx.fillRect(0, 0, cv.width, cv.height);
  const ratio = Math.max(0.45, Math.min(0.88, markerMm / Math.max(1, squareMm)));
  let tagId = 0;
  for (let row = 0; row < r; row++) {
    for (let col = 0; col < c; col++) {
      const x = pad + col * cellPx;
      const y = pad + row * cellPx;
      if ((row + col) % 2 === 0) {
        ctx.fillStyle = "#0b0d12";
        ctx.fillRect(x, y, cellPx, cellPx);
      } else {
        const mat = tag36h11Matrix(tagId++);
        // Inside 10x10 matrix, indices 1..=8 form the 8x8 black-bordered tag
        const mPx = cellPx * ratio;
        const ox = x + (cellPx - mPx) * 0.5;
        const oy = y + (cellPx - mPx) * 0.5;
        const sub = mPx / 8;
        for (let py = 0; py < 8; py++) {
          for (let px = 0; px < 8; px++) {
            const isWhite = Boolean(mat[py + 1]?.[px + 1]);
            ctx.fillStyle = isWhite ? "#ffffff" : "#0b0d12";
            ctx.fillRect(ox + px * sub, oy + py * sub, sub + 0.4, sub + 0.4);
          }
        }
      }
    }
  }
  ctx.strokeStyle = "#cbd5e1";
  ctx.lineWidth = 4;
  ctx.strokeRect(10, 10, cv.width - 20, cv.height - 20);
  return cv;
}

function makeColorCheckerCanvas(): HTMLCanvasElement {
  const cv = document.createElement("canvas");
  cv.width = 1280;
  cv.height = 840;
  const ctx = cv.getContext("2d")!;
  // Matte charcoal studio card surround
  ctx.fillStyle = "#16191f";
  ctx.fillRect(0, 0, cv.width, cv.height);

  // Left 72%: Macbeth 24-Patch 6x4 chart
  const padX = 36;
  const padY = 44;
  const gap = 16;
  const patchW = 128;
  const patchH = 128;
  for (let r = 0; r < 4; r++) {
    for (let c = 0; c < 6; c++) {
      const idx = r * 6 + c;
      ctx.fillStyle = MACBETH_24_SRGB[idx]!;
      ctx.fillRect(padX + c * (patchW + gap), padY + r * (patchH + gap), patchW, patchH);
    }
  }

  // Right 24%: 18% Neutral Gray Card + White/Black balance reference strips
  const gx = padX + 6 * (patchW + gap) + 24;
  const gw = cv.width - gx - 36;
  ctx.fillStyle = "#777777"; // 18% reflectance neutral gray in sRGB (~119/255)
  ctx.fillRect(gx, padY, gw, 380);
  ctx.fillStyle = "#f2f2f2";
  ctx.fillRect(gx, padY + 400, gw, 76);
  ctx.fillStyle = "#262626";
  ctx.fillRect(gx, padY + 492, gw, 76);

  // Crisp studio fiducial text
  ctx.fillStyle = "#94a3b8";
  ctx.font = "600 22px monospace";
  ctx.fillText("PROMETHEUS COLORCHECKER 24 · D56 REFERENCE", padX, cv.height - 80);
  ctx.fillStyle = "#e2e8f0";
  ctx.font = "600 20px monospace";
  ctx.fillText("18% GRAY", gx + 20, padY + 38);
  ctx.fillStyle = "#111827";
  ctx.fillText("WHITE 95%", gx + 20, padY + 446);
  ctx.fillStyle = "#cbd5e1";
  ctx.fillText("BLACK 4%", gx + 20, padY + 538);
  return cv;
}

const POST_VERT = /* glsl */ `
  varying vec2 vUv;
  void main() {
    vUv = uv;
    gl_Position = vec4(position.xy, 0.0, 1.0);
  }
`;

const POST_FRAG = /* glsl */ `
  precision highp float;
  uniform sampler2D uScene;
  uniform int uLensModel;       // 0 = pinhole (Brown-Conrady), 1 = fisheye (Kannala-Brandt)
  uniform float uTanHalfH;      // tan(renderHfov / 2) of offscreen rectilinear perspective camera
  uniform float uRenderAspect;  // width / height
  uniform float uTargetHfovRad; // configured hfov in radians
  uniform vec4 uK;              // (k1, k2, k3, k4)
  uniform float uExposureMul;
  uniform vec3 uWbGain;
  uniform float uNoiseAmp;
  uniform float uTime;
  varying vec2 vUv;

  float hash12(vec2 p) {
    vec3 p3 = fract(vec3(p.xyx) * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
  }

  void main() {
    // Normalized sensor coords in [-1, 1] x [-1/aspect, 1/aspect]
    vec2 ndc = (vUv - 0.5) * 2.0;
    vec2 p = vec2(ndc.x, ndc.y / uRenderAspect);

    vec2 sampleUv;
    bool valid = true;

    if (uLensModel == 1) {
      // Kannala-Brandt Fisheye: pixel radius -> theta_d -> invert theta_d(theta) -> rectilinear ray
      float thetaMax = uTargetHfovRad * 0.5;
      vec2 md = p * thetaMax;
      float thetaD = length(md);
      float theta = thetaD;
      for (int i = 0; i < 6; i++) {
        float t2 = theta * theta;
        float f = theta * (1.0 + t2 * (uK.x + t2 * (uK.y + t2 * (uK.z + t2 * uK.w)))) - thetaD;
        float df = 1.0 + t2 * (3.0 * uK.x + t2 * (5.0 * uK.y + t2 * (7.0 * uK.z + t2 * 9.0 * uK.w)));
        theta -= f / max(0.05, df);
      }
      if (theta > 1.50) {
        valid = false;
      } else {
        float scale = thetaD > 1e-5 ? (tan(theta) / thetaD) : 1.0;
        vec2 rect = md * scale;
        vec2 rectNdc = vec2(rect.x / uTanHalfH, (rect.y * uRenderAspect) / uTanHalfH);
        sampleUv = rectNdc * 0.5 + 0.5;
      }
    } else {
      // Brown-Conrady Pinhole: scale by target tan(hfov/2) and apply radial distortion
      float targetTan = tan(uTargetHfovRad * 0.5);
      vec2 x = p * targetTan;
      float r2 = dot(x, x);
      float r4 = r2 * r2;
      float r6 = r4 * r2;
      float radial = 1.0 + uK.x * r2 + uK.y * r4 + uK.z * r6;
      vec2 xd = x * radial;
      vec2 rectNdc = vec2(xd.x / uTanHalfH, (xd.y * uRenderAspect) / uTanHalfH);
      sampleUv = rectNdc * 0.5 + 0.5;
    }

    if (!valid || sampleUv.x < 0.0 || sampleUv.x > 1.0 || sampleUv.y < 0.0 || sampleUv.y > 1.0) {
      gl_FragColor = vec4(0.02, 0.025, 0.035, 1.0);
      return;
    }

    vec3 col = texture2D(uScene, sampleUv).rgb;
    // Apply exposure EV, gain, and Kelvin WB + tint in linear-ish optical space
    col *= uExposureMul * uWbGain;
    // Subtle sensor shot + read noise
    if (uNoiseAmp > 0.0001) {
      float n1 = hash12(vUv * 1024.0 + vec2(uTime * 13.7, uTime * 7.3)) - 0.5;
      float n2 = hash12(vUv * 1024.0 + vec2(uTime * 19.1, uTime * 3.9)) - 0.5;
      float n3 = hash12(vUv * 1024.0 + vec2(uTime * 5.3, uTime * 29.7)) - 0.5;
      col += vec3(n1, n2, n3) * uNoiseAmp * (0.4 + 0.8 * sqrt(max(col, vec3(0.0))));
    }
    // Gentle highlight roll-off (Reinhard soft clip)
    col = max(col, vec3(0.0));
    col = col / (1.0 + 0.12 * col);
    gl_FragColor = vec4(clamp(col, 0.0, 1.0), 1.0);
  }
`;

export type VirtualCharucoSample = {
  width: number;
  height: number;
  detected: boolean;
  acceptable: boolean;
  reason: string | null;
  corners: [number, number][];
  outline: [number, number][];
  tiltDeg: number;
  cameraFromTarget: {
    translation: { x: number; y: number; z: number };
    rotation: { w: number; x: number; y: number; z: number };
  };
};

// ---- Shared Singleton GPU Renderer (renders ONLY while visible & subscribed) ----
type FrameListener = (u: FrameUpdate) => void;
export type CanvasFrameListener = (canvas: HTMLCanvasElement, width: number, height: number, fps: number, timestampNs: number) => void;

class VirtualCameraEngine {
  private THREE: typeof ThreeNS | null = null;
  private renderer: ThreeNS.WebGLRenderer | null = null;
  private rt: ThreeNS.WebGLRenderTarget | null = null;
  private scene: ThreeNS.Scene | null = null;
  private cam: ThreeNS.PerspectiveCamera | null = null;
  private postScene: ThreeNS.Scene | null = null;
  private postCam: ThreeNS.OrthographicCamera | null = null;
  private postMat: ThreeNS.ShaderMaterial | null = null;
  private sceneGroup: ThreeNS.Group | null = null;
  private customGroup: ThreeNS.Group | null = null;
  private keyLight: ThreeNS.DirectionalLight | null = null;
  private fillLight: ThreeNS.DirectionalLight | null = null;
  private hemiLight: ThreeNS.HemisphereLight | null = null;

  private builtSceneKey = "";
  private loadedCustomUrl = "";
  private activeHost: HTMLElement | null = null;
  private listeners = new Set<FrameListener>();
  private canvasListeners = new Set<CanvasFrameListener>();
  private raf = 0;
  private starting = false;
  private disposed = false;
  private lastDrawMs = 0;
  private lastEmitMs = 0;
  private recentFrames: number[] = [];
  private renderW = 0;
  private renderH = 0;
  private animT = 0;
  private waypointClock = 0;
  private lastStepMs = 0;
  private frameSeq = 0;

  // Keyboard state when Studio viewport is focused
  public heldKeys = new Set<string>();

  getCanvas(): HTMLCanvasElement | null {
    return this.renderer?.domElement ?? null;
  }

  resetWaypointClock() {
    this.waypointClock = 0;
  }

  subscribeCanvas(fn: CanvasFrameListener): () => void {
    this.canvasListeners.add(fn);
    void this.ensureStarted().then(() => this.kickLoop());
    return () => {
      this.canvasListeners.delete(fn);
      this.checkIdleStop();
    };
  }

  async attachHost(host: HTMLElement): Promise<void> {
    this.activeHost = host;
    await this.ensureStarted();
    if (this.renderer && this.activeHost === host) {
      const dom = this.renderer.domElement;
      dom.style.width = "100%";
      dom.style.height = "100%";
      dom.style.objectFit = "contain";
      dom.style.display = "block";
      if (dom.parentElement !== host) {
        host.innerHTML = "";
        host.appendChild(dom);
      }
    }
    this.kickLoop();
  }

  detachHost(host: HTMLElement) {
    if (this.activeHost === host) {
      if (this.renderer?.domElement.parentElement === host) {
        this.renderer.domElement.remove();
      }
      this.activeHost = null;
      this.checkIdleStop();
    }
  }

  subscribe(fn: FrameListener): () => void {
    this.listeners.add(fn);
    void this.ensureStarted().then(() => this.kickLoop());
    return () => {
      this.listeners.delete(fn);
      this.checkIdleStop();
    };
  }

  private isNeeded(): boolean {
    return this.activeHost !== null || this.listeners.size > 0 || this.canvasListeners.size > 0;
  }

  private checkIdleStop() {
    if (!this.isNeeded()) {
      if (this.raf) {
        cancelAnimationFrame(this.raf);
        this.raf = 0;
      }
      virtualRuntime.active = false;
      virtualRuntime.fps = 0;
    }
  }

  private async ensureStarted(): Promise<void> {
    if (this.renderer || this.starting) return;
    this.starting = true;
    try {
      const THREE = await loadThree();
      this.THREE = THREE;
      const renderer = new THREE.WebGLRenderer({
        antialias: true,
        preserveDrawingBuffer: true,
        powerPreference: "high-performance",
      });
      renderer.outputColorSpace = THREE.SRGBColorSpace;
      renderer.setPixelRatio(1);
      this.renderer = renderer;

      const scene = new THREE.Scene();
      scene.background = new THREE.Color(0xdbe3ee);
      this.scene = scene;

      const hemi = new THREE.HemisphereLight(0xf8fafc, 0x334155, 0.95);
      const key = new THREE.DirectionalLight(0xffffff, 1.35);
      key.position.set(5, 9, 6);
      const fill = new THREE.DirectionalLight(0xdbeafe, 0.55);
      fill.position.set(-6, 5, -4);
      scene.add(hemi, key, fill);
      this.hemiLight = hemi;
      this.keyLight = key;
      this.fillLight = fill;

      const sceneGroup = new THREE.Group();
      const customGroup = new THREE.Group();
      scene.add(sceneGroup, customGroup);
      this.sceneGroup = sceneGroup;
      this.customGroup = customGroup;

      // Wide 148° rectilinear offscreen perspective camera so even extreme fisheye/barrel distortion samples cleanly.
      const cam = new THREE.PerspectiveCamera(110, 16 / 10, 0.03, 80);
      this.cam = cam;

      const postScene = new THREE.Scene();
      const postCam = new THREE.OrthographicCamera(-1, 1, 1, -1, 0, 1);
      const postMat = new THREE.ShaderMaterial({
        vertexShader: POST_VERT,
        fragmentShader: POST_FRAG,
        uniforms: {
          uScene: { value: null },
          uLensModel: { value: 0 },
          uTanHalfH: { value: Math.tan((132 * Math.PI) / 360) },
          uRenderAspect: { value: 16 / 10 },
          uTargetHfovRad: { value: (84 * Math.PI) / 180 },
          uK: { value: new THREE.Vector4(0, 0, 0, 0) },
          uExposureMul: { value: 1.0 },
          uWbGain: { value: new THREE.Vector3(1, 1, 1) },
          uNoiseAmp: { value: 0.008 },
          uTime: { value: 0 },
        },
        depthTest: false,
        depthWrite: false,
      });
      const quad = new THREE.Mesh(new THREE.PlaneGeometry(2, 2), postMat);
      postScene.add(quad);
      this.postScene = postScene;
      this.postCam = postCam;
      this.postMat = postMat;

      this.resizeTargets(virtualCam.width, virtualCam.height);
      virtualRuntime.webglFailed = false;
    } catch {
      virtualRuntime.webglFailed = true;
    } finally {
      this.starting = false;
    }
  }

  private resizeTargets(w: number, h: number) {
    if (!this.THREE || !this.renderer || !this.cam || !this.postMat) return;
    if (this.renderW === w && this.renderH === h && this.rt) return;
    this.renderW = w;
    this.renderH = h;
    this.renderer.setSize(w, h, false);
    this.rt?.dispose();
    // Oversample offscreen render target slightly (1.25x) so distorted borders stay crisp.
    const rw = Math.round(w * 1.25);
    const rh = Math.round(h * 1.25);
    this.rt = new this.THREE.WebGLRenderTarget(rw, rh, {
      minFilter: this.THREE.LinearFilter,
      magFilter: this.THREE.LinearFilter,
      wrapS: this.THREE.ClampToEdgeWrapping,
      wrapT: this.THREE.ClampToEdgeWrapping,
    });
    this.postMat.uniforms.uScene!.value = this.rt.texture;
    const aspect = w / Math.max(1, h);
    this.postMat.uniforms.uRenderAspect!.value = aspect;
    // Choose a rectilinear render HFOV generously wider than the target lens so barrel/fisheye never clips.
    const renderHfovRad = (140 * Math.PI) / 180;
    const tanHalfH = Math.tan(renderHfovRad * 0.5);
    const renderVfovDeg = (2 * Math.atan(tanHalfH / aspect) * 180) / Math.PI;
    this.cam.aspect = aspect;
    this.cam.fov = renderVfovDeg;
    this.cam.updateProjectionMatrix();
    this.postMat.uniforms.uTanHalfH!.value = tanHalfH;
  }

  private applyLighting(preset: VirtualLightingPreset) {
    if (!this.scene || !this.hemiLight || !this.keyLight || !this.fillLight || !this.THREE) return;
    if (preset === "warm") {
      this.scene.background = new this.THREE.Color(0xe9dfd2);
      this.hemiLight.color.setHex(0xffedd5);
      this.hemiLight.groundColor.setHex(0x44403c);
      this.hemiLight.intensity = 0.9;
      this.keyLight.color.setHex(0xffcf99);
      this.keyLight.intensity = 1.45;
      this.fillLight.color.setHex(0xfde68a);
      this.fillLight.intensity = 0.45;
    } else if (preset === "cool") {
      this.scene.background = new this.THREE.Color(0xd7e4f2);
      this.hemiLight.color.setHex(0xe0f2fe);
      this.hemiLight.groundColor.setHex(0x1e293b);
      this.hemiLight.intensity = 1.0;
      this.keyLight.color.setHex(0xdbeafe);
      this.keyLight.intensity = 1.35;
      this.fillLight.color.setHex(0xbae6fd);
      this.fillLight.intensity = 0.65;
    } else if (preset === "harsh") {
      this.scene.background = new this.THREE.Color(0xcbd5e1);
      this.hemiLight.color.setHex(0xffffff);
      this.hemiLight.groundColor.setHex(0x0f172a);
      this.hemiLight.intensity = 0.45;
      this.keyLight.color.setHex(0xffffff);
      this.keyLight.intensity = 2.25;
      this.fillLight.color.setHex(0x94a3b8);
      this.fillLight.intensity = 0.2;
    } else {
      // Arena neutral daylight
      this.scene.background = new this.THREE.Color(0xdde5f0);
      this.hemiLight.color.setHex(0xf8fafc);
      this.hemiLight.groundColor.setHex(0x334155);
      this.hemiLight.intensity = 0.95;
      this.keyLight.color.setHex(0xffffff);
      this.keyLight.intensity = 1.35;
      this.fillLight.color.setHex(0xe2e8f0);
      this.fillLight.intensity = 0.55;
    }
  }

  private clearGroup(grp: ThreeNS.Group) {
    while (grp.children.length > 0) {
      const child = grp.children[0]!;
      grp.remove(child);
    }
  }

  private addWpilibTagMeshes(
    THREE: typeof ThreeNS,
    list: readonly { id: number; x: number; y: number; z: number; roll: number; pitch: number; yaw: number }[],
    fieldW: number,
    sideM: number,
  ) {
    if (!this.sceneGroup) return;
    const plateGeo = new THREE.PlaneGeometry(sideM, sideM);
    const backGeo = new THREE.BoxGeometry(0.016, sideM * 1.12, sideM * 1.12);
    const backMat = new THREE.MeshStandardMaterial({ color: 0x111827, roughness: 0.45, metalness: 0.6 });
    for (const t of list) {
      const tex = new THREE.CanvasTexture(makeTag36h11Canvas(t.id, 32));
      tex.colorSpace = THREE.SRGBColorSpace;
      tex.magFilter = THREE.NearestFilter;
      tex.minFilter = THREE.NearestFilter;
      tex.generateMipmaps = false;
      const node = new THREE.Group();
      // Exact WPILib Blue-origin convention matching Field3DWorkspace.svelte: (x, z_up, fieldW - y_wpi)
      node.position.set(t.x, t.z, fieldW - t.y);
      const q = rpyDegToWpiQuat(t.roll, t.pitch, t.yaw);
      node.quaternion.set(q.X, q.Z, -q.Y, q.W);

      const plate = new THREE.Mesh(
        plateGeo,
        new THREE.MeshBasicMaterial({ map: tex }),
      );
      plate.rotation.y = Math.PI / 2;
      plate.position.x = 0.009;
      const backing = new THREE.Mesh(backGeo, backMat);
      node.add(backing, plate);
      this.sceneGroup.add(node);
    }
  }

  private async syncScene() {
    if (!this.THREE || !this.sceneGroup) return;
    const THREE = this.THREE;
    const key =
      virtualCam.scene === "charuco"
        ? `charuco:${virtualCam.charucoCols}x${virtualCam.charucoRows}:${virtualCam.charucoSquareMm}:${virtualCam.charucoMarkerMm}`
        : virtualCam.scene;
    if (key === this.builtSceneKey) return;
    this.builtSceneKey = key;
    this.clearGroup(this.sceneGroup);

    const isFrc = virtualCam.scene === "frc2026" || virtualCam.scene === "empty-frc";
    const isFtc = virtualCam.scene === "ftc2027" || virtualCam.scene === "empty-ftc";
    const floorCx = isFrc ? FRC2026_WELDED_LENGTH * 0.5 : isFtc ? FTC_FIELD_LENGTH * 0.5 : 0;
    const floorCz = isFrc ? FRC2026_WELDED_WIDTH * 0.5 : isFtc ? FTC_FIELD_WIDTH * 0.5 : 0;

    // Subtle studio floor centered beneath active field / origin
    const floor = new THREE.Mesh(
      new THREE.PlaneGeometry(48, 48),
      new THREE.MeshStandardMaterial({ color: 0x334155, roughness: 0.92, metalness: 0.04 }),
    );
    floor.rotation.x = -Math.PI / 2;
    floor.position.set(floorCx, -0.008, floorCz);
    this.sceneGroup.add(floor);

    if (virtualCam.scene === "frc2026") {
      try {
        const model = await loadFrc2026RebuiltFieldMesh();
        if (this.builtSceneKey !== key) return;
        if (model) this.sceneGroup.add(model);
      } catch {
        // Fallback carpet
      }
      // Official 36h11 FRC 2026 AprilTags at exact WPILib Blue-origin poses
      this.addWpilibTagMeshes(THREE, FRC2026_REBUILT_WELDED_TAGS, FRC2026_WELDED_WIDTH, 0.206);
    } else if (virtualCam.scene === "empty-frc") {
      const carpet = new THREE.Mesh(
        new THREE.PlaneGeometry(FRC2026_WELDED_LENGTH, FRC2026_WELDED_WIDTH),
        new THREE.MeshStandardMaterial({ color: 0x263244, roughness: 0.9 }),
      );
      carpet.rotation.x = -Math.PI / 2;
      carpet.position.set(FRC2026_WELDED_LENGTH * 0.5, 0.001, FRC2026_WELDED_WIDTH * 0.5);
      this.sceneGroup.add(carpet);
      const grid = new THREE.GridHelper(18, 18, 0x64748b, 0x475569);
      grid.position.set(FRC2026_WELDED_LENGTH * 0.5, 0.003, FRC2026_WELDED_WIDTH * 0.5);
      this.sceneGroup.add(grid);
      const blueWall = new THREE.Mesh(
        new THREE.BoxGeometry(0.06, 1.05, FRC2026_WELDED_WIDTH),
        new THREE.MeshStandardMaterial({ color: 0x2563eb, transparent: true, opacity: 0.35 }),
      );
      blueWall.position.set(-0.03, 0.525, FRC2026_WELDED_WIDTH * 0.5);
      const redWall = new THREE.Mesh(
        new THREE.BoxGeometry(0.06, 1.05, FRC2026_WELDED_WIDTH),
        new THREE.MeshStandardMaterial({ color: 0xdc2626, transparent: true, opacity: 0.35 }),
      );
      redWall.position.set(FRC2026_WELDED_LENGTH + 0.03, 0.525, FRC2026_WELDED_WIDTH * 0.5);
      this.sceneGroup.add(blueWall, redWall);
      this.addWpilibTagMeshes(THREE, FRC2026_REBUILT_WELDED_TAGS, FRC2026_WELDED_WIDTH, 0.206);
    } else if (virtualCam.scene === "ftc2027") {
      try {
        const model = await loadFtc2027BiobuzzFieldMesh();
        if (this.builtSceneKey !== key) return;
        if (model) {
          // FTC BIOBUZZ GLB is already upright and centered at origin; place at WPILib field center (L/2, 0, W/2).
          model.position.set(FTC_FIELD_LENGTH * 0.5, 0, FTC_FIELD_WIDTH * 0.5);
          this.sceneGroup.add(model);
        }
      } catch {
        const foam = new THREE.Mesh(
          new THREE.PlaneGeometry(FTC_FIELD_LENGTH, FTC_FIELD_WIDTH),
          new THREE.MeshStandardMaterial({ color: 0x475569, roughness: 0.85 }),
        );
        foam.rotation.x = -Math.PI / 2;
        foam.position.set(FTC_FIELD_LENGTH * 0.5, 0.001, FTC_FIELD_WIDTH * 0.5);
        this.sceneGroup.add(foam);
      }
      this.addWpilibTagMeshes(THREE, FTC2025_DECODE_TAGS, FTC_FIELD_WIDTH, 0.16);
    } else if (virtualCam.scene === "empty-ftc") {
      const foam = new THREE.Mesh(
        new THREE.PlaneGeometry(FTC_FIELD_LENGTH, FTC_FIELD_WIDTH),
        new THREE.MeshStandardMaterial({ color: 0x475569, roughness: 0.88 }),
      );
      foam.rotation.x = -Math.PI / 2;
      foam.position.set(FTC_FIELD_LENGTH * 0.5, 0.001, FTC_FIELD_WIDTH * 0.5);
      this.sceneGroup.add(foam);
      const grid = new THREE.GridHelper(FTC_FIELD_LENGTH, 6, 0x94a3b8, 0x64748b);
      grid.position.set(FTC_FIELD_LENGTH * 0.5, 0.003, FTC_FIELD_WIDTH * 0.5);
      this.sceneGroup.add(grid);
      const wallMat = new THREE.MeshStandardMaterial({ color: 0x94a3b8, transparent: true, opacity: 0.25 });
      const wallH = 0.305;
      const w1 = new THREE.Mesh(new THREE.BoxGeometry(FTC_FIELD_LENGTH, wallH, 0.02), wallMat);
      w1.position.set(FTC_FIELD_LENGTH * 0.5, wallH * 0.5, 0);
      const w2 = w1.clone();
      w2.position.set(FTC_FIELD_LENGTH * 0.5, wallH * 0.5, FTC_FIELD_WIDTH);
      const w3 = new THREE.Mesh(new THREE.BoxGeometry(0.02, wallH, FTC_FIELD_WIDTH), wallMat);
      w3.position.set(0, wallH * 0.5, FTC_FIELD_WIDTH * 0.5);
      const w4 = w3.clone();
      w4.position.set(FTC_FIELD_LENGTH, wallH * 0.5, FTC_FIELD_WIDTH * 0.5);
      this.sceneGroup.add(w1, w2, w3, w4);
      this.addWpilibTagMeshes(THREE, FTC2025_DECODE_TAGS, FTC_FIELD_WIDTH, 0.16);
    } else if (virtualCam.scene === "open-grid") {
      const grid = new THREE.GridHelper(32, 32, 0x94a3b8, 0x64748b);
      grid.position.set(0, 0.002, 0);
      const axes = new THREE.AxesHelper(0.75);
      axes.position.set(0, 0.01, 0);
      this.sceneGroup.add(grid, axes);
    } else if (virtualCam.scene === "charuco") {
      const boardW = (virtualCam.charucoCols * virtualCam.charucoSquareMm) / 1000;
      const boardH = (virtualCam.charucoRows * virtualCam.charucoSquareMm) / 1000;
      const cv = makeCharucoCanvas(
        virtualCam.charucoCols,
        virtualCam.charucoRows,
        virtualCam.charucoSquareMm,
        virtualCam.charucoMarkerMm,
      );
      const tex = new THREE.CanvasTexture(cv);
      tex.colorSpace = THREE.SRGBColorSpace;
      tex.anisotropy = 4;
      const boardMesh = new THREE.Mesh(
        new THREE.BoxGeometry(boardW + 0.04, boardH + 0.04, 0.008),
        [
          new THREE.MeshStandardMaterial({ color: 0x94a3b8 }),
          new THREE.MeshStandardMaterial({ color: 0x94a3b8 }),
          new THREE.MeshStandardMaterial({ color: 0x94a3b8 }),
          new THREE.MeshStandardMaterial({ color: 0x94a3b8 }),
          new THREE.MeshStandardMaterial({ map: tex, roughness: 0.65, metalness: 0.0 }),
          new THREE.MeshStandardMaterial({ color: 0x475569 }),
        ],
      );
      boardMesh.name = "virtual-charuco-board";
      boardMesh.position.set(0, 0.72, 0);
      this.sceneGroup.add(boardMesh);

      // Stand pedestal
      const post = new THREE.Mesh(
        new THREE.CylinderGeometry(0.014, 0.018, 0.72, 16),
        new THREE.MeshStandardMaterial({ color: 0x1e293b, metalness: 0.6, roughness: 0.4 }),
      );
      post.position.set(0, 0.36, -0.02);
      this.sceneGroup.add(post);
    } else if (virtualCam.scene === "colorchecker") {
      const cv = makeColorCheckerCanvas();
      const tex = new THREE.CanvasTexture(cv);
      tex.colorSpace = THREE.SRGBColorSpace;
      const card = new THREE.Mesh(
        new THREE.BoxGeometry(0.64, 0.42, 0.008),
        [
          new THREE.MeshStandardMaterial({ color: 0x1e293b }),
          new THREE.MeshStandardMaterial({ color: 0x1e293b }),
          new THREE.MeshStandardMaterial({ color: 0x1e293b }),
          new THREE.MeshStandardMaterial({ color: 0x1e293b }),
          new THREE.MeshStandardMaterial({ map: tex, roughness: 0.78, metalness: 0.0 }),
          new THREE.MeshStandardMaterial({ color: 0x1e293b }),
        ],
      );
      card.position.set(0, 0.75, 0);
      this.sceneGroup.add(card);
    }
  }

  private async syncCustomModel() {
    if (!this.customGroup) return;
    const url = virtualCam.customModelUrl;
    if (url === this.loadedCustomUrl) {
      if (this.customGroup.children.length > 0) {
        const obj = this.customGroup.children[0]!;
        obj.position.set(virtualCam.customX, virtualCam.customY, virtualCam.customZ);
        obj.rotation.set(
          (virtualCam.customRxDeg * Math.PI) / 180,
          (virtualCam.customRyDeg * Math.PI) / 180,
          (virtualCam.customRzDeg * Math.PI) / 180,
        );
        obj.scale.setScalar(Math.max(0.01, virtualCam.customScale));
      }
      return;
    }
    this.loadedCustomUrl = url;
    this.clearGroup(this.customGroup);
    virtualRuntime.modelError = "";
    if (!url) return;
    virtualRuntime.modelLoading = true;
    try {
      const { GLTFLoader } = await loadGltfLoader();
      const loader = new GLTFLoader();
      loader.setMeshoptDecoder(MeshoptDecoder);
      const gltf = await loader.loadAsync(url);
      if (this.loadedCustomUrl !== url || !this.customGroup) return;
      const root = gltf.scene as unknown as ThreeNS.Group;
      root.position.set(virtualCam.customX, virtualCam.customY, virtualCam.customZ);
      root.rotation.set(
        (virtualCam.customRxDeg * Math.PI) / 180,
        (virtualCam.customRyDeg * Math.PI) / 180,
        (virtualCam.customRzDeg * Math.PI) / 180,
      );
      root.scale.setScalar(Math.max(0.01, virtualCam.customScale));
      this.customGroup.add(root);
    } catch (e) {
      virtualRuntime.modelError = e instanceof Error ? e.message : String(e);
    } finally {
      virtualRuntime.modelLoading = false;
    }
  }

  captureJpegBase64(): string | null {
    if (!this.renderer) return null;
    try {
      const url = this.renderer.domElement.toDataURL("image/jpeg", 0.82);
      const comma = url.indexOf(",");
      return comma >= 0 ? url.slice(comma + 1) : null;
    } catch {
      return null;
    }
  }

  /**
   * Projects the virtual ChArUco board's internal corners & outer outline through the exact active
   * Pinhole (Brown-Conrady) or Fisheye (Kannala-Brandt) optical model for offline Calibration testing.
   */
  sampleCharucoProjection(cols: number, rows: number, squareMm: number): VirtualCharucoSample {
    const intr = computeVirtualIntrinsics();
    const w = intr.width;
    const h = intr.height;
    const empty: VirtualCharucoSample = {
      width: w,
      height: h,
      detected: false,
      acceptable: false,
      reason: "not_detected",
      corners: [],
      outline: [],
      tiltDeg: 0,
      cameraFromTarget: {
        translation: { x: 0, y: 0, z: 1 },
        rotation: { w: 1, x: 0, y: 0, z: 0 },
      },
    };
    if (!this.THREE || !this.cam || virtualCam.scene !== "charuco") return empty;
    const THREE = this.THREE;
    this.cam.updateMatrixWorld(true);
    const invCam = this.cam.matrixWorldInverse;

    const sqM = Math.max(0.01, squareMm / 1000);
    const boardW = cols * sqM;
    const boardH = rows * sqM;
    const boardCenter = new THREE.Vector3(0, 0.72, 0);

    // Three.js camera looks down -Z with +Y up, +X right.
    // OpenCV/Eidos optical frame is +X right, +Y down, +Z forward -> (x_op, y_op, z_op) = (x_c, -y_c, -z_c).
    const toOptical = (worldPt: ThreeNS.Vector3): [number, number, number] => {
      const p = worldPt.clone().applyMatrix4(invCam);
      return [p.x, -p.y, -p.z];
    };

    const projectOptical = (ox: number, oy: number, oz: number): [number, number] | null => {
      if (oz <= 0.05) return null;
      if (intr.lens === "fisheye") {
        const r = Math.hypot(ox, oy);
        const theta = Math.atan2(r, oz);
        if (theta > 1.48) return null;
        const t2 = theta * theta;
        const td = theta * (1 + t2 * (intr.k1 + t2 * (intr.k2 + t2 * (intr.k3 + t2 * intr.k4))));
        const s = r > 1e-6 ? td / r : 1;
        return [intr.cx + intr.fx * ox * s, intr.cy + intr.fy * oy * s];
      }
      const x = ox / oz;
      const y = oy / oz;
      const r2 = x * x + y * y;
      const r4 = r2 * r2;
      const r6 = r4 * r2;
      const radial = 1 + intr.k1 * r2 + intr.k2 * r4 + intr.k3 * r6;
      return [intr.cx + intr.fx * x * radial, intr.cy + intr.fy * y * radial];
    };

    // Board outline corners (TL, TR, BR, BL)
    const halfW = boardW * 0.5;
    const halfH = boardH * 0.5;
    const outlineWorld = [
      new THREE.Vector3(boardCenter.x - halfW, boardCenter.y + halfH, boardCenter.z),
      new THREE.Vector3(boardCenter.x + halfW, boardCenter.y + halfH, boardCenter.z),
      new THREE.Vector3(boardCenter.x + halfW, boardCenter.y - halfH, boardCenter.z),
      new THREE.Vector3(boardCenter.x - halfW, boardCenter.y - halfH, boardCenter.z),
    ];
    const outline: [number, number][] = [];
    for (const wp of outlineWorld) {
      const [ox, oy, oz] = toOptical(wp);
      const uv = projectOptical(ox, oy, oz);
      if (uv) outline.push([Number(uv[0].toFixed(2)), Number(uv[1].toFixed(2))]);
    }

    // Internal ChArUco corners: (rows - 1) x (cols - 1)
    const corners: [number, number][] = [];
    const margin = 8;
    let inBounds = 0;
    for (let r = 1; r < rows; r++) {
      for (let c = 1; c < cols; c++) {
        const wx = boardCenter.x - halfW + c * sqM;
        const wy = boardCenter.y + halfH - r * sqM;
        const [ox, oy, oz] = toOptical(new THREE.Vector3(wx, wy, boardCenter.z));
        const uv = projectOptical(ox, oy, oz);
        if (uv && uv[0] >= margin && uv[0] <= w - margin && uv[1] >= margin && uv[1] <= h - margin) {
          corners.push([Number(uv[0].toFixed(2)), Number(uv[1].toFixed(2))]);
          inBounds++;
        }
      }
    }

    // Board center & orientation in optical frame
    const [tx, ty, tz] = toOptical(boardCenter);
    const camQ = this.cam.quaternion.clone().invert();
    // Optical frame is rotated 180° around X relative to Three.js camera frame
    const flipX = new THREE.Quaternion().setFromAxisAngle(new THREE.Vector3(1, 0, 0), Math.PI);
    const optQ = flipX.clone().multiply(camQ).multiply(flipX.clone().invert());
    // Board normal in world is +Z; view ray from board to camera is normalize(camPos - boardCenter)
    const toCam = this.cam.position.clone().sub(boardCenter).normalize();
    const cosTilt = Math.max(-1, Math.min(1, toCam.z));
    const tiltDeg = (Math.acos(Math.abs(cosTilt)) * 180) / Math.PI;

    const totalExpected = Math.max(1, (cols - 1) * (rows - 1));
    const ratio = inBounds / totalExpected;
    const spanX = outline.length >= 4 ? Math.max(...outline.map((p) => p[0])) - Math.min(...outline.map((p) => p[0])) : 0;
    const spanY = outline.length >= 4 ? Math.max(...outline.map((p) => p[1])) - Math.min(...outline.map((p) => p[1])) : 0;
    const areaRatio = (spanX * spanY) / Math.max(1, w * h);

    const detected = inBounds >= 6 && toCam.z > 0.05;
    let reason: string | null = null;
    if (!detected) reason = "not_detected";
    else if (ratio < 0.5) reason = "partial";
    else if (areaRatio < 0.04) reason = "too_small";
    else if (tiltDeg > 62) reason = "too_oblique";

    return {
      width: w,
      height: h,
      detected,
      acceptable: detected && reason === null,
      reason,
      corners,
      outline: outline.length === 4 ? outline : [],
      tiltDeg: Number(tiltDeg.toFixed(1)),
      cameraFromTarget: {
        translation: { x: tx, y: ty, z: tz },
        rotation: { w: optQ.w, x: optQ.x, y: optQ.y, z: optQ.z },
      },
    };
  }

  private kickLoop() {
    if (this.raf || !this.isNeeded() || this.disposed) return;
    this.lastStepMs = performance.now();
    this.raf = requestAnimationFrame((now) => this.step(now));
  }

  private step(now: number) {
    this.raf = 0;
    if (!this.isNeeded() || this.disposed) {
      virtualRuntime.active = false;
      return;
    }
    if (typeof document !== "undefined" && document.hidden) {
      this.raf = requestAnimationFrame((t) => this.step(t));
      return;
    }
    const dt = Math.min(0.1, Math.max(0.001, (now - this.lastStepMs) / 1000));
    this.lastStepMs = now;

    const minFrameMs = 1000 / Math.max(15, virtualCam.fpsCap);
    if (now - this.lastDrawMs < minFrameMs - 1.5) {
      this.raf = requestAnimationFrame((t) => this.step(t));
      return;
    }
    this.lastDrawMs = now;

    if (this.renderer && this.scene && this.cam && this.postScene && this.postCam && this.postMat && this.THREE) {
      virtualRuntime.active = true;
      this.resizeTargets(virtualCam.width, virtualCam.height);
      this.applyLighting(virtualCam.lighting);
      void this.syncScene();
      void this.syncCustomModel();

      // Update pose from WASD keys or motion presets
      this.animT += dt;
      if (virtualCam.motionMode === "manual") {
        if (this.heldKeys.size > 0) {
          const speed = (this.heldKeys.has("shift") ? 3.5 : 1.4) * dt;
          const yawRad = (virtualCam.yawDeg * Math.PI) / 180;
          const fx = -Math.sin(yawRad);
          const fz = -Math.cos(yawRad);
          const rx = Math.cos(yawRad);
          const rz = -Math.sin(yawRad);
          if (this.heldKeys.has("w")) {
            virtualCam.x += fx * speed;
            virtualCam.z += fz * speed;
          }
          if (this.heldKeys.has("s")) {
            virtualCam.x -= fx * speed;
            virtualCam.z -= fz * speed;
          }
          if (this.heldKeys.has("d")) {
            virtualCam.x += rx * speed;
            virtualCam.z += rz * speed;
          }
          if (this.heldKeys.has("a")) {
            virtualCam.x -= rx * speed;
            virtualCam.z -= rz * speed;
          }
          if (this.heldKeys.has("e")) virtualCam.y += speed;
          if (this.heldKeys.has("q")) virtualCam.y = Math.max(0.08, virtualCam.y - speed);
        }
        this.cam.position.set(virtualCam.x, virtualCam.y, virtualCam.z);
        this.cam.rotation.order = "YXZ";
        this.cam.rotation.set(
          (virtualCam.pitchDeg * Math.PI) / 180,
          (virtualCam.yawDeg * Math.PI) / 180,
          (virtualCam.rollDeg * Math.PI) / 180,
        );
      } else if (virtualCam.motionMode === "orbit") {
        const isFrc = virtualCam.scene === "frc2026" || virtualCam.scene === "empty-frc";
        const isFtc = virtualCam.scene === "ftc2027" || virtualCam.scene === "empty-ftc";
        const centerX = isFrc ? FRC2026_WELDED_LENGTH * 0.5 : isFtc ? FTC_FIELD_LENGTH * 0.5 : 0;
        const centerZ = isFrc ? FRC2026_WELDED_WIDTH * 0.5 : isFtc ? FTC_FIELD_WIDTH * 0.5 : 0;
        const radius = isFrc ? 5.6 : isFtc ? 2.4 : virtualCam.scene === "open-grid" ? 3.2 : 0.88;
        const targetY = isFrc ? 0.9 : isFtc ? 0.45 : virtualCam.scene === "open-grid" ? 0.35 : 0.72;
        const camY = isFrc ? 1.6 : isFtc ? 0.95 : virtualCam.scene === "open-grid" ? 1.15 : 0.78;
        const a = this.animT * (isFrc ? 0.22 : 0.45);
        const cx = centerX + Math.sin(a) * radius;
        const cz = centerZ + Math.cos(a) * radius;
        this.cam.position.set(cx, camY, cz);
        this.cam.lookAt(centerX, targetY, centerZ);
      } else if (virtualCam.motionMode === "waypoints" && virtualCam.waypoints.length > 0) {
        const wps = virtualCam.waypoints;
        const isFrc = virtualCam.scene === "frc2026" || virtualCam.scene === "empty-frc";
        const isFtc = virtualCam.scene === "ftc2027" || virtualCam.scene === "empty-ftc";
        const fieldW = isFrc ? FRC2026_WELDED_WIDTH : isFtc ? FTC_FIELD_WIDTH : 0;
        const toThreeZ = (wpiY: number) => (fieldW > 0 ? fieldW - wpiY : -wpiY);

        if (virtualCam.waypointsPlaying) {
          this.waypointClock += dt;
        }
        const segCount = virtualCam.waypointsLoop ? wps.length : Math.max(0, wps.length - 1);
        const segs: { a: VirtualWaypoint; b: VirtualWaypoint; dwell: number; travel: number }[] = [];
        let totalDur = 0;
        for (let i = 0; i < segCount; i++) {
          const a = wps[i]!;
          const b = wps[(i + 1) % wps.length]!;
          const dist = Math.hypot(b.x - a.x, b.y - a.y, b.z - a.z);
          const speed = Math.max(0.1, a.speedMps || 1.2);
          const dwell = Math.max(0, a.dwellS || 0);
          const travel = Math.max(0.05, dist / speed);
          segs.push({ a, b, dwell, travel });
          totalDur += dwell + travel;
        }
        let wx = wps[0]!.x;
        let wy = wps[0]!.y;
        let wz = wps[0]!.z;
        let wyaw = wps[0]!.yawDeg;
        if (segs.length > 0 && totalDur > 0) {
          let t = virtualCam.waypointsLoop
            ? this.waypointClock % totalDur
            : Math.min(this.waypointClock, totalDur);
          for (const seg of segs) {
            if (t <= seg.dwell) {
              wx = seg.a.x;
              wy = seg.a.y;
              wz = seg.a.z;
              wyaw = seg.a.yawDeg;
              break;
            }
            t -= seg.dwell;
            if (t <= seg.travel) {
              const u = Math.max(0, Math.min(1, t / seg.travel));
              const s = u * u * (3 - 2 * u);
              wx = seg.a.x + (seg.b.x - seg.a.x) * s;
              wy = seg.a.y + (seg.b.y - seg.a.y) * s;
              wz = seg.a.z + (seg.b.z - seg.a.z) * s;
              const dYaw = (((seg.b.yawDeg - seg.a.yawDeg) + 540) % 360) - 180;
              wyaw = seg.a.yawDeg + dYaw * s;
              break;
            }
            t -= seg.travel;
            wx = seg.b.x;
            wy = seg.b.y;
            wz = seg.b.z;
            wyaw = seg.b.yawDeg;
          }
        }
        this.cam.position.set(wx, Math.max(0.1, wz), toThreeZ(wy));
        this.cam.rotation.order = "YXZ";
        const threeYawRad = ((wyaw - 90) * Math.PI) / 180;
        this.cam.rotation.set(-0.08, threeYawRad, 0);
      } else {
        // Auto Calibration Sweep: smoothly varies distance, horizontal/vertical shift (all 4 corners!),
        // and yaw/pitch/roll perspective tilt across the frame so ChArUco coverage lights up all 8x8 zones.
        const t = this.animT * 0.65;
        const isFrc = virtualCam.scene === "frc2026" || virtualCam.scene === "empty-frc";
        const isFtc = virtualCam.scene === "ftc2027" || virtualCam.scene === "empty-ftc";
        const centerX = isFrc ? FRC2026_WELDED_LENGTH * 0.5 : isFtc ? FTC_FIELD_LENGTH * 0.5 : 0;
        const centerZ = isFrc ? FRC2026_WELDED_WIDTH * 0.5 : isFtc ? FTC_FIELD_WIDTH * 0.5 : 0;
        const baseZ = virtualCam.scene === "charuco" || virtualCam.scene === "colorchecker" ? 0.76 : 3.4;
        const dist = baseZ + Math.sin(t * 0.73) * (baseZ * 0.32);
        const shiftX = Math.sin(t * 1.1) * (baseZ * 0.48);
        const shiftY = Math.cos(t * 0.87) * (baseZ * 0.3);
        const targetY = virtualCam.scene === "charuco" || virtualCam.scene === "colorchecker" ? 0.72 : 0.9;
        this.cam.position.set(centerX + shiftX, targetY + shiftY, centerZ + dist);
        this.cam.lookAt(centerX + shiftX * 0.35, targetY + shiftY * 0.35, centerZ);
        this.cam.rotateZ(Math.sin(t * 1.37) * 0.28);
      }

      // Update optical & sensor post-process shader uniforms
      const [wr, wg, wb] = kelvinRgbGain(virtualCam.colorTempK, virtualCam.tint);
      this.postMat.uniforms.uLensModel!.value = virtualCam.lensModel === "fisheye" ? 1 : 0;
      this.postMat.uniforms.uTargetHfovRad!.value = (Math.max(25, Math.min(155, virtualCam.hfovDeg)) * Math.PI) / 180;
      this.postMat.uniforms.uK!.value.set(virtualCam.k1, virtualCam.k2, virtualCam.k3, virtualCam.k4);
      this.postMat.uniforms.uExposureMul!.value = Math.pow(2, virtualCam.exposureEv) * Math.max(0.1, virtualCam.gain);
      this.postMat.uniforms.uWbGain!.value.set(wr, wg, wb);
      this.postMat.uniforms.uNoiseAmp!.value = virtualCam.noise;
      this.postMat.uniforms.uTime!.value = this.animT;

      // Pass 1: render 3D PBR scene into oversampled render target
      this.renderer.setRenderTarget(this.rt);
      this.renderer.render(this.scene, this.cam);
      // Pass 2: warp through Pinhole/Fisheye optical distortion + sensor ISP shader onto display canvas
      this.renderer.setRenderTarget(null);
      this.renderer.render(this.postScene, this.postCam);

      // Update live FPS counter
      this.recentFrames.push(now);
      while (this.recentFrames.length > 2 && now - this.recentFrames[0]! > 1000) {
        this.recentFrames.shift();
      }
      const span = this.recentFrames.length >= 2 ? now - this.recentFrames[0]! : 0;
      const fps = span > 40 ? Math.round(((this.recentFrames.length - 1) * 1000) / span) : virtualCam.fpsCap;
      virtualRuntime.fps = fps;

      // Zero-copy canvas subscribers (e.g. Test Calibration) blit straight via drawImage at full 60 FPS with ZERO JPEG stalls!
      const tsNs = Math.round(now * 1e6);
      if (this.canvasListeners.size > 0) {
        for (const fn of this.canvasListeners) {
          fn(this.renderer.domElement, this.renderW, this.renderH, fps, tsNs);
        }
      }

      // Publish JPEG data-URL frames ONLY to subscribers that actually need encoded bytes (e.g. sim_cam.push_frame / legacy img consumers)
      if (this.listeners.size > 0 && now - this.lastEmitMs >= Math.max(33, minFrameMs)) {
        this.lastEmitMs = now;
        const src = this.renderer.domElement.toDataURL("image/jpeg", 0.84);
        const bytes = Math.round((src.length * 3) / 4);
        this.frameSeq += 1;
        const update: FrameUpdate = {
          src,
          fps,
          bytes,
          bytesPerSec: bytes * fps,
          status: "live",
          latencyMs: 2.0,
          source: {
            timestampNs: tsNs,
            width: this.renderW,
            height: this.renderH,
          },
        };
        for (const fn of this.listeners) fn(update);
      }
    }

    this.raf = requestAnimationFrame((t) => this.step(t));
  }
}

export const virtualEngine = new VirtualCameraEngine();

export function subscribeVirtualCameraStream(onFrame: FrameListener): () => void {
  return virtualEngine.subscribe(onFrame);
}
