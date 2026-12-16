// IMU attitude math & Mahony sensor fusion filter: converts raw Orion IMU quaternion,
// accelerometer + gyroscope, or Euler degrees into the 3D case orientation quaternion.

/** Unit quaternion [w, x, y, z]: board frame to world frame (z up). */
export type Quat = [number, number, number, number];

const KP = 2;
/** Faster gravity pull once the board is confirmed stationary (snaps flat onto a table without slow creep). */
const KP_STILL = 5;
/** The longest step between two samples that is integrated whole: a board that publishes at 4 Hz gives 250 ms. It
 *  was 100 ms, so each 4 Hz sample turned the view by only 40% of the gyro's rate while the view between samples
 *  ran on the whole rate, and every new sample pulled it back (the user, 2026-12-05: it "bounces"). */
export const MAX_DT = 0.5;
const G_BAND: [number, number] = [6, 13.6];
const G_NOMINAL = 9.80665;
/** Accel magnitude band around 1g (m/s²) and corrected gyro threshold (rad/s) for detecting a resting board. */
const STILL_ACCEL_ERR = 0.65;
const STILL_GYRO_RAD = 0.08;
/** Maximum accel (m/s²) and gyro (rad/s) deviation from the quiet-anchor vector to count as genuinely still.
 *  Prevents slow swaying motion from being misclassified as a stationary desk rest. */
const STILL_ACCEL_DRIFT = 0.14;
const STILL_GYRO_DRIFT = 0.025;
/** Continuous quiet time (s) before clamping stationary yaw drift and adapting gyro bias. */
export const STILL_DWELL_S = 0.35;
/** Maximum learned stationary gyro bias per axis (rad/s) so a slow deliberate turn cannot poison the bias. */
const MAX_BIAS_RAD = 0.25;

/** Mutable per-stream state for client-side Mahony fusion: tracks stationary gyro bias and stillness dwell. */
export type MahonyState = {
  bias: [number, number, number];
  stillSec: number;
  stationary: boolean;
  anchorAccel: [number, number, number] | null;
  anchorGyro: [number, number, number] | null;
};

export function createMahonyState(): MahonyState {
  return { bias: [0, 0, 0], stillSec: 0, stationary: false, anchorAccel: null, anchorGyro: null };
}

/** The GLB's +Z lens points along board +X, its -Y power edge along board +Z. Lemnos already
 *  rotates chip samples into board axes (mount_pitch_deg = -90). Apply this only to the mesh. */
export const RAZE_MODEL_IN_BOARD: Quat = [0.5, -0.5, 0.5, -0.5];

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

/** The angle between two rotations (rad), whichever hemisphere each quaternion is written in. */
export function angleBetween(a: Quat, b: Quat): number {
  const d = Math.abs(a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3]);
  return 2 * Math.acos(Math.min(1, d));
}

/** The drawn pose's smoothing time constant (s): the one the view already used for a slow source. A 90 degree
 *  turn is then within 2 degrees after 0.25 s (about 5.5 time constants). */
export const DRAW_TAU_S = 0.045;
/** A dead-band on the drawn pose (rad): the sensor's noise at rest is a fraction of a degree, so the drawing
 *  holds still inside half a degree of where the board is. Motion past it is followed at once. */
export const DRAW_DEADBAND_RAD = (0.5 * Math.PI) / 180;

/** Moves the drawn pose `shown` toward `goal` by a fraction `alpha` of the way (a time-constant factor, see
 *  `DRAW_TAU_S`), counting only the part of the turn beyond the dead-band. Inside the dead-band it does not move. */
export function settle(shown: Quat, goal: Quat, alpha: number, deadband: number): Quat {
  const angle = angleBetween(shown, goal);
  if (angle <= deadband) return shown;
  return slerp(shown, goal, alpha * (1 - deadband / angle));
}

export function slerp(a: Quat, b: Quat, t: number): Quat {
  const u = Math.max(0, Math.min(1, t));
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
      a[0] + u * (bw - a[0]),
      a[1] + u * (bx - a[1]),
      a[2] + u * (by - a[2]),
      a[3] + u * (bz - a[3]),
    ]);
  }
  const theta0 = Math.acos(Math.max(-1, Math.min(1, dot)));
  const sin0 = Math.sin(theta0);
  const s0 = Math.sin((1 - u) * theta0) / sin0;
  const s1 = Math.sin(u * theta0) / sin0;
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
 *  adds a forward kick on top of the gyro and overshoots reversals.
 *
 *  When `state` is supplied, also tracks resting gyro bias, clamps residual gyro noise to zero while
 *  stationary (eliminating table yaw drift), and boosts gravity convergence so setting a board down
 *  settles crisply instead of creeping. Pass `rawGyro` when `gyro` is a two-sample average so a
 *  mid-reversal zero average is never mistaken for stillness. */
export function mahonyStep(
  q: Quat,
  gyro: [number, number, number],
  accel: [number, number, number],
  dt: number,
  state?: MahonyState,
  rawGyro?: [number, number, number],
): Quat {
  const clampedDt = Math.max(0, Math.min(MAX_DT, dt));
  const an = Math.hypot(accel[0], accel[1], accel[2]);

  const bx = state ? state.bias[0] : 0;
  const by = state ? state.bias[1] : 0;
  const bz = state ? state.bias[2] : 0;

  let gx = gyro[0] - bx;
  let gy = gyro[1] - by;
  let gz = gyro[2] - bz;

  let stationary = false;
  if (state && clampedDt > 0) {
    const check = rawGyro ?? gyro;
    const rawOmega = Math.hypot(check[0] - bx, check[1] - by, check[2] - bz);
    const stepOmega = Math.hypot(gx, gy, gz);
    const steadyAccel =
      state.anchorAccel === null ||
      Math.hypot(
        accel[0] - state.anchorAccel[0],
        accel[1] - state.anchorAccel[1],
        accel[2] - state.anchorAccel[2],
      ) < STILL_ACCEL_DRIFT;
    const steadyGyro =
      state.anchorGyro === null ||
      Math.hypot(
        check[0] - state.anchorGyro[0],
        check[1] - state.anchorGyro[1],
        check[2] - state.anchorGyro[2],
      ) < STILL_GYRO_DRIFT;
    const isQuiet =
      Math.abs(an - G_NOMINAL) < STILL_ACCEL_ERR &&
      rawOmega < STILL_GYRO_RAD &&
      stepOmega < STILL_GYRO_RAD &&
      steadyAccel &&
      steadyGyro;
    if (isQuiet) {
      if (state.anchorAccel === null) {
        state.anchorAccel = [accel[0], accel[1], accel[2]];
        state.anchorGyro = [check[0], check[1], check[2]];
      } else if (state.stationary) {
        // Track very slow thermal/gravity settling once confirmed stationary.
        const sAlpha = Math.min(0.15, clampedDt / 2.0);
        state.anchorAccel = [
          state.anchorAccel[0] + (accel[0] - state.anchorAccel[0]) * sAlpha,
          state.anchorAccel[1] + (accel[1] - state.anchorAccel[1]) * sAlpha,
          state.anchorAccel[2] + (accel[2] - state.anchorAccel[2]) * sAlpha,
        ];
        if (state.anchorGyro) {
          state.anchorGyro = [
            state.anchorGyro[0] + (check[0] - state.anchorGyro[0]) * sAlpha,
            state.anchorGyro[1] + (check[1] - state.anchorGyro[1]) * sAlpha,
            state.anchorGyro[2] + (check[2] - state.anchorGyro[2]) * sAlpha,
          ];
        }
      }
      state.stillSec = Math.min(10, state.stillSec + clampedDt);
    } else {
      state.stillSec = 0;
      state.anchorAccel = [accel[0], accel[1], accel[2]];
      state.anchorGyro = [check[0], check[1], check[2]];
    }
    stationary = state.stillSec >= STILL_DWELL_S;
    state.stationary = stationary;
    if (stationary) {
      // Gently track residual resting gyro offset while stationary, bounded to realistic MEMS bias.
      const alpha = Math.min(0.25, clampedDt / 1.5);
      for (let i = 0; i < 3; i++) {
        const nextB = state.bias[i]! + (check[i]! - state.bias[i]!) * alpha;
        state.bias[i] = Math.max(-MAX_BIAS_RAD, Math.min(MAX_BIAS_RAD, nextB));
      }
      // Zero residual angular rate while confirmed resting so yaw never creeps on a table.
      gx = 0;
      gy = 0;
      gz = 0;
    }
  }

  // 1. Predict attitude at the new sample's time using the exact gyro rotation over `clampedDt`.
  let pred = integrateGyro(q, gx, gy, gz, clampedDt);

  // 2. Correct tilt at the new sample's time against measured gravity.
  if (an > G_BAND[0] && an < G_BAND[1] && clampedDt > 0) {
    const [w, x, y, z] = pred;
    const [ax, ay, az] = [accel[0] / an, accel[1] / an, accel[2] / an];
    const vx = 2 * (x * z - w * y);
    const vy = 2 * (w * x + y * z);
    const vz = w * w - x * x - y * y + z * z;
    const kp = stationary ? KP_STILL : KP;
    const gain = Math.min(1, kp * clampedDt);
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

function integrateGyro(q: Quat, gx: number, gy: number, gz: number, dt: number): Quat {
  const omega = Math.hypot(gx, gy, gz);
  if (omega <= 1e-9 || dt <= 0) return q;
  const half = 0.5 * omega * dt;
  const s = Math.sin(half) / omega;
  return normalize(multiply(q, [Math.cos(half), gx * s, gy * s, gz * s]));
}

/** Display-only complementary filter for a fused pose accompanied by its gyroscope. A vibrating
 *  accelerometer can move the board's tilt estimate several degrees per sample even at rest.
 *  Follow measured turns immediately. With a quiet gyro, average corrections in quaternion space
 *  so roll/yaw wrap near lens-up cannot swing the view. No telemetry or calibration is changed. */
export class FusedView {
  private timeMs = -Infinity;
  private pose: Quat = [1, 0, 0, 0];
  private quietSeconds = 0;

  sample(q: Quat, gyro: [number, number, number], timeMs: number): Quat {
    const dt = (timeMs - this.timeMs) / 1000;
    if (dt === 0) return this.pose;
    this.timeMs = timeMs;
    if (dt < 0 || dt > MAX_DT || Math.hypot(...gyro) > STILL_GYRO_RAD) {
      this.quietSeconds = 0;
      this.pose = q;
    } else {
      // Start with a running mean so an unusually noisy first reading clears quickly. Once
      // settled, bleed off gyro bias toward the board's estimate over two seconds.
      const predicted = integrateGyro(this.pose, ...gyro, dt);
      this.quietSeconds = Math.min(2, (this.quietSeconds || dt) + dt);
      this.pose = slerp(predicted, q, dt / this.quietSeconds);
    }
    return this.pose;
  }
}
