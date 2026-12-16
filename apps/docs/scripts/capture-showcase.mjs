#!/usr/bin/env node
// The Raze + Atlas showcase video: one 1920x1080 60 FPS H.264 MP4, no audio, captions drawn in HTML in the app's
// type. Brief: /mnt/nvme-wd/coordinator/showcase/BRIEF.md. Every number a caption shows is listed with its source in
// showcase-CLAIMS.md.
//
//   - The Raze shots: showcase-turntable.ts (Atlas's own studio scene and case model), rendered frame by frame.
//   - The Atlas shots: the walkthrough engine (capture-gifs.mjs) on the simulated board (atlas-ui-bridge --scene
//     demo) and the simulated REBUILT camera (sim-frc-camera.mjs), at 60 FPS, 1440x810 CSS px at 1.5x, composed
//     into a 1920x1080 studio frame by compose-showcase.py with the cursor-following zoom.
//   - Each section is encoded on its own, then cross-faded into one file (ffmpeg xfade).
// Headless Chromium on the hardware GPU (checked, never SwiftShader); never the user's desktop or running app.
//
//   scripts/headless.sh node apps/docs/scripts/capture-showcase.mjs [--only plug,see,...] [--keep] [--cut speed,full,...]
// --only records those Atlas sections (sections/<name>.mp4); --cut builds those cuts (showcase-cuts.mjs) from the
// recorded sections, each laid on its song: promo/<cut>/<cut>.mp4 (1080p60), <cut>-720p.mp4, <cut>-silent.mp4 and
// CLAIMS.md. With neither, every section is recorded. A cut never records an Atlas section; its turntable shots are
// drawn for it at its song's bars.

import { execFileSync, spawnSync } from "node:child_process";
import { createRequire } from "node:module";
import { copyFileSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { CUTS, grantOf } from "./showcase-cuts.mjs";
import { fileURLToPath } from "node:url";
import { requireOwnSession } from "./own-session.mjs";
import {
  DEMO_BOARD_ID,
  DeterministicDirector,
  SIM_FIGURES_CSS,
  buildSimFrcBundle,
  enableBoardVision,
  mountSimCamera,
  startBridge,
  startLiveDepth,
  startLiveTags,
  verifyHardwareGpu,
  waitAppReady,
} from "./capture-gifs.mjs";

const __dirname = dirname(fileURLToPath(import.meta.url));
const repoRoot = resolve(__dirname, "../../..");
const desktopDir = join(repoRoot, "apps/desktop");
const targetRoot = process.env.CARGO_TARGET_DIR || "/mnt/nvme-wd/agy/target/atlas";
const outRoot = join(targetRoot, "showcase");
const sectionsDir = join(outRoot, "sections");
const composerPy = join(__dirname, "compose-showcase.py");
process.env.PLAYWRIGHT_BROWSERS_PATH ||= join(targetRoot, "ms-playwright");

const args = process.argv.slice(2);
const onlyArg = args.includes("--only") ? args[args.indexOf("--only") + 1] : null;
const only = onlyArg ? new Set(onlyArg.split(",")) : null;
const keepFrames = args.includes("--keep");
const cutArg = args.includes("--cut") ? args[args.indexOf("--cut") + 1] : null;
const cutNames = cutArg ? cutArg.split(",") : [];
for (const n of cutNames) if (!CUTS[n]) throw new Error(`no cut ${n} (showcase-cuts.mjs has ${Object.keys(CUTS).join(", ")})`);

const requireFromDesktop = createRequire(join(desktopDir, "package.json"));
const { chromium } = requireFromDesktop("@playwright/test");

const FPS = 60;
const W = 1920;
const H = 1080;
// The Atlas viewport: the layout the walkthroughs were made for (1440 wide), 16:9, captured at 1.5x so the zoom
// stays sharp, shown at 1600x900 in the frame.
const CSS_W = 1440;
const CSS_H = 810;
const DSF = 1.5;
const LAYOUT = { cardX: 160, cardY: 22, cardW: 1600, hdrH: 32, vpW: 1600, vpH: 900 };
// The showcase moves a little quicker than the walkthroughs (which teach one action each), and holds every result.
const PACE = { move: 0.62, hold: 0.5 };
// A cut (showcase-cuts.mjs) is laid on its song's bars: every shot is a whole or half number of bars, every cut
// lands on one of the song's downbeats, half-bar or beat lines, and the drop shot's first frame is the song's drop.
// The cut being built: its song's attribution goes on the closing card.
let CUT = null;
const ACCENT = "#e5484d";
const SITE = "http://showcase.local";

// ---------------------------------------------------------------------------------------------------------------
// Shared HTML: the app's fonts (IBM Plex) and accent, served from the repository under SITE.
// ---------------------------------------------------------------------------------------------------------------
const FONT_CSS = `
@font-face { font-family: "IBM Plex Sans"; font-weight: 400; src: url("${SITE}/fonts/sans-400.woff2") format("woff2"); }
@font-face { font-family: "IBM Plex Sans"; font-weight: 500; src: url("${SITE}/fonts/sans-500.woff2") format("woff2"); }
@font-face { font-family: "IBM Plex Sans"; font-weight: 600; src: url("${SITE}/fonts/sans-600.woff2") format("woff2"); }
@font-face { font-family: "IBM Plex Mono"; font-weight: 400; src: url("${SITE}/fonts/mono-400.woff2") format("woff2"); }
@font-face { font-family: "IBM Plex Mono"; font-weight: 500; src: url("${SITE}/fonts/mono-500.woff2") format("woff2"); }
* { box-sizing: border-box; margin: 0; padding: 0; }
html, body { width: ${W}px; height: ${H}px; overflow: hidden; font-family: "IBM Plex Sans", sans-serif; }
`;

const STUDIO_BG = `radial-gradient(ellipse 70% 60% at 12% 0%, rgba(229,72,77,0.20) 0%, rgba(229,72,77,0.04) 50%, transparent 74%),
  radial-gradient(ellipse 60% 50% at 90% 100%, rgba(190,18,60,0.16) 0%, transparent 72%),
  linear-gradient(155deg, #0c1018 0%, #070a10 52%, #100a10 100%)`;

const CAPTION_CSS = `
.cap { position: absolute; left: 0; right: 0; top: ${LAYOUT.cardY + LAYOUT.hdrH + LAYOUT.vpH + 18}px; display: flex; justify-content: center; }
.cap div { display: inline-flex; align-items: center; gap: 14px; padding: 9px 26px 9px 12px; border-radius: 6px;
  background: rgba(12,15,22,0.94); border: 1px solid rgba(229,72,77,0.42); box-shadow: 0 10px 30px rgba(0,0,0,0.6); }
.cap b { font: 500 14px/1 "IBM Plex Mono", monospace; letter-spacing: 0.06em; color: #fff; background: ${ACCENT};
  padding: 6px 10px; border-radius: 4px; }
.cap span { font: 500 27px/1.2 "IBM Plex Sans", sans-serif; color: #f1f5f9; white-space: nowrap; }
`;

function studioBgHtml(section) {
  const { cardX, cardY, cardW, hdrH, vpH } = LAYOUT;
  return `<!doctype html><html><head><meta charset="utf-8"><style>${FONT_CSS}
  body { background: ${STUDIO_BG}; position: relative; }
  .grid { position: absolute; inset: 0; background-image: linear-gradient(rgba(148,163,184,0.03) 1px, transparent 1px),
    linear-gradient(90deg, rgba(148,163,184,0.03) 1px, transparent 1px); background-size: 40px 40px; }
  .card { position: absolute; left: ${cardX}px; top: ${cardY}px; width: ${cardW}px; height: ${hdrH + vpH}px; border-radius: 10px;
    background: #0b0e14; overflow: hidden; box-shadow: 0 30px 70px rgba(0,0,0,0.85), 0 0 0 1px rgba(255,255,255,0.08), 0 0 50px rgba(229,72,77,0.12); }
  .hdr { height: ${hdrH}px; display: flex; align-items: center; justify-content: space-between; padding: 0 16px;
    background: linear-gradient(180deg, #171c27, #10141d); border-bottom: 1px solid rgba(255,255,255,0.07); }
  .l { display: flex; align-items: center; gap: 10px; }
  .l img { width: 16px; height: 16px; }
  .brand { font: 600 13px/1 "IBM Plex Sans"; letter-spacing: 0.12em; color: #f1f5f9; }
  .app { font: 500 13px/1 "IBM Plex Sans"; letter-spacing: 0.1em; color: #94a3b8; }
  .sim { margin-left: 8px; font: 500 13px/1 "IBM Plex Mono"; letter-spacing: 0.06em; color: #cbd5e1; padding: 5px 12px; border-radius: 4px;
    background: rgba(148,163,184,0.12); border: 1px solid rgba(148,163,184,0.4); }
  .sec { font: 500 13px/1 "IBM Plex Mono"; letter-spacing: 0.06em; color: #fecdd3; padding: 5px 12px; border-radius: 4px;
    background: rgba(229,72,77,0.16); border: 1px solid rgba(229,72,77,0.45); }
  </style></head><body><div class="grid"></div><div class="card"><div class="hdr">
    <div class="l"><img src="${SITE}/flame.png"><span class="brand">PROMETHEUS</span><span class="app">· ATLAS</span><span class="sim">SIMULATED BOARD</span></div>
    <span class="sec">${section}</span></div></div></body></html>`;
}

function studioRimHtml() {
  const { cardX, cardY, cardW, hdrH, vpH } = LAYOUT;
  const h = hdrH + vpH;
  return `<!doctype html><html><head><style>${FONT_CSS} body { background: transparent; }</style></head><body>
  <svg width="${W}" height="${H}" viewBox="0 0 ${W} ${H}" xmlns="http://www.w3.org/2000/svg"><defs>
    <mask id="cut"><rect width="${W}" height="${H}" fill="white"/><rect x="${cardX}" y="${cardY}" width="${cardW}" height="${h}" rx="10" fill="black"/></mask>
    <linearGradient id="g" x1="0" x2="1"><stop offset="0" stop-color="${ACCENT}" stop-opacity="0"/><stop offset="0.5" stop-color="#fb7185" stop-opacity="0.7"/><stop offset="1" stop-color="${ACCENT}" stop-opacity="0"/></linearGradient></defs>
    <rect x="${cardX - 2}" y="${cardY - 2}" width="${cardW + 4}" height="${h + 4}" fill="#0a0d13" mask="url(#cut)"/>
    <rect x="${cardX + 0.5}" y="${cardY + 0.5}" width="${cardW - 1}" height="${h - 1}" rx="10" fill="none" stroke="rgba(255,255,255,0.13)"/>
    <rect x="${cardX + 240}" y="${cardY}" width="${cardW - 480}" height="1.5" fill="url(#g)"/></svg></body></html>`;
}

function captionHtml(num, text) {
  return `<!doctype html><html><head><meta charset="utf-8"><style>${FONT_CSS} body { background: transparent; } ${CAPTION_CSS}</style></head>
  <body><div class="cap"><div><b>${num}</b><span>${text}</span></div></div></body></html>`;
}

// ---------------------------------------------------------------------------------------------------------------
// The turntable page and its titles.
// ---------------------------------------------------------------------------------------------------------------
const TURNTABLE_HTML = `<!doctype html><html><head><meta charset="utf-8"><style>${FONT_CSS}
  body { background: #07090e; }
  #gl { position: absolute; inset: 0; width: ${W}px; height: ${H}px; }
  .vignette { position: absolute; inset: 0; background: radial-gradient(ellipse 75% 70% at 50% 45%, transparent 55%, rgba(3,4,7,0.75) 100%); }
  #overlay { position: absolute; inset: 0; }
  .lead { position: absolute; inset: 0; width: ${W}px; height: ${H}px; overflow: visible; }
  .lead circle { fill: ${ACCENT}; stroke: #fff; stroke-width: 2; }
  .lead line { stroke: rgba(255,255,255,0.75); stroke-width: 1.6; }
  .callout { position: absolute; transform: translate(-100%, -50%); padding: 12px 18px; border-left: 3px solid ${ACCENT};
    background: rgba(10,13,19,0.86); box-shadow: 0 12px 30px rgba(0,0,0,0.6); display: flex; flex-direction: column; gap: 6px; min-width: 300px; }
  .callout.right { transform: translate(0, -50%); }
  .callout b { font: 600 26px/1.15 "IBM Plex Sans"; color: #f8fafc; }
  .callout span { font: 400 19px/1.2 "IBM Plex Mono"; color: #fda4af; letter-spacing: 0.02em; }
  .t { position: absolute; left: 0; right: 0; text-align: center; color: #f8fafc; }
  .lockup { top: 760px; display: flex; flex-direction: column; align-items: center; gap: 14px; }
  .lockup img { width: 78px; height: 78px; filter: drop-shadow(0 0 22px rgba(229,72,77,0.55)); }
  .lockup h1 { font: 600 96px/1 "IBM Plex Sans"; letter-spacing: 0.02em; }
  .lockup p { font: 400 30px/1.2 "IBM Plex Sans"; color: #cbd5e1; }
  .sec { position: absolute; left: 64px; top: 52px; font: 500 18px/1 "IBM Plex Mono"; letter-spacing: 0.08em; color: #fecdd3;
    padding: 8px 14px; border-radius: 4px; background: rgba(229,72,77,0.14); border: 1px solid rgba(229,72,77,0.45); }
  .head { top: 96px; }
  .head h2 { font: 600 64px/1.05 "IBM Plex Sans"; }
  .head h2 em { font-style: normal; color: ${ACCENT}; }
  .head p { margin-top: 16px; font: 400 26px/1.2 "IBM Plex Mono"; color: #cbd5e1; }
  .shot { position: absolute; left: 1010px; top: 230px; width: 840px; border-radius: 10px; overflow: hidden;
    box-shadow: 0 40px 90px rgba(0,0,0,0.85), 0 0 0 1px rgba(255,255,255,0.12), 0 0 60px rgba(229,72,77,0.16); }
  .shot img { display: block; width: 840px; }
  .closing { left: 120px; right: auto; width: 860px; top: 770px; }
  .closing h1 { font: 600 76px/1 "IBM Plex Sans"; display: flex; align-items: center; justify-content: center; gap: 22px; }
  .closing h1 img { width: 64px; height: 64px; filter: drop-shadow(0 0 18px rgba(229,72,77,0.55)); }
  .closing h1 em { font-style: normal; color: ${ACCENT}; }
  .closing p { margin-top: 18px; font: 400 28px/1 "IBM Plex Mono"; color: #cbd5e1; letter-spacing: 0.04em; }
</style></head><body><canvas id="gl" width="${W}" height="${H}"></canvas><div class="vignette"></div><div id="overlay"></div>
<script src="${SITE}/turntable.js"></script></body></html>`;

const fade = (t, a, d = 0.6) => Math.max(0, Math.min(1, (t - a) / d));
const out = (t, a, d = 0.5) => 1 - fade(t, a, d);

// The song's attribution, as its artist's terms ask (the cut's CLAIMS, Music): small, on the closing card.
const CREDIT = (t) =>
  `<div style="position:absolute;left:0;right:0;bottom:44px;text-align:center;font:400 20px 'IBM Plex Mono';color:#94a3b8;letter-spacing:0.03em;opacity:${fade(t, 2.6, 0.8)}">Song “${CUT.song.title}” by Creo, ${CUT.song.link}</div>`;

/** The titles over a turntable shot at `t` seconds (the page styles them). */
function titlesFor(shot, t, seconds) {
  if (shot === "open") {
    const o = out(t, seconds - 1.2, 0.9);
    return `<div class="t lockup" style="opacity:${o}">
      <img src="${SITE}/flame.png" style="opacity:${fade(t, 2.0, 0.2)};transform:scale(${1.25 - 0.25 * fade(t, 2.0, 0.3)})">
      <h1 style="opacity:${fade(t, 2.5, 0.2)};transform:translateY(${(1 - fade(t, 2.5, 0.3)) * 18}px)">Raze</h1>
      <p style="opacity:${fade(t, 3.0, 0.3)}">Vision that just works.</p></div>`;
  }
  if (shot === "lens" || shot === "ports" || shot === "inside") {
    return `<div class="sec" style="opacity:${shot === "lens" ? fade(t, 0.05, 0.25) : 1}">02 · THE HARDWARE</div>`;
  }
  if (shot === "race") return raceHtml(t);
  if (shot === "npu") return npuHtml(t);
  if (shot === "close") {
    return `<div class="shot" style="opacity:${fade(t, 0.4, 0.8)};transform:translateY(${(1 - fade(t, 0.4, 1.0)) * 24}px)"><img src="${SITE}/atlas-shot.jpg"></div>
      <div class="t closing" style="opacity:${fade(t, 1.4, 0.8)}">
        <h1><img src="${SITE}/flame.png">Raze <em>+</em> Atlas</h1>
        <p style="opacity:${fade(t, 2.2, 0.8)}">prometheus-dynamics.ca</p></div>${CUT?.song ? CREDIT(t) : ""}`;
  }
  return "";
}

// The speed race (showcase-CLAIMS.md): tag detection + pose on one core at 1280 x 800, from Eidos's recorded-frame
// table (Eidos 983e9698, eidos-kit RESULTS.md; the docs' Raze #2 · SystemCore rows). Every bar is detection + pose, so
// NAPA (no pose) is not raced; its detection-only figure is said beside Eidos's, a near tie. fps is RESULTS.md's
// "fps @AVG", ms its AVG. The Raze race comes first and holds most of the shot; SystemCore follows as a shorter coda.
const RACES = [
  {
    seconds: 8,
    head: `Tags and their pose in <span style="color:${ACCENT}">1.24 ms</span>`,
    title: "Raze · one core · 1280 × 800 · same frames",
    rows: [
      { label: "Eidos + pose", fps: 805, ms: 1.241, ours: true },
      { label: "AprilTag 3.4.5 + pose", fps: 21, ms: 48.051 },
      { label: "OpenCV 5.0.0 + pose", fps: 13, ms: 78.43 },
    ],
    badge: `<b style="color:${ACCENT}">39×</b> AprilTag 3.4.5 · <b style="color:${ACCENT}">63×</b> OpenCV 5.0.0`,
    note: "Detection alone, no pose: NAPA v0.6.2 1.14 ms · Eidos 1.19 ms",
    big: true,
  },
  {
    seconds: 4,
    head: "The same detectors on SystemCore",
    title: "SystemCore · one core · 1280 × 800 · same frames",
    rows: [
      { label: "Eidos + pose", fps: 829, ms: 1.207, ours: true },
      { label: "AprilTag 3.4.5 + pose · its stock library", fps: 21, ms: 46.528 },
      { label: "OpenCV 5.0.0 + pose", fps: 13, ms: 77.503 },
    ],
    badge: `<b style="color:${ACCENT}">39×</b> AprilTag 3.4.5 · <b style="color:${ACCENT}">64×</b> OpenCV 5.0.0`,
  },
];
const ease3 = (x) => (x <= 0 ? 0 : x >= 1 ? 1 : 1 - (1 - x) ** 3);
const num = (v, d = 0) => v.toLocaleString("en-US", { minimumFractionDigits: d, maximumFractionDigits: d });
// The figures fill the frame (1920 x 1080); the case model sits small in the top right corner.
const PANEL = "position:absolute;left:110px;top:96px;width:1440px";

/** One growing bar with its label, its figure counting up at the bar's end, and its time a frame under it. */
function barRow({ label, value, max, fig, sub, ours, at, t, big }) {
  const grow = ease3((t - at) / 1.3);
  const w = (value / max) * 100 * grow;
  const colour = ours ? ACCENT : "#64748b";
  const h = big ? 58 : 44;
  return `<div style="margin-top:${big ? 34 : 26}px;opacity:${fade(t, at - 0.2, 0.25)}">
    <div style="display:flex;align-items:baseline;justify-content:space-between">
      <span style="font:500 ${big ? 38 : 32}px 'IBM Plex Sans';color:${ours ? "#fff" : "#cbd5e1"}">${label}</span>
      <span style="font:600 ${big ? 64 : 50}px/1 'IBM Plex Mono';color:${ours ? "#fff" : "#cbd5e1"}">${fig(grow)}</span></div>
    <div style="margin-top:12px;height:${h}px;background:rgba(148,163,184,0.10);border-radius:4px">
      <div style="height:100%;width:${w}%;background:${colour};border-radius:4px;box-shadow:${ours ? `0 0 36px ${ACCENT}99` : "none"}"></div></div>
    <div style="margin-top:8px;font:400 24px 'IBM Plex Mono';color:#94a3b8;opacity:${fade(t, at + 1.0, 0.3)}">${sub}</div></div>`;
}

function raceHtml(t) {
  const i = t < RACES[0].seconds ? 0 : 1;
  const tt = t - (i === 0 ? 0 : RACES[0].seconds);
  const race = RACES[i];
  const max = Math.max(...race.rows.map((r) => r.fps));
  const rows = race.rows
    .map((r, k) => barRow({ label: r.label, value: r.fps, max, fig: (g) => `${num(r.fps * g)} fps`, sub: `${num(r.ms, 2)} ms a frame`, ours: r.ours, at: 0.6 + k * 0.25, t: tt, big: race.big }))
    .join("");
  const pop = ease3((tt - (race.big ? 2.6 : 2.0)) / 0.3);
  const end = (i === 0 ? RACES[0].seconds : RACES[0].seconds + RACES[1].seconds) - 0.2;
  // The case model is a Raze: under a race on another board it is dimmed away, so it is never shown as that board.
  const veil = race.big ? "" : `<div style="position:absolute;inset:0;background:#07090d;opacity:${fade(tt, 0, 0.3) * out(t, end, 0.2)}"></div>`;
  return `${veil}<div style="${PANEL};opacity:${fade(tt, 0.05, 0.25) * out(t, end, 0.2)}">
    <div style="font:600 ${race.big ? 82 : 64}px/1.05 'IBM Plex Sans';color:#fff">${race.head}</div>
    <div style="margin-top:14px;font:500 28px 'IBM Plex Mono';color:#94a3b8;letter-spacing:0.04em">${race.title}</div>${rows}
    <div style="margin-top:38px;display:inline-block;padding:14px 26px;border:1px solid ${ACCENT};border-radius:4px;font:600 ${race.big ? 48 : 42}px 'IBM Plex Sans';color:#fff;background:rgba(229,72,77,0.14);opacity:${pop};transform-origin:left center;transform:scale(${0.8 + 0.2 * pop})">${race.badge}</div>${
      race.note ? `<div style="margin-top:18px;font:400 28px 'IBM Plex Mono';color:#94a3b8;opacity:${pop}">${race.note}</div>` : ""
    }</div>`;
}

// The plug-in accelerator on Raze #2 (coord/log.md 2026-12-09, lines 832 and 840): the same classifier at the
// camera's 120 fps, 1.87 ms a frame against 20.97 ms on the CPU, board CPU 37.9 % on the CPU, 18.8 % with it.
function npuHtml(t) {
  const fps = Math.round(120 * ease3((t - 0.3) / 1.0));
  const cpu = ease3((t - 3.2) / 0.7);
  const bars = [
    barRow({ label: "With the accelerator", value: 1.87, max: 20.97, fig: () => "1.87 ms", sub: "a frame", ours: true, at: 1.0, t }),
    barRow({ label: "On the board's CPU", value: 20.97, max: 20.97, fig: () => "20.97 ms", sub: "a frame", ours: false, at: 1.3, t }),
  ].join("");
  return `<div style="${PANEL};opacity:${fade(t, 0.05, 0.25) * out(t, 6 - 0.2, 0.2)}">
    <div style="font:600 64px/1.05 'IBM Plex Sans';color:#fff">AI on the plug-in accelerator</div>
    <div style="margin-top:14px;font:500 26px 'IBM Plex Mono';color:#94a3b8">Raze · the same AI model, with and without it</div>
    <div style="margin-top:6px;font:600 190px/1 'IBM Plex Mono';color:${ACCENT};letter-spacing:-0.02em">${fps}<span style="font-size:72px;color:#cbd5e1"> fps</span></div>
    ${bars}
    <div style="margin-top:30px;font:500 44px 'IBM Plex Sans';color:#e2e8f0;opacity:${fade(t, 3.0, 0.3)}">Board CPU <span style="font-family:'IBM Plex Mono'">37.9 % → <span style="color:${ACCENT};font-weight:600">${num(37.9 - (37.9 - 18.8) * cpu, 1)} %</span></span></div></div>`;
}

// ---------------------------------------------------------------------------------------------------------------
// The Atlas sections. Each runs on a fresh simulated world; `dir.beat` sets the caption.
// ---------------------------------------------------------------------------------------------------------------
/**
 * The board's AprilTag pipeline really running (the app marks it so only on the board's word), its camera view under
 * the simulated REBUILT camera. The simulated board's own feed is a test card: what the app draws of that card (its
 * tag boxes, its rates) is hidden with it, as it says nothing of the picture shown. `controls`: keep the side panel.
 */
async function liveFeed(page, baseUrl, sim, { controls = false } = {}) {
  await startLiveTags(page, baseUrl);
  await page.addStyleTag({ content: SIM_FIGURES_CSS });
  if (!controls) await page.locator('button[title="Collapse controls panel"]').first().click();
  await mountSimCamera(page, sim, "apriltag");
  await page.waitForTimeout(300);
}

const clickOpts = (extra = {}) => ({ zoom: 1.42, moveFrames: 22, preHoldFrames: 26, afterFrames: 10, revealFrames: 34, ...extra });

const SECTIONS = [
  {
    name: "plug",
    kind: "atlas",
    title: "03 · PLUG IT IN",
    realTime: true,
    // The board is not plugged in when Atlas opens (atlas-ui-bridge --scene arrive): it is plugged in on camera.
    scene: "arrive",
    run: async (page, dir, baseUrl) => {
      await page.goto(`${baseUrl}/#/devices`);
      await page.locator(".main").getByText("sc-practice").first().waitFor({ state: "visible", timeout: 15000 });
      await dir.begin(700, 400);
      dir.beat(1, 2, "Plug in a Raze: it shows up in Atlas by itself");
      await dir.holdFrames(24);
      await simCall(baseUrl, "sim.set_online", { id: DEMO_BOARD_ID, online: true });
      await page.locator(".main").getByText("bench-a").first().waitFor({ state: "visible", timeout: 15000 });
      await dir.holdFrames(40);
      const row = page.locator("aside.side a.nav", { hasText: /bench-a/i }).first();
      await dir.focusAndClick(row, "Open the board", clickOpts({ revealFrames: 30 }));
      await page.waitForSelector("[data-imu-viewer] canvas", { timeout: 10000 }).catch(() => {});
      dir.beat(2, 2, "Live vitals, and the 3D model follows the board's IMU");
      await dir.dragCanvas(page.locator("[data-imu-viewer] canvas").first(), 200, -36, { moveFrames: 20, dragFrames: 60, afterFrames: 70 });
    },
  },
  {
    name: "see",
    kind: "atlas",
    title: "04 · SEE WHAT IT SEES",
    simMode: "apriltag",
    drive: true,
    run: async (page, dir, baseUrl, sim) => {
      await liveFeed(page, baseUrl, sim);
      await dir.begin(700, 420);
      dir.beat(1, 2, "The live camera, every AprilTag found on the REBUILT field");
      await dir.holdFrames(80, { motion: true });
      dir.beat(2, 2, "Switch pipelines live: now game pieces and robots");
      const mlRow = page.locator('[data-workspace="pipelines"] .pipe-list .pipe-wrap', { hasText: /ml-detect-live|ml-classify-live/i }).first();
      const activate = mlRow.getByRole("button", { name: /Activate/i }).first();
      await dir.focusAndClick(activate, "Activate", clickOpts({ revealFrames: 70, beforeClick: () => page.evaluate(() => window.__pdFrcSim?.switchMode("ai-models")) }));
    },
  },
  {
    // The drop shot of PLUG IN TO POSE: the board's AprilTag pipeline running, its camera view as wide as the app
    // makes it, the simulated robot driving in on the Hub while the view closes in.
    name: "tags",
    kind: "atlas",
    title: "04 · SEE WHAT IT SEES",
    simMode: "apriltag",
    drive: true,
    run: async (page, dir, baseUrl, sim) => {
      await liveFeed(page, baseUrl, sim);
      await page.locator("[data-side-collapse-btn]").first().click();
      await page.waitForTimeout(500);
      await dir.begin(1400, 780);
      dir.beat(1, 1, "The live camera, every AprilTag found on the REBUILT field");
      const view = await dir.boxOf(page.locator("canvas[data-pd-sim]").first());
      const zoomTo = 1.5;
      for (let i = 0; i < 342; i++) {
        const u = Math.min(1, i / 150);
        dir.curZoom = 1.04 + (zoomTo - 1.04) * u * u * (3 - 2 * u);
        dir.curFx = view.x + view.width * 0.46;
        dir.curFy = view.y + view.height * 0.44;
        await dir.stepFrame({ motion: true });
      }
    },
  },
  {
    name: "where",
    kind: "atlas",
    title: "05 · KNOW WHERE YOU ARE",
    realTime: true,
    atlasShot: true,
    run: async (page, dir, baseUrl) => {
      await startLiveTags(page, baseUrl);
      // Directly in front of the blue Hub's tag 20 (5.23, 4.03, yaw 0°), 2.3 m out facing it (yaw 180°).
      await simCall(baseUrl, "sim.node", {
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
      await page.goto(`${baseUrl}/#/board/${DEMO_BOARD_ID}?tab=results`);
      await page.waitForSelector('[data-results-pane="field"] canvas', { timeout: 15000 });
      await page.locator('[data-workspace="field"]').getByText(/^X \d/).first().waitFor({ state: "visible", timeout: 15000 });
      await page.waitForTimeout(1200);
      await dir.begin(660, 420);
      const canvas = page.locator('[data-results-pane="field"] canvas').first();
      dir.beat(1, 2, "The robot on the field, placed from the tags it sees");
      await dir.holdFrames(30);
      await dir.dragCanvas(canvas, -180, -30, { moveFrames: 18, dragFrames: 56, afterFrames: 20 });
      dir.beat(2, 2, "The same field from the camera's own place");
      const pov = page.locator('[data-workspace="field"] button', { hasText: /^Camera POV$/ }).first();
      await dir.focusAndClick(pov, "Camera", clickOpts({ moveFrames: 16, preHoldFrames: 14, revealFrames: 80 }));
      // Clicking Field ▾ returns to Field space and opens the integrated Field environment menu; pick FRC 2026 so the
      // menu closes cleanly before the final hero shot (`atlas-shot.jpg`) is captured.
      await dir.focusAndClick(page.locator('[data-workspace="field"] [data-space="field"]'), "Field", clickOpts({ preHoldFrames: 10, revealFrames: 14 }));
      const frcItem = page.locator('[data-workspace="field"] [data-field-menu] [data-field-env="frc2026"]').first();
      if (await frcItem.isVisible().catch(() => false)) {
        await frcItem.click();
      }
      await dir.holdFrames(24);
    },
  },
  {
    name: "depth",
    kind: "atlas",
    title: "06 · DEPTH AND AI",
    realTime: true,
    run: async (page, dir, baseUrl) => {
      await enableBoardVision(baseUrl, { styx: true });
      await simCall(baseUrl, "board.pipeline.activate", { id: DEMO_BOARD_ID, name: "mapping-3d-live" });
      await page.goto(`${baseUrl}/#/board/${DEMO_BOARD_ID}?tab=results`);
      await page.waitForSelector('[data-results-pane="field"] canvas', { timeout: 15000 });
      await startLiveDepth(page);
      await page.waitForTimeout(1200);
      await dir.begin(700, 420);
      dir.beat(1, 2, "Depth for every pixel, beside its live 3D point cloud");
      await dir.holdFrames(34);
      const focusBtn = page.locator('[data-workspace="field"] [data-focus-cloud]').first();
      if (await focusBtn.isVisible().catch(() => false)) {
        await dir.focusAndClick(focusBtn, "Focus Cloud", clickOpts({ moveFrames: 18, preHoldFrames: 16, revealFrames: 24 }));
      }
      const canvas = page.locator('[data-results-pane="field"] canvas').first();
      await dir.dragCanvas(canvas, 170, -26, { moveFrames: 18, dragFrames: 56, afterFrames: 36, fx: 0.42, fy: 0.55 });
    },
  },
  {
    name: "ai",
    kind: "atlas",
    title: "06 · DEPTH AND AI",
    simMode: "ai-models",
    drive: true,
    run: async (page, dir, baseUrl, sim) => {
      await liveFeed(page, baseUrl, sim, { controls: true });
      await dir.begin(700, 420);
      dir.beat(2, 2, "Deploy an AI model to the camera, back to live detections");
      const models = page.locator('[data-workspace="pipelines"] button', { hasText: /^Models$/ }).first();
      await dir.focusAndClick(models, "Models", clickOpts({ revealFrames: 20 }));
      const runBtn = page.locator("[data-model-run]").first();
      await runBtn.waitFor({ state: "visible", timeout: 6000 }).catch(() => {});
      if (await runBtn.isVisible().catch(() => false)) {
        await page.evaluate(() => window.__pdFrcSim?.switchMode("ai-models"));
        await dir.focusAndClick(runBtn, "Run on camera", clickOpts({ revealFrames: 14 }));
      }
      const done = page.locator("[data-models-modal] button", { hasText: /^Done$/ }).first();
      if (await done.isVisible().catch(() => false)) await dir.focusAndClick(done, "Done", clickOpts({ preHoldFrames: 14, revealFrames: 14 }));
      await dir.holdFrames(80, { motion: true });
    },
  },
  {
    name: "setup",
    kind: "atlas",
    title: "07 · SET UP ONCE",
    simMode: "charuco",
    run: async (page, dir, baseUrl, sim) => {
      await page.goto(`${baseUrl}/#/board/${DEMO_BOARD_ID}?tab=calibration`);
      await page.waitForSelector('[data-workspace="calibration"]', { timeout: 15000 });
      await page.locator('[data-workspace="calibration"] button', { hasText: /Capture/i }).first().click();
      await page.waitForTimeout(250);
      await mountSimCamera(page, sim, "charuco");
      await dir.begin(700, 420);
      dir.beat(1, 1, "Calibrate once: the board capture fills in as you tilt it");
      await dir.holdFrames(150, { motion: true });
    },
  },
  {
    name: "mount",
    kind: "atlas",
    title: "07 · SET UP ONCE",
    realTime: true,
    run: async (page, dir, baseUrl) => {
      await enableBoardVision(baseUrl, { styx: true });
      await simCall(baseUrl, "board.camera.mount.set", {
        id: DEMO_BOARD_ID,
        camera: "lemnos:cam0",
        transform: {
          translation: { x: 0.28, y: 0.0, z: 0.42 },
          rotation: { w: 0.5, x: -0.5, y: 0.5, z: -0.5 },
        },
      });
      await page.goto(`${baseUrl}/#/board/${DEMO_BOARD_ID}?tab=calibration`);
      await page.waitForSelector('[data-workspace="calibration"] canvas', { timeout: 15000 });
      await page.waitForTimeout(900);
      await dir.begin(640, 420);
      dir.beat(1, 1, "Then place the camera on the robot, and save it to the board");
      const rig = page.locator('[data-workspace="calibration"] canvas').first();
      await dir.dragCanvas(rig, 150, -22, { moveFrames: 18, dragFrames: 46, afterFrames: 10 });
      const save = page.locator('[data-workspace="calibration"] button', { hasText: /Save on/i }).first();
      if (await save.count()) await dir.focusAndClick(save, "Save to board", clickOpts({ revealFrames: 50 }));
      else await dir.holdFrames(50);
    },
  },
  {
    name: "leds",
    kind: "atlas",
    title: "08 · STAY IN CONTROL",
    realTime: true,
    run: async (page, dir, baseUrl) => {
      await page.goto(`${baseUrl}/#/leds`);
      await waitAppReady(page, 2);
      await page.locator(".main button", { hasText: /^Rainbow Wave$/ }).first().waitFor({ state: "visible", timeout: 12000 });
      await dir.begin(720, 420);
      dir.beat(1, 3, "LED Studio: author the ring, apply it live");
      await dir.focusAndClick(page.locator(".main button", { hasText: /^Alliance Split$/ }).first(), "Alliance Split", clickOpts({ preHoldFrames: 18, revealFrames: 40 }));
    },
  },
  {
    // The board's add-ons (HeliOS docs/addons.md) on the simulated board's HeliOS store (atlas-sim-node `addons`).
    name: "addons",
    kind: "atlas",
    title: "08 · STAY IN CONTROL",
    realTime: true,
    run: async (page, dir, baseUrl) => {
      await simCall(baseUrl, "sim.node", { helios: true });
      await simCall(baseUrl, "sim.node", { addons_showcase: true });
      await page.goto(`${baseUrl}/#/board/${DEMO_BOARD_ID}`);
      await page.waitForSelector('[data-ws="addons"]', { timeout: 15000 });
      await page.locator('[data-ws="addons"]').click();
      await page.locator('[data-panel="addons"] [data-addon="tag-logger"] [data-addon-icon="light"]').waitFor({ state: "visible", timeout: 15000 });
      await page.waitForTimeout(600);
      await dir.begin(720, 420);
      dir.beat(1, 2, "Add-ons on the board: each with its state and its own page");
      await dir.highlightHover(page.locator('[data-panel="addons"] [data-addon]').first(), "Add-ons", { zoom: 1.7, moveFrames: 16, holdFrames: 34, zoomOutAfter: false });
      await dir.focusAndClick(page.locator('[data-addon="pipeline-slots"]'), "Open", clickOpts({ preHoldFrames: 8, revealFrames: 6 }));
      dir.beat(2, 2, "Its page, drawn from what it declares: here, its slots");
      const slots = page.locator('[data-addon-section="Slots"]').first();
      await slots.waitFor({ state: "visible", timeout: 8000 });
      await dir.highlightHover(slots, "Slots", { zoom: 1.36, moveFrames: 18, holdFrames: 24, zoomOutAfter: false });
      const manual = slots.locator('[data-addon-row="1"] button', { hasText: /^Manual$/ }).first();
      await dir.focusAndClick(manual, "Manual", clickOpts({ zoom: 1.5, moveFrames: 14, preHoldFrames: 8, afterFrames: 6, zoomOutAfter: false, revealFrames: 4 }));
      await dir.holdFrames(16);
    },
  },
  {
    // Capture Diagnostics (HeliOS docs/diagnostics.md): helios-diagnostics on the simulated board, saved where the
    // simulated person picks (sim.save_to).
    name: "capture",
    kind: "atlas",
    title: "08 · STAY IN CONTROL",
    realTime: true,
    run: async (page, dir, baseUrl) => {
      await simCall(baseUrl, "sim.node", { helios: true });
      await simCall(baseUrl, "sim.save_to", { name: "bench-a-diagnostics.tar" });
      await page.goto(`${baseUrl}/#/board/${DEMO_BOARD_ID}`);
      // The outcome names the file it saved: this machine's folders are not for the video, so the line ends where
      // the path starts (the app's own ellipsis), and the one part named for a thread is left out.
      await page.addStyleTag({ content: '[data-capture-part="threads-root"] { display: none !important; }' });
      await page.evaluate(() => {
        new MutationObserver(() => {
          const words = document.querySelector("[data-capture-words]");
          const node = words && [...words.childNodes].find((n) => n.nodeType === 3 && n.data.includes(": /"));
          if (!node || words.dataset.cut) return;
          const range = document.createRange();
          range.setStart(node, 0);
          range.setEnd(node, node.data.indexOf(": /") + 1);
          const scale = words.getBoundingClientRect().width / words.offsetWidth || 1;
          const px = `${Math.ceil(range.getBoundingClientRect().width / scale) + 14}px`;
          words.dataset.cut = "1";
          words.style.setProperty("flex", `0 1 ${px}`, "important");
          words.style.setProperty("max-width", px, "important");
        }).observe(document.body, { childList: true, subtree: true, characterData: true });
      });
      for (const line of ["system: comm core ready", "camera: front camera streaming", "vision: AprilTag pipeline ready"])
        await simCall(baseUrl, "sim.node", { log: line });
      const button = page.locator("[data-board-actions] [data-capture-diagnostics]").first();
      await button.waitFor({ state: "visible", timeout: 15000 });
      await page.waitForTimeout(400);
      await dir.begin(720, 420);
      dir.beat(1, 1, "Capture Diagnostics: the board's state, checked and saved");
      await dir.focusAndClick(button, "Capture Diagnostics", clickOpts({ preHoldFrames: 16, revealFrames: 8 }));
      const done = page.locator('[data-capture-outcome][data-capture-phase="saved"]');
      for (let i = 0; i < 200 && !(await done.count()); i++) await dir.holdFrames(3);
      if (!(await done.count())) throw new Error("capture: the capture was not saved");
      await dir.highlightHover(page.locator("[data-capture-outcome]").first(), "Every part checked", { zoom: 1.3, moveFrames: 16, holdFrames: 44, revealFrames: 16 });
    },
  },
  {
    name: "slots",
    kind: "atlas",
    title: "08 · STAY IN CONTROL",
    realTime: true,
    run: async (page, dir, baseUrl) => {
      await page.goto(`${baseUrl}/#/board/${DEMO_BOARD_ID}`);
      await page.waitForSelector('[data-ws="system"]', { timeout: 15000 });
      await page.locator('[data-ws="system"]').click();
      await page.locator('[data-system-menu] [data-ws="slots"]').click();
      await page.waitForTimeout(500);
      await dir.begin(720, 420);
      dir.beat(2, 3, "Updates land in the spare slot; a bad one rolls back");
      const install = page.locator(".main button", { hasText: /Install \/ Update OS/i }).first();
      if (await install.count()) await dir.highlightHover(install, "Install / Update OS", { zoom: 1.4, moveFrames: 20, holdFrames: 30, revealFrames: 34 });
      else await dir.holdFrames(70);
    },
  },
  {
    name: "diag",
    kind: "atlas",
    title: "08 · STAY IN CONTROL",
    realTime: true,
    run: async (page, dir, baseUrl) => {
      await page.goto(`${baseUrl}/#/board/${DEMO_BOARD_ID}`);
      await page.waitForSelector('[data-ws="system"]', { timeout: 15000 });
      await page.locator('[data-ws="system"]').click();
      await page.locator('[data-system-menu] [data-ws="logs"]').click();
      await page.waitForTimeout(500);
      await dir.begin(720, 420);
      dir.beat(3, 3, "Live logs, and one diagnostics bundle for the pit");
      const diag = page.locator(".main button", { hasText: /Export Diagnostics/i }).first();
      if (await diag.count()) await dir.highlightHover(diag, "Export Diagnostics", { zoom: 1.4, moveFrames: 20, holdFrames: 30, revealFrames: 34 });
      else await dir.holdFrames(70);
    },
  },
];

// Calls the simulated world of the bridge at `baseUrl` (as the e2e tests do).
async function simCall(baseUrl, name, args) {
  const reply = await (await fetch(`${baseUrl}/call`, { method: "POST", headers: { "Content-Type": "application/json", Origin: baseUrl }, body: JSON.stringify({ name, args }) })).json();
  if (reply.error !== undefined) throw new Error(`${name}: ${reply.error}`);
  return reply.ok;
}

// ---------------------------------------------------------------------------------------------------------------

function routeSite(ctx, turntableJs) {
  const files = {
    "/turntable.js": () => ({ body: turntableJs, contentType: "text/javascript" }),
    "/turntable.html": () => ({ body: TURNTABLE_HTML, contentType: "text/html" }),
    "/blank.html": () => ({ body: "<!doctype html><html><body></body></html>", contentType: "text/html" }),
    "/flame.png": () => ({ path: join(desktopDir, "public/prometheus-flame.png"), contentType: "image/png" }),
    "/models/raze-case.glb": () => ({ path: join(desktopDir, "public/models/raze-case.glb"), contentType: "model/gltf-binary" }),
    "/atlas-shot.jpg": () => ({ path: join(outRoot, "atlas-shot.jpg"), contentType: "image/jpeg" }),
  };
  const fonts = {
    "sans-400": "ibm-plex-sans/files/ibm-plex-sans-latin-400-normal.woff2",
    "sans-500": "ibm-plex-sans/files/ibm-plex-sans-latin-500-normal.woff2",
    "sans-600": "ibm-plex-sans/files/ibm-plex-sans-latin-600-normal.woff2",
    "mono-400": "ibm-plex-mono/files/ibm-plex-mono-latin-400-normal.woff2",
    "mono-500": "ibm-plex-mono/files/ibm-plex-mono-latin-500-normal.woff2",
  };
  for (const [k, f] of Object.entries(fonts)) {
    files[`/fonts/${k}.woff2`] = () => ({ path: join(desktopDir, "node_modules/@fontsource", f), contentType: "font/woff2" });
  }
  return ctx.route(`${SITE}/**`, (route) => {
    const p = new URL(route.request().url()).pathname;
    const f = files[p];
    return f ? route.fulfill(f()) : route.fulfill({ status: 404, body: "" });
  });
}

function buildTurntable() {
  const outJs = join(targetRoot, "tmp-showcase-turntable.js");
  execFileSync("bun", ["build", join(__dirname, "showcase-turntable.ts"), "--target=browser", "--format=iife", "--minify", "--outfile", outJs], {
    cwd: repoRoot,
    stdio: "pipe",
  });
  const js = readFileSync(outJs, "utf8");
  rmSync(outJs, { force: true });
  return js;
}

async function snap(page, path, { omitBackground = false } = {}) {
  await page.evaluate(() => document.fonts.ready);
  await page.screenshot({ path, type: "png", omitBackground });
}

/** Opens the turntable page (Atlas's studio scene and case model) for drawing shots. */
async function openTurntable(browser, turntableJs) {
  // Twice the size, so a close-up stays sharp.
  const ctx = await browser.newContext({ viewport: { width: W, height: H }, deviceScaleFactor: 2, colorScheme: "dark" });
  await routeSite(ctx, turntableJs);
  const page = await ctx.newPage();
  const cdp = await ctx.newCDPSession(page);
  await page.goto(`${SITE}/turntable.html`);
  await page.waitForFunction(() => window.__turntableReady || window.__turntableError, null, { timeout: 30000 });
  const err = await page.evaluate(() => window.__turntableError);
  if (err) throw new Error(`turntable: ${err}`);
  await page.evaluate(() => document.fonts.ready);
  return { ctx, page, cdp };
}

/**
 * Draws the span `from`..`to` (the shot's own authored seconds) of turntable shot `shot` in exactly `frames` frames:
 * the shot is played as fast as its bars ask, its titles at the same time as its picture.
 */
async function renderShot(tt, { shot, from, to }, frames, outMp4, look) {
  const { page, cdp } = tt;
  const seconds = await page.evaluate((s) => window.__turntable.shots[s]?.seconds, shot);
  if (!seconds) throw new Error(`no turntable shot ${shot}`);
  if (!(from >= 0 && to <= seconds && to > from)) throw new Error(`${shot}: span ${from}-${to} is not within its ${seconds} s`);
  const framesDir = join(outRoot, "frames", `shot-${shot}`);
  rmSync(framesDir, { recursive: true, force: true });
  mkdirSync(framesDir, { recursive: true });
  for (let i = 0; i < frames; i++) {
    const t = from + ((to - from) * i) / frames;
    await page.evaluate(([s, tt2, html]) => window.__turntable.renderAt(s, tt2, html), [shot, t, titlesFor(shot, t, seconds)]);
    const { data } = await cdp.send("Page.captureScreenshot", { format: "jpeg", quality: 94 });
    writeFileSync(join(framesDir, `frame_${String(i).padStart(5, "0")}.jpg`), Buffer.from(data, "base64"));
  }
  execFileSync("ffmpeg", ["-y", "-v", "error", "-framerate", String(FPS), "-i", join(framesDir, "frame_%05d.jpg"),
    "-vf", look, "-c:v", "libx264", "-preset", "medium", "-crf", "12", "-pix_fmt", "yuv420p", "-r", String(FPS), outMp4]);
  if (!keepFrames) rmSync(framesDir, { recursive: true, force: true });
  return { speed: (to - from) / (frames / FPS) };
}

async function recordAtlas(browser, studioPage, simBundleJs, section) {
  const workDir = join(outRoot, "frames", section.name);
  rmSync(workDir, { recursive: true, force: true });
  const framesDir = join(workDir, "raw");
  mkdirSync(framesDir, { recursive: true });
  const dataDir = join(outRoot, "bridge", section.name);
  rmSync(dataDir, { recursive: true, force: true });
  mkdirSync(dataDir, { recursive: true });
  // Every Atlas section runs on the clean showcase world: healthy devices only, nothing in other states.
  const bridge = await startBridge(dataDir, section.scene ?? "showcase");
  const ctx = await browser.newContext({ viewport: { width: CSS_W, height: CSS_H }, deviceScaleFactor: DSF, colorScheme: "dark" });
  // sim-frc-camera.mjs: the simulated camera moves (drive).
  await ctx.addInitScript((promo) => {
    window.__pdPromo = promo;
  }, { drive: Boolean(section.drive) });
  const page = await ctx.newPage();
  const cdp = await ctx.newCDPSession(page);
  const dir = new DeterministicDirector(page, cdp, framesDir, {
    hasSimCamera: Boolean(section.simMode),
    hasRealTimeAnim: Boolean(section.realTime),
    fps: FPS,
    width: CSS_W,
    height: CSS_H,
    format: "jpeg",
    quality: 92,
    pace: PACE,
  });
  try {
    await section.run(page, dir, bridge.url, simBundleJs);
    await dir.holdFrames(24);
  } finally {
    await ctx.close();
    bridge.stop();
    rmSync(dataDir, { recursive: true, force: true });
  }
  if (section.atlasShot) {
    copyFileSync(join(framesDir, `frame_${String(dir.frameIdx - 1).padStart(5, "0")}.jpg`), join(outRoot, "atlas-shot.jpg"));
  }

  const bgPng = join(workDir, "bg.png");
  await studioPage.setContent(studioBgHtml(section.title), { waitUntil: "load" });
  await snap(studioPage, bgPng);
  const rimPng = join(workDir, "rim.png");
  await studioPage.setContent(studioRimHtml(), { waitUntil: "load" });
  await snap(studioPage, rimPng, { omitBackground: true });
  const captions = [];
  for (const [i, s] of dir.steps.entries()) {
    const p = join(workDir, `cap_${i}.png`);
    await studioPage.setContent(captionHtml(s.num.replace(/ /g, ""), s.text), { waitUntil: "load" });
    await snap(studioPage, p, { omitBackground: true });
    captions.push(p);
  }
  const outMp4 = join(sectionsDir, `${section.name}.mp4`);
  const spec = join(workDir, "spec.json");
  writeFileSync(spec, JSON.stringify({ framesDir, frameMeta: dir.frameMeta, fps: FPS, cssW: CSS_W, cssH: CSS_H, layout: LAYOUT, width: W, height: H, bgPng, rimPng, captions, outMp4 }));
  const info = JSON.parse(execFileSync("python3", [composerPy, spec], { encoding: "utf8" }).trim().split("\n").pop());
  if (!keepFrames) rmSync(workDir, { recursive: true, force: true });
  return { name: section.name, frames: info.frames, seconds: info.frames / FPS, mp4: outMp4, ...info };
}

function probeSeconds(mp4) {
  const s = execFileSync("ffprobe", ["-v", "error", "-show_entries", "format=duration", "-of", "default=nw=1:nk=1", mp4], { encoding: "utf8" });
  return Number(s.trim());
}

// How much faster or slower than recorded an Atlas section may be played to fill its bars; outside this the cut's
// description is refused, never quietly held or cut.
const REC_SPEED = [0.75, 2.0];

/** Fits the span `from`..`to` (seconds, default the whole) of recorded section `rec` to exactly `frames` frames. */
function fitRec({ rec, from = 0, to }, frames, outMp4, look) {
  const src = join(sectionsDir, `${rec}.mp4`);
  if (!existsSync(src)) throw new Error(`section ${rec} is not recorded (--only ${rec})`);
  const end = to ?? probeSeconds(src);
  const have = end - from;
  const speed = have / (frames / FPS);
  if (speed < REC_SPEED[0] || speed > REC_SPEED[1]) {
    throw new Error(`${rec}: ${have.toFixed(2)} s into ${(frames / FPS).toFixed(2)} s is ${speed.toFixed(2)}x, outside ${REC_SPEED.join("-")}x: give it other bars`);
  }
  execFileSync("ffmpeg", ["-y", "-v", "error", "-ss", from.toFixed(4), "-t", have.toFixed(4), "-i", src,
    "-vf", `setpts=PTS/${speed.toFixed(5)},fps=${FPS},tpad=stop_mode=clone:stop_duration=1,${look}`,
    "-frames:v", String(frames), "-c:v", "libx264", "-preset", "medium", "-crf", "12", "-pix_fmt", "yuv420p", outMp4]);
  return { speed };
}

/**
 * How a shot moves with the song: the picture punches in a little on the cut and eases back, a figure shot (the
 * turntable's) pulses on each bar line inside it (`pulses`, frames from its start), and the drop opens out of white.
 * Drawn at twice the size, so the moving picture stays smooth.
 */
function lookOf({ pulses, drop, frames, view, drift }) {
  const hit = (at, amp) => `${amp}*gte(on\\,${at})*exp(-(on-${at})/7)`;
  const punch = ["1", hit(0, drop ? 0.07 : 0.03), ...pulses.map((f) => hit(f, 0.012))].join("+");
  // The camera: from where a close-up's `view` starts to where it ends ([x, y, zoom], the point in the middle of the
  // picture), or the whole picture, slowly nearer.
  const [x0, y0, z0, x1, y1, z1] = view ?? [W / 2, H / 2, 1, W / 2, H / 2, drift ? 1.03 : 1];
  const going = (u, v) => `(${u}+${((v - u) / frames).toFixed(6)}*on)`;
  const zoom = `${going(z0, z1)}*(${punch})`;
  return `scale=3840:2160:flags=bicubic,zoompan=z=${zoom}:x=${going(x0 * 2, x1 * 2)}-iw/zoom/2:y=${going(y0 * 2, y1 * 2)}-ih/zoom/2:d=1:s=${W}x${H}:fps=${FPS}${drop ? ",fade=t=in:st=0:d=0.22:color=white" : ""}`;
}

/** Where each shot of `cut` starts, in bars, and the drop shot's bar; refused unless whole where it must be. */
function planOf(name, cut) {
  let at = 0;
  let drop = null;
  const shots = cut.shots.map((s) => {
    if (!(s.bars > 0) || !Number.isInteger(s.bars * 4)) throw new Error(`${name}: ${s.shot ?? s.rec} has ${s.bars} bars (whole, half or quarter only)`);
    if (s.drop) {
      if (drop !== null || !Number.isInteger(at)) throw new Error(`${name}: one drop, on a whole bar`);
      drop = at;
    }
    const p = { ...s, at };
    at += s.bars;
    return p;
  });
  if (drop === null) throw new Error(`${name}: no shot takes the drop`);
  if (!Number.isInteger(at)) throw new Error(`${name}: ${at} bars in all (whole bars only)`);
  return { shots, bars: at, drop };
}

/**
 * Builds cut `name` (showcase-cuts.mjs) on its song. The bar lines are the song's own downbeats (half bars and
 * beats evenly between two), frame-rounded from the excerpt's start so rounding never adds up; the song is laid under it from its
 * excerpt's first downbeat: a 0.3 s fade in, the last bar faded out, one gain to -14 LUFS (the level YouTube plays
 * at, less where the true peak would pass -1 dBTP). Beside it: a copy with no audio, and a 720p copy.
 */
async function buildCut(name, browser, turntableJs) {
  const cut = CUTS[name];
  CUT = cut;
  const plan = planOf(name, cut);
  const dir = join(outRoot, "promo", name);
  const partsDir = join(dir, "parts");
  rmSync(partsDir, { recursive: true, force: true });
  mkdirSync(partsDir, { recursive: true });
  const musicJson = join(dir, "music.json");
  execFileSync("python3", [join(__dirname, "showcase-music.py"), cut.song.file, String(plan.bars), String(plan.drop), musicJson], { stdio: "inherit" });
  const M = JSON.parse(readFileSync(musicJson, "utf8"));
  const barAt = (x) => {
    const i = Math.min(Math.floor(x), M.downbeats.length - 2);
    return M.downbeats[i] + (x - i) * (M.downbeats[i + 1] - M.downbeats[i]);
  };
  console.log(`${name}: "${cut.song.title}", ${M.tempo} BPM (tracker ${M.tracker_tempo}), a bar every ${M.bar_s} s, ${plan.bars} bars; excerpt ${M.start_s}-${M.end_s} s of the song, its drop (+${M.drop_rise_db} dB) ${M.drop_s} s in`);

  const tt = await openTurntable(browser, turntableJs);
  const parts = [];
  try {
    for (const [i, s] of plan.shots.entries()) {
      const from = Math.round(barAt(s.at) * FPS);
      const frames = Math.round(barAt(s.at + s.bars) * FPS) - from;
      const label = s.shot ? `${s.shot} ${s.from}-${s.to}${s.view ? " close" : ""}` : `${s.rec}${s.from !== undefined || s.to !== undefined ? ` ${s.from ?? 0}-${s.to ?? "end"}` : ""}`;
      const outMp4 = join(partsDir, `${String(i).padStart(2, "0")}-${s.shot ?? s.rec}.mp4`);
      const pulses = [];
      if (s.shot) for (let b = Math.floor(s.at) + 1; b < s.at + s.bars; b++) pulses.push(Math.round(barAt(b) * FPS) - from);
      const look = lookOf({ pulses, drop: s.drop, frames, view: s.view, drift: Boolean(s.shot) });
      const { speed } = s.shot ? await renderShot(tt, s, frames, outMp4, look) : fitRec(s, frames, outMp4, look);
      parts.push({ outMp4, label, from, frames, speed, bars: s.bars, drop: s.drop });
      console.log(`  ${(from / FPS).toFixed(2).padStart(6)} s  ${label.padEnd(18)} ${String(s.bars).padStart(4)} bars  ${(frames / FPS).toFixed(2)} s at ${speed.toFixed(2)}x${s.drop ? "  <- the drop" : ""}`);
    }
  } finally {
    await tt.ctx.close();
  }
  const dropPart = parts.find((p) => p.drop);
  const list = join(partsDir, "list.txt");
  writeFileSync(list, parts.map((p) => `file '${p.outMp4}'`).join("\n"));
  const silent = join(dir, `${name}-silent.mp4`);
  execFileSync("ffmpeg", ["-y", "-v", "error", "-f", "concat", "-safe", "0", "-i", list,
    "-c:v", "libx264", "-preset", "slow", "-crf", "16", "-profile:v", "high", "-pix_fmt", "yuv420p", "-r", String(FPS),
    "-movflags", "+faststart", "-an", silent]);
  const seconds = probeSeconds(silent);
  const bar = M.bar_s;
  const fades = `afade=t=in:st=0:d=0.3,afade=t=out:st=${Math.max(0, seconds - bar).toFixed(3)}:d=${bar.toFixed(3)}`;
  const excerpt = ["-ss", M.start_s.toFixed(4), "-t", seconds.toFixed(4), "-i", cut.song.file];
  const measured = spawnSync("ffmpeg", ["-hide_banner", "-nostats", ...excerpt, "-af", `${fades},loudnorm=print_format=json`, "-f", "null", "-"], { encoding: "utf8" }).stderr;
  const m = JSON.parse(measured.match(/\{[^{}]*"input_i"[^{}]*\}/)[0]);
  const gain = Math.min(-14 - Number(m.input_i), -1 - Number(m.input_tp));
  console.log(`  audio: ${m.input_i} LUFS, true peak ${m.input_tp} dBTP; gain ${gain.toFixed(2)} dB`);
  const outMp4 = join(dir, `${name}.mp4`);
  execFileSync("ffmpeg", ["-y", "-v", "error", "-i", silent, ...excerpt,
    "-filter_complex", `[1:a]${fades},volume=${gain.toFixed(2)}dB,aresample=48000[a]`,
    "-map", "0:v", "-map", "[a]", "-c:v", "copy", "-c:a", "aac", "-b:a", "320k", "-shortest", "-movflags", "+faststart", outMp4]);
  const small = join(dir, `${name}-720p.mp4`);
  execFileSync("ffmpeg", ["-y", "-v", "error", "-i", outMp4, "-vf", "scale=1280:720:flags=lanczos",
    "-c:v", "libx264", "-preset", "slow", "-crf", "18", "-profile:v", "high", "-pix_fmt", "yuv420p", "-c:a", "copy", "-movflags", "+faststart", small]);
  if (!keepFrames) rmSync(partsDir, { recursive: true, force: true });
  const info = { name, song: cut.song, music: M, gain, seconds: probeSeconds(outMp4), dropAt: dropPart.from / FPS, parts: parts.map(({ outMp4: _o, ...p }) => p) };
  writeFileSync(join(dir, "cut.json"), JSON.stringify(info, null, 1));
  writeFileSync(join(dir, "CLAIMS.md"), claimsFor(name, cut, info));
  console.log(`${name}: ${outMp4} (${info.seconds.toFixed(2)} s), the drop at ${info.dropAt.toFixed(3)} s (song ${M.drop_s} s from the excerpt's start)`);
  return info;
}

/** The cut's CLAIMS.md: its music and timing, then each sourced claim of showcase-CLAIMS.md that its shots show. */
function claimsFor(name, cut, info) {
  const shared = readFileSync(join(__dirname, "showcase-CLAIMS.md"), "utf8");
  const sectionOf = (head) => {
    const m = shared.match(new RegExp(`## ${head}\\n([\\s\\S]*?)(?=\\n## |$)`));
    return m ? m[1].trim() : "";
  };
  const has = (f) => cut.shots.some(f);
  const shotSpan = (from, to) => has((s) => s.shot === "race" && s.from < to && s.to > from);
  const recs = new Set(cut.shots.filter((s) => s.rec).map((s) => s.rec));
  // A recorded section's captions, from its own run (dir.beat calls).
  const captions = new Set();
  for (const sec of SECTIONS.filter((x) => recs.has(x.name))) {
    for (const m of sec.run.toString().matchAll(/beat\(\d+, \d+, "([^"]+)"\)/g)) captions.add(m[1]);
  }
  const numbers = sectionOf("Numbers").split("\n");
  const keepNumber = (row) => {
    const where = row.split("|")[2] ?? "";
    if (/Hardware/.test(where)) return has((s) => ["lens", "ports", "inside"].includes(s.shot));
    if (/first race/.test(where)) return shotSpan(0, 8);
    if (/second race/.test(where)) return shotSpan(8, 12);
    if (/Boost/.test(where)) return has((s) => s.shot === "npu");
    return false;
  };
  const intro = numbers.filter((l) => !l.startsWith("|")).join("\n").trim();
  const numberRows = numbers.filter((l) => l.startsWith("| ") && !l.startsWith("| On screen") && keepNumber(l));
  // The titles: the opening's tagline, the closing card's address.
  if (has((s) => s.shot === "open")) captions.add("Vision that just works.");
  const statementRows = sectionOf("Statements").split("\n").filter((l) => {
    const q = l.match(/^\| "([^"]+)"/);
    return (q && captions.has(q[1])) || (l.startsWith("| prometheus-dynamics.ca") && has((s) => s.shot === "close"));
  });
  const missing = [...captions].filter((c) => !statementRows.some((l) => l.includes(`"${c}"`)));
  if (missing.length) throw new Error(`${name}: captions with no source in showcase-CLAIMS.md: ${missing.join(" | ")}`);
  const M = info.music;
  const song = cut.song;
  const shotLines = info.parts.map((p) => `| ${(p.from / FPS).toFixed(2)} s | ${p.label} | ${p.bars} | ${(p.frames / FPS).toFixed(2)} s | ${p.speed.toFixed(2)}x |${p.drop ? " the drop |" : " |"}`);
  return `# ${name}: what it claims, and where each claim comes from

**The copies with music (\`${name}.mp4\`, \`${name}-720p.mp4\`) are for YouTube only, by the song's grant; everywhere else takes \`${name}-silent.mp4\`.**

The cut \`${name}\` of \`apps/docs/scripts/showcase-cuts.mjs\`, built by \`capture-showcase.mjs --cut ${name}\`. Every number
and statement it shows is listed below with its source; a claim with no source does not go in the video. Paths are
in the Atlas repository at the commit the cut was built from.

## Music

Song "${song.title}" by Creo, ${song.link}. The grant relied on is the clause in that song's own YouTube video, read
there on ${song.read}:

> ${grantOf(song)}

Creo's own FAQ (http://faq.creo-music.com, read on 2026-12-10) says the same of monetized YouTube videos and lists
this song. Creo's Bandcamp page for it shows "all rights reserved", so the clause is the grant, and **it covers
YouTube only**: anywhere else takes the silent copy, or Creo's leave.

- The closing card carries the attribution, small. **Whoever uploads the video puts the same line in its
  description:** Song "${song.title}" by Creo, ${song.link}
- The audio is the user's purchased FLAC (\`${song.file}\`), read in place.
- \`${name}-silent.mp4\` is the same cut with no audio, for uses the terms do not cover.

## Timing

${M.tempo} BPM from the song's bars (the beat tracker: ${M.tracker_tempo}), a bar every ${M.bar_s} s. The excerpt is
${M.start_s} s to ${M.end_s} s of the song (${M.bars} bars); its drop, the first of four full-level bars after the
deepest build (+${M.drop_rise_db} dB), is ${M.drop_s} s into the excerpt, ${(M.start_s + M.drop_s).toFixed(2)} s into the song.
The drop shot's first frame is at ${info.dropAt.toFixed(3)} s. Every cut lands on one of the song's downbeats, half-bar or
beat lines (frame-rounded); the audio fades in over 0.3 s and out over the last bar, with one gain of ${info.gain.toFixed(2)} dB
(to -14 LUFS, less where the true peak would pass -1 dBTP). Length ${info.seconds.toFixed(2)} s.

| Starts | Shot | Bars | Length | Played at | |
|---|---|---|---|---|---|
${shotLines.join("\n")}

${numberRows.length ? `## Numbers\n\n${intro}\n\nThese figures are from that recorded run and Eidos revision; they are not restated as current.\n\n| On screen | Where | Source |\n|---|---|---|\n${numberRows.join("\n")}\n\n` : ""}${statementRows.length ? `## Statements\n\n| On screen | Source |\n|---|---|\n${statementRows.join("\n")}\n\n` : ""}${recs.size ? `## What the app screens show\n\n${sectionOf("What the app screens show")}\n\n` : ""}## Not shown

${sectionOf("Not shown")}
`;
}

async function main() {
  requireOwnSession();
  mkdirSync(sectionsDir, { recursive: true });
  const turntableJs = buildTurntable();
  const browser = await chromium.launch({ headless: true, args: ["--use-gl=angle", "--use-angle=gl-egl", "--enable-webgl", "--ignore-gpu-blocklist"] });
  try {
    const studioCtx = await browser.newContext({ viewport: { width: W, height: H }, deviceScaleFactor: 1, colorScheme: "dark" });
    await routeSite(studioCtx, turntableJs);
    const studioPage = await studioCtx.newPage();
    await studioPage.goto(`${SITE}/blank.html`);
    console.log(`hardware GPU: ${(await verifyHardwareGpu(studioPage)).renderer}`);
    if (only || cutNames.length === 0) {
      const simBundleJs = buildSimFrcBundle();
      for (const section of SECTIONS) {
        if (only && !only.has(section.name)) continue;
        const t0 = Date.now();
        console.log(`> ${section.name}`);
        const r = await recordAtlas(browser, studioPage, simBundleJs, section);
        console.log(`  ${r.name}: ${r.frames} frames, ${r.seconds.toFixed(1)} s (${((Date.now() - t0) / 1000).toFixed(0)} s to record)`);
      }
    }
    for (const n of cutNames) await buildCut(n, browser, turntableJs);
  } finally {
    await browser.close();
  }
}

main().catch((e) => {
  console.error(e);
  process.exit(1);
});
