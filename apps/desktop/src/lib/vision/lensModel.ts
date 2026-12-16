// A camera's lens as the board gives it (`calibration.get`'s `calibration`, eidos:camera_calibration), and the view it
// sees: the ray through each pixel, the field of view across, up and down, and corner to corner, and the outline of its
// view for drawing. Rays are in the camera's own frame as OpenCV's are: x right, y down, z out of the lens.
//
// Two lenses, as the board names them (HeliOS 2026-12-11, Eidos calibration):
// - "pinhole": the camera matrix with OpenCV's rational distortion (k1..k6, p1, p2). A pixel's ray undistorts it as
//   cv::undistortPoints does, by fixed-point iteration.
// - "fisheye": Kannala-Brandt, OpenCV's fisheye model: a ray at angle θ from the axis lands at radius r = f·θd,
//   θd = θ(1 + k1θ² + k2θ⁴ + k3θ⁶ + k4θ⁸). A pixel's ray inverts θd(θ) numerically (Newton), as
//   cv::fisheye::undistortPoints does; never atan, which is the pinhole's.
//
// A 150° lens is not a pinhole pyramid: its view is bounded by the rays through the picture's edges, which a pyramid
// through its four corners does not follow (for the board's nominal lens the pyramid's top face, at the middle of the
// top edge, is 23° above the true ray). So the outline is sampled along every edge, and its angles are measured
// between rays.

export type LensKind = "pinhole" | "fisheye";

export type CameraCalibration = {
  lens: LensKind;
  fx: number;
  fy: number;
  cx: number;
  cy: number;
  skew?: number;
  k1?: number;
  k2?: number;
  k3?: number;
  k4?: number;
  k5?: number;
  k6?: number;
  p1?: number;
  p2?: number;
};

/** A camera's lens at the size its calibration is for; `nominal` when the board derived it from the lens's stated
 *  field of view, nothing having been calibrated (`calibration.get`'s `nominal`, `nominal_from`). */
export type Lens = {
  calibration: CameraCalibration;
  width: number;
  height: number;
  nominal: boolean;
  nominalFrom: string | null;
};

export type Ray = [number, number, number];

const n = (v: unknown): number | null => (typeof v === "number" && Number.isFinite(v) ? v : null);

/** The lens in a `calibration.get` answer, or null when it holds none that can be drawn from. */
export function lensFromAnswer(answer: unknown): Lens | null {
  if (!answer || typeof answer !== "object") return null;
  const a = answer as Record<string, unknown>;
  const c = a.calibration as Record<string, unknown> | null | undefined;
  const width = n(a.width);
  const height = n(a.height);
  if (!c || typeof c !== "object" || width === null || height === null || width <= 0 || height <= 0) return null;
  if (c.lens !== "pinhole" && c.lens !== "fisheye") return null;
  const fx = n(c.fx), fy = n(c.fy), cx = n(c.cx), cy = n(c.cy);
  if (fx === null || fy === null || cx === null || cy === null || fx <= 0 || fy <= 0) return null;
  const calibration: CameraCalibration = { lens: c.lens, fx, fy, cx, cy };
  for (const k of ["skew", "k1", "k2", "k3", "k4", "k5", "k6", "p1", "p2"] as const) {
    const v = n(c[k]);
    if (v !== null) calibration[k] = v;
  }
  return {
    calibration,
    width,
    height,
    nominal: a.nominal === true,
    nominalFrom: typeof a.nominal_from === "string" ? a.nominal_from : null,
  };
}

const unit = (x: number, y: number, z: number): Ray => {
  const l = Math.hypot(x, y, z);
  return [x / l, y / l, z / l];
};

/** θ for a fisheye's θd: θd(θ) = θ(1 + k1θ² + k2θ⁴ + k3θ⁶ + k4θ⁸) solved by Newton from θ = θd. */
export function fisheyeTheta(thetaD: number, k1 = 0, k2 = 0, k3 = 0, k4 = 0): number {
  let t = thetaD;
  for (let i = 0; i < 50; i++) {
    const t2 = t * t;
    const f = t * (1 + t2 * (k1 + t2 * (k2 + t2 * (k3 + t2 * k4)))) - thetaD;
    const df = 1 + t2 * (3 * k1 + t2 * (5 * k2 + t2 * (7 * k3 + t2 * 9 * k4)));
    const step = f / df;
    t -= step;
    if (Math.abs(step) < 1e-12) break;
  }
  return t;
}

/** The ray through pixel (u, v), a unit vector in the camera's frame (x right, y down, z out). */
export function pixelRay(cal: CameraCalibration, u: number, v: number): Ray {
  // The pixel in normalised distorted coordinates (the skew is OpenCV's alpha·fx on x).
  const my = (v - cal.cy) / cal.fy;
  const mx = (u - cal.cx - (cal.skew ?? 0) * my) / cal.fx;
  if (cal.lens === "fisheye") {
    const thetaD = Math.hypot(mx, my);
    if (thetaD < 1e-12) return [0, 0, 1];
    const theta = fisheyeTheta(thetaD, cal.k1, cal.k2, cal.k3, cal.k4);
    const s = Math.sin(theta) / thetaD;
    return unit(mx * s, my * s, Math.cos(theta));
  }
  const k1 = cal.k1 ?? 0, k2 = cal.k2 ?? 0, k3 = cal.k3 ?? 0, k4 = cal.k4 ?? 0, k5 = cal.k5 ?? 0, k6 = cal.k6 ?? 0;
  const p1 = cal.p1 ?? 0, p2 = cal.p2 ?? 0;
  let x = mx, y = my;
  for (let i = 0; i < 100; i++) {
    const r2 = x * x + y * y;
    const icdist = (1 + ((k6 * r2 + k5) * r2 + k4) * r2) / (1 + ((k3 * r2 + k2) * r2 + k1) * r2);
    const dx = 2 * p1 * x * y + p2 * (r2 + 2 * x * x);
    const dy = p1 * (r2 + 2 * y * y) + 2 * p2 * x * y;
    const nx = (mx - dx) * icdist;
    const ny = (my - dy) * icdist;
    const moved = Math.hypot(nx - x, ny - y);
    x = nx;
    y = ny;
    if (moved < 1e-14) break;
  }
  return unit(x, y, 1);
}

const angleDeg = (a: Ray, b: Ray) =>
  (Math.acos(Math.max(-1, Math.min(1, a[0] * b[0] + a[1] * b[1] + a[2] * b[2]))) * 180) / Math.PI;

/** The pixel at the picture's edge, as a calibration counts pixels: centres from 0 to size − 1. */
const lastPx = (size: number) => size - 1;

/** The field of view across (through the picture's middle row), up and down (its middle column), and corner to
 *  corner: the angles between the rays at the middles of opposite edges, and at opposite corners. */
export function fieldOfView(lens: Lens): { h: number; v: number; d: number } {
  const c = lens.calibration;
  const w = lastPx(lens.width), h = lastPx(lens.height);
  return {
    h: angleDeg(pixelRay(c, 0, h / 2), pixelRay(c, w, h / 2)),
    v: angleDeg(pixelRay(c, w / 2, 0), pixelRay(c, w / 2, h)),
    d: angleDeg(pixelRay(c, 0, 0), pixelRay(c, w, h)),
  };
}

/** The rays through the picture's edge, clockwise from the top-left corner, `perSide` to a side: the outline of what
 *  the camera sees. Its first ray of each side is a corner (indices 0, perSide, 2·perSide, 3·perSide). */
export function viewOutline(lens: Lens, perSide = 12): Ray[] {
  const c = lens.calibration;
  const w = lastPx(lens.width), h = lastPx(lens.height);
  const corners: [number, number][] = [[0, 0], [w, 0], [w, h], [0, h]];
  const out: Ray[] = [];
  for (let side = 0; side < 4; side++) {
    const [u0, v0] = corners[side]!;
    const [u1, v1] = corners[(side + 1) % 4]!;
    for (let i = 0; i < perSide; i++) {
      const t = i / perSide;
      out.push(pixelRay(c, u0 + (u1 - u0) * t, v0 + (v1 - v0) * t));
    }
  }
  return out;
}

/** What the lens is called beside its view: its H/V/D angles, and that it is nominal when nothing was calibrated. */
export function lensWords(lens: Lens): string {
  const f = fieldOfView(lens);
  const angles = `H ${f.h.toFixed(1)}° · V ${f.v.toFixed(1)}° · D ${f.d.toFixed(1)}°`;
  return lens.nominal
    ? `${angles} · nominal ${lens.calibration.lens} (uncalibrated)`
    : `${angles} · ${lens.calibration.lens}`;
}

/** A ray in the 3D views' camera mount frame, where the camera looks along +z with +y up (so its right is −x): the
 *  OpenCV ray (x right, y down) turned a half turn about z. */
export const toMountFrame = (r: Ray): Ray => [-r[0] + 0, -r[1] + 0, r[2]];

/** The tag the range of a drawn view is reckoned for: the board's default tag size (the catalog's `tag_size_m`
 *  default for `eidos:detectors.apriltag_pose`, 0.1651 m, Raze #2 2026-12-11). */
export const DRAWN_TAG_M = 0.1651;
/** How many pixels across that tag still is at the drawn range: 2 pixels for each of the 8 cells across a 36h11 tag's
 *  black square, the fewest its cells can be told apart in. */
export const DRAWN_TAG_PX = 16;

/** How far out a view is drawn, in metres: where the board's default tag is `DRAWN_TAG_PX` across in the middle of
 *  the picture (focal length × size / pixels): 0.1651 m at 576.6 px is 5.95 m. A drawing range, not a measured one. */
export function drawnRange(lens: Lens): number {
  const f = Math.max(lens.calibration.fx, lens.calibration.fy);
  return (f * DRAWN_TAG_M) / DRAWN_TAG_PX;
}

/** How far along `dir` (a unit ray from `eye`, in a frame with +y up and the floor at y = 0) a view is drawn: to the
 *  floor where the ray meets it first, else out to `range` measured along the floor. */
export function reachToFloor(eye: Ray, dir: Ray, range: number): number {
  const across = Math.hypot(dir[0], dir[2]);
  const toRange = across > 1e-6 ? range / across : range;
  return dir[1] < -1e-6 ? Math.min(eye[1] / -dir[1], toRange) : toRange;
}

/** What a camera at `eye` sees of the floor out to `range` (along the floor): the border rays `dirs` (unit, in a
 *  frame with +y up and the floor at y = 0) each carried to the floor, or to the circle of `range` round the
 *  camera's foot where the ray meets the floor past it or never: a closed outline on the floor, in order. */
export function floorFootprint(eye: Ray, dirs: Ray[], range: number): Ray[] {
  return dirs.map((d) => {
    const across = Math.hypot(d[0], d[2]);
    if (d[1] < -1e-6) {
      const t = eye[1] / -d[1];
      if (t * across <= range) return [eye[0] + t * d[0], 0, eye[2] + t * d[2]] as Ray;
    }
    if (across < 1e-6) return [eye[0], 0, eye[2]] as Ray;
    return [eye[0] + (range * d[0]) / across, 0, eye[2] + (range * d[2]) / across] as Ray;
  });
}

/** The view cone drawn for a lens, `reach` metres along each ray (or `reachOf` the unit ray), in the mount frame
 *  (`toMountFrame`), as flat xyz lists: `lines` (the apex to each corner, then the outline round the far edge) and `fan` (triangles from the apex to
 *  each step of the outline). The far edge is the picture's border carried out along its own rays, so a fisheye's is
 *  curved and wider than its corners; for a pinhole with no distortion it is the pyramid through the four corners.
 *  `top` is the middle of the outline's top edge, where a word about the lens is placed. */
export function viewCone(
  lens: Lens,
  reach: number,
  perSide = 12,
  reachOf?: (ray: Ray) => number,
): { lines: number[]; fan: number[]; top: Ray } {
  const outline = viewOutline(lens, perSide).map((r) => {
    const m = toMountFrame(r);
    const len = Math.hypot(...m) || 1;
    const unit = m.map((v) => v / len) as Ray;
    const far = reachOf ? reachOf(unit) : reach;
    return unit.map((v) => v * far) as Ray;
  });
  const lines: number[] = [];
  for (let side = 0; side < 4; side++) lines.push(0, 0, 0, ...outline[side * perSide]!);
  const fan: number[] = [];
  for (let i = 0; i < outline.length; i++) {
    const a = outline[i]!;
    const b = outline[(i + 1) % outline.length]!;
    lines.push(...a, ...b);
    fan.push(0, 0, 0, ...a, ...b);
  }
  return { lines, fan, top: outline[Math.floor(perSide / 2)]! };
}
