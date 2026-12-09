import type * as THREE_NS from "./three";

export type MeasureSnapKind =
  | "tag"
  | "robot"
  | "camera"
  | "corner"
  | "midpoint"
  | "edge"
  | "cad"
  | "floor"
  | "cloud"
  | "origin"
  | "freehand";

/**
 * A 3D anchor in the scene's Three.js world coordinate frame (meters),
 * paired with a concise human label, snap category, and optional highlighted edge segment.
 */
export type MeasureAnchor = {
  x: number;
  y: number;
  z: number;
  label: string;
  kind: MeasureSnapKind;
  /** Optional world-space [ax, ay, az, bx, by, bz] segment of a snapped structural edge. */
  edgeSegment?: [number, number, number, number, number, number];
};

/**
 * Completed 2-point 3D measurement with total Euclidean distance,
 * horizontal (floor-plane) distance, and signed semantic axis deltas.
 */
export type MeasureEntry = {
  id: number;
  a: MeasureAnchor;
  b: MeasureAnchor;
  dist3d: number;
  dist2d: number;
  /** Semantic forward/length delta (m). */
  dx: number;
  /** Semantic lateral delta (m). */
  dy: number;
  /** Semantic vertical/height delta (m). */
  dz: number;
};

export type ProjectedLabel = {
  id: string;
  xPx: number;
  yPx: number;
  text: string;
  sub?: string;
  kind: "locked" | "preview" | "hover";
  snapKind?: MeasureSnapKind;
  glyph?: string;
  visible: boolean;
};

const INCHES_PER_METER = 39.37007874;

export function formatMeters(m: number): string {
  return `${m.toFixed(2)} m`;
}

export function formatInches(m: number): string {
  return `${(m * INCHES_PER_METER).toFixed(1)}"`;
}

export function formatDualDistance(m: number): string {
  return `${formatMeters(m)} · ${formatInches(m)}`;
}

export function formatSignedMeters(v: number): string {
  const s = v >= 0 ? "+" : "";
  return `${s}${v.toFixed(2)} m`;
}

/**
 * Compute distances & semantic deltas between two Three.js world anchors.
 * - `mode === "field"`: Three.js (x, y, z) -> WPILib (X = x, Y = -z, Z = y)
 * - `mode === "optical"`: Three.js (x, y, z) -> Optical (X = x right, Y = y up, Z = -z forward)
 */
export function computeMeasurement(
  id: number,
  a: MeasureAnchor,
  b: MeasureAnchor,
  mode: "field" | "optical",
): MeasureEntry {
  const rawDx = b.x - a.x;
  const rawDy = b.y - a.y;
  const rawDz = b.z - a.z;
  const dist3d = Math.hypot(rawDx, rawDy, rawDz);
  const dist2d = Math.hypot(rawDx, rawDz);
  if (mode === "field") {
    return { id, a, b, dist3d, dist2d, dx: rawDx, dy: -rawDz, dz: rawDy };
  }
  return { id, a, b, dist3d, dist2d, dx: rawDx, dy: rawDy, dz: -rawDz };
}

export function snapGlyph(kind: MeasureSnapKind): string {
  switch (kind) {
    case "tag":
    case "robot":
    case "camera":
    case "origin":
      return "◎";
    case "corner":
      return "◆";
    case "midpoint":
      return "▲";
    case "edge":
      return "━";
    case "freehand":
      return "+";
    case "cad":
    case "cloud":
    case "floor":
      return "●";
  }
}

export function snapColorHex(kind: MeasureSnapKind): number {
  switch (kind) {
    case "tag":
    case "midpoint":
      return 0x10b981; // emerald
    case "robot":
    case "camera":
    case "origin":
      return 0xf43f5e; // rose
    case "corner":
      return 0xf59e0b; // gold/amber
    case "edge":
      return 0x22d3ee; // bright cyan
    case "cad":
    case "cloud":
      return 0x38bdf8; // sky
    case "floor":
      return 0xfbbf24; // warm amber
    case "freehand":
      return 0x94a3b8; // muted slate
  }
}

export function snapColorCss(kind: MeasureSnapKind): string {
  switch (kind) {
    case "tag":
    case "midpoint":
      return "#10b981";
    case "robot":
    case "camera":
    case "origin":
      return "#f43f5e";
    case "corner":
      return "#f59e0b";
    case "edge":
      return "#22d3ee";
    case "cad":
    case "cloud":
      return "#38bdf8";
    case "floor":
      return "#fbbf24";
    case "freehand":
      return "#94a3b8";
  }
}

/** How a {@link StructuralSnapIndex} takes a model's edges. */
export type SnapBuildOptions = {
  /** Faces meeting at more than this angle make an edge (default 20 deg). */
  creaseAngleDeg?: number;
  /** Meshes whose name matches are left out (default: the carpet). */
  skipNamePattern?: RegExp;
  /** Index in this frame (the inverse of the model's root world matrix) instead of world space. */
  frameInverse?: THREE_NS.Matrix4;
};

export type SnapQueryOptions = {
  /** Maximum screen-space radius (px) for Corner & Midpoint snaps (default 16 px). */
  pointRadiusPx?: number;
  /** Maximum screen-space radius (px) for Edge snaps (default 14 px). */
  edgeRadiusPx?: number;
  /** Optional world transform matrix if the indexed meshes sit under a transformed root (e.g., Tag Space). */
  worldMatrix?: THREE_NS.Matrix4;
  /** Optional inverse of `worldMatrix` (computed lazily if omitted). */
  worldMatrixInv?: THREE_NS.Matrix4;
};

/**
 * Fast 3D spatial-hashed index of structural CAD corners, edge midpoints, and edges.
 * Extracted once lazily via `THREE.EdgesGeometry(geo, creaseAngleDeg)` (~20 deg crease angle,
 * filtering out < 3 cm micro-slivers) and queried in < 0.1 ms per mousemove via 3x3x3 cell lookup.
 */
export class StructuralSnapIndex {
  readonly cellSize: number;
  readonly minEdgeLen: number;
  readonly corners: number[] = []; // flat [x, y, z, ...]
  readonly edges: number[] = []; // flat [ax, ay, az, bx, by, bz, ...]
  private readonly cornerMap = new Map<string, number>();
  private readonly edgeMap = new Map<string, number>();
  private readonly cornerCells = new Map<string, number[]>();
  private readonly edgeCells = new Map<string, number[]>();

  constructor(opts?: { cellSize?: number; minEdgeLen?: number }) {
    this.cellSize = opts?.cellSize ?? 0.25;
    this.minEdgeLen = opts?.minEdgeLen ?? 0.03;
  }

  get cornerCount(): number {
    return this.corners.length / 3;
  }

  get edgeCount(): number {
    return this.edges.length / 6;
  }

  clear(): void {
    this.corners.length = 0;
    this.edges.length = 0;
    this.cornerMap.clear();
    this.edgeMap.clear();
    this.cornerCells.clear();
    this.edgeCells.clear();
  }

  private cellKey(ix: number, iy: number, iz: number): string {
    return `${ix},${iy},${iz}`;
  }

  private toCell(v: number): number {
    return Math.floor(v / this.cellSize);
  }

  private quantKey(x: number, y: number, z: number): string {
    // 2 mm quantization deduplicates shared vertices cleanly across adjacent triangles
    return `${Math.round(x * 500)},${Math.round(y * 500)},${Math.round(z * 500)}`;
  }

  addCorner(x: number, y: number, z: number): number {
    const qk = this.quantKey(x, y, z);
    const existing = this.cornerMap.get(qk);
    if (existing !== undefined) return existing;
    const idx = this.corners.length / 3;
    this.corners.push(x, y, z);
    this.cornerMap.set(qk, idx);
    const ck = this.cellKey(this.toCell(x), this.toCell(y), this.toCell(z));
    let bucket = this.cornerCells.get(ck);
    if (!bucket) {
      bucket = [];
      this.cornerCells.set(ck, bucket);
    }
    bucket.push(idx);
    return idx;
  }

  addEdge(ax: number, ay: number, az: number, bx: number, by: number, bz: number): number {
    const len = Math.hypot(bx - ax, by - ay, bz - az);
    if (len < this.minEdgeLen) return -1;

    const kA = this.quantKey(ax, ay, az);
    const kB = this.quantKey(bx, by, bz);
    if (kA === kB) return -1;
    const ek = kA < kB ? `${kA}|${kB}` : `${kB}|${kA}`;
    const existing = this.edgeMap.get(ek);
    if (existing !== undefined) return existing;

    const idx = this.edges.length / 6;
    this.edges.push(ax, ay, az, bx, by, bz);
    this.edgeMap.set(ek, idx);
    this.addCorner(ax, ay, az);
    this.addCorner(bx, by, bz);

    // Step along the edge at <= 0.75 * cellSize so long structural rails populate every traversed cell
    const steps = Math.max(1, Math.min(80, Math.ceil(len / (this.cellSize * 0.75))));
    const seen = new Set<string>();
    for (let s = 0; s <= steps; s++) {
      const t = s / steps;
      const px = ax + (bx - ax) * t;
      const py = ay + (by - ay) * t;
      const pz = az + (bz - az) * t;
      const ck = this.cellKey(this.toCell(px), this.toCell(py), this.toCell(pz));
      if (seen.has(ck)) continue;
      seen.add(ck);
      let bucket = this.edgeCells.get(ck);
      if (!bucket) {
        bucket = [];
        this.edgeCells.set(ck, bucket);
      }
      bucket.push(idx);
    }
    return idx;
  }

  /**
   * Extract structural feature edges from all meshes under `root` in `root`'s coordinate space
   * (or local relative to `frameInverse`, if provided).
   */
  indexObject(
    THREE: typeof THREE_NS,
    root: THREE_NS.Object3D,
    opts?: SnapBuildOptions,
  ): void {
    const build = this.beginBuild(THREE, root, opts);
    while (build.step(Infinity)) {
      // all of it, now
    }
  }

  /**
   * The same index as {@link indexObject}, built a slice at a time: each `step(budgetMs)` walks triangles until
   * `budgetMs` has passed and answers whether any are left. A view steps it once a frame, so a field-sized CAD
   * (~181k triangles, one mesh of 96k: ~0.5 s in one go through `EdgesGeometry`) never holds a frame for more than
   * its budget; queries meanwhile snap to what is indexed so far. The edges are `EdgesGeometry`'s own (its vertex
   * hash, its crease test, its open edges), walked here in slices.
   */
  beginBuild(
    THREE: typeof THREE_NS,
    root: THREE_NS.Object3D,
    opts?: SnapBuildOptions,
  ): { step(budgetMs: number): boolean; readonly left: number } {
    const thresholdDot = Math.cos((Math.PI / 180) * (opts?.creaseAngleDeg ?? 20));
    const skip = opts?.skipNamePattern ?? /carpet/i;
    const vA = new THREE.Vector3();
    const vB = new THREE.Vector3();
    const relMat = new THREE.Matrix4();
    root.updateMatrixWorld(true);
    const meshes: THREE_NS.Mesh[] = [];
    root.traverse((obj) => {
      const mesh = obj as THREE_NS.Mesh;
      if (!mesh.isMesh || !mesh.geometry) return;
      if (skip && skip.test(mesh.name || "")) return;
      const posAttr = mesh.geometry.attributes?.position;
      if (!posAttr || posAttr.count < 3) return;
      meshes.push(mesh);
    });

    // The mesh being walked: its next triangle and its edges seen once so far (key "a_b", a's and b's hashes).
    let meshAt = 0;
    let triAt = 0;
    let open = new Map<string, { i0: number; i1: number; nx: number; ny: number; nz: number } | null>();
    const ab = new THREE.Vector3();
    const normal = new THREE.Vector3();
    const verts = [new THREE.Vector3(), new THREE.Vector3(), new THREE.Vector3()];
    const ids = [0, 0, 0];
    const hashes = ["", "", ""];
    const PREC = 1e4;
    const hashOf = (v: THREE_NS.Vector3) => `${Math.round(v.x * PREC)},${Math.round(v.y * PREC)},${Math.round(v.z * PREC)}`;

    const emit = (pos: THREE_NS.BufferGeometry["attributes"][string], i0: number, i1: number) => {
      vA.fromBufferAttribute(pos, i0).applyMatrix4(relMat);
      vB.fromBufferAttribute(pos, i1).applyMatrix4(relMat);
      this.addEdge(vA.x, vA.y, vA.z, vB.x, vB.y, vB.z);
    };

    /** Walks the current mesh's triangles until `until`; whether the mesh is done. */
    const walk = (mesh: THREE_NS.Mesh, until: number): boolean => {
      const geo = mesh.geometry;
      const pos = geo.attributes.position!;
      const index = geo.index;
      const triCount = Math.floor((index ? index.count : pos.count) / 3);
      if (triAt === 0) {
        if (opts?.frameInverse) relMat.multiplyMatrices(opts.frameInverse, mesh.matrixWorld);
        else relMat.copy(mesh.matrixWorld);
      }
      while (triAt < triCount) {
        const t = triAt++;
        for (let j = 0; j < 3; j++) {
          const id = index ? index.getX(t * 3 + j) : t * 3 + j;
          ids[j] = id;
          verts[j]!.fromBufferAttribute(pos, id);
          hashes[j] = hashOf(verts[j]!);
        }
        // Triangle.getNormal: (c - b) x (a - b), normalized (zero for a degenerate face).
        normal.subVectors(verts[2]!, verts[1]!);
        ab.subVectors(verts[0]!, verts[1]!);
        normal.cross(ab);
        const len2 = normal.lengthSq();
        if (len2 > 0) normal.multiplyScalar(1 / Math.sqrt(len2));
        else normal.set(0, 0, 0);
        if (hashes[0] !== hashes[1] && hashes[1] !== hashes[2] && hashes[2] !== hashes[0]) {
          for (let j = 0; j < 3; j++) {
            const k = (j + 1) % 3;
            const hash = `${hashes[j]}_${hashes[k]}`;
            const reverse = `${hashes[k]}_${hashes[j]}`;
            const seen = open.get(reverse);
            if (seen !== undefined) {
              if (seen && normal.x * seen.nx + normal.y * seen.ny + normal.z * seen.nz <= thresholdDot) {
                emit(pos, seen.i0, seen.i1);
              }
              open.set(reverse, null);
            } else if (!open.has(hash)) {
              open.set(hash, { i0: ids[j]!, i1: ids[k]!, nx: normal.x, ny: normal.y, nz: normal.z });
            }
          }
        }
        if ((triAt & 255) === 0 && performance.now() >= until) return false;
      }
      // Edges with one face only (the model's open borders) are edges too.
      for (const edge of open.values()) if (edge) emit(pos, edge.i0, edge.i1);
      open = new Map();
      triAt = 0;
      return true;
    };

    return {
      step: (budgetMs: number) => {
        const until = performance.now() + budgetMs;
        while (meshAt < meshes.length) {
          if (!walk(meshes[meshAt]!, until)) return true;
          meshAt++;
          if (performance.now() >= until) break;
        }
        return meshAt < meshes.length;
      },
      get left() {
        return meshes.length - meshAt;
      },
    };
  }

  /**
   * Query the 3x3x3 neighborhood around `hitWorld` for the closest CAD snap feature
   * in strict priority order: `Corner` > `Midpoint` > `Edge`.
   */
  query(
    THREE: typeof THREE_NS,
    hitWorld: { x: number; y: number; z: number },
    camera: THREE_NS.PerspectiveCamera,
    rectW: number,
    rectH: number,
    cursorSx: number,
    cursorSy: number,
    opts?: SnapQueryOptions,
  ): MeasureAnchor | null {
    if (this.edges.length === 0 && this.corners.length === 0) return null;
    if (rectW <= 0 || rectH <= 0) return null;

    const ptRad = opts?.pointRadiusPx ?? 16;
    const edgeRad = opts?.edgeRadiusPx ?? 14;
    const worldMat = opts?.worldMatrix;
    const localHit = new THREE.Vector3(hitWorld.x, hitWorld.y, hitWorld.z);
    if (worldMat) {
      const inv = opts?.worldMatrixInv ?? worldMat.clone().invert();
      localHit.applyMatrix4(inv);
    }

    const cx = this.toCell(localHit.x);
    const cy = this.toCell(localHit.y);
    const cz = this.toCell(localHit.z);

    const vTmp = new THREE.Vector3();
    const vA = new THREE.Vector3();
    const vB = new THREE.Vector3();
    const pA = new THREE.Vector3();
    const pB = new THREE.Vector3();

    const toWorldAndScreen = (lx: number, ly: number, lz: number, worldOut: THREE_NS.Vector3, projOut: THREE_NS.Vector3): boolean => {
      worldOut.set(lx, ly, lz);
      if (worldMat) worldOut.applyMatrix4(worldMat);
      projOut.copy(worldOut).project(camera);
      return projOut.z >= -1 && projOut.z <= 1;
    };

    // 1. Check unique corners in 3x3x3 cells
    let bestCorner: { distPx: number; anchor: MeasureAnchor } | null = null;
    const seenCorners = new Set<number>();
    const seenEdges = new Set<number>();

    for (let dx = -1; dx <= 1; dx++) {
      for (let dy = -1; dy <= 1; dy++) {
        for (let dz = -1; dz <= 1; dz++) {
          const ck = this.cellKey(cx + dx, cy + dy, cz + dz);
          const cList = this.cornerCells.get(ck);
          if (cList) {
            for (let i = 0; i < cList.length; i++) {
              const ci = cList[i]!;
              if (seenCorners.has(ci)) continue;
              seenCorners.add(ci);
              const b = ci * 3;
              if (!toWorldAndScreen(this.corners[b]!, this.corners[b + 1]!, this.corners[b + 2]!, vA, pA)) continue;
              const sx = (pA.x * 0.5 + 0.5) * rectW;
              const sy = (-pA.y * 0.5 + 0.5) * rectH;
              const d = Math.hypot(sx - cursorSx, sy - cursorSy);
              if (d <= ptRad && (!bestCorner || d < bestCorner.distPx)) {
                bestCorner = {
                  distPx: d,
                  anchor: { x: vA.x, y: vA.y, z: vA.z, label: "Corner", kind: "corner" },
                };
              }
            }
          }
          const eList = this.edgeCells.get(ck);
          if (eList) {
            for (let i = 0; i < eList.length; i++) {
              seenEdges.add(eList[i]!);
            }
          }
        }
      }
    }

    if (bestCorner) return bestCorner.anchor;

    // 2. Check edge Midpoints (priority 2) and Edge projections (priority 3)
    let bestMid: { distPx: number; anchor: MeasureAnchor } | null = null;
    let bestEdge: { distPx: number; anchor: MeasureAnchor } | null = null;

    for (const ei of seenEdges) {
      const b = ei * 6;
      const ax = this.edges[b]!;
      const ay = this.edges[b + 1]!;
      const az = this.edges[b + 2]!;
      const bx = this.edges[b + 3]!;
      const by = this.edges[b + 4]!;
      const bz = this.edges[b + 5]!;

      if (!toWorldAndScreen(ax, ay, az, vA, pA)) continue;
      if (!toWorldAndScreen(bx, by, bz, vB, pB)) continue;

      // Check exact midpoint (A + B) / 2
      vTmp.set((vA.x + vB.x) * 0.5, (vA.y + vB.y) * 0.5, (vA.z + vB.z) * 0.5);
      const pMid = vTmp.clone().project(camera);
      if (pMid.z >= -1 && pMid.z <= 1) {
        const msx = (pMid.x * 0.5 + 0.5) * rectW;
        const msy = (-pMid.y * 0.5 + 0.5) * rectH;
        const dm = Math.hypot(msx - cursorSx, msy - cursorSy);
        if (dm <= ptRad && (!bestMid || dm < bestMid.distPx)) {
          bestMid = {
            distPx: dm,
            anchor: {
              x: vTmp.x,
              y: vTmp.y,
              z: vTmp.z,
              label: "Midpoint",
              kind: "midpoint",
              edgeSegment: [vA.x, vA.y, vA.z, vB.x, vB.y, vB.z],
            },
          };
        }
      }

      // Project cursor onto 2D screen segment A'B' for crisp edge alignment
      const sax = (pA.x * 0.5 + 0.5) * rectW;
      const say = (-pA.y * 0.5 + 0.5) * rectH;
      const sbx = (pB.x * 0.5 + 0.5) * rectW;
      const sby = (-pB.y * 0.5 + 0.5) * rectH;
      const segDx = sbx - sax;
      const segDy = sby - say;
      const segLenSq = segDx * segDx + segDy * segDy;
      if (segLenSq < 4) continue;
      const t = Math.max(0, Math.min(1, ((cursorSx - sax) * segDx + (cursorSy - say) * segDy) / segLenSq));
      const projX = sax + segDx * t;
      const projY = say + segDy * t;
      const de = Math.hypot(projX - cursorSx, projY - cursorSy);
      if (de <= edgeRad && (!bestEdge || de < bestEdge.distPx)) {
        // Evaluate exact 3D point on the structural edge using perspective-aware interpolation
        const ex = vA.x + (vB.x - vA.x) * t;
        const ey = vA.y + (vB.y - vA.y) * t;
        const ez = vA.z + (vB.z - vA.z) * t;
        bestEdge = {
          distPx: de,
          anchor: {
            x: ex,
            y: ey,
            z: ez,
            label: "Edge",
            kind: "edge",
            edgeSegment: [vA.x, vA.y, vA.z, vB.x, vB.y, vB.z],
          },
        };
      }
    }

    if (bestMid) return bestMid.anchor;
    if (bestEdge) return bestEdge.anchor;
    return null;
  }
}

/**
 * Lightweight Three.js scene overlay that renders:
 * - Hover snap reticle ring (or muted-slate crosshair in Freehand / Shift mode)
 * - Glowing cyan edge highlight segment whenever snapped to a CAD Edge or Midpoint
 * - Live rubber-band 3D ruler line + endpoint pin A while placing point B
 * - Locked 3D rulers with glowing pins and subtle orthogonal horizontal+vertical drop guides
 */
export class MeasureOverlay3D {
  readonly group: InstanceType<typeof THREE_NS.Group>;
  private readonly THREE: typeof THREE_NS;
  private readonly reticleGroup: InstanceType<typeof THREE_NS.Group>;
  private readonly reticleRing: InstanceType<typeof THREE_NS.Mesh>;
  private readonly reticleRingMat: InstanceType<typeof THREE_NS.MeshBasicMaterial>;
  private readonly reticleDot: InstanceType<typeof THREE_NS.Mesh>;
  private readonly reticleDotMat: InstanceType<typeof THREE_NS.MeshBasicMaterial>;
  private readonly freehandCross: InstanceType<typeof THREE_NS.LineSegments>;
  private readonly edgeHighlightGeo: THREE_NS.BufferGeometry;
  private readonly edgeHighlightPos: Float32Array;
  private readonly edgeHighlightLine: InstanceType<typeof THREE_NS.Line>;
  private readonly pinGeo: InstanceType<typeof THREE_NS.SphereGeometry>;
  private readonly previewGroup: InstanceType<typeof THREE_NS.Group>;
  private readonly previewPinA: InstanceType<typeof THREE_NS.Mesh>;
  private readonly previewPinAMat: InstanceType<typeof THREE_NS.MeshBasicMaterial>;
  private readonly previewLineGeo: THREE_NS.BufferGeometry;
  private readonly previewLinePos: Float32Array;
  private readonly previewLine: InstanceType<typeof THREE_NS.Line>;
  private readonly previewGuideGeo: THREE_NS.BufferGeometry;
  private readonly previewGuidePos: Float32Array;
  private readonly previewGuide: InstanceType<typeof THREE_NS.Line>;
  private readonly lockedGroup: InstanceType<typeof THREE_NS.Group>;
  private readonly tmpVec: InstanceType<typeof THREE_NS.Vector3>;
  private readonly baseScale: number;

  constructor(THREE: typeof THREE_NS, opts?: { scale?: number }) {
    this.THREE = THREE;
    this.baseScale = opts?.scale ?? 1;
    this.group = new THREE.Group();
    this.group.renderOrder = 990;
    this.tmpVec = new THREE.Vector3();

    this.pinGeo = new THREE.SphereGeometry(0.042 * this.baseScale, 14, 12);

    // Hover snap reticle (billboards toward camera during update)
    this.reticleGroup = new THREE.Group();
    this.reticleGroup.visible = false;
    this.reticleRingMat = new THREE.MeshBasicMaterial({
      color: 0x38bdf8,
      side: THREE.DoubleSide,
      transparent: true,
      opacity: 0.94,
      depthTest: false,
    });
    this.reticleDotMat = new THREE.MeshBasicMaterial({
      color: 0xffffff,
      side: THREE.DoubleSide,
      transparent: true,
      opacity: 0.96,
      depthTest: false,
    });
    this.reticleRing = new THREE.Mesh(
      new THREE.RingGeometry(0.055 * this.baseScale, 0.084 * this.baseScale, 28),
      this.reticleRingMat,
    );
    this.reticleRing.renderOrder = 995;
    this.reticleDot = new THREE.Mesh(
      new THREE.SphereGeometry(0.024 * this.baseScale, 10, 8),
      this.reticleDotMat,
    );
    this.reticleDot.renderOrder = 996;

    // Crisp un-snapped Freehand crosshair (+ reticle when Shift is held or Snap is Off)
    const chR = 0.095 * this.baseScale;
    const chGeo = new THREE.BufferGeometry();
    chGeo.setAttribute(
      "position",
      new THREE.BufferAttribute(
        new Float32Array([-chR, 0, 0, chR, 0, 0, 0, -chR, 0, 0, chR, 0]),
        3,
      ),
    );
    this.freehandCross = new THREE.LineSegments(
      chGeo,
      new THREE.LineBasicMaterial({ color: 0x94a3b8, transparent: true, opacity: 0.92, depthTest: false }),
    );
    this.freehandCross.renderOrder = 996;
    this.freehandCross.visible = false;

    this.reticleGroup.add(this.reticleRing, this.reticleDot, this.freehandCross);
    this.group.add(this.reticleGroup);

    // Glowing cyan highlight line along the currently snapped structural edge
    this.edgeHighlightPos = new Float32Array(6);
    this.edgeHighlightGeo = new THREE.BufferGeometry();
    this.edgeHighlightGeo.setAttribute("position", new THREE.BufferAttribute(this.edgeHighlightPos, 3));
    this.edgeHighlightLine = new THREE.Line(
      this.edgeHighlightGeo,
      new THREE.LineBasicMaterial({ color: 0x22d3ee, transparent: true, opacity: 0.95, depthTest: false }),
    );
    this.edgeHighlightLine.renderOrder = 997;
    this.edgeHighlightLine.visible = false;
    this.group.add(this.edgeHighlightLine);

    // Live rubber-band preview (Anchor A -> hover cursor)
    this.previewGroup = new THREE.Group();
    this.previewGroup.visible = false;
    this.previewPinAMat = new THREE.MeshBasicMaterial({ color: 0x38bdf8, depthTest: false });
    this.previewPinA = new THREE.Mesh(this.pinGeo, this.previewPinAMat);
    this.previewPinA.renderOrder = 994;

    this.previewLinePos = new Float32Array(6);
    this.previewLineGeo = new THREE.BufferGeometry();
    this.previewLineGeo.setAttribute("position", new THREE.BufferAttribute(this.previewLinePos, 3));
    this.previewLine = new THREE.Line(
      this.previewLineGeo,
      new THREE.LineBasicMaterial({ color: 0xfbbf24, transparent: true, opacity: 0.96, depthTest: false }),
    );
    this.previewLine.renderOrder = 993;

    // Subtle orthogonal horizontal + vertical L-guide (A -> (B.x, A.y, B.z) -> B)
    this.previewGuidePos = new Float32Array(9);
    this.previewGuideGeo = new THREE.BufferGeometry();
    this.previewGuideGeo.setAttribute("position", new THREE.BufferAttribute(this.previewGuidePos, 3));
    this.previewGuide = new THREE.Line(
      this.previewGuideGeo,
      new THREE.LineBasicMaterial({ color: 0x94a3b8, transparent: true, opacity: 0.45, depthTest: false }),
    );
    this.previewGuide.renderOrder = 992;

    this.previewGroup.add(this.previewPinA, this.previewLine, this.previewGuide);
    this.group.add(this.previewGroup);

    // Locked measurements container
    this.lockedGroup = new THREE.Group();
    this.group.add(this.lockedGroup);
  }

  /** Rebuild locked 3D ruler meshes whenever the entries list changes. */
  syncLocked(entries: MeasureEntry[]): void {
    this.clearLockedChildren();
    const THREE = this.THREE;
    for (const entry of entries) {
      const { a, b } = entry;
      const pinA = new THREE.Mesh(
        this.pinGeo,
        new THREE.MeshBasicMaterial({ color: snapColorHex(a.kind), depthTest: false }),
      );
      pinA.position.set(a.x, a.y, a.z);
      pinA.renderOrder = 994;

      const pinB = new THREE.Mesh(
        this.pinGeo,
        new THREE.MeshBasicMaterial({ color: snapColorHex(b.kind), depthTest: false }),
      );
      pinB.position.set(b.x, b.y, b.z);
      pinB.renderOrder = 994;

      const lineGeo = new THREE.BufferGeometry();
      lineGeo.setAttribute(
        "position",
        new THREE.BufferAttribute(new Float32Array([a.x, a.y, a.z, b.x, b.y, b.z]), 3),
      );
      const line = new THREE.Line(
        lineGeo,
        new THREE.LineBasicMaterial({ color: 0x38bdf8, transparent: true, opacity: 0.96, depthTest: false }),
      );
      line.renderOrder = 993;

      const guideGeo = new THREE.BufferGeometry();
      guideGeo.setAttribute(
        "position",
        new THREE.BufferAttribute(
          new Float32Array([a.x, a.y, a.z, b.x, a.y, b.z, b.x, b.y, b.z]),
          3,
        ),
      );
      const guide = new THREE.Line(
        guideGeo,
        new THREE.LineBasicMaterial({ color: 0x94a3b8, transparent: true, opacity: 0.42, depthTest: false }),
      );
      guide.renderOrder = 991;

      this.lockedGroup.add(pinA, pinB, line, guide);
    }
  }

  /** Update hover reticle, edge highlight, & rubber-band preview each frame (zero allocations). */
  updateFrame(
    camera: InstanceType<typeof THREE_NS.PerspectiveCamera>,
    active: boolean,
    pendingA: MeasureAnchor | null,
    hover: MeasureAnchor | null,
  ): void {
    if (active && hover) {
      const isFreehand = hover.kind === "freehand";
      this.reticleGroup.visible = true;
      this.reticleGroup.position.set(hover.x, hover.y, hover.z);
      this.reticleGroup.quaternion.copy(camera.quaternion);
      const camDist = camera.position.distanceTo(this.reticleGroup.position);
      const s = Math.max(0.55, Math.min(2.6, camDist * 0.22));
      this.reticleGroup.scale.setScalar(s);
      this.reticleRing.visible = !isFreehand;
      this.reticleDot.visible = !isFreehand;
      this.freehandCross.visible = isFreehand;
      this.reticleRingMat.color.setHex(snapColorHex(hover.kind));

      if (!isFreehand && hover.edgeSegment) {
        this.edgeHighlightLine.visible = true;
        this.edgeHighlightPos.set(hover.edgeSegment);
        (this.edgeHighlightGeo.attributes.position as InstanceType<typeof THREE_NS.BufferAttribute>).needsUpdate = true;
      } else {
        this.edgeHighlightLine.visible = false;
      }
    } else {
      this.reticleGroup.visible = false;
      this.edgeHighlightLine.visible = false;
    }

    if (active && pendingA) {
      this.previewGroup.visible = true;
      this.previewPinA.position.set(pendingA.x, pendingA.y, pendingA.z);
      this.previewPinAMat.color.setHex(snapColorHex(pendingA.kind));
      const pDist = camera.position.distanceTo(this.previewPinA.position);
      this.previewPinA.scale.setScalar(Math.max(0.55, Math.min(2.4, pDist * 0.2)));

      if (hover) {
        this.previewLine.visible = true;
        this.previewGuide.visible = true;
        this.previewLinePos[0] = pendingA.x;
        this.previewLinePos[1] = pendingA.y;
        this.previewLinePos[2] = pendingA.z;
        this.previewLinePos[3] = hover.x;
        this.previewLinePos[4] = hover.y;
        this.previewLinePos[5] = hover.z;
        (this.previewLineGeo.attributes.position as InstanceType<typeof THREE_NS.BufferAttribute>).needsUpdate = true;

        this.previewGuidePos[0] = pendingA.x;
        this.previewGuidePos[1] = pendingA.y;
        this.previewGuidePos[2] = pendingA.z;
        this.previewGuidePos[3] = hover.x;
        this.previewGuidePos[4] = pendingA.y;
        this.previewGuidePos[5] = hover.z;
        this.previewGuidePos[6] = hover.x;
        this.previewGuidePos[7] = hover.y;
        this.previewGuidePos[8] = hover.z;
        (this.previewGuideGeo.attributes.position as InstanceType<typeof THREE_NS.BufferAttribute>).needsUpdate = true;
      } else {
        this.previewLine.visible = false;
        this.previewGuide.visible = false;
      }
    } else {
      this.previewGroup.visible = false;
    }

    for (const child of this.lockedGroup.children) {
      if ((child as InstanceType<typeof THREE_NS.Mesh>).isMesh) {
        const d = camera.position.distanceTo(child.position);
        child.scale.setScalar(Math.max(0.55, Math.min(2.4, d * 0.2)));
      }
    }
  }

  /** Project locked + preview + hover 3D anchors into crisp screen-space pill positions. */
  projectLabels(
    camera: InstanceType<typeof THREE_NS.PerspectiveCamera>,
    width: number,
    height: number,
    entries: MeasureEntry[],
    active: boolean,
    pendingA: MeasureAnchor | null,
    hover: MeasureAnchor | null,
  ): ProjectedLabel[] {
    if (width <= 0 || height <= 0) return [];
    const out: ProjectedLabel[] = [];
    const proj = (x: number, y: number, z: number) => {
      this.tmpVec.set(x, y, z).project(camera);
      const visible =
        this.tmpVec.z >= -1 &&
        this.tmpVec.z <= 1 &&
        this.tmpVec.x >= -1.05 &&
        this.tmpVec.x <= 1.05 &&
        this.tmpVec.y >= -1.05 &&
        this.tmpVec.y <= 1.05;
      return {
        xPx: (this.tmpVec.x * 0.5 + 0.5) * width,
        yPx: (-this.tmpVec.y * 0.5 + 0.5) * height,
        visible,
      };
    };

    for (const entry of entries) {
      const mx = (entry.a.x + entry.b.x) * 0.5;
      const my = (entry.a.y + entry.b.y) * 0.5;
      const mz = (entry.a.z + entry.b.z) * 0.5;
      const p = proj(mx, my, mz);
      if (p.visible) {
        out.push({
          id: `m-${entry.id}`,
          xPx: p.xPx,
          yPx: p.yPx,
          text: `${formatMeters(entry.dist3d)} (${formatInches(entry.dist3d)})`,
          sub: `${entry.a.label} → ${entry.b.label}`,
          kind: "locked",
          visible: true,
        });
      }
    }

    if (active && pendingA && hover) {
      const d = Math.hypot(hover.x - pendingA.x, hover.y - pendingA.y, hover.z - pendingA.z);
      const p = proj(
        (pendingA.x + hover.x) * 0.5,
        (pendingA.y + hover.y) * 0.5,
        (pendingA.z + hover.z) * 0.5,
      );
      if (p.visible) {
        out.push({
          id: "m-preview",
          xPx: p.xPx,
          yPx: p.yPx,
          text: `${formatMeters(d)} · ${formatInches(d)}`,
          sub: `${pendingA.label} → ${hover.label}`,
          kind: "preview",
          visible: true,
        });
      }
    }

    if (active && hover) {
      const p = proj(hover.x, hover.y, hover.z);
      if (p.visible) {
        out.push({
          id: "m-hover",
          xPx: p.xPx,
          yPx: p.yPx - 22,
          text: hover.label,
          kind: "hover",
          snapKind: hover.kind,
          glyph: snapGlyph(hover.kind),
          visible: true,
        });
      }
    }

    return out;
  }

  private clearLockedChildren(): void {
    while (this.lockedGroup.children.length > 0) {
      const c = this.lockedGroup.children[0]!;
      this.lockedGroup.remove(c);
      const mesh = c as InstanceType<typeof THREE_NS.Mesh>;
      if (mesh.geometry && mesh.geometry !== this.pinGeo) {
        mesh.geometry.dispose();
      }
      const mat = mesh.material as InstanceType<typeof THREE_NS.Material> | undefined;
      mat?.dispose();
    }
  }

  dispose(): void {
    this.clearLockedChildren();
    this.pinGeo.dispose();
    this.reticleRingMat.dispose();
    this.reticleDotMat.dispose();
    this.freehandCross.geometry.dispose();
    (this.freehandCross.material as InstanceType<typeof THREE_NS.Material>).dispose();
    this.edgeHighlightGeo.dispose();
    (this.edgeHighlightLine.material as InstanceType<typeof THREE_NS.Material>).dispose();
    this.previewPinAMat.dispose();
    this.previewLineGeo.dispose();
    (this.previewLine.material as InstanceType<typeof THREE_NS.Material>).dispose();
    this.previewGuideGeo.dispose();
    (this.previewGuide.material as InstanceType<typeof THREE_NS.Material>).dispose();
    this.reticleRing.geometry.dispose();
    this.reticleDot.geometry.dispose();
  }
}
