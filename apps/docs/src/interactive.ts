import type { WidgetId } from "./types";
import {
  BENCHMARK_TARGETS,
  NAPA_OFFICIAL_CORPUS,
  RAZE_LIVE_MULTI_PIPELINE_BENCHMARK,
  RAZE_NEON_ML_BENCHMARK,
  WAVE7_STACK_BENCHMARKS,
  type BenchTargetId,
} from "./benchmarks";

export function renderWidgetPlaceholder(id: WidgetId): string {
  return `<div class="pd-widget-host" data-widget="${id}"></div>`;
}

export function mountWidgets(container: HTMLElement): () => void {
  const cleanups: Array<() => void> = [];
  container.querySelectorAll<HTMLElement>("[data-widget]").forEach((host) => {
    const id = host.dataset.widget as WidgetId;
    if (id === "led-rings-showcase") cleanups.push(mountLedRingsShowcase(host));
    else if (id === "cv-filters-demo") mountCvFiltersDemo(host);
    else if (id === "cv-color-morph-demo") mountCvColorMorphDemo(host);
    else if (id === "benchmarks-switcher") mountBenchmarksSwitcher(host);
  });
  return () => {
    for (const fn of cleanups) fn();
  };
}

// ============================================================================
// 1. LIVE ANIMATED 16-LED RING VISUALIZERS (All 15 Lemnos indicator/1 states)
// ============================================================================

type Rgb = [number, number, number];
type LedStateSpec = {
  id: string;
  label: string;
  desc: string;
  render: (tSec: number, idx: number, n: number) => Rgb;
};

const scale = (c: Rgb, k: number): Rgb => [
  Math.round(Math.max(0, Math.min(255, c[0] * k))),
  Math.round(Math.max(0, Math.min(255, c[1] * k))),
  Math.round(Math.max(0, Math.min(255, c[2] * k))),
];

const lerpRgb = (a: Rgb, b: Rgb, u: number): Rgb => [
  Math.round(a[0] + (b[0] - a[0]) * u),
  Math.round(a[1] + (b[1] - a[1]) * u),
  Math.round(a[2] + (b[2] - a[2]) * u),
];

const WARM_WHITE: Rgb = [255, 224, 178];
const LED_STATES: LedStateSpec[] = [
  {
    id: "idle",
    label: "idle",
    desc: "Off — ready or yielded to app/LED Studio",
    render: () => [22, 26, 34],
  },
  {
    id: "waiting",
    label: "waiting",
    desc: "Warm white slow breath (awaiting host / flash)",
    render: (t) => scale(WARM_WHITE, 0.14 + 0.72 * (0.5 + 0.5 * Math.sin(t * 2.2))),
  },
  {
    id: "connected",
    label: "connected",
    desc: "Warm white smooth fade-up (host session active)",
    render: (t) => {
      const cyc = (t * 0.45) % 1;
      const k = cyc < 0.55 ? cyc / 0.55 : 1 - (cyc - 0.55) * 0.35;
      return scale(WARM_WHITE, 0.25 + 0.7 * k);
    },
  },
  {
    id: "receiving",
    label: "receiving",
    desc: "Blue blink (streaming image over USB/Orion)",
    render: (t) => (Math.floor(t * 3.5) % 2 === 0 ? [59, 130, 246] : [18, 36, 72]),
  },
  {
    id: "writing",
    label: "writing",
    desc: "Green progress bar filling over dim green",
    render: (t, i, n) => {
      const filled = Math.floor(((t * 0.35) % 1) * (n + 1));
      return i < filled ? [16, 215, 130] : [12, 54, 38];
    },
  },
  {
    id: "verifying",
    label: "verifying",
    desc: "Yellow chase (SHA-256 block verification)",
    render: (t, i, n) => {
      const head = Math.floor(t * 14) % n;
      const dist = (head - i + n) % n;
      return dist === 0 ? [250, 204, 21] : dist < 4 ? scale([250, 204, 21], 1 - dist * 0.24) : [45, 38, 14];
    },
  },
  {
    id: "backing_up",
    label: "backing_up",
    desc: "Teal progress bar (/data backup snapshot)",
    render: (t, i, n) => {
      const filled = Math.floor(((t * 0.32) % 1) * (n + 1));
      return i < filled ? [20, 184, 166] : [14, 48, 48];
    },
  },
  {
    id: "erasing",
    label: "erasing",
    desc: "Amber comet (clearing partition / slot)",
    render: (t, i, n) => {
      const head = Math.floor(t * 12) % n;
      const dist = (head - i + n) % n;
      return dist < 5 ? scale([245, 158, 11], Math.pow(1 - dist / 5, 1.4)) : [34, 24, 14];
    },
  },
  {
    id: "done",
    label: "done",
    desc: "Solid green (held 5 s on completion)",
    render: () => [16, 195, 125],
  },
  {
    id: "locate",
    label: "locate",
    desc: "Fast white 250 ms blink (physical board find)",
    render: (t) => (Math.floor(t * 4) % 2 === 0 ? [255, 255, 255] : [26, 30, 38]),
  },
  {
    id: "link_lost",
    label: "link_lost",
    desc: "Red slow breath (Orion/host link dropped)",
    render: (t) => scale([229, 72, 77], 0.12 + 0.85 * (0.5 + 0.5 * Math.sin(t * 2.5))),
  },
  {
    id: "failed",
    label: "failed",
    desc: "Fast red 250 ms blink (general fault)",
    render: (t) => (Math.floor(t * 4) % 2 === 0 ? [239, 68, 68] : [40, 16, 18]),
  },
  {
    id: "write_failed",
    label: "write_failed",
    desc: "Red stuck bar (eMMC/storage write fault)",
    render: (_t, i, n) => (i < Math.floor(n * 0.62) ? [229, 57, 53] : [48, 16, 18]),
  },
  {
    id: "verify_mismatch",
    label: "verify_mismatch",
    desc: "Red / violet cross-fade (digest mismatch)",
    render: (t) => lerpRgb([239, 68, 68], [168, 85, 247], 0.5 + 0.5 * Math.sin(t * 3.8)),
  },
  {
    id: "image_refused",
    label: "image_refused",
    desc: "Solid orange (untrusted signature or wrong board)",
    render: () => [249, 115, 22],
  },
];

function buildRingSvg(stateId: string): string {
  const n = 16;
  const cx = 42;
  const cy = 42;
  const rad = 31;
  let dots = "";
  for (let i = 0; i < n; i++) {
    const ang = -Math.PI / 2 + (i / n) * Math.PI * 2;
    const x = (cx + Math.cos(ang) * rad).toFixed(2);
    const y = (cy + Math.sin(ang) * rad).toFixed(2);
    dots += `<circle class="led-px" data-led-i="${i}" cx="${x}" cy="${y}" r="3.8" fill="#1e2430" />`;
  }
  return `<svg class="led-ring-svg" viewBox="0 0 84 84" data-led-ring="${stateId}" aria-hidden="true">
    <circle cx="${cx}" cy="${cy}" r="37" fill="#0b0e13" stroke="var(--border)" stroke-width="1.2" />
    <circle cx="${cx}" cy="${cy}" r="22" fill="var(--inset)" stroke="var(--hairline)" stroke-width="1" />
    <circle cx="${cx}" cy="${cy}" r="9" fill="#0a0c10" stroke="var(--border)" stroke-width="1" />
    ${dots}
  </svg>`;
}

function mountLedRingsShowcase(host: HTMLElement): () => void {
  host.innerHTML = `
    <div class="led-grid" data-led-showcase>
      ${LED_STATES.map(
        (st) => `
        <div class="led-card" data-led-state="${st.id}">
          ${buildRingSvg(st.id)}
          <div class="led-name">${st.label}</div>
          <div class="led-desc">${st.desc}</div>
        </div>`,
      ).join("")}
    </div>
    <div class="led-priority-stack" aria-label="5-layer LED ring priority stack">
      <div class="led-prio-item"><div class="led-prio-rank">LAYER 1 (LOWEST)</div><div class="led-prio-name">idle</div><div class="led-prio-note">Ring off when nothing claims it</div></div>
      <div class="led-prio-item"><div class="led-prio-rank">LAYER 2</div><div class="led-prio-name">app / Studio</div><div class="led-prio-note">LED Studio &amp; PDLib robot animations</div></div>
      <div class="led-prio-item"><div class="led-prio-rank">LAYER 3</div><div class="led-prio-name">state</div><div class="led-prio-note">Flashing, verify, link_lost &amp; faults</div></div>
      <div class="led-prio-item"><div class="led-prio-rank">LAYER 4</div><div class="led-prio-name">lamp</div><div class="led-prio-note">Camera illumination override</div></div>
      <div class="led-prio-item top"><div class="led-prio-rank">LAYER 5 (TOP)</div><div class="led-prio-name">locate</div><div class="led-prio-note">Always wins for physical board find</div></div>
    </div>`;

  const circlesByState = new Map<string, SVGCircleElement[]>();
  for (const st of LED_STATES) {
    const svg = host.querySelector<SVGSVGElement>(`[data-led-ring="${st.id}"]`);
    if (svg) circlesByState.set(st.id, Array.from(svg.querySelectorAll<SVGCircleElement>(".led-px")));
  }

  let raf = 0;
  let lastDraw = 0;
  const start = performance.now();

  const tick = (now: number) => {
    raf = requestAnimationFrame(tick);
    if (now - lastDraw < 40) return; // ~25 Hz smooth & light on CPU
    lastDraw = now;
    const tSec = (now - start) / 1000;
    for (const st of LED_STATES) {
      const els = circlesByState.get(st.id);
      if (!els) continue;
      for (let i = 0; i < els.length; i++) {
        const [r, g, b] = st.render(tSec, i, els.length);
        const col = `rgb(${r},${g},${b})`;
        els[i]!.setAttribute("fill", col);
      }
    }
  };
  raf = requestAnimationFrame(tick);
  return () => cancelAnimationFrame(raf);
}

// ============================================================================
// 2. INTERACTIVE CANVAS CV VISUALIZER #1 — FILTERS & PREPROCESSING
// ============================================================================

type FilterOpId = "raw" | "gaussian" | "median" | "sobel" | "canny" | "pyramid" | "undistort";

const FILTER_OPS: { id: FilterOpId; label: string; node: string; us: number; paramLabel: string; min: number; max: number; def: number; explain: string }[] = [
  { id: "raw", label: "Raw Frame", node: "styx.source", us: 0, paramLabel: "Sensor Noise", min: 0, max: 32, def: 14, explain: "Synthetic 1280×800 global-shutter preview featuring an AprilTag 36h11 fiducial, orange game piece, and slight barrel lens distortion + sensor noise." },
  { id: "gaussian", label: "Gaussian Blur", node: "eidos:filter.gaussian", us: 180, paramLabel: "Kernel Radius", min: 1, max: 4, def: 2, explain: "Separable 2D Gaussian smoothing suppresses high-frequency sensor grain before edge or threshold stages without shifting tag centers." },
  { id: "median", label: "Median Denoise", node: "eidos:filter.median", us: 340, paramLabel: "Window Size", min: 1, max: 2, def: 1, explain: "Non-linear rank filter eliminates salt-and-pepper hot pixels while keeping sharp fiducial edges crisp." },
  { id: "sobel", label: "Sobel Gradient", node: "eidos:filter.sobel", us: 220, paramLabel: "Gain", min: 1, max: 4, def: 2, explain: "Computes directional X/Y intensity derivatives |∇I| to highlight high-contrast tag borders and field geometry." },
  { id: "canny", label: "Canny Edges", node: "eidos:filter.canny", us: 390, paramLabel: "Threshold", min: 30, max: 140, def: 75, explain: "Non-maximum suppression + hysteresis extracts clean 1-pixel binary contours ready for quad or shape detection." },
  { id: "pyramid", label: "Pyramid Downscale", node: "eidos:filter.pyramid_down", us: 95, paramLabel: "Decimation", min: 2, max: 6, def: 3, explain: "2×–4× area decimation slashes downstream CPU time by 4×–16× while preserving large fiducial quads." },
  { id: "undistort", label: "Undistort", node: "eidos:calib.undistort", us: 410, paramLabel: "k1 Correction", min: 10, max: 45, def: 28, explain: "Applies intrinsic radial/tangential calibration (k1, k2, p1, p2) to straighten curved wide-angle barrel edges back into true straight lines." },
];

function generateFilterScene(w: number, h: number, noiseAmp: number, distortK: number): ImageData {
  const c = document.createElement("canvas");
  c.width = w;
  c.height = h;
  const ctx = c.getContext("2d")!;

  // Dark FRC carpet + subtle arena lines
  ctx.fillStyle = "#1c222d";
  ctx.fillRect(0, 0, w, h);
  ctx.strokeStyle = "#334155";
  ctx.lineWidth = 2;
  for (let gx = 20; gx < w; gx += 40) {
    ctx.beginPath();
    ctx.moveTo(gx, 0);
    ctx.lineTo(gx, h);
    ctx.stroke();
  }
  ctx.strokeStyle = "#e5484d";
  ctx.lineWidth = 4;
  ctx.beginPath();
  ctx.moveTo(0, h - 22);
  ctx.lineTo(w, h - 22);
  ctx.stroke();

  // AprilTag 36h11 style target on left
  const tx = 36;
  const ty = 34;
  const ts = 96;
  ctx.fillStyle = "#f8fafc";
  ctx.fillRect(tx - 8, ty - 8, ts + 16, ts + 16);
  ctx.fillStyle = "#090b0f";
  ctx.fillRect(tx, ty, ts, ts);
  const bits = [
    [1, 0, 1, 1, 0, 1],
    [0, 1, 1, 0, 1, 0],
    [1, 1, 0, 1, 1, 0],
    [0, 0, 1, 0, 0, 1],
    [1, 0, 1, 1, 0, 1],
    [0, 1, 0, 1, 1, 0],
  ];
  const cell = ts / 8;
  ctx.fillStyle = "#f8fafc";
  for (let r = 0; r < 6; r++) {
    for (let col = 0; col < 6; col++) {
      if (bits[r]![col]) ctx.fillRect(tx + (col + 1) * cell, ty + (r + 1) * cell, cell, cell);
    }
  }

  // Orange FRC ring game piece on right
  ctx.beginPath();
  ctx.arc(212, 96, 34, 0, Math.PI * 2);
  ctx.fillStyle = "#f97316";
  ctx.fill();
  ctx.beginPath();
  ctx.arc(212, 96, 17, 0, Math.PI * 2);
  ctx.fillStyle = "#1c222d";
  ctx.fill();

  const raw = ctx.getImageData(0, 0, w, h);
  const out = new ImageData(w, h);
  const cx = w / 2;
  const cy = h / 2;
  const maxR2 = cx * cx + cy * cy;

  // Deterministic pseudo-noise + optional barrel distortion
  let seed = 1337;
  const rand = () => {
    seed = (seed * 1664525 + 1013904223) >>> 0;
    return (seed & 0xffff) / 0xffff;
  };

  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      const dx = x - cx;
      const dy = y - cy;
      const r2 = (dx * dx + dy * dy) / maxR2;
      const factor = 1 + distortK * r2;
      const sx = Math.round(cx + dx * factor);
      const sy = Math.round(cy + dy * factor);
      const dstIdx = (y * w + x) * 4;
      if (sx >= 0 && sx < w && sy >= 0 && sy < h) {
        const srcIdx = (sy * w + sx) * 4;
        const n = (rand() - 0.5) * 2 * noiseAmp;
        const spike = rand() > 0.994 ? 140 : rand() < 0.005 ? -140 : 0;
        out.data[dstIdx] = Math.max(0, Math.min(255, raw.data[srcIdx]! + n + spike));
        out.data[dstIdx + 1] = Math.max(0, Math.min(255, raw.data[srcIdx + 1]! + n + spike));
        out.data[dstIdx + 2] = Math.max(0, Math.min(255, raw.data[srcIdx + 2]! + n + spike));
        out.data[dstIdx + 3] = 255;
      } else {
        out.data[dstIdx] = 10;
        out.data[dstIdx + 1] = 13;
        out.data[dstIdx + 2] = 18;
        out.data[dstIdx + 3] = 255;
      }
    }
  }
  return out;
}

function applyFilterOp(src: ImageData, op: FilterOpId, param: number): ImageData {
  const { width: w, height: h, data: s } = src;
  const out = new ImageData(w, h);
  const d = out.data;

  if (op === "raw") {
    d.set(s);
    return out;
  }

  if (op === "gaussian") {
    const r = Math.max(1, Math.min(4, Math.round(param)));
    const tmp = new Uint8ClampedArray(s.length);
    for (let y = 0; y < h; y++) {
      for (let x = 0; x < w; x++) {
        let rr = 0, gg = 0, bb = 0, cnt = 0;
        for (let k = -r; k <= r; k++) {
          const nx = Math.max(0, Math.min(w - 1, x + k));
          const wt = r + 1 - Math.abs(k);
          const idx = (y * w + nx) * 4;
          rr += s[idx]! * wt;
          gg += s[idx + 1]! * wt;
          bb += s[idx + 2]! * wt;
          cnt += wt;
        }
        const o = (y * w + x) * 4;
        tmp[o] = rr / cnt;
        tmp[o + 1] = gg / cnt;
        tmp[o + 2] = bb / cnt;
        tmp[o + 3] = 255;
      }
    }
    for (let y = 0; y < h; y++) {
      for (let x = 0; x < w; x++) {
        let rr = 0, gg = 0, bb = 0, cnt = 0;
        for (let k = -r; k <= r; k++) {
          const ny = Math.max(0, Math.min(h - 1, y + k));
          const wt = r + 1 - Math.abs(k);
          const idx = (ny * w + x) * 4;
          rr += tmp[idx]! * wt;
          gg += tmp[idx + 1]! * wt;
          bb += tmp[idx + 2]! * wt;
          cnt += wt;
        }
        const o = (y * w + x) * 4;
        d[o] = rr / cnt;
        d[o + 1] = gg / cnt;
        d[o + 2] = bb / cnt;
        d[o + 3] = 255;
      }
    }
    return out;
  }

  if (op === "median") {
    const r = Math.max(1, Math.min(2, Math.round(param)));
    const rs: number[] = [];
    const gs: number[] = [];
    const bs: number[] = [];
    for (let y = 0; y < h; y++) {
      for (let x = 0; x < w; x++) {
        rs.length = 0;
        gs.length = 0;
        bs.length = 0;
        for (let dy = -r; dy <= r; dy++) {
          const ny = Math.max(0, Math.min(h - 1, y + dy));
          for (let dx = -r; dx <= r; dx++) {
            const nx = Math.max(0, Math.min(w - 1, x + dx));
            const idx = (ny * w + nx) * 4;
            rs.push(s[idx]!);
            gs.push(s[idx + 1]!);
            bs.push(s[idx + 2]!);
          }
        }
        rs.sort((a, b) => a - b);
        gs.sort((a, b) => a - b);
        bs.sort((a, b) => a - b);
        const mid = rs.length >> 1;
        const o = (y * w + x) * 4;
        d[o] = rs[mid]!;
        d[o + 1] = gs[mid]!;
        d[o + 2] = bs[mid]!;
        d[o + 3] = 255;
      }
    }
    return out;
  }

  if (op === "sobel" || op === "canny") {
    const gray = new Float32Array(w * h);
    for (let i = 0; i < w * h; i++) {
      gray[i] = 0.299 * s[i * 4]! + 0.587 * s[i * 4 + 1]! + 0.114 * s[i * 4 + 2]!;
    }
    for (let y = 1; y < h - 1; y++) {
      for (let x = 1; x < w - 1; x++) {
        const gx =
          -gray[(y - 1) * w + (x - 1)]! + gray[(y - 1) * w + (x + 1)]! -
          2 * gray[y * w + (x - 1)]! + 2 * gray[y * w + (x + 1)]! -
          gray[(y + 1) * w + (x - 1)]! + gray[(y + 1) * w + (x + 1)]!;
        const gy =
          -gray[(y - 1) * w + (x - 1)]! - 2 * gray[(y - 1) * w + x]! - gray[(y - 1) * w + (x + 1)]! +
          gray[(y + 1) * w + (x - 1)]! + 2 * gray[(y + 1) * w + x]! + gray[(y + 1) * w + (x + 1)]!;
        const mag = Math.hypot(gx, gy);
        const o = (y * w + x) * 4;
        if (op === "sobel") {
          const v = Math.min(255, mag * (0.45 * param));
          d[o] = v;
          d[o + 1] = v * 0.92;
          d[o + 2] = v * 0.96;
          d[o + 3] = 255;
        } else {
          const edge = mag > param * 2.1;
          d[o] = edge ? 229 : 11;
          d[o + 1] = edge ? 72 : 14;
          d[o + 2] = edge ? 77 : 19;
          d[o + 3] = 255;
        }
      }
    }
    return out;
  }

  if (op === "pyramid") {
    const step = Math.max(2, Math.min(6, Math.round(param)));
    for (let y = 0; y < h; y += step) {
      for (let x = 0; x < w; x += step) {
        let rr = 0, gg = 0, bb = 0, cnt = 0;
        for (let dy = 0; dy < step && y + dy < h; dy++) {
          for (let dx = 0; dx < step && x + dx < w; dx++) {
            const i = ((y + dy) * w + (x + dx)) * 4;
            rr += s[i]!;
            gg += s[i + 1]!;
            bb += s[i + 2]!;
            cnt++;
          }
        }
        rr /= cnt;
        gg /= cnt;
        bb /= cnt;
        for (let dy = 0; dy < step && y + dy < h; dy++) {
          for (let dx = 0; dx < step && x + dx < w; dx++) {
            const o = ((y + dy) * w + (x + dx)) * 4;
            d[o] = rr;
            d[o + 1] = gg;
            d[o + 2] = bb;
            d[o + 3] = 255;
          }
        }
      }
    }
    return out;
  }

  // Undistort (inverse barrel radial model)
  const k = -(param / 100);
  const cx = w / 2;
  const cy = h / 2;
  const maxR2 = cx * cx + cy * cy;
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      const dx = x - cx;
      const dy = y - cy;
      const r2 = (dx * dx + dy * dy) / maxR2;
      const f = 1 + k * r2;
      const sx = Math.round(cx + dx * f);
      const sy = Math.round(cy + dy * f);
      const o = (y * w + x) * 4;
      if (sx >= 0 && sx < w && sy >= 0 && sy < h) {
        const si = (sy * w + sx) * 4;
        d[o] = s[si]!;
        d[o + 1] = s[si + 1]!;
        d[o + 2] = s[si + 2]!;
        d[o + 3] = 255;
      } else {
        d[o] = 10;
        d[o + 1] = 13;
        d[o + 2] = 18;
        d[o + 3] = 255;
      }
    }
  }
  return out;
}

function mountCvFiltersDemo(host: HTMLElement) {
  const W = 280;
  const H = 180;
  let activeOp: FilterOpId = "gaussian";
  let paramVal = 2;

  host.innerHTML = `
    <div class="cv-lab" data-cv-lab="filters">
      <div class="cv-lab-bar">
        ${FILTER_OPS.map(
          (o) => `<button type="button" class="cv-op-btn${o.id === activeOp ? " active" : ""}" data-cv-op="${o.id}">${o.label}</button>`,
        ).join("")}
      </div>
      <div class="cv-lab-body">
        <div class="cv-pane">
          <div class="cv-pane-head"><span>INPUT · Raw Global-Shutter Frame</span><span>280×180</span></div>
          <canvas class="cv-canvas" data-cv-in width="${W}" height="${H}"></canvas>
        </div>
        <div class="cv-pane">
          <div class="cv-pane-head"><span data-cv-out-title>OUTPUT · Gaussian Blur</span><span data-cv-node>eidos:filter.gaussian</span></div>
          <canvas class="cv-canvas" data-cv-out width="${W}" height="${H}"></canvas>
        </div>
      </div>
      <div class="cv-lab-controls">
        <label class="cv-slider-grp">
          <span data-cv-param-lbl>Kernel Radius</span>
          <input type="range" data-cv-slider min="1" max="4" step="1" value="2" />
          <strong data-cv-param-val>2</strong>
        </label>
        <span class="cv-stat" data-cv-stat>~180 µs on Raze</span>
        <div class="cv-explain" data-cv-explain></div>
      </div>
    </div>`;

  const inCanvas = host.querySelector<HTMLCanvasElement>("[data-cv-in]")!;
  const outCanvas = host.querySelector<HTMLCanvasElement>("[data-cv-out]")!;
  const inCtx = inCanvas.getContext("2d")!;
  const outCtx = outCanvas.getContext("2d")!;
  const slider = host.querySelector<HTMLInputElement>("[data-cv-slider]")!;
  const paramLbl = host.querySelector<HTMLElement>("[data-cv-param-lbl]")!;
  const paramValEl = host.querySelector<HTMLElement>("[data-cv-param-val]")!;
  const outTitle = host.querySelector<HTMLElement>("[data-cv-out-title]")!;
  const nodeLbl = host.querySelector<HTMLElement>("[data-cv-node]")!;
  const statEl = host.querySelector<HTMLElement>("[data-cv-stat]")!;
  const explainEl = host.querySelector<HTMLElement>("[data-cv-explain]")!;

  const baseDistorted = generateFilterScene(W, H, 14, 0.28);

  const redraw = () => {
    const spec = FILTER_OPS.find((o) => o.id === activeOp)!;
    const src = activeOp === "raw" ? generateFilterScene(W, H, paramVal, 0.28) : baseDistorted;
    inCtx.putImageData(src, 0, 0);
    const dst = applyFilterOp(src, activeOp, paramVal);
    outCtx.putImageData(dst, 0, 0);
    outTitle.textContent = `OUTPUT · ${spec.label}`;
    nodeLbl.textContent = spec.node;
    paramLbl.textContent = spec.paramLabel;
    paramValEl.textContent = String(paramVal);
    statEl.textContent = spec.us === 0 ? "0 µs (passthrough)" : `~${spec.us} µs on Raze`;
    explainEl.textContent = spec.explain;
  };

  host.addEventListener("click", (e) => {
    const btn = (e.target as HTMLElement | null)?.closest<HTMLButtonElement>("[data-cv-op]");
    if (!btn) return;
    activeOp = btn.dataset.cvOp as FilterOpId;
    const spec = FILTER_OPS.find((o) => o.id === activeOp)!;
    paramVal = spec.def;
    slider.min = String(spec.min);
    slider.max = String(spec.max);
    slider.value = String(spec.def);
    host.querySelectorAll<HTMLButtonElement>("[data-cv-op]").forEach((b) => b.classList.toggle("active", b === btn));
    redraw();
  });

  slider.addEventListener("input", () => {
    paramVal = Number(slider.value);
    redraw();
  });

  redraw();
}

// ============================================================================
// 3. INTERACTIVE CANVAS CV VISUALIZER #2 — COLOR, THRESHOLDING & MORPHOLOGY
// ============================================================================

type MorphOpId = "source" | "hsv" | "otsu" | "erode" | "dilate" | "open" | "close" | "contours";

const MORPH_OPS: { id: MorphOpId; label: string; node: string; explain: string }[] = [
  { id: "source", label: "Source Frame", node: "styx.source", explain: "FRC field scene with two orange game pieces, reflective glare pinholes, blue alliance bumper clutter, and random bright speckles." },
  { id: "hsv", label: "HSV Color Mask", node: "eidos:color.hsv_threshold", explain: "Isolates pixels within the target Hue/Saturation/Value band — drops blue clutter immediately, leaving target shapes plus tiny speckles and glare holes." },
  { id: "otsu", label: "Otsu Threshold", node: "eidos:threshold.otsu", explain: "Automatic grayscale luminance thresholding separates bright foreground objects from dark carpet without manual lighting constants." },
  { id: "erode", label: "Erode", node: "eidos:morph.erode", explain: "Shrinks white foreground regions by the structuring radius — deletes isolated speckle noise, slightly thinning true targets." },
  { id: "dilate", label: "Dilate", node: "eidos:morph.dilate", explain: "Expands white foreground regions — closes tiny internal glare pinholes and bridges split target fragments." },
  { id: "open", label: "Morph Open", node: "eidos:morph.open", explain: "Erode → Dilate cleanly wipes away background salt noise while restoring the true game piece area." },
  { id: "close", label: "Morph Close", node: "eidos:morph.close", explain: "Dilate → Erode seals internal specular glare holes inside the game piece before contour fitting." },
  { id: "contours", label: "Contours & Centroids", node: "eidos:contours.extract", explain: "Connected-component extraction filters blobs by area, fits bounding boxes, and outputs target centroids (cx, cy) & yaw angles for robot aiming." },
];

function buildColorScene(w: number, h: number): ImageData {
  const c = document.createElement("canvas");
  c.width = w;
  c.height = h;
  const ctx = c.getContext("2d")!;

  ctx.fillStyle = "#181d26";
  ctx.fillRect(0, 0, w, h);

  // Blue alliance bumper clutter (should be rejected by orange HSV mask)
  ctx.fillStyle = "#2563eb";
  ctx.fillRect(14, 18, 86, 30);
  ctx.fillStyle = "#64748b";
  ctx.fillRect(184, 14, 78, 22);

  // Two orange FRC game pieces
  const drawNote = (cx: number, cy: number, r: number) => {
    ctx.beginPath();
    ctx.arc(cx, cy, r, 0, Math.PI * 2);
    ctx.fillStyle = "#f97316";
    ctx.fill();
    ctx.beginPath();
    ctx.arc(cx, cy, r * 0.42, 0, Math.PI * 2);
    ctx.fillStyle = "#181d26";
    ctx.fill();
    // Specular glare pinholes to demonstrate Morph Close
    ctx.fillStyle = "#1e293b";
    ctx.fillRect(cx - r * 0.68, cy - 3, 3, 3);
    ctx.fillRect(cx + r * 0.55, cy + 4, 3, 3);
  };
  drawNote(88, 114, 34);
  drawNote(204, 108, 26);

  // Stray orange speckle noise dots to demonstrate Morph Open
  ctx.fillStyle = "#fb923c";
  const speckles = [[28, 82], [148, 48], [156, 152], [254, 62], [42, 162], [248, 156], [132, 92]];
  for (const [sx, sy] of speckles) ctx.fillRect(sx!, sy!, 2, 2);

  return ctx.getImageData(0, 0, w, h);
}

function rgbToHsv(r: number, g: number, b: number): [number, number, number] {
  const rn = r / 255, gn = g / 255, bn = b / 255;
  const max = Math.max(rn, gn, bn);
  const min = Math.min(rn, gn, bn);
  const d = max - min;
  let h = 0;
  if (d > 0) {
    if (max === rn) h = 60 * (((gn - bn) / d) % 6);
    else if (max === gn) h = 60 * ((bn - rn) / d + 2);
    else h = 60 * ((rn - gn) / d + 4);
    if (h < 0) h += 360;
  }
  const s = max === 0 ? 0 : d / max;
  return [h, s, max];
}

function morphPass(mask: Uint8Array, w: number, h: number, radius: number, dilate: boolean): Uint8Array {
  const out = new Uint8Array(w * h);
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      let val = dilate ? 0 : 1;
      outer: for (let dy = -radius; dy <= radius; dy++) {
        const ny = y + dy;
        if (ny < 0 || ny >= h) continue;
        for (let dx = -radius; dx <= radius; dx++) {
          const nx = x + dx;
          if (nx < 0 || nx >= w) continue;
          const m = mask[ny * w + nx]!;
          if (dilate && m === 1) {
            val = 1;
            break outer;
          }
          if (!dilate && m === 0) {
            val = 0;
            break outer;
          }
        }
      }
      out[y * w + x] = val;
    }
  }
  return out;
}

function mountCvColorMorphDemo(host: HTMLElement) {
  const W = 280;
  const H = 180;
  let activeOp: MorphOpId = "contours";
  let hueCenter = 24;
  let radius = 2;

  host.innerHTML = `
    <div class="cv-lab" data-cv-lab="color-morph">
      <div class="cv-lab-bar">
        ${MORPH_OPS.map(
          (o) => `<button type="button" class="cv-op-btn${o.id === activeOp ? " active" : ""}" data-cm-op="${o.id}">${o.label}</button>`,
        ).join("")}
      </div>
      <div class="cv-lab-body">
        <div class="cv-pane">
          <div class="cv-pane-head"><span>INPUT · FRC Field Scene</span><span>280×180</span></div>
          <canvas class="cv-canvas" data-cm-in width="${W}" height="${H}"></canvas>
        </div>
        <div class="cv-pane">
          <div class="cv-pane-head"><span data-cm-out-title>OUTPUT · Contours &amp; Centroids</span><span data-cm-node>eidos:contours.extract</span></div>
          <canvas class="cv-canvas" data-cm-out width="${W}" height="${H}"></canvas>
        </div>
      </div>
      <div class="cv-lab-controls">
        <label class="cv-slider-grp">
          <span>Target Hue (°)</span>
          <input type="range" data-cm-hue min="0" max="240" step="2" value="${hueCenter}" />
          <strong data-cm-hue-val>${hueCenter}°</strong>
        </label>
        <label class="cv-slider-grp">
          <span>Morph Radius</span>
          <input type="range" data-cm-rad min="1" max="3" step="1" value="${radius}" />
          <strong data-cm-rad-val>${radius} px</strong>
        </label>
        <span class="cv-stat" data-cm-stat>2 blobs detected</span>
        <div class="cv-explain" data-cm-explain></div>
      </div>
    </div>`;

  const inCanvas = host.querySelector<HTMLCanvasElement>("[data-cm-in]")!;
  const outCanvas = host.querySelector<HTMLCanvasElement>("[data-cm-out]")!;
  const inCtx = inCanvas.getContext("2d")!;
  const outCtx = outCanvas.getContext("2d")!;
  const hueInput = host.querySelector<HTMLInputElement>("[data-cm-hue]")!;
  const radInput = host.querySelector<HTMLInputElement>("[data-cm-rad]")!;
  const hueVal = host.querySelector<HTMLElement>("[data-cm-hue-val]")!;
  const radVal = host.querySelector<HTMLElement>("[data-cm-rad-val]")!;
  const outTitle = host.querySelector<HTMLElement>("[data-cm-out-title]")!;
  const nodeLbl = host.querySelector<HTMLElement>("[data-cm-node]")!;
  const statEl = host.querySelector<HTMLElement>("[data-cm-stat]")!;
  const explainEl = host.querySelector<HTMLElement>("[data-cm-explain]")!;

  const src = buildColorScene(W, H);
  inCtx.putImageData(src, 0, 0);

  const redraw = () => {
    const spec = MORPH_OPS.find((o) => o.id === activeOp)!;
    outTitle.textContent = `OUTPUT · ${spec.label}`;
    nodeLbl.textContent = spec.node;
    hueVal.textContent = `${hueCenter}°`;
    radVal.textContent = `${radius} px`;
    explainEl.textContent = spec.explain;

    if (activeOp === "source") {
      outCtx.putImageData(src, 0, 0);
      statEl.textContent = "RGB passthrough";
      return;
    }

    let mask: Uint8Array = new Uint8Array(W * H);
    if (activeOp === "otsu") {
      for (let i = 0; i < W * H; i++) {
        const lum = 0.299 * src.data[i * 4]! + 0.587 * src.data[i * 4 + 1]! + 0.114 * src.data[i * 4 + 2]!;
        mask[i] = lum > 96 ? 1 : 0;
      }
    } else {
      for (let i = 0; i < W * H; i++) {
        const [h, s, v] = rgbToHsv(src.data[i * 4]!, src.data[i * 4 + 1]!, src.data[i * 4 + 2]!);
        const dh = Math.min(Math.abs(h - hueCenter), 360 - Math.abs(h - hueCenter));
        mask[i] = dh <= 22 && s >= 0.45 && v >= 0.45 ? 1 : 0;
      }
    }

    if (activeOp === "erode") mask = morphPass(mask, W, H, radius, false);
    else if (activeOp === "dilate") mask = morphPass(mask, W, H, radius, true);
    else if (activeOp === "open") mask = morphPass(morphPass(mask, W, H, radius, false), W, H, radius, true);
    else if (activeOp === "close") mask = morphPass(morphPass(mask, W, H, radius, true), W, H, radius, false);
    else if (activeOp === "contours") {
      mask = morphPass(morphPass(mask, W, H, radius, false), W, H, radius, true);
      mask = morphPass(morphPass(mask, W, H, radius, true), W, H, radius, false);
    }

    if (activeOp === "contours") {
      outCtx.putImageData(src, 0, 0);
      // Extract connected components via BFS
      const vis = new Uint8Array(W * H);
      let blobCount = 0;
      const queue = new Int32Array(W * H);
      for (let y = 0; y < H; y++) {
        for (let x = 0; x < W; x++) {
          const p = y * W + x;
          if (!mask[p] || vis[p]) continue;
          let head = 0, tail = 0;
          queue[tail++] = p;
          vis[p] = 1;
          let minX = x, maxX = x, minY = y, maxY = y, sumX = 0, sumY = 0, area = 0;
          while (head < tail) {
            const cur = queue[head++]!;
            const cx = cur % W;
            const cy = (cur - cx) / W;
            area++;
            sumX += cx;
            sumY += cy;
            if (cx < minX) minX = cx;
            if (cx > maxX) maxX = cx;
            if (cy < minY) minY = cy;
            if (cy > maxY) maxY = cy;
            if (cx > 0 && mask[cur - 1] && !vis[cur - 1]) { vis[cur - 1] = 1; queue[tail++] = cur - 1; }
            if (cx < W - 1 && mask[cur + 1] && !vis[cur + 1]) { vis[cur + 1] = 1; queue[tail++] = cur + 1; }
            if (cy > 0 && mask[cur - W] && !vis[cur - W]) { vis[cur - W] = 1; queue[tail++] = cur - W; }
            if (cy < H - 1 && mask[cur + W] && !vis[cur + W]) { vis[cur + W] = 1; queue[tail++] = cur + W; }
          }
          if (area < 90) continue;
          blobCount++;
          const gx = sumX / area;
          const gy = sumY / area;
          outCtx.strokeStyle = "#10b981";
          outCtx.lineWidth = 1.6;
          outCtx.strokeRect(minX - 1, minY - 1, maxX - minX + 2, maxY - minY + 2);
          outCtx.strokeStyle = "#e5484d";
          outCtx.beginPath();
          outCtx.moveTo(gx - 6, gy);
          outCtx.lineTo(gx + 6, gy);
          outCtx.moveTo(gx, gy - 6);
          outCtx.lineTo(gx, gy + 6);
          outCtx.stroke();
          outCtx.fillStyle = "#f1f5f9";
          outCtx.font = "10px monospace";
          outCtx.fillText(`#${blobCount} (${Math.round(gx)},${Math.round(gy)})`, minX, Math.max(11, minY - 4));
        }
      }
      statEl.textContent = `${blobCount} target${blobCount === 1 ? "" : "s"} extracted`;
      return;
    }

    const img = new ImageData(W, H);
    let fgCount = 0;
    for (let i = 0; i < W * H; i++) {
      const on = mask[i] === 1;
      if (on) fgCount++;
      img.data[i * 4] = on ? 241 : 12;
      img.data[i * 4 + 1] = on ? 245 : 15;
      img.data[i * 4 + 2] = on ? 249 : 21;
      img.data[i * 4 + 3] = 255;
    }
    outCtx.putImageData(img, 0, 0);
    statEl.textContent = `${((fgCount / (W * H)) * 100).toFixed(1)}% foreground px`;
  };

  host.addEventListener("click", (e) => {
    const btn = (e.target as HTMLElement | null)?.closest<HTMLButtonElement>("[data-cm-op]");
    if (!btn) return;
    activeOp = btn.dataset.cmOp as MorphOpId;
    host.querySelectorAll<HTMLButtonElement>("[data-cm-op]").forEach((b) => b.classList.toggle("active", b === btn));
    redraw();
  });

  hueInput.addEventListener("input", () => {
    hueCenter = Number(hueInput.value);
    redraw();
  });

  radInput.addEventListener("input", () => {
    radius = Number(radInput.value);
    redraw();
  });

  redraw();
}

// ============================================================================
// 4. INTERACTIVE HARDWARE TARGET SWITCHER FOR BENCHMARKS (Eidos vs NAPA vs OpenCV)
// ============================================================================

function escapeBenchHtml(s: string): string {
  return s
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

function mountBenchmarksSwitcher(host: HTMLElement): void {
  let activeId: BenchTargetId = "raze";

  const render = () => {
    const profile = BENCHMARK_TARGETS.find((t) => t.id === activeId) ?? BENCHMARK_TARGETS[0]!;
    const tabsHtml = BENCHMARK_TARGETS.map(
      (t) =>
        `<button type="button" class="pd-bench-tab${t.id === profile.id ? " active" : ""}" data-bench-target="${t.id}" aria-pressed="${t.id === profile.id}">
          <span>${escapeBenchHtml(t.label)}</span>
          <span class="pd-tag">${escapeBenchHtml(t.shortLabel)}</span>
        </button>`,
    ).join("");

    const barsHtml = profile.highlights
      .map(
        (h) => `
      <div class="pd-bench-row">
        <div class="pd-bench-hdr">
          <span>${escapeBenchHtml(h.resolution)}</span>
          <span class="pd-bench-speedup">${escapeBenchHtml(h.speedup)}</span>
        </div>
        ${h.engines
          .map((e) => {
            const cls = e.variant === "opencv" ? " alt" : e.variant === "napa" ? " napa" : "";
            return `<div class="pd-bench-track">
              <span>${escapeBenchHtml(e.label)}</span>
              <div class="pd-bench-bar-bg"><div class="pd-bench-bar${cls}" style="width:${e.pct}%"></div></div>
              <span class="pd-bench-val">${escapeBenchHtml(e.fpsText)}</span>
            </div>`;
          })
          .join("")}
      </div>`,
      )
      .join("");

    const atRowsHtml = profile.apriltagRows
      .map(
        (r) => `<tr>
          <td><code>${escapeBenchHtml(r.resolution)}</code></td>
          <td><code>${escapeBenchHtml(r.eidosFull)}</code></td>
          <td><code>${escapeBenchHtml(r.eidosTracked)}</code></td>
          <td><code>${escapeBenchHtml(r.napa)}</code></td>
          <td><code>${escapeBenchHtml(r.opencv)}</code></td>
          <td><strong>${escapeBenchHtml(r.speedup)}</strong></td>
          <td><code>${escapeBenchHtml(r.peakRss)}</code></td>
        </tr>`,
      )
      .join("");

    const compareRowsHtml = (profile.comparison ?? [])
      .map(
        (r) => `<tr>
          <td><code>${escapeBenchHtml(r.frames)}</code></td>
          <td>${r.detector.startsWith("Eidos") ? `<strong>${escapeBenchHtml(r.detector)}</strong>` : escapeBenchHtml(r.detector)}</td>
          <td><code>${escapeBenchHtml(r.raze)}</code></td>
          <td><code>${escapeBenchHtml(r.systemcore)}</code></td>
          <td><code>${escapeBenchHtml(r.recall)}</code></td>
          <td><code>${escapeBenchHtml(r.peakRss)}</code></td>
        </tr>`,
      )
      .join("");

    const workRowsHtml = profile.workloadRows
      .map(
        (w) => `<tr>
          <td><strong>${escapeBenchHtml(w.workload)}</strong></td>
          <td><code>${escapeBenchHtml(w.resolution)}</code></td>
          <td><code>${escapeBenchHtml(w.eidos)}</code></td>
          <td><code>${escapeBenchHtml(w.napa)}</code></td>
          <td><code>${escapeBenchHtml(w.opencv)}</code></td>
          <td>${escapeBenchHtml(w.notes)}</td>
        </tr>`,
      )
      .join("");

    const corpusRowsHtml = NAPA_OFFICIAL_CORPUS.rows
      .map(
        (r) => `<tr>
          <td><code>${escapeBenchHtml(r.split)}</code></td>
          <td><strong>${escapeBenchHtml(r.metric)}</strong></td>
          <td><code>${escapeBenchHtml(r.eidos)}</code></td>
          <td><code>${escapeBenchHtml(r.napa)}</code></td>
          <td><strong>${escapeBenchHtml(r.delta)}</strong></td>
        </tr>`,
      )
      .join("");

    const mlStageTracksHtml = RAZE_NEON_ML_BENCHMARK.stages
      .map((s) => {
        const cls = s.variant === "opencv" ? " alt" : s.variant === "napa" ? " napa" : "";
        const widthPct = Math.max(1.5, s.barPct);
        return `<div class="pd-bench-track">
          <span>${escapeBenchHtml(s.stage)}</span>
          <div class="pd-bench-bar-bg"><div class="pd-bench-bar${cls}" style="width:${widthPct}%"></div></div>
          <span class="pd-bench-val">${escapeBenchHtml(`${s.latencyUs} (${s.sharePct})`)}</span>
        </div>`;
      })
      .join("");

    const liveMultiRowsHtml = RAZE_LIVE_MULTI_PIPELINE_BENCHMARK.rows
      .map(
        (r) => `
          <tr>
            <td><strong><code>${escapeBenchHtml(r.pipeline)}</code></strong></td>
            <td><code>${escapeBenchHtml(r.before)}</code></td>
            <td><strong><code>${escapeBenchHtml(r.after)}</code></strong></td>
            <td><strong>${escapeBenchHtml(r.speedup)}</strong></td>
            <td>${escapeBenchHtml(r.breakdown)}</td>
          </tr>`,
      )
      .join("");

    const stackBenchRowsHtml = WAVE7_STACK_BENCHMARKS.rows
      .map(
        (r) => `
          <tr>
            <td><strong>${escapeBenchHtml(r.layer)}</strong></td>
            <td>${escapeBenchHtml(r.workload)}</td>
            <td><code>${escapeBenchHtml(r.before)}</code></td>
            <td><strong><code>${escapeBenchHtml(r.after)}</code></strong></td>
            <td><strong>${escapeBenchHtml(r.delta)}</strong></td>
          </tr>`,
      )
      .join("");

    const mlStageRowsHtml = RAZE_NEON_ML_BENCHMARK.stages
      .map(
        (s) => `<tr>
          <td><code>${escapeBenchHtml(s.stage)}</code></td>
          <td>${escapeBenchHtml(s.role)}</td>
          <td><code>${escapeBenchHtml(s.latencyUs)}</code></td>
          <td><code>${escapeBenchHtml(s.sharePct)}</code></td>
        </tr>`,
      )
      .join("");

    host.innerHTML = `
      <div class="pd-bench-switcher" data-bench-active="${profile.id}">
        <div class="pd-bench-tabs" role="tablist" aria-label="Benchmark hardware target">
          ${tabsHtml}
        </div>
        <div class="pd-bench-meta">
          <div><strong>${escapeBenchHtml(profile.label)}</strong> — ${escapeBenchHtml(profile.hostInfo)}</div>
          <span class="pd-tag">${escapeBenchHtml(profile.badge)}</span>
        </div>
        <div class="pd-callout">${escapeBenchHtml(profile.statusNote)}</div>
        <div class="pd-bench-bars">${barsHtml}</div>
        ${
          compareRowsHtml
            ? `<div class="pd-table-wrap" data-bench-compare>
          <table class="pd-table">
            <thead>
              <tr>
                <th>Frames</th>
                <th>Detector</th>
                <th>Raze #2 AVG / P99 ms</th>
                <th>SystemCore AVG / P99 ms</th>
                <th>Recall</th>
                <th>Peak RSS MiB (Raze / SystemCore)</th>
              </tr>
            </thead>
            <tbody>${compareRowsHtml}</tbody>
          </table>
        </div>`
            : ""
        }
        ${atRowsHtml ? `<div class="pd-table-wrap">
          <table class="pd-table">
            <thead>
              <tr>
                <th>Resolution</th>
                <th>Eidos Full AVG / P99 (FPS)</th>
                <th>Eidos Tracked AVG / P99 (FPS)</th>
                <th>NAPA (zwatx/NAPA)</th>
                <th>OpenCV 4.13 AVG / P99 (FPS)</th>
                <th>Speedup</th>
                <th>Peak RSS</th>
              </tr>
            </thead>
            <tbody>${atRowsHtml}</tbody>
          </table>
        </div>` : ""}
        <div class="pd-table-wrap">
          <table class="pd-table">
            <thead>
              <tr>
                <th>Workload</th>
                <th>Resolution</th>
                <th>Eidos AVG / P99 (FPS)</th>
                <th>NAPA (zwatx/NAPA)</th>
                <th>OpenCV 4.13 (FPS)</th>
                <th>Notes</th>
              </tr>
            </thead>
            <tbody>${workRowsHtml}</tbody>
          </table>
        </div>

        <div data-bench-corpus="napa-official">
          <div class="pd-bench-meta">
            <div><strong>${escapeBenchHtml(NAPA_OFFICIAL_CORPUS.title)}</strong> — ${escapeBenchHtml(NAPA_OFFICIAL_CORPUS.corpusInfo)}</div>
            <span class="pd-tag">${escapeBenchHtml(NAPA_OFFICIAL_CORPUS.badge)}</span>
          </div>
          <div class="pd-callout ok">${escapeBenchHtml(NAPA_OFFICIAL_CORPUS.summaryNote)}</div>
          <div class="pd-table-wrap">
            <table class="pd-table">
              <thead>
                <tr>
                  <th>Corpus Split</th>
                  <th>Metric</th>
                  <th>Eidos</th>
                  <th>NAPA Reference</th>
                  <th>Verified Result</th>
                </tr>
              </thead>
              <tbody>${corpusRowsHtml}</tbody>
            </table>
          </div>
        </div>

        <div data-bench-neon-ml="raze-2">
          <div class="pd-bench-meta">
            <div><strong>${escapeBenchHtml(RAZE_NEON_ML_BENCHMARK.title)}</strong> — ${escapeBenchHtml(RAZE_NEON_ML_BENCHMARK.hostInfo)}</div>
            <span class="pd-tag">${escapeBenchHtml(RAZE_NEON_ML_BENCHMARK.badge)}</span>
          </div>
          <div class="pd-callout ok">${escapeBenchHtml(RAZE_NEON_ML_BENCHMARK.summaryNote)}</div>
          <div class="pd-bench-row">
            <div class="pd-bench-hdr">
              <span>Stage Instrumentation · ${escapeBenchHtml(RAZE_NEON_ML_BENCHMARK.fpsText)} (${escapeBenchHtml(RAZE_NEON_ML_BENCHMARK.avgMsText)})</span>
              <span class="pd-bench-speedup">Non-invoke: ${escapeBenchHtml(RAZE_NEON_ML_BENCHMARK.nonInvokeOverheadText)}</span>
            </div>
            ${mlStageTracksHtml}
          </div>
          <div class="pd-table-wrap">
            <table class="pd-table">
              <thead>
                <tr>
                  <th>Stage</th>
                  <th>Operation</th>
                  <th>Measured Latency</th>
                  <th>Share of 9.42 ms Frame</th>
                </tr>
              </thead>
              <tbody>
                ${mlStageRowsHtml}
                <tr>
                  <td><strong>Non-invoke sum</strong></td>
                  <td><code>prep + h2d + d2h + post</code> overhead outside NEON execute</td>
                  <td><strong><code>169 µs</code></strong></td>
                  <td><strong><code>1.79% (&lt; 1.9%)</code></strong></td>
                </tr>
                <tr>
                  <td><strong>End-to-end AVG</strong></td>
                  <td>Sustained live MobileNetV1 4×4 NEON streaming on Raze #2</td>
                  <td><strong><code>9.42 ms AVG</code></strong></td>
                  <td><strong><code>104.0 FPS</code></strong></td>
                </tr>
              </tbody>
            </table>
          </div>
        </div>

        <div data-bench-live-multi="raze-1-wave7">
          <div class="pd-bench-meta">
            <div><strong>${escapeBenchHtml(RAZE_LIVE_MULTI_PIPELINE_BENCHMARK.title)}</strong> — ${escapeBenchHtml(RAZE_LIVE_MULTI_PIPELINE_BENCHMARK.hostInfo)}</div>
            <span class="pd-tag">${escapeBenchHtml(RAZE_LIVE_MULTI_PIPELINE_BENCHMARK.badge)}</span>
          </div>
          <div class="pd-callout ok">${escapeBenchHtml(RAZE_LIVE_MULTI_PIPELINE_BENCHMARK.summaryNote)}</div>
          <div class="pd-table-wrap">
            <table class="pd-table">
              <thead>
                <tr>
                  <th>Pipeline</th>
                  <th>Before (dev.1416)</th>
                  <th>After (Wave 7 · dev.1426)</th>
                  <th>Verified Gain</th>
                  <th>Stage Breakdown</th>
                </tr>
              </thead>
              <tbody>${liveMultiRowsHtml}</tbody>
            </table>
          </div>
        </div>

        <div data-bench-stack="wave7-stack">
          <div class="pd-bench-meta">
            <div><strong>${escapeBenchHtml(WAVE7_STACK_BENCHMARKS.title)}</strong> — ${escapeBenchHtml(WAVE7_STACK_BENCHMARKS.hostInfo)}</div>
            <span class="pd-tag">${escapeBenchHtml(WAVE7_STACK_BENCHMARKS.badge)}</span>
          </div>
          <div class="pd-table-wrap">
            <table class="pd-table">
              <thead>
                <tr>
                  <th>Layer</th>
                  <th>Workload</th>
                  <th>Before</th>
                  <th>After</th>
                  <th>Verified Delta</th>
                </tr>
              </thead>
              <tbody>${stackBenchRowsHtml}</tbody>
            </table>
          </div>
        </div>
      </div>`;
  };

  host.addEventListener("click", (e) => {
    const btn = (e.target as HTMLElement | null)?.closest<HTMLButtonElement>("[data-bench-target]");
    if (!btn) return;
    const next = btn.dataset.benchTarget as BenchTargetId | undefined;
    if (!next || next === activeId) return;
    activeId = next;
    render();
  });

  render();
}
