#!/usr/bin/env node
// Cinema-grade v3 30.00 FPS Prometheus Atlas Walkthrough Video Generator.
//
// Architecture:
//   - Real hardware GPU Chromium (--use-gl=angle --use-angle=gl; asserts NOT SwiftShader)
//   - Deterministic 30.00 FPS lossless PNG frame capture via CDP Page.captureScreenshot
//     (ZERO Playwright recordVideo VP8 blur, ZERO dropped frames, ZERO resampling!)
//   - Real Three.js PBR 3D simulated FRC 2026 arena vision cameras (AprilTag Reef,
//     YOLOv8n Coral/Algae/Robot, dense 26k-pt Turbo 3D Depth, 3D-lit ChArUco 9x6 board)
//   - Screen-Studio dynamic camera zoom & mouse follow (1440x774 -> 1080x580 card inside
//     1120x672 studio frame with dedicated 38px bottom footer BELOW the Atlas card)
//   - High-contrast 38px cursor (+6px,+4px lower-right hover offset so button text stays
//     unobstructed), crimson halo, pre-click spotlight + dimming scrim + floating action chip
//   - Outputs crisp H.264 MP4s (apps/docs/public/media/demo-*.mp4) + companion 30 FPS
//     animated WebPs (/mnt/nvme-wd/agy/target/atlas/walkthrough-webp/demo-*.webp)
//
// Usage:
//   node apps/docs/scripts/capture-gifs.mjs
//   node apps/docs/scripts/capture-gifs.mjs --only demo-cameras-controls,demo-ai-models --inspect /path/to/inspect

import { spawn, execFileSync } from "node:child_process";
import { createRequire } from "node:module";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = dirname(fileURLToPath(import.meta.url));
const repoRoot = resolve(__dirname, "../../..");
const desktopDir = join(repoRoot, "apps/desktop");
const outDir = join(repoRoot, "apps/docs/public/media");
const composerPy = join(__dirname, "compose-studio-video.py");
const simEntry = join(__dirname, "sim-frc-camera.mjs");

const args = process.argv.slice(2);
const argVal = (flag) => {
  const i = args.indexOf(flag);
  return i >= 0 ? args[i + 1] : null;
};
const onlyArg = argVal("--only");
const onlySet = onlyArg ? new Set(onlyArg.split(",").map((s) => s.trim()).filter(Boolean)) : null;
const inspectDir = argVal("--inspect") || null;
const webpDir = argVal("--webp-dir") || "/mnt/nvme-wd/agy/target/atlas/walkthrough-webp";

const targetRoot = process.env.CARGO_TARGET_DIR || "/mnt/nvme-wd/agy/target/atlas";
const bridgeBin = process.env.ATLAS_UI_BRIDGE || join(targetRoot, "ui-bridge/atlas-ui-bridge");
const distDir = process.env.ATLAS_UI_DIST || join(desktopDir, "dist");
process.env.PLAYWRIGHT_BROWSERS_PATH ||= join(targetRoot, "ms-playwright");

if (!existsSync(bridgeBin)) throw new Error(`Missing atlas-ui-bridge binary at ${bridgeBin}`);
if (!existsSync(join(distDir, "index.html"))) throw new Error(`Missing built Atlas UI at ${distDir}`);

mkdirSync(outDir, { recursive: true });
mkdirSync(webpDir, { recursive: true });
if (inspectDir) mkdirSync(inspectDir, { recursive: true });

const requireFromDesktop = createRequire(join(desktopDir, "package.json"));
const { chromium } = requireFromDesktop("@playwright/test");

// Exact v3 HD Studio geometry (1120x672, 16-aligned for libx264 yuv420p)
const STUDIO_W = 1120;
const STUDIO_H = 672;
const CARD_X = 20;
const CARD_Y = 16;
const CARD_W = 1080;
const CARD_H = 608;
const HDR_H = 28;
const ATLAS_W = 1440; // 1.333x supersampled over 1080x580 card viewport
const ATLAS_H = 774;
const FPS = 30;
const DT = 1 / FPS;
const DEMO_BOARD_ID = "simulated:0123456789abcdef";

function buildSimFrcBundle() {
  const bundleOut = join(targetRoot, "tmp-sim-frc-bundle.js");
  execFileSync("bun", ["build", simEntry, "--target=browser", "--format=iife", "--outfile", bundleOut], {
    cwd: repoRoot,
    stdio: "pipe",
  });
  const js = readFileSync(bundleOut, "utf8");
  rmSync(bundleOut, { force: true });
  return js;
}

function startBridge(dataDir) {
  return new Promise((resolveReady, rejectReady) => {
    const child = spawn(
      bridgeBin,
      ["--dist", distDir, "--scene", "demo", "--port", "0", "--data", dataDir],
      { stdio: ["ignore", "pipe", "pipe"] },
    );
    let buf = "";
    let settled = false;
    const timer = setTimeout(() => {
      if (!settled) {
        settled = true;
        child.kill("SIGKILL");
        rejectReady(new Error("Timed out waiting for atlas-ui-bridge"));
      }
    }, 15000);
    child.stdout.on("data", (chunk) => {
      buf += chunk.toString();
      const m = buf.match(/http:\/\/127\.0\.0\.1:\d+/);
      if (m && !settled) {
        settled = true;
        clearTimeout(timer);
        resolveReady({
          url: m[0],
          stop: () => {
            try {
              child.kill("SIGTERM");
            } catch {}
          },
        });
      }
    });
    child.stderr.on("data", (chunk) => {
      buf += chunk.toString();
    });
    child.on("exit", (code) => {
      if (!settled) {
        settled = true;
        clearTimeout(timer);
        rejectReady(new Error(`atlas-ui-bridge exited early (${code}): ${buf}`));
      }
    });
  });
}

// ---------------------------------------------------------------------------
// Studio Chrome Layer Templates (1120x672 with dedicated 38px bottom footer)
// ---------------------------------------------------------------------------
const STUDIO_BG_HTML = (workflowBadge) => `<!doctype html>
<html><head><meta charset="utf-8"><style>
  * { box-sizing: border-box; margin: 0; padding: 0; }
  html, body {
    width: ${STUDIO_W}px; height: ${STUDIO_H}px; overflow: hidden;
    font-family: "Inter", "SF Pro Display", -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif;
    background:
      radial-gradient(ellipse 68% 58% at 14% 0%, rgba(225, 29, 72, 0.24) 0%, rgba(225, 29, 72, 0.05) 48%, transparent 72%),
      radial-gradient(ellipse 62% 52% at 88% 100%, rgba(190, 18, 60, 0.20) 0%, rgba(15, 23, 42, 0.08) 54%, transparent 76%),
      linear-gradient(155deg, #0c1018 0%, #070a10 52%, #110a11 100%);
    position: relative;
  }
  .grid {
    position: absolute; inset: 0;
    background-image:
      linear-gradient(rgba(148, 163, 184, 0.032) 1px, transparent 1px),
      linear-gradient(90deg, rgba(148, 163, 184, 0.032) 1px, transparent 1px);
    background-size: 32px 32px;
  }
  .shadow {
    position: absolute; left: ${CARD_X}px; top: ${CARD_Y}px; width: ${CARD_W}px; height: ${CARD_H}px;
    border-radius: 14px;
    box-shadow: 0 24px 58px rgba(0, 0, 0, 0.84), 0 0 0 1px rgba(255, 255, 255, 0.08), 0 0 42px rgba(225, 29, 72, 0.14);
    background: #0b0e14;
    overflow: hidden;
  }
  .hdr {
    height: ${HDR_H}px; width: 100%;
    background: linear-gradient(180deg, #171c27 0%, #10141d 100%);
    border-bottom: 1px solid rgba(255, 255, 255, 0.075);
    display: flex; align-items: center; justify-content: space-between;
    padding: 0 14px;
  }
  .hdr-l { display: flex; align-items: center; gap: 9px; }
  .dot {
    width: 7px; height: 7px; border-radius: 50%;
    background: #e11d48; box-shadow: 0 0 9px rgba(225, 29, 72, 0.95);
  }
  .brand { font-size: 10.5px; font-weight: 700; letter-spacing: 0.11em; color: #f1f5f9; }
  .sep { color: #475569; font-size: 11px; }
  .app { font-size: 10.5px; font-weight: 600; letter-spacing: 0.08em; color: #94a3b8; }
  .badge {
    font-family: "JetBrains Mono", ui-monospace, monospace;
    font-size: 9.5px; font-weight: 600; letter-spacing: 0.07em;
    color: #fecdd3; padding: 2px 10px; border-radius: 999px;
    background: rgba(225, 29, 72, 0.17); border: 1px solid rgba(225, 29, 72, 0.44);
  }
</style></head><body>
  <div class="grid"></div>
  <div class="shadow">
    <div class="hdr">
      <div class="hdr-l">
        <span class="dot"></span>
        <span class="brand">PROMETHEUS</span>
        <span class="sep">·</span>
        <span class="app">ATLAS</span>
      </div>
      <span class="badge">${workflowBadge}</span>
    </div>
  </div>
</body></html>`;

const STUDIO_RIM_HTML = `<!doctype html>
<html><head><meta charset="utf-8"><style>
  * { box-sizing: border-box; margin: 0; padding: 0; }
  html, body { width: ${STUDIO_W}px; height: ${STUDIO_H}px; background: transparent; overflow: hidden; }
  svg { width: ${STUDIO_W}px; height: ${STUDIO_H}px; display: block; }
</style></head><body>
  <svg viewBox="0 0 ${STUDIO_W} ${STUDIO_H}" xmlns="http://www.w3.org/2000/svg">
    <defs>
      <mask id="cut">
        <rect width="${STUDIO_W}" height="${STUDIO_H}" fill="white"/>
        <rect x="${CARD_X}" y="${CARD_Y}" width="${CARD_W}" height="${CARD_H}" rx="14" ry="14" fill="black"/>
      </mask>
      <linearGradient id="topGlow" x1="0" y1="0" x2="1" y2="0">
        <stop offset="0%" stop-color="#e11d48" stop-opacity="0"/>
        <stop offset="50%" stop-color="#fb7185" stop-opacity="0.72"/>
        <stop offset="100%" stop-color="#e11d48" stop-opacity="0"/>
      </linearGradient>
    </defs>
    <rect x="${CARD_X - 2}" y="${CARD_Y - 2}" width="${CARD_W + 4}" height="${CARD_H + 4}" fill="#090c13" mask="url(#cut)"/>
    <rect x="${CARD_X + 0.5}" y="${CARD_Y + 0.5}" width="${CARD_W - 1}" height="${CARD_H - 1}" rx="14" ry="14"
          fill="none" stroke="rgba(255,255,255,0.13)" stroke-width="1"/>
    <rect x="${CARD_X + 180}" y="${CARD_Y}" width="${CARD_W - 360}" height="1.5" fill="url(#topGlow)"/>
  </svg>
</body></html>`;

// Dedicated 38px Studio Footer Pill BELOW the Atlas card (y=628..666) — ZERO UI overlap!
const STUDIO_PILL_HTML = (stepNum, stepText) => `<!doctype html>
<html><head><meta charset="utf-8"><style>
  * { box-sizing: border-box; margin: 0; padding: 0; }
  html, body {
    width: ${STUDIO_W}px; height: ${STUDIO_H}px; background: transparent; overflow: hidden;
    font-family: "Inter", "SF Pro Display", -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif;
  }
  .footer-bar {
    position: absolute; left: 0; right: 0; bottom: 8px; height: 36px;
    display: flex; align-items: center; justify-content: center;
  }
  .pill {
    display: inline-flex; align-items: center; gap: 11px;
    padding: 6px 18px 6px 10px; border-radius: 999px;
    background: rgba(12, 16, 24, 0.94);
    border: 1px solid rgba(251, 113, 133, 0.36);
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.55), inset 0 1px 0 rgba(255, 255, 255, 0.08);
    max-width: ${CARD_W - 40}px;
  }
  .num {
    font-family: "JetBrains Mono", ui-monospace, monospace;
    font-size: 10.5px; font-weight: 700; letter-spacing: 0.05em;
    color: #fff; background: linear-gradient(135deg, #e11d48 0%, #be123c 100%);
    padding: 2px 9px; border-radius: 999px;
    box-shadow: 0 0 12px rgba(225, 29, 72, 0.55);
    flex-shrink: 0;
  }
  .txt {
    font-size: 12.5px; font-weight: 500; color: #f1f5f9;
    letter-spacing: 0.005em; white-space: nowrap;
  }
</style></head><body>
  <div class="footer-bar">
    <div class="pill"><span class="num">${stepNum}</span><span class="txt">${stepText}</span></div>
  </div>
</body></html>`;

// ---------------------------------------------------------------------------
// Deterministic Studio Overlay (38px cursor, crimson halo, pre-click spotlight
// + dimming scrim + floating action chip + deterministic 30 FPS dual ripples)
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
        position: fixed; inset: 0; pointer-events: none; z-index: 2147483647; overflow: hidden;
        font-family: "Inter", "SF Pro Display", -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif;
      }
      #pd-target-spotlight {
        position: fixed; left: 0; top: 0; width: 0; height: 0; border-radius: 9px;
        border: 2.5px solid #fb7185;
        box-shadow:
          0 0 0 5px rgba(225, 29, 72, 0.34),
          0 0 26px rgba(225, 29, 72, 0.78),
          0 0 0 3000px rgba(5, 8, 14, 0.32);
        opacity: 0;
      }
      #pd-target-spotlight.flash {
        border-color: #ffffff;
        box-shadow:
          0 0 0 8px rgba(251, 113, 133, 0.65),
          0 0 36px rgba(225, 29, 72, 0.95),
          0 0 0 3000px rgba(5, 8, 14, 0.36);
      }
      #pd-action-chip {
        position: fixed; left: 0; top: 0; padding: 4px 12px; border-radius: 999px;
        background: rgba(9, 12, 18, 0.94); border: 1px solid rgba(251, 113, 133, 0.72);
        color: #fff1f2;
        font-family: "JetBrains Mono", "Fira Code", ui-monospace, monospace;
        font-size: 11px; font-weight: 700; letter-spacing: 0.03em; white-space: nowrap;
        box-shadow: 0 8px 22px rgba(0, 0, 0, 0.70), 0 0 14px rgba(225, 29, 72, 0.42);
        opacity: 0;
      }
      #pd-cursor-halo {
        position: fixed; left: 0; top: 0; width: 34px; height: 34px;
        margin-left: -17px; margin-top: -17px; border-radius: 50%;
        border: 2px solid rgba(251, 113, 133, 0.68);
        background: radial-gradient(circle, rgba(225, 29, 72, 0.24) 0%, rgba(225, 29, 72, 0.04) 68%, transparent 100%);
        box-shadow: 0 0 14px rgba(225, 29, 72, 0.55);
        transform: translate3d(-120px, -120px, 0);
      }
      #pd-cursor-halo.drag {
        width: 46px; height: 46px; margin-left: -23px; margin-top: -23px;
        border: 2.5px dashed #fb7185;
        background: radial-gradient(circle, rgba(225, 29, 72, 0.32) 0%, transparent 72%);
      }
      #pd-cursor {
        position: fixed; left: 0; top: 0; width: 38px; height: 38px;
        margin-left: -3px; margin-top: -2px;
        transform: translate3d(-120px, -120px, 0);
        filter: drop-shadow(0 4px 10px rgba(0, 0, 0, 0.85)) drop-shadow(0 0 8px rgba(225, 29, 72, 0.40));
      }
      #pd-cursor svg { width: 38px; height: 38px; display: block; transform-origin: 4px 3px; }
      #pd-cursor.down svg { transform: scale(0.78); }
      .pd-ripple-det {
        position: fixed; left: 0; top: 0; border-radius: 50%; pointer-events: none;
        border: 3px solid #fb7185;
        box-shadow: 0 0 22px rgba(225, 29, 72, 0.85), inset 0 0 12px rgba(251, 113, 133, 0.35);
      }
    `;
    document.head.appendChild(style);

    const root = document.createElement("div");
    root.id = "pd-studio-overlay";
    root.innerHTML = `
      <div id="pd-target-spotlight"></div>
      <div id="pd-action-chip"></div>
      <div id="pd-cursor-halo"></div>
      <div id="pd-cursor">
        <svg viewBox="0 0 32 32" fill="none" xmlns="http://www.w3.org/2000/svg">
          <path d="M5 3.5L5 25.5L11.2 19.8L15.6 28.6L19.4 26.8L15.0 18.2L23.2 18.2L5 3.5Z"
                fill="#FFFFFF" stroke="#090C12" stroke-width="2.4" stroke-linejoin="round"/>
        </svg>
      </div>
    `;
    document.body.appendChild(root);

    const spotlight = document.getElementById("pd-target-spotlight");
    const chip = document.getElementById("pd-action-chip");
    const halo = document.getElementById("pd-cursor-halo");
    const cur = document.getElementById("pd-cursor");

    const ripples = [];

    window.__pdDirector = {
      setPos(x, y, pressed = false, dragging = false) {
        halo.style.transform = `translate3d(${x}px, ${y}px, 0)`;
        cur.style.transform = `translate3d(${x}px, ${y}px, 0)`;
        cur.classList.toggle("down", pressed);
        halo.classList.toggle("drag", dragging);
      },
      setSpotlight(rect, label, opacity, flash = false) {
        if (!rect || opacity <= 0.005) {
          spotlight.style.opacity = "0";
          spotlight.classList.remove("flash");
          chip.style.opacity = "0";
          return;
        }
        const pad = 7;
        spotlight.style.left = `${rect.x - pad}px`;
        spotlight.style.top = `${rect.y - pad}px`;
        spotlight.style.width = `${rect.width + pad * 2}px`;
        spotlight.style.height = `${rect.height + pad * 2}px`;
        spotlight.style.opacity = String(opacity);
        spotlight.classList.toggle("flash", flash);

        if (label) {
          chip.textContent = `▸ ${label}`;
          const placeAbove = rect.y > 76 && rect.y + rect.height > window.innerHeight - 135;
          const cx = Math.max(18, Math.min(window.innerWidth - 270, rect.x + rect.width * 0.5 - 78));
          const cy = placeAbove ? Math.max(12, rect.y - 40) : Math.min(window.innerHeight - 40, rect.y + rect.height + 16);
          chip.style.left = `${cx}px`;
          chip.style.top = `${cy}px`;
          chip.style.opacity = String(opacity);
        } else {
          chip.style.opacity = "0";
        }
      },
      spawnDualRipples(x, y, tNow) {
        for (const [delay, dur, maxD, color] of [
          [0.0, 0.52, 74, "#fb7185"],
          [0.11, 0.56, 94, "#fda4af"],
        ]) {
          const el = document.createElement("div");
          el.className = "pd-ripple-det";
          el.style.borderColor = color;
          root.appendChild(el);
          ripples.push({ el, x, y, t0: tNow + delay, dur, maxD });
        }
      },
      renderRipplesAt(tNow) {
        for (let i = ripples.length - 1; i >= 0; i--) {
          const r = ripples[i];
          const age = tNow - r.t0;
          if (age < 0) {
            r.el.style.opacity = "0";
            continue;
          }
          if (age >= r.dur) {
            r.el.remove();
            ripples.splice(i, 1);
            continue;
          }
          const u = age / r.dur;
          const ease = 1 - Math.pow(1 - u, 3);
          const d = 14 + (r.maxD - 14) * ease;
          r.el.style.width = `${d}px`;
          r.el.style.height = `${d}px`;
          r.el.style.left = `${r.x - d * 0.5}px`;
          r.el.style.top = `${r.y - d * 0.5}px`;
          r.el.style.opacity = String((1 - u) * 0.95);
        }
      },
    };
  });
}

function easeInOutCubic(t) {
  return t < 0.5 ? 4 * t * t * t : 1 - Math.pow(-2 * t + 2, 3) / 2;
}

class DeterministicDirector {
  constructor(page, cdp, framesDir, { hasSimCamera = false, hasRealTimeAnim = false } = {}) {
    this.page = page;
    this.cdp = cdp;
    this.framesDir = framesDir;
    this.hasSimCamera = hasSimCamera;
    this.hasRealTimeAnim = hasRealTimeAnim;

    this.curX = ATLAS_W * 0.5;
    this.curY = ATLAS_H * 0.5;
    this.curZoom = 1.0;
    this.curFx = ATLAS_W * 0.5;
    this.curFy = ATLAS_H * 0.5;
    this.curBeatIdx = 0;

    this.steps = [];
    this.frameMeta = [];
    this.simTime = 0;
    this.frameIdx = 0;
  }

  async begin(x = 680, y = 370) {
    await installStudioOverlay(this.page);
    this.curX = x;
    this.curY = y;
    this.curZoom = 1.0;
    this.curFx = ATLAS_W * 0.5;
    this.curFy = ATLAS_H * 0.5;
    await this.page.mouse.move(x, y);
    await this.page.evaluate(([px, py]) => window.__pdDirector?.setPos(px, py, false, false), [x, y]);
  }

  beat(idx, total, text) {
    const num = `${String(idx).padStart(2, "0")} / ${String(total).padStart(2, "0")}`;
    this.steps.push({ num, text });
    this.curBeatIdx = this.steps.length - 1;
    console.log(`    [${idx}/${total}] ${text}`);
  }

  async stepFrame({ motion = false, settleRafs = 1 } = {}) {
    this.simTime += DT;
    const t = this.simTime;

    const simVisible = await this.page.evaluate(
      ([simT, hasSim, rafs]) =>
        new Promise((resolve) => {
          if (hasSim && window.__pdFrcSim) {
            window.__pdFrcSim.renderAt(simT);
          }
          if (window.__pdDirector) {
            window.__pdDirector.renderRipplesAt(simT);
          }
          const step = (rem) => {
            if (rem <= 0) {
              const c = hasSim ? document.querySelector("canvas[data-pd-sim]") : null;
              const vis = Boolean(c && c.offsetWidth > 80 && c.offsetHeight > 60);
              resolve(vis);
            } else {
              requestAnimationFrame(() => step(rem - 1));
            }
          };
          step(rafs);
        }),
      [t, this.hasSimCamera, settleRafs],
    );

    if (this.hasRealTimeAnim && !this.hasSimCamera) {
      // Allow live Atlas WebGL/IMU/chart/LED-ring timers to tick smoothly between frames
      await this.page.waitForTimeout(16);
    }

    const { data } = await this.cdp.send("Page.captureScreenshot", { format: "png" });
    const fpath = join(this.framesDir, `frame_${String(this.frameIdx).padStart(4, "0")}.png`);
    writeFileSync(fpath, Buffer.from(data, "base64"));

    this.frameMeta.push({
      zoom: Number(this.curZoom.toFixed(4)),
      fx: Number(this.curFx.toFixed(1)),
      fy: Number(this.curFy.toFixed(1)),
      beatIdx: this.curBeatIdx,
      motion: Boolean(motion || simVisible),
    });
    this.frameIdx += 1;
  }

  async holdFrames(nFrames, { motion = false } = {}) {
    for (let i = 0; i < nFrames; i++) {
      await this.stepFrame({ motion });
    }
  }

  async zoomOut(nFrames = 26) {
    this.curZoom = 1.0;
    this.curFx = ATLAS_W * 0.5;
    this.curFy = ATLAS_H * 0.5;
    for (let i = 0; i < nFrames; i++) {
      await this.stepFrame({ motion: i < 16 });
    }
  }

  async moveTo(tx, ty, nFrames = 18, { followZoom = null } = {}) {
    const sx = this.curX;
    const sy = this.curY;
    const dx = tx - sx;
    const dy = ty - sy;
    const dist = Math.hypot(dx, dy);
    const arc = Math.min(42, dist * 0.14) * (dx >= 0 ? -1 : 1);
    const nx = dist > 1 ? -dy / dist : 0;
    const ny = dist > 1 ? dx / dist : 0;
    const cx = (sx + tx) / 2 + nx * arc;
    const cy = (sy + ty) / 2 + ny * arc;
    const zStart = this.curZoom;
    const zEnd = followZoom ?? this.curZoom;

    for (let i = 1; i <= nFrames; i++) {
      const u = easeInOutCubic(i / nFrames);
      const v = 1 - u;
      const px = v * v * sx + 2 * v * u * cx + u * u * tx;
      const py = v * v * sy + 2 * v * u * cy + u * u * ty;
      await this.page.mouse.move(px, py);
      await this.page.evaluate(([x, y]) => window.__pdDirector?.setPos(x, y, false, false), [px, py]);
      if (followZoom !== null) {
        this.curZoom = zStart + (zEnd - zStart) * u;
        this.curFx = px;
        this.curFy = py;
      }
      await this.stepFrame({ motion: i > 1 && i < nFrames - 1 });
    }
    this.curX = tx;
    this.curY = ty;
    if (followZoom !== null) {
      this.curZoom = zEnd;
      this.curFx = tx;
      this.curFy = ty;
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

  // Screen-Studio signature move at locked 30.00 FPS:
  // 1. Glide cursor smoothly to lower-right hover point (+6px, +4px so text stays unobstructed!) while zooming in
  // 2. Fade in vivid crimson spotlight + dimming scrim + floating action chip and hold ~0.55s
  // 3. Visible press + flash + deterministic dual concentric crimson ripples + real Playwright click
  // 4. Fade spotlight out cleanly and optionally ease camera smoothly back out to 1.0x!
  async focusAndClick(
    locator,
    chipLabel,
    { zoom = 1.44, moveFrames = 21, preHoldFrames = 19, afterFrames = 12, zoomOutAfter = true, revealFrames = 32 } = {},
  ) {
    const box = await this.boxOf(locator);
    if (!box) return false;

    // Click exact button center, but hover cursor slightly lower-right (+6,+4) so label stays 100% legible!
    const cx = box.x + box.width * 0.5;
    const cy = box.y + box.height * 0.5;
    const hx = Math.min(box.x + box.width - 4, cx + 6);
    const hy = Math.min(box.y + box.height - 3, cy + 4);

    // 1. Smooth cursor glide + dynamic camera zoom
    await this.moveTo(hx, hy, moveFrames, { followZoom: zoom });

    // 2. Smooth 5-frame spotlight fade-in + calm pre-click hold
    const fadeIn = 5;
    for (let i = 1; i <= preHoldFrames; i++) {
      const op = Math.min(1, i / fadeIn);
      await this.page.evaluate(
        ([rect, label, o]) => window.__pdDirector?.setSpotlight(rect, label, o, false),
        [box, chipLabel, op],
      );
      await this.stepFrame({ motion: i <= fadeIn });
    }

    // 3. Click press + flash + dual concentric crimson ripples + real Playwright click!
    await this.page.evaluate(
      ([px, py, rect, label, tNow]) => {
        window.__pdDirector?.setPos(px, py, true, false);
        window.__pdDirector?.setSpotlight(rect, label, 1.0, true);
        window.__pdDirector?.spawnDualRipples(px, py, tNow);
      },
      [hx, hy, box, chipLabel, this.simTime],
    );
    await this.page.mouse.click(cx, cy);
    await this.stepFrame({ motion: true, settleRafs: 2 });
    await this.stepFrame({ motion: true });
    await this.stepFrame({ motion: true });

    // Release press & settle reaction while ripples expand smoothly
    await this.page.evaluate(
      ([px, py, rect, label]) => {
        window.__pdDirector?.setPos(px, py, false, false);
        window.__pdDirector?.setSpotlight(rect, label, 0.85, false);
      },
      [hx, hy, box, chipLabel],
    );
    for (let i = 0; i < Math.max(3, afterFrames - 3); i++) {
      const fadeOut = Math.max(0, 0.85 * (1 - (i + 1) / Math.max(3, afterFrames - 3)));
      await this.page.evaluate(
        ([rect, label, o]) => window.__pdDirector?.setSpotlight(rect, label, o, false),
        [box, chipLabel, fadeOut],
      );
      await this.stepFrame({ motion: true });
    }
    await this.page.evaluate(() => window.__pdDirector?.setSpotlight(null, "", 0, false));

    // 4. Optionally ease camera smoothly back out to 1.0x full screen
    if (zoomOutAfter) {
      await this.zoomOut(revealFrames);
    } else {
      await this.holdFrames(5, { motion: false });
    }
    return true;
  }

  async highlightHover(
    locator,
    chipLabel,
    { zoom = 1.44, moveFrames = 21, holdFrames = 26, zoomOutAfter = true, revealFrames = 24 } = {},
  ) {
    const box = await this.boxOf(locator);
    if (!box) return false;
    const hx = Math.min(box.x + box.width - 4, box.x + box.width * 0.5 + 6);
    const hy = Math.min(box.y + box.height - 3, box.y + box.height * 0.5 + 4);
    await this.moveTo(hx, hy, moveFrames, { followZoom: zoom });

    for (let i = 1; i <= holdFrames; i++) {
      const op = i <= 5 ? i / 5 : i > holdFrames - 4 ? Math.max(0, (holdFrames - i) / 4) : 1.0;
      await this.page.evaluate(
        ([rect, label, o]) => window.__pdDirector?.setSpotlight(rect, label, o, false),
        [box, chipLabel, op],
      );
      await this.stepFrame({ motion: i <= 5 || i > holdFrames - 4 });
    }
    await this.page.evaluate(() => window.__pdDirector?.setSpotlight(null, "", 0, false));

    if (zoomOutAfter) {
      await this.zoomOut(revealFrames);
    }
    return true;
  }

  async dragCanvas(locator, dx, dy, { moveFrames = 13, dragFrames = 44, afterFrames = 10, simDepthOrbit = false } = {}) {
    const box = await this.boxOf(locator);
    if (!box) return false;
    const sx = box.x + box.width * 0.48;
    const sy = box.y + box.height * 0.52;
    await this.moveTo(sx, sy, moveFrames, { followZoom: 1.0 });

    if (!simDepthOrbit) {
      await this.page.mouse.down();
    }
    await this.page.evaluate(([px, py]) => window.__pdDirector?.setPos(px, py, true, true), [sx, sy]);

    let prevU = 0;
    for (let i = 1; i <= dragFrames; i++) {
      const u = easeInOutCubic(i / dragFrames);
      const px = sx + dx * u;
      const py = sy + dy * u;
      if (!simDepthOrbit) {
        await this.page.mouse.move(px, py);
      }
      await this.page.evaluate(
        ([x, y, dYaw, dPitch, useSim]) => {
          window.__pdDirector?.setPos(x, y, true, true);
          if (useSim && window.__pdFrcSim) {
            window.__pdFrcSim.state.orbitYaw += dYaw;
            window.__pdFrcSim.state.orbitPitch = Math.max(0.14, Math.min(0.95, window.__pdFrcSim.state.orbitPitch + dPitch));
          }
        },
        [px, py, (u - prevU) * 1.25, (u - prevU) * -0.10, simDepthOrbit],
      );
      prevU = u;
      await this.stepFrame({ motion: true, settleRafs: 1 });
    }

    if (!simDepthOrbit) {
      await this.page.mouse.up();
    }
    this.curX = sx + dx;
    this.curY = sy + dy;
    await this.page.evaluate(([px, py]) => window.__pdDirector?.setPos(px, py, false, false), [this.curX, this.curY]);
    await this.holdFrames(afterFrames, { motion: false });
    return true;
  }

  async typeText(text, framesPerChar = 3) {
    for (const ch of text) {
      await this.page.keyboard.type(ch);
      await this.holdFrames(framesPerChar, { motion: true });
    }
  }
}

async function waitAppReady(page) {
  await page.waitForSelector("aside.side a.nav .dot", { timeout: 15000 });
  await page.waitForFunction(() => document.querySelectorAll("aside.side a.nav .dot").length >= 5, { timeout: 15000 });
  await page.waitForTimeout(350);
}

async function mountSimCamera(page, simBundleJs, mode) {
  await page.addScriptTag({ content: simBundleJs });
  await page.evaluate((m) => window.__pdFrcSim?.mount(m), mode);
  await page.waitForTimeout(120);
}

// ---------------------------------------------------------------------------
// 12 Calm, Unhurried 3-Beat Walkthroughs @ Locked 30.00 FPS (~8.0-9.0s each)
// ---------------------------------------------------------------------------
const SCENARIOS = [
  {
    name: "demo-fleet-overview",
    badge: "FLEET · OVERVIEW & QUICK JUMP",
    hasRealTimeAnim: true,
    run: async (page, dir, baseUrl) => {
      await page.goto(`${baseUrl}/#/devices`);
      await waitAppReady(page);
      await page.locator(".main").getByText("bench-a").first().waitFor({ state: "visible", timeout: 12000 });
      await page.waitForTimeout(350);
      await dir.begin(700, 360);

      dir.beat(1, 3, "Select Raze from the live fleet sidebar");
      await dir.holdFrames(14);
      const benchRow = page.locator("aside.side a.nav", { hasText: /bench-a/i }).first();
      await dir.focusAndClick(benchRow, "Open bench-a Cockpit", { zoom: 1.44, revealFrames: 24 });
      await page.waitForSelector("[data-imu-viewer] canvas", { timeout: 10000 }).catch(() => {});

      dir.beat(2, 3, "Orbit live 3D IMU pose & pulse Locate LED ring");
      const imuCanvas = page.locator("[data-imu-viewer] canvas").first();
      await dir.dragCanvas(imuCanvas, 185, -38, { moveFrames: 12, dragFrames: 42, afterFrames: 8 });
      const locateBtn = page.locator(".main button", { hasText: /^Locate$/ }).first();
      if (await locateBtn.count()) {
        await dir.focusAndClick(locateBtn, "Locate LED Pulse", { zoom: 1.46, preHoldFrames: 14, afterFrames: 8, zoomOutAfter: false });
      }

      dir.beat(3, 3, "Jump anywhere instantly with Ctrl+K Quick Jump");
      const searchBtn = page.locator("button", { hasText: /Search devices/i }).first();
      if (await searchBtn.count()) {
        await dir.focusAndClick(searchBtn, "Ctrl+K Quick Jump", { zoom: 1.40, preHoldFrames: 14, afterFrames: 8, zoomOutAfter: true, revealFrames: 14 });
      } else {
        await page.keyboard.press("Control+k");
        await dir.zoomOut(14);
      }
      await dir.typeText("depth", 3);
      await dir.holdFrames(24);
    },
  },

  {
    name: "demo-cameras-controls",
    badge: "CAMERAS & PIPELINES · SIMPLE VIEW",
    simMode: "apriltag",
    run: async (page, dir, baseUrl, simBundleJs) => {
      await page.goto(`${baseUrl}/#/board/${DEMO_BOARD_ID}?tab=pipelines`);
      await page.waitForSelector('[data-workspace="pipelines"] button:has-text("Models")', { timeout: 15000 });
      await mountSimCamera(page, simBundleJs, "apriltag");
      await dir.begin(690, 380);

      dir.beat(1, 3, "Inspect 120 FPS FRC AprilTag stream & toggle Overlay");
      await dir.holdFrames(24, { motion: true });
      const overlayBtn = page.locator('[data-workspace="pipelines"] button', { hasText: /^Overlay$/ }).first();
      await dir.focusAndClick(overlayBtn, "Toggle Overlay / Raw", { zoom: 1.45, revealFrames: 24 });

      dir.beat(2, 3, "Tune Quad Decimate live in Pipeline Controls");
      const rangeInput = page.locator('[data-pipeline-simple-io] input[type="range"]').first();
      if (await rangeInput.count()) {
        await dir.focusAndClick(rangeInput, "Tune Quad Decimate", { zoom: 1.46, revealFrames: 22 });
      }

      dir.beat(3, 3, "Switch active vision pipeline with 1 click");
      const activateBtn = page.locator('[data-workspace="pipelines"] button', { hasText: /^Activate$/ }).first();
      if (await activateBtn.count()) {
        await dir.focusAndClick(activateBtn, "Activate Pipeline", { zoom: 1.45, revealFrames: 30 });
      } else {
        await dir.holdFrames(30, { motion: true });
      }
    },
  },

  {
    name: "demo-pipeline-graph",
    badge: "CAMERAS & PIPELINES · GRAPH EDITOR",
    simMode: "apriltag",
    run: async (page, dir, baseUrl, simBundleJs) => {
      await page.goto(`${baseUrl}/#/board/${DEMO_BOARD_ID}?tab=pipelines`);
      await page.waitForSelector('[data-pipe-mode="graph"]', { timeout: 15000 });
      await page.locator('[data-workspace="pipelines"] button', { hasText: /^Models$/ }).first().waitFor({ state: "visible", timeout: 12000 });
      await mountSimCamera(page, simBundleJs, "apriltag");
      await dir.begin(680, 360);

      dir.beat(1, 3, "Switch from Simple View to visual DAG Graph Editor");
      await dir.holdFrames(20, { motion: true });
      await dir.focusAndClick(page.locator('[data-pipe-mode="graph"]'), "Graph Editor", { zoom: 1.48, revealFrames: 28 });

      dir.beat(2, 3, "Auto-arrange typed DAG nodes & enable Heatmap profiler");
      const heatBtn = page.locator('[data-workspace="pipelines"] button', { hasText: /^Heat$/ }).first();
      if (await heatBtn.count()) {
        await dir.focusAndClick(heatBtn, "Microsecond Heatmap", { zoom: 1.48, revealFrames: 26 });
      }

      dir.beat(3, 3, "Open live inline Preview alongside the node graph");
      const previewBtn = page.locator('[data-workspace="pipelines"] button', { hasText: /^Preview$/ }).first();
      if (await previewBtn.count()) {
        await dir.focusAndClick(previewBtn, "Toggle Live Preview", { zoom: 1.46, revealFrames: 32 });
      } else {
        await dir.holdFrames(32, { motion: true });
      }
    },
  },

  {
    name: "demo-ai-models",
    badge: "AI VISION · TFLITE MODELS & INFERENCE",
    simMode: "ai-models",
    run: async (page, dir, baseUrl, simBundleJs) => {
      await page.goto(`${baseUrl}/#/board/${DEMO_BOARD_ID}?tab=pipelines`);
      await page.waitForSelector('[data-workspace="pipelines"] button:has-text("Models")', { timeout: 15000 });
      await mountSimCamera(page, simBundleJs, "ai-models");
      await dir.begin(690, 380);

      dir.beat(1, 3, "Open on-device AI Model Manager (/data/models)");
      await dir.holdFrames(24, { motion: true });
      const modelsBtn = page.locator('[data-workspace="pipelines"] button', { hasText: /^Models$/ }).first();
      await dir.focusAndClick(modelsBtn, "Open Models Manager", { zoom: 1.48, revealFrames: 18 });
      await page.locator("[data-model-run]").first().waitFor({ state: "visible", timeout: 6000 }).catch(() => {});

      dir.beat(2, 3, "Deploy YOLOv8n INT8 game-piece model with 1 click");
      const runBtn = page.locator("[data-model-run]").first();
      if (await runBtn.isVisible().catch(() => false)) {
        await dir.focusAndClick(runBtn, "Run YOLOv8n on Camera", { zoom: 1.44, revealFrames: 20 });
      }
      const doneBtn = page.locator("[data-models-modal] button", { hasText: /^Done$/ }).first();
      if (await doneBtn.isVisible().catch(() => false)) {
        await dir.focusAndClick(doneBtn, "Return to Live Feed", { zoom: 1.38, preHoldFrames: 10, afterFrames: 6, revealFrames: 14 });
      }

      dir.beat(3, 3, "Monitor live Coral, Algae & Robot detections at 120 FPS");
      await dir.holdFrames(44, { motion: true });
    },
  },

  {
    name: "demo-results-localization",
    badge: "RESULTS · 3D FIELD & LOCALIZATION",
    hasRealTimeAnim: true,
    run: async (page, dir, baseUrl) => {
      await page.goto(`${baseUrl}/#/board/${DEMO_BOARD_ID}?tab=results`);
      await page.waitForSelector('[data-results-pane="field"] canvas', { timeout: 15000 });
      await page.waitForTimeout(700);
      await dir.begin(640, 390);

      dir.beat(1, 3, "Orbit the live 2026 FRC 3D field & AprilTag rays");
      await dir.holdFrames(14);
      const canvas = page.locator('[data-results-pane="field"] canvas').first();
      await dir.dragCanvas(canvas, -195, -36, { moveFrames: 12, dragFrames: 46, afterFrames: 10 });

      dir.beat(2, 3, "Switch viewpoints: Robot Space & AprilTag Space");
      const robotBtn = page.locator('[data-workspace="field"] button', { hasText: /^Robot$/ }).first();
      await dir.focusAndClick(robotBtn, "Robot Space", { zoom: 1.46, preHoldFrames: 14, afterFrames: 8, revealFrames: 22 });
      const tagBtn = page.locator('[data-workspace="field"] button', { hasText: /^Tag$/ }).first();
      if (await tagBtn.count()) {
        await dir.focusAndClick(tagBtn, "AprilTag Space", { zoom: 1.46, preHoldFrames: 14, afterFrames: 8, revealFrames: 22 });
      }

      dir.beat(3, 3, "Preview Camera POV & return to full 3D Field");
      const povBtn = page.locator('[data-workspace="field"] button', { hasText: /^Camera POV$/ }).first();
      if (await povBtn.count()) {
        await dir.focusAndClick(povBtn, "Camera POV", { zoom: 1.46, preHoldFrames: 14, afterFrames: 8, revealFrames: 28 });
      }
    },
  },

  {
    name: "demo-results-depth3d",
    badge: "RESULTS · 3D DEPTH & SPLIT VIEW",
    simMode: "depth3d",
    run: async (page, dir, baseUrl, simBundleJs) => {
      await page.goto(`${baseUrl}/#/board/${DEMO_BOARD_ID}?tab=results`);
      await page.waitForSelector('[data-results-mode="depth"]', { timeout: 15000 });
      await page.locator('[data-results-mode="depth"]').click();
      await page.waitForSelector('[data-workspace="depth3d"]', { timeout: 12000 });
      await mountSimCamera(page, simBundleJs, "depth3d");
      await dir.begin(660, 380);

      dir.beat(1, 3, "Inspect metric Turbo Depth Overlay over the FRC arena");
      await dir.holdFrames(32, { motion: true });

      dir.beat(2, 3, "Switch to 3D Point Cloud & orbit FRC Reef + Swerve Robot");
      const cloudBtn = page.locator('[data-workspace="depth3d"] button', { hasText: /3D Point Cloud/i }).first();
      if (await cloudBtn.count()) {
        await dir.focusAndClick(cloudBtn, "3D Point Cloud", { zoom: 1.46, revealFrames: 18 });
      }
      const depthStage = page.locator('[data-workspace="depth3d"] canvas[data-pd-sim^="depth3d"]').first();
      await dir.dragCanvas(depthStage, 200, -32, { moveFrames: 12, dragFrames: 48, afterFrames: 10, simDepthOrbit: true });

      dir.beat(3, 3, "Compare 3D Field & 3D Depth side-by-side in Split mode");
      await dir.focusAndClick(page.locator('[data-results-mode="split"]'), "Split 3D Field + Depth", {
        zoom: 1.46,
        revealFrames: 34,
      });
    },
  },

  {
    name: "demo-calibration-charuco",
    badge: "CALIBRATION · CHARUCO INTRINSICS",
    simMode: "charuco",
    run: async (page, dir, baseUrl, simBundleJs) => {
      await page.goto(`${baseUrl}/#/board/${DEMO_BOARD_ID}?tab=calibration`);
      await page.waitForSelector('[data-workspace="calibration"]', { timeout: 15000 });
      await page.locator('[data-workspace="calibration"] button', { hasText: /Capture/i }).first().click();
      await page.waitForTimeout(250);
      await mountSimCamera(page, simBundleJs, "charuco");
      await dir.begin(640, 380);

      dir.beat(1, 3, "Configure & print 100% scale ChArUco 9×6 target board");
      await dir.holdFrames(14, { motion: true });
      const step2 = page.locator('[data-workspace="calibration"] button', { hasText: /Board & Resolution/i }).first();
      await dir.focusAndClick(step2, "Board & Print Target", { zoom: 1.46, revealFrames: 24 });
      const closeBtn = page.locator(".modal-box button", { hasText: /Close/i }).first();
      if (await closeBtn.isVisible().catch(() => false)) {
        await dir.focusAndClick(closeBtn, "Close Print Preview", { zoom: 1.44, preHoldFrames: 12, afterFrames: 8, revealFrames: 14 });
      }

      dir.beat(2, 3, "Sweep 3D-tilted ChArUco poses across 9-zone coverage grid");
      await dir.holdFrames(48, { motion: true });

      dir.beat(3, 3, "Verify camera intrinsics, Brown-Conrady distortion & RMS");
      const step4 = page.locator('[data-workspace="calibration"] button', { hasText: /Distortion & Verify/i }).first();
      await dir.focusAndClick(step4, "Distortion & Verify", { zoom: 1.46, revealFrames: 32 });
    },
  },

  {
    name: "demo-robot-rig-mount",
    badge: "CALIBRATION · 3D ROBOT RIG & FLU MOUNT",
    hasRealTimeAnim: true,
    run: async (page, dir, baseUrl) => {
      await page.goto(`${baseUrl}/#/board/${DEMO_BOARD_ID}?tab=calibration`);
      await page.waitForSelector('[data-workspace="calibration"] canvas', { timeout: 15000 });
      await page.waitForTimeout(700);
      await dir.begin(620, 390);

      dir.beat(1, 3, "Orbit 3D FRC swerve rig & switch Alliance bumpers");
      const rigCanvas = page.locator('[data-workspace="calibration"] canvas').first();
      await dir.dragCanvas(rigCanvas, 175, -26, { moveFrames: 11, dragFrames: 42, afterFrames: 8 });
      const blueBtn = page.locator('[data-workspace="calibration"] button', { hasText: /Blue Alliance/i }).first();
      if (await blueBtn.count()) {
        await dir.focusAndClick(blueBtn, "Blue Alliance Bumpers", { zoom: 1.45, preHoldFrames: 14, afterFrames: 8, revealFrames: 20 });
      }

      dir.beat(2, 3, "Enable Rotate gizmo & tune WPILib FLU camera pitch");
      const rotBtn = page.locator('[data-workspace="calibration"] button', { hasText: /Rotate \(R\)/i }).first();
      if (await rotBtn.count()) {
        await dir.focusAndClick(rotBtn, "Rotate Gizmo (R)", { zoom: 1.48, preHoldFrames: 14, afterFrames: 8, zoomOutAfter: false });
      }
      const numInputs = page.locator('[data-workspace="calibration"] input[type="number"]');
      if ((await numInputs.count()) >= 9) {
        const pitchIn = numInputs.nth(8);
        if (await pitchIn.isVisible().catch(() => false)) {
          await dir.focusAndClick(pitchIn, "Set Pitch -20° (FLU)", { zoom: 1.48, preHoldFrames: 14, afterFrames: 6, zoomOutAfter: false });
          await page.keyboard.press("Control+a");
          await dir.typeText("-20", 3);
          await page.keyboard.press("Enter");
          await dir.zoomOut(20);
        }
      } else {
        await dir.zoomOut(20);
      }

      dir.beat(3, 3, "Save calibrated FLU mount extrinsics onto Raze");
      const saveBtn = page.locator('[data-workspace="calibration"] button', { hasText: /Save on/i }).first();
      if (await saveBtn.count()) {
        await dir.focusAndClick(saveBtn, "Save Mount to Board", { zoom: 1.45, revealFrames: 26 });
      } else {
        await dir.holdFrames(26);
      }
    },
  },

  {
    name: "demo-telemetry-grid",
    badge: "TELEMETRY GRID · LIVE MULTI-CHANNEL CHARTS",
    hasRealTimeAnim: true,
    run: async (page, dir, baseUrl) => {
      await page.goto(`${baseUrl}/#/dashboard`);
      await waitAppReady(page);
      await page.locator("button", { hasText: /^Vision$/ }).first().waitFor({ state: "visible", timeout: 12000 });
      await page.waitForTimeout(450);
      await dir.begin(640, 360);

      dir.beat(1, 3, "Monitor live Drive pose, Gyro & 30 Hz Bus Power grid");
      await dir.holdFrames(28);

      dir.beat(2, 3, "Switch to Vision page & open Topics & Widgets drawer");
      const visionTab = page.locator("button", { hasText: /^Vision$/ }).first();
      await dir.focusAndClick(visionTab, "Vision Dashboard", { zoom: 1.46, preHoldFrames: 14, afterFrames: 8, revealFrames: 22 });
      const topicsBtn = page.locator("button", { hasText: /Topics & Widgets|^Topics$/ }).first();
      if (await topicsBtn.count()) {
        await dir.focusAndClick(topicsBtn, "Topics & Widgets", { zoom: 1.46, preHoldFrames: 14, afterFrames: 8, revealFrames: 22 });
      }

      dir.beat(3, 3, "Inspect live multi-channel hardware charts & hover values");
      await page.goto(`${baseUrl}/#/board/${DEMO_BOARD_ID}?tab=hardware`);
      await page.waitForSelector("[data-panel-hardware] canvas", { timeout: 10000 }).catch(() => {});
      await dir.holdFrames(14);
      const hwCanvas = page.locator("[data-panel-hardware] canvas").first();
      const hb = await dir.boxOf(hwCanvas);
      if (hb) {
        await dir.moveTo(hb.x + hb.width * 0.25, hb.y + hb.height * 0.50, 14, { followZoom: 1.32 });
        await dir.moveTo(hb.x + hb.width * 0.78, hb.y + hb.height * 0.42, 24, { followZoom: 1.32 });
      }
      await dir.zoomOut(26);
    },
  },

  {
    name: "demo-led-studio",
    badge: "LED STUDIO · 16-LED RING AUTHORING",
    hasRealTimeAnim: true,
    run: async (page, dir, baseUrl) => {
      await page.goto(`${baseUrl}/#/leds`);
      await waitAppReady(page);
      await page.locator(".main button", { hasText: /^Rainbow Wave$/ }).first().waitFor({ state: "visible", timeout: 12000 });
      await page.waitForTimeout(350);
      await dir.begin(700, 380);

      dir.beat(1, 3, "Preview Rainbow Wave shader on the live 16-LED ring");
      await dir.holdFrames(18);
      const rainbowBtn = page.locator(".main button", { hasText: /^Rainbow Wave$/ }).first();
      await dir.focusAndClick(rainbowBtn, "Rainbow Wave", { zoom: 1.46, revealFrames: 26 });

      dir.beat(2, 3, "Switch to Alliance Split & inspect Timeline sequencer");
      const allianceBtn = page.locator(".main button", { hasText: /^Alliance Split$/ }).first();
      if (await allianceBtn.count()) {
        await dir.focusAndClick(allianceBtn, "Alliance Split", { zoom: 1.46, preHoldFrames: 14, afterFrames: 8, revealFrames: 22 });
      }
      const timelineBtn = page.locator(".main button", { hasText: /Timeline/i }).first();
      if (await timelineBtn.count()) {
        await dir.focusAndClick(timelineBtn, "Timeline Sequencer", { zoom: 1.46, preHoldFrames: 14, afterFrames: 8, revealFrames: 20 });
      }

      dir.beat(3, 3, "Apply custom LED ring pattern live to Raze hardware");
      const applyBtn = page.locator(".main button", { hasText: /^Apply$/ }).first();
      if (await applyBtn.count()) {
        await dir.focusAndClick(applyBtn, "Apply to Raze Ring", { zoom: 1.46, revealFrames: 26 });
      } else {
        await dir.holdFrames(26);
      }
    },
  },

  {
    name: "demo-system-ota-slots",
    badge: "SYSTEM · A/B SLOTS, OTA & NT4",
    hasRealTimeAnim: true,
    run: async (page, dir, baseUrl) => {
      await page.goto(`${baseUrl}/#/board/${DEMO_BOARD_ID}`);
      await page.waitForSelector('[data-ws="system"]', { timeout: 15000 });
      await page.waitForSelector("[data-imu-viewer] canvas", { timeout: 10000 }).catch(() => {});
      await page.waitForTimeout(450);
      await dir.begin(700, 340);

      dir.beat(1, 3, "Open System ▾ dropdown → Updates & A/B OS Slots");
      await dir.holdFrames(12);
      await dir.focusAndClick(page.locator('[data-ws="system"]'), "System Menu", { zoom: 1.46, preHoldFrames: 14, afterFrames: 8, zoomOutAfter: false });
      await dir.focusAndClick(page.locator('[data-system-menu] [data-ws="slots"]'), "Updates & Slots", { zoom: 1.46, revealFrames: 26 });

      dir.beat(2, 3, "Inspect atomic A/B slots, boot history & OTA uploader");
      const installBtn = page.locator(".main button", { hasText: /Install \/ Update OS/i }).first();
      if (await installBtn.count()) {
        await dir.highlightHover(installBtn, "Atomic OTA Uploader", { zoom: 1.46, holdFrames: 22, revealFrames: 16 });
      }

      dir.beat(3, 3, "Configure static team IP & NetworkTables 4 bridge");
      await dir.focusAndClick(page.locator('[data-ws="system"]'), "System Menu", { zoom: 1.46, preHoldFrames: 12, afterFrames: 6, zoomOutAfter: false });
      await dir.focusAndClick(page.locator('[data-system-menu] [data-ws="orion"]'), "Network & NT4", { zoom: 1.46, revealFrames: 30 });
    },
  },

  {
    name: "demo-diagnostics-logs",
    badge: "SYSTEM · LOGS, TERMINAL & DIAGNOSTICS",
    hasRealTimeAnim: true,
    run: async (page, dir, baseUrl) => {
      await page.goto(`${baseUrl}/#/board/${DEMO_BOARD_ID}`);
      await page.waitForSelector('[data-ws="system"]', { timeout: 15000 });
      await page.waitForSelector("[data-imu-viewer] canvas", { timeout: 10000 }).catch(() => {});
      await page.waitForTimeout(450);
      await dir.begin(700, 340);

      dir.beat(1, 3, "Open System ▾ → live board Logs & filter by unit");
      await dir.holdFrames(12);
      await dir.focusAndClick(page.locator('[data-ws="system"]'), "System Menu", { zoom: 1.46, preHoldFrames: 14, afterFrames: 8, zoomOutAfter: false });
      await dir.focusAndClick(page.locator('[data-system-menu] [data-ws="logs"]'), "Live Board Logs", { zoom: 1.46, revealFrames: 22 });
      const diagBtn = page.locator(".main button", { hasText: /Export Diagnostics/i }).first();
      await diagBtn.waitFor({ state: "visible", timeout: 5000 }).catch(() => {});

      dir.beat(2, 3, "Export 1-click offline Diagnostics Bundle (.zip)");
      if (await diagBtn.isVisible().catch(() => false)) {
        await dir.highlightHover(diagBtn, "Export Diagnostics (.zip)", { zoom: 1.48, holdFrames: 24, revealFrames: 18 });
      } else {
        await dir.holdFrames(24);
      }

      dir.beat(3, 3, "Open interactive board Terminal over Orion");
      await dir.focusAndClick(page.locator('[data-ws="system"]'), "System Menu", { zoom: 1.46, preHoldFrames: 12, afterFrames: 6, zoomOutAfter: false });
      await dir.focusAndClick(page.locator('[data-system-menu] [data-ws="terminal"]'), "Orion Terminal", { zoom: 1.46, revealFrames: 30 });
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
    pills.push({ path: p });
  }
  return { bgPng, rimPng, pills };
}

async function verifyHardwareGpu(page) {
  const info = await page.evaluate(() => {
    const c = document.createElement("canvas");
    const gl = c.getContext("webgl2") || c.getContext("webgl");
    if (!gl) return { ok: false, renderer: "NO_WEBGL" };
    const ext = gl.getExtension("WEBGL_debug_renderer_info");
    return {
      ok: true,
      vendor: ext ? gl.getParameter(ext.UNMASKED_VENDOR_WEBGL) : gl.getParameter(gl.VENDOR),
      renderer: ext ? gl.getParameter(ext.UNMASKED_RENDERER_WEBGL) : gl.getParameter(gl.RENDERER),
    };
  });
  if (!info.ok || /swiftshader/i.test(info.renderer || "")) {
    throw new Error(`Expected hardware GPU WebGL, got: ${JSON.stringify(info)}`);
  }
  return info;
}

async function main() {
  const simBundleJs = buildSimFrcBundle();
  const dataDir = mkdtempSync(join(targetRoot, "tmp-vid-bridge-"));
  const bridge = await startBridge(dataDir);

  const browser = await chromium.launch({
    headless: true,
    args: ["--use-gl=angle", "--use-angle=gl", "--enable-webgl", "--ignore-gpu-blocklist"],
  });

  const studioCtx = await browser.newContext({
    viewport: { width: STUDIO_W, height: STUDIO_H },
    colorScheme: "dark",
    deviceScaleFactor: 1,
  });
  const studioPage = await studioCtx.newPage();
  const gpuInfo = await verifyHardwareGpu(studioPage);
  console.log(`✓ Hardware GPU verified: ${gpuInfo.renderer}`);

  const selected = onlySet ? SCENARIOS.filter((s) => onlySet.has(s.name)) : SCENARIOS;
  if (selected.length === 0) throw new Error(`No scenarios matched --only=${onlyArg}`);

  const results = [];
  try {
    for (const scenario of selected) {
      console.log(`\n▶ Recording ${scenario.name}.mp4 (v3 Hardware-GPU 30.00 FPS)...`);
      const workDir = mkdtempSync(join(targetRoot, "tmp-vid-"));
      const framesDir = join(workDir, "frames");
      mkdirSync(framesDir, { recursive: true });

      const atlasCtx = await browser.newContext({
        viewport: { width: ATLAS_W, height: ATLAS_H },
        colorScheme: "dark",
        deviceScaleFactor: 1,
      });
      const atlasPage = await atlasCtx.newPage();
      const cdp = await atlasCtx.newCDPSession(atlasPage);
      const dir = new DeterministicDirector(atlasPage, cdp, framesDir, {
        hasSimCamera: Boolean(scenario.simMode),
        hasRealTimeAnim: Boolean(scenario.hasRealTimeAnim),
      });

      try {
        await scenario.run(atlasPage, dir, bridge.url, simBundleJs);
      } finally {
        await atlasCtx.close();
      }

      try {
        const { bgPng, rimPng, pills } = await renderStudioChrome(studioPage, scenario.badge, dir.steps, workDir);
        const outMp4 = join(outDir, `${scenario.name}.mp4`);
        const outWebp = join(webpDir, `${scenario.name}.webp`);
        const sheetPath = inspectDir ? join(inspectDir, `${scenario.name}-sheet.png`) : null;
        const specPath = join(workDir, "spec.json");
        writeFileSync(
          specPath,
          JSON.stringify({
            name: scenario.name,
            framesDir,
            frameMeta: dir.frameMeta,
            bgPng,
            rimPng,
            pills,
            outMp4,
            outWebp,
            inspectDir,
            sheetPath,
          }),
        );
        const jsonOut = execFileSync("python3", [composerPy, specPath], { encoding: "utf8" }).trim();
        const info = JSON.parse(jsonOut.split("\n").pop());
        results.push({ name: `${scenario.name}.mp4`, ...info });
        console.log(
          `  ✓ ${scenario.name}.mp4  ${info.width}x${info.height}  ${info.frames}f @ ${info.fps}fps (${info.durationSec}s)  ` +
            `MP4 ${(info.mp4Bytes / 1024).toFixed(1)} KB  WebP ${(info.webpBytes / 1024).toFixed(1)} KB  ` +
            `[effMotionFPS=${info.effMotionFps} maxConsecDup=${info.maxConsecDupMotion} beats=${JSON.stringify(info.beatsSeen)}]`,
        );
      } finally {
        rmSync(workDir, { recursive: true, force: true });
      }
    }
  } finally {
    await studioCtx.close();
    await browser.close();
    bridge.stop();
    rmSync(dataDir, { recursive: true, force: true });
  }

  console.log("\n=== Walkthrough v3 Cinema-Grade 30 FPS Summary ===");
  let totalMp4 = 0;
  let totalWebp = 0;
  for (const r of results) {
    totalMp4 += r.mp4Bytes;
    totalWebp += r.webpBytes;
    console.log(
      `  ${r.name.padEnd(32)} ${STUDIO_W}x${STUDIO_H}  ${String(r.frames).padStart(3)}f @ ${r.fps}fps  ${String(r.durationSec).padStart(4)}s  ` +
        `MP4 ${(r.mp4Bytes / 1024).toFixed(1).padStart(6)} KB  WebP ${(r.webpBytes / 1024).toFixed(1).padStart(7)} KB  ` +
        `eff=${r.effMotionFps}fps dupMax=${r.maxConsecDupMotion}`,
    );
  }
  console.log(
    `Total: ${results.length} videos, MP4 ${(totalMp4 / (1024 * 1024)).toFixed(2)} MB (docs) | Companion WebP ${(totalWebp / (1024 * 1024)).toFixed(2)} MB`,
  );
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
