// Pure 3D localization & pose-transform math shared by Field3DWorkspace and unit tests.
// Coordinate frames:
// - WPILib robot / field frame: +X forward, +Y left, +Z up (intrinsic ZYX roll-pitch-yaw).
// - Camera optical frame: +X right, +Y down, +Z forward.
// - Eidos AprilTag local frame (`quat` = q_cam_opt_from_eidos_tag): +X right, +Y down, +Z into tag.
// - WPILib AprilTag local frame (FRC tag map & 3D mesh): +X front normal out of tag, +Y left, +Z up.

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
  x: number;
  y: number;
  z: number;
  yawDeg: number;
  pitchDeg: number;
  rollDeg: number;
  mountQuat: Quat | null;
};

export type SolvedDetectionRow = {
  tagKey: TagKey;
  tagId: number;
  family: TagFamily;
  camId: string;
  camLabel: string;
  camColor: string;
  camColorInt: number;
  distM: number;
  x: number;
  y: number;
  z: number;
  robotX: number | null;
  robotY: number | null;
  robotZ: number | null;
  robotQuat: Quat | null;
  tagToRobotPos: Vec3 | null;
  tagToRobotQuat: Quat | null;
  yawDeg: number;
  pitchDeg: number;
};

export type SolvedSample = {
  hasPose: boolean;
  x: number;
  y: number;
  headingDeg: number;
  poseSource: "vision+imu" | "imu_coast" | "vision" | null;
  poseImuFused: boolean | null;
  poseInlierTags: number | null;
  poseRmsPx: number | null;
  detections: SolvedDetectionRow[];
};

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

export function matchRigCamera(camName: string, rigCams: SolverRigCam[]): SolverRigCam {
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
    rigCams[0] ?? {
      id: camName,
      styxId: camName,
      label: camName,
      colorHex: "#06b6d4",
      colorInt: 0x06b6d4,
      x: 0.34,
      y: 0,
      z: 0.36,
      yawDeg: 0,
      pitchDeg: 0,
      rollDeg: 0,
      mountQuat: null,
    }
  );
}

/** Parses one live detection/pose payload from Raze (`eidos:export.apriltag_json`) or ESP32 (`helios-mcu`). */
export function solveDetectionSample(
  sample: Record<string, unknown>,
  rigCams: SolverRigCam[],
  tags: MapTag[],
  prev: { x: number; y: number; headingDeg: number },
  liveImuYaw: number | null,
  opts?: { preferClientMountSolve?: boolean },
): SolvedSample {
  const camName = typeof sample.camera === "string" && sample.camera ? sample.camera : rigCams[0]?.id ?? "cam0";
  const matchedCam = matchRigCamera(camName, rigCams);
  const mountQ: Quat = matchedCam.mountQuat ?? OPTICAL_TO_ROBOT_Q;
  const preferClientMountSolve = Boolean(opts?.preferClientMountSolve);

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

  const explicitRobot = (sample.robot_pose ?? sample.field_to_robot ?? sample.field_pose) as Record<string, unknown> | undefined;
  let explicitSolved: {
    x: number;
    y: number;
    cos: number;
    sin: number;
    source: "vision+imu" | "imu_coast" | "vision" | null;
    imuFused: boolean | null;
    inliers: number | null;
    rms: number | null;
  } | null = null;
  let hasValidExplicitPose = false;
  let nextPoseSource: "vision+imu" | "imu_coast" | "vision" | null = null;
  let nextPoseImuFused: boolean | null = null;
  let nextPoseInliers: number | null = null;
  let nextPoseRms: number | null = null;

  if (explicitRobot && typeof explicitRobot === "object" && explicitRobot.valid !== false) {
    const tr = extractVec3(explicitRobot.translation ?? explicitRobot);
    if (tr) {
      const rq = extractQuat(explicitRobot.quat ?? explicitRobot.rotation ?? explicitRobot);
      const yawRad = rq
        ? (wpiQuatToRpyDeg(rq[0], rq[1], rq[2], rq[3]).yaw * Math.PI) / 180
        : Number.isFinite(Number(explicitRobot.yaw_deg ?? explicitRobot.heading_deg ?? explicitRobot.yaw))
          ? (Number(explicitRobot.yaw_deg ?? explicitRobot.heading_deg ?? explicitRobot.yaw) * Math.PI) / 180
          : ((liveImuYaw ?? 0) * Math.PI) / 180;
      const rawSrc = typeof explicitRobot.source === "string" ? explicitRobot.source.toLowerCase() : "";
      const imuFused = typeof explicitRobot.imu_fused === "boolean" ? explicitRobot.imu_fused : null;
      const source: "vision+imu" | "imu_coast" | "vision" | null =
        rawSrc === "vision+imu" || rawSrc === "imu_coast" || rawSrc === "vision"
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
      explicitSolved = {
        x: tr[0],
        y: tr[1],
        cos: Math.cos(yawRad),
        sin: Math.sin(yawRad),
        source,
        imuFused,
        inliers,
        rms,
      };
      if (!preferClientMountSolve) {
        hasValidExplicitPose = true;
        solvedX = explicitSolved.x;
        solvedY = explicitSolved.y;
        solvedCos = explicitSolved.cos;
        solvedSin = explicitSolved.sin;
        poseCount = 1;
        nextPoseSource = explicitSolved.source;
        nextPoseImuFused = explicitSolved.imuFused;
        nextPoseInliers = explicitSolved.inliers;
        nextPoseRms = explicitSolved.rms;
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

    const poseItem = poseById.get(tagId) ?? (detArr.length > 0 ? poseArr[idx] : item) ?? null;
    const poseObj = (poseItem?.pose ?? item.pose ?? item.camera_to_target ?? poseItem) as Record<string, unknown> | null;
    const trans = extractVec3(poseObj?.translation ?? item.translation);
    // Both Raze (`eidos:export.apriltag_json`) and ESP32 (`helios-mcu`) emit `quat: [w, x, y, z]`
    // in Eidos/OpenCV tag axes (+x right, +y down, +z into tag). Legacy WPILib JSON may use `rotation`.
    const eidosQuat = extractQuat(poseObj?.quat ?? item.quat);
    const legacyRot = eidosQuat ? null : extractQuat(poseObj?.rotation ?? item.rotation);

    let robX: number | null = null;
    let robY: number | null = null;
    let robZ: number | null = null;
    let robotQuat: Quat | null = null;
    let tagToRobotPos: Vec3 | null = null;
    let tagToRobotQuat: Quat | null = null;
    let distM = 0;
    let yawDeg = 0;
    let pitchDeg = 0;

    if (trans && Math.hypot(trans[0], trans[1], trans[2]) > 0.01) {
      const rotT = rotateVecByQuat(mountQ, trans[0], trans[1], trans[2]);
      robX = rotT[0] + matchedCam.x;
      robY = rotT[1] + matchedCam.y;
      robZ = rotT[2] + matchedCam.z;
      distM = Math.hypot(trans[0], trans[1], trans[2]);
      yawDeg = (Math.atan2(robY, robX) * 180) / Math.PI;
      pitchDeg = (Math.atan2(robZ - matchedCam.z, Math.hypot(robX - matchedCam.x, robY - matchedCam.y)) * 180) / Math.PI;

      if (eidosQuat) {
        robotQuat = quatMul(quatMul(mountQ, eidosQuat), EIDOS_TAG_FROM_WPI_TAG_Q);
      } else if (legacyRot) {
        robotQuat = quatMul(mountQ, legacyRot);
      }
      if (robotQuat) {
        tagToRobotQuat = quatConj(robotQuat);
        tagToRobotPos = rotateVecByQuat(tagToRobotQuat, -robX, -robY, -robZ);
      }

      const mapTag = tagLookup.get(tagKey);
      if (!hasValidExplicitPose && mapTag && tagToRobotQuat && tagToRobotPos) {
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
        }
      }
    }

    const mapTag = tagLookup.get(tagKey);
    nextRows.push({
      tagKey,
      tagId,
      family,
      camId: matchedCam.id,
      camLabel: matchedCam.label,
      camColor: matchedCam.colorHex,
      camColorInt: matchedCam.colorInt,
      distM: round2(distM),
      x: round2(robX ?? mapTag?.x ?? 0),
      y: round2(robY ?? mapTag?.y ?? 0),
      z: round2(robZ ?? mapTag?.z ?? 0),
      robotX: robX,
      robotY: robY,
      robotZ: robZ,
      robotQuat,
      tagToRobotPos,
      tagToRobotQuat,
      yawDeg: round1(yawDeg),
      pitchDeg: round1(pitchDeg),
    });
  }

  // If client-mount solve had no matching map tags (e.g. IMU coast or unmapped tag), fall back cleanly to explicit pose.
  if (poseCount === 0 && explicitSolved) {
    solvedX = explicitSolved.x;
    solvedY = explicitSolved.y;
    solvedCos = explicitSolved.cos;
    solvedSin = explicitSolved.sin;
    poseCount = 1;
    nextPoseSource = explicitSolved.source;
    nextPoseImuFused = explicitSolved.imuFused;
    nextPoseInliers = explicitSolved.inliers;
    nextPoseRms = explicitSolved.rms;
  }

  const hasPoseNow = poseCount > 0;
  const rx = hasPoseNow ? solvedX / poseCount : prev.x;
  const ry = hasPoseNow ? solvedY / poseCount : prev.y;
  const headingDeg = hasPoseNow
    ? Math.round((Math.atan2(solvedSin, solvedCos) * 180) / Math.PI)
    : prev.headingDeg;

  return {
    hasPose: hasPoseNow,
    x: rx,
    y: ry,
    headingDeg,
    poseSource: hasPoseNow ? (nextPoseSource ?? "vision") : null,
    poseImuFused: hasPoseNow ? nextPoseImuFused : null,
    poseInlierTags: hasPoseNow ? (nextPoseInliers ?? (poseCount > 0 ? poseCount : null)) : null,
    poseRmsPx: hasPoseNow ? nextPoseRms : null,
    detections: nextRows,
  };
}
