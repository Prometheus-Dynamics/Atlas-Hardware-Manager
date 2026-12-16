// Pure 3D localization & pose-transform math shared by Field3DWorkspace and unit tests.
// Coordinate frames:
// - WPILib robot / field frame: +X forward, +Y left, +Z up (intrinsic ZYX roll-pitch-yaw).
// - Camera optical frame: +X right, +Y down, +Z forward.
// - Eidos AprilTag local frame (`quat` = q_cam_opt_from_eidos_tag): +X right, +Y down, +Z into tag.
// - WPILib AprilTag local frame (FRC tag map & 3D mesh): +X front normal out of tag, +Y left, +Z up.

import { camerasMatch } from "./cameraMatch";
import { tagCamera } from "./cameraResults";

export type TagFamily = "36h11" | "16h5" | "25h9" | "36h10" | "aruco_4x4" | "aruco_5x5" | "aruco_6x6";
export type TagKey = string; // `${TagFamily}:${number}`
export type Quat = [number, number, number, number]; // [W, X, Y, Z]
export type Vec3 = [number, number, number];

export type MapTag = {
  id: number;
  family: TagFamily;
  x: number;
  y: number;
  z: number;
  roll: number;
  pitch: number;
  yaw: number;
};

export type SolverRigCam = {
  id: string;
  styxId: string;
  label: string;
  colorHex: string;
  colorInt: number;
  // Mount in the robot frame. All of these are null when no mount is known (not reported by the board and not saved).
  x: number | null;
  y: number | null;
  z: number | null;
  yawDeg: number | null;
  pitchDeg: number | null;
  rollDeg: number | null;
  mountQuat: Quat | null;
};

export type MountedRigCam = SolverRigCam & {
  x: number;
  y: number;
  z: number;
  yawDeg: number;
  pitchDeg: number;
  rollDeg: number;
  mountQuat: Quat;
};

/** The camera as a mounted one, or null when its mount is unknown. */
export function asMountedRigCam(c: SolverRigCam | null): MountedRigCam | null {
  if (
    !c ||
    c.mountQuat === null ||
    c.x === null ||
    c.y === null ||
    c.z === null ||
    c.yawDeg === null ||
    c.pitchDeg === null ||
    c.rollDeg === null
  ) {
    return null;
  }
  return c as MountedRigCam;
}

export type SolvedDetectionRow = {
  tagKey: TagKey;
  tagId: number;
  family: TagFamily;
  camId: string;
  camLabel: string;
  camColor: string;
  camColorInt: number;
  // Distance is measured from the camera, so it needs no mount. Positions and angles use the saved mount when known,
  // or `DEFAULT_FRONT_MOUNT` when unmounted (`usingDefaultMount: true`) so Robot/Tag/Camera POV stay live.
  distM: number | null;
  x: number | null;
  y: number | null;
  z: number | null;
  robotX: number | null;
  robotY: number | null;
  robotZ: number | null;
  robotQuat: Quat | null;
  tagToRobotPos: Vec3 | null;
  tagToRobotQuat: Quat | null;
  yawDeg: number | null;
  pitchDeg: number | null;
  usingDefaultMount?: boolean;
};

export type SolvedSample = {
  hasPose: boolean;
  // Kept from the previous sample when there is no pose; read only while hasPose is true.
  x: number;
  y: number;
  // null when the pose has no heading (no board yaw and no tag to solve it from).
  headingDeg: number | null;
  poseSource: string | null;
  poseImuFused: boolean | null;
  poseInlierTags: number | null;
  poseRmsPx: number | null;
  /** Why the board refused a pose (`why`, `refused`, or `"ambiguous"`), or null. */
  poseRefusedReason: string | null;
  /** True when Eidos ruled out the mirror solve (`mirror === "disambiguated"`). */
  poseDisambiguated: boolean;
  /** While Eidos calls the pose ambiguous (`status` "ambiguous" with its `alternative`): both solves, the chosen one
   *  and its mirror, on the field. Neither is trusted, so neither places the robot; empty otherwise. */
  ambiguous: FieldPlace[];
  detections: SolvedDetectionRow[];
};

/** A place on the field: metres, and the heading in degrees (null without one). */
export type FieldPlace = { x: number; y: number; headingDeg: number | null };

/** A pose object's place on the field (`translation`, `quat` [w, x, y, z] or a yaw field); null without a place. */
function fieldPlace(pose: unknown): FieldPlace | null {
  if (!pose || typeof pose !== "object") return null;
  const p = pose as Record<string, unknown>;
  const tr = extractVec3(p.translation ?? p);
  if (!tr) return null;
  const rq = extractQuat(p.quat ?? p.rotation ?? p);
  const yawField = Number(p.yaw_deg ?? p.heading_deg ?? p.yaw);
  const headingDeg = rq ? wpiQuatToRpyDeg(rq[0], rq[1], rq[2], rq[3]).yaw : Number.isFinite(yawField) ? yawField : null;
  return { x: tr[0], y: tr[1], headingDeg };
}

const FIELD_L = 16.541;
const FIELD_W = 8.069;

const round1 = (v: number) => Math.round(v * 10) / 10;
const round2 = (v: number) => Math.round(v * 100) / 100;
const normDeg = (deg: number) => {
  let d = ((deg + 180) % 360 + 360) % 360 - 180;
  if (Math.abs(d) < 0.05) d = 0;
  return round1(d);
};

// Optical camera frame (+X right, +Y down, +Z forward) -> WPILib robot frame (+X fwd, +Y left, +Z up).
export const OPTICAL_TO_ROBOT_Q: Quat = [0.5, -0.5, 0.5, -0.5];

/** Default forward-facing camera mount used for Robot / Tag / Camera POV local visualization when no mount is saved yet. */
export const DEFAULT_FRONT_MOUNT = {
  x: 0,
  y: 0,
  z: 0.35,
  mountQuat: OPTICAL_TO_ROBOT_Q,
} as const;

/** Grace window (ms) to hold the last valid direct Tag Space pose across brief detection dropouts so the robot never flickers. */
export const TAG_SPACE_HOLD_MS = 600;

export type TagSpaceHold = { det: SolvedDetectionRow; atMs: number };

/** Resolves the active direct Tag Space detection with a `TAG_SPACE_HOLD_MS` grace hold across momentary dropouts. */
export function resolveTagSpaceFocus(
  detections: SolvedDetectionRow[],
  focusedTagKey: TagKey,
  isolatedCamId: string | null,
  prevHold: TagSpaceHold | null,
  nowMs: number,
  holdMs = TAG_SPACE_HOLD_MS,
): { active: SolvedDetectionRow | null; hold: TagSpaceHold | null; holding: boolean } {
  const matchesCam = (d: SolvedDetectionRow) => isolatedCamId === null || isolatedCamId === d.camId;
  const live =
    detections.find((d) => d.tagKey === focusedTagKey && d.tagToRobotPos !== null && d.tagToRobotQuat !== null && matchesCam(d)) ??
    detections.find((d) => d.tagToRobotPos !== null && d.tagToRobotQuat !== null && matchesCam(d)) ??
    null;
  if (live) {
    return { active: live, hold: { det: live, atMs: nowMs }, holding: false };
  }
  if (prevHold && nowMs - prevHold.atMs <= holdMs && matchesCam(prevHold.det)) {
    return { active: prevHold.det, hold: prevHold, holding: true };
  }
  return { active: null, hold: null, holding: false };
}

/** Exact pinhole vertical FOV in degrees from calibrated focal length `fy` and image height `height` (px). */
export function vfovDegFromIntrinsics(fy: number, height: number): number | null {
  if (!Number.isFinite(fy) || !Number.isFinite(height) || fy <= 0 || height <= 0) return null;
  return (2 * Math.atan(height / (2 * fy)) * 180) / Math.PI;
}

/**
 * Builds the exact 16-element row-major Three.js `Matrix4.set(...)` OpenGL pinhole projection matrix directly from
 * calibrated camera intrinsics `(fx, fy, cx, cy, width, height)` including off-center principal point `(cx, cy)`.
 *
 * Camera optical frame (`+X right, +Y down, +Z forward`) maps into Three.js camera local space as
 * `x_gl = X_c, y_gl = -Y_c, z_gl = -Z_c`. When `viewportAspect` matches `width / height` (such as 3D Overlay matched
 * to `computeOverlayVideoRect`), any 3D point `(X_c, Y_c, Z_c)` projects to exact pixel `(fx*X_c/Z_c + cx, fy*Y_c/Z_c + cy)`.
 * When `viewportAspect` differs (3D Only), vertical FOV matches `fy / height` and horizontal scales without stretching.
 */
export function buildPinholeProjectionElements(
  fx: number,
  fy: number,
  cx: number,
  cy: number,
  width: number,
  height: number,
  near: number,
  far: number,
  viewportAspect?: number,
): [
  number, number, number, number,
  number, number, number, number,
  number, number, number, number,
  number, number, number, number,
] | null {
  if (
    !Number.isFinite(fx) ||
    !Number.isFinite(fy) ||
    !Number.isFinite(cx) ||
    !Number.isFinite(cy) ||
    !Number.isFinite(width) ||
    !Number.isFinite(height) ||
    !Number.isFinite(near) ||
    !Number.isFinite(far) ||
    fx <= 0 ||
    fy <= 0 ||
    width <= 0 ||
    height <= 0 ||
    near <= 0 ||
    far <= near
  ) {
    return null;
  }
  const imgAspect = width / height;
  const aspectScale =
    viewportAspect !== undefined && Number.isFinite(viewportAspect) && viewportAspect > 0
      ? imgAspect / viewportAspect
      : 1;
  const m11 = ((2 * fx) / width) * aspectScale;
  const m13 = (1 - (2 * cx) / width) * aspectScale;
  const m22 = (2 * fy) / height;
  const m23 = (2 * cy) / height - 1;
  const nf = far - near;
  const m33 = -(far + near) / nf;
  const m34 = -(2 * far * near) / nf;
  return [
    m11, 0, m13, 0,
    0, m22, m23, 0,
    0, 0, m33, m34,
    0, 0, -1, 0,
  ];
}

/**
 * Appends a robot trajectory sample with outlier-jump protection:
 * - Skips sub-threshold jitter (`< minStepM`, default 0.03 m).
 * - Resets the trail on large jumps (`> maxJumpM`, default 2.0 m) so initial acquisition or re-anchors
 *   never draw a diagonal spike across the field.
 */
export function stepRobotTrail(
  trail: [number, number, number][],
  wx: number,
  wy: number,
  wz: number,
  maxPoints: number,
  minStepM = 0.03,
  maxJumpM = 2.0,
): "skip" | "reset" | "append" {
  if (!Number.isFinite(wx) || !Number.isFinite(wy) || !Number.isFinite(wz)) return "skip";
  let action: "reset" | "append" = "append";
  if (trail.length > 0) {
    const prev = trail[trail.length - 1]!;
    const dist = Math.hypot(wx - prev[0], wy - prev[1]);
    if (dist < minStepM) return "skip";
    if (dist > maxJumpM) {
      trail.length = 0;
      action = "reset";
    }
  }
  trail.push([wx, wy, wz]);
  if (trail.length > maxPoints) trail.shift();
  return action;
}

/** Exact centered `object-fit: contain` rectangle of a `videoW × videoH` frame inside a `boxW × boxH` container. */
export function computeOverlayVideoRect(
  boxW: number,
  boxH: number,
  videoW: number,
  videoH: number,
): { left: number; top: number; width: number; height: number } {
  if (!Number.isFinite(boxW) || !Number.isFinite(boxH) || boxW <= 0 || boxH <= 0) {
    return { left: 0, top: 0, width: 0, height: 0 };
  }
  if (!Number.isFinite(videoW) || !Number.isFinite(videoH) || videoW <= 0 || videoH <= 0) {
    return { left: 0, top: 0, width: boxW, height: boxH };
  }
  const boxAspect = boxW / boxH;
  const videoAspect = videoW / videoH;
  if (boxAspect > videoAspect) {
    const height = boxH;
    const width = boxH * videoAspect;
    return { left: (boxW - width) * 0.5, top: 0, width, height };
  }
  const width = boxW;
  const height = boxW / videoAspect;
  return { left: 0, top: (boxH - height) * 0.5, width, height };
}

// Converts WPILib tag axes (+X front normal out, +Y left, +Z up) into Eidos/OpenCV tag axes
// (+X right, +Y down, +Z into tag): col0=(0,0,-1), col1=(1,0,0), col2=(0,-1,0), det=+1.
export const EIDOS_TAG_FROM_WPI_TAG_Q: Quat = [0.5, 0.5, 0.5, -0.5];

/**
 * In Tag Space the focused tag sits strictly fixed at (0, 0, 0) and the studio ground reference grid
 * MUST remain strictly stationary at Y = 0 regardless of the robot's vertical offset (`tagToRobotPos.z`).
 * Never chase `robot.position.y`, or the stationary tag appears to bob up and down.
 */
export function tagSpaceGroundY(_robotY: number): number {
  return 0;
}

/**
 * Converts a Three.js camera-mount quaternion (where local +Z points along optical forward,
 * +Y is camera up, -X is camera right, and Three.js world is (+X fwd, +Y up, -Z left))
 * into WPILib `rig_from_camera` optical quaternion `{ w, x, y, z }` matching `mountTransform`.
 */
export function transformFromThreeMountQuat(q: {
  w: number;
  x: number;
  y: number;
  z: number;
}): { w: number; x: number; y: number; z: number } {
  const S = Math.SQRT1_2;
  const tw = q.w;
  const tx = q.x;
  const ty = -q.z;
  const tz = q.y;
  // q_wpi = three_to_wpi(q) * [0, 0, S, -S]
  const w = (-ty + tz) * S;
  const x = (-ty - tz) * S;
  const y = (tw + tx) * S;
  const z = (-tw + tx) * S;
  const n = Math.hypot(w, x, y, z) || 1;
  return w < 0 ? { w: -w / n, x: -x / n, y: -y / n, z: -z / n } : { w: w / n, x: x / n, y: y / n, z: z / n };
}

export function makeTagKey(family: TagFamily, id: number): TagKey {
  return `${family}:${id}`;
}

export function normalizeTagFamily(raw: unknown): TagFamily {
  if (typeof raw !== "string") return "36h11";
  const s = raw
    .trim()
    .toLowerCase()
    .replace(/^(?:apriltag|tag)[_\s-]*/i, "")
    .replace(/[\s-]+/g, "_");
  if (s === "36h11") return "36h11";
  if (s === "16h5") return "16h5";
  if (s === "25h9") return "25h9";
  if (s === "36h10") return "36h10";
  if (s === "aruco_4x4" || s === "aruco4x4" || s === "4x4") return "aruco_4x4";
  if (s === "aruco_5x5" || s === "aruco5x5" || s === "5x5") return "aruco_5x5";
  if (s === "aruco_6x6" || s === "aruco6x6" || s === "6x6") return "aruco_6x6";
  return "36h11";
}

export function rpyDegToWpiQuat(rollDeg: number, pitchDeg: number, yawDeg: number): { W: number; X: number; Y: number; Z: number } {
  const hr = ((rollDeg * Math.PI) / 180) * 0.5;
  const hp = ((pitchDeg * Math.PI) / 180) * 0.5;
  const hy = ((yawDeg * Math.PI) / 180) * 0.5;
  const cr = Math.cos(hr);
  const sr = Math.sin(hr);
  const cp = Math.cos(hp);
  const sp = Math.sin(hp);
  const cy = Math.cos(hy);
  const sy = Math.sin(hy);
  return {
    W: cr * cp * cy + sr * sp * sy,
    X: sr * cp * cy - cr * sp * sy,
    Y: cr * sp * cy + sr * cp * sy,
    Z: cr * cp * sy - sr * sp * cy,
  };
}

export function wpiQuatToRpyDeg(W: number, X: number, Y: number, Z: number): { roll: number; pitch: number; yaw: number } {
  const norm = Math.hypot(W, X, Y, Z) || 1;
  const w = W / norm;
  const x = X / norm;
  const y = Y / norm;
  const z = Z / norm;
  const sinrCosp = 2 * (w * x + y * z);
  const cosrCosp = 1 - 2 * (x * x + y * y);
  const roll = (Math.atan2(sinrCosp, cosrCosp) * 180) / Math.PI;
  const sinp = 2 * (w * y - z * x);
  const pitch = (Math.abs(sinp) >= 1 ? Math.sign(sinp) * (Math.PI / 2) : Math.asin(sinp)) * (180 / Math.PI);
  const sinyCosp = 2 * (w * z + x * y);
  const cosyCosp = 1 - 2 * (y * y + z * z);
  const yaw = (Math.atan2(sinyCosp, cosyCosp) * 180) / Math.PI;
  return { roll: normDeg(roll), pitch: normDeg(pitch), yaw: normDeg(yaw) };
}

export function rotateVecByQuat(q: Quat, vx: number, vy: number, vz: number): Vec3 {
  const [w, x, y, z] = q;
  const tx = 2 * (y * vz - z * vy);
  const ty = 2 * (z * vx - x * vz);
  const tz = 2 * (x * vy - y * vx);
  return [
    vx + w * tx + (y * tz - z * ty),
    vy + w * ty + (z * tx - x * tz),
    vz + w * tz + (x * ty - y * tx),
  ];
}

export function quatMul(a: Quat, b: Quat): Quat {
  return [
    a[0] * b[0] - a[1] * b[1] - a[2] * b[2] - a[3] * b[3],
    a[0] * b[1] + a[1] * b[0] + a[2] * b[3] - a[3] * b[2],
    a[0] * b[2] - a[1] * b[3] + a[2] * b[0] + a[3] * b[1],
    a[0] * b[3] + a[1] * b[2] - a[2] * b[1] + a[3] * b[0],
  ];
}

export function quatConj(q: Quat): Quat {
  return [q[0], -q[1], -q[2], -q[3]];
}

export function extractQuat(rot: unknown): Quat | null {
  if (!rot || typeof rot !== "object") return null;
  if (Array.isArray(rot) && rot.length >= 4) {
    const w = Number(rot[0]), x = Number(rot[1]), y = Number(rot[2]), z = Number(rot[3]);
    const n = Math.hypot(w, x, y, z);
    return Number.isFinite(n) && n > 1e-6 ? [w / n, x / n, y / n, z / n] : null;
  }
  const r = rot as Record<string, unknown>;
  const qObj = (r.quaternion && typeof r.quaternion === "object" ? r.quaternion : r) as Record<string, unknown>;
  const w = Number(qObj.W ?? qObj.w);
  const x = Number(qObj.X ?? qObj.x);
  const y = Number(qObj.Y ?? qObj.y);
  const z = Number(qObj.Z ?? qObj.z);
  const n = Math.hypot(w, x, y, z);
  return Number.isFinite(n) && n > 1e-6 ? [w / n, x / n, y / n, z / n] : null;
}

/** Extracts an Eidos wire `[x, y, z, w]` array into canonical `[w, x, y, z]`. */
export function extractQuatXyzw(rot: unknown): Quat | null {
  if (!Array.isArray(rot) || rot.length < 4) return null;
  const x = Number(rot[0]), y = Number(rot[1]), z = Number(rot[2]), w = Number(rot[3]);
  const n = Math.hypot(w, x, y, z);
  return Number.isFinite(n) && n > 1e-6 ? [w / n, x / n, y / n, z / n] : null;
}

export function extractVec3(v: unknown): Vec3 | null {
  if (!v || typeof v !== "object") return null;
  if (Array.isArray(v) && v.length >= 3) {
    const x = Number(v[0]), y = Number(v[1]), z = Number(v[2]);
    return Number.isFinite(x) && Number.isFinite(y) && Number.isFinite(z) ? [x, y, z] : null;
  }
  const o = v as Record<string, unknown>;
  const x = Number(o.x), y = Number(o.y), z = Number(o.z);
  return Number.isFinite(x) && Number.isFinite(y) && Number.isFinite(z) ? [x, y, z] : null;
}

export function matchRigCamera(camName: string, rigCams: SolverRigCam[]): SolverRigCam | null {
  if (!camName) return null;
  const base = camName.replace(/\.(isp\d+|preview|main|sub)$/i, "");
  return (
    rigCams.find(
      (c) =>
        c.id === camName ||
        c.styxId === camName ||
        c.label === camName ||
        c.id === base ||
        c.styxId === base ||
        camName.startsWith(`${c.styxId}.`) ||
        c.styxId.startsWith(`${base}.`),
    ) ??
    // A board names a result's camera by its frame socket (`lemnos_cam0-sensor-<hash>.isp1`), not by the id Styx lists
    // it under (`lemnos:cam0-sensor`). Another board's camera, linked to the same robot (`rig:`), is not it.
    rigCams.find((c) => !c.id.startsWith("rig:") && camerasMatch(camName, c.styxId || c.id)) ??
    null
  );
}

const NO_CAM_COLOR = "#94a3b8";
const NO_CAM_COLOR_INT = 0x94a3b8;

/**
 * Parses one live detection/pose payload from Raze (`eidos:export.apriltag_json`) or ESP32 (`helios-mcu`).
 * A pose the board reports (`robot_pose`) always wins. Tags solve a pose only through a camera with a known mount.
 * A pose the board refused (`valid` false with HeliOS's `refused`, or Eidos's `status` "ambiguous") places no robot:
 * not its own numbers, and not one solved here from the same tags (it could be the same mirror).
 */
export function solveDetectionSample(
  sample: Record<string, unknown>,
  rigCams: SolverRigCam[],
  tags: MapTag[],
  prev: { x: number; y: number; headingDeg?: number | null },
): SolvedSample {
  const camName = tagCamera(sample);

  const detArr = Array.isArray(sample.detections) ? (sample.detections as Record<string, unknown>[]) : [];
  const poseArr = Array.isArray(sample.poses) ? (sample.poses as Record<string, unknown>[]) : [];
  const defaultFam = normalizeTagFamily(typeof sample.family === "string" ? sample.family : "36h11");

  const poseById = new Map<number, Record<string, unknown>>();
  for (const p of poseArr) {
    const pid = Number(p?.id ?? p?.tag_id ?? NaN);
    if (Number.isFinite(pid)) poseById.set(pid, p);
  }

  const tagLookup = new Map<TagKey, MapTag>();
  for (const t of tags) tagLookup.set(makeTagKey(t.family, t.id), t);

  let solvedX = 0;
  let solvedY = 0;
  let solvedSin = 0;
  let solvedCos = 0;
  let poseCount = 0;
  let headingCount = 0;
  let tagPoseCount = 0;

  const explicitRobot = (sample.robot_pose ?? sample.field_to_robot ?? sample.field_pose) as Record<string, unknown> | undefined;
  let explicit: {
    source: string | null;
    imuFused: boolean | null;
    inliers: number | null;
    rms: number | null;
  } | null = null;

  const refused =
    !!explicitRobot &&
    typeof explicitRobot === "object" &&
    explicitRobot.valid === false &&
    (typeof explicitRobot.refused === "string" || explicitRobot.status === "ambiguous");
  const poseRefusedReason = refused
    ? typeof explicitRobot!.why === "string" && explicitRobot!.why.trim()
      ? explicitRobot!.why.trim()
      : typeof explicitRobot!.refused === "string" && explicitRobot!.refused.trim()
        ? explicitRobot!.refused.trim()
        : "ambiguous"
    : null;
  const poseDisambiguated =
    !!explicitRobot &&
    typeof explicitRobot === "object" &&
    explicitRobot.valid !== false &&
    explicitRobot.mirror === "disambiguated";
  const chosen = refused && explicitRobot.status === "ambiguous" ? fieldPlace(explicitRobot) : null;
  const mirrored = chosen ? fieldPlace(explicitRobot!.alternative) : null;
  const ambiguous: FieldPlace[] = chosen && mirrored ? [chosen, mirrored] : [];
  if (explicitRobot && typeof explicitRobot === "object" && explicitRobot.valid !== false) {
    const tr = extractVec3(explicitRobot.translation ?? explicitRobot);
    if (tr) {
      const rq = extractQuat(explicitRobot.quat ?? explicitRobot.rotation ?? explicitRobot);
      const yawField = Number(explicitRobot.yaw_deg ?? explicitRobot.heading_deg ?? explicitRobot.yaw);
      const yawDeg = rq
        ? wpiQuatToRpyDeg(rq[0], rq[1], rq[2], rq[3]).yaw
        : Number.isFinite(yawField)
          ? yawField
          : null;
      const rawSrc = typeof explicitRobot.source === "string" ? explicitRobot.source.trim().toLowerCase() : "";
      const imuFused = typeof explicitRobot.imu_fused === "boolean" ? explicitRobot.imu_fused : null;
      const source: string | null =
        rawSrc && rawSrc !== "standby" && rawSrc !== "none" && rawSrc !== "unknown"
          ? rawSrc
          : imuFused === true
            ? "vision+imu"
            : imuFused === false
              ? "vision"
              : null;
      const inliers =
        typeof explicitRobot.inlier_tags === "number" && Number.isFinite(explicitRobot.inlier_tags)
          ? Math.round(explicitRobot.inlier_tags)
          : Array.isArray(explicitRobot.inlier_ids)
            ? explicitRobot.inlier_ids.length
            : null;
      const rms = typeof explicitRobot.rms_px === "number" && Number.isFinite(explicitRobot.rms_px) ? explicitRobot.rms_px : null;
      explicit = { source, imuFused, inliers, rms };
      solvedX = tr[0];
      solvedY = tr[1];
      poseCount = 1;
      if (yawDeg !== null) {
        const yawRad = (yawDeg * Math.PI) / 180;
        solvedCos = Math.cos(yawRad);
        solvedSin = Math.sin(yawRad);
        headingCount = 1;
      }
    }
  }

  const nextRows: SolvedDetectionRow[] = [];
  const seenKeys = new Set<TagKey>();
  const sourceItems = detArr.length > 0 ? detArr : poseArr;

  for (let idx = 0; idx < sourceItems.length; idx++) {
    const item = sourceItems[idx]!;
    const idNum = Number(item.id ?? item.tag_id ?? item.fiducial_id ?? NaN);
    if (!Number.isFinite(idNum)) continue;
    const tagId = Math.round(idNum);
    const family = normalizeTagFamily(String(item.family ?? item.tag_family ?? defaultFam));
    const tagKey = makeTagKey(family, tagId);
    if (seenKeys.has(tagKey)) continue;
    seenKeys.add(tagKey);

    // Match a pose by tag id only; a different tag's pose is never used for this one.
    const poseItem = poseById.get(tagId) ?? (detArr.length === 0 ? item : null);
    const poseObj = (poseItem?.pose ?? item.pose ?? item.camera_to_target ?? poseItem) as Record<string, unknown> | null;
    const trans = extractVec3(poseObj?.translation ?? item.translation);
    // Both Raze (`eidos:export.apriltag_json`) and ESP32 (`helios-mcu`) emit `quat: [w, x, y, z]`
    // in Eidos/OpenCV tag axes (+x right, +y down, +z into tag). Raw `eidos:tag_poses` emits
    // `pose_3d.quaternion: { w, x, y, z }` and `rotation: [x, y, z, w]` (xyzw order, Eidos axes).
    // Only legacy WPILib Pose3d JSON uses an object `rotation: { quaternion: { W, X, Y, Z } }`.
    const pose3d = (poseObj?.pose_3d ?? item.pose_3d) as Record<string, unknown> | undefined;
    const rawRotation = poseObj?.rotation ?? item.rotation;
    const eidosQuat =
      extractQuat(poseObj?.quat ?? item.quat ?? pose3d?.quaternion ?? poseObj?.quaternion ?? item.quaternion) ??
      (Array.isArray(rawRotation) ? extractQuatXyzw(rawRotation) : null);
    const legacyRot = eidosQuat || Array.isArray(rawRotation) ? null : extractQuat(rawRotation);

    const cam = matchRigCamera(camName, rigCams);
    const mounted = asMountedRigCam(cam);
    const effectiveMount = mounted ?? DEFAULT_FRONT_MOUNT;
    const usingDefaultMount = mounted === null;

    let robX: number | null = null;
    let robY: number | null = null;
    let robZ: number | null = null;
    let robotQuat: Quat | null = null;
    let tagToRobotPos: Vec3 | null = null;
    let tagToRobotQuat: Quat | null = null;
    let distM: number | null = null;
    let yawDeg: number | null = null;
    let pitchDeg: number | null = null;

    if (trans && Math.hypot(trans[0], trans[1], trans[2]) > 0.01) {
      distM = Math.hypot(trans[0], trans[1], trans[2]);
      const rotT = rotateVecByQuat(effectiveMount.mountQuat, trans[0], trans[1], trans[2]);
      robX = rotT[0] + effectiveMount.x;
      robY = rotT[1] + effectiveMount.y;
      robZ = rotT[2] + effectiveMount.z;
      yawDeg = (Math.atan2(robY, robX) * 180) / Math.PI;
      pitchDeg = (Math.atan2(robZ - effectiveMount.z, Math.hypot(robX - effectiveMount.x, robY - effectiveMount.y)) * 180) / Math.PI;

      if (eidosQuat) {
        robotQuat = quatMul(quatMul(effectiveMount.mountQuat, eidosQuat), EIDOS_TAG_FROM_WPI_TAG_Q);
      } else if (legacyRot) {
        robotQuat = quatMul(effectiveMount.mountQuat, legacyRot);
      }
      if (robotQuat) {
        tagToRobotQuat = quatConj(robotQuat);
        tagToRobotPos = rotateVecByQuat(tagToRobotQuat, -robX, -robY, -robZ);
      }

      // Field Space global tag-map fallback stays strictly gated on a known saved camera mount (`mounted !== null`).
      const mapTag = tagLookup.get(tagKey);
      if (mounted && !explicit && !refused && mapTag && tagToRobotQuat && tagToRobotPos) {
        const fqObj = rpyDegToWpiQuat(mapTag.roll, mapTag.pitch, mapTag.yaw);
        const qFieldTag: Quat = [fqObj.W, fqObj.X, fqObj.Y, fqObj.Z];
        const qFieldRobot = quatMul(qFieldTag, tagToRobotQuat);
        const tFieldRobot = rotateVecByQuat(qFieldTag, tagToRobotPos[0], tagToRobotPos[1], tagToRobotPos[2]);
        const fx = mapTag.x + tFieldRobot[0];
        const fy = mapTag.y + tFieldRobot[1];
        if (Number.isFinite(fx) && Number.isFinite(fy) && fx > -2 && fx < FIELD_L + 2 && fy > -2 && fy < FIELD_W + 2) {
          const rYawRad = (wpiQuatToRpyDeg(qFieldRobot[0], qFieldRobot[1], qFieldRobot[2], qFieldRobot[3]).yaw * Math.PI) / 180;
          solvedX += fx;
          solvedY += fy;
          solvedCos += Math.cos(rYawRad);
          solvedSin += Math.sin(rYawRad);
          poseCount++;
          headingCount++;
          tagPoseCount++;
        }
      }
    }

    nextRows.push({
      tagKey,
      tagId,
      family,
      camId: cam?.id ?? camName,
      camLabel: cam?.label ?? (camName || "—"),
      camColor: cam?.colorHex ?? NO_CAM_COLOR,
      camColorInt: cam?.colorInt ?? NO_CAM_COLOR_INT,
      distM: distM === null ? null : round2(distM),
      x: robX === null ? null : round2(robX),
      y: robY === null ? null : round2(robY),
      z: robZ === null ? null : round2(robZ),
      robotX: robX,
      robotY: robY,
      robotZ: robZ,
      robotQuat,
      tagToRobotPos,
      tagToRobotQuat,
      yawDeg: yawDeg === null ? null : round1(yawDeg),
      pitchDeg: pitchDeg === null ? null : round1(pitchDeg),
      usingDefaultMount,
    });
  }

  const hasPoseNow = poseCount > 0;
  const headingDeg =
    hasPoseNow && headingCount > 0 ? Math.round((Math.atan2(solvedSin, solvedCos) * 180) / Math.PI) : null;

  return {
    hasPose: hasPoseNow,
    x: hasPoseNow ? solvedX / poseCount : prev.x,
    y: hasPoseNow ? solvedY / poseCount : prev.y,
    headingDeg,
    poseSource: hasPoseNow ? (explicit ? explicit.source : "vision") : null,
    poseImuFused: hasPoseNow && explicit ? explicit.imuFused : null,
    poseInlierTags: hasPoseNow ? (explicit ? explicit.inliers : tagPoseCount > 0 ? tagPoseCount : null) : null,
    poseRmsPx: hasPoseNow && explicit ? explicit.rms : null,
    poseRefusedReason: hasPoseNow ? null : poseRefusedReason,
    poseDisambiguated: hasPoseNow && poseDisambiguated,
    ambiguous,
    detections: nextRows,
  };
}
