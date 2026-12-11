// A team's own robot model (robot_model.rs, stores/robotModel): kept by the app, drawn in place of Atlas's robot on
// the 3D Field and in Calibration's mount view, and the cameras its CAD has drawn on it with their sight cones. The
// robot here is a made-up one (fixtures/test-robot/make.py): a chassis and two camera cases at known places.
import { join } from "node:path";
import { DEMO, SETTLE, demoSettled, expect, test } from "./bridge";
import { facingOf, mountFacing, parseCadCameras } from "../src/lib/vision/cadCameras";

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

  // A model chosen in the Assets panel replaces it (a new revision); "Use built-in robot" brings Atlas's own back.
  await app.locator('[data-ws="results"]').click();
  await field.getByRole("button", { name: "Assets" }).click();
  const drop = app.locator("[data-robot-upload]");
  await expect(drop).toContainText("test-robot");
  await drop.locator('input[type="file"]').setInputFiles(ROBOT);
  await expect(host).toHaveAttribute("data-robot-model", "robot-view#2", SETTLE);
  // Chosen in the app, no cameras file comes with it.
  await expect(host).toHaveAttribute("data-cad-cameras", "0");
  await drop.locator("[data-robot-builtin]").click();
  await expect(host).toHaveAttribute("data-robot-model", "", SETTLE);
  expect(await bridge.call("robot_model.get", {})).toBeNull();
  expect(errors).toEqual([]);
});
