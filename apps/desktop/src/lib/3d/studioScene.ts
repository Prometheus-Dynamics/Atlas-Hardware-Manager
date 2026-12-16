// Shared Standardized 3D Studio Scene Helper for Atlas:
// Provides identical ACESFilmic studio lighting, PMREM RoomEnvironment reflections,
// matte contact-shadow ground plane with fine procedural studio grid texture,
// cached high-detail FRC Swerve Robot Chassis + Raze optical camera CAD meshes,
// and clean GPU disposal across ImuViewer and Field3DWorkspace.

import * as THREE from "three";
import { RoomEnvironment } from "three/examples/jsm/environments/RoomEnvironment.js";
import { GLTFLoader } from "three/examples/jsm/loaders/GLTFLoader.js";
// The case model is packed without loss (scripts/slim-glb.mjs): every buffer compressed with EXT_meshopt_compression,
// every position and normal the CAD's bit for bit. The compression needs this decoder, which lives in this chunk with
// the scene that loads the model.
import { MeshoptDecoder } from "three/examples/jsm/libs/meshopt_decoder.module.js";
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
  /** ACESFilmic toneMappingExposure. Default 1.08 (exact ImuViewer studio calibration). */
  exposure?: number;
  /** PMREM RoomEnvironment intensity. Default 0.9 (exact ImuViewer studio calibration). */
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
  /** The diffuser's own colour is its light's, so the ring reads in that colour under a bright room light, which
   * turns the default near-white diffuser white whatever it glows. Default off. */
  ringTinted?: boolean;
}

export interface SystemcoreMeshOptions {
  /** Include crisp CAD crease edge lines (35 deg). Default true (disable on low quality / software WebGL). */
  edgeLines?: boolean;
  /** Scale multiplier applied to the GLB model. Default 1.0. */
  scale?: number;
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

type SharedFabricTextures = {
  height: Uint8Array;
  heightSize: number;
  diffuseRed: THREE.CanvasTexture;
  diffuseBlue: THREE.CanvasTexture;
  roughness: THREE.CanvasTexture;
  normal: THREE.CanvasTexture;
};

let cachedFabricTextures: SharedFabricTextures | null = null;
let cachedRobotContactShadowTex: THREE.CanvasTexture | null = null;
const cachedStudioGridTexMap = new Map<string, THREE.CanvasTexture>();
const cachedTeamTexMap = new Map<
  string,
  { map: THREE.CanvasTexture; alpha: THREE.CanvasTexture; bump: THREE.CanvasTexture }
>();

type SharedRobotMats = {
  alu: THREE.MeshStandardMaterial;
  darkAlu: THREE.MeshPhysicalMaterial;
  wheel: THREE.MeshStandardMaterial;
  accent: THREE.MeshStandardMaterial;
  bumperRed: THREE.MeshStandardMaterial;
  bumperBlue: THREE.MeshStandardMaterial;
  contactShadow: THREE.MeshBasicMaterial;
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

// Module-level GLB Scene Cache: every GLB URL (raze-case.glb, systemcore.glb, etc.) is fetched
// and parsed ONCE per session; subsequent mounts receive `cached.clone(true)` sharing GPU buffers.
const glbSceneCache = new Map<string, Promise<THREE.Group>>();
let razeGlbTemplatePromise: Promise<{ group: THREE.Group; edges: Map<string, THREE.EdgesGeometry> } | null> | null = null;
let systemcoreGlbTemplatePromise: Promise<{ group: THREE.Group; edges: Map<string, THREE.EdgesGeometry> } | null> | null = null;

function markMaterialTexturesShared(mat: THREE.Material): void {
  const std = mat as THREE.MeshStandardMaterial;
  const texFields = [
    std.map,
    std.bumpMap,
    std.normalMap,
    std.roughnessMap,
    std.metalnessMap,
    std.emissiveMap,
    std.alphaMap,
    std.aoMap,
    std.lightMap,
    std.displacementMap,
  ];
  for (const tex of texFields) {
    if (tex) markShared(tex);
  }
}

/** Marks a template scene's geometries, materials and textures shared, so disposing a clone leaves them. */
function markSceneShared(scene: THREE.Object3D): void {
  scene.traverse((node) => {
    const renderable = node as THREE.Mesh & THREE.LineSegments;
    if (renderable.geometry) {
      markShared(renderable.geometry);
    }
    if (renderable.material) {
      const mats = Array.isArray(renderable.material) ? renderable.material : [renderable.material];
      for (const m of mats) {
        markShared(m);
        markMaterialTexturesShared(m);
      }
    }
  });
}

function getCachedGlbTemplate(url: string): Promise<THREE.Group> {
  const existing = glbSceneCache.get(url);
  if (existing) return existing;
  const promise = new GLTFLoader()
    .setMeshoptDecoder(MeshoptDecoder)
    .loadAsync(url)
    .then((gltf) => {
      markSceneShared(gltf.scene);
      return gltf.scene;
    })
    .catch((err) => {
      glbSceneCache.delete(url);
      throw err;
    });
  glbSceneCache.set(url, promise);
  return promise;
}

/**
 * Fetches and parses a GLB scene once per session (cached in `glbSceneCache`) and returns
 * a cloned instance sharing the template's `BufferGeometry` and `Texture` GPU buffers.
 * Set `cloneMaterials: true` only when the caller intends to mutate material properties per instance.
 */
export async function loadCachedGlbScene(
  url: string,
  opts?: { cloneMaterials?: boolean },
): Promise<THREE.Group> {
  const template = await getCachedGlbTemplate(url);
  const instance = template.clone(true);
  if (opts?.cloneMaterials) {
    instance.traverse((node) => {
      const renderable = node as THREE.Mesh & THREE.LineSegments;
      if (!renderable.material) return;
      if (Array.isArray(renderable.material)) {
        renderable.material = renderable.material.map((m) => {
          const cloned = m.clone();
          cloned.userData = { ...cloned.userData, [SHARED_FLAG]: false };
          return cloned;
        });
      } else {
        const cloned = renderable.material.clone();
        cloned.userData = { ...cloned.userData, [SHARED_FLAG]: false };
        renderable.material = cloned;
      }
    });
  }
  return instance;
}
type SharedSystemcoreMats = {
  body: THREE.MeshStandardMaterial;
  multi: THREE.MeshStandardMaterial[];
  edgeLine: THREE.LineBasicMaterial;
};
let cachedSystemcoreMats: SharedSystemcoreMats | null = null;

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

function buildCorduraHeightfield(size: number): { height: Uint8Array; warpMask: Uint8Array } {
  const height = new Uint8Array(size * size);
  const warpMask = new Uint8Array(size * size);
  // 16x16 px 2x2 basket-weave repeat cell (16 cells per 256px tile -> 9 tiles/m = 144 cells/m,
  // crisp and unmistakably legible 1000D Cordura nylon up close and natural matte at distance)
  const pitch = 16;
  for (let y = 0; y < size; y++) {
    for (let x = 0; x < size; x++) {
      const gx = x % pitch;
      const gy = y % pitch;
      const cellX = Math.floor(x / pitch) & 1;
      const cellY = Math.floor(y / pitch) & 1;
      const warpOver = (cellX ^ cellY) === 0;
      warpMask[y * size + x] = warpOver ? 1 : 0;

      const u = (gx + 0.5) / pitch;
      const v = (gy + 0.5) / pitch;

      // Twin-filament 2x2 basket-weave profile with deep inter-yarn valleys and crowned ridges
      const along = warpOver ? u : v;
      const across = warpOver ? v : u;
      // Smooth arch along the yarn as it crosses over the perpendicular yarn
      const arch = 0.54 + 0.46 * Math.sin(along * Math.PI);
      // Crowned profile across the bundle width with a subtle center twin-strand groove
      const edgeFalloff = Math.pow(Math.sin(across * Math.PI), 0.72);
      const twinGroove = 1.0 - 0.16 * Math.pow(Math.cos(across * Math.PI * 2), 2) * Math.sin(across * Math.PI);
      // Soft ambient crevice drop right at cell corners where perpendicular yarns cross underneath
      const cornerDip = 1.0 - 0.18 * (1 - Math.sin(along * Math.PI)) * (1 - Math.sin(across * Math.PI));

      // Subtle deterministic micro-grain of spun 1000D nylon filaments
      const hash = Math.sin(x * 12.9898 + y * 78.233) * 43758.5453;
      const grain = (hash - Math.floor(hash) - 0.5) * 0.05;

      const h = (0.14 + 0.82 * arch * edgeFalloff * twinGroove) * cornerDip + grain;
      height[y * size + x] = Math.max(0, Math.min(255, Math.round(h * 255)));
    }
  }
  return { height, warpMask };
}

function configureFabricTexture(tex: THREE.CanvasTexture, isSrgb: boolean): THREE.CanvasTexture {
  tex.wrapS = THREE.RepeatWrapping;
  tex.wrapT = THREE.RepeatWrapping;
  // ExtrudeGeometry UVs are in meters: 9 tiles/m * 16 cells/tile = 144 basket cells/m (~6.9 mm/cell)
  tex.repeat.set(9, 9);
  tex.anisotropy = 8;
  tex.minFilter = THREE.LinearMipmapLinearFilter;
  tex.magFilter = THREE.LinearFilter;
  if (isSrgb) {
    tex.colorSpace = THREE.SRGBColorSpace;
  }
  return markShared(tex);
}

function getFabricTextures(): SharedFabricTextures {
  if (cachedFabricTextures) return cachedFabricTextures;
  const size = 256;
  const { height, warpMask } = buildCorduraHeightfield(size);

  // 1 & 2. Tonal 1000D Cordura Red & Blue Alliance diffuse maps (natural weave AO + warp/weft contrast)
  const buildDiffuse = (baseR: number, baseG: number, baseB: number): THREE.CanvasTexture => {
    const canvas = document.createElement("canvas");
    canvas.width = size;
    canvas.height = size;
    const ctx = canvas.getContext("2d")!;
    const img = ctx.createImageData(size, size);
    for (let i = 0; i < size * size; i++) {
      const h = height[i]! / 255; // ~0.12 in crevices .. ~0.96 on yarn crown
      const isWarp = warpMask[i] === 1;
      // Authentic woven nylon shading: darkened crevices + subtle warp/weft sheen difference
      const shade = 0.74 + 0.32 * h + (isWarp ? 0.035 : -0.025);
      // Slight subtle specular-lift desaturation right on the highest nylon crowns
      const crownLift = Math.max(0, h - 0.72) * 18;
      const p = i * 4;
      img.data[p] = Math.max(0, Math.min(255, Math.round(baseR * shade + crownLift)));
      img.data[p + 1] = Math.max(0, Math.min(255, Math.round(baseG * shade + crownLift * 0.85)));
      img.data[p + 2] = Math.max(0, Math.min(255, Math.round(baseB * shade + crownLift * 0.85)));
      img.data[p + 3] = 255;
    }
    ctx.putImageData(img, 0, 0);
    return configureFabricTexture(new THREE.CanvasTexture(canvas), true);
  };

  const diffuseRed = buildDiffuse(186, 30, 34);
  const diffuseBlue = buildDiffuse(30, 80, 214);

  // 3. Roughness map: matte crevices (~0.94) to soft nylon yarn crowns (~0.68)
  const roughCanvas = document.createElement("canvas");
  roughCanvas.width = size;
  roughCanvas.height = size;
  const rCtx = roughCanvas.getContext("2d")!;
  const rImg = rCtx.createImageData(size, size);
  for (let i = 0; i < size * size; i++) {
    const h = height[i]! / 255;
    const rVal = Math.max(0, Math.min(255, Math.round((0.94 - h * 0.26) * 255)));
    const p = i * 4;
    rImg.data[p] = rVal;
    rImg.data[p + 1] = rVal;
    rImg.data[p + 2] = rVal;
    rImg.data[p + 3] = 255;
  }
  rCtx.putImageData(rImg, 0, 0);
  const roughness = configureFabricTexture(new THREE.CanvasTexture(roughCanvas), false);

  // 4. Tangent-space Normal map derived via Sobel gradient of the Cordura heightfield
  const normCanvas = document.createElement("canvas");
  normCanvas.width = size;
  normCanvas.height = size;
  const nCtx = normCanvas.getContext("2d")!;
  const nImg = nCtx.createImageData(size, size);
  const sample = (sx: number, sy: number) => height[((sy + size) % size) * size + ((sx + size) % size)]! / 255;
  const strength = 2.8;
  for (let y = 0; y < size; y++) {
    for (let x = 0; x < size; x++) {
      const tl = sample(x - 1, y - 1);
      const t = sample(x, y - 1);
      const tr = sample(x + 1, y - 1);
      const l = sample(x - 1, y);
      const r = sample(x + 1, y);
      const bl = sample(x - 1, y + 1);
      const b = sample(x, y + 1);
      const br = sample(x + 1, y + 1);
      const dx = (tr + 2 * r + br - (tl + 2 * l + bl)) * strength;
      const dy = (bl + 2 * b + br - (tl + 2 * t + tr)) * strength;
      const dz = 1.0;
      const invLen = 1 / Math.hypot(dx, dy, dz);
      const p = (y * size + x) * 4;
      nImg.data[p] = Math.round((-dx * invLen * 0.5 + 0.5) * 255);
      nImg.data[p + 1] = Math.round((-dy * invLen * 0.5 + 0.5) * 255);
      nImg.data[p + 2] = Math.round((dz * invLen * 0.5 + 0.5) * 255);
      nImg.data[p + 3] = 255;
    }
  }
  nCtx.putImageData(nImg, 0, 0);
  const normal = configureFabricTexture(new THREE.CanvasTexture(normCanvas), false);

  cachedFabricTextures = { height, heightSize: size, diffuseRed, diffuseBlue, roughness, normal };
  return cachedFabricTextures;
}

function getRobotContactShadowTexture(): THREE.CanvasTexture {
  if (cachedRobotContactShadowTex) return cachedRobotContactShadowTex;
  const size = 256;
  const c = document.createElement("canvas");
  c.width = size;
  c.height = size;
  const ctx = c.getContext("2d")!;
  ctx.clearRect(0, 0, size, size);

  // Soft studio ambient-occlusion contact shadow directly under the swerve chassis & bumpers
  const drawSoftLayer = (pad: number, radius: number, alpha: number, blurPx: number) => {
    ctx.save();
    ctx.filter = `blur(${blurPx}px)`;
    ctx.fillStyle = `rgba(4, 6, 10, ${alpha})`;
    ctx.beginPath();
    ctx.roundRect(pad, pad, size - pad * 2, size - pad * 2, radius);
    ctx.fill();
    ctx.restore();
  };
  drawSoftLayer(30, 34, 0.24, 16);
  drawSoftLayer(42, 26, 0.3, 9);
  drawSoftLayer(52, 20, 0.22, 4);

  const tex = new THREE.CanvasTexture(c);
  tex.anisotropy = 4;
  cachedRobotContactShadowTex = markShared(tex);
  return cachedRobotContactShadowTex;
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

function getTeamDecalTextures(teamNum: string): {
  map: THREE.CanvasTexture;
  alpha: THREE.CanvasTexture;
  bump: THREE.CanvasTexture;
} {
  const key = teamNum.trim().toUpperCase();
  const cached = cachedTeamTexMap.get(key);
  if (cached) return cached;

  const fabric = getFabricTextures();
  const W = 1024;
  const H = 320;

  // 1. Pure satin-white heat-transfer vinyl albedo with subtle impressed Cordura micro-weave.
  //    Keeping the entire RGB canvas white (with letter transparency driven solely by alphaMap)
  //    prevents any dark bilinear filtering halo or seam around anti-aliased letter edges!
  const mapCanvas = document.createElement("canvas");
  mapCanvas.width = W;
  mapCanvas.height = H;
  const mCtx = mapCanvas.getContext("2d")!;
  const mImg = mCtx.createImageData(W, H);
  const fSize = fabric.heightSize;
  for (let y = 0; y < H; y++) {
    const fy = Math.floor(y * 0.85) % fSize;
    for (let x = 0; x < W; x++) {
      const fx = x % fSize;
      const fh = fabric.height[fy * fSize + fx]! / 255;
      // Clean satin-white HTV (#f3f5f8..#fcfdfe) with faint fabric impression (~4% tonal variation)
      const lum = Math.round(240 + fh * 14);
      const p = (y * W + x) * 4;
      mImg.data[p] = lum;
      mImg.data[p + 1] = lum;
      mImg.data[p + 2] = Math.min(255, lum + 2);
      mImg.data[p + 3] = 255;
    }
  }
  mCtx.putImageData(mImg, 0, 0);

  // 2. Crisp transparent-background alpha mask (NO backing box, NO border, ONLY flat vinyl letters)
  const alphaCanvas = document.createElement("canvas");
  alphaCanvas.width = W;
  alphaCanvas.height = H;
  const aCtx = alphaCanvas.getContext("2d")!;
  aCtx.fillStyle = "#000000";
  aCtx.fillRect(0, 0, W, H);

  // 3. Subtle heat-pressed vinyl bump map: soft Cordura weave faintly telegraphing through the vinyl
  const bumpCanvas = document.createElement("canvas");
  bumpCanvas.width = W;
  bumpCanvas.height = H;
  const bCtx = bumpCanvas.getContext("2d")!;
  const bImg = bCtx.createImageData(W, H);
  for (let y = 0; y < H; y++) {
    const fy = Math.floor(y * 0.85) % fSize;
    for (let x = 0; x < W; x++) {
      const fx = x % fSize;
      const fh = fabric.height[fy * fSize + fx]!;
      // Attenuated weave impression (150..235) representing thermally bonded HTV over 1000D Cordura
      const v = Math.round(155 + (fh / 255) * 80);
      const p = (y * W + x) * 4;
      bImg.data[p] = v;
      bImg.data[p + 1] = v;
      bImg.data[p + 2] = v;
      bImg.data[p + 3] = 255;
    }
  }
  bCtx.putImageData(bImg, 0, 0);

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
  const drawGlyphs = (targetCtx: CanvasRenderingContext2D, stroke: string, lineWidth: number) => {
    if (allVector) {
      const gh = 224;
      const gw = Math.min(164, Math.floor((W - 140) / Math.max(1, digits.length) - 42));
      const gap = 44;
      const totalW = digits.length * gw + (digits.length - 1) * gap;
      const startX = (W - totalW) / 2;
      const startY = (H - gh) / 2;
      targetCtx.save();
      targetCtx.transform(1, 0, -0.065, 1, 14, 0);
      targetCtx.lineCap = "square";
      targetCtx.lineJoin = "miter";
      targetCtx.miterLimit = 3;
      targetCtx.strokeStyle = stroke;
      targetCtx.lineWidth = lineWidth;
      digits.forEach((ch, idx) => {
        const pts = GLYPHS[ch]!;
        const ox = startX + idx * (gw + gap);
        targetCtx.beginPath();
        pts.forEach(([px, py], i) => {
          const x = ox + px * gw;
          const y = startY + py * gh;
          if (i === 0) targetCtx.moveTo(x, y);
          else targetCtx.lineTo(x, y);
        });
        targetCtx.stroke();
      });
      targetCtx.restore();
    } else {
      targetCtx.save();
      targetCtx.translate(W / 2, H / 2 + 6);
      targetCtx.scale(0.84, 1.18);
      targetCtx.font = "900 192px 'Eurostile', 'Microgramma', 'Barlow Condensed', 'Roboto Condensed', sans-serif";
      targetCtx.textAlign = "center";
      targetCtx.textBaseline = "middle";
      targetCtx.fillStyle = stroke;
      targetCtx.fillText(key, 0, 0);
      targetCtx.restore();
    }
  };

  // Crisp flat white vinyl silhouette (NO black outline, NO backing box)
  drawGlyphs(aCtx, "#ffffff", 34);

  const mapTex = new THREE.CanvasTexture(mapCanvas);
  mapTex.colorSpace = THREE.SRGBColorSpace;
  mapTex.anisotropy = 8;
  markShared(mapTex);

  const alphaTex = new THREE.CanvasTexture(alphaCanvas);
  alphaTex.anisotropy = 8;
  markShared(alphaTex);

  const bumpTex = new THREE.CanvasTexture(bumpCanvas);
  bumpTex.anisotropy = 8;
  markShared(bumpTex);

  const set = { map: mapTex, alpha: alphaTex, bump: bumpTex };
  cachedTeamTexMap.set(key, set);
  return set;
}

function getRobotMaterials(): SharedRobotMats {
  if (cachedRobotMats) return cachedRobotMats;
  const fabric = getFabricTextures();
  const contactTex = getRobotContactShadowTexture();
  cachedRobotMats = {
    alu: markShared(new THREE.MeshStandardMaterial({ color: 0xcbd5e1, roughness: 0.27, metalness: 0.88 })),
    darkAlu: markShared(
      new THREE.MeshPhysicalMaterial({
        color: 0x2a2f38,
        roughness: 0.38,
        metalness: 0.72,
        clearcoat: 0.22,
        clearcoatRoughness: 0.4,
      }),
    ),
    wheel: markShared(new THREE.MeshStandardMaterial({ color: 0x181a20, roughness: 0.88, metalness: 0.04 })),
    accent: markShared(new THREE.MeshStandardMaterial({ color: 0xe5484d, roughness: 0.3, metalness: 0.72 })),
    bumperRed: markShared(
      new THREE.MeshStandardMaterial({
        color: 0xffffff,
        map: fabric.diffuseRed,
        roughness: 1.0,
        roughnessMap: fabric.roughness,
        metalness: 0.02,
        normalMap: fabric.normal,
        normalScale: new THREE.Vector2(0.62, 0.62),
      }),
    ),
    bumperBlue: markShared(
      new THREE.MeshStandardMaterial({
        color: 0xffffff,
        map: fabric.diffuseBlue,
        roughness: 1.0,
        roughnessMap: fabric.roughness,
        metalness: 0.02,
        normalMap: fabric.normal,
        normalScale: new THREE.Vector2(0.62, 0.62),
      }),
    ),
    contactShadow: markShared(
      new THREE.MeshBasicMaterial({
        map: contactTex,
        transparent: true,
        opacity: 0.78,
        depthWrite: false,
        polygonOffset: true,
        polygonOffsetFactor: -1,
        polygonOffsetUnits: -1,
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
  const baseExposure = opts.exposure ?? 1.08;
  const baseEnvIntensity = opts.envIntensity ?? 0.9;
  const showGround = opts.showGround ?? true;
  const groundSize = opts.groundSize ?? scale * 3.4;
  const initialShadowExtent = opts.shadowExtent ?? scale * 1.4;
  const shadowMapSize = opts.shadowMapSize ?? 1024;
  const shadowOpacity = opts.shadowOpacity ?? 0.38;
  const gridOpacity = opts.gridOpacity ?? 0.36;
  const gridAccentColor = opts.gridAccentColor ?? "#e5484d";
  const maxPixelRatio = Math.min(1.5, opts.maxPixelRatio ?? 1.5);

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
  keyLight.shadow.normalBias = Math.min(0.014, Math.max(0.0008, initialShadowExtent * 0.0022));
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
    keyLight.shadow.normalBias = Math.min(0.014, Math.max(0.0008, shadowExtent * 0.0022));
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
      scene.environmentIntensity = baseEnvIntensity;
      hemiLight.intensity = 0.56;
      keyLight.intensity = 2.45;
      fillLight.intensity = 0.72;
      rimLight.intensity = 1.1;
      renderer.toneMappingExposure = baseExposure;
    } else {
      scene.environment = envTexture;
      scene.environmentIntensity = baseEnvIntensity * 1.04;
      hemiLight.intensity = 0.56;
      keyLight.intensity = 2.55;
      fillLight.intensity = 0.78;
      rimLight.intensity = 1.15;
      renderer.toneMappingExposure = baseExposure * 1.02;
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
// 1b. A team's own robot model (robot_model.rs), in place of the built-in chassis
// ---------------------------------------------------------------------------

let robotModelTemplate: { key: string; scene: Promise<THREE.Group> } | null = null;

/**
 * How a team's CAD model is lit. The studio's light is set for the built-in robot's dark finishes: key, fill, rim,
 * sky and room reflections together give a surface about twice its colour, which tone mapping turns pale for a CAD
 * file's real colours. So a model's own surfaces are drawn at a share of their colour and reflections. A part the
 * file gives no material (most CAD exports colour parts by their vertices) would get glTF's default, a white metal
 * the room turns near-white whatever its colour: it is paint, or bare aluminium when its colour is a light neutral
 * grey (CAD's default for an uncoloured part), which the room's reflections show as metal grey. A see-through part
 * (a BLEND material: polycarbonate) is blended after the solid parts and writes no depth, so what is behind it shows.
 */
export const ROBOT_MODEL_LIGHT = { albedo: 0.6, reflection: 0.6 } as const;
const isAluminium = (c: THREE.Color) => Math.max(c.r, c.g, c.b) - Math.min(c.r, c.g, c.b) < 0.1 && (c.r + c.g + c.b) / 3 > 0.45;
const robotModelSurfaces = new Map<string, THREE.MeshStandardMaterial>();
function robotModelSurface(kind: "paint" | "metal", colored: boolean): THREE.MeshStandardMaterial {
  const key = `${kind}:${colored}`;
  let m = robotModelSurfaces.get(key);
  if (!m) {
    m = new THREE.MeshStandardMaterial({
      name: `cad-${kind}`,
      vertexColors: colored,
      metalness: kind === "metal" ? 0.85 : 0.08,
      roughness: kind === "metal" ? 0.42 : 0.62,
      color: new THREE.Color(1, 1, 1).multiplyScalar(ROBOT_MODEL_LIGHT.albedo),
      envMapIntensity: ROBOT_MODEL_LIGHT.reflection,
    });
    robotModelSurfaces.set(key, m);
  }
  return m;
}
/** A mesh's colour: its first vertex's when coloured by vertices (a CAD part is one colour), else its material's. */
function meshColor(mesh: THREE.Mesh, m: THREE.MeshStandardMaterial): THREE.Color {
  const attr = mesh.geometry.getAttribute("color");
  return attr && attr.count > 0 ? new THREE.Color(attr.getX(0), attr.getY(0), attr.getZ(0)) : m.color.clone();
}
const settled = new WeakSet<THREE.Material>();
function robotModelMaterial(mesh: THREE.Mesh, m: THREE.Material): THREE.Material {
  const std = m as THREE.MeshStandardMaterial;
  if (!std.isMeshStandardMaterial) return m;
  const colored = Boolean(mesh.geometry.getAttribute("color"));
  if (std.transparent || std.opacity < 1) {
    std.transparent = true;
    std.depthWrite = false;
    std.side = THREE.DoubleSide;
    if (!settled.has(std)) {
      settled.add(std);
      std.color.multiplyScalar(ROBOT_MODEL_LIGHT.albedo);
      std.envMapIntensity = ROBOT_MODEL_LIGHT.reflection;
    }
    return m;
  }
  const unset = std.name === "" && std.metalness === 1 && std.roughness === 1 && !std.map && !std.metalnessMap;
  if (unset) return robotModelSurface(isAluminium(meshColor(mesh, std)) ? "metal" : "paint", colored);
  if (!settled.has(std)) {
    settled.add(std);
    std.color.multiplyScalar(ROBOT_MODEL_LIGHT.albedo);
    std.envMapIntensity = ROBOT_MODEL_LIGHT.reflection;
  }
  return m;
}

/**
 * A team's robot model (a GLB in the robot's frame: +x forward, +y up, -z left, metres, the floor at y = 0), parsed
 * once per `key` (its name and revision); each call returns a clone sharing the template's GPU buffers, ready to
 * stand where {@link createStudioRobotMesh}'s chassis would.
 */
/** A word in a CAD part's name (or a parent's) that makes it a bumper. */
const BUMPER_WORDS = ["bumper", "bumpers"];
/** A word in a bumper part's name saying it is the team number on the bumper: it keeps its own colour. */
const BUMPER_NUMBER_WORDS = ["digit", "digits", "number", "numbers", "numerals", "decal", "decals", "lettering"];
/** The alliance colours of a model's bumpers: the built-in robot's fabric colours (`buildDiffuse`), plain, as a CAD
 * part has no texture coordinates for the fabric. */
let modelBumperMats: { red: THREE.MeshStandardMaterial; blue: THREE.MeshStandardMaterial } | null = null;

function nameWords(name: string): string[] {
  return name
    .toLowerCase()
    .split(/[^a-z0-9]+/)
    .filter(Boolean);
}

/** Paints a robot model's bumper parts (a part whose name or a parent's has the word "bumper") in the alliance's
 * colour, leaving the team number on them (a part named "digits", "number", "decal", ...) as it is. Returns the
 * names of the parts painted: none when the CAD names no bumper. */
export function paintModelBumpers(model: THREE.Object3D, alliance: "red" | "blue" | null): string[] {
  modelBumperMats ??= {
    red: markShared(
      new THREE.MeshStandardMaterial({ color: new THREE.Color().setRGB(186 / 255, 30 / 255, 34 / 255, THREE.SRGBColorSpace), roughness: 0.95, metalness: 0.02 }),
    ),
    blue: markShared(
      new THREE.MeshStandardMaterial({ color: new THREE.Color().setRGB(30 / 255, 80 / 255, 214 / 255, THREE.SRGBColorSpace), roughness: 0.95, metalness: 0.02 }),
    ),
  };
  // `null`: the CAD's own bumper colour kept; the bumper parts are still named.
  const paint = alliance === null ? null : alliance === "red" ? modelBumperMats.red : modelBumperMats.blue;
  const painted: string[] = [];
  model.traverse((node) => {
    const mesh = node as THREE.Mesh;
    if (!mesh.isMesh) return;
    let number = false;
    for (let at: THREE.Object3D | null = mesh; at && at !== model; at = at.parent) {
      const words = nameWords(at.name);
      if (words.some((w) => BUMPER_NUMBER_WORDS.includes(w))) number = true;
      if (words.some((w) => BUMPER_WORDS.includes(w))) {
        if (!number) {
          if (paint) {
            mesh.material = paint;
            mesh.renderOrder = 0;
          }
          painted.push(mesh.name || at.name);
        }
        return;
      }
    }
  });
  return painted;
}

export async function createRobotModelMesh(key: string, glb: ArrayBuffer): Promise<THREE.Group> {
  if (robotModelTemplate?.key !== key) {
    const scene = new GLTFLoader()
      .setMeshoptDecoder(MeshoptDecoder)
      .parseAsync(glb.slice(0), "")
      .then((gltf) => {
        gltf.scene.traverse((node) => {
          const mesh = node as THREE.Mesh;
          if (mesh.isMesh) {
            mesh.material = Array.isArray(mesh.material)
              ? mesh.material.map((m) => robotModelMaterial(mesh, m))
              : robotModelMaterial(mesh, mesh.material);
            const seeThrough = (Array.isArray(mesh.material) ? mesh.material : [mesh.material]).some((m) => m.transparent);
            mesh.castShadow = !seeThrough;
            mesh.receiveShadow = !seeThrough;
            if (seeThrough) mesh.renderOrder = 2;
          }
        });
        // Each part keeps the CAD node it was made from, so a part can be found again by the CAD's own index (a
        // camera a robot import picked) in every clone.
        for (const [object, at] of gltf.parser.associations) {
          const node = (at as { nodes?: number } | undefined)?.nodes;
          if ((object as THREE.Object3D).isObject3D && typeof node === "number") {
            (object as THREE.Object3D).userData.gltfNode = node;
          }
        }
        markSceneShared(gltf.scene);
        return gltf.scene;
      });
    robotModelTemplate = { key, scene };
    scene.catch(() => {
      if (robotModelTemplate?.key === key) robotModelTemplate = null;
    });
  }
  const instance = (await robotModelTemplate.scene).clone(true);
  instance.name = "robot-model";
  instance.userData = { ...instance.userData, robotModel: key };
  return instance;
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
  // No team is built in: without one, the bumpers carry no number.
  const teamNumber = (opts.teamNumber ?? "").trim();
  const showTeamDecals = (opts.showTeamDecals ?? true) && teamNumber !== "";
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

  // 0. Soft Grounded Studio Contact AO Shadow directly underneath the chassis & bumpers
  const contactShadow = new THREE.Mesh(unitPlane, mats.contactShadow);
  contactShadow.rotation.x = -Math.PI / 2;
  contactShadow.scale.set(bL + 0.24, bW + 0.24, 1);
  contactShadow.position.y = 0.0015;
  contactShadow.renderOrder = -1;
  root.add(contactShadow);

  // 1. Hollow Rounded 1000D Cordura Fabric Perimeter Bumpers
  const bumperGeo = getBumperGeo(bL, bW, bumperH, chassisL, chassisW);
  const bumper = new THREE.Mesh(bumperGeo, bumperColor === "red" ? mats.bumperRed : mats.bumperBlue);
  bumper.position.y = 0.055 + bumperH;
  bumper.castShadow = true;
  bumper.receiveShadow = true;
  root.add(bumper);

  // 2. Crisp Flat White Heat-Transfer Vinyl Team # Lettering directly on the woven Cordura bumper faces
  //    (ZERO raised backing plate, ZERO rectangular seam — transparent alphaMap leaves ONLY the white letters!)
  if (showTeamDecals) {
    const teamTex = getTeamDecalTextures(teamNumber);
    const decalMat = new THREE.MeshStandardMaterial({
      map: teamTex.map,
      alphaMap: teamTex.alpha,
      bumpMap: teamTex.bump,
      bumpScale: 0.0014,
      transparent: true,
      alphaTest: 0.03,
      depthWrite: false,
      roughness: 0.34,
      metalness: 0.02,
      polygonOffset: true,
      polygonOffsetFactor: -2,
      polygonOffsetUnits: -2,
    });
    const dWLong = Math.min(0.46, Math.max(0.24, chassisL * 0.62));
    const dWWide = Math.min(0.46, Math.max(0.24, chassisW * 0.62));
    const dH = Math.min(0.114, bumperH * 0.78);
    const decalY = 0.055 + bumperH * 0.5;
    // Outer bumper face sits at halfDim + 0.016 (from ExtrudeGeometry bevelSize = 0.016);
    // offset by just 0.8 mm flush onto the Cordura surface with polygonOffset to eliminate z-fighting.
    const flushOffset = 0.0168;
    const addVinylLettering = (x: number, z: number, ry: number, spanW: number) => {
      const letters = new THREE.Mesh(unitPlane, decalMat);
      letters.position.set(x, decalY, z);
      letters.rotation.y = ry;
      letters.scale.set(spanW, dH, 1);
      letters.castShadow = false;
      letters.receiveShadow = true;
      root.add(letters);
    };
    addVinylLettering(bL / 2 + flushOffset, 0, Math.PI / 2, dWWide);
    addVinylLettering(-bL / 2 - flushOffset, 0, -Math.PI / 2, dWWide);
    addVinylLettering(0, bW / 2 + flushOffset, 0, dWLong);
    addVinylLettering(0, -bW / 2 - flushOffset, Math.PI, dWLong);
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
  addBox(chassisL - 0.05, 0.01, chassisW - 0.05, 0, frameY - 0.02, 0, mats.darkAlu, true);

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

function getRazeTemplate(): Promise<{ group: THREE.Group; edges: Map<string, THREE.EdgesGeometry> } | null> {
  if (!razeGlbTemplatePromise) {
    razeGlbTemplatePromise = getCachedGlbTemplate("/models/raze-case.glb")
      .then((rawScene) => {
        const processed = rawScene.clone(true);
        const edges = new Map<string, THREE.EdgesGeometry>();
        let idx = 0;
        processed.traverse((node) => {
          const mesh = node as THREE.Mesh;
          if (mesh.isMesh) {
            const key = mesh.name || `raze_${idx++}`;
            mesh.userData = { ...mesh.userData, razeEdgeKey: key };
            mesh.geometry = markShared(toCreasedNormals(mesh.geometry, Math.PI / 6));
            const part = mesh.name || mesh.parent?.name || "";
            if (part === "TOP" || part === "BOTTOM") {
              edges.set(key, markShared(new THREE.EdgesGeometry(mesh.geometry, 35)));
            }
            // The board's parts carry their own material from the model (devices/tools/case_model.py on dev: each
            // edge part coloured by its KiCad footprint, the PCB green). Every copy draws with it, so none frees it.
            for (const m of Array.isArray(mesh.material) ? mesh.material : [mesh.material]) {
              markShared(m);
              markMaterialTexturesShared(m);
            }
          }
        });
        return { group: processed, edges };
      })
      .catch(() => {
        razeGlbTemplatePromise = null;
        return null;
      });
  }
  return razeGlbTemplatePromise;
}

/**
 * Creates a studio-shaded Raze camera CAD mesh (reusing the cached `/models/raze-case.glb`
 * geometry and PBR materials from ImuViewer) plus an optional lens. The case, its board slab and edge connectors
 * are the CAD's; the lens is a drawn stand-in (the model has no camera module) that shows which way it faces.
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
      color: opts.ringTinted ? diffuserColor : 0xf6f1f2,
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

    const instance = template.group.clone(true);
    let diffuserMesh: THREE.Mesh | null = null;
    instance.traverse((node) => {
      const mesh = node as THREE.Mesh;
      if (!mesh.isMesh) return;
      const part = mesh.name || mesh.parent?.name || "";
      // The case's own parts take the studio's materials; the board and its connectors keep the model's (named
      // after the part), so the openings show what plugs in there. A part with neither is case plastic.
      const own = mesh.material as THREE.Material;
      mesh.material = partMats[part] ?? (own?.name ? own : mats.top);
      // The ring's light, found again to show a board's state on it.
      if (part === "DIFFUSER") {
        mesh.userData.razeRing = true;
        diffuserMesh = mesh;
      }
      mesh.castShadow = true;
      mesh.receiveShadow = true;
      if (edgeLines && (part === "TOP" || part === "BOTTOM")) {
        const key = String(mesh.userData?.razeEdgeKey ?? mesh.name ?? "");
        const edgeGeo = template.edges.get(key);
        if (edgeGeo) {
          mesh.add(new THREE.LineSegments(edgeGeo, mats.edgeLine));
        }
      }
    });
    group.add(instance);

    // Light the REAL CAD `DIFFUSER` squircle mesh directly via a seam-free planar-UV DataTexture
    // mapped to `map` + `emissiveMap` (ZERO extra geometry!). Left unmapped until `setRazeRingPixels()`
    // receives live pixels so static stand-ins keep their exact initial diffuser color.
    if (diffuserMesh) {
      const dMesh = diffuserMesh as THREE.Mesh;
      instance.updateMatrixWorld(true);
      const dBox = new THREE.Box3().setFromObject(dMesh);
      const minX = dBox.min.x;
      const minY = dBox.min.y;
      const spanX = Math.max(1e-5, dBox.max.x - minX);
      const spanY = Math.max(1e-5, dBox.max.y - minY);

      const clonedGeo = dMesh.geometry.clone();
      const posAttr = clonedGeo.getAttribute("position");
      const uvs = new Float32Array(posAttr.count * 2);
      const vTmp = new THREE.Vector3();
      for (let i = 0; i < posAttr.count; i++) {
        vTmp.fromBufferAttribute(posAttr, i).applyMatrix4(dMesh.matrixWorld);
        uvs[i * 2] = Math.max(0, Math.min(1, (vTmp.x - minX) / spanX));
        uvs[i * 2 + 1] = Math.max(0, Math.min(1, (vTmp.y - minY) / spanY));
      }
      clonedGeo.setAttribute("uv", new THREE.BufferAttribute(uvs, 2));
      dMesh.geometry = clonedGeo;

      const texData = new Uint8Array(RING_TEX_SIZE * RING_TEX_SIZE * 4);
      const tex = new THREE.DataTexture(texData, RING_TEX_SIZE, RING_TEX_SIZE, THREE.RGBAFormat);
      tex.colorSpace = THREE.SRGBColorSpace;
      tex.magFilter = THREE.LinearFilter;
      tex.minFilter = THREE.LinearFilter;
      tex.wrapS = THREE.ClampToEdgeWrapping;
      tex.wrapT = THREE.ClampToEdgeWrapping;
      tex.flipY = false;

      // Pure emissive + optical squircle bloom texture (zero off-LED floor so ONLY lit LEDs glow!)
      const emissiveData = new Uint8Array(RING_TEX_SIZE * RING_TEX_SIZE * 4);
      const emissiveTex = new THREE.DataTexture(emissiveData, RING_TEX_SIZE, RING_TEX_SIZE, THREE.RGBAFormat);
      emissiveTex.colorSpace = THREE.SRGBColorSpace;
      emissiveTex.magFilter = THREE.LinearFilter;
      emissiveTex.minFilter = THREE.LinearFilter;
      emissiveTex.wrapS = THREE.ClampToEdgeWrapping;
      emissiveTex.wrapT = THREE.ClampToEdgeWrapping;
      emissiveTex.flipY = false;

      // Two-layer tight additive optical bloom hugging ONLY the real CAD squircle diffuser (zero circles, zero chassis wash!)
      const innerHaloData = new Uint8Array(RING_TEX_SIZE * RING_TEX_SIZE * 4);
      const innerHaloTex = new THREE.DataTexture(innerHaloData, RING_TEX_SIZE, RING_TEX_SIZE, THREE.RGBAFormat);
      innerHaloTex.colorSpace = THREE.SRGBColorSpace;
      innerHaloTex.magFilter = THREE.LinearFilter;
      innerHaloTex.minFilter = THREE.LinearFilter;
      innerHaloTex.wrapS = THREE.ClampToEdgeWrapping;
      innerHaloTex.wrapT = THREE.ClampToEdgeWrapping;
      innerHaloTex.flipY = false;

      const outerHaloData = new Uint8Array(RING_TEX_SIZE * RING_TEX_SIZE * 4);
      const outerHaloTex = new THREE.DataTexture(outerHaloData, RING_TEX_SIZE, RING_TEX_SIZE, THREE.RGBAFormat);
      outerHaloTex.colorSpace = THREE.SRGBColorSpace;
      outerHaloTex.magFilter = THREE.LinearFilter;
      outerHaloTex.minFilter = THREE.LinearFilter;
      outerHaloTex.wrapS = THREE.ClampToEdgeWrapping;
      outerHaloTex.wrapT = THREE.ClampToEdgeWrapping;
      outerHaloTex.flipY = false;

      const innerHaloMat = new THREE.MeshBasicMaterial({
        map: innerHaloTex,
        blending: THREE.AdditiveBlending,
        transparent: true,
        opacity: 0.64,
        depthWrite: false,
        toneMapped: false,
        side: THREE.DoubleSide,
      });
      const innerHaloMesh = new THREE.Mesh(new THREE.PlaneGeometry(spanX * 1.08, spanY * 1.08), innerHaloMat);
      innerHaloMesh.position.set(minX + spanX * 0.5, minY + spanY * 0.5, dBox.max.z + 0.0004);
      innerHaloMesh.visible = false;
      innerHaloMesh.renderOrder = 12;
      group.add(innerHaloMesh);

      const outerHaloMat = new THREE.MeshBasicMaterial({
        map: outerHaloTex,
        blending: THREE.AdditiveBlending,
        transparent: true,
        opacity: 0.32,
        depthWrite: false,
        toneMapped: false,
        side: THREE.DoubleSide,
      });
      const outerHaloMesh = new THREE.Mesh(new THREE.PlaneGeometry(spanX * 1.22, spanY * 1.22), outerHaloMat);
      outerHaloMesh.position.set(minX + spanX * 0.5, minY + spanY * 0.5, dBox.max.z + 0.0007);
      outerHaloMesh.visible = false;
      outerHaloMesh.renderOrder = 13;
      group.add(outerHaloMesh);

      group.userData.razeLedRing = {
        tex,
        texData,
        emissiveTex,
        emissiveData,
        innerHaloTex,
        innerHaloData,
        innerHaloMat,
        innerHaloMesh,
        outerHaloTex,
        outerHaloData,
        outerHaloMat,
        outerHaloMesh,
        active: false,
        diffuserMat,
        defaultColor: opts.ringTinted ? diffuserColor : 0xf6f1f2,
        defaultEmissive: diffuserColor,
        defaultIntensity: diffuserIntensity,
      };
    }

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

const RING_TEX_SIZE = 64;
const RING_TEX_PIXELS = RING_TEX_SIZE * RING_TEX_SIZE;
// Precomputed clockwise angular position [0, 1) + two-layer tight squircle halo masks [0, 1].
let ringTexAngleLut: Float32Array | null = null;
let ringInnerHaloLut: Float32Array | null = null;
let ringOuterHaloLut: Float32Array | null = null;
function getRingTexLuts(): { angle: Float32Array; inner: Float32Array; outer: Float32Array } {
  if (!ringTexAngleLut || !ringInnerHaloLut || !ringOuterHaloLut) {
    ringTexAngleLut = new Float32Array(RING_TEX_PIXELS);
    ringInnerHaloLut = new Float32Array(RING_TEX_PIXELS);
    ringOuterHaloLut = new Float32Array(RING_TEX_PIXELS);
    const inv = 1 / RING_TEX_SIZE;
    const twoPi = Math.PI * 2;
    for (let y = 0; y < RING_TEX_SIZE; y++) {
      const dy = (y + 0.5) * inv - 0.5;
      for (let x = 0; x < RING_TEX_SIZE; x++) {
        const dx = (x + 0.5) * inv - 0.5;
        let a = Math.atan2(dx, dy);
        if (a < 0) a += twoPi;
        const idx = y * RING_TEX_SIZE + x;
        ringTexAngleLut[idx] = a / twoPi;
        // Superellipse (squircle, n=4) matching the exact Raze diffuser shape!
        const sx = Math.abs(dx) * 2;
        const sy = Math.abs(dy) * 2;
        const squircleR = Math.pow(Math.pow(sx, 4) + Math.pow(sy, 4), 0.25);

        // Layer 1 (1.08x plane): crisp radiant LED corona right over the frosted diffuser rim (squircleR ≈ 0.86)
        const dIn = Math.abs(squircleR - 0.86);
        const bandIn = Math.exp(-(dIn * dIn) / (2 * 0.068 * 0.068));
        const edgeIn = Math.max(0, Math.min(1, (0.99 - squircleR) / 0.07));
        const lensIn = Math.max(0, Math.min(1, (squircleR - 0.64) / 0.12));
        ringInnerHaloLut[idx] = bandIn * edgeIn * lensIn;

        // Layer 2 (1.22x plane): soft tight optical bloom falloff hugging the ring perimeter (squircleR ≈ 0.76)
        const dOut = Math.abs(squircleR - 0.76);
        const bandOut = Math.exp(-(dOut * dOut) / (2 * 0.105 * 0.105));
        const edgeOut = Math.max(0, Math.min(1, (0.98 - squircleR) / 0.12));
        const lensOut = Math.max(0, Math.min(1, (squircleR - 0.48) / 0.14));
        ringOuterHaloLut[idx] = bandOut * edgeOut * lensOut;
      }
    }
  }
  return { angle: ringTexAngleLut, inner: ringInnerHaloLut, outer: ringOuterHaloLut };
}

type RazeLedRingHandle = {
  tex: THREE.DataTexture;
  texData: Uint8Array;
  emissiveTex: THREE.DataTexture;
  emissiveData: Uint8Array;
  innerHaloTex: THREE.DataTexture;
  innerHaloData: Uint8Array;
  innerHaloMat: THREE.MeshBasicMaterial;
  innerHaloMesh: THREE.Mesh;
  outerHaloTex: THREE.DataTexture;
  outerHaloData: Uint8Array;
  outerHaloMat: THREE.MeshBasicMaterial;
  outerHaloMesh: THREE.Mesh;
  active: boolean;
  lastPixels?: Uint8Array;
  diffuserMat: THREE.MeshStandardMaterial;
  defaultColor: number;
  defaultEmissive: number;
  defaultIntensity: number;
};

/**
 * Illuminates the REAL CAD squircle `DIFFUSER` mesh on a `loadRazeCameraMesh()` instance directly
 * from live RGBW pixels (`[[r,g,b,w], ...]`). Pass `null` to restore the default static look.
 */
export function setRazeRingPixels(
  razeRoot: THREE.Object3D | null | undefined,
  pixels: readonly [number, number, number, number][] | null | undefined,
): boolean {
  if (!razeRoot) return false;
  const ring = razeRoot.userData?.razeLedRing as RazeLedRingHandle | undefined;
  if (!ring) return false;

  if (!pixels || pixels.length === 0) {
    if (!ring.active) return false;
    ring.active = false;
    ring.lastPixels = undefined;
    ring.diffuserMat.map = null;
    ring.diffuserMat.emissiveMap = null;
    ring.diffuserMat.toneMapped = true;
    ring.diffuserMat.color.setHex(ring.defaultColor);
    ring.diffuserMat.emissive.setHex(ring.defaultEmissive);
    ring.diffuserMat.emissiveIntensity = ring.defaultIntensity;
    ring.diffuserMat.needsUpdate = true;
    ring.innerHaloMesh.visible = false;
    ring.outerHaloMesh.visible = false;
    return true;
  }

  const srcLen = pixels.length;
  // Fast byte-level equality check: skip DataTexture re-rasterization and WebGL redraw when LEDs are unchanged.
  if (ring.active && ring.lastPixels && ring.lastPixels.length === srcLen * 4) {
    let same = true;
    for (let i = 0; i < srcLen; i++) {
      const p = pixels[i] ?? [0, 0, 0, 0];
      const base = i * 4;
      if (
        ring.lastPixels[base] !== (p[0] & 0xff) ||
        ring.lastPixels[base + 1] !== (p[1] & 0xff) ||
        ring.lastPixels[base + 2] !== (p[2] & 0xff) ||
        ring.lastPixels[base + 3] !== (p[3] & 0xff)
      ) {
        same = false;
        break;
      }
    }
    if (same) return false;
  }
  if (!ring.lastPixels || ring.lastPixels.length !== srcLen * 4) {
    ring.lastPixels = new Uint8Array(srcLen * 4);
  }
  for (let i = 0; i < srcLen; i++) {
    const p = pixels[i] ?? [0, 0, 0, 0];
    const base = i * 4;
    ring.lastPixels[base] = p[0] & 0xff;
    ring.lastPixels[base + 1] = p[1] & 0xff;
    ring.lastPixels[base + 2] = p[2] & 0xff;
    ring.lastPixels[base + 3] = p[3] & 0xff;
  }
  const ledR = new Float32Array(srcLen);
  const ledG = new Float32Array(srcLen);
  const ledB = new Float32Array(srcLen);
  let maxLum = 0;
  for (let i = 0; i < srcLen; i++) {
    const p = pixels[i] ?? [0, 0, 0, 0];
    const rLin = Math.min(1, (Math.max(0, p[0]) + Math.max(0, p[3]) * 0.9) / 255);
    const gLin = Math.min(1, (Math.max(0, p[1]) + Math.max(0, p[3]) * 0.88) / 255);
    const bLin = Math.min(1, (Math.max(0, p[2]) + Math.max(0, p[3]) * 0.78) / 255);
    const r = rLin > 0 ? Math.pow(rLin, 1 / 2.2) : 0;
    const g = gLin > 0 ? Math.pow(gLin, 1 / 2.2) : 0;
    const b = bLin > 0 ? Math.pow(bLin, 1 / 2.2) : 0;
    ledR[i] = r;
    ledG[i] = g;
    ledB[i] = b;
    const lum = Math.max(r, g, b);
    if (lum > maxLum) maxLum = lum;
  }

  const { angle: lut, inner: innerLut, outer: outerLut } = getRingTexLuts();
  const data = ring.texData;
  const emData = ring.emissiveData;
  const inData = ring.innerHaloData;
  const outData = ring.outerHaloData;
  for (let k = 0; k < RING_TEX_PIXELS; k++) {
    const f = lut[k]! * srcLen;
    const i0 = Math.floor(f) % srcLen;
    const i1 = (i0 + 1) % srcLen;
    // Smooth cosine blend between neighboring LEDs to mimic frosted polycarbonate light diffusion
    const tRaw = f - Math.floor(f);
    const t = tRaw * tRaw * (3 - 2 * tRaw);
    const r = ledR[i0]! + (ledR[i1]! - ledR[i0]!) * t;
    const g = ledG[i0]! + (ledG[i1]! - ledG[i0]!) * t;
    const b = ledB[i0]! + (ledB[i1]! - ledB[i0]!) * t;
    const lum = Math.max(r, g, b);
    const o = k * 4;
    // Luminous white-hot center lift on lit LEDs so the frosted diffuser looks genuinely backlit
    const core = lum > 0.12 ? Math.pow(lum, 1.5) * 0.34 : 0;
    data[o] = Math.min(255, Math.round((0.12 + r * 0.88 + core) * 255));
    data[o + 1] = Math.min(255, Math.round((0.14 + g * 0.86 + core) * 255));
    data[o + 2] = Math.min(255, Math.round((0.17 + b * 0.83 + core) * 255));
    data[o + 3] = 255;

    // Vivid HDR emissive channel strictly on lit LEDs (off segments remain dark)
    emData[o] = Math.min(255, Math.round((r + core * 0.72) * 255));
    emData[o + 1] = Math.min(255, Math.round((g + core * 0.72) * 255));
    emData[o + 2] = Math.min(255, Math.round((b + core * 0.72) * 255));
    emData[o + 3] = 255;

    // Inner tight radiant LED corona
    const mIn = innerLut[k]!;
    inData[o] = Math.min(255, Math.round((r + core * 0.5) * mIn * 255));
    inData[o + 1] = Math.min(255, Math.round((g + core * 0.5) * mIn * 255));
    inData[o + 2] = Math.min(255, Math.round((b + core * 0.5) * mIn * 255));
    inData[o + 3] = Math.min(255, Math.round(lum * mIn * 255));

    // Outer soft tight bloom falloff
    const mOut = outerLut[k]!;
    outData[o] = Math.min(255, Math.round(r * mOut * 255));
    outData[o + 1] = Math.min(255, Math.round(g * mOut * 255));
    outData[o + 2] = Math.min(255, Math.round(b * mOut * 255));
    outData[o + 3] = Math.min(255, Math.round(lum * mOut * 255));
  }
  ring.tex.needsUpdate = true;
  ring.emissiveTex.needsUpdate = true;
  ring.innerHaloTex.needsUpdate = true;
  ring.outerHaloTex.needsUpdate = true;

  if (!ring.active) {
    ring.active = true;
    ring.diffuserMat.map = ring.tex;
    ring.diffuserMat.emissiveMap = ring.emissiveTex;
    ring.diffuserMat.color.setHex(0xffffff);
    ring.diffuserMat.emissive.setHex(0xffffff);
    ring.diffuserMat.toneMapped = false;
    ring.diffuserMat.needsUpdate = true;
  }
  const lit = maxLum >= 0.02;
  ring.diffuserMat.emissiveIntensity = lit ? 1.15 + maxLum * 1.65 : 0.0;
  ring.innerHaloMesh.visible = lit;
  ring.innerHaloMat.opacity = lit ? 0.30 + maxLum * 0.40 : 0;
  ring.outerHaloMesh.visible = lit;
  ring.outerHaloMat.opacity = lit ? 0.16 + maxLum * 0.19 : 0;
  return true;
}

// ---------------------------------------------------------------------------
// 3b. Cached Official WPILib SystemCore CAD Model Loader (`/models/systemcore.glb`)
// ---------------------------------------------------------------------------

function makeBrushedAnodizedTextures(): { map: THREE.CanvasTexture; roughnessMap: THREE.CanvasTexture } {
  const size = 256;
  const colCanvas = document.createElement("canvas");
  colCanvas.width = size;
  colCanvas.height = size;
  const cCtx = colCanvas.getContext("2d")!;

  const rghCanvas = document.createElement("canvas");
  rghCanvas.width = size;
  rghCanvas.height = size;
  const rCtx = rghCanvas.getContext("2d")!;

  // Fine horizontal CNC-brushed gunmetal slate streaks (albedo high enough to NEVER crush to black).
  cCtx.fillStyle = "#525e70";
  cCtx.fillRect(0, 0, size, size);
  rCtx.fillStyle = "#707070";
  rCtx.fillRect(0, 0, size, size);

  for (let y = 0; y < size; y++) {
    const h1 = Math.sin(y * 19.37 + 1.7) * 43758.5453;
    const f1 = h1 - Math.floor(h1);
    const tone = Math.round(74 + f1 * 26); // #4a..#64 gunmetal brushed variation
    cCtx.fillStyle = `rgb(${tone}, ${tone + 8}, ${tone + 20})`;
    cCtx.fillRect(0, y, size, 1);

    const rTone = Math.round(92 + (1 - f1) * 42);
    rCtx.fillStyle = `rgb(${rTone}, ${rTone}, ${rTone})`;
    rCtx.fillRect(0, y, size, 1);
  }

  // Subtle cross-grain micro-satin highlights.
  for (let i = 0; i < 420; i++) {
    const sx = ((i * 73) % size);
    const sy = ((i * 137) % size);
    const w = 18 + (i % 44);
    cCtx.fillStyle = i % 2 === 0 ? "rgba(210, 224, 240, 0.06)" : "rgba(24, 30, 40, 0.07)";
    cCtx.fillRect(sx, sy, w, 1);
  }

  const map = new THREE.CanvasTexture(colCanvas);
  map.colorSpace = THREE.SRGBColorSpace;
  map.wrapS = THREE.RepeatWrapping;
  map.wrapT = THREE.RepeatWrapping;
  map.repeat.set(3, 3);
  map.anisotropy = 4;

  const roughnessMap = new THREE.CanvasTexture(rghCanvas);
  roughnessMap.wrapS = THREE.RepeatWrapping;
  roughnessMap.wrapT = THREE.RepeatWrapping;
  roughnessMap.repeat.set(3, 3);

  return { map: markShared(map), roughnessMap: markShared(roughnessMap) };
}

function makeSystemcoreTopSilkscreenTexture(): { map: THREE.CanvasTexture; roughnessMap: THREE.CanvasTexture } {
  const W = 2048;
  const H = 1080;
  const c = document.createElement("canvas");
  c.width = W;
  c.height = H;
  const ctx = c.getContext("2d")!;

  const rc = document.createElement("canvas");
  rc.width = W;
  rc.height = H;
  const rctx = rc.getContext("2d")!;

  // 1. Textured dark charcoal powder-coated anodized aluminum base (matches official Beta & unboxing photos)
  ctx.fillStyle = "#31353c";
  ctx.fillRect(0, 0, W, H);
  rctx.fillStyle = "#969696"; // Matte anodized roughness (~0.58)
  rctx.fillRect(0, 0, W, H);

  // Subtle realistic micro-grain powder-coat speckle
  let seed = 0x51a7c0de;
  const rand = () => {
    seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
    return seed / 4294967296;
  };
  for (let i = 0; i < 18000; i++) {
    const x = Math.floor(rand() * W);
    const y = Math.floor(rand() * H);
    const bright = rand() > 0.5;
    ctx.fillStyle = bright ? "rgba(255,255,255,0.032)" : "rgba(0,0,0,0.045)";
    ctx.fillRect(x, y, 2, 2);
  }

  // Subtle inner chamfer border outline
  ctx.strokeStyle = "rgba(255,255,255,0.08)";
  ctx.lineWidth = 4;
  ctx.strokeRect(18, 18, W - 36, H - 36);

  // 2. Top-row dark port recesses & crisp white silkscreen markings (measured directly from systemcore.glb CAD vertices)
  const drawDarkSlot = (x: number, y: number, w: number, h: number, r = 6) => {
    ctx.fillStyle = "#101319";
    ctx.beginPath();
    ctx.roundRect(x, y, w, h, r);
    ctx.fill();
    ctx.strokeStyle = "rgba(255,255,255,0.14)";
    ctx.lineWidth = 2.5;
    ctx.stroke();
  };

  // CONF pinhole (CAD center u=0.1310, cv=0.1036, inner hole w=0.0376)
  ctx.fillStyle = "#0e1116";
  ctx.beginPath();
  ctx.arc(W * 0.131, H * 0.1036, 34, 0, Math.PI * 2);
  ctx.fill();

  // PWR / BRIDGE (CAD inner recess u=[0.1831..0.2600], cv=[0.0386..0.2280], center u=0.2231)
  drawDarkSlot(W * 0.184, H * 0.04, W * 0.075, H * 0.188, 6);

  // LINK USB-C (CAD inner recess u=[0.2895..0.3960], cv=[0.0370..0.1800], center u=0.3413)
  drawDarkSlot(W * 0.29, H * 0.038, W * 0.106, H * 0.142, 22);
  // Metallic USB-C tongue inside LINK (CAD tongue u=[0.3095..0.3765], cv=[0.0820..0.1255])
  ctx.fillStyle = "#9ca3af";
  ctx.beginPath();
  ctx.roundRect(W * 0.31, H * 0.084, W * 0.066, H * 0.04, 12);
  ctx.fill();

  // 5 CAN BUS ports S0..S4 (CAD centers u=[0.4638, 0.5649, 0.6660, 0.7671, 0.8682], inner pocket w=0.050, cv=[0.049..0.152])
  const canCenters = [0.4638, 0.5649, 0.666, 0.7671, 0.8682];
  canCenters.forEach((uc, i) => {
    drawDarkSlot(W * (uc - 0.0245), H * 0.05, W * 0.049, H * 0.101, 5);
    // Crisp silver pin highlights inside CAN jack
    ctx.fillStyle = "#cbd5e1";
    ctx.fillRect(W * (uc - 0.011), H * 0.082, 10, 22);
    ctx.fillRect(W * (uc + 0.006), H * 0.082, 10, 22);
    ctx.fillStyle = "#e2e8f0";
    ctx.font = "600 22px 'IBM Plex Sans', system-ui, sans-serif";
    ctx.textAlign = "center";
    ctx.fillText(`S${i}`, W * uc, H * 0.197);
  });

  // 3. Center recessed glossy OLED bezel + Green PWR, Yellow MODE, Red STATUS LED bars
  // Exact CAD recess: outer bezel u=[0.2622..0.5174], cv=[0.2972..0.5338]
  ctx.fillStyle = "#07090d";
  ctx.beginPath();
  ctx.roundRect(W * 0.2622, H * 0.2972, W * 0.2552, H * 0.2366, 16);
  ctx.fill();
  ctx.strokeStyle = "rgba(255,255,255,0.14)";
  ctx.lineWidth = 3;
  ctx.stroke();
  rctx.fillStyle = "#181818"; // Glossy glass roughness
  rctx.fillRect(W * 0.2622, H * 0.2972, W * 0.2552, H * 0.2366);

  // LED indicator bars aligned to exact CAD recesses: u=[0.2793..0.3189], cv=[0.330..0.373], [0.394..0.437], [0.458..0.502]
  const leds: [number, number, string, string][] = [
    [0.33, 0.043, "#22c55e", "PWR"],
    [0.394, 0.043, "#eab308", "MODE"],
    [0.458, 0.044, "#ef4444", "STATUS"],
  ];
  ctx.textAlign = "right";
  ctx.font = "600 21px 'IBM Plex Sans', system-ui, sans-serif";
  for (const [vy, vh, col, lbl] of leds) {
    ctx.fillStyle = col;
    ctx.beginPath();
    ctx.roundRect(W * 0.2795, H * vy, W * 0.0392, H * vh, 5);
    ctx.fill();
    ctx.fillStyle = "#cbd5e1";
    ctx.fillText(lbl, W * 0.25, H * (vy + vh * 0.5 + 0.007));
  }
  // Subtle recessed OLED viewport glass sheen aligned to exact CAD viewport u=[0.3300..0.5003], cv=[0.3295..0.5015]
  const oledGrad = ctx.createLinearGradient(W * 0.33, H * 0.33, W * 0.5, H * 0.502);
  oledGrad.addColorStop(0, "#101622");
  oledGrad.addColorStop(0.45, "#05070c");
  oledGrad.addColorStop(1, "#0b111d");
  ctx.fillStyle = oledGrad;
  ctx.beginPath();
  ctx.roundRect(W * 0.33, H * 0.3295, W * 0.1703, H * 0.172, 8);
  ctx.fill();
  ctx.strokeStyle = "rgba(148,163,184,0.22)";
  ctx.lineWidth = 2;
  ctx.stroke();

  // 4. RJ45 Ethernet jack uses real 3D CAD shroud + recessed cavity geometry (`matIdx = 1` satin stainless steel
  //    outer bezel & `matIdx = 4` dark interior recess + 3D gold contact pins in `addSystemcoreRj45Details`).
  //    Keep the underlying planar top-face UV region dark charcoal so no fake 2D bars or white paint bleed onto the rim.

  // 5. Bottom-row RSL + 6 SMART I/O + 4 Blue USB 3.0 Type-A + 2 Brass Inserts + 2 I2C (exact CAD coordinates)
  // RSL inner pocket u=[0.0347..0.0835], cv=[0.7525..0.8555], center u=0.0591
  drawDarkSlot(W * 0.035, H * 0.753, W * 0.048, H * 0.102, 5);

  // 6 SMART I/O ports (CAD centers u=[0.1556, 0.2085, 0.2614, 0.3143, 0.3672, 0.4202], inner pocket w=0.0487, cv=[0.8141..0.9551])
  const smartIoCenters = [0.1556, 0.2085, 0.2614, 0.3143, 0.3672, 0.4202];
  smartIoCenters.forEach((uc, i) => {
    drawDarkSlot(W * (uc - 0.021), H * 0.822, W * 0.042, H * 0.124, 5);
    ctx.fillStyle = "#e2e8f0";
    ctx.font = "600 23px 'IBM Plex Sans', system-ui, sans-serif";
    ctx.textAlign = "center";
    ctx.fillText(String(i), W * uc, H * 0.762);
  });

  // Raised USB 3.0 quad housing (CAD outer bezel u=[0.5259..0.8463], cv=[0.7086..0.9505], center u=0.6861)
  ctx.fillStyle = "#23272f";
  ctx.beginPath();
  ctx.roundRect(W * 0.5259, H * 0.7086, W * 0.3204, H * 0.2419, 14);
  ctx.fill();
  ctx.strokeStyle = "rgba(255,255,255,0.14)";
  ctx.lineWidth = 3;
  ctx.stroke();

  // 4 USB 3.0 Type-A slots (CAD openings u_center=[0.5625, 0.6449, 0.7273, 0.8097], w=0.0422, cv=[0.7379..0.9211])
  const usbCenters = [0.5625, 0.6449, 0.7273, 0.8097];
  usbCenters.forEach((uc, i) => {
    const sx = W * (uc - 0.0211);
    const sy = H * 0.7379;
    const sw = W * 0.0422;
    const sh = H * 0.1832;
    drawDarkSlot(sx, sy, sw, sh, 4);
    // Authentic royal-blue USB 3.0 tongue aligned strictly inside each CAD slot
    ctx.fillStyle = "#2563eb";
    ctx.fillRect(W * (uc - 0.0165), H * 0.75, W * 0.013, H * 0.159);
    // Silver shell rim
    ctx.strokeStyle = "#cbd5e1";
    ctx.lineWidth = 4;
    ctx.strokeRect(sx, sy, sw, sh);
    ctx.fillStyle = "#e2e8f0";
    ctx.font = "600 23px 'IBM Plex Sans', system-ui, sans-serif";
    ctx.textAlign = "center";
    ctx.fillText(String(i), W * uc, H * 0.634);
  });

  // 2 Brass/Gold heat-set inserts flanking the USB-A bank (exact CAD hole centers u=[0.4979, 0.8742], cv=0.9274)
  for (const bx of [0.4979, 0.8742]) {
    ctx.fillStyle = "#d4a017";
    ctx.beginPath();
    ctx.arc(W * bx, H * 0.9274, 29, 0, Math.PI * 2);
    ctx.fill();
    rctx.fillStyle = "#484848";
    rctx.beginPath();
    rctx.arc(W * bx, H * 0.9274, 29, 0, Math.PI * 2);
    rctx.fill();
    ctx.fillStyle = "#111318";
    ctx.beginPath();
    ctx.arc(W * bx, H * 0.9274, 15, 0, Math.PI * 2);
    ctx.fill();
  }

  // 2 I2C ports (exact CAD centers u=[0.8858, 0.9387], inner pockets w=0.0487, cv=[0.6766..0.8531])
  const i2cCenters = [0.8858, 0.9387];
  i2cCenters.forEach((uc, i) => {
    drawDarkSlot(W * (uc - 0.021), H * 0.685, W * 0.042, H * 0.158, 5);
    ctx.fillStyle = "#e2e8f0";
    ctx.font = "600 22px 'IBM Plex Sans', system-ui, sans-serif";
    ctx.textAlign = "center";
    ctx.fillText(String(i), W * uc, H * 0.642);
  });

  // 6. Crisp white port silkscreen labels centered directly on each measured port bank
  ctx.fillStyle = "#f1f5f9";
  ctx.textAlign = "center";
  ctx.font = "700 22px 'IBM Plex Sans', system-ui, sans-serif";
  ctx.fillText("CONF", W * 0.131, H * 0.188);
  ctx.font = "700 20px 'IBM Plex Sans', system-ui, sans-serif";
  ctx.fillText("PWR / BRIDGE", W * 0.2231, H * 0.281);
  ctx.font = "700 23px 'IBM Plex Sans', system-ui, sans-serif";
  ctx.fillText("LINK", W * 0.3413, H * 0.236);
  ctx.fillText("CAN BUS", W * 0.666, H * 0.248);
  ctx.fillText("RSL", W * 0.0591, H * 0.71);
  ctx.fillText("SMART I/O", W * 0.2879, H * 0.712);
  ctx.fillText("USB", W * 0.6861, H * 0.592);
  ctx.fillText("I²C", W * 0.9123, H * 0.602);

  const map = new THREE.CanvasTexture(c);
  map.colorSpace = THREE.SRGBColorSpace;
  map.anisotropy = 8;
  map.needsUpdate = true;

  const roughnessMap = new THREE.CanvasTexture(rc);
  roughnessMap.anisotropy = 4;
  roughnessMap.needsUpdate = true;

  return { map: markShared(map), roughnessMap: markShared(roughnessMap) };
}

function getSystemcoreMaterials(): SharedSystemcoreMats {
  if (!cachedSystemcoreMats) {
    const topTex = makeSystemcoreTopSilkscreenTexture();
    const body = markShared(
      new THREE.MeshStandardMaterial({
        color: 0x353942,
        roughness: 0.52,
        metalness: 0.28,
        envMapIntensity: 0.9,
      }),
    );
    const topFace = markShared(
      new THREE.MeshStandardMaterial({
        color: 0xffffff,
        map: topTex.map,
        roughnessMap: topTex.roughnessMap,
        roughness: 0.62,
        metalness: 0.18,
        envMapIntensity: 0.85,
      }),
    );
    const rj45Metal = markShared(
      new THREE.MeshStandardMaterial({
        color: 0x8f98a3,
        roughness: 0.34,
        metalness: 0.78,
        envMapIntensity: 0.92,
      }),
    );
    const oledGlass = markShared(
      new THREE.MeshStandardMaterial({
        color: 0x05070c,
        roughness: 0.08,
        metalness: 0.12,
        envMapIntensity: 1.25,
      }),
    );
    const usbBlue = markShared(
      new THREE.MeshStandardMaterial({
        color: 0x1d4ed8,
        roughness: 0.34,
        metalness: 0.18,
        envMapIntensity: 0.9,
      }),
    );
    const portRecess = markShared(
      new THREE.MeshStandardMaterial({
        color: 0x11141b,
        roughness: 0.72,
        metalness: 0.12,
        envMapIntensity: 0.55,
      }),
    );
    const backplate = markShared(
      new THREE.MeshStandardMaterial({
        color: 0x454c57,
        roughness: 0.36,
        metalness: 0.62,
        envMapIntensity: 1.0,
      }),
    );
    cachedSystemcoreMats = {
      body,
      // Indices match buildSystemcoreMultiMaterialGeometry groups 0..6
      multi: [topFace, rj45Metal, oledGlass, usbBlue, portRecess, backplate, body],
      edgeLine: markShared(
        new THREE.LineBasicMaterial({
          color: 0x94a3b8,
          transparent: true,
          opacity: 0.2,
        }),
      ),
    };
  }
  return cachedSystemcoreMats;
}

/**
 * Generates planar top-face UVs and partitions the non-indexed SystemCore CAD triangles into
 * 7 authentic physical material groups (top silkscreen, brushed stainless RJ45 cage, glossy OLED,
 * royal-blue USB 3.0 recesses, dark connector banks, machined aluminum backplate, matte walls).
 */
function buildSystemcoreMultiMaterialGeometry(src: THREE.BufferGeometry): THREE.BufferGeometry {
  const geo = src.index ? src.toNonIndexed() : src.clone();
  geo.computeBoundingBox();
  if (!geo.getAttribute("normal")) geo.computeVertexNormals();
  const bb = geo.boundingBox!;
  const minX = bb.min.x;
  const minY = bb.min.y;
  const minZ = bb.min.z;
  const spanX = Math.max(1e-5, bb.max.x - minX);
  const spanY = Math.max(1e-5, bb.max.y - minY);
  const spanZ = Math.max(1e-5, bb.max.z - minZ);

  const pos = geo.getAttribute("position");
  const norm = geo.getAttribute("normal");
  const triCount = Math.floor(pos.count / 3);

  const buckets: number[][] = [[], [], [], [], [], [], []];
  for (let t = 0; t < triCount; t++) {
    const i0 = t * 3;
    const cx = (pos.getX(i0) + pos.getX(i0 + 1) + pos.getX(i0 + 2)) / 3;
    const cy = (pos.getY(i0) + pos.getY(i0 + 1) + pos.getY(i0 + 2)) / 3;
    const cz = (pos.getZ(i0) + pos.getZ(i0 + 1) + pos.getZ(i0 + 2)) / 3;
    const nz = (norm.getZ(i0) + norm.getZ(i0 + 1) + norm.getZ(i0 + 2)) / 3;
    const u = (cx - minX) / spanX;
    const v = (cy - minY) / spanY;
    const zn = (cz - minZ) / spanZ;

    let matIdx = 6; // Default matte charcoal anodized walls
    if (nz < -0.72 && zn < 0.25) {
      matIdx = 5; // Machined satin aluminum backplate
    } else if (u >= 0.802 && u <= 0.992 && v >= 0.428 && v <= 0.748 && zn > 0.35) {
      if (zn > 0.992 && u >= 0.818 && u <= 0.975 && v >= 0.456 && v <= 0.720) {
        matIdx = 1; // Inner square-cornered satin brushed stainless RJ45 MagJack shield (zn = 1.000)
      } else if (u >= 0.818 && u <= 0.975 && v >= 0.456 && v <= 0.720) {
        matIdx = 4; // Deep dark recessed RJ45 T-slot walls, latch ledge, cavity floor & bezel seam
      } else {
        matIdx = 6; // Outer rounded anodized charcoal housing bezel (matches USB collar & case body)
      }
    } else if (u >= 0.329 && u <= 0.502 && v >= 0.497 && v <= 0.672 && zn > 0.70 && zn < 0.809) {
      matIdx = 2; // Glossy recessed OLED display glass (leaves 3 CAD LED bars on textured topFace)
    } else if (u >= 0.535 && u <= 0.838 && v >= 0.068 && v <= 0.273 && nz <= 0.68 && zn > 0.32 && zn < 0.98) {
      matIdx = 4; // Dark recessed USB 3.0 inner slot walls (royal-blue tongues sit crisply on topFace)
    } else if (nz > 0.68 && zn > 0.58) {
      matIdx = 0; // Top face with high-DPI planar-UV silkscreen
    } else if (zn > 0.25 && zn < 0.82 && (v > 0.74 || v < 0.30)) {
      matIdx = 4; // Recessed top/bottom connector interiors
    }
    buckets[matIdx]!.push(t);
  }

  const outPos = new Float32Array(triCount * 9);
  const outNorm = new Float32Array(triCount * 9);
  const outUv = new Float32Array(triCount * 6);

  const outGeo = new THREE.BufferGeometry();
  let vertCursor = 0;
  for (let m = 0; m < buckets.length; m++) {
    const list = buckets[m]!;
    const startVert = vertCursor;
    for (let k = 0; k < list.length; k++) {
      const t = list[k]!;
      const srcBase = t * 3;
      for (let c = 0; c < 3; c++) {
        const si = srcBase + c;
        const px = pos.getX(si);
        const py = pos.getY(si);
        const pz = pos.getZ(si);
        outPos[vertCursor * 3] = px;
        outPos[vertCursor * 3 + 1] = py;
        outPos[vertCursor * 3 + 2] = pz;
        outNorm[vertCursor * 3] = norm.getX(si);
        outNorm[vertCursor * 3 + 1] = norm.getY(si);
        outNorm[vertCursor * 3 + 2] = norm.getZ(si);
        outUv[vertCursor * 2] = (px - minX) / spanX;
        outUv[vertCursor * 2 + 1] = (py - minY) / spanY;
        vertCursor++;
      }
    }
    if (list.length > 0) {
      outGeo.addGroup(startVert, list.length * 3, m);
    }
  }

  outGeo.setAttribute("position", new THREE.BufferAttribute(outPos, 3));
  outGeo.setAttribute("normal", new THREE.BufferAttribute(outNorm, 3));
  outGeo.setAttribute("uv", new THREE.BufferAttribute(outUv, 2));
  geo.dispose();
  return outGeo;
}

function getSystemcoreTemplate(): Promise<{ group: THREE.Group; edges: Map<string, THREE.EdgesGeometry> } | null> {
  if (!systemcoreGlbTemplatePromise) {
    systemcoreGlbTemplatePromise = getCachedGlbTemplate("/models/systemcore.glb")
      .then((rawScene) => {
        const processed = rawScene.clone(true);
        const edges = new Map<string, THREE.EdgesGeometry>();
        let idx = 0;
        processed.traverse((node) => {
          const mesh = node as THREE.Mesh;
          if (mesh.isMesh) {
            const key = mesh.name || `sc_${idx++}`;
            mesh.userData = { ...mesh.userData, scEdgeKey: key };
            const creased = toCreasedNormals(mesh.geometry, Math.PI / 6);
            mesh.geometry = markShared(buildSystemcoreMultiMaterialGeometry(creased));
            creased.dispose();
            edges.set(key, markShared(new THREE.EdgesGeometry(mesh.geometry, 35)));
            for (const m of Array.isArray(mesh.material) ? mesh.material : [mesh.material]) {
              markShared(m);
              markMaterialTexturesShared(m);
            }
          }
        });
        return { group: processed, edges };
      })
      .catch(() => {
        systemcoreGlbTemplatePromise = null;
        return null;
      });
  }
  return systemcoreGlbTemplatePromise;
}

let cachedRj45DetailAssets: {
  pinGeo: THREE.BoxGeometry;
  pinMat: THREE.MeshStandardMaterial;
  ledGeo: THREE.BoxGeometry;
  ledGreenMat: THREE.MeshStandardMaterial;
  ledAmberMat: THREE.MeshStandardMaterial;
} | null = null;

function addSystemcoreRj45Details(parent: THREE.Object3D): void {
  if (!cachedRj45DetailAssets) {
    cachedRj45DetailAssets = {
      pinGeo: markShared(new THREE.BoxGeometry(0.0036, 0.00042, 0.00034)),
      pinMat: markShared(
        new THREE.MeshStandardMaterial({
          color: 0xd4a442,
          metalness: 0.88,
          roughness: 0.22,
          envMapIntensity: 1.05,
        }),
      ),
      ledGeo: markShared(new THREE.BoxGeometry(0.0014, 0.0022, 0.00022)),
      ledGreenMat: markShared(
        new THREE.MeshStandardMaterial({
          color: 0x22c55e,
          emissive: 0x15803d,
          emissiveIntensity: 0.55,
          roughness: 0.22,
          metalness: 0.08,
        }),
      ),
      ledAmberMat: markShared(
        new THREE.MeshStandardMaterial({
          color: 0xf59e0b,
          emissive: 0xb45309,
          emissiveIntensity: 0.5,
          roughness: 0.22,
          metalness: 0.08,
        }),
      ),
    };
  }
  const assets = cachedRj45DetailAssets;
  // Exact CAD bounding box of systemcore.glb: X=[-0.06775..0.06775], Y=[-0.03575..0.03575], Z=[-0.014312..0.014312].
  // The actual T-shaped RJ45 socket opening spans u=[0.898..0.948] (latch notch u=[0.948..0.968]),
  // v=[0.505..0.671] (width 11.87 mm), with cavity floor at zn=0.6463 (z=+0.00419 m) and metal face at zn=1.000.
  // Place 8 realistic 1.02 mm-pitch (8P8C) gold contact spring pins against the u=0.898 wall inside the T-slot.
  const pinCenterY = -0.03575 + 0.588 * 0.0715;
  const pinX = -0.06775 + 0.911 * 0.1355;
  const pinZ = -0.014312 + 0.725 * 0.028624;
  for (let p = 0; p < 8; p++) {
    const pin = new THREE.Mesh(assets.pinGeo, assets.pinMat);
    pin.position.set(pinX, pinCenterY + (p - 3.5) * 0.00102, pinZ);
    pin.rotation.y = 0.55; // Angled downward inside the cavity toward the floor (zn=0.646)
    parent.add(pin);
  }
  // Subtle flush green/amber magjack link LED windows nestled inside the inner steel shield corners beside the latch
  const ledX = -0.06775 + 0.960 * 0.1355;
  const ledZ = 0.01432;
  const greenLed = new THREE.Mesh(assets.ledGeo, assets.ledGreenMat);
  greenLed.position.set(ledX, -0.03575 + 0.690 * 0.0715, ledZ);
  parent.add(greenLed);
  const amberLed = new THREE.Mesh(assets.ledGeo, assets.ledAmberMat);
  amberLed.position.set(ledX, -0.03575 + 0.486 * 0.0715, ledZ);
  parent.add(amberLed);
}

/**
 * Loads the official WPILib SystemCore CAD mesh (`/models/systemcore.glb`, 135.4 x 71.6 x 28.6 mm,
 * centered at (0,0,0) with +Z top face) with multi-material PBR shading (matte textured charcoal
 * housing, planar-UV silkscreen top face, glossy recessed OLED + PWR/MODE/STATUS LEDs, brushed
 * stainless RJ45 cage, royal-blue USB 3.0 ports, brass inserts, and machined aluminum backplate).
 */
export async function loadSystemcoreMesh(opts: SystemcoreMeshOptions = {}): Promise<THREE.Group> {
  const edgeLines = opts.edgeLines ?? true;
  const scale = opts.scale ?? 1.0;
  const mats = getSystemcoreMaterials();
  const group = new THREE.Group();

  const template = await getSystemcoreTemplate();
  if (template) {
    const instance = template.group.clone(true);
    instance.traverse((node) => {
      const mesh = node as THREE.Mesh;
      if (!mesh.isMesh) return;
      mesh.material = mats.multi;
      mesh.castShadow = true;
      mesh.receiveShadow = true;
      if (edgeLines) {
        const key = String(mesh.userData.scEdgeKey ?? mesh.name ?? "");
        const edgeGeo = template.edges.get(key);
        if (edgeGeo) {
          mesh.add(new THREE.LineSegments(edgeGeo, mats.edgeLine));
        }
      }
    });
    addSystemcoreRj45Details(instance);
    group.add(instance);
  } else {
    const fallbackGeo = new THREE.BoxGeometry(0.1355, 0.0715, 0.0286);
    const body = new THREE.Mesh(fallbackGeo, mats.body);
    body.castShadow = true;
    body.receiveShadow = true;
    group.add(body);
    if (edgeLines) {
      group.add(new THREE.LineSegments(new THREE.EdgesGeometry(fallbackGeo, 30), mats.edgeLine));
    }
  }

  if (scale !== 1) {
    group.scale.setScalar(scale);
  }
  return group;
}

// ---------------------------------------------------------------------------
// 3c. Cached Official FIRST FRC 2026 REBUILT™ Field CAD Loader (`/models/frc2026-rebuilt.glb`)
// ---------------------------------------------------------------------------

/**
 * Loads the official FIRST FRC 2026 REBUILT™ Block-CAD arena mesh (`/models/frc2026-rebuilt.glb`,
 * 16.541 x 8.069 m, 12 material-grouped draw calls, meshopt-compressed lossless) aligned to
 * sub-millimeter precision with WPILib Blue-origin Three.js Field Space (`X=[0..16.541]`,
 * `Y=Z_up`, `Z=FIELD_W-Y_wpi`). Cached at module level for instant zero-lag workspace switching.
 */
export async function loadFrc2026RebuiltFieldMesh(): Promise<THREE.Group | null> {
  const tpl = await getCachedGlbTemplate("/models/frc2026-rebuilt.glb");
  if (!tpl) return null;
  const instance = tpl.clone(true);
  instance.traverse((node) => {
    const mesh = node as THREE.Mesh;
    if (!mesh.isMesh) return;
    const isApron = /carpet/i.test(mesh.name || "");
    mesh.castShadow = !isApron;
    mesh.receiveShadow = true;
    const mats = Array.isArray(mesh.material) ? mesh.material : [mesh.material];
    for (const m of mats) {
      if (m) markShared(m);
    }
    if (mesh.geometry) markShared(mesh.geometry);
  });
  return instance;
}

export async function loadFtc2027BiobuzzFieldMesh(): Promise<THREE.Group | null> {
  const tpl = await getCachedGlbTemplate("/models/ftc2027-biobuzz.glb");
  if (!tpl) return null;
  const instance = tpl.clone(true);
  instance.traverse((node) => {
    const mesh = node as THREE.Mesh;
    if (!mesh.isMesh) return;
    mesh.castShadow = true;
    mesh.receiveShadow = true;
    const mats = Array.isArray(mesh.material) ? mesh.material : [mesh.material];
    for (const m of mats) {
      if (m) markShared(m);
    }
    if (mesh.geometry) markShared(mesh.geometry);
  });
  return instance;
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
    std.aoMap,
    std.lightMap,
    std.displacementMap,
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
