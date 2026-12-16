import { tag36h11Matrix } from "./tag36h11";

export type CalibrationPdfPattern = "charuco" | "aprilgrid" | "checkerboard";

export interface CalibrationPdfOptions {
  pattern: CalibrationPdfPattern;
  paperLabel: string;
  paperCode: string;
  widthMm: number;
  heightMm: number;
  cols: number;
  rows: number;
  squareMm: number;
  markerMm: number;
  family: string;
  specCode: string;
  teamNumber?: string;
  dataMatrixGrid: boolean[][];
}

const MM_TO_PT = 72 / 25.4;

const PROMETHEUS_FLAME_PATH =
  "m 154.43892,260.937 c 3.918,-45.562 103.626,-154.256 7.806,-219.176996 C 217.65192,110.073 91.407918,184.765 97.091918,280.347 c 2.027,34.077 17.928002,60.761 40.713002,77.893 h 49.016 a 76.056,76.056 0 0 1 -55.426,-54.435 95.182,95.182 0 0 0 138.423,20.219 76.036,76.036 0 0 1 -46.793,34.216 h 41.7 c 25.974,-19.717 42.373,-50.737 37.521,-83.7 -5.874,-39.9 -39.5,-76.517 -24.857,-101.949 -42.03,31.494 -3.56,103.539 -19.614,130.321 -11.242,18.753 -45.772,11.437 -45.642,-12.693 0.189,-35.613 55.79,-112.567 5.78,-188.312 2.549,72.348 -37.442,106.839 -63.478,159.028 z";

function pt(mm: number): string {
  return (mm * MM_TO_PT).toFixed(3);
}

/**
 * Convert an SVG elliptical arc `(x1, y1) -> (x2, y2)` into cubic Bézier control points in SVG space
 * following W3C SVG 1.1 Appendix F.6.5/F.6.6 endpoint-to-center parameterization.
 */
function svgArcToCubics(
  x1: number,
  y1: number,
  rxIn: number,
  ryIn: number,
  xAxisRotDeg: number,
  largeArc: number,
  sweep: number,
  x2: number,
  y2: number,
): [number, number, number, number, number, number][] {
  if (Math.hypot(x2 - x1, y2 - y1) < 1e-9) return [];
  let rx = Math.abs(rxIn);
  let ry = Math.abs(ryIn);
  if (rx < 1e-9 || ry < 1e-9) return [[x1, y1, x2, y2, x2, y2]];

  const phi = (xAxisRotDeg * Math.PI) / 180;
  const cosPhi = Math.cos(phi);
  const sinPhi = Math.sin(phi);

  const dx2 = (x1 - x2) / 2;
  const dy2 = (y1 - y2) / 2;
  const x1p = cosPhi * dx2 + sinPhi * dy2;
  const y1p = -sinPhi * dx2 + cosPhi * dy2;

  // Ensure radii are large enough
  const lambda = (x1p * x1p) / (rx * rx) + (y1p * y1p) / (ry * ry);
  if (lambda > 1) {
    const s = Math.sqrt(lambda);
    rx *= s;
    ry *= s;
  }

  const rx2 = rx * rx;
  const ry2 = ry * ry;
  const x1p2 = x1p * x1p;
  const y1p2 = y1p * y1p;
  const num = Math.max(0, rx2 * ry2 - rx2 * y1p2 - ry2 * x1p2);
  const den = Math.max(1e-12, rx2 * y1p2 + ry2 * x1p2);
  const sign = largeArc === sweep ? -1 : 1;
  const coeff = sign * Math.sqrt(num / den);
  const cxp = (coeff * rx * y1p) / ry;
  const cyp = (-coeff * ry * x1p) / rx;

  const cx = cosPhi * cxp - sinPhi * cyp + (x1 + x2) / 2;
  const cy = sinPhi * cxp + cosPhi * cyp + (y1 + y2) / 2;

  const angleBetween = (ux: number, uy: number, vx: number, vy: number) => {
    const dot = ux * vx + uy * vy;
    const len = Math.hypot(ux, uy) * Math.hypot(vx, vy);
    const clamped = Math.max(-1, Math.min(1, dot / Math.max(1e-12, len)));
    const a = Math.acos(clamped);
    return ux * vy - uy * vx < 0 ? -a : a;
  };

  const vx1 = (x1p - cxp) / rx;
  const vy1 = (y1p - cyp) / ry;
  const vx2 = (-x1p - cxp) / rx;
  const vy2 = (-y1p - cyp) / ry;

  const theta1 = angleBetween(1, 0, vx1, vy1);
  let dTheta = angleBetween(vx1, vy1, vx2, vy2);
  if (!sweep && dTheta > 0) dTheta -= Math.PI * 2;
  else if (sweep && dTheta < 0) dTheta += Math.PI * 2;

  const segs = Math.max(1, Math.ceil(Math.abs(dTheta) / (Math.PI / 2)));
  const delta = dTheta / segs;
  const alpha = (4 / 3) * Math.tan(delta / 4);

  const out: [number, number, number, number, number, number][] = [];
  for (let i = 0; i < segs; i++) {
    const t0 = theta1 + i * delta;
    const t1 = t0 + delta;
    const cos0 = Math.cos(t0);
    const sin0 = Math.sin(t0);
    const cos1 = Math.cos(t1);
    const sin1 = Math.sin(t1);

    const mapPt = (ex: number, ey: number): [number, number] => [
      cosPhi * (rx * ex) - sinPhi * (ry * ey) + cx,
      sinPhi * (rx * ex) + cosPhi * (ry * ey) + cy,
    ];
    const [c1x, c1y] = mapPt(cos0 - alpha * sin0, sin0 + alpha * cos0);
    const [c2x, c2y] = mapPt(cos1 + alpha * sin1, sin1 - alpha * cos1);
    const [ex, ey] = mapPt(cos1, sin1);
    out.push([c1x, c1y, c2x, c2y, ex, ey]);
  }
  return out;
}

/** Emit an SVG path string as exact PDF path operators transformed into page points (with even-odd fill `f*`). */
function emitSvgPathToPdf(
  d: string,
  txMm: number,
  tyMm: number,
  scaleMm: number,
  pageHeightMm: number,
): string[] {
  const tokens = d.match(/[a-zA-Z]|[-+]?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?/g) ?? [];
  const toPdf = (sx: number, sy: number): [string, string] => {
    const xMm = txMm + sx * scaleMm;
    const yMm = tyMm + sy * scaleMm;
    return [pt(xMm), pt(pageHeightMm - yMm)];
  };

  const out: string[] = [];
  let i = 0;
  let cmd = "";
  let cx = 0;
  let cy = 0;
  let startX = 0;
  let startY = 0;

  const nextNum = () => Number(tokens[i++] ?? "0");
  const isCmd = (tok: string | undefined) => tok !== undefined && /^[a-zA-Z]$/.test(tok);

  while (i < tokens.length) {
    if (isCmd(tokens[i])) {
      cmd = tokens[i++]!;
    }
    if (cmd === "m" || cmd === "M") {
      const rel = cmd === "m";
      const x = nextNum() + (rel ? cx : 0);
      const y = nextNum() + (rel ? cy : 0);
      cx = x;
      cy = y;
      startX = x;
      startY = y;
      const [px, py] = toPdf(x, y);
      out.push(`${px} ${py} m`);
      cmd = rel ? "l" : "L";
    } else if (cmd === "l" || cmd === "L") {
      const rel = cmd === "l";
      const x = nextNum() + (rel ? cx : 0);
      const y = nextNum() + (rel ? cy : 0);
      cx = x;
      cy = y;
      const [px, py] = toPdf(x, y);
      out.push(`${px} ${py} l`);
    } else if (cmd === "h" || cmd === "H") {
      const rel = cmd === "h";
      cx = nextNum() + (rel ? cx : 0);
      const [px, py] = toPdf(cx, cy);
      out.push(`${px} ${py} l`);
    } else if (cmd === "v" || cmd === "V") {
      const rel = cmd === "v";
      cy = nextNum() + (rel ? cy : 0);
      const [px, py] = toPdf(cx, cy);
      out.push(`${px} ${py} l`);
    } else if (cmd === "c" || cmd === "C") {
      const rel = cmd === "c";
      const bx = rel ? cx : 0;
      const by = rel ? cy : 0;
      const x1 = nextNum() + bx;
      const y1 = nextNum() + by;
      const x2 = nextNum() + bx;
      const y2 = nextNum() + by;
      const x = nextNum() + bx;
      const y = nextNum() + by;
      cx = x;
      cy = y;
      const [p1x, p1y] = toPdf(x1, y1);
      const [p2x, p2y] = toPdf(x2, y2);
      const [px, py] = toPdf(x, y);
      out.push(`${p1x} ${p1y} ${p2x} ${p2y} ${px} ${py} c`);
    } else if (cmd === "a" || cmd === "A") {
      const rel = cmd === "a";
      const rx = nextNum();
      const ry = nextNum();
      const rot = nextNum();
      const largeArc = nextNum();
      const sweep = nextNum();
      const x = nextNum() + (rel ? cx : 0);
      const y = nextNum() + (rel ? cy : 0);
      const cubics = svgArcToCubics(cx, cy, rx, ry, rot, largeArc, sweep, x, y);
      for (const [x1, y1, x2, y2, ex, ey] of cubics) {
        const [p1x, p1y] = toPdf(x1, y1);
        const [p2x, p2y] = toPdf(x2, y2);
        const [px, py] = toPdf(ex, ey);
        out.push(`${p1x} ${p1y} ${p2x} ${p2y} ${px} ${py} c`);
      }
      cx = x;
      cy = y;
    } else if (cmd === "z" || cmd === "Z") {
      cx = startX;
      cy = startY;
      out.push("h");
    } else {
      break;
    }
  }
  out.push("f*");
  return out;
}

function pdfEsc(text: string): string {
  // Emit WinAnsiEncoding octal escapes for typographic middle-dot, multiply, and en-dash so
  // the PDF matches the SVG header/footer typography identically while staying 100% 7-bit ASCII.
  let out = "";
  for (const ch of text) {
    if (ch === "\\") out += "\\\\";
    else if (ch === "(") out += "\\(";
    else if (ch === ")") out += "\\)";
    else if (ch === "·") out += "\\267";
    else if (ch === "×") out += "\\327";
    else if (ch === "–") out += "\\226";
    else if (ch === "—") out += "\\227";
    else if (ch >= " " && ch <= "~") out += ch;
  }
  return out;
}

/**
 * Build a pure-vector, exact-millimeter single-page PDF 1.4 calibration target.
 * Every coordinate is emitted in exact PDF points (`1 mm = 72 / 25.4 pt`) with
 * `/MediaBox [0 0 widthPt heightPt]`, guaranteeing 100% physical scale in both
 * Landscape and Portrait with zero browser/WebKitGTK print-dialog scaling bugs.
 */
export function buildCalibrationTargetPdf(opts: CalibrationPdfOptions): string {
  const pw = opts.widthMm;
  const ph = opts.heightMm;
  const wPt = (pw * MM_TO_PT).toFixed(2);
  const hPt = (ph * MM_TO_PT).toFixed(2);

  const boardWmm = opts.cols * opts.squareMm;
  const boardHmm = opts.rows * opts.squareMm;
  const expectedCorners = Math.max(1, (opts.cols - 1) * (opts.rows - 1));
  const headerH = 16.4;
  const footerH = 17.6;
  const ox = (pw - boardWmm) / 2;
  const oy = headerH + (ph - headerH - footerH - boardHmm) / 2;

  const yTop = (mmFromTop: number) => ph - mmFromTop;
  const rectMm = (xMm: number, yMm: number, wMm: number, hMm: number) =>
    `${pt(xMm)} ${pt(ph - yMm - hMm)} ${pt(wMm)} ${pt(hMm)} re f`;
  const lineMm = (x1: number, y1: number, x2: number, y2: number, widthMm: number) =>
    `${pt(widthMm)} w ${pt(x1)} ${pt(yTop(y1))} m ${pt(x2)} ${pt(yTop(y2))} l S`;
  const textMm = (
    font: "F1" | "F2" | "F3" | "F4",
    sizeMm: number,
    xMm: number,
    yBaselineMm: number,
    text: string,
    align: "left" | "center" | "right" = "left",
  ) => {
    const sizePt = sizeMm * MM_TO_PT;
    const clean = pdfEsc(text);
    // Approximate width for right/center alignment (Courier is exact 0.6*em; Helvetica avg ~0.54*em).
    const charRatio = font === "F3" || font === "F4" ? 0.6 : 0.54;
    const estWidthPt = text.length * sizePt * charRatio;
    let xPt = xMm * MM_TO_PT;
    if (align === "right") xPt -= estWidthPt;
    else if (align === "center") xPt -= estWidthPt / 2;
    return `BT /${font} ${sizePt.toFixed(2)} Tf ${xPt.toFixed(2)} ${pt(yTop(yBaselineMm))} Td (${clean}) Tj ET`;
  };

  const ops: string[] = [];

  // Pure white sheet background
  ops.push(`1 1 1 rg 0 0 ${wPt} ${hPt} re f`);

  // Exact Prometheus Dynamics Crimson Flame Logo (identical SVG path & transform="translate(7.4, 1.8) scale(0.0325)")
  ops.push("0.647 0.114 0.176 rg");
  ops.push(...emitSvgPathToPdf(PROMETHEUS_FLAME_PATH, 7.4, 1.8, 0.0325, ph));

  // Header title & metadata (matching boardSvgMarkup identically)
  ops.push("0.067 0.094 0.153 rg");
  ops.push(textMm("F2", 3.9, 19.6, 7.5, "PROMETHEUS DYNAMICS · CALIBRATION TARGET"));
  ops.push("0.294 0.333 0.388 rg");
  const sub1 = `${opts.teamNumber ? `TEAM ${opts.teamNumber} · ` : ""}${opts.pattern.toUpperCase()} ${opts.cols}×${opts.rows} · SQ ${opts.squareMm}mm (${(opts.squareMm / 25.4).toFixed(3)}in)${opts.pattern !== "checkerboard" ? ` · TAG ${opts.markerMm}mm` : ""} · ${opts.paperCode.toUpperCase()}`;
  ops.push(textMm("F3", 2.3, 19.6, 11.2, sub1));
  ops.push("0.420 0.447 0.502 rg");
  ops.push(
    textMm(
      "F3",
      2.05,
      19.6,
      14.1,
      `BOARD ${boardWmm}×${boardHmm} mm · ${expectedCorners} INTERNAL CORNERS · PRINT AT 100% SCALE`,
    ),
  );

  // 14x14 DataMatrix geometry (top-right corner)
  const dmModules = opts.dataMatrixGrid.length || 14;
  const dmCell = 0.84;
  const dmSize = dmModules * dmCell;
  const dmX = pw - 10 - dmSize;
  const dmY = 2.4;

  ops.push("0.067 0.094 0.153 rg");
  ops.push(textMm("F4", 2.9, dmX - 2.4, 7.5, opts.specCode, "right"));
  ops.push("0.294 0.333 0.388 rg");
  ops.push(textMm("F3", 2.05, dmX - 2.4, 11.0, "AUTO-ID 14×14 DATAMATRIX", "right"));
  ops.push("0.420 0.447 0.502 rg");
  ops.push(textMm("F3", 1.95, dmX - 2.4, 13.9, `${opts.cols - 1}×${opts.rows - 1} CORNERS · ${opts.family}`, "right"));

  // Quiet zone border
  ops.push("0.898 0.906 0.922 RG");
  ops.push(`${pt(0.25)} w ${pt(dmX - 0.9)} ${pt(ph - (dmY - 0.9) - (dmSize + 1.8))} ${pt(dmSize + 1.8)} ${pt(dmSize + 1.8)} re S`);

  // DataMatrix dark modules
  ops.push("0.039 0.039 0.047 rg");
  for (let r = 0; r < dmModules; r++) {
    const row = opts.dataMatrixGrid[r];
    if (!row) continue;
    for (let c = 0; c < dmModules; c++) {
      if (row[c]) {
        ops.push(rectMm(dmX + c * dmCell, dmY + r * dmCell, dmCell + 0.02, dmCell + 0.02));
      }
    }
  }

  // Header separator line
  ops.push("0.820 0.835 0.859 RG");
  ops.push(lineMm(10, headerH, pw - 10, headerH, 0.35));

  // Main calibration pattern (exact physical millimeters!)
  ops.push("0.039 0.039 0.047 rg");
  let tagId = 0;
  for (let r = 0; r < opts.rows; r++) {
    for (let c = 0; c < opts.cols; c++) {
      const x = ox + c * opts.squareMm;
      const y = oy + r * opts.squareMm;
      const isDark = (r + c) % 2 === 0;
      if (opts.pattern === "checkerboard") {
        if (isDark) ops.push(rectMm(x, y, opts.squareMm, opts.squareMm));
      } else if (opts.pattern === "charuco") {
        if (isDark) {
          ops.push(rectMm(x, y, opts.squareMm, opts.squareMm));
        } else {
          const mat = tag36h11Matrix(tagId++);
          const pad = (opts.squareMm - opts.markerMm) / 2;
          const cell = opts.markerMm / 8;
          for (let my = 1; my <= 8; my++) {
            for (let mx = 1; mx <= 8; mx++) {
              if (!mat[my]![mx]) {
                ops.push(rectMm(x + pad + (mx - 1) * cell, y + pad + (my - 1) * cell, cell + 0.03, cell + 0.03));
              }
            }
          }
        }
      } else {
        const mat = tag36h11Matrix(tagId++);
        const pad = (opts.squareMm - opts.markerMm) / 2;
        const cell = opts.markerMm / 8;
        for (let my = 1; my <= 8; my++) {
          for (let mx = 1; mx <= 8; mx++) {
            if (!mat[my]![mx]) {
              ops.push(rectMm(x + pad + (mx - 1) * cell, y + pad + (my - 1) * cell, cell + 0.03, cell + 0.03));
            }
          }
        }
      }
    }
  }

  // Footer separator + precision dual-edge verification scale bar (0..100 mm top, 0..4 in bottom)
  const rulerX = 10;
  const rulerY = ph - 8.8;
  const mmLen = 100;
  const inCount = 4;
  const barLen = inCount * 25.4;

  ops.push("0.898 0.906 0.922 RG");
  ops.push(lineMm(10, ph - footerH, pw - 10, ph - footerH, 0.3));

  ops.push("0.039 0.039 0.047 RG 0.039 0.039 0.047 rg");
  ops.push(lineMm(rulerX, rulerY, rulerX + barLen, rulerY, 0.55));

  for (let mm = 0; mm <= mmLen; mm += 5) {
    const tickH = mm % 50 === 0 ? 3.8 : mm % 10 === 0 ? 2.4 : 1.3;
    const sw = mm % 50 === 0 ? 0.5 : 0.35;
    ops.push(lineMm(rulerX + mm, rulerY - tickH, rulerX + mm, rulerY, sw));
    if (mm % 50 === 0) {
      ops.push(
        textMm(
          "F4",
          2.5,
          rulerX + mm,
          rulerY - 4.4,
          `${mm}${mm === mmLen ? " mm" : ""}`,
          mm === 0 ? "left" : mm === mmLen ? "right" : "center",
        ),
      );
    }
  }

  for (let q = 0; q <= inCount * 4; q++) {
    const ix = rulerX + q * (25.4 / 4);
    const tickH = q % 4 === 0 ? 3.6 : q % 2 === 0 ? 2.3 : 1.3;
    const sw = q % 4 === 0 ? 0.5 : 0.35;
    ops.push(lineMm(ix, rulerY, ix, rulerY + tickH, sw));
    if (q % 4 === 0) {
      const inch = q / 4;
      ops.push("0.216 0.255 0.318 rg");
      ops.push(
        textMm(
          "F3",
          2.45,
          ix,
          rulerY + 6.1,
          `${inch}${inch === inCount ? " in" : ""}`,
          inch === 0 ? "left" : inch === inCount ? "right" : "center",
        ),
      );
      ops.push("0.039 0.039 0.047 rg");
    }
  }

  ops.push("0.067 0.094 0.153 rg");
  ops.push(textMm("F4", 2.45, pw - 10, ph - 9.4, "VERIFY SCALE BAR: 0–100 mm (TOP) · 0–4 in (BOTTOM)", "right"));
  ops.push("0.294 0.333 0.388 rg");
  ops.push(
    textMm(
      "F3",
      2.15,
      pw - 10,
      ph - 5.2,
      `PRINT AT 100% SCALE (DISABLE FIT-TO-PAGE) · SPEC ${opts.specCode}`,
      "right",
    ),
  );

  const streamBody = ops.join("\n") + "\n";

  // Assemble PDF 1.4 objects with exact byte offsets.
  const objects: string[] = [
    "1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n",
    "2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n",
    `3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 ${wPt} ${hPt}] /Resources << /Font << /F1 4 0 R /F2 5 0 R /F3 6 0 R /F4 7 0 R >> >> /Contents 8 0 R >>\nendobj\n`,
    "4 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>\nendobj\n",
    "5 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>\nendobj\n",
    "6 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Courier /Encoding /WinAnsiEncoding >>\nendobj\n",
    "7 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Courier-Bold /Encoding /WinAnsiEncoding >>\nendobj\n",
    `8 0 obj\n<< /Length ${streamBody.length} >>\nstream\n${streamBody}endstream\nendobj\n`,
  ];

  const header = "%PDF-1.4\n";
  const offsets: number[] = [0];
  let cursor = header.length;
  for (const obj of objects) {
    offsets.push(cursor);
    cursor += obj.length;
  }

  const xrefOffset = cursor;
  const xrefLines = [`xref\n0 ${objects.length + 1}\n`, "0000000000 65535 f \n"];
  for (let i = 1; i <= objects.length; i++) {
    xrefLines.push(`${String(offsets[i]!).padStart(10, "0")} 00000 n \n`);
  }
  const trailer = `trailer\n<< /Size ${objects.length + 1} /Root 1 0 R >>\nstartxref\n${xrefOffset}\n%%EOF\n`;

  return header + objects.join("") + xrefLines.join("") + trailer;
}
