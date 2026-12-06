// IMU attitude math & Mahony sensor fusion filter: converts raw Orion IMU quaternion,
// accelerometer + gyroscope, or Euler degrees into the 3D case orientation quaternion.
// Ported from HeliOS's hardware-verified Raze Gen 1 IMU frame mapping.

/** Unit quaternion [w, x, y, z]: board frame to world frame (z up). */
export type Quat = [number, number, number, number];

const KP = 2;
/** The longest step between two samples that is integrated whole: a board that publishes at 4 Hz gives 250 ms. It
 *  was 100 ms, so each 4 Hz sample turned the view by only 40% of the gyro's rate while the view between samples
 *  ran on the whole rate, and every new sample pulled it back (the user, 2026-12-05: it "bounces"). */
export const MAX_DT = 0.5;
const G_BAND: [number, number] = [6, 13.6];

/** Case frame in IMU frame (measured on Raze hardware: lens -z, power terminal +x). */
export const CASE_IN_IMU: Quat = [0, Math.SQRT1_2, -Math.SQRT1_2, 0];

export function normalize(q: Quat): Quat {
  const n = Math.hypot(q[0], q[1], q[2], q[3]) || 1;
  return [q[0] / n, q[1] / n, q[2] / n, q[3] / n];
}

export function multiply(a: Quat, b: Quat): Quat {
  return [
    a[0] * b[0] - a[1] * b[1] - a[2] * b[2] - a[3] * b[3],
    a[0] * b[1] + a[1] * b[0] + a[2] * b[3] - a[3] * b[2],
    a[0] * b[2] - a[1] * b[3] + a[2] * b[0] + a[3] * b[1],
    a[0] * b[3] + a[1] * b[2] - a[2] * b[1] + a[3] * b[0],
  ];
}

/** Smooth spherical linear interpolation between unit quaternions a and b. */
export function slerp(a: Quat, b: Quat, t: number): Quat {
  let dot = a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3];
  let bx = b[1],
    by = b[2],
    bz = b[3],
    bw = b[0];
  if (dot < 0) {
    dot = -dot;
    bw = -bw;
    bx = -bx;
    by = -by;
    bz = -bz;
  }
  if (dot > 0.9995) {
    return normalize([
      a[0] + t * (bw - a[0]),
      a[1] + t * (bx - a[1]),
      a[2] + t * (by - a[2]),
      a[3] + t * (bz - a[3]),
    ]);
  }
  const theta0 = Math.acos(Math.max(-1, Math.min(1, dot)));
  const sin0 = Math.sin(theta0);
  const s0 = Math.sin((1 - t) * theta0) / sin0;
  const s1 = Math.sin(t * theta0) / sin0;
  return normalize([
    s0 * a[0] + s1 * bw,
    s0 * a[1] + s1 * bx,
    s0 * a[2] + s1 * by,
    s0 * a[3] + s1 * bz,
  ]);
}

/** The tilt a measured gravity vector (ax, ay, az, the accelerometer at rest) gives: roll and pitch, yaw 0 (gravity
 *  says nothing of heading). Not the shortest turn onto +z: for an IMU mounted near upside down (the Raze's) that
 *  turn is near 180° and its axis spins with every small sway, so the heading jumped by tens of degrees. */
export function fromGravity(ax: number, ay: number, az: number): Quat {
  const roll = (Math.atan2(ay, az) * 180) / Math.PI;
  const pitch = (Math.atan2(-ax, Math.hypot(ay, az)) * 180) / Math.PI;
  return fromEulerDeg(roll, pitch, 0);
}

/** Construct unit quaternion from ZYX Euler angles in degrees. */
export function fromEulerDeg(rollDeg: number, pitchDeg: number, yawDeg: number): Quat {
  const r = (rollDeg * Math.PI) / 360;
  const p = (pitchDeg * Math.PI) / 360;
  const y = (yawDeg * Math.PI) / 360;
  const cr = Math.cos(r),
    sr = Math.sin(r);
  const cp = Math.cos(p),
    sp = Math.sin(p);
  const cy = Math.cos(y),
    sy = Math.sin(y);
  return normalize([
    cr * cp * cy + sr * sp * sy,
    sr * cp * cy - cr * sp * sy,
    cr * sp * cy + sr * cp * sy,
    cr * cp * sy - sr * sp * cy,
  ]);
}

/** One Mahony fusion step (gyro rad/s, accel m/s², dt s).
 *
 *  Predicts forward with the gyro over `dt` first, then evaluates the gravity error against the
 *  predicted attitude (both at the new sample's time). Evaluating gravity at `q` before the gyro
 *  step compares the new sample's accelerometer against the old attitude, which at 4 Hz (`dt = 0.25 s`)
 *  adds a forward kick on top of the gyro and overshoots reversals. */
export function mahonyStep(
  q: Quat,
  gyro: [number, number, number],
  accel: [number, number, number],
  dt: number,
): Quat {
  const clampedDt = Math.max(0, Math.min(MAX_DT, dt));
  const [gx, gy, gz] = gyro;

  // 1. Predict attitude at the new sample's time using the exact gyro rotation over `clampedDt`.
  const omega = Math.hypot(gx, gy, gz);
  let pred = q;
  if (omega > 1e-9 && clampedDt > 0) {
    const half = 0.5 * omega * clampedDt;
    const s = Math.sin(half) / omega;
    pred = normalize(multiply(q, [Math.cos(half), gx * s, gy * s, gz * s]));
  }

  // 2. Correct tilt at the new sample's time against measured gravity.
  const an = Math.hypot(accel[0], accel[1], accel[2]);
  if (an > G_BAND[0] && an < G_BAND[1] && clampedDt > 0) {
    const [w, x, y, z] = pred;
    const [ax, ay, az] = [accel[0] / an, accel[1] / an, accel[2] / an];
    const vx = 2 * (x * z - w * y);
    const vy = 2 * (w * x + y * z);
    const vz = w * w - x * x - y * y + z * z;
    const gain = Math.min(1, KP * clampedDt);
    const ex = gain * (ay * vz - az * vy);
    const ey = gain * (az * vx - ax * vz);
    const ez = gain * (ax * vy - ay * vx);
    const emag = Math.hypot(ex, ey, ez);
    if (emag > 1e-9) {
      const half = 0.5 * emag;
      const s = Math.sin(half) / emag;
      pred = normalize(multiply(pred, [Math.cos(half), ex * s, ey * s, ez * s]));
    }
  }
  return pred;
}

/** Roll, pitch, yaw in degrees (ZYX). */
export function euler(q: Quat): { roll: number; pitch: number; yaw: number } {
  const [w, x, y, z] = q;
  const deg = 180 / Math.PI;
  return {
    roll: Math.atan2(2 * (w * x + y * z), 1 - 2 * (x * x + y * y)) * deg,
    pitch: Math.asin(Math.max(-1, Math.min(1, 2 * (w * y - z * x)))) * deg,
    yaw: Math.atan2(2 * (w * z + x * y), 1 - 2 * (y * y + z * z)) * deg,
  };
}

/** Rotation about world z that zeroes current yaw heading. */
export function headingOffset(q: Quat): Quat {
  const half = (-euler(q).yaw * Math.PI) / 360;
  return [Math.cos(half), 0, 0, Math.sin(half)];
}

/** Transform IMU frame quaternion to 3D case frame quaternion. */
export function caseOrientation(q: Quat): Quat {
  return multiply(q, CASE_IN_IMU);
}
