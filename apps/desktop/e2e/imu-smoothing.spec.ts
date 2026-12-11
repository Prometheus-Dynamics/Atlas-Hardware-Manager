// The IMU view's drawn pose (src/lib/board/attitude.ts `settle`, used by ImuViewer.svelte): sensor noise at rest
// must not shake the drawing, and a real turn must still be followed. Only the drawing is smoothed; no reading is.
import { expect, test } from "@playwright/test";
import { DRAW_DEADBAND_RAD, DRAW_TAU_S, angleBetween, fromEulerDeg, multiply, settle, type Quat } from "../src/lib/board/attitude";

const DEG = 180 / Math.PI;
/** A deterministic uniform random number in [0, 1) (mulberry32), so the noise is the same on every run. */
function random(seed: number): () => number {
  return () => {
    seed = (seed + 0x6d2b79f5) | 0;
    let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

const FPS = 60;
const DT = 1 / FPS;
const SAMPLE_EVERY = 2; // frames: a 30 Hz source, drawn at 60 fps
const alpha = 1 - Math.exp(-DT / DRAW_TAU_S);
const REST: Quat = fromEulerDeg(0, 0, 0);

test("at-rest sensor noise moves the drawn pose by less than half a degree, and little in total", () => {
  // Noise of up to 0.4 degrees on each axis at every sample: the raw stream moves about 155 degrees in 10 s.
  const noise = random(7);
  const jitter = () => (noise() * 2 - 1) * 0.4;
  let goal: Quat = REST;
  let shown: Quat = REST;
  let drawnPath = 0;
  let worst = 0;
  let prev = shown;
  for (let frame = 0; frame < 10 * FPS; frame++) {
    if (frame % SAMPLE_EVERY === 0) goal = multiply(REST, fromEulerDeg(jitter(), jitter(), jitter()));
    shown = settle(shown, goal, alpha, DRAW_DEADBAND_RAD);
    drawnPath += angleBetween(prev, shown) * DEG;
    prev = shown;
    worst = Math.max(worst, angleBetween(REST, shown) * DEG);
  }
  // Old drawing (every sample followed at once, no dead-band): 142 degrees of path, worst 0.6 degrees.
  // New: about 1.4 degrees of path over 10 s, worst about 0.1 degrees. Bounds: total path under 5 degrees, and
  // no drift beyond the dead-band (0.5 degrees).
  expect(drawnPath).toBeLessThan(5);
  expect(worst).toBeLessThan(0.5);
});

test("a real 90 degree turn is followed within 2 degrees after a quarter second", () => {
  const turn: Quat = fromEulerDeg(0, 0, 90);
  let goal: Quat = REST;
  let shown: Quat = REST;
  let frameAt250ms = -1;
  for (let frame = 0; frame < 60; frame++) {
    if (frame % SAMPLE_EVERY === 0) goal = turn;
    shown = settle(shown, goal, alpha, DRAW_DEADBAND_RAD);
    if (frame === 14) frameAt250ms = angleBetween(shown, turn) * DEG;
  }
  // Measured: 0.85 degrees left after 0.25 s (about 5.5 time constants). Bound: 2 degrees.
  expect(frameAt250ms).toBeLessThan(2);
  // Settles inside the dead-band (it holds still there, so it can rest at the band's edge).
  expect(angleBetween(shown, turn)).toBeLessThanOrEqual(DRAW_DEADBAND_RAD + 1e-6);
});
