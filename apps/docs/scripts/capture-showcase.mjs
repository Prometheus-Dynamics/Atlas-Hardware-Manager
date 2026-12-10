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
//   node apps/docs/scripts/capture-showcase.mjs [--only open,plug,...] [--keep]
// Output: $CARGO_TARGET_DIR/showcase/ (showcase.mjs sections in sections/, the cut as showcase.mp4).

import { execFileSync, spawnSync } from "node:child_process";
import { createRequire } from "node:module";
import { copyFileSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import {
  DEMO_BOARD_ID,
  DeterministicDirector,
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
// --music <file>: lay the cut on that song's bars (showcase-music.py finds them); --recut: cut the recorded sections
// again without recording.
const musicArg = args.includes("--music") ? args[args.indexOf("--music") + 1] : null;
const recut = args.includes("--recut");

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
// Version 2 is cut to a beat grid so a track can be laid in: 120 BPM, 4/4, a bar every 2 s. Every section is a whole
// number of bars and every cut lands on a bar line.
// The shots and titles are written against a 2 s bar (120 BPM); with a song, each is played at the song's bar.
const AUTHOR_BAR = 2;
const BARS = { open: 4, hardware: 3, speed: 6, boost: 3, plug: 3, see: 4, where: 3, depth: 2, ai: 2, setup: 2, mount: 2, leds: 1, slots: 1, diag: 1, close: 4 };
const ORDER = Object.keys(BARS);
const TOTAL_BARS = ORDER.reduce((n, k) => n + BARS[k], 0);
// The song's drop lands on the first bar of the Raze race.
const DROP_BAR = BARS.open + BARS.hardware;
const MUSIC = musicArg ? analyseMusic(musicArg) : null;
const BAR = MUSIC ? MUSIC.bar_s : AUTHOR_BAR;
const BPM = MUSIC ? MUSIC.tempo : 120;
// Seconds from the cut's start to the start of bar `n`: the song's own downbeats, else the steady grid.
const barAt = (n) => (MUSIC ? MUSIC.downbeats[n] : n * BAR);

function analyseMusic(song) {
  const out = join(targetRoot, "showcase", "music.json");
  mkdirSync(dirname(out), { recursive: true });
  execFileSync("python3", [join(dirname(fileURLToPath(import.meta.url)), "showcase-music.py"), song, String(TOTAL_BARS), String(DROP_BAR), out], { stdio: "inherit" });
  return { ...JSON.parse(readFileSync(out, "utf8")), song };
}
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
  .sec { font: 500 13px/1 "IBM Plex Mono"; letter-spacing: 0.06em; color: #fecdd3; padding: 5px 12px; border-radius: 4px;
    background: rgba(229,72,77,0.16); border: 1px solid rgba(229,72,77,0.45); }
  </style></head><body><div class="grid"></div><div class="card"><div class="hdr">
    <div class="l"><img src="${SITE}/flame.png"><span class="brand">PROMETHEUS</span><span class="app">· ATLAS</span></div>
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

// The song's attribution, as its artist's terms ask (showcase-CLAIMS.md, Music): small, on the closing card.
const CREDIT = (t) =>
  `<div style="position:absolute;left:0;right:0;bottom:44px;text-align:center;font:400 20px 'IBM Plex Mono';color:#94a3b8;letter-spacing:0.03em;opacity:${fade(t, 2.6, 0.8)}">Song “Into the Night” by Creo, https://youtu.be/pTaMImXesvA</div>`;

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
        <p style="opacity:${fade(t, 2.2, 0.8)}">prometheus-dynamics.ca</p></div>${MUSIC ? CREDIT(t) : ""}`;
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
    barRow({ label: "With the accelerator", value: 1.87, max: 20.97, fig: (g) => `${num(1.87 * g, 2)} ms`, sub: "a frame", ours: true, at: 1.0, t }),
    barRow({ label: "On the board's CPU", value: 20.97, max: 20.97, fig: (g) => `${num(20.97 * g, 2)} ms`, sub: "a frame", ours: false, at: 1.3, t }),
  ].join("");
  return `<div style="${PANEL};opacity:${fade(t, 0.05, 0.25) * out(t, BARS.boost * AUTHOR_BAR - 0.2, 0.2)}">
    <div style="font:600 64px/1.05 'IBM Plex Sans';color:#fff">AI on the plug-in accelerator</div>
    <div style="margin-top:6px;font:600 190px/1 'IBM Plex Mono';color:${ACCENT};letter-spacing:-0.02em">${fps}<span style="font-size:72px;color:#cbd5e1"> fps</span></div>
    ${bars}
    <div style="margin-top:30px;font:500 44px 'IBM Plex Sans';color:#e2e8f0;opacity:${fade(t, 3.0, 0.3)}">Board CPU <span style="font-family:'IBM Plex Mono'">37.9 % → <span style="color:${ACCENT};font-weight:600">${num(37.9 - (37.9 - 18.8) * cpu, 1)} %</span></span></div></div>`;
}

// ---------------------------------------------------------------------------------------------------------------
// The Atlas sections. Each runs on a fresh simulated world; `dir.beat` sets the caption.
// ---------------------------------------------------------------------------------------------------------------
const clickOpts = (extra = {}) => ({ zoom: 1.42, moveFrames: 22, preHoldFrames: 26, afterFrames: 10, revealFrames: 34, ...extra });

const SECTIONS = [
  { name: "open", kind: "turntable", shots: ["open"] },
  { name: "hardware", kind: "turntable", shots: ["lens", "ports", "inside"] },
  { name: "speed", kind: "turntable", shots: ["race"] },
  { name: "boost", kind: "turntable", shots: ["npu"] },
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
    run: async (page, dir, baseUrl, sim) => {
      await page.goto(`${baseUrl}/#/board/${DEMO_BOARD_ID}?tab=pipelines`);
      await page.waitForSelector('[data-workspace="pipelines"] button:has-text("Models")', { timeout: 15000 });
      await mountSimCamera(page, sim, "apriltag");
      await dir.begin(700, 420);
      dir.beat(1, 3, "The live camera, every AprilTag found on the REBUILT field");
      await dir.holdFrames(80, { motion: true });
      dir.beat(2, 3, "Switch pipelines live: now game pieces and robots");
      const activate = page.locator('[data-workspace="pipelines"] button', { hasText: /Activate/i }).first();
      await dir.focusAndClick(activate, "Activate", clickOpts({ revealFrames: 70, beforeClick: () => page.evaluate(() => window.__pdFrcSim?.switchMode("ai-models")) }));
      dir.beat(3, 3, "Open the graph, turn on the heatmap: every step's time per frame");
      await dir.focusAndClick(page.locator('[data-pipe-mode="graph"]'), "Graph", clickOpts({ revealFrames: 24 }));
      const heat = page.locator('[data-workspace="pipelines"] button', { hasText: /^Heat$/ }).first();
      await heat.waitFor({ state: "visible", timeout: 8000 }).catch(() => {});
      await dir.focusAndClick(heat, "Heatmap", clickOpts({ revealFrames: 90 }));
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
      await page.goto(`${baseUrl}/#/board/${DEMO_BOARD_ID}?tab=results`);
      await page.waitForSelector('[data-results-pane="field"] canvas', { timeout: 15000 });
      await page.locator('[data-workspace="field"]').getByText(/^X \d/).first().waitFor({ state: "visible", timeout: 15000 });
      await page.waitForTimeout(1200);
      await dir.begin(660, 420);
      const canvas = page.locator('[data-results-pane="field"] canvas').first();
      dir.beat(1, 2, "The robot on the field, placed from the tags it sees");
      await dir.holdFrames(30);
      await dir.dragCanvas(canvas, -180, -30, { moveFrames: 18, dragFrames: 56, afterFrames: 20 });
      dir.beat(2, 2, "Step through viewpoints: robot, tag, camera");
      for (const [name, label] of [["Robot", "Robot"], ["Tag", "Tag"], ["Camera POV", "Camera"]]) {
        const b = page.locator('[data-workspace="field"] button', { hasText: new RegExp(`^${name}$`) }).first();
        await dir.focusAndClick(b, label, clickOpts({ moveFrames: 16, preHoldFrames: 14, revealFrames: 30 }));
      }
      await dir.focusAndClick(page.locator('[data-workspace="field"] [data-space="field"]'), "Field", clickOpts({ preHoldFrames: 10, revealFrames: 30 }));
    },
  },
  {
    name: "depth",
    kind: "atlas",
    title: "06 · DEPTH AND AI",
    simMode: "depth3d",
    run: async (page, dir, baseUrl, sim) => {
      await enableBoardVision(baseUrl);
      await page.goto(`${baseUrl}/#/board/${DEMO_BOARD_ID}?tab=results`);
      await page.waitForSelector('[data-results-mode="depth"]', { timeout: 15000 });
      await page.locator('[data-results-mode="depth"]').click();
      await page.waitForSelector('[data-workspace="depth3d"] [data-depth-view="split"]', { timeout: 12000 });
      await startLiveDepth(page);
      await mountSimCamera(page, sim, "depth3d");
      await dir.begin(700, 420);
      dir.beat(1, 2, "Depth for every pixel, beside its live 3D point cloud");
      await dir.holdFrames(36, { motion: true });
      await dir.focusAndClick(page.locator('[data-workspace="depth3d"] [data-depth-view="split"]'), "Split view", clickOpts({ revealFrames: 20 }));
      const stage = page.locator('[data-workspace="depth3d"] canvas[data-pd-sim^="depth3d"]').first();
      await dir.dragCanvas(stage, 170, -26, { moveFrames: 20, dragFrames: 60, afterFrames: 40, simDepthOrbit: true, fx: 0.72, fy: 0.55 });
    },
  },
  {
    name: "ai",
    kind: "atlas",
    title: "06 · DEPTH AND AI",
    simMode: "ai-models",
    run: async (page, dir, baseUrl, sim) => {
      await page.goto(`${baseUrl}/#/board/${DEMO_BOARD_ID}?tab=pipelines`);
      await page.waitForSelector('[data-workspace="pipelines"] button:has-text("Models")', { timeout: 15000 });
      await mountSimCamera(page, sim, "apriltag");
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
      await page.goto(`${baseUrl}/#/board/${DEMO_BOARD_ID}?tab=calibration`);
      await page.waitForSelector('[data-workspace="calibration"] canvas', { timeout: 15000 });
      await page.waitForTimeout(700);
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
  { name: "close", kind: "turntable", shots: ["close"] },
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

async function recordTurntable(browser, turntableJs, section) {
  const ctx = await browser.newContext({ viewport: { width: W, height: H }, deviceScaleFactor: 1, colorScheme: "dark" });
  await routeSite(ctx, turntableJs);
  const page = await ctx.newPage();
  const cdp = await ctx.newCDPSession(page);
  await page.goto(`${SITE}/turntable.html`);
  await page.waitForFunction(() => window.__turntableReady || window.__turntableError, null, { timeout: 30000 });
  const err = await page.evaluate(() => window.__turntableError);
  if (err) throw new Error(`turntable: ${err}`);
  await page.evaluate(() => document.fonts.ready);
  const framesDir = join(outRoot, "frames", section.name);
  rmSync(framesDir, { recursive: true, force: true });
  mkdirSync(framesDir, { recursive: true });
  let n = 0;
  for (const shot of section.shots) {
    // Shots are written against a 2 s bar; on a song they play at its bar (t stays in the shot's own seconds).
    const seconds = await page.evaluate((s) => window.__turntable.shots[s].seconds, shot);
    const scale = BAR / AUTHOR_BAR;
    const frames = Math.round(seconds * scale * FPS);
    for (let i = 0; i < frames; i++) {
      const t = i / FPS / scale;
      await page.evaluate(([s, tt, html]) => window.__turntable.renderAt(s, tt, html), [shot, t, titlesFor(shot, t, seconds)]);
      const { data } = await cdp.send("Page.captureScreenshot", { format: "jpeg", quality: 94 });
      writeFileSync(join(framesDir, `frame_${String(n++).padStart(5, "0")}.jpg`), Buffer.from(data, "base64"));
    }
  }
  await ctx.close();
  const outMp4 = join(sectionsDir, `${section.name}.mp4`);
  execFileSync("ffmpeg", ["-y", "-v", "error", "-framerate", String(FPS), "-i", join(framesDir, "frame_%05d.jpg"),
    "-c:v", "libx264", "-preset", "medium", "-crf", "12", "-pix_fmt", "yuv420p", "-r", String(FPS), outMp4]);
  if (!keepFrames) rmSync(framesDir, { recursive: true, force: true });
  return { name: section.name, frames: n, seconds: n / FPS, mp4: outMp4 };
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

/** Fits a section to `frames` frames: played 0.8 to 1.8 times as fast, then held on its last frame or cut there. */
function onBeat(name, frames) {
  const src = join(sectionsDir, `${name}.mp4`);
  const want = frames / FPS;
  const have = probeSeconds(src);
  const speed = Math.min(1.8, Math.max(0.8, have / want));
  const outMp4 = join(sectionsDir, `${name}.beat.mp4`);
  execFileSync("ffmpeg", ["-y", "-v", "error", "-i", src, "-vf", `setpts=PTS/${speed.toFixed(4)},fps=${FPS},tpad=stop_mode=clone:stop_duration=${want}`,
    "-frames:v", String(frames), "-c:v", "libx264", "-preset", "medium", "-crf", "12", "-pix_fmt", "yuv420p", outMp4]);
  return { outMp4, speed, have, want };
}

/**
 * The cut: each section on its bars, joined by hard cuts on the bar lines. With a song, the bar lines are its own
 * downbeats (frame-rounded from the excerpt's start, so rounding never adds up), and the song is laid under it from
 * its excerpt's first downbeat: a 0.3 s fade in, the last bar faded out, loudness to -14 LUFS (the level YouTube
 * plays at). A copy without audio is kept beside it.
 */
function cut(order) {
  let bar = 0;
  const parts = order.map((n) => {
    const from = Math.round(barAt(bar) * FPS);
    bar += BARS[n];
    const frames = Math.round(barAt(bar) * FPS) - from;
    return { n, ...onBeat(n, frames) };
  });
  for (const p of parts) console.log(`  ${p.n}: ${p.have.toFixed(1)} s at ${p.speed.toFixed(2)}x -> ${BARS[p.n]} bars (${p.want.toFixed(3)} s)`);
  const list = join(sectionsDir, "beat-list.txt");
  writeFileSync(list, parts.map((p) => `file '${p.outMp4}'`).join("\n"));
  const silent = join(outRoot, "showcase-silent.mp4");
  execFileSync("ffmpeg", ["-y", "-v", "error", "-f", "concat", "-safe", "0", "-i", list,
    "-c:v", "libx264", "-preset", "slow", "-crf", "16", "-profile:v", "high", "-pix_fmt", "yuv420p", "-r", String(FPS),
    "-movflags", "+faststart", "-an", silent]);
  const seconds = probeSeconds(silent);
  if (!MUSIC) {
    const outMp4 = join(outRoot, "showcase.mp4");
    copyFileSync(silent, outMp4);
    return { outMp4, seconds };
  }
  const outMp4 = join(outRoot, "showcase.mp4");
  const fadeOut = Math.max(0, seconds - BAR);
  const fades = `afade=t=in:st=0:d=0.3,afade=t=out:st=${fadeOut.toFixed(3)}:d=${BAR.toFixed(3)}`;
  const excerpt = ["-ss", MUSIC.start_s.toFixed(4), "-t", seconds.toFixed(4), "-i", MUSIC.song];
  // Loudness: one gain for the whole excerpt, so the build stays quieter than the drop (loudnorm adapts its gain, and
  // falls back to that even in its linear mode when the peaks do not allow the target). The gain takes it to -14 LUFS,
  // the level YouTube plays at, or less where the true peak would pass -1 dBTP.
  const measured = spawnSync("ffmpeg", ["-hide_banner", "-nostats", ...excerpt, "-af", `${fades},loudnorm=print_format=json`, "-f", "null", "-"], { encoding: "utf8" }).stderr;
  const m = JSON.parse(measured.match(/\{[^{}]*"input_i"[^{}]*\}/)[0]);
  const gain = Math.min(-14 - Number(m.input_i), -1 - Number(m.input_tp));
  console.log(`  audio: ${m.input_i} LUFS, true peak ${m.input_tp} dBTP; gain ${gain.toFixed(2)} dB`);
  const norm = `volume=${gain.toFixed(2)}dB`;
  execFileSync("ffmpeg", ["-y", "-v", "error", "-i", silent, ...excerpt,
    "-filter_complex", `[1:a]${fades},${norm},aresample=48000[a]`,
    "-map", "0:v", "-map", "[a]", "-c:v", "copy", "-c:a", "aac", "-b:a", "320k", "-shortest", "-movflags", "+faststart", outMp4]);
  return { outMp4, seconds: probeSeconds(outMp4) };
}

async function main() {
  mkdirSync(sectionsDir, { recursive: true });
  const simBundleJs = buildSimFrcBundle();
  const turntableJs = buildTurntable();
  const browser = await chromium.launch({ headless: true, args: ["--use-gl=angle", "--use-angle=gl", "--enable-webgl", "--ignore-gpu-blocklist"] });
  const studioCtx = await browser.newContext({ viewport: { width: W, height: H }, deviceScaleFactor: 1, colorScheme: "dark" });
  await routeSite(studioCtx, turntableJs);
  const studioPage = await studioCtx.newPage();
  await studioPage.goto(`${SITE}/blank.html`);
  console.log(`hardware GPU: ${(await verifyHardwareGpu(studioPage)).renderer}`);

  const results = [];
  try {
    for (const section of recut ? [] : SECTIONS) {
      if (only && !only.has(section.name)) continue;
      const t0 = Date.now();
      console.log(`> ${section.name}`);
      const r = section.kind === "turntable" ? await recordTurntable(browser, turntableJs, section) : await recordAtlas(browser, studioPage, simBundleJs, section);
      results.push(r);
      console.log(`  ${r.name}: ${r.frames} frames, ${r.seconds.toFixed(1)} s (${((Date.now() - t0) / 1000).toFixed(0)} s to record)`);
    }
  } finally {
    await browser.close();
  }
  const order = SECTIONS.map((s) => s.name).filter((n) => existsSync(join(sectionsDir, `${n}.mp4`)));
  console.log(MUSIC
    ? `music: ${MUSIC.song}, ${BPM} BPM, a bar every ${BAR} s; excerpt ${MUSIC.start_s}-${MUSIC.end_s} s, the drop ${MUSIC.drop_s} s in (+${MUSIC.drop_rise_db} dB)`
    : `beat grid: ${BPM} BPM, a bar every ${BAR} s (no music)`);
  const { outMp4, seconds } = cut(order);
  copyFileSync(join(__dirname, "showcase-CLAIMS.md"), join(outRoot, "CLAIMS.md"));
  console.log(`showcase: ${outMp4} (${seconds.toFixed(1)} s, sections ${order.join(", ")})`);
}

main().catch((e) => {
  console.error(e);
  process.exit(1);
});
