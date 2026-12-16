#!/usr/bin/env node
// Prometheus Atlas docs walkthroughs, as animated GIFs.
//
//   - Real hardware GPU Chromium (--use-gl=angle --use-angle=gl-egl, which needs no display; asserts NOT SwiftShader)
//   - Deterministic 25 FPS lossless PNG frames via CDP Page.captureScreenshot. 25 FPS because a GIF frame
//     delay is whole centiseconds: 4 cs per frame is exact, 30 FPS (3.33 cs) would play unevenly.
//   - Simulated FRC 2026 REBUILT camera feeds (sim-frc-camera.mjs: the official field CAD, 2026 tag map,
//     FUEL & robot detection, stereo depth, a ChArUco board), never a bench camera
//   - The camera follows the cursor (zoom toward it), every click target is highlighted before the click,
//     and each result is held long enough to read (PACE below)
//   - 1440x774 Atlas viewport -> 1080x580 card inside a 1120x672 studio frame with a step footer
//   - Encoded with gifski (compose-studio-video.py) to apps/docs/public/media/demo-*.gif
//
// Usage:
//   scripts/headless.sh node apps/docs/scripts/capture-gifs.mjs
//   scripts/headless.sh node apps/docs/scripts/capture-gifs.mjs --only demo-quick-jump,demo-depth-split --inspect /path/to/inspect

import { spawn, execFileSync } from "node:child_process";
import { createRequire } from "node:module";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { requireOwnSession } from "./own-session.mjs";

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

const targetRoot = process.env.CARGO_TARGET_DIR || "/mnt/nvme-wd/agy/target/atlas";
const bridgeBin = process.env.ATLAS_UI_BRIDGE || join(targetRoot, "ui-bridge/atlas-ui-bridge");
const distDir = process.env.ATLAS_UI_DIST || join(desktopDir, "dist");
process.env.PLAYWRIGHT_BROWSERS_PATH ||= join(targetRoot, "ms-playwright");

if (!existsSync(bridgeBin)) throw new Error(`Missing atlas-ui-bridge binary at ${bridgeBin}`);
if (!existsSync(join(distDir, "index.html"))) throw new Error(`Missing built Atlas UI at ${distDir}`);

mkdirSync(outDir, { recursive: true });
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
const FPS = 25;
const DT = 1 / FPS;
// Pacing, on the frame counts the scenarios name: cursor glides and drags take MOVE times as many frames,
// highlights before a click and the holds on a result take HOLD times as many, and every walkthrough ends on
// END_HOLD_FRAMES of its final state before it loops.
const PACE = { move: 1.2, hold: 1.5 };
const END_HOLD_FRAMES = 50;
export const DEMO_BOARD_ID = "simulated:0123456789abcdef";

export function buildSimFrcBundle() {
  const bundleOut = join(targetRoot, "tmp-sim-frc-bundle.js");
  execFileSync("bun", ["build", simEntry, "--target=browser", "--format=iife", "--outfile", bundleOut], {
    cwd: repoRoot,
    stdio: "pipe",
  });
  const js = readFileSync(bundleOut, "utf8");
  rmSync(bundleOut, { force: true });
  return js;
}

export function startBridge(dataDir, scene = "demo") {
  return new Promise((resolveReady, rejectReady) => {
    const child = spawn(
      bridgeBin,
      ["--dist", distDir, "--scene", scene, "--port", "0", "--data", dataDir],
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
  .sim {
    margin-left: 6px; font-family: "JetBrains Mono", ui-monospace, monospace;
    font-size: 9.5px; font-weight: 600; letter-spacing: 0.07em;
    color: #cbd5e1; padding: 2px 10px; border-radius: 999px;
    background: rgba(148, 163, 184, 0.13); border: 1px solid rgba(148, 163, 184, 0.4);
  }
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
        <span class="sim">SIMULATED BOARD</span>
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
export async function installStudioOverlay(page) {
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
        position: fixed; left: 0; top: 0; padding: 5px 13px; border-radius: 999px;
        background: rgba(10, 14, 22, 0.96); border: 1px solid rgba(251, 113, 133, 0.58);
        color: #fff1f2;
        font-family: "JetBrains Mono", "Fira Code", ui-monospace, monospace;
        font-size: 11px; font-weight: 700; letter-spacing: 0.03em; white-space: nowrap;
        box-shadow: 0 10px 28px rgba(0, 0, 0, 0.80), 0 0 0 1px rgba(0, 0, 0, 0.55), 0 0 14px rgba(225, 29, 72, 0.36);
        z-index: 2;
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

export function easeInOutCubic(t) {
  return t < 0.5 ? 4 * t * t * t : 1 - Math.pow(-2 * t + 2, 3) / 2;
}

// `fps` is the capture rate; every frame count a walkthrough names is at 25 FPS and is scaled to it, so a
// scenario lasts as long at 60 FPS (the showcase, capture-showcase.mjs) as in its GIF. `width`/`height` are the
// Atlas viewport in CSS px; `format` is the frame file type (png, or jpeg at `quality`).
export class DeterministicDirector {
  constructor(
    page,
    cdp,
    framesDir,
    { hasSimCamera = false, hasRealTimeAnim = false, fps = FPS, width = ATLAS_W, height = ATLAS_H, format = "png", quality = 92, pace = PACE } = {},
  ) {
    this.page = page;
    this.cdp = cdp;
    this.framesDir = framesDir;
    this.hasSimCamera = hasSimCamera;
    this.hasRealTimeAnim = hasRealTimeAnim;
    this.dt = 1 / fps;
    this.rate = fps / FPS;
    this.width = width;
    this.height = height;
    this.format = format;
    this.quality = quality;
    this.pace = pace;

    this.curX = width * 0.5;
    this.curY = height * 0.5;
    this.curZoom = 1.0;
    this.curFx = width * 0.5;
    this.curFy = height * 0.5;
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
    this.curFx = this.width * 0.5;
    this.curFy = this.height * 0.5;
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
    this.simTime += this.dt;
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
              const modalOpen = Boolean(document.querySelector("[data-models-modal], .modal-box"));
              const c = hasSim && !modalOpen ? document.querySelector("canvas[data-pd-sim]") : null;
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

    const shot = this.format === "jpeg" ? { format: "jpeg", quality: this.quality } : { format: "png" };
    const { data } = await this.cdp.send("Page.captureScreenshot", shot);
    const fpath = join(this.framesDir, `frame_${String(this.frameIdx).padStart(5, "0")}.${this.format === "jpeg" ? "jpg" : "png"}`);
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

  /** A 25 FPS frame count at the capture rate. */
  fr(n) {
    return Math.max(1, Math.round(n * this.rate));
  }

  mv(n) {
    return Math.max(1, Math.round(n * this.pace.move * this.rate));
  }

  hd(n) {
    return Math.max(1, Math.round(n * this.pace.hold * this.rate));
  }

  async holdFrames(nFrames, { motion = false } = {}) {
    nFrames = this.hd(nFrames);
    for (let i = 0; i < nFrames; i++) {
      await this.stepFrame({ motion });
    }
  }

  async zoomOut(nFrames = 60) {
    nFrames = this.hd(nFrames);
    this.curZoom = 1.0;
    this.curFx = this.width * 0.5;
    this.curFy = this.height * 0.5;
    for (let i = 0; i < nFrames; i++) {
      await this.stepFrame({ motion: i < this.fr(20) });
    }
  }

  async moveTo(tx, ty, nFrames = 26, { followZoom = null } = {}) {
    nFrames = this.mv(nFrames);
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

  // The signature click (frame counts before PACE):
  // 1. Glide cursor smoothly (~0.85s) to lower-right hover point (+6px, +4px) while gently zooming in
  // 2. Fade in vivid crimson spotlight + dimming scrim + obsidian action chip and hold ~1.1s before clicking
  // 3. Visible press + flash + deterministic dual concentric crimson ripples (~0.40s) + real Playwright click
  // 4. Fade spotlight out cleanly and ease camera gently back out to 1.0x (~0.70s) with calm payoff hold
  async focusAndClick(
    locator,
    chipLabel,
    { zoom = 1.44, moveFrames = 26, preHoldFrames = 34, afterFrames = 12, zoomOutAfter = true, revealFrames = 60, beforeClick = null } = {},
  ) {
    const box = await this.boxOf(locator);
    if (!box) return false;
    preHoldFrames = this.hd(preHoldFrames);

    // Click exact button center, but hover cursor slightly lower-right (+6,+4) so label stays 100% legible!
    const cx = box.x + box.width * 0.5;
    const cy = box.y + box.height * 0.5;
    const hx = Math.min(box.x + box.width - 4, cx + 6);
    const hy = Math.min(box.y + box.height - 3, cy + 4);

    // 1. Smooth cursor glide + dynamic camera zoom
    await this.moveTo(hx, hy, moveFrames, { followZoom: zoom });

    // 2. Smooth 5-frame spotlight fade-in + calm pre-click hold
    const fadeIn = this.fr(5);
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
    if (beforeClick) await beforeClick();
    await this.page.mouse.click(cx, cy);
    await this.stepFrame({ motion: true, settleRafs: 2 });
    for (let i = 1; i < this.fr(3); i++) await this.stepFrame({ motion: true });

    // Release press & settle reaction while ripples expand smoothly
    await this.page.evaluate(
      ([px, py, rect, label]) => {
        window.__pdDirector?.setPos(px, py, false, false);
        window.__pdDirector?.setSpotlight(rect, label, 0.85, false);
      },
      [hx, hy, box, chipLabel],
    );
    const fadeFrames = this.fr(Math.max(3, afterFrames - 3));
    for (let i = 0; i < fadeFrames; i++) {
      const fadeOut = Math.max(0, 0.85 * (1 - (i + 1) / fadeFrames));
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
      await this.holdFrames(4, { motion: false });
    }
    return true;
  }

  // A click on a point of a canvas (no element to name): the cursor glides there, a small ring and the chip
  // mark the point before the press, then the click.
  async pointClick(x, y, chipLabel, { moveFrames = 24, preHoldFrames = 24, afterFrames = 14 } = {}) {
    await this.moveTo(x, y, moveFrames);
    const box = { x: x - 14, y: y - 14, width: 28, height: 28 };
    const pre = this.hd(preHoldFrames);
    for (let i = 1; i <= pre; i++) {
      await this.page.evaluate(([r, l, o]) => window.__pdDirector?.setSpotlight(r, l, o, false), [box, chipLabel, Math.min(1, i / this.fr(5))]);
      await this.stepFrame({ motion: i <= this.fr(5) });
    }
    await this.page.evaluate(
      ([px, py, r, l, tNow]) => {
        window.__pdDirector?.setPos(px, py, true, false);
        window.__pdDirector?.setSpotlight(r, l, 1.0, true);
        window.__pdDirector?.spawnDualRipples(px, py, tNow);
      },
      [x, y, box, chipLabel, this.simTime],
    );
    await this.page.mouse.click(x, y);
    await this.stepFrame({ motion: true, settleRafs: 2 });
    for (let i = 1; i < this.fr(2); i++) await this.stepFrame({ motion: true });
    await this.page.evaluate(([px, py]) => window.__pdDirector?.setPos(px, py, false, false), [x, y]);
    afterFrames = this.fr(afterFrames);
    for (let i = 0; i < afterFrames; i++) {
      await this.page.evaluate(([r, l, o]) => window.__pdDirector?.setSpotlight(r, l, o, false), [box, chipLabel, 0.85 * (1 - (i + 1) / afterFrames)]);
      await this.stepFrame({ motion: true });
    }
    await this.page.evaluate(() => window.__pdDirector?.setSpotlight(null, "", 0, false));
  }

  async highlightHover(
    locator,
    chipLabel,
    { zoom = 1.44, moveFrames = 26, holdFrames = 40, zoomOutAfter = true, revealFrames = 54 } = {},
  ) {
    const box = await this.boxOf(locator);
    if (!box) return false;
    holdFrames = this.hd(holdFrames);
    const hx = Math.min(box.x + box.width - 4, box.x + box.width * 0.5 + 6);
    const hy = Math.min(box.y + box.height - 3, box.y + box.height * 0.5 + 4);
    await this.moveTo(hx, hy, moveFrames, { followZoom: zoom });

    for (let i = 1; i <= holdFrames; i++) {
      const fi = this.fr(5);
      const fo = this.fr(4);
      const op = i <= fi ? i / fi : i > holdFrames - fo ? Math.max(0, (holdFrames - i) / fo) : 1.0;
      await this.page.evaluate(
        ([rect, label, o]) => window.__pdDirector?.setSpotlight(rect, label, o, false),
        [box, chipLabel, op],
      );
      await this.stepFrame({ motion: i <= fi || i > holdFrames - fo });
    }
    await this.page.evaluate(() => window.__pdDirector?.setSpotlight(null, "", 0, false));

    if (zoomOutAfter) {
      await this.zoomOut(revealFrames);
    }
    return true;
  }

  async dragCanvas(
    locator,
    dx,
    dy,
    { moveFrames = 24, dragFrames = 56, afterFrames = 14, simDepthOrbit = false, label = "Drag to orbit", fx = 0.48, fy = 0.52 } = {},
  ) {
    const box = await this.boxOf(locator);
    if (!box) return false;
    dragFrames = this.mv(dragFrames);
    const sx = box.x + box.width * fx;
    const sy = box.y + box.height * fy;
    await this.moveTo(sx, sy, moveFrames, { followZoom: 1.0 });
    // The press is marked before it starts, as a click is.
    const mark = { x: sx - 16, y: sy - 16, width: 32, height: 32 };
    const pre = this.hd(18);
    for (let i = 1; i <= pre; i++) {
      await this.page.evaluate(([r, l, o]) => window.__pdDirector?.setSpotlight(r, l, o, false), [mark, label, Math.min(1, i / this.fr(5))]);
      await this.stepFrame({ motion: i <= this.fr(5) });
    }
    await this.page.evaluate(() => window.__pdDirector?.setSpotlight(null, "", 0, false));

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
        // The simulated cloud turns with the drag, about 0.2 degree per pixel, as Atlas's own orbit does.
        [px, py, (u - prevU) * dx * 0.0035, (u - prevU) * dy * 0.0035, simDepthOrbit],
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
    framesPerChar = this.mv(framesPerChar);
    for (const ch of text) {
      await this.page.keyboard.type(ch);
      await this.stepFrame({ motion: true });
      for (let i = 1; i < framesPerChar; i++) await this.stepFrame({ motion: false });
    }
  }
}

/** Waits for the sidebar to list `devices` devices (the demo world's five; the showcase's clean world has fewer). */
export async function waitAppReady(page, devices = 5) {
  await page.waitForSelector("aside.side a.nav .dot", { timeout: 15000 });
  await page.waitForFunction((n) => document.querySelectorAll("aside.side a.nav .dot").length >= n, devices, { timeout: 15000 });
  await page.waitForTimeout(350);
}

/** A call on the bridge's simulated world, as the e2e tests make (e2e/bridge.ts). */
export async function bridgeCall(baseUrl, name, args) {
  const reply = await (
    await fetch(`${baseUrl}/call`, {
      method: "POST",
      headers: { "Content-Type": "application/json", Origin: baseUrl },
      body: JSON.stringify({ name, args: args ?? null }),
    })
  ).json();
  if (reply.error !== undefined) throw new Error(`${name}: ${reply.error}`);
  return reply.ok;
}

/** Gives the demo board a vision catalog, so the 3D Depth page can start a real depth run: Atlas's own
 *  status, legend and HUD then describe a live stream, under the simulated camera picture. */
export async function enableBoardVision(baseUrl, { styx = false } = {}) {
  await bridgeCall(baseUrl, "sim.node", { helios_catalog: 3, styx });
  for (let i = 0; i < 100; i++) {
    const offers = await bridgeCall(baseUrl, "board.helios.offers", { id: DEMO_BOARD_ID }).catch(() => null);
    if (offers?.calls?.includes("board.pipeline.activate")) return;
    await new Promise((r) => setTimeout(r, 150));
  }
  throw new Error("the demo board never offered board.pipeline.activate");
}

/** Starts the board's stored AprilTag pipeline + simulated field pose so the 3D field shows live tags, a localized robot, and its trail. */
export async function startLiveTags(page, baseUrl, vision) {
  await enableBoardVision(baseUrl, vision);
  await page.goto(`${baseUrl}/#/board/${DEMO_BOARD_ID}?tab=pipelines`);
  const row = page.locator('[data-workspace="pipelines"] .pipe-list .pipe-wrap', { hasText: /apriltag-live|sim-apriltag/ }).first();
  await row.locator(".pipe-item").click({ timeout: 15000 });
  await row.getByRole("button", { name: "Activate" }).click();
  await row.locator(".state-pill.running").waitFor({ state: "visible", timeout: 15000 });
  await bridgeCall(baseUrl, "sim.node", {
    tag_at: [20, 2.3],
    robot_pose: {
      valid: true,
      translation: [7.53, 4.03, 0.0],
      quat: [0.0, 0.0, 0.0, 1.0],
      inlier_tags: 2,
      reprojection_rmse_px: 0.35,
      source: "vision+imu",
      imu_fused: true,
    },
  });
}

export async function startLiveDepth(page, baseUrl) {
  if (baseUrl) {
    await bridgeCall(baseUrl, "board.pipeline.activate", { id: DEMO_BOARD_ID, name: "mapping-3d-live" });
  }
  const ws = page.locator('[data-workspace="field"]');
  await ws.locator("[data-depth-preview]").waitFor({ state: "visible", timeout: 15000 });
  await page.waitForFunction(
    () => {
      const host = document.querySelector('[data-workspace="field"] .three-host');
      return Number(host?.getAttribute("data-depth-points") ?? 0) > 0 && Number(host?.getAttribute("data-map-points") ?? 0) > 0;
    },
    null,
    { timeout: 15000 },
  );
}

/** Hides what the simulated board makes up about its own speed and scores (step times, rates, confidences), so a figure
 *  it invents never reads as a measurement; and what the app draws of its feed, a test card, under the simulated camera. */
export const SIM_FIGURES_CSS = `
  .annot-svg, .ml-svg, [data-stage-rates] { display: none !important; }
  [data-ml-timing], [data-pipeline-timing], [data-pipeline-processing], .ml-bar-pct, .ms-pill, .insp-timing-card,
  .heat-stats, .heat-bar-row > span, .canvas-legend > .faint { visibility: hidden !important; }`;

/** The board's AprilTag pipeline really running, its camera view under the simulated REBUILT camera. What the app
 *  draws of the simulated board's own feed, a test card, is hidden with it: it says nothing of the picture shown. */
async function liveView(page, baseUrl, simBundleJs, vision) {
  await startLiveTags(page, baseUrl, vision);
  await page.addStyleTag({ content: SIM_FIGURES_CSS });
  await mountSimCamera(page, simBundleJs, "apriltag");
  await page.waitForTimeout(300);
}

export async function mountSimCamera(page, simBundleJs, mode) {
  await page.addScriptTag({ content: simBundleJs });
  await page.evaluate(async (m) => {
    await window.__pdFrcSim?.mount(m);
  }, mode);
  await page.waitForTimeout(150);
}

// ---------------------------------------------------------------------------
// 19 focused single-purpose walkthroughs
// Rule: ONE unmistakable, visually obvious action per clip, calm teaching pace,
// 100% official FRC 2026 REBUILT™ (16.541 x 8.069 m, 32 tags, Hubs, Bumps,
// Trenches, Towers, Depots, yellow FUEL balls).
// ---------------------------------------------------------------------------
const SCENARIOS = [
  // ---- Getting Started & Fleet ----
  {
    name: "demo-device-overview",
    badge: "FLEET · BOARD OVERVIEW & 3D IMU",
    hasRealTimeAnim: true,
    run: async (page, dir, baseUrl) => {
      await page.goto(`${baseUrl}/#/devices`);
      await waitAppReady(page);
      await page.locator(".main").getByText("bench-a").first().waitFor({ state: "visible", timeout: 12000 });
      await page.waitForTimeout(350);
      await dir.begin(680, 360);

      dir.beat(1, 2, "Select Raze (bench-a) from the live fleet sidebar");
      await dir.holdFrames(24);
      const benchRow = page.locator("aside.side a.nav", { hasText: /bench-a/i }).first();
      await dir.focusAndClick(benchRow, "Open bench-a Overview", { zoom: 1.44, moveFrames: 26, preHoldFrames: 34, revealFrames: 46 });
      await page.waitForSelector("[data-imu-viewer] canvas", { timeout: 10000 }).catch(() => {});

      dir.beat(2, 2, "Inspect live vitals & orbit the 3D Raze IMU model");
      const imuCanvas = page.locator("[data-imu-viewer] canvas").first();
      await dir.dragCanvas(imuCanvas, 210, -40, { moveFrames: 22, dragFrames: 64, afterFrames: 48 });
    },
  },

  {
    name: "demo-quick-jump",
    badge: "NAVIGATION · CTRL+K QUICK JUMP",
    hasRealTimeAnim: true,
    run: async (page, dir, baseUrl) => {
      await page.goto(`${baseUrl}/#/devices`);
      await waitAppReady(page);
      await page.waitForTimeout(350);
      await dir.begin(680, 360);

      dir.beat(1, 2, "Open the Ctrl+K Quick Jump command palette");
      await dir.holdFrames(24);
      const searchBtn = page.locator("button", { hasText: /Search devices/i }).first();
      if (await searchBtn.count()) {
        await dir.focusAndClick(searchBtn, "Ctrl+K Quick Jump", { zoom: 1.40, moveFrames: 25, preHoldFrames: 34, afterFrames: 12, zoomOutAfter: true, revealFrames: 30 });
      } else {
        await page.keyboard.press("Control+k");
        await dir.zoomOut(30);
      }

      dir.beat(2, 2, "Type any screen or device name and press Enter to jump");
      await dir.typeText("led", 5);
      await dir.holdFrames(28);
      await page.keyboard.press("Enter");
      await dir.holdFrames(68);
    },
  },

  // ---- Cameras, Pipelines & AI (All 2026 REBUILT 3D PBR Cameras) ----
  {
    name: "demo-switch-pipeline",
    badge: "PIPELINES · LIVE PIPELINE SWITCHING",
    simMode: "apriltag",
    run: async (page, dir, baseUrl, simBundleJs) => {
      await liveView(page, baseUrl, simBundleJs);
      await dir.begin(660, 380);

      dir.beat(1, 2, "Live 2026 REBUILT Blue Hub AprilTag pipeline (ID 19 / 20 / 18)");
      await dir.holdFrames(48, { motion: true });

      dir.beat(2, 2, "Click Activate to switch live to FUEL & Robot detection");
      const activateBtn = page.locator('[data-workspace="pipelines"] .pipe-list button', { hasText: /Activate/i }).first();
      const clicked = await dir.focusAndClick(activateBtn, "Activate FUEL & Robot", {
        zoom: 1.45,
        moveFrames: 26,
        preHoldFrames: 34,
        revealFrames: 86,
        beforeClick: () => page.evaluate(() => window.__pdFrcSim?.switchMode("ai-models")),
      });
      if (!clicked) await dir.holdFrames(86, { motion: true });
    },
  },

  {
    name: "demo-camera-exposure",
    badge: "CAMERAS · LIVE EXPOSURE & PIPELINE CONTROLS",
    simMode: "apriltag",
    run: async (page, dir, baseUrl, simBundleJs) => {
      await liveView(page, baseUrl, simBundleJs, { styx: true });
      const exposure = page.locator('[data-workspace="pipelines"] .cam-ctl-range input.sc-range[aria-label*="exposure" i]').first();
      await exposure.scrollIntoViewIfNeeded({ timeout: 15000 });
      const [low, high] = [2000, 7500];
      await exposure.fill(String(low));
      // The simulated picture is as bright as the exposure set: 7.5 ms, the camera's own default, is as it was drawn.
      const bright = async () => {
        const us = Number(await exposure.inputValue());
        await page.evaluate((gain) => window.__pdFrcSim?.setExposure(gain), 0.35 + (0.65 * us) / high);
      };
      await bright();
      await page.waitForTimeout(600);
      await dir.begin(660, 380);

      dir.beat(1, 2, "A short exposure: the camera picture is dark");
      await dir.holdFrames(46, { motion: true });

      dir.beat(2, 2, "Drag Exposure: the picture brightens as it moves");
      const box = await dir.boxOf(exposure);
      const [least, most] = await exposure.evaluate((el) => [Number(el.min), Number(el.max)]);
      const at = (us) => box.x + 8 + (box.width - 16) * ((us - least) / (most - least));
      const cy = box.y + box.height * 0.5;
      await dir.moveTo(at(low), cy, 26, { followZoom: 1.44 });
      for (let i = 1, n = dir.hd(32); i <= n; i++) {
        await page.evaluate(([r, l, o]) => window.__pdDirector?.setSpotlight(r, l, o, false), [box, "Exposure", Math.min(1, i / 5)]);
        await dir.stepFrame({ motion: true });
      }
      await page.mouse.move(at(low), cy);
      await page.mouse.down();
      const slideFrames = dir.mv(42);
      for (let i = 1; i <= slideFrames; i++) {
        const x = at(low + (high - low) * easeInOutCubic(i / slideFrames));
        await page.mouse.move(x, cy);
        await page.evaluate(([px, py]) => window.__pdDirector?.setPos(px, py, true, true), [x, cy]);
        await bright();
        await dir.stepFrame({ motion: true });
      }
      await page.mouse.up();
      await page.evaluate(([px, py]) => {
        window.__pdDirector?.setPos(px, py, false, false);
        window.__pdDirector?.setSpotlight(null, "", 0, false);
      }, [at(high), cy]);
      await dir.zoomOut(78);
    },
  },

  {
    name: "demo-graph-editor",
    badge: "PIPELINES · VISUAL DAG GRAPH EDITOR",
    simMode: "apriltag",
    run: async (page, dir, baseUrl, simBundleJs) => {
      await liveView(page, baseUrl, simBundleJs);
      await dir.begin(680, 360);

      dir.beat(1, 2, "Switch from Simple View to the visual DAG Graph Editor");
      await dir.holdFrames(34, { motion: true });
      await dir.focusAndClick(page.locator('[data-pipe-mode="graph"]'), "Open Graph Editor", { zoom: 1.48, moveFrames: 26, preHoldFrames: 34, revealFrames: 50 });

      dir.beat(2, 2, "Inspect typed pipeline nodes, wires & live parameters");
      const inspectBtn = page.locator('[data-workspace="pipelines"] button', { hasText: /^Inspect$/ }).first();
      if (await inspectBtn.count()) {
        await dir.highlightHover(inspectBtn, "Node Parameter Inspector", { zoom: 1.44, moveFrames: 24, holdFrames: 34, revealFrames: 58 });
      } else {
        await dir.holdFrames(72);
      }
    },
  },

  {
    name: "demo-graph-heatmap",
    badge: "PIPELINES · MICROSECOND HEATMAP PROFILER",
    simMode: "apriltag",
    run: async (page, dir, baseUrl, simBundleJs) => {
      await liveView(page, baseUrl, simBundleJs);
      await page.locator('[data-pipe-mode="graph"]').click();
      await page.waitForSelector('[data-workspace="pipelines"] button:has-text("Heat")', { timeout: 12000 });
      await dir.begin(640, 360);

      dir.beat(1, 2, "Inspect the compiled vision DAG inside Graph Editor");
      await dir.holdFrames(42, { motion: true });

      dir.beat(2, 2, "Turn on Heat: each step is coloured by its share of the frame");
      const heatBtn = page.locator('[data-workspace="pipelines"] button', { hasText: /^Heat$/ }).first();
      await dir.focusAndClick(heatBtn, "Microsecond Heatmap", { zoom: 1.48, moveFrames: 26, preHoldFrames: 36, revealFrames: 88 });
    },
  },

  {
    name: "demo-ai-deploy-model",
    badge: "AI VISION · DEPLOY TFLITE MODEL (FUEL & ROBOT)",
    simMode: "ai-models",
    run: async (page, dir, baseUrl, simBundleJs) => {
      await liveView(page, baseUrl, simBundleJs);
      await dir.begin(680, 380);

      dir.beat(1, 2, "Open on-device AI Model Manager (/data/models)");
      await dir.holdFrames(32, { motion: true });
      const modelsBtn = page.locator('[data-workspace="pipelines"] button', { hasText: /^Models$/ }).first();
      await dir.focusAndClick(modelsBtn, "Open Models Manager", { zoom: 1.48, moveFrames: 26, preHoldFrames: 34, revealFrames: 36 });
      await page.locator("[data-model-run]").first().waitFor({ state: "visible", timeout: 6000 }).catch(() => {});

      dir.beat(2, 2, "Click Run on Camera to deploy live FUEL & Robot detection");
      const runBtn = page.locator("[data-model-run]").first();
      if (await runBtn.isVisible().catch(() => false)) {
        await page.evaluate(() => window.__pdFrcSim?.switchMode("ai-models"));
        await dir.focusAndClick(runBtn, "Run on camera", { zoom: 1.44, moveFrames: 24, preHoldFrames: 34, revealFrames: 22 });
      }
      const doneBtn = page.locator("[data-models-modal] button", { hasText: /^Done$/ }).first();
      if (await doneBtn.isVisible().catch(() => false)) {
        await dir.focusAndClick(doneBtn, "Done", { zoom: 1.4, moveFrames: 22, preHoldFrames: 26, revealFrames: 20 });
      }
      await dir.holdFrames(82, { motion: true });
    },
  },

  // ---- Results: Official FRC 2026 REBUILT 3D Field & 3D Depth ----
  {
    name: "demo-field-orbit",
    badge: "RESULTS · FRC 2026 REBUILT 3D FIELD",
    hasRealTimeAnim: true,
    run: async (page, dir, baseUrl) => {
      await startLiveTags(page, baseUrl);
      await page.goto(`${baseUrl}/#/board/${DEMO_BOARD_ID}?tab=results`);
      await page.waitForSelector('[data-results-pane="field"] canvas', { timeout: 15000 });
      await page.locator('[data-workspace="field"]').getByText(/^X \d/).first().waitFor({ state: "visible", timeout: 15000 });
      await page.waitForTimeout(1150);
      await dir.begin(640, 390);

      dir.beat(1, 1, "Orbit the official 2026 REBUILT field: 32 tags, the robot localized live from tag 7");
      await dir.holdFrames(36);
      const canvas = page.locator('[data-results-pane="field"] canvas').first();
      await dir.dragCanvas(canvas, -225, -42, { moveFrames: 24, dragFrames: 82, afterFrames: 22 });
      await dir.dragCanvas(canvas, 105, 22, { moveFrames: 18, dragFrames: 48, afterFrames: 52 });
    },
  },

  {
    name: "demo-field-viewpoints",
    badge: "RESULTS · LOCALIZATION CAMERA VIEWPOINTS",
    hasRealTimeAnim: true,
    run: async (page, dir, baseUrl) => {
      await startLiveTags(page, baseUrl);
      await page.goto(`${baseUrl}/#/board/${DEMO_BOARD_ID}?tab=results`);
      await page.waitForSelector('[data-results-pane="field"] canvas', { timeout: 15000 });
      await page.locator('[data-workspace="field"]').getByText(/^X \d/).first().waitFor({ state: "visible", timeout: 15000 });
      await page.waitForTimeout(1150);
      await dir.begin(660, 360);

      dir.beat(1, 2, "Switch from the field to Robot Space, then to the seen tag's own space");
      await dir.holdFrames(24);
      const robotBtn = page.locator('[data-workspace="field"] button', { hasText: /^Robot$/ }).first();
      await dir.focusAndClick(robotBtn, "Robot Space", { zoom: 1.46, moveFrames: 24, preHoldFrames: 32, revealFrames: 48 });
      const tagBtn = page.locator('[data-workspace="field"] button', { hasText: /^Tag$/ }).first();
      if (await tagBtn.count()) {
        await dir.focusAndClick(tagBtn, "Tag Space", { zoom: 1.46, moveFrames: 24, preHoldFrames: 32, revealFrames: 48 });
      }

      dir.beat(2, 2, "Preview live Camera POV to verify calibrated frustum alignment");
      const povBtn = page.locator('[data-workspace="field"] button', { hasText: /^Camera POV$/ }).first();
      if (await povBtn.count()) {
        await dir.focusAndClick(povBtn, "Camera POV", { zoom: 1.46, moveFrames: 24, preHoldFrames: 32, revealFrames: 68 });
      }
    },
  },

  {
    name: "demo-3d-measure",
    badge: "RESULTS · 3D TAPE MEASURE TOOL",
    hasRealTimeAnim: true,
    run: async (page, dir, baseUrl) => {
      await startLiveTags(page, baseUrl);
      await page.goto(`${baseUrl}/#/board/${DEMO_BOARD_ID}?tab=results`);
      await page.waitForSelector('[data-results-pane="field"] canvas', { timeout: 15000 });
      await page.locator('[data-workspace="field"]').getByText(/^X \d/).first().waitFor({ state: "visible", timeout: 15000 });
      await page.waitForTimeout(1150);
      await dir.begin(640, 390);

      dir.beat(1, 2, "Enable 3D Measure (M) — snaps to ◆ Corners, ▲ Midpoints, ━ Edges & Tags");
      await dir.holdFrames(24);
      const measureBtn = page.locator('[data-workspace="field"] [data-measure-toggle]').first();
      await dir.focusAndClick(measureBtn, "3D Measure (M)", { zoom: 1.46, moveFrames: 24, preHoldFrames: 30, revealFrames: 24 });

      dir.beat(2, 2, "Snap across REBUILT CAD edges for live 3D, 2D & ΔXYZ (Shift = freehand)");
      const canvas = page.locator('[data-results-pane="field"] canvas').first();
      const cbox = await dir.boxOf(canvas);
      if (cbox) {
        // Point A: Blue Hub CAD edge/tag on the left-center of the default overview
        const ax = cbox.x + cbox.width * 0.35;
        const ay = cbox.y + cbox.height * 0.44;
        await dir.pointClick(ax, ay, "Point A");

        // Rubber-band sweep across the FUEL zone to the Red Hub CAD edge, then the second point
        const bx = cbox.x + cbox.width * 0.59;
        const by = cbox.y + cbox.height * 0.48;
        const sweepFrames = dir.mv(46);
        for (let i = 1; i <= sweepFrames; i++) {
          const u = easeInOutCubic(i / sweepFrames);
          const px = ax + (bx - ax) * u;
          const py = ay + (by - ay) * u;
          await page.mouse.move(px, py);
          await page.evaluate(([x, y]) => window.__pdDirector?.setPos(x, y, false, false), [px, py]);
          await dir.stepFrame({ motion: true });
        }
        dir.curX = bx;
        dir.curY = by;
        await dir.pointClick(bx, by, "Point B", { moveFrames: 2 });
        await dir.holdFrames(30);

        // Gentle orbit to show the locked 3D ruler, orthogonal ΔXYZ guides & floating m/in pill in 3D!
        await dir.dragCanvas(canvas, -110, -24, { moveFrames: 18, dragFrames: 48, afterFrames: 52 });
      } else {
        await dir.holdFrames(80);
      }
    },
  },

  {
    name: "demo-depth-split",
    badge: "RESULTS · LIVE 2D & 3D DEPTH",
    hasRealTimeAnim: true,
    run: async (page, dir, baseUrl) => {
      await enableBoardVision(baseUrl, { styx: true });
      await page.goto(`${baseUrl}/#/board/${DEMO_BOARD_ID}?tab=results`);
      await page.waitForSelector('[data-results-pane="field"] canvas', { timeout: 15000 });
      await startLiveDepth(page, baseUrl);
      await page.waitForTimeout(700);
      await dir.begin(660, 380);

      dir.beat(1, 3, "Unified Results shows live 2D Turbo depth and 3D depth points together");
      await dir.holdFrames(36);

      dir.beat(2, 3, "Click Focus Cloud to frame the live 3D map and depth cloud");
      const focusBtn = page.locator('[data-workspace="field"] [data-focus-cloud]').first();
      if (await focusBtn.count()) {
        await dir.focusAndClick(focusBtn, "Focus Map / Depth", {
          zoom: 1.44,
          moveFrames: 24,
          preHoldFrames: 30,
          revealFrames: 40,
        });
      } else {
        await dir.holdFrames(40);
      }

      dir.beat(3, 3, "Drag to orbit the live 3D point cloud and keyframe trajectory");
      const canvas = page.locator('[data-results-pane="field"] canvas').first();
      await dir.dragCanvas(canvas, 175, -28, { moveFrames: 22, dragFrames: 64, afterFrames: 44 });
    },
  },

  {
    name: "demo-results-split",
    badge: "RESULTS · FIELD ENVIRONMENTS",
    hasRealTimeAnim: true,
    run: async (page, dir, baseUrl) => {
      await startLiveTags(page, baseUrl);
      await page.goto(`${baseUrl}/#/board/${DEMO_BOARD_ID}?tab=results`);
      await page.waitForSelector('[data-results-pane="field"] canvas', { timeout: 15000 });
      await page.locator('[data-workspace="field"]').getByText(/^X \d/).first().waitFor({ state: "visible", timeout: 15000 });
      await page.waitForTimeout(900);
      await dir.begin(660, 380);

      dir.beat(1, 3, "Click Field ▾ to switch between FRC, FTC BIOBUZZ, Empty Fields & Open World");
      await dir.holdFrames(24);
      const fieldBtn = page.locator('[data-workspace="field"] [data-space="field"]').first();
      await dir.focusAndClick(fieldBtn, "Field ▾ Menu", { zoom: 1.44, moveFrames: 24, preHoldFrames: 28, revealFrames: 28 });

      dir.beat(2, 3, "Switch cleanly to the official FTC 2027 BIOBUZZ 3D field");
      const ftcOpt = page.locator('[data-workspace="field"] [data-field-menu] [data-field-env="ftc2027"]').first();
      if (await ftcOpt.isVisible().catch(() => false)) {
        await dir.focusAndClick(ftcOpt, "FTC 2027 BIOBUZZ", { zoom: 1.44, moveFrames: 22, preHoldFrames: 26, revealFrames: 56 });
      } else {
        await dir.holdFrames(56);
      }

      dir.beat(3, 3, "Switch to Open World (Infinite) for an endless studio grid");
      await dir.focusAndClick(fieldBtn, "Field ▾ Menu", { zoom: 1.44, moveFrames: 20, preHoldFrames: 22, revealFrames: 20 });
      const openOpt = page.locator('[data-workspace="field"] [data-field-menu] [data-field-env="open-grid"]').first();
      if (await openOpt.isVisible().catch(() => false)) {
        await dir.focusAndClick(openOpt, "Open World (Infinite)", { zoom: 1.44, moveFrames: 20, preHoldFrames: 24, revealFrames: 56 });
      } else {
        await dir.holdFrames(56);
      }
    },
  },

  // ---- Calibration & 3D Robot Mount ----
  {
    name: "demo-charuco-print",
    badge: "CALIBRATION · 100%-SCALE CHARUCO TARGET",
    simMode: "charuco",
    run: async (page, dir, baseUrl, simBundleJs) => {
      await page.goto(`${baseUrl}/#/board/${DEMO_BOARD_ID}?tab=calibration`);
      await page.waitForSelector('[data-workspace="calibration"]', { timeout: 15000 });
      await page.locator('[data-workspace="calibration"] button', { hasText: /Capture/i }).first().click();
      await page.waitForTimeout(250);
      await mountSimCamera(page, simBundleJs, "charuco");
      await dir.begin(640, 380);

      dir.beat(1, 2, "Open Board & Resolution from the Calibration wizard");
      await dir.holdFrames(34, { motion: true });
      const step2 = page.locator('[data-workspace="calibration"] button', { hasText: /Board & Resolution/i }).first();
      await dir.focusAndClick(step2, "Board & Print Target", { zoom: 1.46, moveFrames: 26, preHoldFrames: 34, revealFrames: 42 });

      dir.beat(2, 2, "Save 100%-scale PDF or print exact-mm PD-CH-9×6 ChArUco target");
      const printBtn = page.locator('[data-workspace="calibration"] [data-calib-print], [data-workspace="calibration"] button:has-text("Print 100%")').first();
      if (await printBtn.isVisible().catch(() => false)) {
        await dir.highlightHover(printBtn, "Print 100% Scale (No Fit)", { zoom: 1.44, moveFrames: 24, holdFrames: 36, revealFrames: 56 });
      } else {
        await dir.holdFrames(76);
      }
    },
  },

  {
    name: "demo-charuco-capture",
    badge: "CALIBRATION · CHARUCO 9-ZONE COVERAGE",
    simMode: "charuco",
    run: async (page, dir, baseUrl, simBundleJs) => {
      await page.goto(`${baseUrl}/#/board/${DEMO_BOARD_ID}?tab=calibration`);
      await page.waitForSelector('[data-workspace="calibration"]', { timeout: 15000 });
      await page.locator('[data-workspace="calibration"] button', { hasText: /Capture/i }).first().click();
      await page.waitForTimeout(250);
      await mountSimCamera(page, simBundleJs, "charuco");
      await dir.begin(640, 380);

      dir.beat(1, 2, "The board's corners, found as the camera sees them");
      await dir.holdFrames(102, { motion: true });

      dir.beat(2, 2, "Tilt it across all 9 zones to cover the whole picture");
      await dir.holdFrames(152, { motion: true });
    },
  },

  {
    name: "demo-robot-mount",
    badge: "CALIBRATION · 3D WPILIB FLU CAMERA MOUNT",
    hasRealTimeAnim: true,
    run: async (page, dir, baseUrl) => {
      // A mount is kept for a camera of the board's Styx: seed a starting front mount so all 6 fields load live.
      await enableBoardVision(baseUrl, { styx: true });
      await bridgeCall(baseUrl, "board.camera.mount.set", {
        id: DEMO_BOARD_ID,
        camera: "cam0",
        transform: {
          translation: { x: 0.24, y: 0.0, z: 0.36 },
          rotation: { x: -0.5, y: 0.5, z: -0.5, w: 0.5 },
        },
      }).catch(() => {});
      await page.goto(`${baseUrl}/#/board/${DEMO_BOARD_ID}?tab=calibration`);
      await page.waitForSelector('[data-workspace="calibration"] canvas', { timeout: 15000 });
      await page.locator("[data-calib-mount-save]:enabled").waitFor({ timeout: 10000 });
      await page.waitForTimeout(400);
      await dir.begin(620, 390);

      dir.beat(1, 2, "Tune WPILib FLU camera pitch — watch the 3D frustum tilt live");
      const rigCanvas = page.locator('[data-workspace="calibration"] canvas').first();
      await dir.dragCanvas(rigCanvas, 150, -22, { moveFrames: 20, dragFrames: 42, afterFrames: 10 });
      const numInputs = page.locator('[data-workspace="calibration"] input[type="number"]');
      if ((await numInputs.count()) >= 9) {
        const pitchIn = numInputs.nth(8);
        if (await pitchIn.isVisible().catch(() => false)) {
          await dir.focusAndClick(pitchIn, "Set Camera Pitch -20°", { zoom: 1.48, moveFrames: 24, preHoldFrames: 32, afterFrames: 10, zoomOutAfter: false });
          await page.keyboard.press("Control+a");
          await dir.typeText("-20", 4);
          await page.keyboard.press("Enter");
          await dir.zoomOut(42);
        }
      }

      dir.beat(2, 2, "Save calibrated FLU mount extrinsics directly onto Raze");
      const saveBtn = page.locator('[data-workspace="calibration"] button', { hasText: /Save on/i }).first();
      await page.locator("[data-calib-mount-save]:enabled").waitFor({ timeout: 10000 });
      if (await saveBtn.count()) {
        await dir.focusAndClick(saveBtn, "Save Mount to Board", { zoom: 1.45, moveFrames: 24, preHoldFrames: 34, revealFrames: 68 });
      } else {
        await dir.holdFrames(68);
      }
    },
  },

  // ---- Telemetry, LEDs & System Operations ----
  {
    name: "demo-telemetry-grid",
    badge: "TELEMETRY GRID · LIVE DASHBOARD PAGES",
    simMode: "apriltag",
    hasRealTimeAnim: true,
    run: async (page, dir, baseUrl, simBundleJs) => {
      await enableBoardVision(baseUrl, { styx: true });
      await page.goto(`${baseUrl}/#/devices`);
      await waitAppReady(page);
      // A team's own pages: widgets on readings the simulated board really has.
      await page.evaluate((boardId) => {
        const w = (id, kind, title, sourceKey, col, row, width, h, more) => ({ id, kind, title, boardId, sourceKey, col, row, w: width, h, ...more });
        const pages = [
          { id: "drive", name: "Drive", cols: 12, rows: 8, widgets: [
            w("g-wind", "compass", "Wind", "lemnos.vane0:angle", 1, 1, 4, 5, { unit: "°", min: -180, max: 180, color: "#38bdf8" }),
            w("g-temp", "gauge", "Temperature", "lemnos.gauge1:temperature", 5, 1, 4, 5, { unit: "°C", min: 0, max: 60, warn: 45, color: "#f59e0b" }),
            w("g-imu", "imu", "3D IMU Attitude", "imu:3d", 9, 1, 4, 5, { color: "#a855f7" }),
            w("g-accel", "chart", "Acceleration", "lemnos.unit3:accel_x", 1, 6, 8, 3, { unit: "m/s²", min: -2, max: 2, color: "#e5484d" }),
            w("g-press", "bar", "Pressure", "lemnos.gauge1:pressure", 9, 6, 4, 3, { unit: "kPa", min: 90, max: 110, color: "#10b981" }),
          ] },
          { id: "vision", name: "Vision", cols: 12, rows: 8, widgets: [
            w("g-cam", "camera", "Front Camera", "camera:0", 1, 1, 8, 8, { color: "#38bdf8" }),
            w("g-speed", "chart", "Wind Speed", "lemnos.vane0:speed", 9, 1, 4, 4, { unit: "m/s", color: "#38bdf8" }),
            w("g-temp2", "gauge", "Temperature", "lemnos.gauge1:temperature", 9, 5, 4, 4, { unit: "°C", min: 0, max: 60, warn: 45, color: "#f59e0b" }),
          ] },
        ];
        localStorage.setItem("atlas.elastic.pages.v3", JSON.stringify(pages));
      }, DEMO_BOARD_ID);
      await page.goto(`${baseUrl}/#/dashboard`);
      await page.locator("button", { hasText: /^Vision$/ }).first().waitFor({ state: "visible", timeout: 12000 });
      await mountSimCamera(page, simBundleJs, "apriltag");
      await page.waitForTimeout(450);
      await dir.begin(640, 360);

      dir.beat(1, 2, "A page of widgets on one board's live readings");
      await dir.holdFrames(48);

      dir.beat(2, 2, "Switch to the Vision page: camera, chart and gauge");
      const visionTab = page.locator("button", { hasText: /^Vision$/ }).first();
      await dir.focusAndClick(visionTab, "Vision Dashboard", { zoom: 1.46, moveFrames: 26, preHoldFrames: 36, revealFrames: 88 });
    },
  },

  {
    name: "demo-led-studio",
    badge: "LED STUDIO · 16-LED RING AUTHORING",
    hasRealTimeAnim: true,
    run: async (page, dir, baseUrl) => {
      // The simulated board has no LED ring unless told to: without one, Apply is refused.
      await bridgeCall(baseUrl, "sim.node", { enable_device: "ring", helios: true });
      for (let i = 0; !(await bridgeCall(baseUrl, "board.ring.get", { id: DEMO_BOARD_ID }).catch(() => null)); i++) {
        if (i === 100) throw new Error("the demo board never listed its LED ring");
        await new Promise((r) => setTimeout(r, 150));
      }
      await page.goto(`${baseUrl}/#/leds`);
      await waitAppReady(page);
      await page.locator(".main button", { hasText: /^Rainbow Wave$/ }).first().waitFor({ state: "visible", timeout: 12000 });
      await page.waitForTimeout(350);
      await dir.begin(700, 380);

      dir.beat(1, 2, "Preview Rainbow Wave & Alliance Split shaders on the 16-LED ring");
      await dir.holdFrames(22);
      const rainbowBtn = page.locator(".main button", { hasText: /^Rainbow Wave$/ }).first();
      await dir.focusAndClick(rainbowBtn, "Rainbow Wave", { zoom: 1.46, moveFrames: 24, preHoldFrames: 30, revealFrames: 36 });
      const allianceBtn = page.locator(".main button", { hasText: /^Alliance Split$/ }).first();
      if (await allianceBtn.count()) {
        await dir.focusAndClick(allianceBtn, "Alliance Split", { zoom: 1.46, moveFrames: 24, preHoldFrames: 30, revealFrames: 38 });
      }

      dir.beat(2, 2, "Apply the custom 16-LED ring pattern live to Raze hardware");
      const applyBtn = page.locator(".main button", { hasText: /^Apply$/ }).first();
      if (await applyBtn.count()) {
        await dir.focusAndClick(applyBtn, "Apply to Raze Ring", { zoom: 1.46, moveFrames: 24, preHoldFrames: 32, revealFrames: 64 });
      } else {
        await dir.holdFrames(64);
      }
    },
  },

  {
    name: "demo-ota-slots",
    badge: "SYSTEM · ATOMIC A/B OS SLOTS & OTA",
    hasRealTimeAnim: true,
    run: async (page, dir, baseUrl) => {
      await page.goto(`${baseUrl}/#/board/${DEMO_BOARD_ID}`);
      await page.waitForSelector('[data-ws="system"]', { timeout: 15000 });
      await page.waitForSelector("[data-imu-viewer] canvas", { timeout: 10000 }).catch(() => {});
      await page.waitForTimeout(450);
      await dir.begin(700, 340);

      dir.beat(1, 2, "Open System ▾ → Updates & Slots to inspect A/B OS slots");
      await dir.holdFrames(20);
      await dir.focusAndClick(page.locator('[data-ws="system"]'), "System Menu", { zoom: 1.46, moveFrames: 24, preHoldFrames: 30, afterFrames: 10, zoomOutAfter: false });
      await dir.focusAndClick(page.locator('[data-system-menu] [data-ws="slots"]'), "Updates & Slots", { zoom: 1.46, moveFrames: 22, preHoldFrames: 32, revealFrames: 48 });

      dir.beat(2, 2, "Review active/standby slot health & open Atomic OTA Uploader");
      const installBtn = page.locator(".main button", { hasText: /Install \/ Update OS/i }).first();
      if (await installBtn.count()) {
        await dir.highlightHover(installBtn, "Install / Update OS (OTA)", { zoom: 1.46, moveFrames: 24, holdFrames: 38, revealFrames: 64 });
      } else {
        await dir.holdFrames(64);
      }
    },
  },

  {
    name: "demo-diagnostics-bundle",
    badge: "SYSTEM · LIVE LOGS & DIAGNOSTICS BUNDLE",
    hasRealTimeAnim: true,
    run: async (page, dir, baseUrl) => {
      await page.goto(`${baseUrl}/#/board/${DEMO_BOARD_ID}`);
      await page.waitForSelector('[data-ws="system"]', { timeout: 15000 });
      await page.waitForSelector("[data-imu-viewer] canvas", { timeout: 10000 }).catch(() => {});
      await page.waitForTimeout(450);
      await dir.begin(700, 340);

      dir.beat(1, 2, "Open System ▾ → Logs to inspect real-time systemd unit output");
      await dir.holdFrames(20);
      await dir.focusAndClick(page.locator('[data-ws="system"]'), "System Menu", { zoom: 1.46, moveFrames: 24, preHoldFrames: 30, afterFrames: 10, zoomOutAfter: false });
      await dir.focusAndClick(page.locator('[data-system-menu] [data-ws="logs"]'), "Live Board Logs", { zoom: 1.46, moveFrames: 22, preHoldFrames: 32, revealFrames: 46 });
      const diagBtn = page.locator(".main button", { hasText: /Export Diagnostics/i }).first();
      await diagBtn.waitFor({ state: "visible", timeout: 5000 }).catch(() => {});

      dir.beat(2, 2, "Export a 1-click offline Diagnostics Bundle (.zip) for pit triage");
      if (await diagBtn.isVisible().catch(() => false)) {
        await dir.highlightHover(diagBtn, "Export Diagnostics (.zip)", { zoom: 1.48, moveFrames: 24, holdFrames: 38, revealFrames: 64 });
      } else {
        await dir.holdFrames(64);
      }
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

export async function verifyHardwareGpu(page) {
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
  requireOwnSession();
  const simBundleJs = buildSimFrcBundle();

  const browser = await chromium.launch({
    headless: true,
    args: ["--use-gl=angle", "--use-angle=gl-egl", "--enable-webgl", "--ignore-gpu-blocklist"],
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
  const failed = [];
  try {
    for (const scenario of selected) {
      console.log(`\n▶ Recording ${scenario.name}.gif (hardware GPU, ${FPS} FPS)...`);
      const workDir = mkdtempSync(join(targetRoot, "tmp-vid-"));
      const framesDir = join(workDir, "frames");
      mkdirSync(framesDir, { recursive: true });

      // Each walkthrough gets a fresh simulated world: what one turns on (a vision catalog, a run) never shows
      // in the next.
      const dataDir = mkdtempSync(join(targetRoot, "tmp-vid-bridge-"));
      const bridge = await startBridge(dataDir);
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
        for (let i = 0; i < END_HOLD_FRAMES; i++) await dir.stepFrame();
      } catch (error) {
        // The others are still recorded; this one keeps the picture it had, and the run ends non-zero.
        console.error(`  ✗ ${scenario.name}: ${error.message.split("\n").slice(0, 4).join(" ")}`);
        failed.push(scenario.name);
        rmSync(workDir, { recursive: true, force: true });
        continue;
      } finally {
        await atlasCtx.close();
        bridge.stop();
        rmSync(dataDir, { recursive: true, force: true });
      }

      try {
        const { bgPng, rimPng, pills } = await renderStudioChrome(studioPage, scenario.badge, dir.steps, workDir);
        const outGif = join(outDir, `${scenario.name}.gif`);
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
            outGif,
            fps: FPS,
            gifski: process.env.GIFSKI || "gifski",
            inspectDir,
          }),
        );
        const jsonOut = execFileSync("python3", [composerPy, specPath], { encoding: "utf8" }).trim();
        const info = JSON.parse(jsonOut.split("\n").pop());
        results.push({ name: `${scenario.name}.gif`, ...info });
        console.log(
          `  ✓ ${scenario.name}.gif  ${info.width}x${info.height}  ${info.frames}f @ ${info.fps}fps (${info.durationSec}s)  ` +
            `GIF ${(info.gifBytes / 1024).toFixed(1)} KB  ` +
            `[effMotionFPS=${info.effMotionFps} maxConsecDup=${info.maxConsecDupMotion} beats=${JSON.stringify(info.beatsSeen)}]`,
        );
      } finally {
        rmSync(workDir, { recursive: true, force: true });
      }
    }
  } finally {
    await studioCtx.close();
    await browser.close();
  }

  console.log("\n=== Walkthrough GIFs ===");
  let total = 0;
  for (const r of results) {
    total += r.gifBytes;
    console.log(
      `  ${r.name.padEnd(32)} ${r.width}x${r.height}  ${String(r.frames).padStart(4)}f @ ${r.fps}fps  ${String(r.durationSec).padStart(5)}s  ` +
        `GIF ${(r.gifBytes / 1024).toFixed(1).padStart(7)} KB  eff=${r.effMotionFps}fps dupMax=${r.maxConsecDupMotion}`,
    );
  }
  console.log(`Total: ${results.length} GIFs, ${(total / (1024 * 1024)).toFixed(2)} MB`);
  // The stills the app shows in place of the GIFs it does not ship (gif-posters.py).
  execFileSync("python3", [join(__dirname, "gif-posters.py"), outDir], { stdio: "inherit" });
  if (failed.length > 0) throw new Error(`not recorded: ${failed.join(", ")}`);
}

// The showcase (capture-showcase.mjs) imports the engine above; only a direct run records the GIFs.
if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) {
  main().catch((err) => {
    console.error(err);
    process.exit(1);
  });
}
