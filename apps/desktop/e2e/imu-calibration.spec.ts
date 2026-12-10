// The IMU calibration surface (HeliOS 57f10d20 api/board.toml `imu.*`, topic `imu:*`), served by the simulated
// board's helios-api (atlas-sim-node `imu_cal`) and reached through Atlas over Orion: the stream's lease and its
// batches of corrected samples, and the stored calibration per sensor.
import { type Bridge, DEMO, SETTLE, demoSettled, expect, test } from "./bridge";

const id = DEMO.running.id;
type Batch = { seq: number; sensor: string; cal_id: number; t_ns: number[]; x: number[]; y: number[]; z: number[] };
type Sensor = { present: boolean; part?: string | null; cal_id: number; keys: Record<string, number> };
type Cal = { sensors: Record<"accel" | "gyro" | "mag", Sensor>; mode?: string };

const KEYS = ["offset_x", "offset_y", "offset_z", "matrix_xx", "matrix_xy", "matrix_xz", "matrix_yx", "matrix_yy", "matrix_yz", "matrix_zx", "matrix_zy", "matrix_zz"];
const identity = (sensor: string, offset = [0, 0, 0]) =>
  Object.fromEntries(KEYS.map((k, i) => [`${sensor}_cal_${k}`, i < 3 ? offset[i]! : [1, 0, 0, 0, 1, 0, 0, 0, 1][i - 3]!]));

/** The `imu:<id>` batches Atlas has given out after update `after`. */
async function batches(bridge: Bridge, after = 0): Promise<{ last: number; batches: Batch[] }> {
  const reply = await (await fetch(`${bridge.url}/updates?after=${after}`)).json();
  const mine = (reply.updates as { topic: string; data: Batch }[]).filter((u) => u.topic === `imu:${id}`);
  return { last: reply.last, batches: mine.map((u) => u.data) };
}

test("the IMU stream gives each sensor's corrected batches, and a stored calibration changes them and their id", async ({ app, bridge }) => {
  await demoSettled(app);
  await bridge.call("sim.node", { helios: true, imu_motion: "still" });
  await expect
    .poll(async () => ((await bridge.call("board.helios.offers", { id })) as { calls: string[] }).calls, SETTLE)
    .toContain("imu.stream.start");

  const before = (await bridge.call("board.imu.calibration.get", { id })) as Cal;
  expect(before.sensors.gyro).toMatchObject({ present: true, cal_id: 0, keys: {} });
  expect(before.mode).toBe("6axis");

  const stream = (await bridge.call("board.imu.stream.start", { id, lease_ms: 3000 })) as {
    lease_ms: number;
    sensors: Record<string, { hz: number; unit: string; cal_id: number }>;
  };
  expect(stream.sensors.accel).toMatchObject({ unit: "m/s2", cal_id: 0 });
  expect(stream.sensors.mag).toMatchObject({ unit: "T" });
  await bridge.call("board.live.watch", { id, topic: "imu" });
  let seen: Batch[] = [];
  await expect
    .poll(async () => {
      seen = (await batches(bridge)).batches;
      return [...new Set(seen.map((b) => b.sensor))].sort();
    }, SETTLE)
    .toEqual(["accel", "gyro", "mag"]);
  const gyro = seen.find((b) => b.sensor === "gyro")!;
  expect(gyro.cal_id).toBe(0);
  expect(gyro.t_ns.length).toBe(gyro.x.length);
  // Uncalibrated, the still gyro reads its bias on x (0.011 rad/s, atlas-sim-node imu_cal TRUE_ERROR).
  const meanX = gyro.x.reduce((a, b) => a + b, 0) / gyro.x.length;
  expect(meanX).toBeGreaterThan(0.005);

  // Store a calibration that takes that bias away: the batches after it carry its id and read near zero.
  const set = (await bridge.call("board.imu.calibration.set", { id, sensor: "gyro", settings: identity("gyro", [0.011, -0.007, 0.004]) })) as Cal;
  const calId = set.sensors.gyro.cal_id;
  expect(calId).not.toBe(0);
  const { last } = await batches(bridge);
  await bridge.call("board.imu.stream.start", { id, lease_ms: 3000 });
  await bridge.call("board.live.watch", { id, topic: "imu" });
  let corrected: Batch | undefined;
  await expect
    .poll(async () => {
      corrected = (await batches(bridge, last)).batches.find((b) => b.sensor === "gyro" && b.cal_id === calId);
      return corrected !== undefined;
    }, SETTLE)
    .toBe(true);
  const after = corrected!.x.reduce((a, b) => a + b, 0) / corrected!.x.length;
  expect(Math.abs(after)).toBeLessThan(0.004);

  // Clear takes it away; a bad setting is refused with its reason; a board without a magnetometer says so.
  const cleared = (await bridge.call("board.imu.calibration.clear", { id, sensor: "gyro" })) as Cal;
  expect(cleared.sensors.gyro.cal_id).toBe(0);
  const bad = { ...identity("accel"), accel_cal_matrix_zz: 5 };
  await expect(bridge.call("board.imu.calibration.set", { id, sensor: "accel", settings: bad })).rejects.toThrow("determinant");
  await bridge.call("sim.node", { imu_mag: false });
  expect(((await bridge.call("board.imu.calibration.get", { id })) as Cal).sensors.mag.present).toBe(false);
  await expect(bridge.call("board.imu.calibration.clear", { id, sensor: "mag" })).rejects.toThrow("no mag");
  await bridge.call("board.imu.stream.stop", { id });
});
