// A team's own robot model (robot_model.rs, stores/robotModel): kept by the app, drawn in place of Atlas's robot on
// the 3D Field and in Calibration's mount view, and the cameras its CAD has drawn on it with their sight cones. The
// robot here is a made-up one (fixtures/test-robot/make.py): a chassis and two camera cases at known places.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { DEMO, SETTLE, demoSettled, expect, test } from "./bridge";
import { facingOf, mountFacing, parseCadCameras } from "../src/lib/vision/cadCameras";
import { mountTransform } from "../src/lib/vision/calibrationMath";
import { parseLook } from "../src/lib/led/ledLook";

const ROBOT = join(import.meta.dirname, "fixtures/test-robot/robot-view.glb");

test("a CAD's cameras become mounts: their place, and which way they look", () => {
  expect(facingOf("+x (forward)")).toEqual([1, 0, 0]);
  expect(facingOf("-y (right, outward)")).toEqual([0, -1, 0]);
  const corner = facingOf("+x, +y and +z together (cover offset normalised [0.58, 0.58, 0.57])")!;
  expect(Math.hypot(...corner)).toBeCloseTo(1, 6);
  expect(facingOf("sideways")).toBeNull();

  expect(mountFacing([0.364, 0, 0.393], [1, 0, 0])).toEqual({ forward: 0.364, left: 0, up: 0.393, turn: 0, tilt: 0, roll: 0 });
  expect(mountFacing([0.182, 0.333, 0.179], [0, 1, 0]).turn).toBe(90);
  expect(mountFacing([0.182, -0.333, 0.179], [0, -1, 0]).turn).toBe(-90);
  const up = mountFacing([0, 0, 0], corner, true);
  expect(up.turn).toBeCloseTo(45, 1);
  expect(up.tilt).toBeCloseTo(34.8, 0);
  expect(up.roll).toBe(180);

  const cams = parseCadCameras({
    cameras: [
      { name: "Front", position_robot_m: [0.38, 0, 0.3], facing_robot: "+x (forward)" },
      { name: "Upside down", position_robot_m: [0.2, -0.3, 0.15], facing_robot: "+x", mounting: "inverted on its bracket" },
      { name: "Kept", mount: { forward: 0.1, left: 0.2, up: 0.3, turn: 10, tilt: -5, roll: 0 } },
      { name: "No facing", position_robot_m: [0, 0, 0] },
      { name: "No place", facing_robot: "+x" },
    ],
  });
  expect(cams.map((c) => c.name)).toEqual(["Front", "Upside down", "Kept"]);
  expect(cams[1]!.mount.roll).toBe(180);
  expect(cams[2]!.mount).toEqual({ forward: 0.1, left: 0.2, up: 0.3, turn: 10, tilt: -5, roll: 0 });
  expect(parseCadCameras(null)).toEqual([]);
});

test("a robot model stands in for Atlas's robot on the 3D Field and in Calibration, with its cameras, until removed", async ({ app, bridge }) => {
  const errors: string[] = [];
  app.on("pageerror", (e) => errors.push(e.message));
  await demoSettled(app);
  // A file that is not a GLB is refused with its reason, and nothing is kept.
  await expect(bridge.call("robot_model.set", { path: join(import.meta.dirname, "fixtures/test-robot/cameras.json") })).rejects.toThrow(
    /is not a GLB/,
  );
  expect(await bridge.call("robot_model.get", {})).toBeNull();

  const kept = (await bridge.call("robot_model.set", { path: ROBOT })) as { name: string; cameras: number; revision: number };
  expect(kept).toMatchObject({ name: "test-robot", cameras: 2, revision: 1 });

  await app.locator("aside.side").getByText(DEMO.running.name, { exact: true }).click();
  await app.locator('[data-ws="results"]').click();
  const field = app.locator('[data-workspace="field"]');
  const host = field.locator(".three-host");
  await expect(host).toHaveAttribute("data-robot-model", "test-robot#1", SETTLE);
  await expect(host).toHaveAttribute("data-cad-cameras", "2");

  // Calibration's mount view draws it too.
  await app.locator('[data-ws="calibration"]').click();
  const calib = app.locator('[data-workspace="calibration"]');
  await calib.locator("[data-calib-flow]").getByRole("tab", { name: /Mount/ }).click();
  await expect(calib.locator(".three-host")).toHaveAttribute("data-robot-model", "test-robot#1", SETTLE);
  // Nothing the built-in robot had there is lost: the forward arrow is drawn on the model too.
  await expect(calib.locator(".three-host")).toHaveAttribute("data-forward-arrow", "1");

  // The Assets panel names it, and "Use built-in robot" brings Atlas's own back (choosing a CAD file in the app is
  // robot-import.spec.ts).
  await app.locator('[data-ws="results"]').click();
  await field.getByRole("button", { name: "Assets" }).click();
  const drop = app.locator("[data-robot-upload]");
  await expect(drop).toContainText("test-robot");
  await drop.locator("[data-robot-builtin]").click();
  await expect(host).toHaveAttribute("data-robot-model", "", SETTLE);
  expect(await bridge.call("robot_model.get", {})).toBeNull();
  expect(errors).toEqual([]);
});

test("our board stands in each camera part of the CAD, at its mount, lit in its board's state; one switch shows the CAD's parts", async ({ app, bridge }) => {
  const errors: string[] = [];
  app.on("pageerror", (e) => errors.push(e.message));
  await demoSettled(app);
  const id = DEMO.running.id;
  await bridge.call("sim.node", { helios_catalog: 3, styx: true });
  await bridge.call("robot_model.set", { path: ROBOT });
  // The board's front camera is mounted where the CAD has its front camera; nothing is mounted at the left one.
  const want = parseCadCameras(JSON.parse(readFileSync(join(import.meta.dirname, "fixtures/test-robot/cameras.json"), "utf8")));
  const front = want.find((c) => c.name === "Camera Case Front")!.mount;
  await bridge.call("board.camera.mount.set", { id, camera: "lemnos:cam0", transform: mountTransform(front) });
  await app.locator("aside.side").getByText(DEMO.running.name, { exact: true }).click();
  await app.locator('[data-ws="results"]').click();
  const field = app.locator('[data-workspace="field"]');
  const host = field.locator(".three-host");
  await expect(host).toHaveAttribute("data-robot-model", "test-robot#1", SETTLE);

  // Each camera's part (named in the conversion's cameras.json) is hidden, and our board stands at its mount: the
  // place within 1 mm and the angles within 1° of the mount cameras.json gives, read back from what is drawn.
  await expect(host).toHaveAttribute("data-cad-parts", "Camera Case Front,Camera Case Left", SETTLE);
  const drawn = async () =>
    new Map(
      ((await host.getAttribute("data-cad-boards")) ?? "")
        .split(";")
        .filter(Boolean)
        .map((entry) => {
          const [, name, numbers, ring, cam] = /^(.+)=([-\d.,]+)@(#[0-9a-f]{6}):(.+)$/.exec(entry)!;
          return [name!, { pose: numbers!.split(",").map(Number), ring: ring!, cam: cam! }] as const;
        }),
    );
  await expect.poll(async () => (await drawn()).get("Camera Case Front")?.cam, SETTLE).toContain("lemnos:cam0");
  await expect.poll(async () => (await drawn()).size, SETTLE).toBe(2);
  for (const cam of want) {
    const got = (await drawn()).get(cam.name)!;
    const m = cam.mount;
    [m.forward, m.left, m.up].forEach((v, i) => expect(Math.abs(got.pose[i]! - v)).toBeLessThanOrEqual(0.001));
    [m.turn, m.tilt, m.roll].forEach((v, i) => expect(Math.abs(((got.pose[3 + i]! - v + 540) % 360) - 180)).toBeLessThanOrEqual(1));
  }

  // The board's camera stands at the front, its ring in the colour of the LED state the board shows; no board's camera
  // is at the left one, so its ring is lit in a neutral light.
  const status = (await bridge.call("board.led.status", { id })) as { state: string };
  const states = (await bridge.call("board.led.states", { id })) as { name: string; look: string }[];
  const colour = parseLook(states.find((s) => s.name === status.state)!.look)!.colour;
  await expect.poll(async () => (await drawn()).get("Camera Case Front")?.ring, SETTLE).toBe(colour);
  expect((await drawn()).get("Camera Case Left")?.ring).toBe("#dfe4ea");

  // The switch shows the CAD's own parts and takes our boards away; again, and they are back.
  const parts = field.locator('[data-layer="cad-parts"]');
  await parts.click();
  await expect(host).toHaveAttribute("data-cad-parts", "shown");
  await expect(host).toHaveAttribute("data-cad-boards", "");
  await parts.click();
  await expect(host).toHaveAttribute("data-cad-parts", "Camera Case Front,Camera Case Left");
  await expect.poll(async () => (await drawn()).size, SETTLE).toBe(2);
  expect(errors).toEqual([]);
});

// The calibration's mount view, where a user sees their own robot and picks its cameras, does the same: our board
// stands in each camera part, at its mount within 1 mm and 1°; the camera calibrated here stands where its mount is,
// marked as the view marks it (the gizmo's camera, its ring red); the one switch shows the CAD's parts instead.
test("the calibration's mount view puts our boards in the CAD's camera parts, the calibrated one marked", async ({ app, bridge }) => {
  const errors: string[] = [];
  app.on("pageerror", (e) => errors.push(e.message));
  await demoSettled(app);
  const id = DEMO.running.id;
  await bridge.call("sim.node", { helios_catalog: 3, styx: true });
  await bridge.call("robot_model.set", { path: ROBOT });
  const want = parseCadCameras(JSON.parse(readFileSync(join(import.meta.dirname, "fixtures/test-robot/cameras.json"), "utf8")));
  const front = want.find((c) => c.name === "Camera Case Front")!.mount;
  await bridge.call("board.camera.mount.set", { id, camera: "lemnos:cam0", transform: mountTransform(front) });
  await app.locator("aside.side").getByText(DEMO.running.name, { exact: true }).click();
  await app.locator('[data-ws="calibration"]').click();
  const calib = app.locator('[data-workspace="calibration"]');
  await calib.locator("[data-calib-flow]").getByRole("tab", { name: /Mount/ }).click();
  const host = calib.locator(".three-host");
  await expect(host).toHaveAttribute("data-robot-model", "test-robot#1", SETTLE);
  await expect(host).toHaveAttribute("data-cad-parts", "Camera Case Front,Camera Case Left", SETTLE);
  const drawn = async () =>
    new Map(
      ((await host.getAttribute("data-cad-boards")) ?? "")
        .split(";")
        .filter(Boolean)
        .map((entry) => {
          const [, name, numbers, ring, cam] = /^(.+)=([-\d.,]+)@(#[0-9a-f]{6}):(.*)$/.exec(entry)!;
          return [name!, { pose: numbers!.split(",").map(Number), ring: ring!, cam: cam! }] as const;
        }),
    );
  await expect.poll(async () => (await drawn()).size, SETTLE).toBe(2);
  await expect.poll(async () => (await drawn()).get("Camera Case Front")?.cam, SETTLE).toContain("lemnos:cam0");
  for (const cam of want) {
    const got = (await drawn()).get(cam.name)!;
    const m = cam.mount;
    [m.forward, m.left, m.up].forEach((v, i) => expect(Math.abs(got.pose[i]! - v)).toBeLessThanOrEqual(0.001));
    [m.turn, m.tilt, m.roll].forEach((v, i) => expect(Math.abs(((got.pose[3 + i]! - v + 540) % 360) - 180)).toBeLessThanOrEqual(1));
  }
  // The calibrated camera is marked as the view marks it; no board's camera is at the left one: a neutral light.
  expect((await drawn()).get("Camera Case Front")?.ring).toBe("#e5484d");
  expect((await drawn()).get("Camera Case Left")?.ring).toBe("#dfe4ea");

  const parts = calib.locator('[data-layer="cad-parts"]');
  await parts.click();
  await expect(host).toHaveAttribute("data-cad-parts", "shown");
  await expect(host).toHaveAttribute("data-cad-boards", "");
  await parts.click();
  await expect(host).toHaveAttribute("data-cad-parts", "Camera Case Front,Camera Case Left");
  await expect.poll(async () => (await drawn()).size, SETTLE).toBe(2);
  expect(errors).toEqual([]);
});
