import {
  depthByteTables,
  depthClip,
  depthLutOffset,
  getColormapFloatLut,
  type DepthColormap,
  type DepthCoordFrame,
} from "./depthMath";

/** Convert sRGB [0,1] channel to linear-sRGB so Three.js vertex colors match 2D canvas sRGB 1:1. */
export function srgbToLinear(c: number): number {
  if (c <= 0.04045) return c / 12.92;
  return Math.pow((c + 0.055) / 1.055, 2.4);
}

/**
 * Spatial-voxel deduplicated world-space point accumulator (`Grow (150k)` mapping mode).
 * Quantizes incoming 3D points to a `cellSizeM` grid (default 4 cm) so sweeping a camera
 * builds a dense persistent map of a room without memory growth or duplicate overdraw.
 */
export class VoxelMapAccumulator {
  readonly maxPoints: number;
  readonly cellSizeM: number;
  readonly invCell: number;
  readonly pos: Float32Array;
  readonly rgb: Float32Array;
  readonly dist: Float32Array;
  private readonly occupied = new Map<string, number>();
  private writeCount = 0;

  constructor(maxPoints = 150_000, cellSizeM = 0.04) {
    this.maxPoints = maxPoints;
    this.cellSizeM = cellSizeM;
    this.invCell = 1 / cellSizeM;
    this.pos = new Float32Array(maxPoints * 3);
    this.rgb = new Float32Array(maxPoints * 3);
    this.dist = new Float32Array(maxPoints);
  }

  get count(): number {
    return this.writeCount;
  }

  clear(): void {
    this.occupied.clear();
    this.writeCount = 0;
  }

  /**
   * Insert a frame of points (already transformed into Three.js world space).
   * Returns total accumulated unique voxel points.
   */
  ingest(
    framePos: Float32Array,
    frameCol: Float32Array,
    frameDist: Float32Array,
    count: number,
    minClipM: number,
    maxClipM: number,
  ): number {
    const inv = this.invCell;
    const cap = this.maxPoints;
    for (let i = 0; i < count; i++) {
      const d = frameDist[i]!;
      if (d < minClipM || d > maxClipM) continue;
      const sb = i * 3;
      const x = framePos[sb]!;
      const y = framePos[sb + 1]!;
      const z = framePos[sb + 2]!;
      const key = `${Math.floor(x * inv)},${Math.floor(y * inv)},${Math.floor(z * inv)}`;
      const existing = this.occupied.get(key);
      if (existing !== undefined) {
        // Exponential running average refines voxel coordinates smoothly
        const db = existing * 3;
        this.pos[db] = this.pos[db]! * 0.7 + x * 0.3;
        this.pos[db + 1] = this.pos[db + 1]! * 0.7 + y * 0.3;
        this.pos[db + 2] = this.pos[db + 2]! * 0.7 + z * 0.3;
        this.dist[existing] = this.dist[existing]! * 0.7 + d * 0.3;
        continue;
      }
      if (this.writeCount >= cap) break;
      const idx = this.writeCount++;
      this.occupied.set(key, idx);
      const db = idx * 3;
      this.pos[db] = x;
      this.pos[db + 1] = y;
      this.pos[db + 2] = z;
      this.rgb[db] = frameCol[sb]!;
      this.rgb[db + 1] = frameCol[sb + 1]!;
      this.rgb[db + 2] = frameCol[sb + 2]!;
      this.dist[idx] = d;
    }
    return this.writeCount;
  }
}

export type TriangulateGridParams = {
  gridBytes: Uint8Array;
  gridW: number;
  gridH: number;
  width: number;
  height: number;
  fx: number;
  fy: number;
  cx: number;
  cy: number;
  minM: number;
  maxM: number;
  nearClipM: number;
  farClipM: number;
  coordFrame: DepthCoordFrame;
  worldFromCam?: readonly number[] | null;
  colormap: DepthColormap;
  /** Skip quads where adjacent depth values jump by more than this threshold (default 0.12 m). */
  maxJumpM?: number;
  /** Spatial subsampling stride in grid pixels (default 2 -> clean fast real-time mesh). */
  stride?: number;
};

/**
 * Progressive real-time 3D surface mesh accumulator (ring-buffered up to `maxTris` triangles).
 * Supports both:
 * 1. Direct board-published `map.mesh` / `depth.mesh` triangles, and
 * 2. Live client-side triangulation of incoming `grid_b64` depth frames in world space
 *    (skipping depth discontinuities `|dz| > 0.12 m` so zero stretched webs appear!).
 */
export class ProgressiveMeshAccumulator {
  readonly maxTris: number;
  readonly pos: Float32Array;
  readonly col: Float32Array;
  private triCount = 0;
  private writeTri = 0;
  // Per grid sample, reused every frame: its position, its linear colour, its depth (NaN: no sample).
  private cellPos = new Float32Array(0);
  private cellCol = new Float32Array(0);
  private cellZ = new Float32Array(0);
  private readonly byteMeters = new Float32Array(256);
  private readonly byteLut = new Int16Array(256);
  private readonly byteLinear = new Float32Array(256 * 3);

  constructor(maxTris = 96_000) {
    this.maxTris = maxTris;
    this.pos = new Float32Array(maxTris * 9);
    this.col = new Float32Array(maxTris * 9);
  }

  get triangleCount(): number {
    return this.triCount;
  }

  clear(): void {
    this.triCount = 0;
    this.writeTri = 0;
  }

  /** A triangle of three grid samples from the last frame's pass 1. */
  private pushCells(a: number, b: number, c: number): void {
    const base = this.writeTri * 9;
    const pos = this.pos;
    const col = this.col;
    const cp = this.cellPos;
    const cc = this.cellCol;
    for (let k = 0; k < 3; k++) {
      const s = (k === 0 ? a : k === 1 ? b : c) * 3;
      const o = base + k * 3;
      pos[o] = cp[s]!;
      pos[o + 1] = cp[s + 1]!;
      pos[o + 2] = cp[s + 2]!;
      col[o] = cc[s]!;
      col[o + 1] = cc[s + 1]!;
      col[o + 2] = cc[s + 2]!;
    }
    this.writeTri = (this.writeTri + 1) % this.maxTris;
    if (this.triCount < this.maxTris) this.triCount++;
  }

  private pushTri(
    ax: number, ay: number, az: number, ar: number, ag: number, ab: number,
    bx: number, by: number, bz: number, br: number, bg: number, bb: number,
    cx: number, cy: number, cz: number, cr: number, cg: number, cb: number,
  ): void {
    const base = this.writeTri * 9;
    this.pos[base] = ax; this.pos[base + 1] = ay; this.pos[base + 2] = az;
    this.pos[base + 3] = bx; this.pos[base + 4] = by; this.pos[base + 5] = bz;
    this.pos[base + 6] = cx; this.pos[base + 7] = cy; this.pos[base + 8] = cz;
    this.col[base] = ar; this.col[base + 1] = ag; this.col[base + 2] = ab;
    this.col[base + 3] = br; this.col[base + 4] = bg; this.col[base + 5] = bb;
    this.col[base + 6] = cr; this.col[base + 7] = cg; this.col[base + 8] = cb;
    this.writeTri = (this.writeTri + 1) % this.maxTris;
    if (this.triCount < this.maxTris) this.triCount++;
  }

  /** Replace mesh buffer directly from board-published vertices + triangle indices. */
  ingestBoardMesh(
    vertices: readonly number[],
    indices: readonly number[],
    coordFrame: DepthCoordFrame,
    colormap: DepthColormap,
    nearClipM: number,
    farClipM: number,
  ): number {
    this.clear();
    const isFlu = coordFrame === "flu";
    const lut = getColormapFloatLut(colormap);
    const [clipNear, clipFar] = depthClip(nearClipM, farClipM);

    const readV = (vi: number): [number, number, number, number, number, number] => {
      const b = vi * 3;
      const vx = vertices[b] ?? 0;
      const vy = vertices[b + 1] ?? 0;
      const vz = vertices[b + 2] ?? 0;
      const tx = isFlu ? -vy : vx;
      const ty = isFlu ? vz : -vy;
      const tz = isFlu ? -vx : -vz;
      // A board mesh is in the map's frame, so its colour is by range (no camera to give a forward depth).
      const li = depthLutOffset(Math.hypot(tx, ty, tz), clipNear, clipFar);
      return [tx, ty, tz, srgbToLinear(lut[li]!), srgbToLinear(lut[li + 1]!), srgbToLinear(lut[li + 2]!)];
    };

    const maxTake = Math.min(Math.floor(indices.length / 3), this.maxTris);
    for (let t = 0; t < maxTake; t++) {
      const i0 = indices[t * 3]!;
      const i1 = indices[t * 3 + 1]!;
      const i2 = indices[t * 3 + 2]!;
      const [ax, ay, az, ar, ag, ab] = readV(i0);
      const [bx, by, bz, br, bg, bb] = readV(i1);
      const [cx, cy, cz, cr, cg, cb] = readV(i2);
      this.pushTri(ax, ay, az, ar, ag, ab, bx, by, bz, br, bg, bb, cx, cy, cz, cr, cg, cb);
    }
    return this.triCount;
  }

  /**
   * Triangulate front-facing quads from a depth grid into the progressive ring buffer.
   * When `replace === true` (Live mode), replaces the mesh cleanly each frame;
   * when `replace === false` (Accumulate / Grow mode), appends new world-space chunks over time.
   */
  ingestDepthGrid(p: TriangulateGridParams, replace: boolean): number {
    if (replace) this.clear();
    const { gridBytes, gridW, gridH, width, height, fx, fy, cx, cy, minM, maxM } = p;
    if (gridW < 2 || gridH < 2 || fx <= 0 || fy <= 0) return this.triCount;

    const stride = Math.max(1, p.stride ?? (gridW * gridH > 12000 ? 2 : 1));
    const maxJump = p.maxJumpM ?? 0.12;
    // The 2D overlay's and the 3D cloud's own byte tables: the same clip and colour per byte.
    depthByteTables(minM, maxM, p.nearClipM, p.farClipM, this.byteMeters, this.byteLut);
    const lut = getColormapFloatLut(p.colormap);
    for (let b = 0; b < 256; b++) {
      const li = this.byteLut[b]!;
      if (li < 0) continue;
      this.byteLinear[b * 3] = srgbToLinear(lut[li]!);
      this.byteLinear[b * 3 + 1] = srgbToLinear(lut[li + 1]!);
      this.byteLinear[b * 3 + 2] = srgbToLinear(lut[li + 2]!);
    }

    const scaleX = width / gridW;
    const scaleY = height / gridH;
    const invFx = 1 / fx;
    const invFy = 1 / fy;
    const isFlu = p.coordFrame === "flu";

    const m = p.worldFromCam;
    const hasXform = Boolean(m && m.length >= 12);
    const m00 = hasXform ? m![0]! : 1;
    const m01 = hasXform ? m![1]! : 0;
    const m02 = hasXform ? m![2]! : 0;
    const tx0 = hasXform ? m![3]! : 0;
    const m10 = hasXform ? m![4]! : 0;
    const m11 = hasXform ? m![5]! : 1;
    const m12 = hasXform ? m![6]! : 0;
    const ty0 = hasXform ? m![7]! : 0;
    const m20 = hasXform ? m![8]! : 0;
    const m21 = hasXform ? m![9]! : 0;
    const m22 = hasXform ? m![10]! : 1;
    const tz0 = hasXform ? m![11]! : 0;

    // Pass 1: each sample on the stride grid once (no allocation per sample).
    const cells = gridW * gridH;
    if (this.cellZ.length < cells) {
      this.cellPos = new Float32Array(cells * 3);
      this.cellCol = new Float32Array(cells * 3);
      this.cellZ = new Float32Array(cells);
    }
    const cellPos = this.cellPos;
    const cellCol = this.cellCol;
    const cellZ = this.cellZ;
    for (let gy = 0; gy < gridH; gy += stride) {
      for (let gx = 0; gx < gridW; gx += stride) {
        const c = gy * gridW + gx;
        const byte = gridBytes[c] ?? 0;
        if (this.byteLut[byte]! < 0) {
          cellZ[c] = Number.NaN;
          continue;
        }
        const z = this.byteMeters[byte]!;
        const xc = ((gx + 0.5) * scaleX - cx) * invFx * z;
        const yc = ((gy + 0.5) * scaleY - cy) * invFy * z;
        let wx = xc;
        let wy = yc;
        let wz = z;
        if (hasXform) {
          wx = m00 * xc + m01 * yc + m02 * z + tx0;
          wy = m10 * xc + m11 * yc + m12 * z + ty0;
          wz = m20 * xc + m21 * yc + m22 * z + tz0;
        }
        const o = c * 3;
        cellPos[o] = isFlu ? -wy : wx;
        cellPos[o + 1] = isFlu ? wz : -wy;
        cellPos[o + 2] = isFlu ? -wx : -wz;
        cellCol[o] = this.byteLinear[byte * 3]!;
        cellCol[o + 1] = this.byteLinear[byte * 3 + 1]!;
        cellCol[o + 2] = this.byteLinear[byte * 3 + 2]!;
        cellZ[c] = z;
      }
    }

    // Pass 2: a quad of four samples, unless one is missing or the surface jumps between them.
    for (let gy = 0; gy + stride < gridH; gy += stride) {
      for (let gx = 0; gx + stride < gridW; gx += stride) {
        const c00 = gy * gridW + gx;
        const c10 = c00 + stride;
        const c01 = c00 + stride * gridW;
        const c11 = c01 + stride;
        const z00 = cellZ[c00]!;
        const z10 = cellZ[c10]!;
        const z01 = cellZ[c01]!;
        const z11 = cellZ[c11]!;
        // NaN (no sample) fails every comparison below, so the quad is skipped.
        if (!(z00 === z00 && z10 === z10 && z01 === z01 && z11 === z11)) continue;
        // Scale jump threshold gently with depth (stereo range uncertainty scales ~z^2)
        const jump = maxJump * Math.max(1, z00 * 0.45);
        if (
          Math.abs(z00 - z10) > jump ||
          Math.abs(z00 - z01) > jump ||
          Math.abs(z11 - z10) > jump ||
          Math.abs(z11 - z01) > jump ||
          Math.abs(z00 - z11) > jump * 1.4
        ) {
          continue;
        }
        // Front-facing CCW winding facing the camera (+Z in optical-Three.js)
        this.pushCells(c00, c01, c10);
        this.pushCells(c10, c01, c11);
      }
    }

    return this.triCount;
  }
}

/** Export the reconstructed surface mesh as standard Wavefront ASCII `.OBJ`. */
export function exportMeshObj(positions: Float32Array, triCount: number): string {
  const n = Math.max(0, triCount);
  const lines: string[] = [
    "# Atlas Live 3D Reconstructed Surface Mesh",
    `# Triangles: ${n}`,
    "o atlas_surface_mesh",
  ];
  for (let t = 0; t < n; t++) {
    const b = t * 9;
    lines.push(
      `v ${positions[b]!.toFixed(4)} ${positions[b + 1]!.toFixed(4)} ${positions[b + 2]!.toFixed(4)}`,
      `v ${positions[b + 3]!.toFixed(4)} ${positions[b + 4]!.toFixed(4)} ${positions[b + 5]!.toFixed(4)}`,
      `v ${positions[b + 6]!.toFixed(4)} ${positions[b + 7]!.toFixed(4)} ${positions[b + 8]!.toFixed(4)}`,
    );
  }
  for (let t = 0; t < n; t++) {
    const v0 = t * 3 + 1;
    lines.push(`f ${v0} ${v0 + 1} ${v0 + 2}`);
  }
  return `${lines.join("\n")}\n`;
}
