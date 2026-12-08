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
  return fallback;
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

/** Build a 256×3 Uint8 RGB LUT for fast 2D heatmap canvas shading. */
export function buildColormapLut(map: DepthColormap): Uint8Array {
  const lut = new Uint8Array(256 * 3);
  for (let i = 0; i < 256; i++) {
    const [r, g, b] = sampleColormapRgb(map, i / 255);
    lut[i * 3] = Math.round(r * 255);
    lut[i * 3 + 1] = Math.round(g * 255);
    lut[i * 3 + 2] = Math.round(b * 255);
  }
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

/** Decode base64-encoded inverse-depth u8 grid (`depth.grid_b64`). */
export function decodeDepthGridB64(b64: string, expectedLen?: number): Uint8Array | null {
  try {
    const bin = atob(b64);
    const len = expectedLen && expectedLen > 0 ? Math.min(bin.length, expectedLen) : bin.length;
    const out = new Uint8Array(len);
    for (let i = 0; i < len; i++) out[i] = bin.charCodeAt(i);
    return out;
  } catch {
    return null;
  }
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

/** Compute vertical FOV in degrees from pinhole calibration (`height` px, `fy` px). */
export function verticalFovDegFromIntrinsics(
  heightPx: number | null | undefined,
  fyPx: number | null | undefined,
  fallbackDeg = 68,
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
