// A CAD robot placed in the robot's frame: which of the model's own axes is up and which is forward (a CAD file
// stores neither), the floor under its lowest point and its footprint's centre over the origin. The robot's frame
// is x forward, y left, z up; a robot model stores it as glTF does (x forward, y up, -z left), see robot_model.rs.
// And a camera part's first mount: its box's centre, looking out of its thinnest side (a camera case is thinnest
// along its lens), away from the robot's middle. The person confirms or changes both.

import { mountFacing } from "./cadCameras";
import type { Mount } from "./calibrationMath";

export type Axis = "+x" | "-x" | "+y" | "-y" | "+z" | "-z";
export const AXES: Axis[] = ["+x", "-x", "+y", "-y", "+z", "-z"];
export type Vec3 = [number, number, number];
export type Box = { min: Vec3; max: Vec3 };

export function axisVec(a: Axis): Vec3 {
  const v: Vec3 = [0, 0, 0];
  v["xyz".indexOf(a[1]!)] = a[0] === "-" ? -1 : 1;
  return v;
}

/** The four axes square to `up`, any of which can be forward. */
export function perpendicular(up: Axis): Axis[] {
  return AXES.filter((a) => a[1] !== up[1]);
}

/** The first guess: +Y up (most CAD tools draw Y up), +X forward. */
export const GUESS: { up: Axis; forward: Axis } = { up: "+y", forward: "+x" };

const dot = (a: Vec3, b: Vec3) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const cross = (a: Vec3, b: Vec3): Vec3 => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];

/** A box's reach along an axis direction: [least, most]. */
function along(box: Box, a: Vec3): [number, number] {
  const i = a.findIndex((v) => v !== 0);
  const s = a[i]!;
  return s > 0 ? [box.min[i]!, box.max[i]!] : [-box.max[i]!, -box.min[i]!];
}

export type Frame = { up: Axis; forward: Axis; box: Box };

/** The robot frame's three directions in the model's axes (left = up x forward). */
function directions(f: Frame) {
  const F = axisVec(f.forward);
  const U = axisVec(f.up);
  const L = cross(U, F);
  const [f0, f1] = along(f.box, F);
  const [l0, l1] = along(f.box, L);
  const [floor] = along(f.box, U);
  return { F, U, L, fc: (f0 + f1) / 2, lc: (l0 + l1) / 2, floor };
}

/** A model point in the robot's frame: [forward, left, up], metres. */
export function toRobot(p: Vec3, f: Frame): Vec3 {
  const d = directions(f);
  return [dot(d.F, p) - d.fc, dot(d.L, p) - d.lc, dot(d.U, p) - d.floor];
}

/** A model direction in the robot's frame. */
export function dirToRobot(v: Vec3, f: Frame): Vec3 {
  const d = directions(f);
  return [dot(d.F, v), dot(d.L, v), dot(d.U, v)];
}

/** The column-major matrix placing the model in a robot model's glTF frame (x forward, y up, -z left). */
export function frameMatrix(f: Frame): number[] {
  const { F, U, L, fc, lc, floor } = directions(f);
  return [F[0], U[0], -L[0], 0, F[1], U[1], -L[1], 0, F[2], U[2], -L[2], 0, -fc, -floor, lc, 1];
}

/** A camera part's first mount in the robot's frame, from its box (model axes). */
export function mountFromPart(part: Box, f: Frame): Mount {
  const centre: Vec3 = [0, 1, 2].map((k) => (part.min[k]! + part.max[k]!) / 2) as Vec3;
  const size = [0, 1, 2].map((k) => part.max[k]! - part.min[k]!);
  const thin = size.indexOf(Math.min(...size));
  const middle = [0, 1, 2].map((k) => (f.box.min[k]! + f.box.max[k]!) / 2);
  const out: Vec3 = [0, 0, 0];
  out[thin] = centre[thin]! >= middle[thin]! ? 1 : -1;
  return mountFacing(toRobot(centre, f), dirToRobot(out, f));
}

/** A picked face's mount: at the point picked, looking out along the face. */
export function mountFromFace(point: Vec3, normal: Vec3, f: Frame): Mount {
  return mountFacing(toRobot(point, f), dirToRobot(normal, f));
}

/** A mount looking the other way (a part picked from its back, or a camera turned round). */
export function flipped(m: Mount): Mount {
  const turn = m.turn + 180;
  return { ...m, turn: turn > 180 ? turn - 360 : turn, tilt: -m.tilt + 0 };
}

export type CadPart = Box & { node: number; name: string; parent: number | null; camera: boolean };

/** A camera case's size by its box (metres, sorted): from a small module up to a large smart camera. */
const CAMERA_SIZE = { least: 0.015, most: 0.15 };
/** A part named for a camera but longer than this is what holds one (a rod, a rail), not the camera. */
const NAMED_MOST = 0.3;
/** At most this many parts offered by their size alone. */
const SIZED_MOST = 12;

/** The words that name a camera's own case (a camera a team mounts), as a word's start. */
const CASE_WORDS = ["helios", "raze", "limelight", "photon"] as const;

/** Whether a word of `name` starts with one of `words`: at the start, after a non-letter, or at a capital after a
 *  small letter ("Revision" does not start a word with "vision"; "FrontHelios" does with "helios"). */
export function startsWord(name: string, words: readonly string[]): boolean {
  const lower = name.toLowerCase();
  for (let i = 0; i < name.length; i++) {
    const prev = name[i - 1] ?? "";
    const start = i === 0 || !/[a-z0-9]/i.test(prev) || (/[A-Z]/.test(name[i]!) && /[a-z]/.test(prev));
    if (start && words.some((w) => lower.startsWith(w, i))) return true;
  }
  return false;
}

/** Why a part is offered as a camera: a camera's own case (used at once), named for a camera, or sized like one. */
export type CameraOffer = { part: CadPart; why: "case" | "name" | "size" };

/** The parts a person is offered as cameras, each said why: camera cases first (the highest of a case's branch),
 *  then other parts named for a camera (the highest of a named branch); only when there are none, the first parts
 *  sized like a camera case (the highest of a sized branch). */
export function cameraParts(parts: CadPart[]): CameraOffer[] {
  const byNode = new Map(parts.map((p) => [p.node, p]));
  const longest = (p: CadPart) => Math.max(...[0, 1, 2].map((k) => p.max[k]! - p.min[k]!));
  const isCase = (p: CadPart) => startsWord(p.name, CASE_WORDS) && longest(p) <= NAMED_MOST;
  const above = (p: CadPart, test: (q: CadPart) => boolean) => {
    for (let at = p.parent; at !== null; ) {
      const q = byNode.get(at);
      if (!q) return false;
      if (test(q)) return true;
      at = q.parent;
    }
    return false;
  };
  const cases = parts.filter((p) => isCase(p) && !above(p, isCase));
  const inCase = (p: CadPart) => isCase(p) || above(p, isCase);
  const namedHere = (p: CadPart) => p.camera && longest(p) <= NAMED_MOST && !inCase(p);
  const parentOf = (p: CadPart) => (p.parent === null ? undefined : byNode.get(p.parent));
  const named = parts.filter((p) => {
    const parent = parentOf(p);
    return namedHere(p) && !(parent && namedHere(parent));
  });
  // A case is a box: not a rod or a plate (its smallest side at least a quarter of its largest). Only when no part
  // is named for a camera: a robot has a hundred camera-sized parts (wheels, motors, hubs), so then they are noise.
  const boxLike = (p: CadPart) => {
    const s = [0, 1, 2].map((k) => p.max[k]! - p.min[k]!).sort((a, b) => a - b);
    return s[0]! >= CAMERA_SIZE.least && s[2]! <= CAMERA_SIZE.most && s[0]! >= s[2]! / 4 && !p.name.startsWith("=>");
  };
  const sized =
    cases.length + named.length > 0
      ? []
      : parts.filter((p) => !p.camera && boxLike(p) && !above(p, boxLike)).slice(0, SIZED_MOST);
  return [
    ...cases.map((part) => ({ part, why: "case" as const })),
    ...named.map((part) => ({ part, why: "name" as const })),
    ...sized.map((part) => ({ part, why: "size" as const })),
  ];
}
