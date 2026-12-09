// Reproducible Prometheus Studio v2 animated walkthrough GIF generator.
// Records real Atlas UI sessions via Playwright Chromium (WebGL enabled, deterministic
// --scene demo with realistic 3D-perspective simulated FRC 2026 vision camera feeds),
// renders a large 38px high-contrast cursor with crimson tracking halo, impossible-to-miss
// pre-click target spotlight (glowing crimson frame + spotlight dimming scrim + floating
// action chip + dual concentric click ripples), and delegates to compose-studio-gif.py
// for Screen-Studio-style critically-damped dynamic zoom/mouse-follow compositing and
// strict 20 FPS 2-pass ffmpeg GIF encoding into apps/docs/public/media/.
//
// Usage:
//   node apps/docs/scripts/capture-gifs.mjs
//   node apps/docs/scripts/capture-gifs.mjs --only demo-cameras-controls,demo-pipeline-graph --sheets /path/to/sheets
import { execFileSync, spawn } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = dirname(fileURLToPath(import.meta.url));
const docsRoot = resolve(__dirname, "..");
const repoRoot = resolve(docsRoot, "../..");
const desktopRoot = join(repoRoot, "apps/desktop");
const outDir = join(docsRoot, "public/media");
const composerPy = join(__dirname, "compose-studio-gif.py");
mkdirSync(outDir, { recursive: true });

const targetRoot = process.env.CARGO_TARGET_DIR || "/mnt/nvme-wd/agy/target/atlas";
mkdirSync(targetRoot, { recursive: true });

if (!process.env.PLAYWRIGHT_BROWSERS_PATH) {
  const candidates = [
    join(targetRoot, "ms-playwright"),
    join(targetRoot, "lane-ui/ms-playwright"),
  ];
  for (const c of candidates) {
    if (existsSync(c)) {
      process.env.PLAYWRIGHT_BROWSERS_PATH = c;
      break;
    }
  }
}

const require = createRequire(join(desktopRoot, "package.json"));
const { chromium } = require("@playwright/test");

// 1.55x supersampled over 824x450 studio viewport so even 1.50x dynamic zoom stays 1:1 native sharp!
const ATLAS_W = 1276;
const ATLAS_H = 696;
const STUDIO_W = 864;
const STUDIO_H = 518;
const CARD_X = 20;
const CARD_Y = 20;
const CARD_W = 824;
const CARD_H = 478;
const HDR_H = 28;
const DEMO_BOARD_ID = encodeURIComponent("simulated:0123456789abcdef");

function parseArg(flag) {
  const idx = process.argv.indexOf(flag);
  return idx >= 0 && idx + 1 < process.argv.length ? process.argv[idx + 1] : null;
}

const onlyArg = parseArg("--only");
const onlySet = onlyArg
  ? new Set(
      onlyArg
        .split(",")
        .map((s) => s.trim().replace(/\.gif$/, ""))
        .filter(Boolean),
    )
  : null;
const sheetsDir = parseArg("--sheets");
if (sheetsDir) mkdirSync(sheetsDir, { recursive: true });

function findBridgeBin() {
  const candidates = [
    join(targetRoot, "ui-bridge/atlas-ui-bridge"),
    join(targetRoot, "lane-ui/ui-bridge/atlas-ui-bridge"),
    join(targetRoot, "debug/atlas-ui-bridge"),
    join(targetRoot, "lane-ui/debug/atlas-ui-bridge"),
  ];
  for (const p of candidates) {
    if (existsSync(p)) return p;
  }
  throw new Error(`atlas-ui-bridge binary not found under ${targetRoot}.`);
}

async function startBridge(dataDir) {
  const bin = findBridgeBin();
  const distDir = join(desktopRoot, "dist");
  const child = spawn(bin, ["--dist", distDir, "--port", "0", "--data", dataDir, "--scene", "demo"], {
    stdio: ["ignore", "pipe", "pipe"],
  });
  const url = await new Promise((res, rej) => {
    let out = "";
    let err = "";
    const timer = setTimeout(() => rej(new Error(`atlas-ui-bridge timed out:\n${out}\n${err}`)), 20000);
    child.stdout.on("data", (d) => {
      out += d.toString();
      const m = out.match(/http:\/\/127\.0\.0\.1:\d+/);
      if (m) {
        clearTimeout(timer);
        res(m[0]);
      }
    });
    child.stderr.on("data", (d) => {
      err += d.toString();
    });
    child.on("exit", (code) => {
      clearTimeout(timer);
      rej(new Error(`atlas-ui-bridge exited ${code}:\n${out}\n${err}`));
    });
  });
  return {
    url,
    stop: () => {
      try {
        child.kill("SIGTERM");
      } catch {}
    },
  };
}

const STUDIO_BG_HTML = (workflowBadge) => `<!doctype html>
<html>
<head>
<meta charset="utf-8" />
<style>
  * { box-sizing: border-box; margin: 0; padding: 0; }
  html, body {
    width: ${STUDIO_W}px;
    height: ${STUDIO_H}px;
    overflow: hidden;
    background: #090c12;
    font-family: "Inter", "SF Pro Display", -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif;
    -webkit-font-smoothing: antialiased;
  }
  .stage {
    position: relative;
    width: ${STUDIO_W}px;
    height: ${STUDIO_H}px;
    background:
      radial-gradient(ellipse 74% 50% at 50% -4%, rgba(225, 29, 72, 0.30) 0%, rgba(225, 29, 72, 0.08) 40%, transparent 72%),
      radial-gradient(ellipse 95% 88% at 50% 108%, #151c2c 0%, #0d121c 54%, #090c12 100%);
  }
  .stage::before {
    content: "";
    position: absolute;
    inset: 0;
    background-image: radial-gradient(rgba(255, 255, 255, 0.04) 1px, transparent 1px);
    background-size: 20px 20px;
    mask-image: radial-gradient(ellipse 84% 76% at 50% 50%, black 22%, transparent 92%);
  }
  .card {
    position: absolute;
    left: ${CARD_X}px;
    top: ${CARD_Y}px;
    width: ${CARD_W}px;
    height: ${CARD_H}px;
    border-radius: 14px;
    background: #0d1118;
    box-shadow:
      0 24px 58px rgba(0, 0, 0, 0.74),
      0 6px 18px rgba(0, 0, 0, 0.48),
      0 0 40px rgba(225, 29, 72, 0.12);
    overflow: hidden;
  }
  .hdr {
    height: ${HDR_H}px;
    padding: 0 13px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    background: linear-gradient(180deg, #151c29 0%, #0e131d 100%);
    border-bottom: 1px solid rgba(255, 255, 255, 0.09);
  }
  .brand {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: 10.5px;
    font-weight: 700;
    letter-spacing: 0.13em;
    color: #f1f5f9;
    text-transform: uppercase;
  }
  .brand .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: #e11d48;
    box-shadow: 0 0 9px rgba(225, 29, 72, 0.95), 0 0 2px #fda4af inset;
  }
  .brand .sep { color: rgba(148, 163, 184, 0.55); font-weight: 400; }
  .brand .sub { color: #94a3b8; font-weight: 600; }
  .wf-badge {
    font-family: "JetBrains Mono", "Fira Code", ui-monospace, SFMono-Regular, monospace;
    font-size: 9.5px;
    font-weight: 600;
    letter-spacing: 0.08em;
    color: #fecdd3;
    background: rgba(225, 29, 72, 0.15);
    border: 1px solid rgba(225, 29, 72, 0.38);
    border-radius: 999px;
    padding: 2.5px 10px;
    text-transform: uppercase;
  }
</style>
</head>
<body>
  <div class="stage">
    <div class="card">
      <div class="hdr">
        <div class="brand">
          <span class="dot"></span>
          <span>PROMETHEUS</span>
          <span class="sep">·</span>
          <span class="sub">ATLAS</span>
        </div>
        <div class="wf-badge">${workflowBadge}</div>
      </div>
    </div>
  </div>
</body>
</html>`;

const STUDIO_RIM_HTML = `<!doctype html>
<html>
<head>
<meta charset="utf-8" />
<style>
  * { box-sizing: border-box; margin: 0; padding: 0; }
  html, body { width: ${STUDIO_W}px; height: ${STUDIO_H}px; overflow: hidden; background: transparent; }
  svg { display: block; width: ${STUDIO_W}px; height: ${STUDIO_H}px; }
</style>
</head>
<body>
  <svg viewBox="0 0 ${STUDIO_W} ${STUDIO_H}" xmlns="http://www.w3.org/2000/svg">
    <defs>
      <mask id="cut">
        <rect width="${STUDIO_W}" height="${STUDIO_H}" fill="white" />
        <rect x="${CARD_X}" y="${CARD_Y}" width="${CARD_W}" height="${CARD_H}" rx="14" ry="14" fill="black" />
      </mask>
      <linearGradient id="topGlow" x1="0" y1="0" x2="1" y2="0">
        <stop offset="0%" stop-color="#fb7185" stop-opacity="0" />
        <stop offset="50%" stop-color="#fb7185" stop-opacity="0.88" />
        <stop offset="100%" stop-color="#fb7185" stop-opacity="0" />
      </linearGradient>
    </defs>
    <rect x="${CARD_X - 2}" y="${CARD_Y + CARD_H - 18}" width="${CARD_W + 4}" height="22" fill="#0d121c" mask="url(#cut)" />
    <rect x="${CARD_X + 0.5}" y="${CARD_Y + 0.5}" width="${CARD_W - 1}" height="${CARD_H - 1}" rx="14" ry="14" fill="none" stroke="rgba(255,255,255,0.14)" stroke-width="1" />
    <rect x="${CARD_X + 110}" y="${CARD_Y}" width="${CARD_W - 220}" height="1.5" fill="url(#topGlow)" />
  </svg>
</body>
</html>`;

const STUDIO_PILL_HTML = (stepNum, stepText) => `<!doctype html>
<html>
<head>
<meta charset="utf-8" />
<style>
  * { box-sizing: border-box; margin: 0; padding: 0; }
  html, body {
    width: ${STUDIO_W}px;
    height: ${STUDIO_H}px;
    overflow: hidden;
    background: transparent;
    font-family: "Inter", "SF Pro Display", -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif;
    -webkit-font-smoothing: antialiased;
  }
  .pill-wrap {
    position: absolute;
    left: 0;
    right: 0;
    bottom: ${CARD_Y + 13}px;
    display: flex;
    justify-content: center;
  }
  .step-pill {
    display: inline-flex;
    align-items: center;
    gap: 9px;
    padding: 5.5px 15px 5.5px 9px;
    border-radius: 999px;
    background: rgba(9, 12, 18, 0.90);
    border: 1px solid rgba(255, 255, 255, 0.18);
    box-shadow:
      0 10px 28px rgba(0, 0, 0, 0.72),
      0 0 0 1px rgba(225, 29, 72, 0.28),
      0 1px 0 rgba(255, 255, 255, 0.14) inset;
    white-space: nowrap;
  }
  .step-num {
    font-family: "JetBrains Mono", "Fira Code", ui-monospace, SFMono-Regular, monospace;
    font-size: 10.5px;
    font-weight: 700;
    color: #ffffff;
    background: linear-gradient(135deg, #e11d48 0%, #be123c 100%);
    border-radius: 999px;
    padding: 2px 8px;
    letter-spacing: 0.04em;
    box-shadow: 0 0 10px rgba(225, 29, 72, 0.58);
  }
  .step-text {
    font-size: 12px;
    font-weight: 600;
    color: #f8fafc;
    letter-spacing: -0.01em;
  }
</style>
</head>
<body>
  <div class="pill-wrap">
    <div class="step-pill">
      <span class="step-num">${stepNum}</span>
      <span class="step-text">${stepText}</span>
    </div>
  </div>
</body>
</html>`;

// ---------------------------------------------------------------------------
// Realistic 3D-Perspective Simulated FRC 2026 Vision Feeds
// ---------------------------------------------------------------------------
async function installSimulatedVisionFeed(page, mode) {
  await page.evaluate((simMode) => {
    window.__pdSimMode = simMode;
    window.__pdSimState = {
      depthView: "overlay", // "overlay" | "cloud" | "split"
      orbitYaw: -0.58,
      orbitPitch: 0.36,
      capturedCount: 0,
      coveredZones: new Set(),
    };
    if (window.__pdSimLoopInstalled) return;
    window.__pdSimLoopInstalled = true;

    // Deterministic 6x6 Tag36h11-style high-contrast bit patterns for IDs 14, 18, 24
    const TAG_BITS = {
      14: [
        [1, 0, 1, 1, 0, 1],
        [0, 1, 1, 0, 1, 0],
        [1, 1, 0, 1, 0, 1],
        [0, 0, 1, 1, 1, 0],
        [1, 0, 0, 1, 0, 1],
        [1, 1, 0, 0, 1, 1],
      ],
      18: [
        [1, 1, 0, 1, 0, 0],
        [0, 1, 0, 1, 1, 1],
        [1, 0, 1, 0, 1, 0],
        [1, 1, 1, 0, 0, 1],
        [0, 1, 0, 1, 1, 0],
        [1, 0, 1, 1, 0, 1],
      ],
      24: [
        [0, 1, 1, 0, 1, 1],
        [1, 0, 1, 1, 0, 0],
        [0, 1, 0, 1, 1, 1],
        [1, 1, 0, 0, 1, 0],
        [0, 0, 1, 1, 0, 1],
        [1, 1, 1, 0, 1, 0],
      ],
    };

    function turboColor(t) {
      const x = Math.max(0, Math.min(1, t));
      const r = Math.round(255 * Math.max(0, Math.min(1, 0.1357 + x * (4.615 + x * (-42.66 + x * (132.13 + x * (-152.94 + x * 59.28)))))));
      const g = Math.round(255 * Math.max(0, Math.min(1, 0.0914 + x * (2.194 + x * (4.842 + x * (-14.185 + x * (4.277 + x * 2.829)))))));
      const b = Math.round(255 * Math.max(0, Math.min(1, 0.1066 + x * (12.641 + x * (-60.582 + x * (110.362 + x * (-89.903 + x * 27.348)))))));
      return [r, g, b];
    }

    // 3D perspective projector (camera at (camX, camY, camZ) looking slightly forward/down)
    function makeProj(w, h, camX, camY, camZ, yaw, pitch, fov = 1.05) {
      const f = (h * 0.5) / Math.tan(fov * 0.5);
      const cy = Math.cos(yaw), sy = Math.sin(yaw);
      const cp = Math.cos(pitch), sp = Math.sin(pitch);
      return (wx, wy, wz) => {
        const dx = wx - camX;
        const dy = wy - camY;
        const dz = wz - camZ;
        // Rotate yaw around Y, pitch around X
        const rx = dx * cy + dz * sy;
        const rz0 = -dx * sy + dz * cy;
        const ry = dy * cp - rz0 * sp;
        const rz = dy * sp + rz0 * cp;
        if (rz <= 0.15) return null;
        return {
          x: w * 0.5 + (rx / rz) * f,
          y: h * 0.5 - (ry / rz) * f,
          z: rz,
          scale: f / rz,
        };
      };
    }

    function drawQuad3D(ctx, proj, pts3, fill, stroke, lineW = 1) {
      const ps = pts3.map((p) => proj(p[0], p[1], p[2]));
      if (ps.some((p) => !p)) return null;
      ctx.beginPath();
      ctx.moveTo(ps[0].x, ps[0].y);
      for (let i = 1; i < ps.length; i++) ctx.lineTo(ps[i].x, ps[i].y);
      ctx.closePath();
      if (fill) {
        ctx.fillStyle = fill;
        ctx.fill();
      }
      if (stroke) {
        ctx.strokeStyle = stroke;
        ctx.lineWidth = lineW;
        ctx.stroke();
      }
      return ps;
    }

    function bilerp(quad, u, v) {
      const x =
        (1 - u) * (1 - v) * quad[0].x +
        u * (1 - v) * quad[1].x +
        u * v * quad[2].x +
        (1 - u) * v * quad[3].x;
      const y =
        (1 - u) * (1 - v) * quad[0].y +
        u * (1 - v) * quad[1].y +
        u * v * quad[2].y +
        (1 - u) * v * quad[3].y;
      return { x, y };
    }

    function drawAprilTag3D(ctx, proj, cx, cy, cz, size, faceYaw, id, showOverlay) {
      const hs = size * 0.5;
      const c = Math.cos(faceYaw), s = Math.sin(faceYaw);
      const pt = (lx, ly, lz = 0) => [cx + lx * c + lz * s, cy + ly, cz - lx * s + lz * c];

      // Outer white quiet border
      const outer = drawQuad3D(ctx, proj, [pt(-hs * 1.18, hs * 1.18), pt(hs * 1.18, hs * 1.18), pt(hs * 1.18, -hs * 1.18), pt(-hs * 1.18, -hs * 1.18)], "#f1f5f9", "#94a3b8", 1);
      if (!outer) return;
      // Black tag border
      const inner = drawQuad3D(ctx, proj, [pt(-hs, hs), pt(hs, hs), pt(hs, -hs), pt(-hs, -hs)], "#090b10", null);
      if (!inner) return;
      // 6x6 Tag36h11 payload bits
      const bits = TAG_BITS[id] || TAG_BITS[14];
      for (let r = 0; r < 6; r++) {
        for (let col = 0; col < 6; col++) {
          if (bits[r][col]) {
            const u0 = (col + 1) / 8, u1 = (col + 2) / 8;
            const v0 = (r + 1) / 8, v1 = (r + 2) / 8;
            const q = [bilerp(inner, u0, v0), bilerp(inner, u1, v0), bilerp(inner, u1, v1), bilerp(inner, u0, v1)];
            ctx.beginPath();
            ctx.moveTo(q[0].x, q[0].y);
            ctx.lineTo(q[1].x, q[1].y);
            ctx.lineTo(q[2].x, q[2].y);
            ctx.lineTo(q[3].x, q[3].y);
            ctx.closePath();
            ctx.fillStyle = "#f8fafc";
            ctx.fill();
          }
        }
      }

      if (showOverlay) {
        // Emerald detection quad + glowing corners
        ctx.save();
        ctx.strokeStyle = "#10b981";
        ctx.lineWidth = 2.4;
        ctx.shadowColor = "rgba(16, 185, 129, 0.75)";
        ctx.shadowBlur = 8;
        ctx.beginPath();
        ctx.moveTo(inner[0].x, inner[0].y);
        for (let i = 1; i < 4; i++) ctx.lineTo(inner[i].x, inner[i].y);
        ctx.closePath();
        ctx.stroke();
        ctx.shadowBlur = 0;

        for (const p of inner) {
          ctx.fillStyle = "#34d399";
          ctx.beginPath();
          ctx.arc(p.x, p.y, 3.2, 0, Math.PI * 2);
          ctx.fill();
        }

        // 3D RGB pose axes projecting out from tag center
        const o = proj(...pt(0, 0, 0));
        const ax = proj(...pt(size * 0.72, 0, 0));
        const ay = proj(...pt(0, size * 0.72, 0));
        const az = proj(...pt(0, 0, -size * 0.78));
        if (o && ax && ay && az) {
          const drawAxis = (dst, col) => {
            ctx.strokeStyle = col;
            ctx.lineWidth = 2.6;
            ctx.beginPath();
            ctx.moveTo(o.x, o.y);
            ctx.lineTo(dst.x, dst.y);
            ctx.stroke();
          };
          drawAxis(ax, "#ef4444");
          drawAxis(ay, "#22c55e");
          drawAxis(az, "#3b82f6");
        }

        // Crisp Tag ID + metric range pill
        const dist = o ? o.z.toFixed(2) : "2.10";
        const label = `ID ${id} · ${dist}m`;
        ctx.font = '700 11px "JetBrains Mono", ui-monospace, monospace';
        const tw = ctx.measureText(label).width;
        const bx = inner[0].x - 2;
        const by = inner[0].y - 22;
        ctx.fillStyle = "rgba(9, 14, 22, 0.88)";
        ctx.strokeStyle = "#10b981";
        ctx.lineWidth = 1.2;
        ctx.beginPath();
        ctx.roundRect(bx, by, tw + 12, 18, 4);
        ctx.fill();
        ctx.stroke();
        ctx.fillStyle = "#a7f3d0";
        ctx.fillText(label, bx + 6, by + 12.5);
        ctx.restore();
      }
    }

    function drawArenaBackdrop(ctx, w, h, proj, t) {
      // Arena upper hall & stadium lights
      const sky = ctx.createLinearGradient(0, 0, 0, h * 0.56);
      sky.addColorStop(0, "#0b1019");
      sky.addColorStop(0.65, "#151d2d");
      sky.addColorStop(1, "#1e293b");
      ctx.fillStyle = sky;
      ctx.fillRect(0, 0, w, h);

      // Overhead stadium light fixtures (subtle warm-white bloom)
      for (const lx of [-2.4, 0.0, 2.4]) {
        const lp = proj(lx, 3.1, 7.2);
        if (lp) {
          const g = ctx.createRadialGradient(lp.x, lp.y, 2, lp.x, lp.y, 75);
          g.addColorStop(0, "rgba(226, 232, 240, 0.45)");
          g.addColorStop(0.35, "rgba(148, 163, 184, 0.12)");
          g.addColorStop(1, "rgba(15, 23, 42, 0)");
          ctx.fillStyle = g;
          ctx.fillRect(lp.x - 80, lp.y - 80, 160, 160);
        }
      }

      // Competition charcoal carpet floor (y = 0)
      drawQuad3D(ctx, proj, [[-5.5, 0, 0.3], [5.5, 0, 0.3], [5.5, 0, 9.5], [-5.5, 0, 9.5]], "#242933", null);

      // Subtle carpet fiber sheen & metric grid lines
      ctx.strokeStyle = "rgba(148, 163, 184, 0.14)";
      ctx.lineWidth = 1;
      for (let z = 1; z <= 8; z += 0.8) {
        const a = proj(-4.5, 0, z), b = proj(4.5, 0, z);
        if (a && b) {
          ctx.beginPath(); ctx.moveTo(a.x, a.y); ctx.lineTo(b.x, b.y); ctx.stroke();
        }
      }
      for (let x = -4; x <= 4; x += 0.8) {
        const a = proj(x, 0, 0.4), b = proj(x, 0, 8.5);
        if (a && b) {
          ctx.beginPath(); ctx.moveTo(a.x, a.y); ctx.lineTo(b.x, b.y); ctx.stroke();
        }
      }

      // Crisp FRC Blue Alliance starting & reef zone tape lines
      drawQuad3D(ctx, proj, [[-3.8, 0.002, 1.85], [3.8, 0.002, 1.85], [3.8, 0.002, 1.92], [-3.8, 0.002, 1.92]], "rgba(59, 130, 246, 0.72)", null);
      drawQuad3D(ctx, proj, [[-3.8, 0.002, 3.65], [3.8, 0.002, 3.65], [3.8, 0.002, 3.71], [-3.8, 0.002, 3.71]], "rgba(241, 245, 249, 0.65)", null);

      // Far Blue Alliance Driver Station Wall + polycarbonate plexiglass + red/blue stanchions
      drawQuad3D(ctx, proj, [[-5.2, 0, 6.2], [5.2, 0, 6.2], [5.2, 1.15, 6.2], [-5.2, 1.15, 6.2]], "#1d3557", "#3b82f6", 1.5);
      drawQuad3D(ctx, proj, [[-5.2, 1.15, 6.2], [5.2, 1.15, 6.2], [5.2, 2.25, 6.2], [-5.2, 2.25, 6.2]], "rgba(148, 163, 184, 0.12)", "rgba(203, 213, 225, 0.28)", 1);
      for (const sx of [-3.4, -1.7, 0, 1.7, 3.4]) {
        drawQuad3D(ctx, proj, [[sx - 0.04, 0, 6.18], [sx + 0.04, 0, 6.18], [sx + 0.04, 2.25, 6.18], [sx - 0.04, 2.25, 6.18]], "#334155", null);
      }

      // 2026 FRC Hexagonal Reef / Scoring Tower (center-left & center-right angled faces)
      // Base plinth
      drawQuad3D(ctx, proj, [[-0.78, 0, 2.75], [0.78, 0, 2.75], [0.78, 0.72, 2.75], [-0.78, 0.72, 2.75]], "#253042", "#475569", 1.5);
      drawQuad3D(ctx, proj, [[-1.32, 0, 3.35], [-0.78, 0, 2.75], [-0.78, 0.72, 2.75], [-1.32, 0.72, 3.35]], "#1c2534", "#334155", 1.2);
      drawQuad3D(ctx, proj, [[0.78, 0, 2.75], [1.32, 0, 3.35], [1.32, 0.72, 3.35], [0.78, 0.72, 2.75]], "#1c2534", "#334155", 1.2);
      // Reef top deck + magenta/purple & coral scoring branches
      drawQuad3D(ctx, proj, [[-0.78, 0.72, 2.75], [0.78, 0.72, 2.75], [1.32, 0.72, 3.35], [-1.32, 0.72, 3.35]], "#334155", "#64748b", 1);
      // Center vertical reef column (authentic brushed dark-slate polycarbonate & aluminum coral branches)
      drawQuad3D(ctx, proj, [[-0.24, 0.72, 3.15], [0.24, 0.72, 3.15], [0.24, 1.88, 3.15], [-0.24, 1.88, 3.15]], "#2b3648", "#64748b", 1.5);
      drawQuad3D(ctx, proj, [[-0.08, 0.78, 3.13], [0.08, 0.78, 3.13], [0.08, 1.82, 3.13], [-0.08, 1.82, 3.13]], "#1e293b", "#475569", 1.0);
      for (const bx of [-0.46, 0.46]) {
        const p0 = proj(bx * 0.48, 1.12, 3.1);
        const p1 = proj(bx, 1.56, 2.94);
        const p2 = proj(bx * 0.52, 1.48, 3.1);
        const p3 = proj(bx * 0.92, 1.84, 2.96);
        if (p0 && p1) {
          ctx.strokeStyle = "#cbd5e1";
          ctx.lineWidth = 4.5;
          ctx.lineCap = "round";
          ctx.beginPath(); ctx.moveTo(p0.x, p0.y); ctx.lineTo(p1.x, p1.y); ctx.stroke();
        }
        if (p2 && p3) {
          ctx.strokeStyle = "#94a3b8";
          ctx.lineWidth = 4;
          ctx.lineCap = "round";
          ctx.beginPath(); ctx.moveTo(p2.x, p2.y); ctx.lineTo(p3.x, p3.y); ctx.stroke();
        }
      }
      // Subtle blue alliance LED accent strip along reef base
      drawQuad3D(ctx, proj, [[-0.76, 0.67, 2.74], [0.76, 0.67, 2.74], [0.76, 0.71, 2.74], [-0.76, 0.71, 2.74]], "#3b82f6", null);

      // Subtle optical camera vignette
      const vig = ctx.createRadialGradient(w * 0.5, h * 0.5, h * 0.35, w * 0.5, h * 0.5, w * 0.72);
      vig.addColorStop(0, "rgba(0,0,0,0)");
      vig.addColorStop(1, "rgba(4, 7, 13, 0.42)");
      ctx.fillStyle = vig;
      ctx.fillRect(0, 0, w, h);
    }

    function renderAprilTagFrame(ctx, w, h, t, showOverlay) {
      const camX = Math.sin(t * 0.75) * 0.42;
      const camZ = 0.25 + Math.sin(t * 0.48) * 0.18;
      const yaw = -camX * 0.14;
      const proj = makeProj(w, h, camX, 0.62, camZ, yaw, -0.04, 0.98);
      drawArenaBackdrop(ctx, w, h, proj, t);

      // 3 sharp FRC AprilTags on Reef & Alliance wall
      drawAprilTag3D(ctx, proj, 0.0, 0.42, 2.72, 0.22, 0.0, 14, showOverlay);
      drawAprilTag3D(ctx, proj, -1.04, 0.42, 3.04, 0.22, -0.74, 18, showOverlay);
      drawAprilTag3D(ctx, proj, 1.45, 0.85, 5.95, 0.34, 0.0, 24, showOverlay);

      // Crisp corner camera metadata watermark
      ctx.font = '600 10.5px "JetBrains Mono", ui-monospace, monospace';
      ctx.fillStyle = "rgba(15, 23, 42, 0.78)";
      ctx.beginPath(); ctx.roundRect(10, 10, 224, 22, 5); ctx.fill();
      ctx.fillStyle = "#34d399";
      ctx.beginPath(); ctx.arc(21, 21, 3.5, 0, Math.PI * 2); ctx.fill();
      ctx.fillStyle = "#e2e8f0";
      ctx.fillText("raze-front · 1280×800 · 120 FPS", 31, 24.5);
    }

    function drawDetectionBox(ctx, x, y, bw, bh, label, color) {
      ctx.save();
      ctx.strokeStyle = color;
      ctx.lineWidth = 2.2;
      ctx.fillStyle = color.replace("1)", "0.10)");
      ctx.beginPath();
      ctx.roundRect(x, y, bw, bh, 5);
      ctx.fill();
      ctx.stroke();

      // Corner accent ticks
      const k = Math.min(12, bw * 0.25, bh * 0.25);
      ctx.lineWidth = 3.2;
      ctx.beginPath();
      ctx.moveTo(x, y + k); ctx.lineTo(x, y); ctx.lineTo(x + k, y);
      ctx.moveTo(x + bw - k, y); ctx.lineTo(x + bw, y); ctx.lineTo(x + bw, y + k);
      ctx.moveTo(x, y + bh - k); ctx.lineTo(x, y + bh); ctx.lineTo(x + k, y + bh);
      ctx.moveTo(x + bw - k, y + bh); ctx.lineTo(x + bw, y + bh); ctx.lineTo(x + bw, y + bh - k);
      ctx.stroke();

      // Confidence badge pill
      ctx.font = '700 11px "JetBrains Mono", ui-monospace, monospace';
      const tw = ctx.measureText(label).width;
      const py = Math.max(4, y - 21);
      ctx.fillStyle = "rgba(9, 12, 18, 0.90)";
      ctx.beginPath();
      ctx.roundRect(x, py, tw + 12, 19, 4);
      ctx.fill();
      ctx.lineWidth = 1.2;
      ctx.stroke();
      ctx.fillStyle = "#ffffff";
      ctx.fillText(label, x + 6, py + 13);
      ctx.restore();
    }

    function renderAiModelsFrame(ctx, w, h, t, showOverlay) {
      const camX = Math.sin(t * 0.6) * 0.24;
      const proj = makeProj(w, h, camX, 0.74, 0.1, -camX * 0.1, -0.14, 1.0);
      drawArenaBackdrop(ctx, w, h, proj, t);

      // 1. Opposing Blue-Bumper Swerve Robot gliding smoothly across mid-field
      const rx = 0.72 + Math.sin(t * 0.9) * 0.36;
      const rz = 3.65 + Math.cos(t * 0.7) * 0.22;
      drawQuad3D(ctx, proj, [[rx - 0.36, 0.04, rz - 0.36], [rx + 0.36, 0.04, rz - 0.36], [rx + 0.36, 0.22, rz - 0.36], [rx - 0.36, 0.22, rz - 0.36]], "#2563eb", "#60a5fa", 1.5);
      drawQuad3D(ctx, proj, [[rx - 0.36, 0.22, rz - 0.36], [rx + 0.36, 0.22, rz - 0.36], [rx + 0.36, 0.22, rz + 0.36], [rx - 0.36, 0.22, rz + 0.36]], "#1e40af", "#3b82f6", 1);
      drawQuad3D(ctx, proj, [[rx - 0.24, 0.22, rz - 0.2], [rx + 0.24, 0.22, rz - 0.2], [rx + 0.24, 0.62, rz - 0.2], [rx - 0.24, 0.62, rz - 0.2]], "#334155", "#94a3b8", 1.2);
      const rTL = proj(rx - 0.4, 0.66, rz - 0.36);
      const rBR = proj(rx + 0.4, 0.02, rz - 0.36);

      // 2. Teal Algae Sphere rolling gently on left carpet
      const ax = -0.68 + Math.sin(t * 1.1) * 0.18;
      const az = 2.15 + Math.cos(t * 0.8) * 0.12;
      const ap = proj(ax, 0.20, az);
      if (ap) {
        const rad = Math.max(12, 0.20 * ap.scale);
        // Shadow
        ctx.fillStyle = "rgba(0,0,0,0.45)";
        ctx.beginPath(); ctx.ellipse(ap.x, ap.y + rad * 0.85, rad * 0.95, rad * 0.28, 0, 0, Math.PI * 2); ctx.fill();
        // 3D shaded sphere
        const sg = ctx.createRadialGradient(ap.x - rad * 0.32, ap.y - rad * 0.32, rad * 0.12, ap.x, ap.y, rad);
        sg.addColorStop(0, "#99f6e4");
        sg.addColorStop(0.45, "#14b8a6");
        sg.addColorStop(1, "#0f766e");
        ctx.fillStyle = sg;
        ctx.beginPath(); ctx.arc(ap.x, ap.y, rad, 0, Math.PI * 2); ctx.fill();
        if (showOverlay) {
          drawDetectionBox(ctx, ap.x - rad - 5, ap.y - rad - 5, rad * 2 + 10, rad * 2 + 10, "algae 94%", "rgba(20, 184, 166, 1)");
        }
      }

      // 3. Bright Orange Coral / Note game piece in foreground center-right
      const cx = 0.18 + Math.cos(t * 1.0) * 0.16;
      const cz = 1.65 + Math.sin(t * 0.9) * 0.10;
      const cp = proj(cx, 0.09, cz);
      if (cp) {
        const rw = Math.max(22, 0.22 * cp.scale);
        const rh = Math.max(11, 0.095 * cp.scale);
        ctx.fillStyle = "rgba(0,0,0,0.45)";
        ctx.beginPath(); ctx.ellipse(cp.x, cp.y + rh * 0.8, rw * 1.05, rh * 0.45, 0, 0, Math.PI * 2); ctx.fill();
        const cg = ctx.createLinearGradient(cp.x, cp.y - rh, cp.x, cp.y + rh);
        cg.addColorStop(0, "#fdba74");
        cg.addColorStop(0.42, "#f97316");
        cg.addColorStop(1, "#c2410c");
        ctx.fillStyle = cg;
        ctx.beginPath(); ctx.roundRect(cp.x - rw, cp.y - rh, rw * 2, rh * 2, rh); ctx.fill();
        ctx.strokeStyle = "#fed7aa";
        ctx.lineWidth = 1.2;
        ctx.stroke();
        if (showOverlay) {
          drawDetectionBox(ctx, cp.x - rw - 6, cp.y - rh - 6, rw * 2 + 12, rh * 2 + 12, "coral 96%", "rgba(249, 115, 22, 1)");
        }
      }

      if (showOverlay && rTL && rBR) {
        drawDetectionBox(ctx, rTL.x, rTL.y, Math.max(40, rBR.x - rTL.x), Math.max(40, rBR.y - rTL.y), "robot 92%", "rgba(59, 130, 246, 1)");
      }

      // Crisp live AI stage metrics strip in top-left
      ctx.font = '600 10.5px "JetBrains Mono", ui-monospace, monospace';
      ctx.fillStyle = "rgba(9, 12, 18, 0.84)";
      ctx.beginPath(); ctx.roundRect(10, 10, 342, 22, 5); ctx.fill();
      ctx.fillStyle = "#10b981";
      ctx.beginPath(); ctx.arc(21, 21, 3.5, 0, Math.PI * 2); ctx.fill();
      ctx.fillStyle = "#e2e8f0";
      ctx.fillText("YOLOv8n INT8 · NEON · H2D 0.2ms · Invoke 4.1ms · 120 FPS", 31, 24.5);
    }

    // Precompute clean FRC 2026 stereo 3D point cloud (Reef + Swerve Robot + Game Pieces)
    const FRC_CLOUD = (() => {
      const pts = [];
      // Floor grid points (light sparse carpet)
      for (let x = -2.2; x <= 2.2; x += 0.14) {
        for (let z = 0.8; z <= 4.4; z += 0.14) {
          pts.push([x, 0.0, z]);
        }
      }
      // FRC 2026 Hexagonal Reef base + center scoring tower (dense points)
      for (let x = -0.75; x <= 0.75; x += 0.045) {
        for (let y = 0.04; y <= 0.74; y += 0.045) {
          pts.push([x, y, 2.55]);
        }
      }
      for (let k = 0; k <= 14; k++) {
        const u = k / 14;
        for (let y = 0.04; y <= 0.74; y += 0.05) {
          pts.push([-0.75 - u * 0.52, y, 2.55 + u * 0.62]);
          pts.push([0.75 + u * 0.52, y, 2.55 + u * 0.62]);
        }
      }
      // Reef central tower & coral branches
      for (let x = -0.22; x <= 0.22; x += 0.04) {
        for (let y = 0.74; y <= 1.78; y += 0.045) {
          pts.push([x, y, 2.95]);
          pts.push([x, y, 3.22]);
        }
      }
      // Opposing Swerve Robot at right-foreground
      for (let x = 0.68; x <= 1.38; x += 0.045) {
        for (let y = 0.05; y <= 0.25; y += 0.045) {
          pts.push([x, y, 1.55]);
        }
        for (let z = 1.55; z <= 2.22; z += 0.05) {
          pts.push([x, 0.25, z]);
        }
      }
      for (let x = 0.80; x <= 1.26; x += 0.05) {
        for (let y = 0.26; y <= 0.66; y += 0.05) {
          pts.push([x, y, 1.72]);
        }
      }
      // Foreground Coral & Algae game pieces
      for (let a = 0; a < Math.PI * 2; a += 0.28) {
        for (let b = -1.2; b <= 1.2; b += 0.3) {
          const r = 0.18;
          pts.push([-0.68 + r * Math.cos(b) * Math.cos(a), 0.18 + r * Math.sin(b), 1.42 + r * Math.cos(b) * Math.sin(a)]);
        }
      }
      for (let lx = -0.22; lx <= 0.22; lx += 0.04) {
        for (let a = 0; a < Math.PI * 2; a += 0.45) {
          pts.push([0.06 + lx, 0.09 + 0.085 * Math.sin(a), 1.18 + 0.085 * Math.cos(a)]);
        }
      }
      return pts;
    })();

    function renderDepth3DCanvas(ctx, w, h, t) {
      const st = window.__pdSimState;
      if (st.depthView === "overlay") {
        // Real-looking FRC arena camera view + smooth Turbo metric depth heatmap overlay!
        const proj = makeProj(w, h, Math.sin(t * 0.5) * 0.18, 0.66, 0.1, 0, -0.08, 1.0);
        drawArenaBackdrop(ctx, w, h, proj, t);
        // Project depth points with soft Turbo translucent depth blobs over scene
        ctx.save();
        ctx.globalAlpha = 0.56;
        for (const [px, py, pz] of FRC_CLOUD) {
          const p = proj(px, py, pz);
          if (!p) continue;
          const norm = 1.0 - Math.max(0, Math.min(1, (pz - 0.7) / 3.8));
          const [r, g, b] = turboColor(norm);
          const sz = Math.max(3, Math.min(14, 18 / p.z));
          ctx.fillStyle = `rgb(${r},${g},${b})`;
          ctx.fillRect(p.x - sz * 0.5, p.y - sz * 0.5, sz, sz);
        }
        ctx.restore();
      } else {
        // Crisp dark 3D studio point cloud with orbitable camera & metric range rings!
        const bg = ctx.createRadialGradient(w * 0.5, h * 0.45, 20, w * 0.5, h * 0.5, w * 0.72);
        bg.addColorStop(0, "#121824");
        bg.addColorStop(1, "#080b11");
        ctx.fillStyle = bg;
        ctx.fillRect(0, 0, w, h);

        const yaw = st.orbitYaw + Math.sin(t * 0.35) * 0.05;
        const pitch = st.orbitPitch;
        const dist = 3.9;
        const cx = 0.05, cy = 0.48, cz = 2.15;
        const camX = cx + dist * Math.sin(yaw) * Math.cos(pitch);
        const camY = cy + dist * Math.sin(pitch) + 0.55;
        const camZ = cz - dist * Math.cos(yaw) * Math.cos(pitch);

        // Look-at orthonormal basis
        const fx = cx - camX, fy = cy - camY, fz = cz - camZ;
        const fl = Math.hypot(fx, fy, fz);
        const zx = fx / fl, zy = fy / fl, zz = fz / fl;
        const rx0 = -zz, rz0 = zx;
        const rl = Math.hypot(rx0, rz0) || 1;
        const xx = rx0 / rl, xy = 0, xz = rz0 / rl;
        const yx = zy * xz - zz * xy;
        const yy = zz * xx - zx * xz;
        const yz = zx * xy - zy * xx;
        const flen = h * 0.92;

        const proj3 = (wx, wy, wz) => {
          const dx = wx - camX, dy = wy - camY, dz = wz - camZ;
          const pz = dx * zx + dy * zy + dz * zz;
          if (pz <= 0.15) return null;
          const px = dx * xx + dy * xy + dz * xz;
          const py = dx * yx + dy * yy + dz * yz;
          return { x: w * 0.5 + (px / pz) * flen, y: h * 0.5 - (py / pz) * flen, z: pz };
        };

        // Concentric metric range rings (1m, 2m, 3m, 4m)
        ctx.strokeStyle = "rgba(148, 163, 184, 0.16)";
        ctx.lineWidth = 1;
        for (const rad of [1, 2, 3, 4]) {
          ctx.beginPath();
          let started = false;
          for (let a = -1.25; a <= 1.25; a += 0.08) {
            const p = proj3(rad * Math.sin(a), 0, rad * Math.cos(a));
            if (p) {
              if (!started) { ctx.moveTo(p.x, p.y); started = true; }
              else ctx.lineTo(p.x, p.y);
            }
          }
          ctx.stroke();
        }
        // Camera frustum wireframe at origin
        const camO = proj3(0, 0.35, 0.15);
        const fCorners = [[-0.55, 0.72, 1.0], [0.55, 0.72, 1.0], [0.55, 0.02, 1.0], [-0.55, 0.02, 1.0]].map((c) => proj3(...c));
        if (camO && fCorners.every(Boolean)) {
          ctx.strokeStyle = "rgba(251, 113, 133, 0.72)";
          ctx.lineWidth = 1.5;
          for (const fc of fCorners) {
            ctx.beginPath(); ctx.moveTo(camO.x, camO.y); ctx.lineTo(fc.x, fc.y); ctx.stroke();
          }
          ctx.beginPath();
          ctx.moveTo(fCorners[0].x, fCorners[0].y);
          for (let i = 1; i < 4; i++) ctx.lineTo(fCorners[i].x, fCorners[i].y);
          ctx.closePath(); ctx.stroke();
        }

        // Depth-sorted Turbo point cloud
        for (const [wx, wy, wz] of FRC_CLOUD) {
          const p = proj3(wx, wy, wz);
          if (!p) continue;
          const norm = 1.0 - Math.max(0, Math.min(1, (wz - 0.7) / 3.8));
          const [r, g, b] = turboColor(norm);
          const ptSz = Math.max(2.0, Math.min(4.2, 8.2 / p.z));
          ctx.fillStyle = `rgb(${r},${g},${b})`;
          ctx.fillRect(p.x - ptSz * 0.5, p.y - ptSz * 0.5, ptSz, ptSz);
        }
      }

      // Crisp HUD & Turbo color legend
      ctx.font = '600 10.5px "JetBrains Mono", ui-monospace, monospace';
      ctx.fillStyle = "rgba(9, 12, 18, 0.84)";
      ctx.beginPath(); ctx.roundRect(10, 10, 298, 22, 5); ctx.fill();
      ctx.fillStyle = "#10b981";
      ctx.beginPath(); ctx.arc(21, 21, 3.5, 0, Math.PI * 2); ctx.fill();
      ctx.fillStyle = "#e2e8f0";
      ctx.fillText(
        st.depthView === "overlay"
          ? "STEREO DEPTH OVERLAY · 30,000 pts · TURBO"
          : "3D STEREO POINT CLOUD · 30,000 pts · 0.2–6.0 m",
        31,
        24.5,
      );
      // Legend bar bottom-right
      const lx = w - 186, ly = h - 26;
      ctx.fillStyle = "rgba(9, 12, 18, 0.84)";
      ctx.beginPath(); ctx.roundRect(lx - 6, ly - 5, 182, 20, 4); ctx.fill();
      const lg = ctx.createLinearGradient(lx + 34, 0, lx + 128, 0);
      lg.addColorStop(0, "#e11d48");
      lg.addColorStop(0.35, "#f59e0b");
      lg.addColorStop(0.65, "#10b981");
      lg.addColorStop(1, "#2563eb");
      ctx.fillStyle = lg;
      ctx.fillRect(lx + 34, ly + 1, 94, 7);
      ctx.fillStyle = "#cbd5e1";
      ctx.font = '600 9.5px "JetBrains Mono", ui-monospace, monospace';
      ctx.fillText("0.2m", lx + 2, ly + 8.5);
      ctx.fillText("6.0m", lx + 134, ly + 8.5);
    }

    function renderCharucoFrame(ctx, w, h, t) {
      // Clean well-lit pit bench backdrop
      const bg = ctx.createRadialGradient(w * 0.5, h * 0.42, 40, w * 0.5, h * 0.5, w * 0.72);
      bg.addColorStop(0, "#242c3b");
      bg.addColorStop(0.65, "#161b26");
      bg.addColorStop(1, "#0d1118");
      ctx.fillStyle = bg;
      ctx.fillRect(0, 0, w, h);

      // Subtle calibration 3x3 coverage zone guide overlay
      const st = window.__pdSimState;
      const cw = w / 3, ch = h / 3;
      for (let zr = 0; zr < 3; zr++) {
        for (let zc = 0; zc < 3; zc++) {
          const idx = zr * 3 + zc;
          const lit = st.coveredZones.has(idx);
          ctx.fillStyle = lit ? "rgba(16, 185, 129, 0.10)" : "rgba(148, 163, 184, 0.02)";
          ctx.fillRect(zc * cw + 2, zr * ch + 2, cw - 4, ch - 4);
          ctx.strokeStyle = lit ? "rgba(52, 211, 153, 0.40)" : "rgba(148, 163, 184, 0.14)";
          ctx.lineWidth = 1;
          ctx.strokeRect(zc * cw + 2, zr * ch + 2, cw - 4, ch - 4);
        }
      }

      // Smoothly animate 3D-tilted ChArUco 9x6 calibration plate across distinct FOV poses
      const phase = t * 0.65;
      const bx = Math.sin(phase) * 0.48;
      const by = 0.08 + Math.cos(phase * 1.15) * 0.24;
      const bz = 1.55 + Math.sin(phase * 0.7) * 0.14;
      const yaw = Math.sin(phase) * 0.44;
      const pitch = Math.cos(phase * 1.1) * 0.36;

      // Mark active coverage zone automatically as board glides
      const zoneC = bx < -0.18 ? 0 : bx > 0.18 ? 2 : 1;
      const zoneR = by > 0.16 ? 0 : by < -0.02 ? 2 : 1;
      st.coveredZones.add(zoneR * 3 + zoneC);
      st.coveredZones.add(4); // center

      const proj = makeProj(w, h, 0, 0.08, 0, 0, 0, 0.95);
      const cy = Math.cos(yaw), sy = Math.sin(yaw);
      const cp = Math.cos(pitch), sp = Math.sin(pitch);
      const bPt = (lx, ly) => {
        const y1 = ly * cp;
        const z1 = ly * sp;
        const x2 = lx * cy + z1 * sy;
        const z2 = -lx * sy + z1 * cy;
        return [bx + x2, by + y1, bz + z2];
      };

      const bw = 0.54, bh = 0.36;
      // Rigid aluminum backing plate + matte white board
      drawQuad3D(ctx, proj, [bPt(-bw - 0.04, bh + 0.04), bPt(bw + 0.04, bh + 0.04), bPt(bw + 0.04, -bh - 0.04), bPt(-bw - 0.04, -bh - 0.04)], "#cbd5e1", "#64748b", 2);
      const boardQ = drawQuad3D(ctx, proj, [bPt(-bw, bh), bPt(bw, bh), bPt(bw, -bh), bPt(-bw, -bh)], "#f8fafc", "#334155", 1);
      if (boardQ) {
        const cols = 9, rows = 6;
        for (let r = 0; r < rows; r++) {
          for (let c = 0; c < cols; c++) {
            const u0 = c / cols, u1 = (c + 1) / cols;
            const v0 = r / rows, v1 = (r + 1) / rows;
            const sq = [bilerp(boardQ, u0, v0), bilerp(boardQ, u1, v0), bilerp(boardQ, u1, v1), bilerp(boardQ, u0, v1)];
            if ((r + c) % 2 === 0) {
              ctx.beginPath();
              ctx.moveTo(sq[0].x, sq[0].y); ctx.lineTo(sq[1].x, sq[1].y);
              ctx.lineTo(sq[2].x, sq[2].y); ctx.lineTo(sq[3].x, sq[3].y);
              ctx.closePath();
              ctx.fillStyle = "#0f172a";
              ctx.fill();
            } else {
              // Inner ArUco marker inside white square
              const m0 = 0.16, m1 = 0.84;
              const mq = [bilerp(sq, m0, m0), bilerp(sq, m1, m0), bilerp(sq, m1, m1), bilerp(sq, m0, m1)];
              ctx.beginPath();
              ctx.moveTo(mq[0].x, mq[0].y); ctx.lineTo(mq[1].x, mq[1].y);
              ctx.lineTo(mq[2].x, mq[2].y); ctx.lineTo(mq[3].x, mq[3].y);
              ctx.closePath();
              ctx.fillStyle = "#0f172a";
              ctx.fill();
              // Marker white dots
              const dot = bilerp(mq, 0.35 + ((r * 3 + c) % 3) * 0.15, 0.35 + ((r + c * 2) % 3) * 0.15);
              ctx.fillStyle = "#f8fafc";
              ctx.fillRect(dot.x - 2, dot.y - 2, 4, 4);
            }
          }
        }
        // Crisp emerald detected ChArUco saddle corners (8 x 5 = 40 corners)
        ctx.strokeStyle = "#10b981";
        ctx.lineWidth = 1.6;
        for (let r = 1; r < rows; r++) {
          for (let c = 1; c < cols; c++) {
            const cp = bilerp(boardQ, c / cols, r / rows);
            ctx.beginPath();
            ctx.moveTo(cp.x - 4, cp.y); ctx.lineTo(cp.x + 4, cp.y);
            ctx.moveTo(cp.x, cp.y - 4); ctx.lineTo(cp.x, cp.y + 4);
            ctx.stroke();
            ctx.fillStyle = "#34d399";
            ctx.beginPath(); ctx.arc(cp.x, cp.y, 1.8, 0, Math.PI * 2); ctx.fill();
          }
        }
      }

      // Live ChArUco HUD pill
      ctx.font = '600 10.5px "JetBrains Mono", ui-monospace, monospace';
      ctx.fillStyle = "rgba(9, 12, 18, 0.86)";
      ctx.beginPath(); ctx.roundRect(10, 10, 316, 22, 5); ctx.fill();
      ctx.fillStyle = "#10b981";
      ctx.beginPath(); ctx.arc(21, 21, 3.5, 0, Math.PI * 2); ctx.fill();
      ctx.fillStyle = "#a7f3d0";
      ctx.fillText(`ChArUco 9×6 · 40/40 corners · ${st.coveredZones.size}/9 zones · 0.21 px RMS`, 31, 24.5);
    }

    function ensureCanvasIn(container, id, zIndex = 1) {
      let c = container.querySelector(`canvas[data-pd-sim="${id}"]`);
      if (!c) {
        if (getComputedStyle(container).position === "static") {
          container.style.position = "relative";
        }
        c = document.createElement("canvas");
        c.dataset.pdSim = id;
        c.style.cssText = `position:absolute;inset:0;width:100%;height:100%;z-index:${zIndex};pointer-events:none;border-radius:inherit;`;
        container.appendChild(c);
      }
      const rect = container.getBoundingClientRect();
      const cw = Math.max(240, Math.round(rect.width));
      const ch = Math.max(140, Math.round(rect.height));
      if (c.width !== cw || c.height !== ch) {
        c.width = cw;
        c.height = ch;
      }
      return c;
    }

    const t0 = performance.now();
    let lastDraw = 0;
    function tick() {
      const now = performance.now();
      if (now - lastDraw < 46) {
        requestAnimationFrame(tick);
        return;
      }
      lastDraw = now;
      const t = (now - t0) / 1000;
      const mode = window.__pdSimMode;

      if (mode === "apriltag" || mode === "ai-models") {
        // Pause background canvas redraws while the AI Models modal is open so Chromium's
        // software screencast encoder never backs up behind backdrop-filter blur.
        if (document.querySelector("[data-models-modal]")) {
          requestAnimationFrame(tick);
          return;
        }
        // Check Atlas's live Overlay button state!
        const ovBtn = Array.from(document.querySelectorAll('[data-workspace="pipelines"] button')).find((b) =>
          /^(Overlay|Raw)$/i.test((b.textContent || "").trim()),
        );
        const showOverlay = !ovBtn || !/^Raw$/i.test((ovBtn.textContent || "").trim());

        // Sync Live Output summary text cleanly so it matches our simulated FRC vision detections
        const ioPane = document.querySelector("[data-pipeline-simple-io]");
        if (ioPane) {
          ioPane.querySelectorAll("div, p, span, button").forEach((el) => {
            if (el.children.length > 0) return;
            const txt = (el.textContent || "").trim();
            if (txt === "0 tags") {
              el.textContent = mode === "apriltag" ? "3 tags" : "3 dets";
            } else if (/^No targets currently in view\.?$/i.test(txt)) {
              el.textContent =
                mode === "apriltag"
                  ? "ID 14 (2.14m) · ID 18 (2.68m) · ID 24 (5.42m)"
                  : "coral 96% · algae 94% · robot 92% · NEON 4.1ms";
              el.style.color = "#a7f3d0";
            } else if (/^No cameras detected on this board\.?$/i.test(txt)) {
              el.textContent = "raze-front (Global Shutter · 1280×800 @ 120 FPS)";
            }
          });
        }

        document.querySelectorAll("[data-pipeline-preview-pane]").forEach((pane, idx) => {
          const rect = pane.getBoundingClientRect();
          if (rect.width < 80 || rect.height < 60) return;
          // Hide "No camera detected" / "Awaiting live preview" placeholders cleanly
          pane.querySelectorAll("div, p, span").forEach((el) => {
            const txt = (el.textContent || "").trim();
            if (/No camera detected|Awaiting live preview/i.test(txt) && el.children.length <= 2) {
              el.style.opacity = "0";
            }
          });
          // Put canvas right inside the inner video box (below any top toolbar inside pane)
          const canvasTarget = pane.querySelector(".video-stage, .preview-body, .live-stage") || pane;
          const c = ensureCanvasIn(canvasTarget, `pipe-${idx}`, 1);
          const ctx = c.getContext("2d");
          if (ctx) {
            if (mode === "apriltag") renderAprilTagFrame(ctx, c.width, c.height, t, showOverlay);
            else renderAiModelsFrame(ctx, c.width, c.height, t, showOverlay);
          }
        });
      } else if (mode === "depth3d") {
        document.querySelectorAll('[data-workspace="depth3d"]').forEach((ws, idx) => {
          // Hide empty-state standby card cleanly while simulated FRC 3D point cloud is active
          ws.querySelectorAll("[data-depth-standby]").forEach((el) => {
            el.style.display = "none";
          });
          ws.querySelectorAll("[data-depth-hud] .faint").forEach((el) => {
            if ((el.textContent || "").includes("Depth: 0 pts")) {
              el.textContent = "Depth: 30,000 pts (60f) · Landmarks: 184 · Rings: 0.5 / 1 / 2 / 3 m";
            }
          });
          // Detect active sub-tab inside Depth3DWorkspace
          const activeBtn = Array.from(ws.querySelectorAll("button.on, button[aria-pressed='true'], button.active")).find((b) =>
            /Depth Overlay|3D Point Cloud|Split View/i.test(b.textContent || ""),
          );
          if (activeBtn) {
            const label = activeBtn.textContent || "";
            if (/3D Point Cloud/i.test(label)) window.__pdSimState.depthView = "cloud";
            else if (/Depth Overlay/i.test(label)) window.__pdSimState.depthView = "overlay";
          }
          const stage = ws.querySelector(".depth-stage, .depth-canvas-wrap, .stage, canvas")?.parentElement;
          if (stage && stage.getBoundingClientRect().width > 180) {
            const c = ensureCanvasIn(stage, `depth3d-${idx}`, 3);
            const ctx = c.getContext("2d");
            if (ctx) renderDepth3DCanvas(ctx, c.width, c.height, t);
          }
        });
      } else if (mode === "charuco") {
        const ws = document.querySelector('[data-workspace="calibration"]');
        if (ws) {
          // Find the capture video stage (not the 3D robot rig mount canvas or modal)
          const modalOpen = Boolean(ws.querySelector(".modal-box"));
          if (!modalOpen) {
            const stage = ws.querySelector(".cap-stage, .feed-stage, .video-wrap, .stage, .cal-video");
            if (stage && stage.getBoundingClientRect().width > 200) {
              const c = ensureCanvasIn(stage, "charuco", 2);
              const ctx = c.getContext("2d");
              if (ctx) renderCharucoFrame(ctx, c.width, c.height, t);
            } else {
              // Fallback: find the large dark box containing "No camera" or capture placeholder inside calibration
              const cand = Array.from(ws.querySelectorAll("div")).find((d) => {
                const r = d.getBoundingClientRect();
                return r.width > 340 && r.height > 220 && /No camera|Start a session|ChArUco/i.test(d.textContent || "") && !d.querySelector("canvas:not([data-pd-sim])");
              });
              if (cand) {
                const c = ensureCanvasIn(cand, "charuco", 2);
                const ctx = c.getContext("2d");
                if (ctx) renderCharucoFrame(ctx, c.width, c.height, t);
              }
            }
          }
        }
      }
      requestAnimationFrame(tick);
    }
    requestAnimationFrame(tick);
  }, mode);
}

// ---------------------------------------------------------------------------
// v2 High-Contrast Cursor (38px + Crimson Tracking Halo) + Pre-Click Target
// Spotlight (Glowing Border + Dimming Scrim + Floating Action Chip + Dual Ripples)
// ---------------------------------------------------------------------------
async function installStudioOverlay(page) {
  await page.evaluate(() => {
    if (document.getElementById("pd-studio-overlay")) return;
    const style = document.createElement("style");
    style.id = "pd-studio-overlay-style";
    style.textContent = `
      .modal-backdrop {
        backdrop-filter: none !important;
        -webkit-backdrop-filter: none !important;
        background: rgba(5, 8, 14, 0.72) !important;
      }
      #pd-studio-overlay {
        position: fixed;
        inset: 0;
        pointer-events: none;
        z-index: 2147483647;
        overflow: hidden;
        font-family: "Inter", "SF Pro Display", -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif;
      }
      #pd-target-spotlight {
        position: fixed;
        left: 0;
        top: 0;
        width: 0;
        height: 0;
        border-radius: 9px;
        border: 2.5px solid #fb7185;
        box-shadow:
          0 0 0 5px rgba(225, 29, 72, 0.34),
          0 0 26px rgba(225, 29, 72, 0.78),
          0 0 0 2600px rgba(5, 8, 14, 0.32);
        opacity: 0;
        transition: opacity 180ms cubic-bezier(0.22, 1, 0.36, 1), border-color 110ms ease, box-shadow 140ms ease;
      }
      #pd-target-spotlight.on { opacity: 1; }
      #pd-target-spotlight.flash {
        border-color: #ffffff;
        box-shadow:
          0 0 0 8px rgba(251, 113, 133, 0.62),
          0 0 36px rgba(225, 29, 72, 0.95),
          0 0 0 2600px rgba(5, 8, 14, 0.36);
      }
      #pd-action-chip {
        position: fixed;
        left: 0;
        top: 0;
        padding: 4px 11px;
        border-radius: 999px;
        background: rgba(9, 12, 18, 0.92);
        border: 1px solid rgba(251, 113, 133, 0.68);
        color: #fff1f2;
        font-family: "JetBrains Mono", "Fira Code", ui-monospace, monospace;
        font-size: 11px;
        font-weight: 700;
        letter-spacing: 0.03em;
        white-space: nowrap;
        box-shadow: 0 8px 22px rgba(0, 0, 0, 0.70), 0 0 14px rgba(225, 29, 72, 0.42);
        opacity: 0;
        transform: translateY(4px);
        transition: opacity 170ms ease, transform 170ms cubic-bezier(0.22, 1, 0.36, 1);
      }
      #pd-action-chip.on {
        opacity: 1;
        transform: translateY(0);
      }
      #pd-cursor-halo {
        position: fixed;
        left: 0;
        top: 0;
        width: 34px;
        height: 34px;
        margin-left: -17px;
        margin-top: -17px;
        border-radius: 50%;
        border: 2px solid rgba(251, 113, 133, 0.65);
        background: radial-gradient(circle, rgba(225, 29, 72, 0.24) 0%, rgba(225, 29, 72, 0.04) 68%, transparent 100%);
        box-shadow: 0 0 14px rgba(225, 29, 72, 0.55);
        transform: translate3d(-120px, -120px, 0);
        will-change: transform;
      }
      #pd-cursor-halo.drag {
        width: 44px;
        height: 44px;
        margin-left: -22px;
        margin-top: -22px;
        border-color: #fda4af;
        border-style: dashed;
        background: radial-gradient(circle, rgba(225, 29, 72, 0.32) 0%, transparent 72%);
      }
      #pd-cursor-svg {
        position: fixed;
        left: 0;
        top: 0;
        width: 38px;
        height: 38px;
        transform: translate3d(-120px, -120px, 0);
        filter: drop-shadow(0 4px 8px rgba(0, 0, 0, 0.85));
        will-change: transform;
      }
      @keyframes pdRippleInner {
        0%   { transform: scale(0.35); opacity: 1; }
        100% { transform: scale(2.8); opacity: 0; }
      }
      @keyframes pdRippleOuter {
        0%   { transform: scale(0.5); opacity: 0.92; }
        100% { transform: scale(4.2); opacity: 0; }
      }
      .pd-ripple-1, .pd-ripple-2 {
        position: fixed;
        width: 24px;
        height: 24px;
        margin-left: -12px;
        margin-top: -12px;
        border-radius: 50%;
        pointer-events: none;
      }
      .pd-ripple-1 {
        border: 3px solid #ffffff;
        background: rgba(225, 29, 72, 0.36);
        box-shadow: 0 0 18px rgba(225, 29, 72, 0.95);
        animation: pdRippleInner 420ms cubic-bezier(0.16, 1, 0.3, 1) forwards;
      }
      .pd-ripple-2 {
        border: 2.5px solid #fb7185;
        background: rgba(225, 29, 72, 0.14);
        box-shadow: 0 0 22px rgba(225, 29, 72, 0.72);
        animation: pdRippleOuter 560ms cubic-bezier(0.16, 1, 0.3, 1) 70ms forwards;
      }
    `;
    document.head.appendChild(style);

    const root = document.createElement("div");
    root.id = "pd-studio-overlay";
    root.innerHTML = `
      <div id="pd-beacon-0" style="position:fixed;left:0;top:0;width:8px;height:8px;background:#00ff00;z-index:2147483647;pointer-events:none;"></div>
      <div id="pd-beacon-1" style="position:fixed;left:8px;top:0;width:8px;height:8px;background:rgb(0,128,128);z-index:2147483647;pointer-events:none;"></div>
      <div id="pd-beacon-2" style="position:fixed;left:16px;top:0;width:8px;height:8px;background:rgb(70,128,128);z-index:2147483647;pointer-events:none;"></div>
      <div id="pd-target-spotlight"></div>
      <div id="pd-action-chip"></div>
      <div id="pd-cursor-halo"></div>
      <svg id="pd-cursor-svg" viewBox="0 0 38 38" fill="none" xmlns="http://www.w3.org/2000/svg">
        <path d="M6.5 4.0L30.5 19.2L19.2 21.4L14.5 32.8L6.5 4.0Z" fill="#ffffff" stroke="#090c12" stroke-width="2.8" stroke-linejoin="round"/>
        <path d="M9.0 8.0L26.0 18.8L17.9 20.3L14.6 28.4L9.0 8.0Z" fill="#ffffff"/>
        <circle cx="6.5" cy="4.0" r="3.1" fill="#e11d48" stroke="#ffffff" stroke-width="1.2"/>
      </svg>
    `;
    document.body.appendChild(root);

    window.__pdDirector = {
      setBeacon(color) {
        const b = document.getElementById("pd-beacon-0");
        if (b) b.style.background = color;
      },
      setCameraBeacon(zoom, fx, fy, w, h) {
        const b = document.getElementById("pd-beacon-1");
        if (!b) return;
        const r = Math.max(0, Math.min(255, Math.round((zoom - 1.0) * 320)));
        const g = Math.max(0, Math.min(255, Math.round((fx / w) * 255)));
        const bl = Math.max(0, Math.min(255, Math.round((fy / h) * 255)));
        b.style.background = `rgb(${r},${g},${bl})`;
      },
      setBeatBeacon(beatIdx) {
        const b = document.getElementById("pd-beacon-2");
        if (!b) return;
        const r = Math.max(0, Math.min(255, beatIdx * 70));
        b.style.background = `rgb(${r},128,128)`;
      },
      setPos(x, y, pressed = false, dragging = false) {
        const cur = document.getElementById("pd-cursor-svg");
        const halo = document.getElementById("pd-cursor-halo");
        if (cur) {
          const sc = pressed ? 0.78 : 1.0;
          cur.style.transform = `translate3d(${(x - 6.5).toFixed(1)}px, ${(y - 4.0).toFixed(1)}px, 0) scale(${sc})`;
        }
        if (halo) {
          halo.classList.toggle("drag", Boolean(dragging));
          const hsc = pressed ? 0.85 : 1.0;
          halo.style.transform = `translate3d(${x.toFixed(1)}px, ${y.toFixed(1)}px, 0) scale(${hsc})`;
        }
      },
      showSpotlight(rect, chipLabel) {
        const sp = document.getElementById("pd-target-spotlight");
        const chip = document.getElementById("pd-action-chip");
        if (!sp || !chip) return;
        const pad = 5;
        const left = Math.max(4, rect.x - pad);
        const top = Math.max(4, rect.y - pad);
        const width = Math.max(20, rect.width + pad * 2);
        const height = Math.max(18, rect.height + pad * 2);
        sp.style.left = `${left.toFixed(1)}px`;
        sp.style.top = `${top.toFixed(1)}px`;
        sp.style.width = `${width.toFixed(1)}px`;
        sp.style.height = `${height.toFixed(1)}px`;
        sp.classList.remove("flash");
        sp.classList.add("on");

        if (chipLabel) {
          chip.textContent = `▸ ${chipLabel}`;
          const estW = Math.min(260, chipLabel.length * 7.6 + 34);
          let cx = left + width * 0.5 - estW * 0.5;
          cx = Math.max(12, Math.min(window.innerWidth - estW - 12, cx));
          let cy = top + height + 10;
          if (cy + 30 > window.innerHeight - 62) {
            cy = Math.max(10, top - 34);
          }
          chip.style.left = `${cx.toFixed(1)}px`;
          chip.style.top = `${cy.toFixed(1)}px`;
          chip.classList.add("on");
        } else {
          chip.classList.remove("on");
        }
      },
      flashSpotlight() {
        const sp = document.getElementById("pd-target-spotlight");
        if (sp) sp.classList.add("flash");
      },
      hideSpotlight() {
        const sp = document.getElementById("pd-target-spotlight");
        const chip = document.getElementById("pd-action-chip");
        if (sp) {
          sp.classList.remove("on", "flash");
        }
        if (chip) chip.classList.remove("on");
      },
      spawnDualRipples(x, y) {
        const overlay = document.getElementById("pd-studio-overlay");
        if (!overlay) return;
        for (const cls of ["pd-ripple-1", "pd-ripple-2"]) {
          const r = document.createElement("div");
          r.className = cls;
          r.style.left = `${x.toFixed(1)}px`;
          r.style.top = `${y.toFixed(1)}px`;
          overlay.appendChild(r);
          setTimeout(() => r.remove(), 660);
        }
      },
    };
  });
}

function easeInOutCubic(t) {
  return t < 0.5 ? 4 * t * t * t : 1 - Math.pow(-2 * t + 2, 3) / 2;
}

class StudioDirector {
  constructor(page, tPageOpen) {
    this.page = page;
    this.tPageOpen = tPageOpen;
    this.curX = ATLAS_W * 0.5;
    this.curY = ATLAS_H * 0.5;
    this.curZoom = 1.0;
    this.curFx = ATLAS_W * 0.5;
    this.curFy = ATLAS_H * 0.5;
    this.tStart = null;
    this.steps = [];
    this.cameraEvents = [];
  }

  nowRel() {
    if (this.tStart === null) return 0;
    return Math.max(0, (Date.now() - this.tStart) / 1000);
  }

  async pushCamera(zoom, fx, fy) {
    this.curZoom = zoom;
    this.curFx = fx;
    this.curFy = fy;
    this.cameraEvents.push({ t: this.nowRel(), zoom, fx, fy });
    await this.page
      .evaluate(([z, x, y, w, h]) => window.__pdDirector?.setCameraBeacon(z, x, y, w, h), [zoom, fx, fy, ATLAS_W, ATLAS_H])
      .catch(() => {});
  }

  async begin(x = ATLAS_W * 0.5, y = ATLAS_H * 0.5) {
    await installStudioOverlay(this.page);
    this.curX = x;
    this.curY = y;
    await this.page.mouse.move(x, y);
    await this.page.evaluate(([px, py, w, h]) => {
      window.__pdDirector?.setPos(px, py, false, false);
      window.__pdDirector?.setCameraBeacon(1.0, w * 0.5, h * 0.5, w, h);
      window.__pdDirector?.setBeatBeacon(1);
      window.__pdDirector?.setBeacon("#ff00ff");
    }, [x, y, ATLAS_W, ATLAS_H]);
    await this.page.waitForTimeout(80);
    this.tStart = Date.now();
    await this.pushCamera(1.0, ATLAS_W * 0.5, ATLAS_H * 0.5);
  }

  async beat(idx, total, text) {
    const rel = this.nowRel();
    if (this.steps.length > 0) {
      this.steps[this.steps.length - 1].end = rel;
    }
    this.steps.push({
      num: `${String(idx).padStart(2, "0")} / ${String(total).padStart(2, "0")}`,
      text,
      start: rel,
      end: rel + 15,
    });
    await this.page.evaluate((b) => window.__pdDirector?.setBeatBeacon(b), idx).catch(() => {});
    console.log(`    [${idx}/${total}] ${text}`);
  }

  async pause(ms) {
    await installStudioOverlay(this.page);
    await this.page.waitForTimeout(ms);
  }

  async zoomOut(holdMs = 520) {
    await this.pushCamera(this.curZoom, this.curFx, this.curFy);
    await this.pause(40);
    await this.pushCamera(1.0, ATLAS_W * 0.5, ATLAS_H * 0.5);
    await this.pause(holdMs);
  }

  async moveTo(tx, ty, durationMs = 560, { followZoom = null } = {}) {
    await installStudioOverlay(this.page);
    const sx = this.curX;
    const sy = this.curY;
    const dx = tx - sx;
    const dy = ty - sy;
    const dist = Math.hypot(dx, dy);
    const arc = Math.min(38, dist * 0.14) * (dx >= 0 ? -1 : 1);
    const nx = dist > 1 ? -dy / dist : 0;
    const ny = dist > 1 ? dx / dist : 0;
    const cx = (sx + tx) / 2 + nx * arc;
    const cy = (sy + ty) / 2 + ny * arc;
    const steps = Math.max(12, Math.round(durationMs / 28));
    const stepMs = Math.max(16, Math.round(durationMs / steps));
    const zStart = this.curZoom;
    const zEnd = followZoom ?? this.curZoom;

    for (let i = 1; i <= steps; i++) {
      const t = easeInOutCubic(i / steps);
      const u = 1 - t;
      const px = u * u * sx + 2 * u * t * cx + t * t * tx;
      const py = u * u * sy + 2 * u * t * cy + t * t * ty;
      await this.page.mouse.move(px, py);
      await this.page.evaluate(([x, y]) => window.__pdDirector?.setPos(x, y, false, false), [px, py]);
      if (followZoom !== null && (i % 3 === 0 || i === steps)) {
        const z = zStart + (zEnd - zStart) * t;
        await this.pushCamera(z, px, py);
      }
      await this.page.waitForTimeout(stepMs);
    }
    this.curX = tx;
    this.curY = ty;
    if (followZoom !== null) {
      await this.pushCamera(zEnd, tx, ty);
    }
  }

  async boxOf(locator) {
    try {
      await locator.scrollIntoViewIfNeeded({ timeout: 2500 }).catch(() => {});
      const box = await locator.boundingBox({ timeout: 3000 });
      if (box && box.width > 0 && box.height > 0) return box;
    } catch {}
    return null;
  }

  // Screen-Studio signature move:
  // 1. Glide cursor calmly along bezier arc while dynamically zooming in & following mouse
  // 2. Spotlight target element (vivid crimson frame + dimming scrim + floating action chip) for ~600ms
  // 3. Visible press + white-crimson flash + dual concentric crimson click ripples
  // 4. Hold reaction calmly, hide spotlight, and optionally ease camera smoothly back out to 1.0x!
  async focusAndClick(
    locator,
    chipLabel,
    { zoom = 1.46, moveMs = 580, preHoldMs = 600, afterMs = 380, zoomOutAfter = true, revealHoldMs = 950 } = {},
  ) {
    const box = await this.boxOf(locator);
    if (!box) return false;
    const tx = box.x + box.width * 0.5;
    const ty = box.y + box.height * 0.5;

    // 1. Glide cursor + smooth zoom-in following mouse
    await this.moveTo(tx, ty, moveMs, { followZoom: zoom });

    // 2. Impossible-to-miss Pre-Click Spotlight + Dimming Scrim + Action Chip
    await this.page.evaluate(([rect, label]) => window.__pdDirector?.showSpotlight(rect, label), [box, chipLabel]);
    await this.pushCamera(zoom, tx, ty);
    await this.pause(preHoldMs);

    // 3. Visible Press + Flash + Dual Concentric Click Ripples + Real Playwright Click
    await this.page.evaluate(([px, py]) => {
      window.__pdDirector?.setPos(px, py, true, false);
      window.__pdDirector?.flashSpotlight();
      window.__pdDirector?.spawnDualRipples(px, py);
    }, [tx, ty]);
    await this.page.mouse.click(tx, ty);
    await this.pause(150);
    await this.page.evaluate(([px, py]) => window.__pdDirector?.setPos(px, py, false, false), [tx, ty]);
    await this.pause(Math.max(120, afterMs - 150));

    // 4. Clear spotlight & optionally zoom smoothly back out to reveal full-screen result!
    await this.page.evaluate(() => window.__pdDirector?.hideSpotlight());
    await this.pushCamera(zoom, tx, ty);
    if (zoomOutAfter) {
      await this.pause(60);
      await this.pushCamera(1.0, ATLAS_W * 0.5, ATLAS_H * 0.5);
      await this.pause(revealHoldMs);
    } else {
      await this.pause(180);
    }
    return true;
  }

  async highlightHover(locator, chipLabel, { zoom = 1.44, moveMs = 560, holdMs = 820, zoomOutAfter = true, revealHoldMs = 650 } = {}) {
    const box = await this.boxOf(locator);
    if (!box) return false;
    const tx = box.x + box.width * 0.5;
    const ty = box.y + box.height * 0.5;
    await this.moveTo(tx, ty, moveMs, { followZoom: zoom });
    await this.page.evaluate(([rect, label]) => window.__pdDirector?.showSpotlight(rect, label), [box, chipLabel]);
    await this.pushCamera(zoom, tx, ty);
    await this.pause(holdMs);
    await this.page.evaluate(() => window.__pdDirector?.hideSpotlight());
    if (zoomOutAfter) {
      await this.pushCamera(1.0, ATLAS_W * 0.5, ATLAS_H * 0.5);
      await this.pause(revealHoldMs);
    }
    return true;
  }

  async dragCanvas(locator, dx, dy, { moveMs = 420, dragMs = 1550, afterMs = 450, simDepthOrbit = false } = {}) {
    const box = await this.boxOf(locator);
    if (!box) return false;
    const sx = box.x + box.width * 0.48;
    const sy = box.y + box.height * 0.52;
    await this.moveTo(sx, sy, moveMs, { followZoom: 1.0 });
    if (!simDepthOrbit) {
      await this.page.mouse.down();
    }
    await this.page.evaluate(([px, py]) => window.__pdDirector?.setPos(px, py, true, true), [sx, sy]);
    const steps = Math.max(24, Math.round(dragMs / 36));
    const stepMs = Math.max(20, Math.round(dragMs / steps));
    let prevT = 0;
    for (let i = 1; i <= steps; i++) {
      const t = easeInOutCubic(i / steps);
      const px = sx + dx * t;
      const py = sy + dy * t;
      if (!simDepthOrbit) {
        await this.page.mouse.move(px, py);
      }
      await this.page.evaluate(
        ([x, y, dYaw, dPitch, useSim]) => {
          window.__pdDirector?.setPos(x, y, true, true);
          if (useSim && window.__pdSimState) {
            window.__pdSimState.orbitYaw += dYaw;
            window.__pdSimState.orbitPitch = Math.max(0.12, Math.min(0.95, window.__pdSimState.orbitPitch + dPitch));
          }
        },
        [px, py, (t - prevT) * 1.15, (t - prevT) * -0.10, simDepthOrbit],
      );
      prevT = t;
      await this.page.waitForTimeout(stepMs);
    }
    if (!simDepthOrbit) {
      await this.page.mouse.up();
    }
    this.curX = sx + dx;
    this.curY = sy + dy;
    await this.page.evaluate(([px, py]) => window.__pdDirector?.setPos(px, py, false, false), [this.curX, this.curY]);
    await this.pause(afterMs);
    return true;
  }

  async typeText(text, perCharMs = 95) {
    for (const ch of text) {
      await this.page.keyboard.type(ch);
      await this.pause(perCharMs);
    }
  }

  async finishTimeline() {
    await this.pushCamera(this.curZoom, this.curFx, this.curFy);
    const totalSec = Math.max(3.0, this.nowRel());
    const startOffsetFromOpen = Math.max(0, ((this.tStart ?? Date.now()) - this.tPageOpen) / 1000);
    // Flip corner sync beacon to pure cyan and wait ~2.5s while gently pulsing so Playwright's
    // screencast queue flushes 100% of Beat 1-3 frames (everything after cyan is trimmed cleanly!).
    await this.page.evaluate(() => window.__pdDirector?.setBeacon("#00ffff")).catch(() => {});
    for (let k = 0; k < 10; k++) {
      await this.page
        .evaluate(([px, py, d]) => window.__pdDirector?.setPos(px + d, py, false, false), [this.curX, this.curY, k % 2 ? 0.5 : 0])
        .catch(() => {});
      await this.page.waitForTimeout(250);
    }
    if (this.steps.length > 0) {
      this.steps[this.steps.length - 1].end = totalSec + 1.0;
    }
    return { totalSec, startOffsetFromOpen, steps: this.steps, cameraEvents: this.cameraEvents };
  }
}

async function waitAppReady(page) {
  await page.waitForSelector("aside.side a.nav .dot", { timeout: 15000 });
  await page.waitForFunction(() => document.querySelectorAll("aside.side a.nav .dot").length >= 5, { timeout: 15000 });
  await page.waitForTimeout(350);
}

// ---------------------------------------------------------------------------
// 12 Calm, Unhurried 3-Beat Walkthroughs (All 100% Deterministic --scene demo
// + Realistic Simulated FRC 2026 Vision Views!)
// ---------------------------------------------------------------------------
const SCENARIOS = [
  {
    name: "demo-fleet-overview",
    badge: "FLEET · OVERVIEW & QUICK JUMP",
    run: async (page, dir, baseUrl) => {
      await page.goto(`${baseUrl}/#/devices`);
      await waitAppReady(page);
      await page.locator(".main").getByText("bench-a").first().waitFor({ state: "visible", timeout: 12000 });
      await page.waitForTimeout(450);
      await dir.begin(620, 320);

      await dir.beat(1, 3, "Select Raze from the live fleet sidebar");
      await dir.pause(550);
      const benchRow = page.locator("aside.side a.nav", { hasText: /bench-a/i }).first();
      await dir.focusAndClick(benchRow, "Open bench-a Cockpit", { zoom: 1.46, preHoldMs: 620, afterMs: 420, revealHoldMs: 950 });
      await page.waitForSelector("[data-imu-viewer] canvas", { timeout: 10000 }).catch(() => {});

      await dir.beat(2, 3, "Orbit live 3D IMU pose & pulse Locate LED ring");
      const imuCanvas = page.locator("[data-imu-viewer] canvas").first();
      await dir.dragCanvas(imuCanvas, 165, -36, { moveMs: 420, dragMs: 1450, afterMs: 300 });
      const locateBtn = page.locator(".main button", { hasText: /^Locate$/ }).first();
      if (await locateBtn.count()) {
        await dir.focusAndClick(locateBtn, "Locate LED Pulse", { zoom: 1.48, preHoldMs: 560, afterMs: 360, zoomOutAfter: false });
      }

      await dir.beat(3, 3, "Jump anywhere instantly with Ctrl+K Quick Jump");
      const searchBtn = page.locator("button", { hasText: /Search devices/i }).first();
      if (await searchBtn.count()) {
        await dir.focusAndClick(searchBtn, "Ctrl+K Quick Jump", { zoom: 1.42, preHoldMs: 560, afterMs: 360, zoomOutAfter: true, revealHoldMs: 420 });
      } else {
        await page.keyboard.press("Control+k");
        await dir.zoomOut(400);
      }
      await dir.typeText("depth", 100);
      await dir.pause(1350);
    },
  },

  {
    name: "demo-cameras-controls",
    badge: "CAMERAS & PIPELINES · SIMPLE VIEW",
    run: async (page, dir, baseUrl) => {
      await page.goto(`${baseUrl}/#/board/${DEMO_BOARD_ID}?tab=pipelines`);
      await page.waitForSelector('[data-workspace="pipelines"] button:has-text("Models")', { timeout: 15000 });
      await installSimulatedVisionFeed(page, "apriltag");
      await page.waitForTimeout(600);
      await dir.begin(620, 340);

      await dir.beat(1, 3, "Inspect 120 FPS FRC AprilTag stream & toggle Overlay");
      await dir.pause(850);
      const overlayBtn = page.locator('[data-workspace="pipelines"] button', { hasText: /^Overlay$/ }).first();
      await dir.focusAndClick(overlayBtn, "Toggle Overlay / Raw", { zoom: 1.46, preHoldMs: 600, afterMs: 420, zoomOutAfter: true, revealHoldMs: 750 });

      await dir.beat(2, 3, "Tune Quad Decimate live in Pipeline Controls");
      const rangeInput = page.locator('[data-pipeline-simple-io] input[type="range"]').first();
      if (await rangeInput.count()) {
        await dir.focusAndClick(rangeInput, "Tune Quad Decimate", { zoom: 1.48, preHoldMs: 580, afterMs: 420, zoomOutAfter: true, revealHoldMs: 650 });
      }

      await dir.beat(3, 3, "Switch active vision pipeline with 1 click");
      const activateBtn = page.locator('[data-workspace="pipelines"] button', { hasText: /^Activate$/ }).first();
      if (await activateBtn.count()) {
        await dir.focusAndClick(activateBtn, "Activate Pipeline", { zoom: 1.46, preHoldMs: 600, afterMs: 420, zoomOutAfter: true, revealHoldMs: 1150 });
      } else {
        await dir.pause(1150);
      }
    },
  },

  {
    name: "demo-pipeline-graph",
    badge: "CAMERAS & PIPELINES · GRAPH EDITOR",
    run: async (page, dir, baseUrl) => {
      await page.goto(`${baseUrl}/#/board/${DEMO_BOARD_ID}?tab=pipelines`);
      await page.waitForSelector('[data-pipe-mode="graph"]', { timeout: 15000 });
      await page.locator('[data-workspace="pipelines"] button', { hasText: /^Models$/ }).first().waitFor({ state: "visible", timeout: 12000 });
      await installSimulatedVisionFeed(page, "apriltag");
      await page.waitForTimeout(550);
      await dir.begin(600, 320);

      await dir.beat(1, 3, "Switch from Simple View to visual DAG Graph Editor");
      await dir.pause(650);
      await dir.focusAndClick(page.locator('[data-pipe-mode="graph"]'), "Graph Editor", {
        zoom: 1.50,
        preHoldMs: 620,
        afterMs: 450,
        zoomOutAfter: true,
        revealHoldMs: 1050,
      });

      await dir.beat(2, 3, "Auto-arrange typed DAG nodes & enable Heatmap profiler");
      const heatBtn = page.locator('[data-workspace="pipelines"] button', { hasText: /^Heat$/ }).first();
      if (await heatBtn.count()) {
        await dir.focusAndClick(heatBtn, "Microsecond Heatmap", { zoom: 1.50, preHoldMs: 600, afterMs: 420, zoomOutAfter: true, revealHoldMs: 950 });
      }

      await dir.beat(3, 3, "Open live inline Preview alongside the node graph");
      const previewBtn = page.locator('[data-workspace="pipelines"] button', { hasText: /^Preview$/ }).first();
      if (await previewBtn.count()) {
        await dir.focusAndClick(previewBtn, "Toggle Live Preview", { zoom: 1.48, preHoldMs: 580, afterMs: 400, zoomOutAfter: true, revealHoldMs: 1300 });
      } else {
        await dir.pause(1300);
      }
    },
  },

  {
    name: "demo-ai-models",
    badge: "AI VISION · TFLITE MODELS & INFERENCE",
    run: async (page, dir, baseUrl) => {
      await page.goto(`${baseUrl}/#/board/${DEMO_BOARD_ID}?tab=pipelines`);
      await page.waitForSelector('[data-workspace="pipelines"] button:has-text("Models")', { timeout: 15000 });
      await installSimulatedVisionFeed(page, "ai-models");
      await page.waitForTimeout(600);
      await dir.begin(620, 340);

      await dir.beat(1, 3, "Open on-device AI Model Manager (/data/models)");
      await dir.pause(850);
      const modelsBtn = page.locator('[data-workspace="pipelines"] button', { hasText: /^Models$/ }).first();
      await dir.focusAndClick(modelsBtn, "Open Models Manager", { zoom: 1.50, preHoldMs: 600, afterMs: 400, zoomOutAfter: true, revealHoldMs: 650 });
      await page.locator("[data-model-run]").first().waitFor({ state: "visible", timeout: 6000 }).catch(() => {});
      await dir.pause(250);

      await dir.beat(2, 3, "Deploy YOLOv8n INT8 game-piece model with 1 click");
      const runBtn = page.locator("[data-model-run]").first();
      if (await runBtn.isVisible().catch(() => false)) {
        await dir.focusAndClick(runBtn, "Run YOLOv8n on Camera", { zoom: 1.44, preHoldMs: 620, afterMs: 420, zoomOutAfter: true, revealHoldMs: 550 });
      }
      const doneBtn = page.locator("[data-models-modal] button", { hasText: /^Done$/ }).first();
      if (await doneBtn.isVisible().catch(() => false)) {
        await dir.focusAndClick(doneBtn, "Return to Live Feed", { zoom: 1.38, preHoldMs: 420, afterMs: 320, zoomOutAfter: true, revealHoldMs: 350 });
      }

      await dir.beat(3, 3, "Monitor live Coral, Algae & Robot detections at 120 FPS");
      await dir.pause(1850);
    },
  },

  {
    name: "demo-results-localization",
    badge: "RESULTS · 3D FIELD & LOCALIZATION",
    run: async (page, dir, baseUrl) => {
      await page.goto(`${baseUrl}/#/board/${DEMO_BOARD_ID}?tab=results`);
      await page.waitForSelector('[data-results-pane="field"] canvas', { timeout: 15000 });
      await page.waitForTimeout(1050);
      await dir.begin(580, 360);

      await dir.beat(1, 3, "Orbit the live 2026 FRC 3D field & AprilTag rays");
      await dir.pause(650);
      const canvas = page.locator('[data-results-pane="field"] canvas').first();
      await dir.dragCanvas(canvas, -175, -34, { moveMs: 420, dragMs: 1650, afterMs: 350 });

      await dir.beat(2, 3, "Switch viewpoints: Robot Space & AprilTag Space");
      const robotBtn = page.locator('[data-workspace="field"] button', { hasText: /^Robot$/ }).first();
      await dir.focusAndClick(robotBtn, "Robot Space", { zoom: 1.48, preHoldMs: 580, afterMs: 380, zoomOutAfter: true, revealHoldMs: 800 });
      const tagBtn = page.locator('[data-workspace="field"] button', { hasText: /^Tag$/ }).first();
      if (await tagBtn.count()) {
        await dir.focusAndClick(tagBtn, "AprilTag Space", { zoom: 1.48, preHoldMs: 560, afterMs: 380, zoomOutAfter: true, revealHoldMs: 850 });
      }

      await dir.beat(3, 3, "Preview Camera POV & return to full 3D Field");
      const povBtn = page.locator('[data-workspace="field"] button', { hasText: /^Camera POV$/ }).first();
      if (await povBtn.count()) {
        await dir.focusAndClick(povBtn, "Camera POV", { zoom: 1.48, preHoldMs: 580, afterMs: 380, zoomOutAfter: true, revealHoldMs: 1150 });
      }
    },
  },

  {
    name: "demo-results-depth3d",
    badge: "RESULTS · 3D DEPTH & SPLIT VIEW",
    run: async (page, dir, baseUrl) => {
      await page.goto(`${baseUrl}/#/board/${DEMO_BOARD_ID}?tab=results`);
      await page.waitForSelector('[data-results-mode="depth"]', { timeout: 15000 });
      await page.locator('[data-results-mode="depth"]').click();
      await page.waitForSelector('[data-workspace="depth3d"]', { timeout: 12000 });
      await installSimulatedVisionFeed(page, "depth3d");
      await page.waitForTimeout(750);
      await dir.begin(580, 340);

      await dir.beat(1, 3, "Inspect metric Turbo Depth Overlay over the FRC arena");
      await dir.pause(1100);

      await dir.beat(2, 3, "Switch to 3D Point Cloud & orbit FRC Reef + Swerve Robot");
      const cloudBtn = page.locator('[data-workspace="depth3d"] button', { hasText: /3D Point Cloud/i }).first();
      if (await cloudBtn.count()) {
        await dir.focusAndClick(cloudBtn, "3D Point Cloud", { zoom: 1.48, preHoldMs: 600, afterMs: 420, zoomOutAfter: true, revealHoldMs: 650 });
      } else {
        await page.evaluate(() => {
          if (window.__pdSimState) window.__pdSimState.depthView = "cloud";
        });
      }
      const depthStage = page.locator('[data-workspace="depth3d"] canvas[data-pd-sim^="depth3d"]').first();
      await dir.dragCanvas(depthStage, 180, -28, { moveMs: 400, dragMs: 1550, afterMs: 350, simDepthOrbit: true });

      await dir.beat(3, 3, "Compare 3D Field & 3D Depth side-by-side in Split mode");
      await dir.focusAndClick(page.locator('[data-results-mode="split"]'), "Split 3D Field + Depth", {
        zoom: 1.48,
        preHoldMs: 600,
        afterMs: 420,
        zoomOutAfter: true,
        revealHoldMs: 1350,
      });
    },
  },

  {
    name: "demo-calibration-charuco",
    badge: "CALIBRATION · CHARUCO INTRINSICS",
    run: async (page, dir, baseUrl) => {
      await page.goto(`${baseUrl}/#/board/${DEMO_BOARD_ID}?tab=calibration`);
      await page.waitForSelector('[data-workspace="calibration"]', { timeout: 15000 });
      await page.locator('[data-workspace="calibration"] button', { hasText: /Capture/i }).first().click();
      await installSimulatedVisionFeed(page, "charuco");
      await page.waitForTimeout(750);
      await dir.begin(560, 350);

      await dir.beat(1, 3, "Configure & print 100% scale ChArUco 9×6 target board");
      const step2 = page.locator('[data-workspace="calibration"] button', { hasText: /Board & Resolution/i }).first();
      await dir.focusAndClick(step2, "Board & Print Target", { zoom: 1.48, preHoldMs: 580, afterMs: 420, zoomOutAfter: true, revealHoldMs: 1050 });
      const closeBtn = page.locator('.modal-box button', { hasText: /Close/i }).first();
      if (await closeBtn.isVisible().catch(() => false)) {
        await dir.focusAndClick(closeBtn, "Close Print Preview", { zoom: 1.46, preHoldMs: 500, afterMs: 360, zoomOutAfter: true, revealHoldMs: 450 });
      }

      await dir.beat(2, 3, "Sweep 3D-tilted ChArUco poses across 9-zone coverage grid");
      await dir.pause(1850);

      await dir.beat(3, 3, "Verify camera intrinsics, Brown-Conrady distortion & RMS");
      const step4 = page.locator('[data-workspace="calibration"] button', { hasText: /Distortion & Verify/i }).first();
      await dir.focusAndClick(step4, "Distortion & Verify", { zoom: 1.48, preHoldMs: 600, afterMs: 420, zoomOutAfter: true, revealHoldMs: 1350 });
    },
  },

  {
    name: "demo-robot-rig-mount",
    badge: "CALIBRATION · 3D ROBOT RIG & FLU MOUNT",
    run: async (page, dir, baseUrl) => {
      await page.goto(`${baseUrl}/#/board/${DEMO_BOARD_ID}?tab=calibration`);
      await page.waitForSelector('[data-workspace="calibration"] canvas', { timeout: 15000 });
      await page.waitForTimeout(1050);
      await dir.begin(540, 360);

      await dir.beat(1, 3, "Orbit 3D FRC swerve rig & switch Alliance bumpers");
      const rigCanvas = page.locator('[data-workspace="calibration"] canvas').first();
      await dir.dragCanvas(rigCanvas, 155, -24, { moveMs: 380, dragMs: 1450, afterMs: 260 });
      const blueBtn = page.locator('[data-workspace="calibration"] button', { hasText: /Blue Alliance/i }).first();
      if (await blueBtn.count()) {
        await dir.focusAndClick(blueBtn, "Blue Alliance Bumpers", { zoom: 1.46, preHoldMs: 580, afterMs: 380, zoomOutAfter: true, revealHoldMs: 750 });
      }

      await dir.beat(2, 3, "Enable Rotate gizmo & tune WPILib FLU camera pitch");
      const rotBtn = page.locator('[data-workspace="calibration"] button', { hasText: /Rotate \(R\)/i }).first();
      if (await rotBtn.count()) {
        await dir.focusAndClick(rotBtn, "Rotate Gizmo (R)", { zoom: 1.50, preHoldMs: 580, afterMs: 380, zoomOutAfter: false });
      }
      const numInputs = page.locator('[data-workspace="calibration"] input[type="number"]');
      if ((await numInputs.count()) >= 9) {
        const pitchIn = numInputs.nth(8);
        if (await pitchIn.isVisible().catch(() => false)) {
          await dir.focusAndClick(pitchIn, "Set Pitch -20° (FLU)", { zoom: 1.50, preHoldMs: 540, afterMs: 260, zoomOutAfter: false });
          await page.keyboard.press("Control+a");
          await dir.typeText("-20", 90);
          await page.keyboard.press("Enter");
          await dir.zoomOut(750);
        }
      } else {
        await dir.zoomOut(700);
      }

      await dir.beat(3, 3, "Save calibrated FLU mount extrinsics onto Raze");
      const saveBtn = page.locator('[data-workspace="calibration"] button', { hasText: /Save on/i }).first();
      if (await saveBtn.count()) {
        await dir.focusAndClick(saveBtn, "Save Mount to Board", { zoom: 1.46, preHoldMs: 580, afterMs: 420, zoomOutAfter: true, revealHoldMs: 1200 });
      } else {
        await dir.pause(1200);
      }
    },
  },

  {
    name: "demo-telemetry-grid",
    badge: "TELEMETRY GRID · LIVE MULTI-CHANNEL CHARTS",
    run: async (page, dir, baseUrl) => {
      await page.goto(`${baseUrl}/#/dashboard`);
      await waitAppReady(page);
      await page.locator("button", { hasText: /^Vision$/ }).first().waitFor({ state: "visible", timeout: 12000 });
      await page.waitForTimeout(700);
      await dir.begin(560, 320);

      await dir.beat(1, 3, "Monitor live Drive pose, Gyro & 30 Hz Bus Power grid");
      await dir.pause(1050);

      await dir.beat(2, 3, "Switch to Vision page & open Topics & Widgets drawer");
      const visionTab = page.locator("button", { hasText: /^Vision$/ }).first();
      await dir.focusAndClick(visionTab, "Vision Dashboard", { zoom: 1.48, preHoldMs: 580, afterMs: 400, zoomOutAfter: true, revealHoldMs: 900 });
      const topicsBtn = page.locator("button", { hasText: /Topics & Widgets|^Topics$/ }).first();
      if (await topicsBtn.count()) {
        await dir.focusAndClick(topicsBtn, "Topics & Widgets", { zoom: 1.48, preHoldMs: 560, afterMs: 380, zoomOutAfter: true, revealHoldMs: 900 });
      }

      await dir.beat(3, 3, "Inspect live multi-channel hardware charts & hover values");
      await page.goto(`${baseUrl}/#/board/${DEMO_BOARD_ID}?tab=hardware`);
      await page.waitForSelector("[data-panel-hardware] canvas", { timeout: 10000 }).catch(() => {});
      await dir.pause(550);
      const hwCanvas = page.locator("[data-panel-hardware] canvas").first();
      const hb = await dir.boxOf(hwCanvas);
      if (hb) {
        await dir.moveTo(hb.x + hb.width * 0.28, hb.y + hb.height * 0.50, 480, { followZoom: 1.32 });
        await dir.moveTo(hb.x + hb.width * 0.78, hb.y + hb.height * 0.42, 820, { followZoom: 1.32 });
      }
      await dir.zoomOut(1100);
    },
  },

  {
    name: "demo-led-studio",
    badge: "LED STUDIO · 16-LED RING AUTHORING",
    run: async (page, dir, baseUrl) => {
      await page.goto(`${baseUrl}/#/leds`);
      await waitAppReady(page);
      await page.locator(".main button", { hasText: /^Rainbow Wave$/ }).first().waitFor({ state: "visible", timeout: 12000 });
      await page.waitForTimeout(550);
      await dir.begin(620, 340);

      await dir.beat(1, 3, "Preview Rainbow Wave shader on the live 16-LED ring");
      await dir.pause(700);
      const rainbowBtn = page.locator(".main button", { hasText: /^Rainbow Wave$/ }).first();
      await dir.focusAndClick(rainbowBtn, "Rainbow Wave", { zoom: 1.48, preHoldMs: 600, afterMs: 400, zoomOutAfter: true, revealHoldMs: 1150 });

      await dir.beat(2, 3, "Switch to Alliance Split & inspect Timeline sequencer");
      const allianceBtn = page.locator(".main button", { hasText: /^Alliance Split$/ }).first();
      if (await allianceBtn.count()) {
        await dir.focusAndClick(allianceBtn, "Alliance Split", { zoom: 1.48, preHoldMs: 580, afterMs: 400, zoomOutAfter: true, revealHoldMs: 950 });
      }
      const timelineBtn = page.locator(".main button", { hasText: /Timeline/i }).first();
      if (await timelineBtn.count()) {
        await dir.focusAndClick(timelineBtn, "Timeline Sequencer", { zoom: 1.48, preHoldMs: 560, afterMs: 380, zoomOutAfter: true, revealHoldMs: 850 });
      }

      await dir.beat(3, 3, "Apply custom LED ring pattern live to Raze hardware");
      const applyBtn = page.locator(".main button", { hasText: /^Apply$/ }).first();
      if (await applyBtn.count()) {
        await dir.focusAndClick(applyBtn, "Apply to Raze Ring", { zoom: 1.48, preHoldMs: 600, afterMs: 420, zoomOutAfter: true, revealHoldMs: 1150 });
      } else {
        await dir.pause(1150);
      }
    },
  },

  {
    name: "demo-system-ota-slots",
    badge: "SYSTEM · A/B SLOTS, OTA & NT4",
    run: async (page, dir, baseUrl) => {
      await page.goto(`${baseUrl}/#/board/${DEMO_BOARD_ID}`);
      await page.waitForSelector('[data-ws="system"]', { timeout: 15000 });
      await page.waitForSelector("[data-imu-viewer] canvas", { timeout: 10000 }).catch(() => {});
      await page.waitForTimeout(600);
      await dir.begin(640, 300);

      await dir.beat(1, 3, "Open System ▾ dropdown → Updates & A/B OS Slots");
      await dir.focusAndClick(page.locator('[data-ws="system"]'), "System Menu", { zoom: 1.48, preHoldMs: 580, afterMs: 360, zoomOutAfter: false });
      await dir.focusAndClick(page.locator('[data-system-menu] [data-ws="slots"]'), "Updates & Slots", {
        zoom: 1.48,
        preHoldMs: 580,
        afterMs: 420,
        zoomOutAfter: true,
        revealHoldMs: 1100,
      });

      await dir.beat(2, 3, "Inspect atomic A/B slots, boot history & OTA uploader");
      const installBtn = page.locator(".main button", { hasText: /Install \/ Update OS/i }).first();
      if (await installBtn.count()) {
        await dir.highlightHover(installBtn, "Atomic OTA Uploader", { zoom: 1.48, holdMs: 850, zoomOutAfter: true, revealHoldMs: 550 });
      }

      await dir.beat(3, 3, "Configure static team IP & NetworkTables 4 bridge");
      await dir.focusAndClick(page.locator('[data-ws="system"]'), "System Menu", { zoom: 1.48, preHoldMs: 520, afterMs: 320, zoomOutAfter: false });
      await dir.focusAndClick(page.locator('[data-system-menu] [data-ws="orion"]'), "Network & NT4", {
        zoom: 1.48,
        preHoldMs: 580,
        afterMs: 420,
        zoomOutAfter: true,
        revealHoldMs: 1350,
      });
    },
  },

  {
    name: "demo-diagnostics-logs",
    badge: "SYSTEM · LOGS, TERMINAL & DIAGNOSTICS",
    run: async (page, dir, baseUrl) => {
      await page.goto(`${baseUrl}/#/board/${DEMO_BOARD_ID}`);
      await page.waitForSelector('[data-ws="system"]', { timeout: 15000 });
      await page.waitForSelector("[data-imu-viewer] canvas", { timeout: 10000 }).catch(() => {});
      await page.waitForTimeout(600);
      await dir.begin(640, 300);

      await dir.beat(1, 3, "Open System ▾ → live board Logs & filter by unit");
      await dir.focusAndClick(page.locator('[data-ws="system"]'), "System Menu", { zoom: 1.48, preHoldMs: 560, afterMs: 340, zoomOutAfter: false });
      await dir.focusAndClick(page.locator('[data-system-menu] [data-ws="logs"]'), "Live Board Logs", {
        zoom: 1.48,
        preHoldMs: 580,
        afterMs: 400,
        zoomOutAfter: true,
        revealHoldMs: 850,
      });
      const diagBtn = page.locator(".main button", { hasText: /Export Diagnostics/i }).first();
      await diagBtn.waitFor({ state: "visible", timeout: 5000 }).catch(() => {});

      await dir.beat(2, 3, "Export 1-click offline Diagnostics Bundle (.zip)");
      if (await diagBtn.isVisible().catch(() => false)) {
        await dir.highlightHover(diagBtn, "Export Diagnostics (.zip)", { zoom: 1.50, holdMs: 920, zoomOutAfter: true, revealHoldMs: 650 });
      } else {
        await dir.pause(1100);
      }

      await dir.beat(3, 3, "Open interactive board Terminal over Orion");
      await dir.focusAndClick(page.locator('[data-ws="system"]'), "System Menu", { zoom: 1.48, preHoldMs: 500, afterMs: 320, zoomOutAfter: false });
      await dir.focusAndClick(page.locator('[data-system-menu] [data-ws="terminal"]'), "Orion Terminal", {
        zoom: 1.48,
        preHoldMs: 580,
        afterMs: 420,
        zoomOutAfter: true,
        revealHoldMs: 1350,
      });
    },
  },
];

async function renderStudioChrome(studioPage, workflowBadge, steps, workDir) {
  const bgPng = join(workDir, "studio-bg.png");
  await studioPage.setContent(STUDIO_BG_HTML(workflowBadge), { waitUntil: "domcontentloaded" });
  await studioPage.screenshot({ path: bgPng, type: "png" });

  const rimPng = join(workDir, "studio-rim.png");
  await studioPage.setContent(STUDIO_RIM_HTML, { waitUntil: "domcontentloaded" });
  await studioPage.screenshot({ path: rimPng, type: "png", omitBackground: true });

  const pills = [];
  for (let i = 0; i < steps.length; i++) {
    const s = steps[i];
    const p = join(workDir, `pill_${i}.png`);
    await studioPage.setContent(STUDIO_PILL_HTML(s.num, s.text), { waitUntil: "domcontentloaded" });
    await studioPage.screenshot({ path: p, type: "png", omitBackground: true });
    pills.push({ path: p, start: s.start, end: s.end });
  }
  return { bgPng, rimPng, pills };
}

async function main() {
  const dataDir = mkdtempSync(join(targetRoot, "tmp-gif-bridge-"));
  const bridge = await startBridge(dataDir);

  const studioBrowser = await chromium.launch({ headless: true });
  const studioCtx = await studioBrowser.newContext({
    viewport: { width: STUDIO_W, height: STUDIO_H },
    colorScheme: "dark",
    deviceScaleFactor: 1,
  });
  const studioPage = await studioCtx.newPage();

  const selected = onlySet ? SCENARIOS.filter((s) => onlySet.has(s.name)) : SCENARIOS;
  if (selected.length === 0) {
    throw new Error(`No scenarios matched --only=${onlyArg}`);
  }

  const results = [];
  try {
    for (const scenario of selected) {
      console.log(`\n▶ Recording ${scenario.name}.gif (v2 Screen-Studio 20 FPS)...`);
      const workDir = mkdtempSync(join(targetRoot, "tmp-gif-"));
      const browser = await chromium.launch({
        headless: true,
        args: [
          "--use-gl=angle",
          "--use-angle=swiftshader",
          "--enable-webgl",
          "--ignore-gpu-blocklist",
        ],
      });
      const atlasCtx = await browser.newContext({
        viewport: { width: ATLAS_W, height: ATLAS_H },
        colorScheme: "dark",
        deviceScaleFactor: 1,
        recordVideo: { dir: workDir, size: { width: ATLAS_W, height: ATLAS_H } },
      });
      const tPageOpen = Date.now();
      const atlasPage = await atlasCtx.newPage();
      const videoHandle = atlasPage.video();
      const dir = new StudioDirector(atlasPage, tPageOpen);
      let timeline;
      try {
        await scenario.run(atlasPage, dir, bridge.url);
        timeline = await dir.finishTimeline();
      } finally {
        await atlasCtx.close();
        await browser.close();
      }
      try {
        const rawWebm = await videoHandle.path();
        const { bgPng, rimPng, pills } = await renderStudioChrome(studioPage, scenario.badge, timeline.steps, workDir);
        const outPath = join(outDir, `${scenario.name}.gif`);
        const sheetPath = sheetsDir ? join(sheetsDir, `${scenario.name}-sheet.png`) : null;
        const specPath = join(workDir, "spec.json");
        writeFileSync(
          specPath,
          JSON.stringify({
            rawWebm,
            bgPng,
            rimPng,
            pills,
            cameraEvents: timeline.cameraEvents,
            startOffsetFromOpen: timeline.startOffsetFromOpen,
            totalSec: timeline.totalSec,
            srcW: ATLAS_W,
            srcH: ATLAS_H,
            outPath,
            sheetPath,
            workDir,
            targetMinSec: 7.4,
            targetMaxSec: 8.4,
          }),
        );
        const jsonOut = execFileSync("python3", [composerPy, specPath], { encoding: "utf8" }).trim();
        const info = JSON.parse(jsonOut.split("\n").pop());
        results.push({ name: `${scenario.name}.gif`, ...info });
        console.log(
          `  ✓ ${scenario.name}.gif  ${info.width}x${info.height}  ${info.frames}f @ ${info.fps}fps (${info.durationSec}s)  ${(info.bytes / 1024).toFixed(1)} KB  [all=${info.allFrames} span=${JSON.stringify(info.beaconSpan)} beats=${JSON.stringify(info.beatsSeen)}]`,
        );
      } finally {
        rmSync(workDir, { recursive: true, force: true });
      }
    }
  } finally {
    await studioCtx.close();
    await studioBrowser.close();
    bridge.stop();
    rmSync(dataDir, { recursive: true, force: true });
  }

  console.log("\n=== Walkthrough GIF v2 Summary ===");
  let totalBytes = 0;
  for (const r of results) {
    totalBytes += r.bytes;
    console.log(
      `  ${r.name.padEnd(32)} ${STUDIO_W}x${STUDIO_H}  ${String(r.frames).padStart(3)}f @ ${String(r.fps).padStart(2)}fps  ${String(r.durationSec).padStart(4)}s  ${(r.bytes / 1024).toFixed(1).padStart(7)} KB`,
    );
  }
  console.log(`Total: ${results.length} GIFs, ${(totalBytes / (1024 * 1024)).toFixed(2)} MB`);
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
