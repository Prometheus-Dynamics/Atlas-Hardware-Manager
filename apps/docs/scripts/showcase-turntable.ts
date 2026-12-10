// The Raze turntable for the showcase video (capture-showcase.mjs): the case model Atlas draws (the CAD file as it
// was, fed1494b, packed without loss) in Atlas's own studio lighting, on a dark floor, with titles and callouts drawn
// in HTML over it. Nothing runs on its own clock: the capture calls `window.__turntable.renderAt(shot, t)` for every
// frame, so every frame is the same on every run.
//
// `three` is imported by path because only the desktop app installs it; the studio scene resolves the same file, so
// there is one copy of three in the bundle.
import * as THREE from "../../desktop/node_modules/three";
import { createStudioLighting, loadRazeCameraMesh } from "../../desktop/src/lib/3d/studioScene";

type Callout = { at: [number, number, number]; text: string; sub?: string; from: number; side: "left" | "right" };
type Shot = {
  seconds: number;
  /** Camera azimuth (deg, 0 = in front of the lens, 90 = the RJ45 side) over the shot, eased. */
  az: [number, number];
  el: [number, number];
  radius: [number, number];
  /** Where the model sits in the frame: 0 centred, negative moves it left (for the closing shot). */
  shiftX?: number;
  /** Height the camera looks at (m): below the case's centre puts the case higher in the frame. */
  lookY?: number;
  sweep?: [number, number];
  callouts?: Callout[];
};

// Model frame (metres): x across the 60 mm side (RJ45 at +x), y across the 45 mm side, z out of the lens face. The
// group below stands the case on its long edge with the lens toward the camera at azimuth 0.
const ANCHOR = {
  lens: [0, 0, 0.0172] as [number, number, number],
  ring: [0.0102, 0, 0.0154] as [number, number, number],
  rj45: [0.0301, 0.0006, 0.0073] as [number, number, number],
  usbc: [0.016, 0.0207, 0.0062] as [number, number, number],
  imu: [0, 0, 0.005] as [number, number, number],
};

export const SHOTS: Record<string, Shot> = {
  // Version 2: every shot is a whole number of bars at 120 BPM (a bar is 2 s), and the camera keeps moving.
  open: { seconds: 8, az: [-78, 22], el: [20, 12], radius: [0.31, 0.22], sweep: [0.8, 3.8], lookY: -0.016 },
  lens: {
    seconds: 2,
    az: [-36, 2],
    el: [15, 9],
    radius: [0.2, 0.15],
    callouts: [
      { at: ANCHOR.lens, text: "Colour global-shutter camera", sub: "120 fps at 1280 × 800", from: 0.12, side: "left" },
      { at: ANCHOR.ring, text: "16 addressable LEDs", sub: "status and lamp ring", from: 0.55, side: "right" },
    ],
  },
  ports: {
    seconds: 2,
    az: [56, 110],
    el: [10, 20],
    radius: [0.2, 0.165],
    callouts: [
      { at: ANCHOR.rj45, text: "Ethernet with passive PoE", sub: "100 Mbps", from: 0.12, side: "left" },
      { at: ANCHOR.usbc, text: "2× locking USB-C · 1× USB-A", sub: "laptop, power and cameras", from: 0.55, side: "right" },
    ],
  },
  inside: {
    seconds: 2,
    az: [12, 60],
    el: [36, 26],
    radius: [0.22, 0.185],
    lookY: 0.012,
    callouts: [{ at: ANCHOR.imu, text: "9-axis IMU inside", sub: "orientation fused with vision", from: 0.15, side: "right" }],
  },
  // The speed figures fill the frame; the case turns small in the top right corner.
  race: { seconds: 12, az: [-160, -20], el: [18, 10], radius: [0.62, 0.58], shiftX: 0.78, lookY: -0.075 },
  npu: { seconds: 6, az: [20, 120], el: [12, 22], radius: [0.62, 0.58], shiftX: 0.78, lookY: -0.075 },
  close: { seconds: 8, az: [-40, 14], el: [16, 12], radius: [0.36, 0.32], shiftX: -0.42, lookY: -0.014 },
};

const W = 1920;
const H = 1080;

function ease(t: number): number {
  const u = Math.max(0, Math.min(1, t));
  return u < 0.5 ? 4 * u * u * u : 1 - Math.pow(-2 * u + 2, 3) / 2;
}
const lerp = (a: number, b: number, u: number) => a + (b - a) * u;
/** 0 before `a`, 1 after `a + d`, eased in between. */
const fadeIn = (t: number, a: number, d = 0.6) => ease((t - a) / d);

async function main() {
  const canvas = document.getElementById("gl") as HTMLCanvasElement;
  const renderer = new THREE.WebGLRenderer({ canvas, antialias: true, preserveDrawingBuffer: true, powerPreference: "high-performance" });
  renderer.setPixelRatio(1);
  renderer.setSize(W, H, false);
  const scene = new THREE.Scene();
  scene.background = new THREE.Color(0x07090e);
  scene.fog = new THREE.Fog(0x07090e, 0.35, 0.9);

  const GROUND = -0.0225;
  const studio = createStudioLighting(scene, renderer, {
    scale: 0.12,
    groundY: GROUND,
    center: [0, 0, 0],
    quality: "high",
    exposure: 0.95,
    envIntensity: 0.7,
    showGround: true,
    groundSize: 1.6,
    shadowExtent: 0.08,
    shadowMapSize: 2048,
    shadowOpacity: 0.5,
    gridOpacity: 0.1,
    maxPixelRatio: 1,
    clearColor: 0x07090e,
  });

  const raze = await loadRazeCameraMesh({ includeLensAssembly: true, edgeLines: true, diffuserColor: 0xe5484d, diffuserIntensity: 0.55 });
  const turn = new THREE.Group();
  turn.add(raze);
  scene.add(turn);

  // The light sweep: a narrow warm spot that crosses the case once.
  const sweep = new THREE.SpotLight(0xfff1ea, 0, 0.8, 0.16, 0.7, 1.2);
  sweep.position.set(-0.3, 0.12, 0.25);
  sweep.target.position.set(0, 0, 0);
  scene.add(sweep, sweep.target);

  const camera = new THREE.PerspectiveCamera(30, W / H, 0.005, 3);
  const overlay = document.getElementById("overlay") as HTMLDivElement;
  const v = new THREE.Vector3();

  function project(p: [number, number, number]): { x: number; y: number } {
    v.set(p[0], p[1], p[2]);
    raze.localToWorld(v);
    v.project(camera);
    return { x: ((v.x + 1) / 2) * W, y: ((1 - v.y) / 2) * H };
  }

  function drawCallouts(shot: Shot, t: number) {
    const parts: string[] = [];
    for (const c of shot.callouts ?? []) {
      const o = fadeIn(t, c.from, 0.5) * (1 - fadeIn(t, shot.seconds - 0.45, 0.4));
      if (o <= 0.001) continue;
      const p = project(c.at);
      const lx = c.side === "left" ? p.x - 330 : p.x + 330;
      const ly = p.y - 110;
      const grow = fadeIn(t, c.from, 0.45);
      const ex = lerp(p.x, lx, grow);
      const ey = lerp(p.y, ly, grow);
      parts.push(
        `<svg class="lead" style="opacity:${o}"><circle cx="${p.x}" cy="${p.y}" r="5"/><line x1="${p.x}" y1="${p.y}" x2="${ex}" y2="${ey}"/></svg>`,
        `<div class="callout ${c.side}" style="opacity:${o * fadeIn(t, c.from + 0.25, 0.4)};left:${lx}px;top:${ly}px"><b>${c.text}</b>${c.sub ? `<span>${c.sub}</span>` : ""}</div>`,
      );
    }
    return parts.join("");
  }

  (window as unknown as { __turntable: unknown }).__turntable = {
    shots: SHOTS,
    /** Draws shot `name` at `t` seconds; `titles` is the HTML for the titles layer (the page's own, styled there). */
    renderAt(name: string, t: number, titles: string) {
      const shot = SHOTS[name]!;
      const u = ease(t / shot.seconds);
      const az = THREE.MathUtils.degToRad(lerp(shot.az[0], shot.az[1], u));
      const el = THREE.MathUtils.degToRad(lerp(shot.el[0], shot.el[1], u));
      const r = lerp(shot.radius[0], shot.radius[1], u);
      camera.position.set(Math.sin(az) * Math.cos(el) * r, Math.sin(el) * r, Math.cos(az) * Math.cos(el) * r);
      camera.position.y += shot.lookY ?? 0;
      camera.lookAt(0, shot.lookY ?? 0, 0);
      camera.clearViewOffset();
      if (shot.shiftX) camera.setViewOffset(W, H, -shot.shiftX * W * 0.5, 0, W, H);
      camera.updateMatrixWorld();

      // The sweep passes from the left of the case to the right once, brightest as it crosses the lens.
      if (shot.sweep) {
        const k = (t - shot.sweep[0]) / (shot.sweep[1] - shot.sweep[0]);
        const on = k > 0 && k < 1 ? Math.sin(Math.PI * k) : 0;
        sweep.intensity = 6 * on * on;
        sweep.position.set(lerp(-0.32, 0.32, k), 0.14, 0.22);
      } else {
        sweep.intensity = 0;
      }
      renderer.render(scene, camera);
      overlay.innerHTML = drawCallouts(shot, t) + titles;
    },
  };
  (window as unknown as { __turntableReady: boolean }).__turntableReady = true;
}

main().catch((e) => {
  (window as unknown as { __turntableError: string }).__turntableError = String(e?.stack ?? e);
});
