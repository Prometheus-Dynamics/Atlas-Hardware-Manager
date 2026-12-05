// Shared Standardized 3D Studio Scene Helper for Atlas:
// Provides identical ACESFilmic studio lighting, PMREM RoomEnvironment reflections,
// matte contact-shadow ground plane with fine procedural studio grid texture,
// cached high-detail FRC Swerve Robot Chassis + Raze optical camera CAD meshes,
// and clean GPU disposal across ImuViewer, Field3DWorkspace, and CalibrationWorkspace.

import * as THREE from "three";
import { RoomEnvironment } from "three/examples/jsm/environments/RoomEnvironment.js";
import { GLTFLoader } from "three/examples/jsm/loaders/GLTFLoader.js";
import { toCreasedNormals } from "three/examples/jsm/utils/BufferGeometryUtils.js";

export type StudioQuality = "low" | "medium" | "high";

export interface StudioLightingOptions {
  /** Representative scene scale in meters (0.12 for IMU board, 1.0 for robot/calib, 16 for FRC field). */
  scale?: number;
  /** Y coordinate of the studio floor plane. Default 0. */
  groundY?: number;
  /** Initial focus center [x, y, z] for key light and ground plane. Default [0, 0, 0]. */
  center?: [number, number, number];
  /** Quality tier ("low" | "medium" | "high"). Default "medium". */
  quality?: StudioQuality;
  /** ACESFilmic toneMappingExposure. Default 1.12. */
  exposure?: number;
  /** PMREM RoomEnvironment intensity. Default 0.88. */
  envIntensity?: number;
  /** Whether to add the matte studio ground plane + contact shadow catcher + procedural studio grid. Default true. */
  showGround?: boolean;
  /** Ground plane size in meters. Defaults to scale * 3.4. */
  groundSize?: number;
  /** Orthographic shadow camera half-extent in meters. Defaults to scale * 1.4. */
  shadowExtent?: number;
  /** Shadow map resolution (capped for 60 FPS). Default 1024. */
  shadowMapSize?: number;
  /** Contact shadow opacity. Default 0.38. */
  shadowOpacity?: number;
  /** Procedural studio grid opacity. Default 0.36. */
  gridOpacity?: number;
  /** Accent color for primary grid axis lines. Default "#e5484d". */
  gridAccentColor?: string;
  /** Maximum devicePixelRatio cap (default 1.5 for smooth 60 FPS on integrated GPUs). */
  maxPixelRatio?: number;
  /** Optional opaque clear color hex; omit to preserve alpha transparency. */
  clearColor?: number;
}

export interface StudioLightingRig {
  hemiLight: THREE.HemisphereLight;
  keyLight: THREE.DirectionalLight;
  fillLight: THREE.DirectionalLight;
  rimLight: THREE.DirectionalLight;
  envTexture: THREE.Texture;
  groundGroup: THREE.Group;
  shadowPlane: THREE.Mesh;
  gridPlane: THREE.Mesh;
  setFocus: (center: [number, number, number], shadowExtent?: number, lightDist?: number) => void;
  setQuality: (quality: StudioQuality) => void;
  setGroundVisible: (visible: boolean) => void;
  dispose: () => void;
}

export interface StudioRobotOptions {
  chassisL?: number;
  chassisW?: number;
  bumperH?: number;
  wheelbase?: number;
  bumperColor?: "red" | "blue";
  teamNumber?: string;
  showTeamDecals?: boolean;
  showForwardChevron?: boolean;
  showMast?: boolean;
  scale?: number;
}

export interface RazeCameraOptions {
  /** Include the detailed multi-element optical lens assembly (glass, iris, pupil, bezel). Default true. */
  includeLensAssembly?: boolean;
  /** Include subtle crisp CAD crease edge lines on TOP/BOTTOM shells. Default false. */
  edgeLines?: boolean;
  /** Scale multiplier applied to the GLB model. Default 1.0. */
  scale?: number;
  /** Emissive LED diffuser tint color. Default 0xe5484d. */
  diffuserColor?: number;
  /** Emissive intensity for LED diffuser. Default 0.65. */
  diffuserIntensity?: number;
}

// ---------------------------------------------------------------------------
// Module-level Shared Geometry / Material / Texture Caches (zero duplicate allocs)
// ---------------------------------------------------------------------------

const SHARED_FLAG = "sharedStudioResource";

function markShared<T extends { userData: Record<string, unknown> }>(res: T): T {
  res.userData[SHARED_FLAG] = true;
  return res;
}

function isShared(res: { userData?: Record<string, unknown> } | null | undefined): boolean {
  return Boolean(res?.userData?.[SHARED_FLAG]);
}

let cachedUnitBoxGeo: THREE.BoxGeometry | null = null;
let cachedUnitPlaneGeo: THREE.PlaneGeometry | null = null;
let cachedWheelGeo: THREE.CylinderGeometry | null = null;
let cachedMotorGeo: THREE.CylinderGeometry | null = null;
let cachedSteerRingGeo: THREE.CylinderGeometry | null = null;
let cachedChevronGeo: THREE.ShapeGeometry | null = null;

let cachedFabricBumpTex: THREE.CanvasTexture | null = null;
const cachedStudioGridTexMap = new Map<string, THREE.CanvasTexture>();
const cachedTeamTexMap = new Map<string, THREE.CanvasTexture>();

type SharedRobotMats = {
  alu: THREE.MeshStandardMaterial;
  darkAlu: THREE.MeshPhysicalMaterial;
  wheel: THREE.MeshStandardMaterial;
  accent: THREE.MeshStandardMaterial;
  bumperRed: THREE.MeshStandardMaterial;
  bumperBlue: THREE.MeshStandardMaterial;
  chevron: THREE.MeshBasicMaterial;
};
let cachedRobotMats: SharedRobotMats | null = null;

type SharedRazeMats = {
  top: THREE.MeshPhysicalMaterial;
  bottom: THREE.MeshPhysicalMaterial;
  heatsink: THREE.MeshStandardMaterial;
  button: THREE.MeshStandardMaterial;
  edgeLine: THREE.LineBasicMaterial;
  lensBarrel: THREE.MeshStandardMaterial;
  lensBezel: THREE.MeshStandardMaterial;
  lensIris: THREE.MeshStandardMaterial;
  lensPupil: THREE.MeshStandardMaterial;
  lensGlass: THREE.MeshPhysicalMaterial;
  fallbackBody: THREE.MeshPhysicalMaterial;
  fallbackAccent: THREE.MeshStandardMaterial;
};
let cachedRazeMats: SharedRazeMats | null = null;

type SharedLensGeos = {
  barrel: THREE.CylinderGeometry;
  bezel: THREE.TorusGeometry;
  iris: THREE.CircleGeometry;
  pupil: THREE.CircleGeometry;
  glass: THREE.SphereGeometry;
  fallbackPcb: THREE.BoxGeometry;
  fallbackIc: THREE.BoxGeometry;
};
let cachedLensGeos: SharedLensGeos | null = null;

// Cache parsed /models/raze-case.glb once so all 4 3D views share the same base geometry buffers.
let razeGlbTemplatePromise: Promise<THREE.Group | null> | null = null;

function getUnitBoxGeo(): THREE.BoxGeometry {
  if (!cachedUnitBoxGeo) cachedUnitBoxGeo = markShared(new THREE.BoxGeometry(1, 1, 1));
  return cachedUnitBoxGeo;
}

function getUnitPlaneGeo(): THREE.PlaneGeometry {
  if (!cachedUnitPlaneGeo) cachedUnitPlaneGeo = markShared(new THREE.PlaneGeometry(1, 1));
  return cachedUnitPlaneGeo;
}

function getWheelGeo(): THREE.CylinderGeometry {
  if (!cachedWheelGeo) {
    const g = new THREE.CylinderGeometry(0.05, 0.05, 0.038, 22);
    g.rotateX(Math.PI / 2);
    cachedWheelGeo = markShared(g);
  }
  return cachedWheelGeo;
}

function getMotorGeo(): THREE.CylinderGeometry {
  if (!cachedMotorGeo) {
    cachedMotorGeo = markShared(new THREE.CylinderGeometry(0.028, 0.028, 0.068, 16));
  }
  return cachedMotorGeo;
}

function getSteerRingGeo(): THREE.CylinderGeometry {
  if (!cachedSteerRingGeo) {
    cachedSteerRingGeo = markShared(new THREE.CylinderGeometry(0.054, 0.054, 0.012, 20));
  }
  return cachedSteerRingGeo;
}

function getChevronGeo(): THREE.ShapeGeometry {
  if (!cachedChevronGeo) {
    const s = new THREE.Shape();
    s.moveTo(0.14, 0);
    s.lineTo(-0.06, 0.085);
    s.lineTo(-0.02, 0);
    s.lineTo(-0.06, -0.085);
    s.closePath();
    const g = new THREE.ShapeGeometry(s);
    g.rotateX(-Math.PI / 2);
    cachedChevronGeo = markShared(g);
  }
  return cachedChevronGeo;
}

function getFabricBumpTex(): THREE.CanvasTexture {
  if (cachedFabricBumpTex) return cachedFabricBumpTex;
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
  cachedFabricBumpTex = markShared(tex);
  return cachedFabricBumpTex;
}

function getStudioGridTexture(accentColor = "#e5484d"): THREE.CanvasTexture {
  const existing = cachedStudioGridTexMap.get(accentColor);
  if (existing) return existing;

  const size = 1024;
  const c = document.createElement("canvas");
  c.width = size;
  c.height = size;
  const ctx = c.getContext("2d")!;
  ctx.clearRect(0, 0, size, size);

  // Subtle matte studio vignette floor tint
  const bg = ctx.createRadialGradient(size / 2, size / 2, size * 0.04, size / 2, size / 2, size * 0.5);
  bg.addColorStop(0, "rgba(42, 36, 40, 0.34)");
  bg.addColorStop(0.6, "rgba(26, 22, 26, 0.16)");
  bg.addColorStop(1, "rgba(12, 12, 16, 0.0)");
  ctx.fillStyle = bg;
  ctx.fillRect(0, 0, size, size);

  // Fine minor grid (24 divisions)
  const divisions = 24;
  const step = size / divisions;
  ctx.strokeStyle = "rgba(148, 163, 184, 0.22)";
  ctx.lineWidth = 1;
  ctx.beginPath();
  for (let i = 1; i < divisions; i++) {
    const p = Math.round(i * step) + 0.5;
    ctx.moveTo(p, 0);
    ctx.lineTo(p, size);
    ctx.moveTo(0, p);
    ctx.lineTo(size, p);
  }
  ctx.stroke();

  // Major studio subdivisions (every 4 cells)
  ctx.strokeStyle = "rgba(203, 213, 225, 0.34)";
  ctx.lineWidth = 1.5;
  ctx.beginPath();
  for (let i = 4; i < divisions; i += 4) {
    if (i === divisions / 2) continue;
    const p = Math.round(i * step) + 0.5;
    ctx.moveTo(p, 0);
    ctx.lineTo(p, size);
    ctx.moveTo(0, p);
    ctx.lineTo(size, p);
  }
  ctx.stroke();

  // Center studio crosshair in Prometheus crimson accent
  ctx.strokeStyle = accentColor;
  ctx.globalAlpha = 0.72;
  ctx.lineWidth = 2;
  const mid = size / 2 + 0.5;
  ctx.beginPath();
  ctx.moveTo(mid, 0);
  ctx.lineTo(mid, size);
  ctx.moveTo(0, mid);
  ctx.lineTo(size, mid);
  ctx.stroke();
  ctx.globalAlpha = 1;

  // Soft circular alpha edge mask so the studio floor melts cleanly into the viewport
  ctx.globalCompositeOperation = "destination-in";
  const mask = ctx.createRadialGradient(size / 2, size / 2, size * 0.22, size / 2, size / 2, size * 0.5);
  mask.addColorStop(0, "rgba(255,255,255,1)");
  mask.addColorStop(0.75, "rgba(255,255,255,0.82)");
  mask.addColorStop(1, "rgba(255,255,255,0)");
  ctx.fillStyle = mask;
  ctx.fillRect(0, 0, size, size);
  ctx.globalCompositeOperation = "source-over";

  const tex = new THREE.CanvasTexture(c);
  tex.colorSpace = THREE.SRGBColorSpace;
  tex.anisotropy = 4;
  markShared(tex);
  cachedStudioGridTexMap.set(accentColor, tex);
  return tex;
}

function getTeamDecalTexture(teamNum: string): THREE.CanvasTexture {
  const key = (teamNum || "6390").trim().toUpperCase();
  const cached = cachedTeamTexMap.get(key);
  if (cached) return cached;

  const c = document.createElement("canvas");
  c.width = 640;
  c.height = 200;
  const ctx = c.getContext("2d")!;
  ctx.clearRect(0, 0, c.width, c.height);
  const digits = key.split("");
  const GLYPHS: Record<string, [number, number][]> = {
    "0": [[0.18, 0], [0.82, 0], [1, 0.16], [1, 0.84], [0.82, 1], [0.18, 1], [0, 0.84], [0, 0.16], [0.18, 0]],
    "1": [[0.32, 0.14], [0.55, 0], [0.55, 1], [0.24, 1], [0.82, 1]],
    "2": [[0.06, 0.16], [0.22, 0], [0.82, 0], [0.98, 0.15], [0.98, 0.4], [0.82, 0.52], [0.18, 0.52], [0.02, 0.66], [0.02, 1], [0.98, 1]],
    "3": [[0.06, 0.14], [0.22, 0], [0.82, 0], [0.98, 0.15], [0.98, 0.38], [0.82, 0.5], [0.36, 0.5], [0.82, 0.5], [0.98, 0.62], [0.98, 0.85], [0.82, 1], [0.22, 1], [0.06, 0.86]],
    "4": [[0.14, 0], [0.14, 0.52], [0.96, 0.52], [0.76, 0.52], [0.76, 0], [0.76, 1]],
    "5": [[0.94, 0], [0.1, 0], [0.1, 0.46], [0.82, 0.46], [0.98, 0.6], [0.98, 0.86], [0.82, 1], [0.2, 1], [0.04, 0.86]],
    "6": [[0.92, 0.12], [0.78, 0], [0.22, 0], [0.04, 0.16], [0.04, 0.84], [0.22, 1], [0.82, 1], [0.98, 0.84], [0.98, 0.6], [0.82, 0.46], [0.04, 0.46]],
    "7": [[0.04, 0], [0.98, 0], [0.98, 0.14], [0.42, 1]],
    "8": [[0.22, 0], [0.78, 0], [0.96, 0.15], [0.96, 0.38], [0.8, 0.5], [0.2, 0.5], [0.04, 0.38], [0.04, 0.15], [0.22, 0], [0.2, 0.5], [0.04, 0.62], [0.04, 0.85], [0.22, 1], [0.78, 1], [0.96, 0.85], [0.96, 0.62], [0.8, 0.5]],
    "9": [[0.96, 0.52], [0.2, 0.52], [0.04, 0.38], [0.04, 0.15], [0.22, 0], [0.8, 0], [0.96, 0.15], [0.96, 0.84], [0.8, 1], [0.2, 1], [0.08, 0.88]],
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
    ctx.transform(1, 0, -0.07, 1, 10, 0);
    ctx.lineCap = "square";
    ctx.lineJoin = "miter";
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
    ctx.strokeText(key, 0, 0);
    ctx.fillStyle = "#ffffff";
    ctx.fillText(key, 0, 0);
    ctx.restore();
  }
  const tex = new THREE.CanvasTexture(c);
  tex.colorSpace = THREE.SRGBColorSpace;
  tex.anisotropy = 4;
  markShared(tex);
  cachedTeamTexMap.set(key, tex);
  return tex;
}

function getRobotMaterials(): SharedRobotMats {
  if (cachedRobotMats) return cachedRobotMats;
  const fabricBump = getFabricBumpTex();
  cachedRobotMats = {
    alu: markShared(new THREE.MeshStandardMaterial({ color: 0xcbd5e1, roughness: 0.24, metalness: 0.9 })),
    darkAlu: markShared(
      new THREE.MeshPhysicalMaterial({
        color: 0x262c36,
        roughness: 0.34,
        metalness: 0.8,
        clearcoat: 0.24,
        clearcoatRoughness: 0.34,
      }),
    ),
    wheel: markShared(new THREE.MeshStandardMaterial({ color: 0x15171c, roughness: 0.9, metalness: 0.05 })),
    accent: markShared(new THREE.MeshStandardMaterial({ color: 0xe5484d, roughness: 0.3, metalness: 0.72 })),
    bumperRed: markShared(
      new THREE.MeshStandardMaterial({
        color: 0xb91c1c,
        roughness: 0.82,
        metalness: 0.04,
        bumpMap: fabricBump,
        bumpScale: 0.004,
      }),
    ),
    bumperBlue: markShared(
      new THREE.MeshStandardMaterial({
        color: 0x1d4ed8,
        roughness: 0.82,
        metalness: 0.04,
        bumpMap: fabricBump,
        bumpScale: 0.004,
      }),
    ),
    chevron: markShared(new THREE.MeshBasicMaterial({ color: 0xf8fafc, side: THREE.DoubleSide })),
  };
  return cachedRobotMats;
}

function getRazeMaterials(): SharedRazeMats {
  if (cachedRazeMats) return cachedRazeMats;
  cachedRazeMats = {
    top: markShared(
      new THREE.MeshPhysicalMaterial({
        color: 0x4a4649,
        roughness: 0.46,
        metalness: 0,
        clearcoat: 0.28,
        clearcoatRoughness: 0.48,
      }),
    ),
    bottom: markShared(
      new THREE.MeshPhysicalMaterial({
        color: 0x383437,
        roughness: 0.55,
        metalness: 0,
        clearcoat: 0.15,
        clearcoatRoughness: 0.6,
      }),
    ),
    heatsink: markShared(new THREE.MeshStandardMaterial({ color: 0xb9b4b6, roughness: 0.26, metalness: 0.95 })),
    button: markShared(new THREE.MeshStandardMaterial({ color: 0x4a4649, roughness: 0.55 })),
    edgeLine: markShared(new THREE.LineBasicMaterial({ color: 0x0b090a, transparent: true, opacity: 0.55 })),
    lensBarrel: markShared(
      new THREE.MeshStandardMaterial({ color: 0x5b5659, roughness: 0.35, metalness: 0.9, side: THREE.DoubleSide }),
    ),
    lensBezel: markShared(new THREE.MeshStandardMaterial({ color: 0x8f898c, roughness: 0.25, metalness: 0.95 })),
    lensIris: markShared(
      new THREE.MeshStandardMaterial({
        color: 0x261822,
        roughness: 0.3,
        metalness: 0.5,
        emissive: 0x1a0b12,
        emissiveIntensity: 0.6,
      }),
    ),
    lensPupil: markShared(new THREE.MeshStandardMaterial({ color: 0x050405, roughness: 0.2 })),
    lensGlass: markShared(
      new THREE.MeshPhysicalMaterial({
        color: 0xd8b4b8,
        roughness: 0.04,
        metalness: 0,
        transparent: true,
        opacity: 0.28,
        clearcoat: 1,
        clearcoatRoughness: 0.03,
        envMapIntensity: 2.2,
      }),
    ),
    fallbackBody: markShared(
      new THREE.MeshPhysicalMaterial({ color: 0x261f22, roughness: 0.4, metalness: 0.25, clearcoat: 0.3 }),
    ),
    fallbackAccent: markShared(new THREE.MeshStandardMaterial({ color: 0xe5484d, roughness: 0.3, metalness: 0.7 })),
  };
  return cachedRazeMats;
}

function getLensGeos(): SharedLensGeos {
  if (cachedLensGeos) return cachedLensGeos;
  cachedLensGeos = {
    barrel: markShared(new THREE.CylinderGeometry(0.0047, 0.0049, 0.004, 48, 1, true)),
    bezel: markShared(new THREE.TorusGeometry(0.0043, 0.00055, 12, 48)),
    iris: markShared(new THREE.CircleGeometry(0.0039, 48)),
    pupil: markShared(new THREE.CircleGeometry(0.0017, 32)),
    glass: markShared(new THREE.SphereGeometry(0.0042, 48, 12, 0, Math.PI * 2, 0, Math.PI / 5)),
    fallbackPcb: markShared(new THREE.BoxGeometry(0.055, 0.042, 0.012)),
    fallbackIc: markShared(new THREE.BoxGeometry(0.016, 0.016, 0.005)),
  };
  return cachedLensGeos;
}

function roundedRectShape(w: number, d: number, r: number): THREE.Shape {
  const s = new THREE.Shape();
  const hw = w / 2;
  const hd = d / 2;
  const cr = Math.min(r, hw * 0.45, hd * 0.45);
  s.moveTo(-hw + cr, -hd);
  s.lineTo(hw - cr, -hd);
  s.quadraticCurveTo(hw, -hd, hw, -hd + cr);
  s.lineTo(hw, hd - cr);
  s.quadraticCurveTo(hw, hd, hw - cr, hd);
  s.lineTo(-hw + cr, hd);
  s.quadraticCurveTo(-hw, hd, -hw, hd - cr);
  s.lineTo(-hw, -hd + cr);
  s.quadraticCurveTo(-hw, -hd, -hw + cr, -hd);
  return s;
}

function roundedHolePath(w: number, d: number, r: number): THREE.Path {
  const p = new THREE.Path();
  const hw = w / 2;
  const hd = d / 2;
  const cr = Math.min(r, hw * 0.45, hd * 0.45);
  p.moveTo(-hw + cr, -hd);
  p.lineTo(hw - cr, -hd);
  p.quadraticCurveTo(hw, -hd, hw, -hd + cr);
  p.lineTo(hw, hd - cr);
  p.quadraticCurveTo(hw, hd, hw - cr, hd);
  p.lineTo(-hw + cr, hd);
  p.quadraticCurveTo(-hw, hd, -hw, hd - cr);
  p.lineTo(-hw, -hd + cr);
  p.quadraticCurveTo(-hw, -hd, -hw + cr, -hd);
  return p;
}

// Cache bumper ExtrudeGeometry by rounded dimension key so repeated rebuilds allocate zero duplicate geometry.
const cachedBumperGeoMap = new Map<string, THREE.ExtrudeGeometry>();

function getBumperGeo(bL: number, bW: number, bH: number, chassisL: number, chassisW: number): THREE.ExtrudeGeometry {
  const key = `${bL.toFixed(3)}:${bW.toFixed(3)}:${bH.toFixed(3)}:${chassisL.toFixed(3)}:${chassisW.toFixed(3)}`;
  const cached = cachedBumperGeoMap.get(key);
  if (cached) return cached;
  const outer = roundedRectShape(bL, bW, 0.085);
  outer.holes.push(roundedHolePath(Math.max(0.1, chassisL - 0.01), Math.max(0.1, chassisW - 0.01), 0.02));
  const geo = new THREE.ExtrudeGeometry(outer, {
    depth: bH,
    bevelEnabled: true,
    bevelThickness: 0.016,
    bevelSize: 0.016,
    bevelSegments: 3,
  });
  geo.rotateX(Math.PI / 2);
  markShared(geo);
  // Keep cache bounded so interactive sliders never accumulate unbounded entries
  if (cachedBumperGeoMap.size > 24) {
    const oldestKey = cachedBumperGeoMap.keys().next().value;
    if (oldestKey !== undefined) {
      const oldest = cachedBumperGeoMap.get(oldestKey);
      cachedBumperGeoMap.delete(oldestKey);
      if (oldest) {
        oldest.userData[SHARED_FLAG] = false;
        oldest.dispose();
      }
    }
  }
  cachedBumperGeoMap.set(key, geo);
  return geo;
}

// ---------------------------------------------------------------------------
// 1. Standardized 3D Studio Lighting & Matte Ground Rig
// ---------------------------------------------------------------------------

/**
 * Configures a renderer and scene with Atlas's standardized studio lighting rig:
 * ACESFilmic tone mapping, sRGB output, RoomEnvironment PMREM IBL, 3-point studio
 * Key/Fill/Rim + Hemisphere lights, and matte contact-shadow ground plane with
 * fine procedural studio grid texture.
 */
export function createStudioLighting(
  scene: THREE.Scene,
  renderer: THREE.WebGLRenderer,
  opts: StudioLightingOptions = {},
): StudioLightingRig {
  const scale = opts.scale ?? 1.0;
  const groundY = opts.groundY ?? 0;
  const center: [number, number, number] = opts.center ?? [0, 0, 0];
  const initialQuality: StudioQuality = opts.quality ?? "medium";
  const baseExposure = opts.exposure ?? 1.12;
  const baseEnvIntensity = opts.envIntensity ?? 0.88;
  const showGround = opts.showGround ?? true;
  const groundSize = opts.groundSize ?? scale * 3.4;
  const initialShadowExtent = opts.shadowExtent ?? scale * 1.4;
  const shadowMapSize = opts.shadowMapSize ?? 1024;
  const shadowOpacity = opts.shadowOpacity ?? 0.38;
  const gridOpacity = opts.gridOpacity ?? 0.36;
  const gridAccentColor = opts.gridAccentColor ?? "#e5484d";
  const maxPixelRatio = opts.maxPixelRatio ?? 1.5;

  renderer.outputColorSpace = THREE.SRGBColorSpace;
  renderer.toneMapping = THREE.ACESFilmicToneMapping;
  renderer.toneMappingExposure = baseExposure;
  renderer.shadowMap.enabled = initialQuality !== "low";
  renderer.shadowMap.type = THREE.PCFSoftShadowMap;
  if (opts.clearColor !== undefined) {
    renderer.setClearColor(opts.clearColor, 1);
  }

  // RoomEnvironment PMREM IBL
  const pmrem = new THREE.PMREMGenerator(renderer);
  const envTexture = pmrem.fromScene(new RoomEnvironment(), 0.04).texture;
  pmrem.dispose();
  scene.environment = initialQuality === "low" ? null : envTexture;
  scene.environmentIntensity = initialQuality === "low" ? 0 : baseEnvIntensity;

  // 1. Hemisphere ambient studio bounce (warm-white softbox sky + dark slate floor)
  const hemiLight = new THREE.HemisphereLight(0xf6ecee, 0x171214, 0.56);
  scene.add(hemiLight);

  // 2. Key directional light with compact crisp shadow budget
  const keyLight = new THREE.DirectionalLight(0xffffff, 2.45);
  keyLight.castShadow = initialQuality !== "low";
  keyLight.shadow.mapSize.set(shadowMapSize, shadowMapSize);
  keyLight.shadow.bias = -0.0004;
  keyLight.shadow.normalBias = Math.max(0.0008, scale * 0.004);
  keyLight.shadow.radius = 3.2;
  scene.add(keyLight);
  scene.add(keyLight.target);

  // 3. Cool Fill directional light (opposite side, soft shadow lift)
  const fillLight = new THREE.DirectionalLight(0xa5c8ff, 0.72);
  scene.add(fillLight);

  // 4. Subtle Crimson-Tinted Studio Rim Light (highlights anodized edges & contours)
  const rimLight = new THREE.DirectionalLight(0xff8085, 1.1);
  scene.add(rimLight);

  // Matte Studio Ground Plane: ShadowMaterial contact shadow + fine procedural studio grid
  const groundGroup = new THREE.Group();
  const unitPlane = getUnitPlaneGeo();

  const shadowMat = new THREE.ShadowMaterial({
    color: 0x050608,
    opacity: shadowOpacity,
    transparent: true,
  });
  const shadowPlane = new THREE.Mesh(unitPlane, shadowMat);
  shadowPlane.rotation.x = -Math.PI / 2;
  shadowPlane.scale.set(groundSize, groundSize, 1);
  shadowPlane.position.y = groundY + Math.max(0.0003, scale * 0.0008);
  shadowPlane.receiveShadow = true;

  const gridTex = getStudioGridTexture(gridAccentColor);
  const gridMat = new THREE.MeshStandardMaterial({
    map: gridTex,
    transparent: true,
    opacity: gridOpacity,
    roughness: 0.92,
    metalness: 0.02,
    depthWrite: false,
  });
  const gridPlane = new THREE.Mesh(unitPlane, gridMat);
  gridPlane.rotation.x = -Math.PI / 2;
  gridPlane.scale.set(groundSize, groundSize, 1);
  gridPlane.position.y = groundY;
  gridPlane.receiveShadow = true;

  groundGroup.add(gridPlane, shadowPlane);
  groundGroup.visible = showGround;
  scene.add(groundGroup);

  const setFocus = (
    focusCenter: [number, number, number],
    shadowExtent = initialShadowExtent,
    lightDist = Math.max(scale * 2.4, shadowExtent * 2.1),
  ) => {
    const [cx, cy, cz] = focusCenter;
    keyLight.position.set(cx + lightDist * 0.55, cy + lightDist * 1.4, cz + lightDist * 0.72);
    keyLight.target.position.set(cx, cy, cz);
    keyLight.shadow.camera.near = Math.max(0.01, lightDist * 0.12);
    keyLight.shadow.camera.far = lightDist * 4.2;
    keyLight.shadow.camera.left = -shadowExtent;
    keyLight.shadow.camera.right = shadowExtent;
    keyLight.shadow.camera.top = shadowExtent;
    keyLight.shadow.camera.bottom = -shadowExtent;
    keyLight.shadow.camera.updateProjectionMatrix();
    keyLight.target.updateMatrixWorld();

    fillLight.position.set(cx - lightDist * 1.05, cy + lightDist * 0.65, cz + lightDist * 0.9);
    rimLight.position.set(cx - lightDist * 1.25, cy + lightDist * 0.75, cz - lightDist * 1.15);

    groundGroup.position.set(cx, 0, cz);
  };

  setFocus(center, initialShadowExtent);

  const setQuality = (q: StudioQuality) => {
    const qDpr = q === "low" ? 1 : maxPixelRatio;
    renderer.setPixelRatio(Math.min(qDpr, window.devicePixelRatio || 1));
    renderer.shadowMap.enabled = q !== "low";
    renderer.shadowMap.needsUpdate = true;
    keyLight.castShadow = q !== "low";
    if (q === "low") {
      scene.environment = null;
      scene.environmentIntensity = 0;
      hemiLight.intensity = 1.05;
      keyLight.intensity = 1.6;
      fillLight.intensity = 0.52;
      rimLight.intensity = 0.45;
      renderer.toneMappingExposure = baseExposure * 0.96;
    } else if (q === "medium") {
      scene.environment = envTexture;
      scene.environmentIntensity = baseEnvIntensity * 0.84;
      hemiLight.intensity = 0.58;
      keyLight.intensity = 2.35;
      fillLight.intensity = 0.72;
      rimLight.intensity = 1.05;
      renderer.toneMappingExposure = baseExposure;
    } else {
      scene.environment = envTexture;
      scene.environmentIntensity = baseEnvIntensity;
      hemiLight.intensity = 0.55;
      keyLight.intensity = 2.5;
      fillLight.intensity = 0.78;
      rimLight.intensity = 1.15;
      renderer.toneMappingExposure = baseExposure * 1.03;
    }
  };

  setQuality(initialQuality);

  const setGroundVisible = (visible: boolean) => {
    groundGroup.visible = visible;
  };

  const dispose = () => {
    scene.environment = null;
    envTexture.dispose();
    shadowMat.dispose();
    gridMat.dispose();
    scene.remove(hemiLight, keyLight, keyLight.target, fillLight, rimLight, groundGroup);
  };

  return {
    hemiLight,
    keyLight,
    fillLight,
    rimLight,
    envTexture,
    groundGroup,
    shadowPlane,
    gridPlane,
    setFocus,
    setQuality,
    setGroundVisible,
    dispose,
  };
}

// ---------------------------------------------------------------------------
// 2. Standardized High-Detail FRC Swerve Robot Chassis Mesh (Cached Resources)
// ---------------------------------------------------------------------------

/**
 * Builds Atlas's standardized FRC Swerve Robot chassis with hollow Cordura fabric
 * bumpers, crisp Team # vinyl decals, brushed-aluminum frame rails, bellypan,
 * 4 corner swerve modules, and optional camera mast. Uses shared cached geometries
 * and materials so repeated calls allocate zero duplicate GPU buffers.
 */
export function createStudioRobotMesh(opts: StudioRobotOptions = {}): THREE.Group {
  const chassisL = opts.chassisL ?? 0.76;
  const chassisW = opts.chassisW ?? 0.76;
  const bumperH = Math.max(0.08, Math.min(0.22, opts.bumperH ?? 0.13));
  const wheelbase = opts.wheelbase ?? 0.62;
  const bumperColor = opts.bumperColor ?? "red";
  const teamNumber = opts.teamNumber ?? "6390";
  const showTeamDecals = opts.showTeamDecals ?? true;
  const showForwardChevron = opts.showForwardChevron ?? true;
  const showMast = opts.showMast ?? false;

  const mats = getRobotMaterials();
  const unitBox = getUnitBoxGeo();
  const unitPlane = getUnitPlaneGeo();
  const wheelGeo = getWheelGeo();
  const motorGeo = getMotorGeo();
  const ringGeo = getSteerRingGeo();

  const root = new THREE.Group();
  const bL = chassisL + 0.14;
  const bW = chassisW + 0.14;
  const frameY = 0.095;

  // 1. Hollow Rounded Fabric-Textured Perimeter Bumpers
  const bumperGeo = getBumperGeo(bL, bW, bumperH, chassisL, chassisW);
  const bumper = new THREE.Mesh(bumperGeo, bumperColor === "red" ? mats.bumperRed : mats.bumperBlue);
  bumper.position.y = 0.055 + bumperH;
  bumper.castShadow = true;
  bumper.receiveShadow = true;
  root.add(bumper);

  // 2. Crisp Vector Team # Decals on all 4 bumper sides (cached texture per team #)
  if (showTeamDecals) {
    const teamTex = getTeamDecalTexture(teamNumber);
    const decalMat = new THREE.MeshStandardMaterial({
      map: teamTex,
      transparent: true,
      roughness: 0.62,
      metalness: 0.02,
      polygonOffset: true,
      polygonOffsetFactor: -1,
    });
    const dW = Math.min(0.48, chassisW * 0.66);
    const dH = Math.min(0.132, bumperH * 0.9);
    const decalY = 0.055 + bumperH * 0.5;
    const addDecal = (x: number, z: number, ry: number) => {
      const m = new THREE.Mesh(unitPlane, decalMat);
      m.scale.set(dW, dH, 1);
      m.position.set(x, decalY, z);
      m.rotation.y = ry;
      root.add(m);
    };
    addDecal(bL / 2 + 0.018, 0, Math.PI / 2);
    addDecal(-bL / 2 - 0.018, 0, -Math.PI / 2);
    addDecal(0, bW / 2 + 0.018, 0);
    addDecal(0, -bW / 2 - 0.018, Math.PI);
  }

  // 3. Brushed-Aluminum 2x1" Perimeter Frame Rails + Recessed Anodized Bellypan + Upper Electronics Deck
  const railThick = 0.028;
  const railH = 0.052;
  const addBox = (
    sx: number,
    sy: number,
    sz: number,
    px: number,
    py: number,
    pz: number,
    mat: THREE.Material,
    castShadow = true,
  ) => {
    const m = new THREE.Mesh(unitBox, mat);
    m.scale.set(sx, sy, sz);
    m.position.set(px, py, pz);
    m.castShadow = castShadow;
    m.receiveShadow = true;
    root.add(m);
    return m;
  };

  addBox(railThick, railH, chassisW, chassisL / 2 - railThick / 2, frameY, 0, mats.alu);
  addBox(railThick, railH, chassisW, -chassisL / 2 + railThick / 2, frameY, 0, mats.alu);
  addBox(chassisL, railH, railThick, 0, frameY, -chassisW / 2 + railThick / 2, mats.alu);
  addBox(chassisL, railH, railThick, 0, frameY, chassisW / 2 - railThick / 2, mats.alu);
  addBox(chassisL - 0.05, 0.01, chassisW - 0.05, 0, frameY - 0.02, 0, mats.darkAlu, false);

  // Subtle upper electronics plate
  addBox(chassisL * 0.64, 0.016, chassisW * 0.64, 0, frameY + 0.036, 0, mats.alu);

  // 4. 4 Corner Swerve Drive Modules (wheels, anodized steer rings, drive motors)
  const halfWbX = Math.min(chassisL / 2 - 0.075, wheelbase / 2);
  const halfWbZ = Math.min(chassisW / 2 - 0.075, wheelbase / 2);
  for (const sx of [-1, 1]) {
    for (const sz of [-1, 1]) {
      const mod = new THREE.Group();
      mod.position.set(sx * halfWbX, 0, sz * halfWbZ);
      const wheel = new THREE.Mesh(wheelGeo, mats.wheel);
      wheel.position.y = 0.05;
      wheel.castShadow = true;
      const steerRing = new THREE.Mesh(ringGeo, mats.accent);
      steerRing.position.y = frameY + 0.026;
      const driveMotor = new THREE.Mesh(motorGeo, mats.alu);
      driveMotor.position.set(0, frameY + 0.064, 0);
      driveMotor.castShadow = true;
      mod.add(wheel, steerRing, driveMotor);
      root.add(mod);
    }
  }

  // 5. Optional Dual-Camera Sensor Mast Rail (used in Field3DWorkspace)
  if (showMast) {
    const mastX = chassisL * 0.37;
    const mastZ = chassisW * 0.29;
    addBox(0.03, 0.19, 0.03, mastX, frameY + 0.14, -mastZ, mats.alu);
    addBox(0.03, 0.19, 0.03, mastX, frameY + 0.14, mastZ, mats.alu);
    addBox(0.028, 0.028, mastZ * 2 + 0.06, mastX + 0.015, frameY + 0.22, 0, mats.alu);
  }

  // 6. Forward (+X) heading indicator chevron on electronics deck
  if (showForwardChevron) {
    const chevron = new THREE.Mesh(getChevronGeo(), mats.chevron);
    chevron.position.set(0.06, frameY + 0.048, 0);
    root.add(chevron);
  }

  if (opts.scale !== undefined && opts.scale !== 1) {
    root.scale.setScalar(opts.scale);
  }

  return root;
}

// ---------------------------------------------------------------------------
// 3. Cached Raze Camera CAD Model + Optical Lens Assembly Loader
// ---------------------------------------------------------------------------

function getRazeTemplate(): Promise<THREE.Group | null> {
  if (!razeGlbTemplatePromise) {
    razeGlbTemplatePromise = new GLTFLoader()
      .loadAsync("/models/raze-case.glb")
      .then((gltf) => {
        gltf.scene.traverse((node) => {
          const mesh = node as THREE.Mesh;
          if (mesh.isMesh) {
            mesh.geometry = markShared(toCreasedNormals(mesh.geometry, Math.PI / 6));
          }
        });
        return gltf.scene;
      })
      .catch(() => null);
  }
  return razeGlbTemplatePromise;
}

/**
 * Creates a studio-shaded Raze camera CAD mesh (reusing the cached `/models/raze-case.glb`
 * geometry and PBR materials from ImuViewer) plus optional multi-element optical lens assembly.
 * Falls back cleanly to a studio-shaded PCB/sensor enclosure if the GLB is unavailable.
 */
export async function loadRazeCameraMesh(opts: RazeCameraOptions = {}): Promise<THREE.Group> {
  const includeLensAssembly = opts.includeLensAssembly ?? true;
  const edgeLines = opts.edgeLines ?? false;
  const scale = opts.scale ?? 1.0;
  const diffuserColor = opts.diffuserColor ?? 0xe5484d;
  const diffuserIntensity = opts.diffuserIntensity ?? 0.55;

  const mats = getRazeMaterials();
  const lensGeos = getLensGeos();
  const group = new THREE.Group();

  const template = await getRazeTemplate();
  if (template) {
    const diffuserMat = new THREE.MeshStandardMaterial({
      color: 0xf6f1f2,
      roughness: 0.38,
      transparent: true,
      opacity: 0.9,
      emissive: new THREE.Color(diffuserColor),
      emissiveIntensity: diffuserIntensity,
    });
    const partMats: Record<string, THREE.Material> = {
      TOP: mats.top,
      BOTTOM: mats.bottom,
      HEATSINK: mats.heatsink,
      DIFFUSER: diffuserMat,
      BUTTON: mats.button,
    };

    const instance = template.clone(true);
    instance.traverse((node) => {
      const mesh = node as THREE.Mesh;
      if (!mesh.isMesh) return;
      const part = mesh.name || mesh.parent?.name || "";
      const chosen = partMats[part];
      if (chosen) {
        mesh.material = chosen;
      } else {
        mesh.material = mats.top;
      }
      mesh.castShadow = true;
      mesh.receiveShadow = true;
      if (edgeLines && (part === "TOP" || part === "BOTTOM")) {
        mesh.add(new THREE.LineSegments(new THREE.EdgesGeometry(mesh.geometry, 35), mats.edgeLine));
      }
    });
    group.add(instance);

    if (includeLensAssembly) {
      const front = new THREE.Box3().setFromObject(instance).max.z;
      const lens = new THREE.Group();
      const barrel = new THREE.Mesh(lensGeos.barrel, mats.lensBarrel);
      const bezel = new THREE.Mesh(lensGeos.bezel, mats.lensBezel);
      bezel.rotation.x = Math.PI / 2;
      bezel.position.y = 0.002;
      const iris = new THREE.Mesh(lensGeos.iris, mats.lensIris);
      iris.rotation.x = -Math.PI / 2;
      iris.position.y = 0.0008;
      const pupil = new THREE.Mesh(lensGeos.pupil, mats.lensPupil);
      pupil.rotation.x = -Math.PI / 2;
      pupil.position.y = 0.00085;
      const glass = new THREE.Mesh(lensGeos.glass, mats.lensGlass);
      glass.scale.y = 0.35;
      glass.position.y = 0.0006;
      lens.add(barrel, bezel, iris, pupil, glass);
      lens.rotation.x = Math.PI / 2;
      lens.position.set(0, 0, front - 0.0021);
      group.add(lens);
    }
  } else {
    const pcb = new THREE.Mesh(lensGeos.fallbackPcb, mats.fallbackBody);
    pcb.castShadow = true;
    pcb.receiveShadow = true;
    const ic = new THREE.Mesh(lensGeos.fallbackIc, mats.fallbackAccent);
    ic.position.z = 0.007;
    group.add(pcb, ic);
  }

  if (scale !== 1) {
    group.scale.setScalar(scale);
  }
  return group;
}

// ---------------------------------------------------------------------------
// 4. Clean GPU Resource Disposal Helper
// ---------------------------------------------------------------------------

function disposeMaterial(mat: THREE.Material): void {
  if (isShared(mat)) return;
  const std = mat as THREE.MeshStandardMaterial;
  const texFields = [
    std.map,
    std.bumpMap,
    std.normalMap,
    std.roughnessMap,
    std.metalnessMap,
    std.emissiveMap,
    std.alphaMap,
  ];
  for (const tex of texFields) {
    if (tex && !isShared(tex)) {
      tex.dispose();
    }
  }
  mat.dispose();
}

/**
 * Recursively disposes non-shared geometries, materials, and textures owned by an Object3D
 * subtree while preserving module-cached shared studio resources.
 */
export function disposeStudioObject(obj: THREE.Object3D): void {
  obj.traverse((node) => {
    const renderable = node as THREE.Mesh & THREE.LineSegments & THREE.Sprite;
    if (renderable.geometry && !isShared(renderable.geometry)) {
      renderable.geometry.dispose();
    }
    if (renderable.material) {
      const mats = Array.isArray(renderable.material) ? renderable.material : [renderable.material];
      for (const m of mats) {
        disposeMaterial(m);
      }
    }
  });
}
