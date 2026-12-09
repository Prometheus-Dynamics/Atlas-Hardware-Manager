// Reproducible Prometheus Studio animated walkthrough GIF generator.
// Records real Atlas UI sessions via Playwright Chromium recordVideo (WebGL enabled),
// injects a smooth cubic-bezier SVG cursor + expanding Prometheus crimson click ripples,
// composites each recording into a 960x576 Prometheus Studio canvas (deep obsidian-slate
// radial backdrop, crimson ambient top-rim glow, rounded 14px Atlas card, 30px header
// strip, floating glassmorphic step pills, and bottom crimson progress bar), and encodes
// lean, crisp looping GIFs via 2-pass ffmpeg into apps/docs/public/media/.
//
// Usage:
//   node apps/docs/scripts/capture-gifs.mjs
//   node apps/docs/scripts/capture-gifs.mjs --live-url http://172.31.209.217:5800
//   node apps/docs/scripts/capture-gifs.mjs --only demo-fleet-overview,demo-led-studio --sheets /tmp/sheets
import { execFileSync, spawn } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, rmSync, statSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = dirname(fileURLToPath(import.meta.url));
const docsRoot = resolve(__dirname, "..");
const repoRoot = resolve(docsRoot, "../..");
const desktopRoot = join(repoRoot, "apps/desktop");
const outDir = join(docsRoot, "public/media");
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

const ATLAS_W = 1216;
const ATLAS_H = 664;
const STUDIO_W = 960;
const STUDIO_H = 576;
const CARD_X = 24;
const CARD_Y = 24;
const CARD_W = 912;
const CARD_H = 528;
const HDR_H = 30;
const VP_X = CARD_X;
const VP_Y = CARD_Y + HDR_H; // 54
const VP_W = CARD_W; // 912
const VP_H = CARD_H - HDR_H; // 498
const DEFAULT_FPS = 14;
const TARGET_MAX_DUR_SEC = 5.8;
const MAX_GIF_BYTES = 1220 * 1024;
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
const liveUrlArg = parseArg("--live-url") || process.env.ATLAS_LIVE_URL || null;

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

async function probeLiveBoard(url) {
  if (!url) return null;
  const clean = url.replace(/\/$/, "");
  try {
    const ctrl = new AbortController();
    const t = setTimeout(() => ctrl.abort(), 2500);
    const r = await fetch(`${clean}/`, { signal: ctrl.signal });
    clearTimeout(t);
    if (r.ok) return clean;
  } catch {}
  return null;
}

function probeDurationSec(videoPath) {
  const out = execFileSync(
    "ffprobe",
    ["-v", "error", "-show_entries", "format=duration", "-of", "default=nk=1:nw=1", videoPath],
    { encoding: "utf8" },
  ).trim();
  const parsed = Number.parseFloat(out);
  if (Number.isFinite(parsed) && parsed > 0) return parsed;
  const framesOut = execFileSync(
    "ffprobe",
    [
      "-v",
      "error",
      "-select_streams",
      "v:0",
      "-count_packets",
      "-show_entries",
      "stream=nb_read_packets,r_frame_rate",
      "-of",
      "csv=p=0",
      videoPath,
    ],
    { encoding: "utf8" },
  ).trim();
  const [rateStr, pktStr] = framesOut.split(",");
  const [num, den] = (rateStr || "25/1").split("/").map(Number);
  const fps = num && den ? num / den : 25;
  const pkts = Number(pktStr) || 0;
  return pkts > 0 ? pkts / fps : 6.0;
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
        <stop offset="50%" stop-color="#fb7185" stop-opacity="0.85" />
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
    background: rgba(9, 12, 18, 0.89);
    border: 1px solid rgba(255, 255, 255, 0.17);
    box-shadow:
      0 10px 26px rgba(0, 0, 0, 0.68),
      0 0 0 1px rgba(225, 29, 72, 0.24),
      0 1px 0 rgba(255, 255, 255, 0.12) inset;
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
    box-shadow: 0 0 10px rgba(225, 29, 72, 0.55);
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

async function installCursorOverlay(page) {
  await page.evaluate(() => {
    if (document.getElementById("pd-gif-cursor-layer")) return;
    const style = document.createElement("style");
    style.id = "pd-gif-cursor-style";
    style.textContent = `
      #pd-gif-cursor-layer {
        position: fixed;
        inset: 0;
        pointer-events: none;
        z-index: 2147483647;
        overflow: hidden;
      }
      #pd-gif-cursor {
        position: absolute;
        left: 0;
        top: 0;
        width: 28px;
        height: 28px;
        transform: translate3d(-80px, -80px, 0);
        filter: drop-shadow(0 3px 6px rgba(0, 0, 0, 0.78));
        will-change: transform;
      }
      @keyframes pdClickRipple {
        0%   { transform: scale(0.4); opacity: 0.96; }
        100% { transform: scale(3.2); opacity: 0; }
      }
      .pd-gif-ripple {
        position: absolute;
        width: 20px;
        height: 20px;
        margin-left: -10px;
        margin-top: -10px;
        border-radius: 50%;
        border: 2.5px solid #fb7185;
        background: rgba(225, 29, 72, 0.26);
        box-shadow: 0 0 14px rgba(225, 29, 72, 0.85);
        animation: pdClickRipple 460ms cubic-bezier(0.16, 1, 0.3, 1) forwards;
        pointer-events: none;
      }
    `;
    document.head.appendChild(style);

    const layer = document.createElement("div");
    layer.id = "pd-gif-cursor-layer";
    layer.innerHTML = `
      <svg id="pd-gif-cursor" viewBox="0 0 28 28" fill="none" xmlns="http://www.w3.org/2000/svg">
        <path d="M5.5 3.5L22.5 14.2L14.4 15.8L11.2 23.8L5.5 3.5Z" fill="#ffffff" stroke="#090c12" stroke-width="2.1" stroke-linejoin="round"/>
        <path d="M7.2 6.2L19.4 13.8L13.5 14.9L11.1 20.8L7.2 6.2Z" fill="#ffffff"/>
        <circle cx="5.5" cy="3.5" r="2.2" fill="#e11d48" opacity="0.95"/>
      </svg>`;
    document.body.appendChild(layer);

    window.__pdCursor = {
      setPos(x, y, pressed = false) {
        const el = document.getElementById("pd-gif-cursor");
        if (el) {
          const sc = pressed ? 0.86 : 1;
          el.style.transform = `translate3d(${(x - 5).toFixed(1)}px, ${(y - 3).toFixed(1)}px, 0) scale(${sc})`;
        }
      },
      spawnRipple(x, y) {
        const layerEl = document.getElementById("pd-gif-cursor-layer");
        if (!layerEl) return;
        const r = document.createElement("div");
        r.className = "pd-gif-ripple";
        r.style.left = `${x}px`;
        r.style.top = `${y}px`;
        layerEl.appendChild(r);
        setTimeout(() => r.remove(), 520);
      },
    };
  });
}

function easeInOutCubic(t) {
  return t < 0.5 ? 4 * t * t * t : 1 - Math.pow(-2 * t + 2, 3) / 2;
}

class WalkthroughDirector {
  constructor(page, tPageOpen) {
    this.page = page;
    this.tPageOpen = tPageOpen;
    this.curX = 608;
    this.curY = 332;
    this.tStart = null;
    this.steps = [];
  }

  async begin(x = 608, y = 332) {
    await installCursorOverlay(this.page);
    this.curX = x;
    this.curY = y;
    await this.page.mouse.move(x, y);
    await this.page.evaluate(([px, py]) => window.__pdCursor?.setPos(px, py, false), [x, y]);
    await this.page.waitForTimeout(60);
    this.tStart = Date.now();
  }

  step(idx, total, text) {
    const now = Date.now();
    if (this.tStart === null) this.tStart = now;
    const rel = (now - this.tStart) / 1000;
    if (this.steps.length > 0) {
      this.steps[this.steps.length - 1].end = rel;
    }
    this.steps.push({
      num: `${String(idx).padStart(2, "0")} / ${String(total).padStart(2, "0")}`,
      text,
      start: rel,
      end: rel + 10,
    });
    console.log(`    [${idx}/${total}] ${text}`);
  }

  async finishTimeline() {
    const now = Date.now();
    const totalSec = Math.max(2.0, (now - (this.tStart ?? now)) / 1000);
    const startOffsetFromOpen = Math.max(0, ((this.tStart ?? now) - this.tPageOpen) / 1000);
    // Give Playwright's screencast encoder ~550ms + 2 micro-nudges to flush all final frames cleanly
    await this.page.evaluate(([px, py]) => window.__pdCursor?.setPos(px + 0.5, py, false), [this.curX, this.curY]).catch(() => {});
    await this.page.waitForTimeout(280);
    await this.page.evaluate(([px, py]) => window.__pdCursor?.setPos(px, py, false), [this.curX, this.curY]).catch(() => {});
    await this.page.waitForTimeout(280);
    if (this.steps.length > 0) {
      this.steps[this.steps.length - 1].end = totalSec + 1.0;
    }
    return { totalSec: totalSec + 0.56, startOffsetFromOpen, steps: this.steps };
  }

  async pause(ms) {
    await installCursorOverlay(this.page);
    await this.page.waitForTimeout(ms);
  }

  async moveTo(tx, ty, durationMs = 300) {
    await installCursorOverlay(this.page);
    const sx = this.curX;
    const sy = this.curY;
    const dx = tx - sx;
    const dy = ty - sy;
    const dist = Math.hypot(dx, dy);
    const arc = Math.min(30, dist * 0.13) * (dx >= 0 ? -1 : 1);
    const nx = dist > 1 ? -dy / dist : 0;
    const ny = dist > 1 ? dx / dist : 0;
    const cx = (sx + tx) / 2 + nx * arc;
    const cy = (sy + ty) / 2 + ny * arc;
    const steps = Math.max(5, Math.round(durationMs / 32));
    const stepMs = Math.max(18, Math.round(durationMs / steps));

    for (let i = 1; i <= steps; i++) {
      const t = easeInOutCubic(i / steps);
      const u = 1 - t;
      const px = u * u * sx + 2 * u * t * cx + t * t * tx;
      const py = u * u * sy + 2 * u * t * cy + t * t * ty;
      await this.page.mouse.move(px, py);
      await this.page.evaluate(([x, y]) => window.__pdCursor?.setPos(x, y, false), [px, py]);
      await this.page.waitForTimeout(stepMs);
    }
    this.curX = tx;
    this.curY = ty;
  }

  async boxOf(locator) {
    try {
      await locator.scrollIntoViewIfNeeded({ timeout: 2500 }).catch(() => {});
      const box = await locator.boundingBox({ timeout: 3000 });
      if (box && box.width > 0 && box.height > 0) return box;
    } catch {}
    return null;
  }

  async moveToEl(locator, durationMs = 300) {
    const box = await this.boxOf(locator);
    if (!box) return false;
    await this.moveTo(box.x + box.width / 2, box.y + box.height / 2, durationMs);
    return true;
  }

  async clickAt(x, y, { moveMs = 300, afterMs = 460 } = {}) {
    await this.moveTo(x, y, moveMs);
    await this.page.evaluate(([px, py]) => {
      window.__pdCursor?.setPos(px, py, true);
      window.__pdCursor?.spawnRipple(px, py);
    }, [x, y]);
    await this.page.mouse.click(x, y);
    await this.page.waitForTimeout(85);
    await this.page.evaluate(([px, py]) => window.__pdCursor?.setPos(px, py, false), [x, y]);
    await this.page.waitForTimeout(Math.max(50, afterMs - 85));
  }

  async clickEl(locator, opts = {}) {
    const box = await this.boxOf(locator);
    if (!box) return false;
    await this.clickAt(box.x + box.width / 2, box.y + box.height / 2, opts);
    return true;
  }

  async dragCanvas(locator, dx, dy, { moveMs = 240, dragMs = 600, afterMs = 260 } = {}) {
    const box = await this.boxOf(locator);
    if (!box) return false;
    const sx = box.x + box.width * 0.5;
    const sy = box.y + box.height * 0.5;
    await this.moveTo(sx, sy, moveMs);
    await this.page.mouse.down();
    await this.page.evaluate(([px, py]) => window.__pdCursor?.setPos(px, py, true), [sx, sy]);
    const steps = Math.max(8, Math.round(dragMs / 40));
    const stepMs = Math.max(20, Math.round(dragMs / steps));
    for (let i = 1; i <= steps; i++) {
      const t = easeInOutCubic(i / steps);
      const px = sx + dx * t;
      const py = sy + dy * t;
      await this.page.mouse.move(px, py);
      await this.page.evaluate(([x, y]) => window.__pdCursor?.setPos(x, y, true), [px, py]);
      await this.page.waitForTimeout(stepMs);
    }
    await this.page.mouse.up();
    this.curX = sx + dx;
    this.curY = sy + dy;
    await this.page.evaluate(([px, py]) => window.__pdCursor?.setPos(px, py, false), [this.curX, this.curY]);
    await this.page.waitForTimeout(afterMs);
    return true;
  }

  async typeText(text, perCharMs = 75) {
    for (const ch of text) {
      await this.page.keyboard.type(ch);
      await this.page.waitForTimeout(perCharMs);
    }
  }
}

async function renderStudioComposite({
  studioPage,
  rawWebm,
  workflowBadge,
  timeline,
  outPath,
  sheetPath,
  workDir,
}) {
  const vidDur = probeDurationSec(rawWebm);
  // Map wall-clock [startOffsetFromOpen, startOffsetFromOpen + totalSec] proportionally onto
  // WebM duration so variable-framerate screencast never includes pre-load frames or clips Step 4.
  const wallTotal = Math.max(0.5, timeline.startOffsetFromOpen + timeline.totalSec);
  const startFrac = Math.min(0.75, Math.max(0, timeline.startOffsetFromOpen / wallTotal));
  const trimStart = Math.max(0, Math.min(vidDur - 1.5, vidDur * startFrac));
  const actualRawDur = Math.max(1.5, vidDur - trimStart);

  // Normalize playback duration into snappy studio pacing (<= TARGET_MAX_DUR_SEC)
  const speedScale = actualRawDur > TARGET_MAX_DUR_SEC ? TARGET_MAX_DUR_SEC / actualRawDur : 1.0;
  const outDur = actualRawDur * speedScale;

  // 1. Render static Prometheus studio backdrop + header card
  const bgPng = join(workDir, "studio-bg.png");
  await studioPage.setContent(STUDIO_BG_HTML(workflowBadge), { waitUntil: "domcontentloaded" });
  await studioPage.screenshot({ path: bgPng, type: "png" });

  // 2. Render transparent 14px rounded card rim & bottom corner mask
  const rimPng = join(workDir, "studio-rim.png");
  await studioPage.setContent(STUDIO_RIM_HTML, { waitUntil: "domcontentloaded" });
  await studioPage.screenshot({ path: rimPng, type: "png", omitBackground: true });

  // 3. Render transparent floating glassmorphic step pills (1 per step, scaled proportionally to outDur)
  const pillPngs = [];
  const timeRatio = outDur / Math.max(0.5, timeline.totalSec);
  for (let i = 0; i < timeline.steps.length; i++) {
    const s = timeline.steps[i];
    const p = join(workDir, `pill_${i}.png`);
    await studioPage.setContent(STUDIO_PILL_HTML(s.num, s.text), { waitUntil: "domcontentloaded" });
    await studioPage.screenshot({ path: p, type: "png", omitBackground: true });
    pillPngs.push({
      path: p,
      start: Math.max(0, s.start * timeRatio),
      end: Math.max(s.start * timeRatio + 0.1, s.end * timeRatio),
    });
  }

  // 4. Composite trimmed Atlas video onto studio backdrop at DEFAULT_FPS into lossless ffv1 intermediate
  const compMkv = join(workDir, "composited.mkv");
  const inputs = [
    "-loop",
    "1",
    "-framerate",
    String(DEFAULT_FPS),
    "-i",
    bgPng,
    "-ss",
    trimStart.toFixed(3),
    "-t",
    actualRawDur.toFixed(3),
    "-i",
    rawWebm,
    "-i",
    rimPng,
  ];
  for (const pp of pillPngs) {
    inputs.push("-i", pp.path);
  }

  const progY = CARD_Y + CARD_H - 4;
  // Gentle temporal denoise (hqdn3d) removes VP8 micro-flicker on dark UI surfaces so GIF stays crisp & compact
  const filters = [
    `[1:v]setpts=(PTS-STARTPTS)*${speedScale.toFixed(5)},fps=${DEFAULT_FPS},scale=${VP_W}:${VP_H}:flags=lanczos,hqdn3d=1.5:1.5:5:5[vp]`,
    `[0:v][vp]overlay=${VP_X}:${VP_Y}:shortest=1[s0]`,
    `color=c=0xe11d48:s=${CARD_W}x3:r=${DEFAULT_FPS}[pbar]`,
    `[s0][pbar]overlay=x='${CARD_X}-${CARD_W}+${CARD_W}*min(1,floor(16*t/${outDur.toFixed(3)}+1)/16)':y=${progY}:shortest=1[s1]`,
    `[0:v]crop=${CARD_X}:${STUDIO_H}:0:0[leftmask]`,
    `[s1][leftmask]overlay=0:0:shortest=1[s2]`,
    `[s2][2:v]overlay=0:0[s3]`,
  ];

  let prev = "s3";
  for (let i = 0; i < pillPngs.length; i++) {
    const pp = pillPngs[i];
    const inIdx = 3 + i;
    const next = i === pillPngs.length - 1 ? "outv" : `p${i}`;
    const endExpr = i === pillPngs.length - 1 ? (outDur + 1).toFixed(3) : pp.end.toFixed(3);
    filters.push(
      `[${prev}][${inIdx}:v]overlay=0:0:enable='between(t,${pp.start.toFixed(3)},${endExpr})'[${next}]`,
    );
    prev = next;
  }

  execFileSync(
    "ffmpeg",
    [
      "-y",
      "-loglevel",
      "error",
      ...inputs,
      "-filter_complex",
      filters.join(";"),
      "-map",
      `[${prev}]`,
      "-r",
      String(DEFAULT_FPS),
      "-t",
      outDur.toFixed(3),
      "-c:v",
      "ffv1",
      compMkv,
    ],
    { stdio: "inherit" },
  );

  // 5. 2-pass adaptive ffmpeg GIF encoder targeting crisp 400 KB – 1.22 MB per GIF
  const palettePath = join(workDir, "palette.png");
  const tiers = [
    { fps: 14, colors: 224, dither: "dither=bayer:bayer_scale=3" },
    { fps: 12, colors: 160, dither: "dither=bayer:bayer_scale=4" },
    { fps: 11, colors: 144, dither: "dither=none" },
    { fps: 9, colors: 112, dither: "dither=none" },
    { fps: 8, colors: 88, dither: "dither=none" },
  ];

  let sz = 0;
  let usedFps = DEFAULT_FPS;
  for (const tier of tiers) {
    usedFps = tier.fps;
    execFileSync(
      "ffmpeg",
      [
        "-y",
        "-loglevel",
        "error",
        "-i",
        compMkv,
        "-vf",
        `fps=${tier.fps},palettegen=max_colors=${tier.colors}:stats_mode=diff`,
        palettePath,
      ],
      { stdio: "inherit" },
    );
    execFileSync(
      "ffmpeg",
      [
        "-y",
        "-loglevel",
        "error",
        "-i",
        compMkv,
        "-i",
        palettePath,
        "-lavfi",
        `fps=${tier.fps}[v];[v][1:v]paletteuse=${tier.dither}:diff_mode=rectangle`,
        "-loop",
        "0",
        outPath,
      ],
      { stdio: "inherit" },
    );
    sz = statSync(outPath).size;
    if (sz <= MAX_GIF_BYTES) break;
  }

  const outFramesStr = execFileSync(
    "ffprobe",
    ["-v", "error", "-select_streams", "v:0", "-count_frames", "-show_entries", "stream=nb_read_frames", "-of", "csv=p=0", outPath],
    { encoding: "utf8" },
  ).trim();
  const outFrames = Number.parseInt(outFramesStr, 10) || Math.round(outDur * usedFps);

  if (sheetPath) {
    const idxs = [
      Math.min(1, Math.max(0, outFrames - 1)),
      Math.floor(outFrames * 0.34),
      Math.floor(outFrames * 0.67),
      Math.max(0, outFrames - 2),
    ];
    const selExpr = idxs.map((n) => `eq(n\\,${n})`).join("+");
    execFileSync(
      "ffmpeg",
      [
        "-y",
        "-loglevel",
        "error",
        "-i",
        outPath,
        "-vf",
        `select='${selExpr}',scale=480:288:flags=lanczos,tile=2x2`,
        "-frames:v",
        "1",
        sheetPath,
      ],
      { stdio: "inherit" },
    );
  }

  return { frames: outFrames, fps: usedFps, durationSec: +(outFrames / usedFps).toFixed(2), bytes: sz };
}

async function waitAppReady(page) {
  await page.waitForSelector("aside.side a.nav .dot", { timeout: 15000 });
  await page.waitForFunction(() => document.querySelectorAll("aside.side a.nav .dot").length >= 5, { timeout: 15000 });
  await page.waitForTimeout(300);
}

async function gotoLiveBoardWorkspace(page, liveUrl, tabLabel) {
  await page.goto(`${liveUrl}/`, { waitUntil: "domcontentloaded", timeout: 15000 });
  const navBtn = page.locator("aside.side button, aside.side a, .ws-tabs button", { hasText: tabLabel }).first();
  await navBtn.waitFor({ state: "visible", timeout: 15000 });
  await navBtn.click();
  await page.waitForTimeout(1800);
}

const SCENARIOS = [
  {
    name: "demo-fleet-overview",
    badge: "FLEET · OVERVIEW & QUICK JUMP",
    run: async (page, dir, { demoUrl }) => {
      await page.goto(`${demoUrl}/#/devices`);
      await waitAppReady(page);
      await page.locator(".main").getByText("bench-a").first().waitFor({ state: "visible", timeout: 12000 });
      await page.waitForTimeout(350);
      await dir.begin(400, 260);

      dir.step(1, 4, "Discover Raze cameras & SystemCore across the fleet");
      await dir.pause(600);
      const benchRow = page.locator("aside.side a.nav", { hasText: /bench-a/i }).first();
      await dir.moveToEl(benchRow, 320);

      dir.step(2, 4, "Open Raze cockpit — live vitals & 3D Orientation");
      await dir.clickEl(benchRow, { moveMs: 120, afterMs: 650 });
      await page.waitForSelector("[data-imu-viewer] canvas", { timeout: 10000 }).catch(() => {});
      await dir.pause(450);

      dir.step(3, 4, "Orbit live 3D IMU pose & pulse Locate LED ring");
      const imuCanvas = page.locator("[data-imu-viewer] canvas").first();
      await dir.dragCanvas(imuCanvas, 130, -34, { moveMs: 240, dragMs: 560, afterMs: 200 });
      const locateBtn = page.locator(".main button", { hasText: /^Locate$/ }).first();
      if (await locateBtn.count()) {
        await dir.clickEl(locateBtn, { moveMs: 260, afterMs: 360 });
      }

      dir.step(4, 4, "Jump anywhere instantly with Ctrl+K Quick Jump");
      const searchBtn = page.locator("header button", { hasText: /Search devices/i }).first();
      if (await searchBtn.count()) {
        await dir.clickEl(searchBtn, { moveMs: 240, afterMs: 320 });
      }
      const palInput = page.locator('.pal input, [role="dialog"] input, input[placeholder*="Jump"], input[placeholder*="Command"]').first();
      if (!(await palInput.isVisible().catch(() => false))) {
        await page.keyboard.press("Control+k");
        await palInput.waitFor({ state: "visible", timeout: 4000 }).catch(() => {});
      }
      await dir.pause(240);
      await dir.typeText("depth", 65);
      await dir.pause(1050);
    },
  },

  {
    name: "demo-cameras-controls",
    badge: "CAMERAS & PIPELINES · SIMPLE VIEW",
    run: async (page, dir, { demoUrl, liveUrl }) => {
      if (liveUrl) {
        // Strictly read-only focus switches on live Raze #2 (never stops or alters active pipelines!)
        await gotoLiveBoardWorkspace(page, liveUrl, /Cameras & Pipelines/i);
        await page.waitForSelector('[data-workspace="pipelines"] [data-pipeline-preview]', { timeout: 15000 });
        await page.waitForTimeout(1000);
        await dir.begin(560, 320);

        dir.step(1, 4, "Inspect live 120 FPS Raze camera stream in Simple view");
        await dir.pause(850);

        dir.step(2, 4, "Toggle real-time AprilTag & vision Overlay");
        const overlayBtn = page.locator('[data-workspace="pipelines"] button', { hasText: /^Overlay$/ }).first();
        await dir.clickEl(overlayBtn, { moveMs: 300, afterMs: 550 });
        await dir.clickEl(overlayBtn, { moveMs: 120, afterMs: 500 });

        dir.step(3, 4, "Inspect Pipeline Controls & Camera Controls side-by-side");
        const camCtrl = page.locator('[data-workspace="pipelines"]', { hasText: /Camera Controls/i }).locator("button, select").last();
        if (await camCtrl.count()) {
          await dir.moveToEl(camCtrl, 320);
          await dir.pause(550);
        } else {
          await dir.pause(600);
        }

        dir.step(4, 4, "Focus any concurrent active pipeline with 1 click");
        const pipeCards = page.locator('[data-workspace="pipelines"]').getByText(/apriltag-live|ml-classify-live|stereo-depth-live/);
        if ((await pipeCards.count()) >= 1) {
          await dir.clickEl(pipeCards.first(), { moveMs: 300, afterMs: 900 });
        } else {
          await dir.pause(900);
        }
        return;
      }

      await page.goto(`${demoUrl}/#/board/${DEMO_BOARD_ID}?tab=pipelines`);
      await page.waitForSelector('[data-workspace="pipelines"] button:has-text("Models")', { timeout: 15000 });
      await page.waitForTimeout(600);
      await dir.begin(560, 320);

      dir.step(1, 4, "Inspect live camera stream in Simple view");
      await dir.pause(750);

      dir.step(2, 4, "Toggle real-time AprilTag & vision Overlay");
      const overlayBtn = page.locator('[data-workspace="pipelines"] button', { hasText: /^Overlay$/ }).first();
      await dir.clickEl(overlayBtn, { moveMs: 300, afterMs: 550 });
      await dir.clickEl(overlayBtn, { moveMs: 120, afterMs: 450 });

      dir.step(3, 4, "Tune pipeline & camera exposure controls live");
      const rangeInput = page.locator('[data-pipeline-simple-io] input[type="range"]').first();
      if (await rangeInput.count()) {
        const b = await dir.boxOf(rangeInput);
        if (b) await dir.clickAt(b.x + b.width * 0.72, b.y + b.height / 2, { moveMs: 280, afterMs: 550 });
      } else {
        await dir.pause(550);
      }

      dir.step(4, 4, "Switch active vision pipeline with 1 click");
      const activateBtn = page.locator('[data-workspace="pipelines"] button', { hasText: /^Activate$/ }).first();
      if (await activateBtn.count()) {
        await dir.clickEl(activateBtn, { moveMs: 320, afterMs: 900 });
      } else {
        await dir.pause(900);
      }
    },
  },

  {
    name: "demo-pipeline-graph",
    badge: "CAMERAS & PIPELINES · GRAPH EDITOR",
    run: async (page, dir, { demoUrl, liveUrl }) => {
      if (liveUrl) {
        await gotoLiveBoardWorkspace(page, liveUrl, /Cameras & Pipelines/i);
      } else {
        await page.goto(`${demoUrl}/#/board/${DEMO_BOARD_ID}?tab=pipelines`);
      }
      await page.waitForSelector('[data-pipe-mode="graph"]', { timeout: 15000 });
      await page.locator('[data-workspace="pipelines"] button', { hasText: /^Models$/ }).first().waitFor({ state: "visible", timeout: 12000 });
      await page.waitForTimeout(600);
      await dir.begin(480, 260);

      dir.step(1, 4, "Switch from Simple View to visual DAG Graph Editor");
      await dir.pause(350);
      await dir.clickEl(page.locator('[data-pipe-mode="graph"]'), { moveMs: 280, afterMs: 750 });

      dir.step(2, 4, "Inspect typed DAG nodes, ports & auto-arrange");
      const arrangeBtn = page.locator('[data-workspace="pipelines"] button', { hasText: /^Arrange$/ }).first();
      if (await arrangeBtn.count()) {
        await dir.clickEl(arrangeBtn, { moveMs: 260, afterMs: 480 });
      }
      const inspectBtn = page.locator('[data-workspace="pipelines"] button', { hasText: /^Inspect$/ }).first();
      if (await inspectBtn.count()) {
        await dir.clickEl(inspectBtn, { moveMs: 260, afterMs: 520 });
      }

      dir.step(3, 4, "Enable per-node Heatmap microsecond profiler");
      const heatBtn = page.locator('[data-workspace="pipelines"] button', { hasText: /^Heat$/ }).first();
      if (await heatBtn.count()) {
        await dir.clickEl(heatBtn, { moveMs: 280, afterMs: 750 });
      }

      dir.step(4, 4, "Toggle live inline Preview alongside the node graph");
      const previewBtn = page.locator('[data-workspace="pipelines"] button', { hasText: /^Preview$/ }).first();
      if (await previewBtn.count()) {
        await dir.clickEl(previewBtn, { moveMs: 260, afterMs: 900 });
      } else {
        await dir.pause(900);
      }
    },
  },

  {
    name: "demo-ai-models",
    badge: "AI VISION · TFLITE MODELS & INFERENCE",
    run: async (page, dir, { demoUrl, liveUrl }) => {
      if (liveUrl) {
        await gotoLiveBoardWorkspace(page, liveUrl, /Cameras & Pipelines/i);
        await page.waitForSelector('[data-workspace="pipelines"] button:has-text("Models")', { timeout: 15000 });
        // Focus ml-classify-live card cleanly before beginning so live Top-5 + H2D/D2H metrics show immediately
        const mlCard = page.locator('[data-workspace="pipelines"]').getByText("ml-classify-live").first();
        if (await mlCard.count()) {
          await mlCard.click();
          await page.waitForTimeout(900);
        }
        await dir.begin(640, 260);

        dir.step(1, 4, "Run live TFLite inference with H2D / Invoke / D2H metrics");
        await dir.pause(850);

        dir.step(2, 4, "Open /data/models Manager to browse TFLite weights & labels");
        const modelsBtn = page.locator('[data-workspace="pipelines"] button', { hasText: /^Models$/ }).first();
        await dir.clickEl(modelsBtn, { moveMs: 260, afterMs: 1050 });

        dir.step(3, 4, "Return to Pipeline Controls & select model / accelerator");
        const doneBtn = page.locator("button", { hasText: /^Done$/ }).first();
        if (await doneBtn.isVisible().catch(() => false)) {
          await dir.clickEl(doneBtn, { moveMs: 240, afterMs: 550 });
        }
        const modelSel = page.locator('[data-pipeline-simple-io] select').first();
        if (await modelSel.count()) {
          await dir.moveToEl(modelSel, 260);
          await dir.pause(400);
        }

        dir.step(4, 4, "Monitor live Top-5 classification & 120 FPS stage timing");
        await dir.pause(950);
        return;
      }

      await page.goto(`${demoUrl}/#/board/${DEMO_BOARD_ID}?tab=pipelines`);
      await page.waitForSelector('[data-workspace="pipelines"] button:has-text("Models")', { timeout: 15000 });
      await page.waitForTimeout(550);
      await dir.begin(640, 280);

      dir.step(1, 4, "Open on-device AI Model Manager (/data/models)");
      await dir.pause(350);
      const modelsBtn = page.locator('[data-workspace="pipelines"] button', { hasText: /^Models$/ }).first();
      await dir.clickEl(modelsBtn, { moveMs: 280, afterMs: 700 });

      dir.step(2, 4, "Browse INT8 TFLite models & class label maps");
      const runBtns = page.locator("button", { hasText: /Run on Camera/i });
      if ((await runBtns.count()) >= 2) {
        await dir.moveToEl(runBtns.nth(1), 300);
        await dir.pause(450);
      } else {
        await dir.pause(550);
      }

      dir.step(3, 4, "Deploy YOLOv8n game-piece model with 1 click");
      if ((await runBtns.count()) >= 1) {
        await dir.clickEl(runBtns.first(), { moveMs: 260, afterMs: 750 });
      }
      const doneBtn = page.locator("button", { hasText: /^Done$/ }).first();
      if (await doneBtn.isVisible().catch(() => false)) {
        await dir.clickEl(doneBtn, { moveMs: 220, afterMs: 380 });
      }

      dir.step(4, 4, "Monitor live AI detections & H2D / Invoke / D2H timing");
      await dir.pause(900);
    },
  },

  {
    name: "demo-results-localization",
    badge: "RESULTS · 3D FIELD & LOCALIZATION",
    run: async (page, dir, { demoUrl }) => {
      await page.goto(`${demoUrl}/#/board/${DEMO_BOARD_ID}?tab=results`);
      await page.waitForSelector('[data-results-pane="field"] canvas', { timeout: 15000 });
      await page.waitForTimeout(1050);
      await dir.begin(580, 340);

      dir.step(1, 4, "Inspect 2026 FRC field, robot pose & AprilTag rays");
      await dir.pause(600);

      dir.step(2, 4, "Orbit the live 3D localization scene freely");
      const canvas = page.locator('[data-results-pane="field"] canvas').first();
      await dir.dragCanvas(canvas, -155, -34, { moveMs: 220, dragMs: 650, afterMs: 260 });

      dir.step(3, 4, "Switch viewpoints: Robot Space & AprilTag Space");
      const robotBtn = page.locator('[data-workspace="field"] button', { hasText: /^Robot$/ }).first();
      await dir.clickEl(robotBtn, { moveMs: 260, afterMs: 600 });
      const tagBtn = page.locator('[data-workspace="field"] button', { hasText: /^Tag$/ }).first();
      if (await tagBtn.count()) {
        await dir.clickEl(tagBtn, { moveMs: 220, afterMs: 600 });
      }

      dir.step(4, 4, "Preview Camera POV & return to full 3D Field");
      const povBtn = page.locator('[data-workspace="field"] button', { hasText: /^Camera POV$/ }).first();
      if (await povBtn.count()) {
        await dir.clickEl(povBtn, { moveMs: 220, afterMs: 600 });
      }
      const fieldBtn = page.locator('[data-workspace="field"] button', { hasText: /^Field$/ }).first();
      await dir.clickEl(fieldBtn, { moveMs: 220, afterMs: 850 });
    },
  },

  {
    name: "demo-results-depth3d",
    badge: "RESULTS · 3D DEPTH & SPLIT VIEW",
    run: async (page, dir, { demoUrl, liveUrl }) => {
      if (liveUrl) {
        await gotoLiveBoardWorkspace(page, liveUrl, /^Results$/i);
      } else {
        await page.goto(`${demoUrl}/#/board/${DEMO_BOARD_ID}?tab=results`);
      }
      await page.waitForSelector('[data-results-mode="depth"]', { timeout: 15000 });
      // Pre-open 3D Depth so the dense stereo depth feed is already warmed up when Step 1 starts!
      await page.locator('[data-results-mode="depth"]').click();
      await page.waitForTimeout(1500);
      await dir.begin(540, 280);

      dir.step(1, 4, "Inspect live metric Turbo Depth Overlay (30,000 pts)");
      await dir.pause(750);

      dir.step(2, 4, "Switch to 3D Point Cloud & orbit stereo depth map");
      const cloudBtn = page.locator('[data-workspace="depth3d"] button', { hasText: /3D Point Cloud/i }).first();
      if (await cloudBtn.count()) {
        await dir.clickEl(cloudBtn, { moveMs: 220, afterMs: 650 });
      }
      const depthCanvas = page.locator('[data-results-pane="depth"] canvas').first();
      await dir.dragCanvas(depthCanvas, 130, -24, { moveMs: 180, dragMs: 420, afterMs: 220 });

      dir.step(3, 4, "Toggle High quality & inspect live Detections table");
      const highBtn = page.locator('[data-workspace="results"] button', { hasText: /^High$/ }).first();
      if (await highBtn.count()) {
        await dir.clickEl(highBtn, { moveMs: 200, afterMs: 260 });
      }
      await dir.clickEl(page.locator('[data-results-mode="detections"]'), { moveMs: 220, afterMs: 850 });

      dir.step(4, 4, "Compare 3D Field & 3D Depth side-by-side in Split mode");
      await dir.clickEl(page.locator('[data-results-mode="split"]'), { moveMs: 220, afterMs: 1050 });
    },
  },

  {
    name: "demo-calibration-charuco",
    badge: "CALIBRATION · CHARUCO INTRINSICS",
    run: async (page, dir, { demoUrl, liveUrl }) => {
      if (liveUrl) {
        await gotoLiveBoardWorkspace(page, liveUrl, /^Calibration$/i);
      } else {
        await page.goto(`${demoUrl}/#/board/${DEMO_BOARD_ID}?tab=calibration`);
      }
      await page.waitForSelector('[data-workspace="calibration"]', { timeout: 15000 });
      await page.locator('[data-workspace="calibration"] button', { hasText: /Board & Resolution/i }).first().waitFor({ state: "visible", timeout: 12000 });
      await page.waitForTimeout(700);
      await dir.begin(420, 170);

      dir.step(1, 4, "Configure & print 100% scale ChArUco target board");
      const step2 = page.locator('[data-workspace="calibration"] button', { hasText: /Board & Resolution/i }).first();
      await dir.clickEl(step2, { moveMs: 240, afterMs: 850 });

      dir.step(2, 4, "Open ChArUco Capture studio & live 9-zone coverage grid");
      const closeBtn = page.locator('.modal-box button', { hasText: /Close/i }).first();
      if (await closeBtn.isVisible().catch(() => false)) {
        await dir.clickEl(closeBtn, { moveMs: 240, afterMs: 750 });
      } else {
        await page.keyboard.press("Escape");
        await dir.pause(550);
      }

      dir.step(3, 4, "Inspect live sensor feed & coverage targets across FOV");
      await dir.moveTo(540, 350, 300);
      await dir.pause(650);

      dir.step(4, 4, "Verify camera intrinsics, Brown-Conrady distortion & RMS");
      const step4 = page.locator('[data-workspace="calibration"] button', { hasText: /Distortion & Verify/i }).first();
      await dir.clickEl(step4, { moveMs: 260, afterMs: 1050 });
    },
  },

  {
    name: "demo-robot-rig-mount",
    badge: "CALIBRATION · 3D ROBOT RIG & FLU MOUNT",
    run: async (page, dir, { demoUrl }) => {
      await page.goto(`${demoUrl}/#/board/${DEMO_BOARD_ID}?tab=calibration`);
      await page.waitForSelector('[data-workspace="calibration"] canvas', { timeout: 15000 });
      await page.waitForTimeout(1050);
      await dir.begin(560, 350);

      dir.step(1, 4, "Inspect 3D Robot Rig & live WPILib FLU camera frustum");
      await dir.pause(600);

      dir.step(2, 4, "Orbit 3D chassis & switch alliance bumper color");
      const rigCanvas = page.locator('[data-workspace="calibration"] canvas').first();
      await dir.dragCanvas(rigCanvas, 130, -24, { moveMs: 220, dragMs: 620, afterMs: 240 });
      const blueBtn = page.locator('[data-workspace="calibration"] button', { hasText: /Blue Alliance/i }).first();
      if (await blueBtn.count()) {
        await dir.clickEl(blueBtn, { moveMs: 240, afterMs: 460 });
      }

      dir.step(3, 4, "Switch gizmo to Rotate & adjust mount pitch / yaw");
      const rotBtn = page.locator('[data-workspace="calibration"] button', { hasText: /Rotate \(R\)/i }).first();
      if (await rotBtn.count()) {
        await dir.clickEl(rotBtn, { moveMs: 240, afterMs: 420 });
      }
      const numInputs = page.locator('[data-workspace="calibration"] input[type="number"]');
      if ((await numInputs.count()) >= 5) {
        const pitchIn = numInputs.nth(4);
        if (await pitchIn.isVisible().catch(() => false)) {
          await dir.clickEl(pitchIn, { moveMs: 240, afterMs: 180 });
          await page.keyboard.press("Control+a");
          await dir.typeText("-18", 80);
          await page.keyboard.press("Enter");
          await dir.pause(450);
        }
      } else {
        await dir.pause(450);
      }

      dir.step(4, 4, "Save FLU mount extrinsics directly onto Raze");
      const saveBtn = page.locator('[data-workspace="calibration"] button', { hasText: /Save on/i }).first();
      if (await saveBtn.count()) {
        await dir.clickEl(saveBtn, { moveMs: 260, afterMs: 850 });
      } else {
        await dir.pause(850);
      }
    },
  },

  {
    name: "demo-telemetry-grid",
    badge: "TELEMETRY GRID · LIVE MULTI-CHANNEL CHARTS",
    run: async (page, dir, { demoUrl }) => {
      await page.goto(`${demoUrl}/#/dashboard`);
      await waitAppReady(page);
      await page.locator("button", { hasText: /^Vision$/ }).first().waitFor({ state: "visible", timeout: 12000 });
      await page.waitForTimeout(700);
      await dir.begin(480, 300);

      dir.step(1, 4, "Monitor live FRC Drive & Bus Power telemetry grid");
      await dir.pause(750);

      dir.step(2, 4, "Switch to Vision page for live pose & pipeline rates");
      const visionTab = page.locator("button", { hasText: /^Vision$/ }).first();
      await dir.clickEl(visionTab, { moveMs: 260, afterMs: 650 });

      dir.step(3, 4, "Browse Topics & Widgets drawer to add live channels");
      const topicsBtn = page.locator("button", { hasText: /Topics & Widgets|^Topics$/ }).first();
      if (await topicsBtn.count()) {
        await dir.clickEl(topicsBtn, { moveMs: 260, afterMs: 650 });
      }

      dir.step(4, 4, "Inspect high-rate hardware charts & crosshair hover");
      await page.goto(`${demoUrl}/#/board/${DEMO_BOARD_ID}?tab=hardware`);
      await page.waitForSelector("[data-panel-hardware] canvas", { timeout: 10000 }).catch(() => {});
      await dir.pause(400);
      const hwCanvas = page.locator("[data-panel-hardware] canvas").first();
      const hb = await dir.boxOf(hwCanvas);
      if (hb) {
        await dir.moveTo(hb.x + hb.width * 0.30, hb.y + hb.height * 0.50, 260);
        await dir.moveTo(hb.x + hb.width * 0.74, hb.y + hb.height * 0.44, 420);
      }
      await dir.pause(800);
    },
  },

  {
    name: "demo-led-studio",
    badge: "LED STUDIO · 16-LED RING AUTHORING",
    run: async (page, dir, { demoUrl }) => {
      await page.goto(`${demoUrl}/#/leds`);
      await waitAppReady(page);
      await page.locator(".main button", { hasText: /^Rainbow Wave$/ }).first().waitFor({ state: "visible", timeout: 12000 });
      await page.waitForTimeout(550);
      await dir.begin(520, 300);

      dir.step(1, 4, "Author 16-LED ring effects with real-time preview");
      await dir.pause(600);

      dir.step(2, 4, "Preview Rainbow Wave & Comet animated shaders");
      const rainbowBtn = page.locator(".main button", { hasText: /^Rainbow Wave$/ }).first();
      await dir.clickEl(rainbowBtn, { moveMs: 260, afterMs: 650 });
      const cometBtn = page.locator(".main button", { hasText: /^Comet$/ }).first();
      if (await cometBtn.count()) {
        await dir.clickEl(cometBtn, { moveMs: 240, afterMs: 650 });
      }

      dir.step(3, 4, "Switch to Alliance Split & Timeline sequencer");
      const allianceBtn = page.locator(".main button", { hasText: /^Alliance Split$/ }).first();
      if (await allianceBtn.count()) {
        await dir.clickEl(allianceBtn, { moveMs: 260, afterMs: 550 });
      }
      const timelineBtn = page.locator(".main button", { hasText: /Timeline/i }).first();
      if (await timelineBtn.count()) {
        await dir.clickEl(timelineBtn, { moveMs: 260, afterMs: 650 });
      }

      dir.step(4, 4, "Return to Ring & apply pattern live to hardware");
      const effectsBtn = page.locator(".main button", { hasText: /^Effects$/ }).first();
      if (await effectsBtn.count()) {
        await dir.clickEl(effectsBtn, { moveMs: 240, afterMs: 360 });
      }
      const applyBtn = page.locator(".main button", { hasText: /^Apply$/ }).first();
      if (await applyBtn.count()) {
        await dir.clickEl(applyBtn, { moveMs: 240, afterMs: 850 });
      } else {
        await dir.pause(850);
      }
    },
  },

  {
    name: "demo-system-ota-slots",
    badge: "SYSTEM · A/B SLOTS, OTA & NT4",
    run: async (page, dir, { demoUrl }) => {
      await page.goto(`${demoUrl}/#/board/${DEMO_BOARD_ID}?tab=overview`);
      await page.waitForSelector('[data-ws="system"]', { timeout: 15000 });
      await page.waitForSelector("[data-imu-viewer] canvas", { timeout: 10000 }).catch(() => {});
      await page.waitForTimeout(550);
      await dir.begin(640, 220);

      dir.step(1, 4, "Open System menu → Updates & A/B Slots");
      await dir.clickEl(page.locator('[data-ws="system"]'), { moveMs: 240, afterMs: 420 });
      await dir.clickEl(page.locator('[data-system-menu] [data-ws="slots"]'), { moveMs: 240, afterMs: 650 });

      dir.step(2, 4, "Inspect A/B slots, boot health & safe rollback controls");
      const bootBtn = page.locator(".main button", { hasText: /Set as default|Favorite/i }).first();
      if (await bootBtn.count()) {
        await dir.moveToEl(bootBtn, 300);
        await dir.pause(450);
      } else {
        await dir.pause(600);
      }

      dir.step(3, 4, "Review Install / Update OS atomic OTA uploader");
      const installBtn = page.locator(".main button", { hasText: /Install \/ Update OS/i }).first();
      if (await installBtn.count()) {
        await dir.moveToEl(installBtn, 280);
        await dir.pause(480);
      }

      dir.step(4, 4, "Open System → Network & NT4 team configuration");
      await dir.clickEl(page.locator('[data-ws="system"]'), { moveMs: 260, afterMs: 380 });
      await dir.clickEl(page.locator('[data-system-menu] [data-ws="orion"]'), { moveMs: 240, afterMs: 900 });
    },
  },

  {
    name: "demo-diagnostics-logs",
    badge: "SYSTEM · LOGS, TERMINAL & DIAGNOSTICS",
    run: async (page, dir, { demoUrl }) => {
      await page.goto(`${demoUrl}/#/board/${DEMO_BOARD_ID}?tab=overview`);
      await page.waitForSelector('[data-ws="system"]', { timeout: 15000 });
      await page.waitForSelector("[data-imu-viewer] canvas", { timeout: 10000 }).catch(() => {});
      await page.waitForTimeout(550);
      await dir.begin(640, 220);

      dir.step(1, 4, "Open System menu → live journald Logs");
      await dir.clickEl(page.locator('[data-ws="system"]'), { moveMs: 240, afterMs: 420 });
      await dir.clickEl(page.locator('[data-system-menu] [data-ws="logs"]'), { moveMs: 240, afterMs: 650 });

      dir.step(2, 4, "Filter live board logs by systemd unit");
      const unitBtn = page.locator(".main button", { hasText: /^systemd$/ }).first();
      if (await unitBtn.count()) {
        await dir.clickEl(unitBtn, { moveMs: 260, afterMs: 550 });
      }
      const allBtn = page.locator(".main button", { hasText: /^All$/ }).first();
      if (await allBtn.count()) {
        await dir.clickEl(allBtn, { moveMs: 220, afterMs: 420 });
      }

      dir.step(3, 4, "Highlight 1-click Diagnostics Bundle (.zip) export");
      const diagBtn = page.locator(".main button", { hasText: /Export Diagnostics/i }).first();
      if (await diagBtn.count()) {
        await dir.moveToEl(diagBtn, 260);
        await dir.pause(500);
      }

      dir.step(4, 4, "Open interactive board Terminal over Orion");
      await dir.clickEl(page.locator('[data-ws="system"]'), { moveMs: 220, afterMs: 340 });
      await dir.clickEl(page.locator('[data-system-menu] [data-ws="terminal"]'), { moveMs: 220, afterMs: 1150 });
    },
  },
];

async function main() {
  const dataDir = mkdtempSync(join(targetRoot, "tmp-gif-bridge-"));
  const bridge = await startBridge(dataDir);
  const liveUrl = await probeLiveBoard(liveUrlArg);
  if (liveUrl) {
    console.log(`Using live hardware board for video/AI/depth captures: ${liveUrl}`);
  } else {
    console.log("Using deterministic --scene demo bridge for all 12 captures.");
  }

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
      console.log(`\n▶ Recording ${scenario.name}.gif ...`);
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
      const dir = new WalkthroughDirector(atlasPage, tPageOpen);
      let timeline;
      try {
        await scenario.run(atlasPage, dir, { demoUrl: bridge.url, liveUrl });
        timeline = await dir.finishTimeline();
      } finally {
        await atlasCtx.close();
        await browser.close();
      }
      try {
        const rawWebm = await videoHandle.path();
        const outPath = join(outDir, `${scenario.name}.gif`);
        const sheetPath = sheetsDir ? join(sheetsDir, `${scenario.name}-sheet.png`) : null;
        const info = await renderStudioComposite({
          studioPage,
          rawWebm,
          workflowBadge: scenario.badge,
          timeline,
          outPath,
          sheetPath,
          workDir,
        });
        results.push({ name: `${scenario.name}.gif`, ...info });
        console.log(
          `  ✓ ${scenario.name}.gif  ${STUDIO_W}x${STUDIO_H}  ${info.frames}f @ ${info.fps}fps (${info.durationSec}s)  ${(info.bytes / 1024).toFixed(1)} KB`,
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

  console.log("\n=== Walkthrough GIF Summary ===");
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
