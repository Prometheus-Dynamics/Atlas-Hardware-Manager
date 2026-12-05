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
  /** The coefficients by name, 0 where the calibration has none. */
  k: Record<string, number>;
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
  const k: Record<string, number> = {};
  for (const name of COEFFICIENTS[lens]) k[name] = num(r[name]) ?? 0;
  return { lens, fx, fy, cx, cy, width, height, k, raw: r };
}

/** The coefficients in the model's order, trailing zeros of the rational terms left off (5 for plain Brown-Conrady). */
export function coefficientList(c: Calib): { name: string; value: number }[] {
  const names = COEFFICIENTS[c.lens];
  const rational = c.lens === "pinhole" && (c.k.k4 || c.k.k5 || c.k.k6);
  const used = c.lens === "pinhole" && !rational ? names.slice(0, 5) : names;
  return used.map((name) => ({ name, value: c.k[name] ?? 0 }));
}

/** A normalised image point through the lens: where an ideal point (x, y) lands (OpenCV's models, as Eidos fits). */
export function distort(c: Calib, x: number, y: number): [number, number] {
  const k = c.k;
  if (c.lens === "fisheye") {
    const r = Math.hypot(x, y);
    if (r < 1e-12) return [x, y];
    const t = Math.atan(r);
    const t2 = t * t;
    const td = t * (1 + t2 * (k.k1! + t2 * (k.k2! + t2 * (k.k3! + t2 * k.k4!))));
    return [(x * td) / r, (y * td) / r];
  }
  const r2 = x * x + y * y;
  const radial = (1 + r2 * (k.k1! + r2 * (k.k2! + r2 * k.k3!))) / (1 + r2 * (k.k4! + r2 * (k.k5! + r2 * k.k6!)));
  return [
    x * radial + 2 * k.p1! * x * y + k.p2! * (r2 + 2 * x * x),
    y * radial + k.p1! * (r2 + 2 * y * y) + 2 * k.p2! * x * y,
  ];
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
  const camera = [c.fx, 0, c.cx, 0, c.fy, c.cy, 0, 0, 1];
  const coeffs = coefficientList(c).map((x) => x.value);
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
  if (c.lens === "fisheye") {
    return { error: "PhotonVision takes OpenCV's pinhole model only, and this calibration is fisheye: export it as OpenCV or Eidos." };
  }
  // PhotonVision's CameraCalibrationCoefficients fields (resolution, and its JsonMat form of the camera matrix and the
  // distortion coefficients, type 6 = CV_64F), as the page this replaced wrote them.
  const doc = {
    resolution: { width: c.width, height: c.height },
    cameraIntrinsics: { rows: 3, cols: 3, type: 6, data: camera },
    distCoeffs: { rows: 1, cols: coeffs.length, type: 6, data: coeffs },
    calobjectWarp: [],
    ...(typeof meta.rmsPx === "number" ? { meanError: meta.rmsPx } : {}),
  };
  return { content: JSON.stringify(doc, null, 2), filename: `${slug}-${size}.photonvision.json` };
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
