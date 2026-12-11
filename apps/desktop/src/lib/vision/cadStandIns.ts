// Our board standing in each camera part of the robot's CAD (`RobotImport`, `cadCameras.ts`), for every 3D view that
// draws the team's robot (the field's robot space, the calibration's mount view): which board stands where, its
// ring's colour, the CAD parts hidden, and the mount as drawn, read back for tests. One place, so the views agree.
import { call } from "../api/client";
import { parseLook } from "../led/ledLook";
import type { CadCamera } from "./cadCameras";

/** The ring of a stand-in no board is assigned to: lit, in a neutral light. */
export const NEUTRAL_RING = "#dfe4ea";

/** A camera's place on the robot: metres forward, left and up, degrees turned, tilted and rolled (null: not known). */
export type MountPose = { x: number | null; y: number | null; z: number | null; yawDeg: number | null; pitchDeg: number | null; rollDeg: number | null };

/** A CAD camera's mount as a pose. */
export const cadPose = (cam: CadCamera): MountPose => ({
  x: cam.mount.forward,
  y: cam.mount.left,
  z: cam.mount.up,
  yawDeg: cam.mount.turn,
  pitchDeg: cam.mount.tilt,
  rollDeg: cam.mount.roll,
});

/** Whether two mounts are one: within 1 mm and 1° (a mount set from the CAD). */
export function sameMount(a: MountPose, b: MountPose): boolean {
  if (a.x === null || a.y === null || a.z === null || b.x === null || b.y === null || b.z === null) return false;
  if (Math.hypot(a.x - b.x, a.y - b.y, a.z - b.z) > 0.001) return false;
  const near = (p: number | null, q: number | null) => p !== null && q !== null && Math.abs(((p - q + 540) % 360) - 180) <= 1;
  return near(a.yawDeg, b.yawDeg) && near(a.pitchDeg, b.pitchDeg) && near(a.rollDeg, b.rollDeg);
}

/** A board's ring colour: the look of the LED state it shows (`board.led.status`, `board.led.states`); null when it
 *  answers none. */
export async function ringColourOf(board: string): Promise<string | null> {
  const [status, states] = await Promise.all([
    call<{ state?: string }>("board.led.status", { id: board }),
    call<{ name: string; look: string }[]>("board.led.states", { id: board }),
  ]);
  const look = states.find((s) => s.name === status.state)?.look;
  return look ? (parseLook(look)?.colour ?? null) : null;
}

type Node3D = { name: string; visible: boolean; userData: Record<string, unknown>; traverse: (f: (o: Node3D) => void) => void };

/** Hides each CAD camera's part in the drawn robot model (by its glTF node, or the one part of its name when the
 *  conversion named it only), or shows them all when `shown`. The names hidden, or "shown"; "" with no model. */
export function hideCadParts(model: Node3D | undefined, cams: readonly CadCamera[], shown: boolean): string {
  if (!model || model.name !== "robot-model" || cams.length === 0) return "";
  const all: Node3D[] = [];
  model.traverse((o) => all.push(o));
  const clean = (s: string) => s.replace(/\s/g, "_").replace(/[[\].:/]/g, "");
  const hidden: string[] = [];
  for (const cam of cams) {
    const byNode = cam.node === undefined ? undefined : all.find((o) => o.userData.gltfNode === cam.node);
    const named = all.filter((o) => o.name === cam.name || o.name === clean(cam.name));
    const part = byNode ?? (named.length === 1 ? named[0] : undefined);
    if (!part) continue;
    part.visible = shown;
    if (!shown) hidden.push(cam.name);
  }
  return shown ? "shown" : hidden.join(",");
}

type Vec = { x: number; y: number; z: number };

/** A drawn mount read back into the robot frame, as tests read it: `name=forward,left,up,turn,tilt,roll@ring:camera`.
 *  `look` and `top` are the drawn group's +Z and +Y in the view's frame (x forward, y up, -z left). */
export function drawnMountText(name: string, position: Vec, look: Vec, top: Vec, ring: string, camera: string): string {
  const d = [look.x, -look.z, look.y] as const;
  const u = [top.x, -top.z, top.y] as const;
  const flat = Math.hypot(d[0], d[1]);
  // The up a camera with no roll has: the robot's up, square to where it looks.
  const level = [-d[0] * d[2], -d[1] * d[2], 1 - d[2] * d[2]];
  const ln = Math.hypot(...level) || 1;
  const l0 = level.map((v) => v / ln) as [number, number, number];
  const cross = [l0[1] * u[2] - l0[2] * u[1], l0[2] * u[0] - l0[0] * u[2], l0[0] * u[1] - l0[1] * u[0]] as const;
  const rollRad = Math.atan2(cross[0] * d[0] + cross[1] * d[1] + cross[2] * d[2], l0[0] * u[0] + l0[1] * u[1] + l0[2] * u[2]);
  const r2d = (r: number) => ((r * 180) / Math.PI).toFixed(2);
  const m = (v: number) => v.toFixed(4);
  return (
    `${name}=${m(position.x)},${m(-position.z)},${m(position.y)},` +
    `${r2d(Math.atan2(d[1], d[0]))},${r2d(Math.atan2(d[2], flat))},${r2d(rollRad)}@${ring}:${camera}`
  );
}

/** Places a group at a mount in the 3D views' robot frame (x forward, y up, -z left; the lens along local +Z). */
export function placeMount(
  group: { position: { set: (x: number, y: number, z: number) => void }; rotation: { order: string; x: number; y: number; z: number } },
  pose: { x: number; y: number; z: number; yawDeg: number; pitchDeg: number; rollDeg: number },
): void {
  group.position.set(pose.x, pose.z, -pose.y);
  group.rotation.order = "YXZ";
  group.rotation.y = ((pose.yawDeg + 90) * Math.PI) / 180;
  group.rotation.x = (-pose.pitchDeg * Math.PI) / 180;
  group.rotation.z = (pose.rollDeg * Math.PI) / 180;
}
