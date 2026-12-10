// Coordinate conversions, perceptually uniform colormaps, inverse-depth grid decoding,
// outlier clamping, FOV calculation, and ASCII PLY serialization for Eidos `export.depth_json`
// and `export.map_json` payloads.
//
// Eidos optical camera convention: +X right, +Y down, +Z forward.
// WPILib / Helios FLU convention:  +X forward, +Y left, +Z up.
// Depth3D studio Three.js frame:   +X right, +Y up, -Z forward (right-handed).

export type DepthCoordFrame = "optical" | "flu";

export type ColorMode = "turbo" | "height" | "rgb";

export type DepthColormap = "turbo" | "inferno" | "magma" | "grayscale";

/** Right-handed optical (+X right, +Y down, +Z forward) -> Three.js Y-up (+X right, +Y up, -Z forward). */
export function opticalToThree(x: number, y: number, z: number): [number, number, number] {
  return [x, -y, -z];
}

/** Right-handed FLU (+X forward, +Y left, +Z up) -> Three.js Y-up (+X right, +Y up, -Z forward). */
export function fluToDepthThree(x: number, y: number, z: number): [number, number, number] {
  return [-y, z, -x];
}

/**
 * Convert an optical-frame SE3 quaternion (w, x, y, z) into Three.js Quaternion (x, y, z, w)
 * corresponding to R * M_opt * R^T where R = diag(1, -1, -1).
 */
export function opticalQuatToThree(
  qw: number,
  qx: number,
  qy: number,
  qz: number,
): [number, number, number, number] {
  return [qx, -qy, -qz, qw];
}

/**
 * Convert an FLU SE3 quaternion (w, x, y, z) into Three.js Quaternion (x, y, z, w)
 * for the Depth3D studio frame (+X = -Y_flu, +Y = +Z_flu, +Z = -X_flu).
 */
export function fluQuatToDepthThree(
  qw: number,
  qx: number,
  qy: number,
  qz: number,
): [number, number, number, number] {
  return [-qy, qz, -qx, qw];
}

/**
 * Determine whether an Eidos `depth_json` or `map_json` payload uses optical camera coordinates
 * or FLU rig/field coordinates.
 *
 * Note: In Eidos `stereo_export.rs`, top-level `frame` is an integer frame counter (`u64`),
 * while `pose.frame` is `"camera"` or `"rig"`.
 */
export function detectPayloadFrame(
  raw: Record<string, unknown>,
  fallback: DepthCoordFrame = "optical",
): DepthCoordFrame {
  return reportedPayloadFrame(raw) ?? fallback;
}

/** The coordinate frame the payload states, or null when it states none. */
export function reportedPayloadFrame(raw: Record<string, unknown>): DepthCoordFrame | null {
  const coordStr =
    typeof raw.coord_frame === "string"
      ? raw.coord_frame.toLowerCase()
      : typeof raw.frame === "string"
        ? raw.frame.toLowerCase()
        : "";
  if (coordStr === "rig" || coordStr === "robot" || coordStr === "field" || coordStr === "flu") {
    return "flu";
  }
  if (coordStr === "optical" || coordStr === "camera") {
    return "optical";
  }
  const pose = raw.pose as Record<string, unknown> | undefined;
  if (pose && typeof pose === "object" && typeof pose.frame === "string") {
    const pf = pose.frame.toLowerCase();
    if (pf === "rig" || pf === "robot" || pf === "field" || pf === "flu") return "flu";
    if (pf === "camera" || pf === "optical") return "optical";
  }
  return null;
}

/** Perceptually uniform Turbo RGB colormap (0..1 -> [r, g, b] in 0..1). */
export function turboColorRgb(t: number): [number, number, number] {
  const x = Math.max(0, Math.min(1, t));
  const r = Math.max(
    0,
    Math.min(1, 0.1357 + x * (4.6154 + x * (-42.6603 + x * (132.1311 + x * (-152.9424 + x * 59.2864))))),
  );
  const g = Math.max(
    0,
    Math.min(1, 0.0914 + x * (2.1942 + x * (4.843 + x * (-14.185 + x * (4.2773 + x * 2.8296))))),
  );
  const b = Math.max(
    0,
    Math.min(1, 0.1067 + x * (12.6419 + x * (-60.582 + x * (110.3628 + x * (-89.9031 + x * 27.3482))))),
  );
  return [r, g, b];
}

function lerpStops(stops: readonly [number, number, number][], t: number): [number, number, number] {
  const x = Math.max(0, Math.min(1, t)) * (stops.length - 1);
  const i = Math.min(stops.length - 2, Math.floor(x));
  const f = x - i;
  const a = stops[i]!;
  const b = stops[i + 1]!;
  return [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f, a[2] + (b[2] - a[2]) * f];
}

const INFERNO_STOPS: readonly [number, number, number][] = [
  [0.0, 0.0, 0.015],
  [0.258, 0.039, 0.406],
  [0.578, 0.148, 0.404],
  [0.865, 0.317, 0.226],
  [0.988, 0.645, 0.039],
  [0.988, 0.998, 0.645],
];

const MAGMA_STOPS: readonly [number, number, number][] = [
  [0.0, 0.0, 0.015],
  [0.232, 0.059, 0.437],
  [0.549, 0.161, 0.506],
  [0.870, 0.289, 0.407],
  [0.995, 0.624, 0.427],
  [0.987, 0.991, 0.749],
];

/** Sample any supported depth colormap (`0..1` -> `[r, g, b]` in `0..1`, where `1` = near, `0` = far). */
export function sampleColormapRgb(map: DepthColormap, t: number): [number, number, number] {
  const x = Math.max(0, Math.min(1, t));
  if (map === "inferno") return lerpStops(INFERNO_STOPS, x);
  if (map === "magma") return lerpStops(MAGMA_STOPS, x);
  if (map === "grayscale") return [x, x, x];
  return turboColorRgb(x);
}

const u8LutCache = new Map<DepthColormap, Uint8Array>();
const f32LutCache = new Map<DepthColormap, Float32Array>();

/** Build (and cache) a 256×3 Uint8 RGB LUT for fast 2D heatmap canvas shading. */
export function buildColormapLut(map: DepthColormap): Uint8Array {
  const cached = u8LutCache.get(map);
  if (cached) return cached;
  const lut = new Uint8Array(256 * 3);
  for (let i = 0; i < 256; i++) {
    const [r, g, b] = sampleColormapRgb(map, i / 255);
    lut[i * 3] = Math.round(r * 255);
    lut[i * 3 + 1] = Math.round(g * 255);
    lut[i * 3 + 2] = Math.round(b * 255);
  }
  u8LutCache.set(map, lut);
  return lut;
}

/** Build (and cache) a 256×3 Float32 [0..1] RGB LUT for zero-alloc 3D point-cloud coloring. */
export function getColormapFloatLut(map: DepthColormap): Float32Array {
  const cached = f32LutCache.get(map);
  if (cached) return cached;
  const lut = new Float32Array(256 * 3);
  for (let i = 0; i < 256; i++) {
    const [r, g, b] = sampleColormapRgb(map, i / 255);
    lut[i * 3] = r;
    lut[i * 3 + 1] = g;
    lut[i * 3 + 2] = b;
  }
  f32LutCache.set(map, lut);
  return lut;
}

/** CSS linear-gradient string for the Depth Overlay legend bar (far -> near). */
export function colormapCssGradient(map: DepthColormap): string {
  const stops: string[] = [];
  for (let i = 0; i <= 8; i++) {
    const t = i / 8;
    const [r, g, b] = sampleColormapRgb(map, 1 - t); // left=near(1), right=far(0)
    stops.push(`rgb(${Math.round(r * 255)}, ${Math.round(g * 255)}, ${Math.round(b * 255)}) ${Math.round(t * 100)}%`);
  }
  return `linear-gradient(90deg, ${stops.join(", ")})`;
}

/** Height-based colormap (0..1). */
export function heightColorRgb(y: number, minY = -0.8, maxY = 1.4): [number, number, number] {
  const span = Math.max(0.1, maxY - minY);
  const t = Math.max(0, Math.min(1, (y - minY) / span));
  return turboColorRgb(0.12 + t * 0.78);
}

/**
 * Decode an Eidos inverse-depth u8 byte (`1..255`, `0` = invalid) into meters,
 * matching `stereo_export.rs`: `inv_z = (1/max_m) + ((byte-1)/254) * (1/min_m - 1/max_m)`.
 */
export function inverseDepthByteToMeters(byte: number, minM: number, maxM: number): number | null {
  if (byte <= 0 || !Number.isFinite(minM) || !Number.isFinite(maxM) || minM <= 0 || maxM <= minM) {
    return null;
  }
  const far = 1 / maxM;
  const near = 1 / minM;
  const t = (Math.min(255, byte) - 1) / 254;
  const invZ = far + t * (near - far);
  return invZ > 1e-6 ? 1 / invZ : null;
}

/**
 * The near/far clip the 2D Depth Overlay and the 3D cloud share: at least 5 cm near and 10 cm deep. Both views clip
 * and colour through this one range, so a surface shows in one exactly when it shows in the other.
 */
export function depthClip(nearM: number, farM: number): [number, number] {
  const near = Math.max(0.05, Number.isFinite(nearM) ? nearM : 0.05);
  const far = Math.max(near + 0.1, Number.isFinite(farM) ? farM : near + 0.1);
  return [near, far];
}

/**
 * The offset (x3) into a 256-entry colormap LUT for forward depth `z` inside `[near, far]` (from {@link depthClip}):
 * `near` is the colormap's top (warm), `far` its bottom (cool), linear in metres between them.
 */
export function depthLutOffset(z: number, near: number, far: number): number {
  const norm = 1 - Math.max(0, Math.min(1, (z - near) / (far - near)));
  return Math.round(norm * 255) * 3;
}

/**
 * Per inverse-depth byte (`0..255`): its forward depth in metres (`stereo_export.rs`'s decode, as
 * {@link inverseDepthByteToMeters}) into `meters`, and its colour's LUT offset ({@link depthLutOffset} over
 * `depthClip(nearM, farM)`) into `lutOffset`, `-1` when the byte is invalid or outside the clip. The 2D overlay and
 * the 3D unprojection both read these tables, so a byte is the same colour, and kept or clipped alike, in both; and a
 * frame costs 256 decodes instead of one per pixel.
 */
export function depthByteTables(
  minM: number,
  maxM: number,
  nearM: number,
  farM: number,
  meters: Float32Array,
  lutOffset: Int16Array,
): void {
  const [near, far] = depthClip(nearM, farM);
  meters[0] = 0;
  lutOffset[0] = -1;
  for (let b = 1; b < 256; b++) {
    const z = inverseDepthByteToMeters(b, minM, maxM);
    meters[b] = z ?? 0;
    lutOffset[b] = z === null || z < near || z > far ? -1 : depthLutOffset(z, near, far);
  }
}

const sharedMeters = new Float32Array(256);
const sharedLutOffset = new Int16Array(256);

/**
 * The 2D Depth Overlay of an inverse-depth grid: each of `count` bytes coloured into `rgba` (`count * 4`) through
 * {@link depthByteTables}, transparent where invalid or clipped.
 */
export function colorizeDepthGridInto(
  bytes: Uint8Array,
  count: number,
  minM: number,
  maxM: number,
  nearM: number,
  farM: number,
  colormap: DepthColormap,
  rgba: Uint8ClampedArray,
): void {
  depthByteTables(minM, maxM, nearM, farM, sharedMeters, sharedLutOffset);
  const lut = buildColormapLut(colormap);
  for (let i = 0; i < count; i++) {
    const li = sharedLutOffset[bytes[i] ?? 0]!;
    const o = i * 4;
    if (li < 0) {
      rgba[o + 3] = 0;
      continue;
    }
    rgba[o] = lut[li]!;
    rgba[o + 1] = lut[li + 1]!;
    rgba[o + 2] = lut[li + 2]!;
    rgba[o + 3] = 255;
  }
}

// Module-level base64 decoding LUT (zero allocations per frame)
const B64_LUT = new Int8Array(128).fill(-1);
{
  const alpha = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
  for (let i = 0; i < alpha.length; i++) {
    B64_LUT[alpha.charCodeAt(i)] = i;
  }
  // URL-safe base64 aliases
  B64_LUT["-".charCodeAt(0)] = 62;
  B64_LUT["_".charCodeAt(0)] = 63;
}

let sharedScratchGrid = new Uint8Array(32_768);

/**
 * Decode a base64-encoded inverse-depth u8 grid directly into a pre-allocated `Uint8Array`
 * with zero heap allocations. Returns the number of bytes written (or `-1` on invalid input).
 */
export function decodeDepthGridB64Into(
  b64: string,
  out: Uint8Array,
  expectedLen?: number,
): number {
  const limit =
    expectedLen && expectedLen > 0 ? Math.min(out.length, expectedLen) : out.length;
  let written = 0;
  let buf = 0;
  let bits = 0;
  for (let i = 0; i < b64.length && written < limit; i++) {
    const code = b64.charCodeAt(i);
    if (code === 61) break; // '=' padding
    if (code === 32 || code === 10 || code === 13 || code === 9) continue;
    if (code >= 128) return -1;
    const v = B64_LUT[code]!;
    if (v < 0) return -1;
    buf = ((buf << 6) | v) & 0x3ffff;
    bits += 6;
    if (bits >= 8) {
      bits -= 8;
      out[written++] = (buf >>> bits) & 0xff;
    }
  }
  return written;
}

/** Decode base64-encoded inverse-depth u8 grid (`depth.grid_b64`). */
export function decodeDepthGridB64(b64: string, expectedLen?: number): Uint8Array | null {
  if (!b64) return null;
  const approx = Math.ceil((b64.length * 3) / 4);
  const cap = expectedLen && expectedLen > 0 ? Math.min(approx, expectedLen) : approx;
  const out = new Uint8Array(cap);
  const n = decodeDepthGridB64Into(b64, out, cap);
  if (n < 0) return null;
  return n === out.length ? out : out.subarray(0, n);
}

export interface UnprojectDepthGridParams {
  /** Base64-encoded inverse-depth u8 grid (`grid_w * grid_h`). Optional if `gridBytes` is provided. */
  gridB64?: string;
  /** Pre-decoded inverse-depth u8 grid bytes (avoids redundant base64 decoding). */
  gridBytes?: Uint8Array;
  gridW: number;
  gridH: number;
  /** Full-resolution sensor image width/height in pixels matching `fx, fy, cx, cy`. Required, no fallback. */
  width: number;
  height: number;
  /** Pinhole camera intrinsics in full-resolution pixel coordinates. */
  fx: number;
  fy: number;
  cx: number;
  cy: number;
  /** Metric depth encoding range for u8 values `1..255`. */
  minM: number;
  maxM: number;
  /** Optional row-major 3×4 camera-to-world matrix (`[m00,m01,m02,tx, m10,m11,m12,ty, m20,m21,m22,tz]`). */
  worldFromCam?: readonly number[] | Float32Array | null;
  /** Target coordinate convention before Three.js Y-up mapping. Default `"optical"`. */
  coordFrame?: DepthCoordFrame;
  /** Near/far metric depth clip range in meters (defaults to `minM`..`maxM`). */
  minClipM?: number;
  maxClipM?: number;
  /** Colormap for initial vertex colors. Default `"turbo"`. */
  colormap?: DepthColormap;
  /** Optional caller-owned scratch byte buffer for base64 decoding. */
  scratchBytes?: Uint8Array;
  /** Point index offset to begin writing into output arrays (default `0`). */
  writeOffset?: number;
  /** Maximum number of points to emit (default `floor(positions.length / 3) - writeOffset`). */
  maxPoints?: number;
}

/**
 * Fast, zero-allocation unprojector for Eidos `export.depth_json` inverse-depth grids
 * (`grid_w × grid_h`, up to `200×150 = 30,000` points).
 *
 * Unprojects every valid (`1..255`) inverse-depth pixel via full-res coordinates:
 * `u = (gx + 0.5) * (width / grid_w)`, `v = (gy + 0.5) * (height / grid_h)`,
 * `Xc = (u - cx) * z / fx`, `Yc = (v - cy) * z / fy`, `Zc = z`,
 * optionally transforms by row-major 3×4 `world_from_cam`, maps into Three.js Y-up
 * (`opticalToThree` or `fluToDepthThree`), clips to `[minClipM, maxClipM]`, and writes
 * directly into pre-allocated `positions`, `colors`, and `distances` TypedArrays.
 *
 * Returns the number of valid 3D points written.
 */
export function unprojectDepthGridInto(
  params: UnprojectDepthGridParams,
  positions: Float32Array,
  colors: Float32Array,
  distances: Float32Array,
): number {
  const gridW = Math.floor(params.gridW);
  const gridH = Math.floor(params.gridH);
  const fx = params.fx;
  const fy = params.fy;
  const minM = params.minM;
  const maxM = params.maxM;
  if (
    gridW <= 0 ||
    gridH <= 0 ||
    !Number.isFinite(fx) ||
    !Number.isFinite(fy) ||
    fx <= 0 ||
    fy <= 0 ||
    !Number.isFinite(minM) ||
    !Number.isFinite(maxM) ||
    minM <= 0 ||
    maxM <= minM
  ) {
    return 0;
  }

  // Without the sensor size and principal point the grid cannot be placed in the image: draw nothing.
  if (
    !(params.width > 0) || !(params.height > 0) ||
    !Number.isFinite(params.width) || !Number.isFinite(params.height) ||
    !Number.isFinite(params.cx) || !Number.isFinite(params.cy)
  ) {
    return 0;
  }

  const totalPx = gridW * gridH;
  let bytes: Uint8Array;
  if (params.gridBytes && params.gridBytes.length >= totalPx) {
    bytes = params.gridBytes;
  } else if (params.gridB64) {
    let dst = params.scratchBytes;
    if (!dst || dst.length < totalPx) {
      if (sharedScratchGrid.length < totalPx) {
        sharedScratchGrid = new Uint8Array(totalPx);
      }
      dst = sharedScratchGrid;
    }
    const decoded = decodeDepthGridB64Into(params.gridB64, dst, totalPx);
    if (decoded < totalPx) return 0;
    bytes = dst;
  } else {
    return 0;
  }

  const writeOffset = Math.max(0, Math.floor(params.writeOffset ?? 0));
  const capByBuf = Math.min(
    Math.floor(positions.length / 3) - writeOffset,
    Math.floor(colors.length / 3) - writeOffset,
    distances.length - writeOffset,
  );
  const maxPts =
    params.maxPoints !== undefined ? Math.min(capByBuf, Math.max(0, Math.floor(params.maxPoints))) : capByBuf;
  if (maxPts <= 0) return 0;

  const fullW = params.width;
  const fullH = params.height;
  const cx = params.cx;
  const cy = params.cy;
  const scaleX = fullW / gridW;
  const scaleY = fullH / gridH;
  const invFx = 1 / fx;
  const invFy = 1 / fy;

  // The 2D overlay's own tables (depthByteTables): each byte's metres, and its colour or -1 when clipped.
  depthByteTables(
    minM,
    maxM,
    Number.isFinite(params.minClipM) ? params.minClipM! : minM,
    Number.isFinite(params.maxClipM) ? params.maxClipM! : maxM,
    sharedMeters,
    sharedLutOffset,
  );
  const lut = getColormapFloatLut(params.colormap ?? "turbo");
  const isFlu = params.coordFrame === "flu";

  const wfc = params.worldFromCam;
  let hasXform = false;
  let m00 = 1, m01 = 0, m02 = 0, tx = 0;
  let m10 = 0, m11 = 1, m12 = 0, ty = 0;
  let m20 = 0, m21 = 0, m22 = 1, tz = 0;
  if (wfc && wfc.length >= 12) {
    m00 = wfc[0]!; m01 = wfc[1]!; m02 = wfc[2]!; tx = wfc[3]!;
    m10 = wfc[4]!; m11 = wfc[5]!; m12 = wfc[6]!; ty = wfc[7]!;
    m20 = wfc[8]!; m21 = wfc[9]!; m22 = wfc[10]!; tz = wfc[11]!;
    hasXform =
      Number.isFinite(m00) && Number.isFinite(m01) && Number.isFinite(m02) && Number.isFinite(tx) &&
      Number.isFinite(m10) && Number.isFinite(m11) && Number.isFinite(m12) && Number.isFinite(ty) &&
      Number.isFinite(m20) && Number.isFinite(m21) && Number.isFinite(m22) && Number.isFinite(tz);
  }

  let count = 0;
  let pxIdx = 0;
  for (let gy = 0; gy < gridH && count < maxPts; gy++) {
    const vNorm = ((gy + 0.5) * scaleY - cy) * invFy;
    for (let gx = 0; gx < gridW && count < maxPts; gx++, pxIdx++) {
      const byte = bytes[pxIdx]!;
      const li = sharedLutOffset[byte]!;
      if (li < 0) continue;
      const z = sharedMeters[byte]!;

      const xc = ((gx + 0.5) * scaleX - cx) * invFx * z;
      const yc = vNorm * z;
      const zc = z;

      let wx = xc;
      let wy = yc;
      let wz = zc;
      if (hasXform) {
        wx = m00 * xc + m01 * yc + m02 * zc + tx;
        wy = m10 * xc + m11 * yc + m12 * zc + ty;
        wz = m20 * xc + m21 * yc + m22 * zc + tz;
      }

      const ptIdx = writeOffset + count;
      const b = ptIdx * 3;
      if (isFlu) {
        // fluToDepthThree(wx, wy, wz) -> [-wy, wz, -wx]
        positions[b] = -wy;
        positions[b + 1] = wz;
        positions[b + 2] = -wx;
      } else {
        // opticalToThree(wx, wy, wz) -> [wx, -wy, -wz]
        positions[b] = wx;
        positions[b + 1] = -wy;
        positions[b + 2] = -wz;
      }

      distances[ptIdx] = z;

      colors[b] = lut[li]!;
      colors[b + 1] = lut[li + 1]!;
      colors[b + 2] = lut[li + 2]!;
      count++;
    }
  }

  return count;
}

/** Compute a soft 95th-percentile upper distance bound so stray stereo outliers don't blow up 3D framing. */
export function computeSoftDepthCap(dists: Float32Array, count: number, maxClipM: number): number {
  if (count <= 8) return maxClipM;
  const step = Math.max(1, Math.floor(count / 256));
  const sample: number[] = [];
  for (let i = 0; i < count; i += step) {
    const v = dists[i]!;
    if (v > 0.05 && v <= maxClipM) sample.push(v);
  }
  if (sample.length === 0) return maxClipM;
  sample.sort((a, b) => a - b);
  const p95 = sample[Math.min(sample.length - 1, Math.floor(sample.length * 0.95))]!;
  return Math.min(maxClipM, Math.max(0.8, p95 * 1.15));
}

/**
 * Compute vertical FOV in degrees from pinhole calibration (`height` px, `fy` px).
 * The caller passes the fallback it wants when the calibration is unknown.
 */
export function verticalFovDegFromIntrinsics(
  heightPx: number | null | undefined,
  fyPx: number | null | undefined,
  fallbackDeg: number,
): number {
  if (!heightPx || !fyPx || !Number.isFinite(heightPx) || !Number.isFinite(fyPx) || heightPx <= 0 || fyPx <= 0) {
    return fallbackDeg;
  }
  const deg = (2 * Math.atan(heightPx / (2 * fyPx)) * 180) / Math.PI;
  if (!Number.isFinite(deg)) return fallbackDeg;
  return Math.max(25, Math.min(120, Math.round(deg * 10) / 10));
}

/**
 * Serialize a 3D colored point cloud into standard ASCII PLY format
 * compatible with CloudCompare, MeshLab, Blender, and Open3D.
 */
export function serializePointCloudPly(
  positions: Float32Array,
  colors: Float32Array,
  count: number,
): string {
  const n = Math.max(0, Math.min(count, Math.floor(positions.length / 3), Math.floor(colors.length / 3)));
  const lines: string[] = [
    "ply",
    "format ascii 1.0",
    "comment Generated by Atlas Depth & 3D Map Studio",
    `element vertex ${n}`,
    "property float x",
    "property float y",
    "property float z",
    "property uchar red",
    "property uchar green",
    "property uchar blue",
    "end_header",
  ];
  for (let i = 0; i < n; i++) {
    const b = i * 3;
    const x = positions[b]!;
    const y = positions[b + 1]!;
    const z = positions[b + 2]!;
    if (!Number.isFinite(x) || !Number.isFinite(y) || !Number.isFinite(z)) continue;
    const r = Math.max(0, Math.min(255, Math.round(colors[b]! * 255)));
    const g = Math.max(0, Math.min(255, Math.round(colors[b + 1]! * 255)));
    const bl = Math.max(0, Math.min(255, Math.round(colors[b + 2]! * 255)));
    lines.push(`${x.toFixed(4)} ${y.toFixed(4)} ${z.toFixed(4)} ${r} ${g} ${bl}`);
  }
  return lines.join("\n") + "\n";
}

export type StereoEyeMode = "auto" | "left" | "right" | "full";

export type StereoEyeCrop = {
  isSbs: boolean;
  eye: "left" | "right" | "full";
  sx: number;
  sy: number;
  sw: number;
  sh: number;
};

/**
 * Compute pixel-exact source crop rectangle for a camera frame behind a single-eye depth map.
 * Side-by-side (SBS) stereo cameras publish both eyes side-by-side (`naturalWidth / naturalHeight > 2.1`,
 * e.g. `640x240` = `2.67:1`), while the stereo depth heatmap matches ONE eye (`320x240` = `4:3`).
 */
export function computeStereoEyeCrop(
  natW: number,
  natH: number,
  mode: StereoEyeMode = "auto",
): StereoEyeCrop {
  const w = Math.max(1, Math.round(natW));
  const h = Math.max(1, Math.round(natH));
  const isSbs = h > 0 && w / h > 2.1;
  const eye: "left" | "right" | "full" =
    mode === "left" ? "left" : mode === "right" ? "right" : mode === "full" ? "full" : isSbs ? "left" : "full";
  if (eye === "left") {
    const half = Math.max(1, Math.floor(w / 2));
    return { isSbs, eye, sx: 0, sy: 0, sw: half, sh: h };
  }
  if (eye === "right") {
    const half = Math.max(1, Math.floor(w / 2));
    return { isSbs, eye, sx: half, sy: 0, sw: Math.max(1, w - half), sh: h };
  }
  return { isSbs, eye: "full", sx: 0, sy: 0, sw: w, sh: h };
}
