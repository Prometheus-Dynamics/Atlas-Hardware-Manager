// The cameras a robot CAD has (the `cameras.json` a conversion writes beside the robot's model, robot_model.rs), as
// mounts in the robot's words (calibrationMath.Mount: forward, left, up in metres; turn, tilt, roll in degrees).
//
// Each entry names its place (`position_robot_m`, robot frame: x forward, y left, z up) and which way it looks
// (`facing_robot`: an axis such as "+x" or "-y", or an outward vector "normalised [a, b, c]"), and may say it is
// mounted upside down (`mounting` saying "inverted"). An entry with a `mount` of Atlas's own is taken as it is.
import type { Mount } from "./calibrationMath";

/** A camera of the CAD: its name (the CAD part's), its mount, and the CAD node of its part when the import picked one
 *  (an index into the model's nodes). */
export type CadCamera = { name: string; mount: Mount; node?: number };

const AXES: Record<string, [number, number, number]> = {
  "+x": [1, 0, 0],
  "-x": [-1, 0, 0],
  "+y": [0, 1, 0],
  "-y": [0, -1, 0],
  "+z": [0, 0, 1],
  "-z": [0, 0, -1],
};

/** Which way a camera looks, as a unit vector in the robot frame, from the words a conversion gives it. */
export function facingOf(text: string): [number, number, number] | null {
  const vector = /normali[sz]ed\s*\[\s*(-?[\d.]+)\s*,\s*(-?[\d.]+)\s*,\s*(-?[\d.]+)\s*\]/i.exec(text);
  let v: [number, number, number] | null = vector ? [Number(vector[1]), Number(vector[2]), Number(vector[3])] : null;
  if (!v) {
    const axis = /^\s*([+-])\s*([xyz])\b/i.exec(text);
    v = axis ? AXES[`${axis[1]}${axis[2]!.toLowerCase()}`]! : null;
  }
  if (!v) return null;
  const n = Math.hypot(...v);
  return n > 1e-9 ? [v[0] / n, v[1] / n, v[2] / n] : null;
}

const deg = (r: number) => (r * 180) / Math.PI;
// Rounded to a tenth of a millimetre or degree; never -0 (shown as "0").
const tidy = (v: number) => Math.round(v * 1e4) / 1e4 + 0;

/** The mount of a camera at `at` (metres) looking along `facing` (unit, robot frame); upside down when `inverted`. */
export function mountFacing(at: readonly number[], facing: readonly number[], inverted = false): Mount {
  const [x, y, z] = facing as [number, number, number];
  return {
    forward: tidy(at[0]!),
    left: tidy(at[1]!),
    up: tidy(at[2]!),
    turn: tidy(deg(Math.atan2(y, x))),
    tilt: tidy(deg(Math.atan2(z, Math.hypot(x, y)))),
    roll: inverted ? 180 : 0,
  };
}

const isMount = (m: unknown): m is Mount =>
  !!m &&
  typeof m === "object" &&
  ["forward", "left", "up", "turn", "tilt", "roll"].every((k) => Number.isFinite((m as Record<string, unknown>)[k]));

/** The cameras of a `cameras.json`; entries without a place or a facing are left out. */
export function parseCadCameras(raw: unknown): CadCamera[] {
  const list = (raw as { cameras?: unknown } | null)?.cameras;
  if (!Array.isArray(list)) return [];
  const out: CadCamera[] = [];
  for (const entry of list as Record<string, unknown>[]) {
    if (!entry || typeof entry !== "object") continue;
    const name = typeof entry.name === "string" && entry.name.trim() ? entry.name.trim() : `Camera ${out.length + 1}`;
    const node = Number.isInteger(entry.node) && (entry.node as number) >= 0 ? { node: entry.node as number } : {};
    if (isMount(entry.mount)) {
      out.push({ name, mount: { ...entry.mount }, ...node });
      continue;
    }
    const at = entry.position_robot_m;
    if (!Array.isArray(at) || at.length < 3 || !at.slice(0, 3).every((v) => Number.isFinite(v))) continue;
    const facing = typeof entry.facing_robot === "string" ? facingOf(entry.facing_robot) : null;
    if (!facing) continue;
    const inverted = typeof entry.mounting === "string" && /invert|upside/i.test(entry.mounting);
    out.push({ name, mount: mountFacing(at as number[], facing, inverted), ...node });
  }
  return out;
}
