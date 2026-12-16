// The Calibration tab's arithmetic on a calibration the board solved or saved (`eidos:camera_calibration`, Eidos
// daedalus/src/types.rs `CameraCalibration::to_host_value`): its lens model applied to points, the export files other
// tools read, and the printable target. Nothing here makes a number up: every value comes from the calibration given.
import { tag36h11Matrix } from "./tag36h11";

/** The lens models Eidos fits, and their coefficients in the model's order (Eidos `CameraCalibration`). */
export const COEFFICIENTS = {
  pinhole: ["k1", "k2", "p1", "p2", "k3", "k4", "k5", "k6"],
  fisheye: ["k1", "k2", "k3", "k4"],
} as const;
export type Lens = keyof typeof COEFFICIENTS;

export type Calib = {
  lens: Lens;
  fx: number;
  fy: number;
  cx: number;
  cy: number;
  width: number;
  height: number;
  /** The coefficients the board reported, by name; a name it did not report is absent. */
  k: Partial<Record<string, number>>;
  /** The calibration as the board gave it. */
  raw: Record<string, unknown>;
};

const num = (v: unknown) => (typeof v === "number" && Number.isFinite(v) ? v : null);

/** A calibration as the board gives it, or null when it is not one this page can draw (an unknown lens or no fx). */
export function readCalibration(raw: unknown): Calib | null {
  if (!raw || typeof raw !== "object") return null;
  const r = raw as Record<string, unknown>;
  const lens = r.lens === "fisheye" ? "fisheye" : r.lens === "pinhole" ? "pinhole" : null;
  const [fx, fy, cx, cy, width, height] = ["fx", "fy", "cx", "cy", "width", "height"].map((key) => num(r[key]));
  if (!lens || !fx || !fy || cx == null || cy == null || !width || !height) return null;
  const k: Partial<Record<string, number>> = {};
  for (const name of COEFFICIENTS[lens]) {
    const v = num(r[name]);
    if (v !== null) k[name] = v;
  }
  return { lens, fx, fy, cx, cy, width, height, k, raw: r };
}

/** The model's coefficients in its order, trailing zeros of the rational terms left off (5 for plain Brown-Conrady).
 *  A coefficient the board did not report is 0 here: the lens model's own zero, as a file needs every slot. */
function modelCoefficients(c: Calib): { name: string; value: number }[] {
  const names = COEFFICIENTS[c.lens];
  const rational = c.lens === "pinhole" && (c.k.k4 || c.k.k5 || c.k.k6);
  const used = c.lens === "pinhole" && !rational ? names.slice(0, 5) : names;
  return used.map((name) => ({ name, value: c.k[name] ?? 0 }));
}

/** The coefficients the board reported, in the model's order (a name it did not report is left out). */
export function coefficientList(c: Calib): { name: string; value: number }[] {
  return modelCoefficients(c).filter((x) => c.k[x.name] !== undefined);
}

/** A normalised image point through the lens: where an ideal point (x, y) lands (OpenCV's models, as Eidos fits). */
export function distort(c: Calib, x: number, y: number): [number, number] {
  const k = (name: string) => c.k[name] ?? 0;
  if (c.lens === "fisheye") {
    const r = Math.hypot(x, y);
    if (r < 1e-12) return [x, y];
    const t = Math.atan(r);
    const t2 = t * t;
    const td = t * (1 + t2 * (k("k1") + t2 * (k("k2") + t2 * (k("k3") + t2 * k("k4")))));
    return [(x * td) / r, (y * td) / r];
  }
  const r2 = x * x + y * y;
  const radial = (1 + r2 * (k("k1") + r2 * (k("k2") + r2 * k("k3")))) / (1 + r2 * (k("k4") + r2 * (k("k5") + r2 * k("k6"))));
  const p1 = k("p1");
  const p2 = k("p2");
  return [x * radial + 2 * p1 * x * y + p2 * (r2 + 2 * x * x), y * radial + p1 * (r2 + 2 * y * y) + 2 * p2 * x * y];
}

/** How far the lens moves the ideal pixel (u, v), in pixels, the shift multiplied by `amp`. */
export function shiftPx(c: Calib, u: number, v: number, amp = 1): [number, number] {
  const x = (u - c.cx) / c.fx;
  const y = (v - c.cy) / c.fy;
  const [xd, yd] = distort(c, x, y);
  return [(xd - x) * c.fx * amp, (yd - y) * c.fy * amp];
}

/** An ideal pixel through the lens (the shift multiplied by `amp`). */
export function warpPx(c: Calib, u: number, v: number, amp = 1): [number, number] {
  const [du, dv] = shiftPx(c, u, v, amp);
  return [u + du, v + dv];
}

/** The radial shift along the line from the principal point to the far image corner: (fraction of that line, px). */
export function radialProfile(c: Calib, steps = 48): { r: number; dr: number }[] {
  const far = Math.max(
    ...[
      [0, 0],
      [c.width, 0],
      [0, c.height],
      [c.width, c.height],
    ].map(([u, v]) => Math.hypot(u! - c.cx, v! - c.cy)),
  );
  const out: { r: number; dr: number }[] = [];
  for (let i = 0; i <= steps; i++) {
    const frac = i / steps;
    const x = (frac * far) / c.fx;
    // Radial terms only: the tangential ones depend on the direction, not the radius.
    const [xd] = distort({ ...c, k: { ...c.k, p1: 0, p2: 0 } }, x, 0);
    out.push({ r: frac, dr: (xd - x) * c.fx });
  }
  return out;
}

// ---- Export ----------------------------------------------------------------------------------------------------

export type ExportFormat = "eidos" | "opencv" | "photonvision";
export const EXPORT_FORMATS: { id: ExportFormat; label: string }[] = [
  { id: "eidos", label: "Eidos JSON (as the board stores it)" },
  { id: "opencv", label: "OpenCV FileStorage JSON" },
  { id: "photonvision", label: "PhotonVision JSON" },
];

const matrix = (rows: number, cols: number, data: number[]) => ({ type_id: "opencv-matrix", rows, cols, dt: "d", data });

/** The calibration as a file another tool reads, or why that tool cannot take it. */
export function exportCalibration(
  fmt: ExportFormat,
  c: Calib,
  meta: { camera: string; rmsPx?: number | null },
): { content: string; filename: string } | { error: string } {
  const slug = (meta.camera || "camera").replace(/[^a-z0-9._-]+/gi, "_");
  const size = `${c.width}x${c.height}`;
  const camera = [c.fx, num(c.raw.skew) ?? 0, c.cx, 0, c.fy, c.cy, 0, 0, 1];
  const coeffs = modelCoefficients(c).map((x) => x.value);
  if (fmt === "eidos") {
    return { content: JSON.stringify(c.raw, null, 2), filename: `${slug}-${size}.eidos.json` };
  }
  if (fmt === "opencv") {
    // cv::FileStorage reads this JSON form; the model name says which OpenCV call takes the coefficients.
    const model = c.lens === "fisheye" ? "fisheye" : coeffs.length > 5 ? "rational_polynomial" : "plumb_bob";
    const doc: Record<string, unknown> = {
      image_width: c.width,
      image_height: c.height,
      distortion_model: model,
      camera_matrix: matrix(3, 3, camera),
      distortion_coefficients: matrix(1, coeffs.length, coeffs),
    };
    if (typeof meta.rmsPx === "number") doc.avg_reprojection_error = meta.rmsPx;
    return { content: JSON.stringify(doc, null, 2), filename: `${slug}-${size}.opencv.json` };
  }
  // PhotonVision's CameraCalibrationCoefficients fields (resolution, and its JsonMat form of the camera matrix and the
  // distortion coefficients, type 6 = CV_64F), and the lens model it names them by (CameraLensModel). A fisheye
  // calibration is LENSMODEL_OPENCV_FISHEYE with k1..k4, as the Raze's own PhotonVision calibrations are.
  const doc = {
    resolution: { width: c.width, height: c.height },
    cameraIntrinsics: { rows: 3, cols: 3, type: 6, data: camera },
    distCoeffs: { rows: 1, cols: coeffs.length, type: 6, data: coeffs },
    lensmodel: c.lens === "fisheye" ? PV_FISHEYE : PV_PINHOLE,
    calobjectWarp: [],
    ...(typeof meta.rmsPx === "number" ? { meanError: meta.rmsPx } : {}),
  };
  return { content: JSON.stringify(doc, null, 2), filename: `${slug}-${size}.photonvision.json` };
}

// ---- Import ----------------------------------------------------------------------------------------------------

/** A calibration file read for `calibration.put`: the size it is for and the `eidos:camera_calibration` it holds. */
export type Imported = { format: ExportFormat; width: number; height: number; calibration: Record<string, unknown> };

const EIDOS_FIELDS = ["lens", "fx", "fy", "cx", "cy", "skew", "k1", "k2", "k3", "k4", "k5", "k6", "p1", "p2", "uncertainty", "prior"];
const numbers = (v: unknown): number[] | null =>
  Array.isArray(v) && v.every((x) => typeof x === "number" && Number.isFinite(x)) ? (v as number[]) : null;

// PhotonVision's lens models (CameraLensModel). A file without one is OpenCV's pinhole model, as PhotonVision reads it.
const PV_PINHOLE = "LENSMODEL_OPENCV";
const PV_FISHEYE = "LENSMODEL_OPENCV_FISHEYE";
/** The coefficient counts each model's OpenCV call takes and Eidos keeps: pinhole k1,k2,p1,p2[,k3[,k4,k5,k6]]. */
const COUNTS: Record<Lens, number[]> = { pinhole: [4, 5, 8], fisheye: [4] };

/** A 3 x 3 camera matrix and its coefficients in OpenCV's order as an eidos calibration (the inverse of the export). */
function fromMatrix(lens: Lens, camera: number[] | null, coeffs: number[] | null): Record<string, unknown> | string {
  if (!camera || camera.length !== 9) return "its camera matrix is not 3 × 3 numbers";
  if (!coeffs) return "its distortion coefficients are not numbers";
  const names = COEFFICIENTS[lens];
  if (!COUNTS[lens].includes(coeffs.length)) {
    const takes = COUNTS[lens].join(", ").replace(/, (\d+)$/, " or $1");
    return `it has ${coeffs.length} distortion coefficients, and the ${lens} model takes ${takes}`;
  }
  const out: Record<string, unknown> = { lens, fx: camera[0], fy: camera[4], cx: camera[2], cy: camera[5], skew: camera[1] };
  coeffs.forEach((value, i) => (out[names[i]!] = value));
  return out;
}

/**
 * A calibration file another tool wrote, in one of the forms the export writes (Eidos, OpenCV FileStorage JSON,
 * PhotonVision JSON), read for the board; or why it is not one. Only what the form says is carried: the board checks
 * the rest (focal lengths, principal point inside the image) and refuses in its own words.
 */
export function importCalibration(text: string): Imported | { error: string } {
  let doc: unknown;
  try {
    doc = JSON.parse(text);
  } catch {
    return { error: "This file is not JSON. Atlas reads Eidos, OpenCV (JSON) and PhotonVision calibration files." };
  }
  if (!doc || typeof doc !== "object" || Array.isArray(doc)) return { error: "This file holds no calibration." };
  const d = doc as Record<string, unknown>;
  const size = (w: unknown, h: unknown) => (typeof w === "number" && typeof h === "number" && w > 0 && h > 0 ? { width: w, height: h } : null);
  const pack = (format: ExportFormat, s: { width: number; height: number } | null, c: Record<string, unknown> | string) => {
    if (typeof c === "string") return { error: `This ${EXPORT_LABEL[format]} file cannot be read: ${c}.` };
    if (!s) return { error: `This ${EXPORT_LABEL[format]} file does not say the image size it is for.` };
    return { format, ...s, calibration: c };
  };
  if (d.camera_matrix && d.distortion_coefficients) {
    // The model name says what the coefficients mean; one Atlas does not know is refused, never read as pinhole.
    const model = d.distortion_model ?? "plumb_bob";
    const lens: Lens | null = model === "fisheye" ? "fisheye" : model === "plumb_bob" || model === "rational_polynomial" ? "pinhole" : null;
    if (!lens) return { error: `This OpenCV file's distortion model is ${JSON.stringify(model)}: Atlas reads plumb_bob, rational_polynomial and fisheye.` };
    const m = d.camera_matrix as Record<string, unknown>;
    const k = d.distortion_coefficients as Record<string, unknown>;
    return pack("opencv", size(d.image_width, d.image_height), fromMatrix(lens, numbers(m?.data), numbers(k?.data)));
  }
  if (d.cameraIntrinsics && d.distCoeffs) {
    const r = (d.resolution ?? {}) as Record<string, unknown>;
    const m = d.cameraIntrinsics as Record<string, unknown>;
    const k = d.distCoeffs as Record<string, unknown>;
    const model = d.lensmodel ?? PV_PINHOLE;
    const lens: Lens | null = model === PV_FISHEYE ? "fisheye" : model === PV_PINHOLE ? "pinhole" : null;
    if (!lens) {
      return {
        error:
          typeof model === "string" && /STERIOGRAPHIC/.test(model)
            ? `This PhotonVision file is ${model}, an mrcal lens model the board does not fit: recalibrate, or export it from PhotonVision as OpenCV pinhole or fisheye.`
            : `This PhotonVision file's lens model is ${JSON.stringify(model)}: Atlas reads ${PV_PINHOLE} and ${PV_FISHEYE}.`,
      };
    }
    return pack("photonvision", size(r.width, r.height), fromMatrix(lens, numbers(m?.data), numbers(k?.data)));
  }
  if ("fx" in d && "fy" in d) {
    const c: Record<string, unknown> = {};
    for (const key of EIDOS_FIELDS) if (key in d) c[key] = d[key];
    return pack("eidos", size(d.width, d.height), c);
  }
  return { error: "This file holds no calibration Atlas reads: an Eidos, OpenCV (JSON) or PhotonVision one." };
}

const EXPORT_LABEL: Record<ExportFormat, string> = { eidos: "Eidos", opencv: "OpenCV", photonvision: "PhotonVision" };
export const formatLabel = (f: ExportFormat) => EXPORT_LABEL[f];

// ---- Where the camera sits on the robot ---------------------------------------------------------------------------

/**
 * A camera's mount in the robot's words: metres forward, left and up of the robot's origin, and degrees turned left,
 * tilted up and rolled (the robot frame x forward, y left, z up, as WPILib's). The board keeps it as rig_from_camera,
 * the camera's optical frame (x right, y down, z forward) in the robot's frame.
 */
export type Mount = { forward: number; left: number; up: number; turn: number; tilt: number; roll: number };
export type Transform = { translation: { x: number; y: number; z: number }; rotation: { w: number; x: number; y: number; z: number } };
type M3 = number[][];

const mul = (a: M3, b: M3): M3 => a.map((row) => [0, 1, 2].map((j) => row[0]! * b[0]![j]! + row[1]! * b[1]![j]! + row[2]! * b[2]![j]!));
const transpose = (a: M3): M3 => [0, 1, 2].map((i) => [0, 1, 2].map((j) => a[j]![i]!));
const rad = (deg: number) => (deg * Math.PI) / 180;
const deg = (r: number) => (r * 180) / Math.PI;
const rz = (a: number): M3 => [[Math.cos(a), -Math.sin(a), 0], [Math.sin(a), Math.cos(a), 0], [0, 0, 1]];
const ry = (a: number): M3 => [[Math.cos(a), 0, Math.sin(a)], [0, 1, 0], [-Math.sin(a), 0, Math.cos(a)]];
const rx = (a: number): M3 => [[1, 0, 0], [0, Math.cos(a), -Math.sin(a)], [0, Math.sin(a), Math.cos(a)]];
/** The optical axes in the robot's frame for a camera looking straight ahead: x right = -y, y down = -z, z forward = x. */
const OPTICAL: M3 = [[0, 0, 1], [-1, 0, 0], [0, -1, 0]];

function toQuaternion(m: M3): Transform["rotation"] {
  const [[a, b, c], [d, e, f], [g, h, i]] = m as [[number, number, number], [number, number, number], [number, number, number]];
  const trace = a + e + i;
  let q: [number, number, number, number];
  if (trace > 0) {
    const s = Math.sqrt(trace + 1) * 2;
    q = [s / 4, (h - f) / s, (c - g) / s, (d - b) / s];
  } else if (a > e && a > i) {
    const s = Math.sqrt(1 + a - e - i) * 2;
    q = [(h - f) / s, s / 4, (b + d) / s, (c + g) / s];
  } else if (e > i) {
    const s = Math.sqrt(1 + e - a - i) * 2;
    q = [(c - g) / s, (b + d) / s, s / 4, (f + h) / s];
  } else {
    const s = Math.sqrt(1 + i - a - e) * 2;
    q = [(d - b) / s, (c + g) / s, (f + h) / s, s / 4];
  }
  if (q[0] < 0) q = q.map((v) => -v) as typeof q;
  return { w: q[0], x: q[1], y: q[2], z: q[3] };
}

function fromQuaternion({ w, x, y, z }: Transform["rotation"]): M3 {
  const n = Math.hypot(w, x, y, z) || 1;
  [w, x, y, z] = [w / n, x / n, y / n, z / n];
  return [
    [1 - 2 * (y * y + z * z), 2 * (x * y - w * z), 2 * (x * z + w * y)],
    [2 * (x * y + w * z), 1 - 2 * (x * x + z * z), 2 * (y * z - w * x)],
    [2 * (x * z - w * y), 2 * (y * z + w * x), 1 - 2 * (x * x + y * y)],
  ];
}

/** The mount as the board keeps it (rig_from_camera). */
export function mountTransform(m: Mount): Transform {
  const r = mul(mul(mul(rz(rad(m.turn)), ry(-rad(m.tilt))), rx(rad(m.roll))), OPTICAL);
  return { translation: { x: m.forward, y: m.left, z: m.up }, rotation: toQuaternion(r) };
}

/** The board's rig_from_camera in the robot's words. */
export function transformMount(t: Transform): Mount {
  const r = mul(fromQuaternion(t.rotation), transpose(OPTICAL));
  const clean = (v: number) => (Math.abs(v) < 1e-9 ? 0 : v);
  return {
    forward: t.translation.x,
    left: t.translation.y,
    up: t.translation.z,
    turn: clean(deg(Math.atan2(r[1]![0]!, r[0]![0]!))),
    tilt: clean(-deg(Math.asin(Math.max(-1, Math.min(1, -r[2]![0]!))))),
    roll: clean(deg(Math.atan2(r[2]![1]!, r[2]![2]!))),
  };
}

// ---- Printable target -------------------------------------------------------------------------------------------

export type TargetSpec = {
  kind: "chessboard" | "charuco" | "tags";
  cols: number;
  rows: number;
  squareMm: number;
  squaresX: number;
  squaresY: number;
  markerMm: number;
  tagMm: number;
  dictionary: string;
};

const MARGIN = 10;
const HEADER = 10;
const FOOTER = 14;
const f3 = (v: number) => v.toFixed(3);

/** One tag36h11 marker of side `size` (its black border's outer edge) at (x, y): the dark cells. */
function tagCells(id: number, x: number, y: number, size: number): string {
  const mat = tag36h11Matrix(id);
  const cell = size / 8;
  let out = "";
  for (let my = 1; my <= 8; my++)
    for (let mx = 1; mx <= 8; mx++)
      if (!mat[my]![mx])
        out += `<rect x="${f3(x + (mx - 1) * cell)}" y="${f3(y + (my - 1) * cell)}" width="${f3(cell + 0.02)}" height="${f3(cell + 0.02)}"/>`;
  return out;
}

/**
 * The target as an SVG in millimetres, to print at 100 %, or why Atlas cannot draw it. A chessboard of `cols` x `rows`
 * inner corners; a ChArUco board in Eidos's standard layout (square (0, 0) black, markers in the white squares, ids
 * row-major from 0: Eidos detectors/calibration_target/board.rs `CharucoLayout::Standard`); one tag, id 0. Markers are
 * drawn from aprilTag36h11 only, the one dictionary Atlas has.
 */
export function targetSvg(t: TargetSpec): { svg: string; wMm: number; hMm: number } | { error: string } {
  if (t.kind !== "chessboard" && t.dictionary !== "aprilTag36h11") {
    return { error: `Atlas draws aprilTag36h11 markers only. Print a ${t.dictionary} target with another tool.` };
  }
  let bw: number;
  let bh: number;
  let body = "";
  let title: string;
  if (t.kind === "chessboard") {
    const nx = Math.max(2, Math.round(t.cols)) + 1;
    const ny = Math.max(2, Math.round(t.rows)) + 1;
    const s = t.squareMm;
    [bw, bh] = [nx * s, ny * s];
    for (let r = 0; r < ny; r++)
      for (let c = 0; c < nx; c++)
        if ((r + c) % 2 === 0) body += `<rect x="${f3(c * s)}" y="${f3(r * s)}" width="${f3(s)}" height="${f3(s)}"/>`;
    title = `Chessboard ${nx - 1}×${ny - 1} inner corners · square ${s} mm`;
  } else if (t.kind === "charuco") {
    if (t.markerMm >= t.squareMm) return { error: "The marker must be smaller than its square." };
    const nx = Math.max(2, Math.round(t.squaresX));
    const ny = Math.max(2, Math.round(t.squaresY));
    const s = t.squareMm;
    const pad = (s - t.markerMm) / 2;
    [bw, bh] = [nx * s, ny * s];
    let id = 0;
    for (let r = 0; r < ny; r++)
      for (let c = 0; c < nx; c++) {
        if ((r + c) % 2 === 0) body += `<rect x="${f3(c * s)}" y="${f3(r * s)}" width="${f3(s)}" height="${f3(s)}"/>`;
        else body += tagCells(id++, c * s + pad, r * s + pad, t.markerMm);
      }
    title = `ChArUco ${nx}×${ny} squares · square ${s} mm · marker ${t.markerMm} mm · aprilTag36h11 from id 0`;
  } else {
    [bw, bh] = [t.tagMm, t.tagMm];
    body = tagCells(0, 0, 0, t.tagMm);
    title = `aprilTag36h11 id 0 · ${t.tagMm} mm`;
  }
  const w = Math.max(bw, 100) + 2 * MARGIN;
  const h = bh + 2 * MARGIN + HEADER + FOOTER;
  const ox = (w - bw) / 2;
  const oy = MARGIN + HEADER;
  // A 100 mm bar under the target, to check the print came out at 100 %.
  const by = oy + bh + 8;
  let bar = `<line x1="${MARGIN}" y1="${by}" x2="${MARGIN + 100}" y2="${by}" stroke="#000" stroke-width="0.4"/>`;
  for (let mm = 0; mm <= 100; mm += 10) {
    const tick = mm % 50 === 0 ? 3 : 1.6;
    bar += `<line x1="${MARGIN + mm}" y1="${by - tick}" x2="${MARGIN + mm}" y2="${by}" stroke="#000" stroke-width="0.3"/>`;
  }
  bar += `<text x="${MARGIN + 102}" y="${by}" font-family="monospace" font-size="2.6">100 mm: measure this to check the print scale</text>`;
  const svg =
    `<svg xmlns="http://www.w3.org/2000/svg" width="${f3(w)}mm" height="${f3(h)}mm" viewBox="0 0 ${f3(w)} ${f3(h)}">` +
    `<rect width="${f3(w)}" height="${f3(h)}" fill="#fff"/>` +
    `<text x="${MARGIN}" y="${MARGIN + 4}" font-family="sans-serif" font-size="3.4" font-weight="700">${title}</text>` +
    `<text x="${MARGIN}" y="${MARGIN + 8}" font-family="monospace" font-size="2.4">Print at 100 % (no fit to page) on a flat, stiff sheet.</text>` +
    `<g transform="translate(${f3(ox)} ${f3(oy)})" fill="#000">${body}</g>` +
    bar +
    `</svg>`;
  return { svg, wMm: w, hMm: h };
}

/**
 * Where the uncertainty the board's pipeline takes for its kept calibration comes from (`calibration.get`'s
 * `uncertainty_from`, HeliOS 2026-12-11), in words for the calibration page; null when the board does not say.
 * `solved`: the calibration's own solve, with its views and RMS (`calibration.uncertainty.views`, `.rms_px`).
 * `default`: it carries none (an import), so the board's stated default is used. `given`: another the file carries.
 * `none`: the nominal lens, nothing calibrated.
 */
export function uncertaintyWords(from: unknown, calibration: unknown): string | null {
  const u = (calibration as { uncertainty?: { views?: unknown; rms_px?: unknown } } | null | undefined)?.uncertainty;
  switch (from) {
    case "solved": {
      const views = typeof u?.views === "number" ? `${u.views} views` : null;
      const rms = typeof u?.rms_px === "number" && Number.isFinite(u.rms_px) ? `${u.rms_px.toFixed(2)} px` : null;
      const said = [views, rms].filter(Boolean).join(", ");
      return said ? `From this solve (${said})` : "From this solve";
    }
    case "default":
      return "Default for an imported calibration";
    case "given":
      return "As given in the calibration file";
    case "none":
      return "Wide: nominal lens, not calibrated";
    default:
      return null;
  }
}
